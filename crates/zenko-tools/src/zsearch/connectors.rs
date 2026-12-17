//! Modular `SearchConnector` trait + Tier-0 Structured API & Tier-1 General Web connectors.
//! Zero hardcoding (every URL/weight comes from `zenko-core`), zero regex, pure `match` dispatch.

use crate::html_md::{decode_html_entities, html_to_plain_text};
use crate::web::verify_url_safe;
use crate::web_search::{
    parse_brave_json, parse_duckduckgo_html, parse_searxng_full_json, parse_tavily_json,
};
use crate::zsearch::extract::read_capped_bytes;
use crate::zsearch::xml_fsm::{parse_atom_entries, parse_rss_items, unwrap_feed_redirect};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{Value, json};
use zenko_core::{
    DEFAULT_WEB_FETCH_USER_AGENT, Result, WEB_SEARCH_BRAVE_URL, WEB_SEARCH_DDG_URL,
    WEB_SEARCH_MAX_BYTES, WEB_SEARCH_TAVILY_URL, WebSearchConfig, WebSearchResultItem,
    ZSEARCH_API_USER_AGENT, ZSEARCH_ARXIV_API_URL, ZSEARCH_BING_NEWS_RSS_URL,
    ZSEARCH_BING_WEB_URL, ZSEARCH_BLUESKY_DOMAIN, ZSEARCH_BLUESKY_POST_BASE,
    ZSEARCH_BLUESKY_PUBLIC_SEARCH_URL, ZSEARCH_BLUESKY_SEARCH_URL, ZSEARCH_CODE_API_STOPWORDS,
    ZSEARCH_COMPARISON_CUES, ZSEARCH_CRATES_IO_URL, ZSEARCH_CRATES_PAGE_BASE,
    ZSEARCH_CROSSREF_URL, ZSEARCH_DDG_INSTANT_URL, ZSEARCH_DDG_LITE_URL,
    ZSEARCH_DECOY_GUARD_STOPWORDS, ZSEARCH_DOCKERHUB_OFFICIAL_BASE, ZSEARCH_DOCKERHUB_REPO_BASE,
    ZSEARCH_DOCKERHUB_SEARCH_URL, ZSEARCH_ENCYCLOPEDIA_STOPWORDS, ZSEARCH_FINANCE_API_STOPWORDS,
    ZSEARCH_GITHUB_REPOS_URL, ZSEARCH_GITLAB_PROJECTS_URL, ZSEARCH_GOOGLE_NEWS_RSS_URL,
    ZSEARCH_HF_PAPER_BASE, ZSEARCH_HF_PAPERS_URL, ZSEARCH_HISTORICAL_QUERY_CUES,
    ZSEARCH_HN_ALGOLIA_URL, ZSEARCH_HN_ITEM_BASE, ZSEARCH_MDN_PAGE_BASE, ZSEARCH_MDN_SEARCH_URL,
    ZSEARCH_NPM_SEARCH_URL, ZSEARCH_OPENALEX_URL, ZSEARCH_POLYMARKET_EVENT_BASE,
    ZSEARCH_POLYMARKET_SEARCH_URL, ZSEARCH_PUBMED_ARTICLE_BASE, ZSEARCH_PUBMED_ESEARCH_URL,
    ZSEARCH_PUBMED_ESUMMARY_URL, ZSEARCH_PYPI_JSON_BASE, ZSEARCH_RECENCY_WINDOW_SECS,
    ZSEARCH_REDDIT_BASE, ZSEARCH_REDDIT_DIRECT_TIMEOUT_SECS, ZSEARCH_REDDIT_DOMAIN,
    ZSEARCH_REDDIT_SEARCH_URL, ZSEARCH_RELATIVE_TIME_UNITS_SECS, ZSEARCH_RETRY_AFTER_MAX_SECS,
    ZSEARCH_RETRY_AFTER_MIN_SECS, ZSEARCH_SCIENCE_API_STOPWORDS, ZSEARCH_SEMANTIC_SCHOLAR_URL,
    ZSEARCH_STACKEXCHANGE_URL, ZSEARCH_WEB_HTML_USER_AGENT, ZSEARCH_WIKIDATA_API_URL,
    ZSEARCH_WIKIDATA_ENTITY_BASE, ZSEARCH_WIKIPEDIA_API_URL, ZSEARCH_WIKIPEDIA_PAGE_BASE,
    ZSEARCH_YAHOO_FINANCE_CHART_URL, ZSEARCH_YAHOO_FINANCE_QUOTE_BASE,
    ZSEARCH_YAHOO_FINANCE_SEARCH_URL, ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_NAME,
    ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_VERSION, ZSEARCH_YOUTUBE_INNERTUBE_SEARCH_URL,
    ZSEARCH_YOUTUBE_MAX_BYTES, ZSEARCH_YOUTUBE_RECENCY_SP_TABLE, ZSEARCH_YOUTUBE_SEARCH_URL,
    ZSEARCH_YOUTUBE_WATCH_BASE, ZSearchCategory, ZenkoError,
};

#[derive(Debug, Clone)]
pub struct SearchQueryCtx {
    pub query: String,
    pub domain_scoped_query: String,
    pub category: ZSearchCategory,
    pub limit: usize,
    pub recency: Option<&'static str>,
    pub pageno: usize,
    pub language: Option<String>,
    pub safesearch: Option<u8>,
    pub explicit_engines: Vec<String>,
    pub allowed_domains: Vec<String>,
    pub blocked_domains: Vec<String>,
    pub config: WebSearchConfig,
    pub tavily_key: Option<String>,
    pub brave_key: Option<String>,
    pub github_token: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ConnectorOutput {
    pub items: Vec<WebSearchResultItem>,
    pub answers: Vec<String>,
    pub infoboxes: Vec<String>,
    pub suggestions: Vec<String>,
}

#[async_trait]
pub trait SearchConnector: Send + Sync {
    fn id(&self) -> &'static str;
    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>>;
    async fn search_full(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<ConnectorOutput> {
        Ok(ConnectorOutput {
            items: self.search(client, ctx).await?,
            ..Default::default()
        })
    }
}

/// Pure `match` connector dispatcher — zero `if/else` ladders, zero dynamic string hacks.
pub fn resolve_connector(engine_id: &str) -> Option<Box<dyn SearchConnector>> {
    match engine_id {
        "duckduckgo" => Some(Box::new(DuckDuckGoConnector)),
        "ddg_instant" => Some(Box::new(DdgInstantConnector)),
        "bing_web" => Some(Box::new(BingWebConnector)),
        "mdn" => Some(Box::new(MdnConnector)),
        "huggingface_papers" => Some(Box::new(HuggingFacePapersConnector)),
        "openalex" => Some(Box::new(OpenAlexConnector)),
        "wikidata" => Some(Box::new(WikidataConnector)),
        "wikipedia" => Some(Box::new(WikipediaConnector)),
        "github" => Some(Box::new(GitHubConnector)),
        "gitlab" => Some(Box::new(GitLabConnector)),
        "dockerhub" => Some(Box::new(DockerHubConnector)),
        "crates_io" => Some(Box::new(CratesIoConnector)),
        "pypi" => Some(Box::new(PyPiConnector)),
        "npm" => Some(Box::new(NpmConnector)),
        "stackexchange" => Some(Box::new(StackExchangeConnector)),
        "arxiv" => Some(Box::new(ArxivConnector)),
        "semantic_scholar" => Some(Box::new(SemanticScholarConnector)),
        "crossref" => Some(Box::new(CrossRefConnector)),
        "pubmed" => Some(Box::new(PubMedConnector)),
        "reddit" => Some(Box::new(RedditConnector)),
        "bluesky" => Some(Box::new(BlueskyConnector)),
        "polymarket" => Some(Box::new(PolymarketConnector)),
        "youtube" => Some(Box::new(YouTubeConnector)),
        "hackernews" => Some(Box::new(HackerNewsConnector)),
        "google_news" => Some(Box::new(GoogleNewsRssConnector)),
        "bing_news" => Some(Box::new(BingNewsRssConnector)),
        "yahoo_finance" => Some(Box::new(YahooFinanceConnector)),
        "searxng" => Some(Box::new(SearxngConnector)),
        "tavily" => Some(Box::new(TavilyConnector)),
        "brave" => Some(Box::new(BraveConnector)),
        _ => None,
    }
}

/// Parses an integer `Retry-After` header into bounded cooldown seconds (zero regex).
pub fn parse_retry_after_header(headers: &reqwest::header::HeaderMap, default_secs: u64) -> u64 {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(default_secs)
        .clamp(ZSEARCH_RETRY_AFTER_MIN_SECS, ZSEARCH_RETRY_AFTER_MAX_SECS)
}

fn check_http_status(engine_id: &str, resp: &reqwest::Response) -> Result<()> {
    let status = resp.status();
    let code = status.as_u16();
    if code == 429 || code == 503 {
        let secs = parse_retry_after_header(resp.headers(), 60);
        return Err(ZenkoError::Tool(format!(
            "{engine_id} HTTP {code} [retry_after={secs}s]"
        )));
    }
    if !status.is_success() {
        return Err(ZenkoError::Tool(format!("{engine_id} HTTP {status}")));
    }
    Ok(())
}

/// Splits semicolon- or comma-separated SearXNG replica URLs for automatic failover.
pub fn split_searxng_replicas(raw: &str) -> Vec<String> {
    raw.split([';', ','])
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

// ─── 1. DuckDuckGo (HTML FSM + Lite Fallback, zero-key) ─────────────────────

struct DuckDuckGoConnector;

#[async_trait]
impl SearchConnector for DuckDuckGoConnector {
    fn id(&self) -> &'static str {
        "duckduckgo"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let df = match ctx.recency {
            Some("day") => "d",
            Some("week") => "w",
            Some("month") => "m",
            Some("year") => "y",
            _ => "",
        };
        let resp = client
            .post(WEB_SEARCH_DDG_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .form(&[
                ("q", ctx.domain_scoped_query.as_str()),
                ("b", ""),
                ("kl", ""),
                ("df", df),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("duckduckgo request failed: {e}")))?;

        let primary_code = resp.status().as_u16();
        if primary_code == 202 || primary_code == 429 {
            let secs = parse_retry_after_header(resp.headers(), 90);
            return Err(ZenkoError::Tool(format!(
                "duckduckgo HTTP {primary_code} challenge/rate-limit [retry_after={secs}s]"
            )));
        }
        if resp.status().is_success() {
            let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
            let html = String::from_utf8_lossy(&bytes);
            let items = parse_duckduckgo_html(&html, ctx.limit);
            if !items.is_empty() {
                return Ok(items);
            }
        }

        // Secondary zero-key fallback: DuckDuckGo Lite HTML
        let lite_resp = client
            .post(ZSEARCH_DDG_LITE_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .form(&[("q", ctx.domain_scoped_query.as_str()), ("df", df)])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("duckduckgo lite failed: {e}")))?;
        let lite_code = lite_resp.status().as_u16();
        if lite_code == 202 || lite_code == 429 {
            let secs = parse_retry_after_header(lite_resp.headers(), 90);
            return Err(ZenkoError::Tool(format!(
                "duckduckgo lite HTTP {lite_code} [retry_after={secs}s]"
            )));
        }
        check_http_status("duckduckgo", &lite_resp)?;
        let lite_bytes = read_capped_bytes(lite_resp, WEB_SEARCH_MAX_BYTES).await?;
        let lite_html = String::from_utf8_lossy(&lite_bytes);
        Ok(parse_ddg_lite_html(&lite_html, ctx.limit))
    }
}

/// Deterministic zero-regex parser for DuckDuckGo Lite table markup (`result-link` / `result-snippet`).
pub fn parse_ddg_lite_html(html: &str, limit: usize) -> Vec<WebSearchResultItem> {
    let mut results: Vec<WebSearchResultItem> = Vec::new();
    let mut cursor = 0usize;
    let lower = html.to_ascii_lowercase();

    while results.len() < limit {
        let Some(rel_class) = lower[cursor..].find("result-link") else {
            break;
        };
        let pos = cursor + rel_class;
        let tag_start = html[..pos].rfind('<').unwrap_or(pos);
        let Some(tag_end_rel) = html[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel;
        let open_tag = &html[tag_start..=tag_end];
        let href = extract_attr_ci(open_tag, "href").unwrap_or_default();
        let Some(close_a_rel) = lower[tag_end..].find("</a>") else {
            cursor = tag_end + 1;
            continue;
        };
        let title_raw = &html[tag_end + 1..tag_end + close_a_rel];
        let title = collapse_ws(&html_to_plain_text(title_raw));
        let url = unwrap_ddg_href(&decode_html_entities(&href));
        cursor = tag_end + close_a_rel + 4;

        let mut snippet = String::new();
        let lookahead_end = html.len().min(cursor + 1_600);
        if let Some(snip_rel) = lower[cursor..lookahead_end].find("result-snippet") {
            let s_pos = cursor + snip_rel;
            if let Some(gt) = html[s_pos..].find('>')
                && let Some(td_end) = lower[s_pos + gt..].find("</td>")
            {
                let raw_snip = &html[s_pos + gt + 1..s_pos + gt + td_end];
                snippet = collapse_ws(&html_to_plain_text(raw_snip));
            }
        }

        if !title.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
            results.push(WebSearchResultItem::basic(
                title,
                url,
                snippet,
                Some("duckduckgo".into()),
            ));
        }
    }
    results
}

// ─── 1b. Bing Web HTML SERP (zero-regex `b_algo` FSM + `u=a1` base64url unwrap) ───

struct BingWebConnector;

#[async_trait]
impl SearchConnector for BingWebConnector {
    fn id(&self) -> &'static str {
        "bing_web"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let first_offset = (ctx.pageno.saturating_sub(1) * 10 + 1).to_string();
        let lang = ctx
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .unwrap_or("en");
        let (adlt_param, adlt_cookie) = match ctx.safesearch {
            Some(0) => ("off", None),
            Some(1) => ("moderate", Some("SRCHHPGUSR=ADLT=DEMOTE")),
            _ => ("strict", Some("SRCHHPGUSR=ADLT=STRICT")),
        };
        let mut params: Vec<(&str, &str)> = vec![
            ("q", ctx.domain_scoped_query.as_str()),
            ("setlang", lang),
            ("adlt", adlt_param),
        ];
        if lang.eq_ignore_ascii_case("en") {
            params.push(("cc", "US"));
        }
        if ctx.pageno > 1 {
            params.push(("first", first_offset.as_str()));
        }
        if let Some(filter) = match ctx.recency {
            Some("day") => Some("ex1:\"ez1\""),
            Some("week") => Some("ex1:\"ez2\""),
            Some("month") => Some("ex1:\"ez3\""),
            _ => None,
        } {
            params.push(("filters", filter));
        }
        let mut req_builder = client
            .get(ZSEARCH_BING_WEB_URL)
            .header("User-Agent", ZSEARCH_WEB_HTML_USER_AGENT)
            .header(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header("Accept-Language", "en-US,en;q=0.9")
            .query(&params);
        if let Some(cookie) = adlt_cookie {
            req_builder = req_builder.header("Cookie", cookie);
        }
        let resp = req_builder
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("bing_web failed: {e}")))?;
        check_http_status("bing_web", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let html = String::from_utf8_lossy(&bytes);
        Ok(parse_bing_web_html(&html, ctx.limit))
    }
}

/// Deterministic zero-regex parser for Bing Web HTML organic `<li class="b_algo">` results.
/// Extracts `<h2><a href="...">Title</a></h2>` (unwrapping `bing.com/ck/a?...&u=a1<b64url>`)
/// and `<div class="b_caption"><p>...</p>` snippets with O(N) byte scanning.
pub fn parse_bing_web_html(html: &str, limit: usize) -> Vec<WebSearchResultItem> {
    let mut results: Vec<WebSearchResultItem> = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;

    while results.len() < limit && cursor < lower.len() {
        let Some(rel) = lower[cursor..].find("class=\"b_algo") else {
            break;
        };
        let pos = cursor + rel;
        let Some(li_start) = lower[..pos].rfind("<li") else {
            cursor = pos + 13;
            continue;
        };
        if pos.saturating_sub(li_start) > 48 {
            cursor = pos + 13;
            continue;
        }
        let search_after = pos + 13;
        let next_algo = lower[search_after..]
            .find("class=\"b_algo")
            .map(|r| search_after + r);
        let block_end = next_algo
            .unwrap_or(html.len())
            .min(pos.saturating_add(20_000))
            .min(html.len());
        cursor = next_algo.unwrap_or(block_end);

        let block = &html[pos..block_end];
        let block_lo = &lower[pos..block_end];

        let Some(h2_start) = block_lo.find("<h2") else {
            continue;
        };
        let Some(h2_gt_rel) = block[h2_start..].find('>') else {
            continue;
        };
        let h2_body_start = h2_start + h2_gt_rel + 1;
        let Some(h2_close_rel) = block_lo[h2_body_start..].find("</h2>") else {
            continue;
        };
        let h2_inner = &block[h2_body_start..h2_body_start + h2_close_rel];
        let h2_inner_lo = &block_lo[h2_body_start..h2_body_start + h2_close_rel];

        let Some(a_start) = h2_inner_lo.find("<a") else {
            continue;
        };
        let Some(a_gt_rel) = h2_inner[a_start..].find('>') else {
            continue;
        };
        let a_open = &h2_inner[a_start..=a_start + a_gt_rel];
        let Some(raw_href) = extract_attr_ci(a_open, "href") else {
            continue;
        };
        let a_text_start = a_start + a_gt_rel + 1;
        let a_text_end = h2_inner_lo[a_text_start..]
            .find("</a>")
            .map(|r| a_text_start + r)
            .unwrap_or(h2_inner.len());
        let title = collapse_ws(&html_to_plain_text(&h2_inner[a_text_start..a_text_end]));
        let url = unwrap_feed_redirect(&decode_html_entities(&raw_href));

        let url_lo = url.to_ascii_lowercase();
        if title.is_empty()
            || (!url.starts_with("http://") && !url.starts_with("https://"))
            || url_lo.contains("bing.com/ck/a")
            || url_lo.contains("bing.com/search")
        {
            continue;
        }

        let after_h2_offset = h2_body_start + h2_close_rel + 5;
        let after_h2 = &block[after_h2_offset..];
        let after_h2_lo = &block_lo[after_h2_offset..];
        let cap_start = after_h2_lo.find("b_caption").unwrap_or(0);
        let cap_slice = &after_h2[cap_start..];
        let cap_lo = &after_h2_lo[cap_start..];

        let mut snippet = String::new();
        let mut p_scan = 0usize;
        while p_scan < cap_lo.len() {
            let Some(p_rel) = cap_lo[p_scan..].find("<p") else {
                break;
            };
            let p_idx = p_scan + p_rel;
            let after_p = p_idx + 2;
            let next_byte = cap_lo.as_bytes().get(after_p).copied();
            if !matches!(next_byte, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
                p_scan = after_p;
                continue;
            }
            if let Some(p_gt_rel) = cap_slice[p_idx..].find('>') {
                let p_body_start = p_idx + p_gt_rel + 1;
                if let Some(p_close_rel) = cap_lo[p_body_start..].find("</p>") {
                    snippet = collapse_ws(&html_to_plain_text(
                        &cap_slice[p_body_start..p_body_start + p_close_rel],
                    ));
                    break;
                }
            }
            break;
        }

        results.push(WebSearchResultItem::basic(
            title,
            url,
            snippet,
            Some("bing_web".into()),
        ));
    }
    results
}

pub fn parse_bing_web_rss(xml: &str, limit: usize) -> Vec<WebSearchResultItem> {
    parse_rss_items(xml, limit)
        .into_iter()
        .map(|e| {
            let mut item =
                WebSearchResultItem::basic(e.title, e.link, e.summary, Some("bing_web".into()));
            item.published = e.published;
            item
        })
        .collect()
}

// ─── 1c. MDN Web Docs Search API (JSON, zero-key) ───────────────────────────

struct MdnConnector;

#[async_trait]
impl SearchConnector for MdnConnector {
    fn id(&self) -> &'static str {
        "mdn"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let size = ctx.limit.min(10).to_string();
        let resp = client
            .get(ZSEARCH_MDN_SEARCH_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("q", ctx.query.as_str()), ("size", size.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("mdn failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("mdn HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_mdn_json(&payload, ctx.limit))
    }
}

pub fn parse_mdn_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("documents")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|doc| {
                    let title = doc.get("title").and_then(Value::as_str)?.trim();
                    let rel_url = doc.get("mdn_url").and_then(Value::as_str)?.trim();
                    if title.is_empty() || rel_url.is_empty() {
                        return None;
                    }
                    let url = match rel_url.starts_with("http://") || rel_url.starts_with("https://")
                    {
                        true => rel_url.to_string(),
                        false => format!(
                            "{ZSEARCH_MDN_PAGE_BASE}/{}",
                            rel_url.trim_start_matches('/')
                        ),
                    };
                    let summary = doc
                        .get("summary")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    Some(WebSearchResultItem::basic(
                        title,
                        url,
                        summary,
                        Some("mdn".into()),
                    ))
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 1d. HuggingFace Daily Papers Search API (JSON, zero-key) ───────────────

struct HuggingFacePapersConnector;

#[async_trait]
impl SearchConnector for HuggingFacePapersConnector {
    fn id(&self) -> &'static str {
        "huggingface_papers"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_SCIENCE_API_STOPWORDS, 6);
        let resp = client
            .get(ZSEARCH_HF_PAPERS_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("q", clean_q.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("huggingface_papers failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "huggingface_papers HTTP {}",
                resp.status()
            )));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let items = parse_json_array_prefix_items(&bytes, ctx.limit.max(12));
        Ok(parse_huggingface_papers_json(&Value::Array(items), ctx.limit))
    }
}

/// Deterministic zero-regex byte-level streaming FSM that extracts up to `max_items` complete
/// top-level JSON objects from a potentially byte-capped JSON array buffer (preventing EOF
/// crashes when upstream APIs ignore `limit` and return >512 KB payloads).
pub fn parse_json_array_prefix_items(bytes: &[u8], max_items: usize) -> Vec<Value> {
    if let Ok(Value::Array(arr)) = serde_json::from_slice::<Value>(bytes) {
        return arr.into_iter().take(max_items).collect();
    }
    #[derive(Clone, Copy)]
    enum ScanState {
        SeekArray,
        SeekObject,
        InObject {
            depth: usize,
            in_str: bool,
            escape: bool,
            start: usize,
        },
    }
    let mut state = ScanState::SeekArray;
    let mut out: Vec<Value> = Vec::with_capacity(max_items.min(32));
    for (idx, &b) in bytes.iter().enumerate() {
        if out.len() >= max_items {
            break;
        }
        state = match state {
            ScanState::SeekArray => match b {
                b'[' => ScanState::SeekObject,
                _ => ScanState::SeekArray,
            },
            ScanState::SeekObject => match b {
                b'{' => ScanState::InObject {
                    depth: 1,
                    in_str: false,
                    escape: false,
                    start: idx,
                },
                b']' => break,
                _ => ScanState::SeekObject,
            },
            ScanState::InObject {
                depth,
                in_str,
                escape,
                start,
            } => match (in_str, escape, b) {
                (true, true, _) => ScanState::InObject {
                    depth,
                    in_str: true,
                    escape: false,
                    start,
                },
                (true, false, b'\\') => ScanState::InObject {
                    depth,
                    in_str: true,
                    escape: true,
                    start,
                },
                (true, false, b'"') => ScanState::InObject {
                    depth,
                    in_str: false,
                    escape: false,
                    start,
                },
                (true, false, _) => ScanState::InObject {
                    depth,
                    in_str: true,
                    escape: false,
                    start,
                },
                (false, _, b'"') => ScanState::InObject {
                    depth,
                    in_str: true,
                    escape: false,
                    start,
                },
                (false, _, b'{') => ScanState::InObject {
                    depth: depth + 1,
                    in_str: false,
                    escape: false,
                    start,
                },
                (false, _, b'}') => match depth.saturating_sub(1) {
                    0 => {
                        if let Ok(val) = serde_json::from_slice::<Value>(&bytes[start..=idx]) {
                            out.push(val);
                        }
                        ScanState::SeekObject
                    }
                    next_depth => ScanState::InObject {
                        depth: next_depth,
                        in_str: false,
                        escape: false,
                        start,
                    },
                },
                (false, _, _) => ScanState::InObject {
                    depth,
                    in_str: false,
                    escape: false,
                    start,
                },
            },
        };
    }
    out
}

pub fn parse_huggingface_papers_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| {
                    let paper = entry.get("paper").unwrap_or(entry);
                    let id = paper.get("id").and_then(Value::as_str)?.trim();
                    let title = paper.get("title").and_then(Value::as_str)?.trim();
                    if id.is_empty() || title.is_empty() {
                        return None;
                    }
                    let url = format!("{ZSEARCH_HF_PAPER_BASE}{id}");
                    let upvotes = paper.get("upvotes").and_then(Value::as_u64).unwrap_or(0);
                    let authors: Vec<&str> = paper
                        .get("authors")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|au| au.get("name").and_then(Value::as_str))
                                .take(3)
                                .collect()
                        })
                        .unwrap_or_default();
                    let raw_sum = paper
                        .get("summary")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let clipped = match raw_sum.len() > 240 {
                        true => format!("{}…", &raw_sum[..raw_sum.floor_char_boundary(239)]),
                        false => raw_sum,
                    };
                    let mut meta = vec![format!("▲{upvotes}")];
                    if !authors.is_empty() {
                        meta.push(authors.join(", "));
                    }
                    let snippet = match clipped.is_empty() {
                        true => meta.join(" · "),
                        false => format!("{} — {clipped}", meta.join(" · ")),
                    };
                    let mut item = WebSearchResultItem::basic(
                        title,
                        url,
                        snippet,
                        Some("huggingface_papers".into()),
                    );
                    item.published = paper
                        .get("publishedAt")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(item)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 1e. Wikidata Entity Search API (JSON, zero-key) ────────────────────────

struct WikidataConnector;

#[async_trait]
impl SearchConnector for WikidataConnector {
    fn id(&self) -> &'static str {
        "wikidata"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let lim_str = ctx.limit.min(8).to_string();
        let lang = ctx
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .unwrap_or("en");
        let resp = client
            .get(ZSEARCH_WIKIDATA_API_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("action", "wbsearchentities"),
                ("search", ctx.query.as_str()),
                ("language", lang),
                ("format", "json"),
                ("limit", lim_str.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("wikidata failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("wikidata HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_wikidata_json(&payload, ctx.limit))
    }
}

pub fn parse_wikidata_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("search")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|ent| {
                    let id = ent.get("id").and_then(Value::as_str)?.trim();
                    let label = ent
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(id);
                    if id.is_empty() {
                        return None;
                    }
                    let url = format!("{ZSEARCH_WIKIDATA_ENTITY_BASE}{id}");
                    let desc = ent
                        .get("description")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let title = match label == id {
                        true => id.to_string(),
                        false => format!("{label} ({id})"),
                    };
                    Some(WebSearchResultItem::basic(
                        title,
                        url,
                        desc,
                        Some("wikidata".into()),
                    ))
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 2. Wikipedia MediaWiki Search API (JSON, zero-key) ─────────────────────

struct WikipediaConnector;

#[async_trait]
impl SearchConnector for WikipediaConnector {
    fn id(&self) -> &'static str {
        "wikipedia"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let lim_str = ctx.limit.min(10).to_string();
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_ENCYCLOPEDIA_STOPWORDS, 5);
        let resp = client
            .get(ZSEARCH_WIKIPEDIA_API_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("action", "query"),
                ("list", "search"),
                ("srsearch", clean_q.as_str()),
                ("srlimit", lim_str.as_str()),
                ("format", "json"),
                ("utf8", "1"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("wikipedia failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("wikipedia HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_wikipedia_json(&payload, ctx.limit))
    }
}

pub fn parse_wikipedia_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let title = item.get("title").and_then(Value::as_str)?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let slug = title.replace(' ', "_");
                    let url = format!("{ZSEARCH_WIKIPEDIA_PAGE_BASE}{}", percent_encode_segment(&slug));
                    let raw_snip = item.get("snippet").and_then(Value::as_str).unwrap_or("");
                    let snippet = collapse_ws(&html_to_plain_text(raw_snip));
                    let mut entry = WebSearchResultItem::basic(
                        title,
                        url,
                        snippet,
                        Some("wikipedia".into()),
                    );
                    entry.published = item
                        .get("timestamp")
                        .and_then(Value::as_str)
                        .map(String::from);
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 3. GitHub Repositories Search API (JSON, zero-key) ─────────────────────

struct GitHubConnector;

#[async_trait]
impl SearchConnector for GitHubConnector {
    fn id(&self) -> &'static str {
        "github"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let per_page = ctx.limit.min(10).to_string();
        let clean_q = build_github_search_query(&ctx.query);
        let mut req = client
            .get(ZSEARCH_GITHUB_REPOS_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/vnd.github+json")
            .query(&[
                ("q", clean_q.as_str()),
                ("per_page", per_page.as_str()),
            ]);
        if let Some(ref tok) = ctx.github_token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("github failed: {e}")))?;
        check_http_status("github", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_github_json(&payload, ctx.limit))
    }
}

pub fn parse_github_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("items")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let full_name = item.get("full_name").and_then(Value::as_str)?.trim();
                    let url = item.get("html_url").and_then(Value::as_str)?.trim();
                    let desc = item
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let stars = item.get("stargazers_count").and_then(Value::as_u64).unwrap_or(0);
                    let lang = item.get("language").and_then(Value::as_str).unwrap_or("");
                    let meta = match lang.is_empty() {
                        true => format!("★{stars}"),
                        false => format!("★{stars} · {lang}"),
                    };
                    let snippet = match desc.is_empty() {
                        true => meta,
                        false => format!("{meta} — {desc}"),
                    };
                    let mut entry =
                        WebSearchResultItem::basic(full_name, url, snippet, Some("github".into()));
                    entry.published = item
                        .get("pushed_at")
                        .or_else(|| item.get("updated_at"))
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 4. crates.io API (JSON, zero-key) ──────────────────────────────────────

struct CratesIoConnector;

#[async_trait]
impl SearchConnector for CratesIoConnector {
    fn id(&self) -> &'static str {
        "crates_io"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let per_page = ctx.limit.min(8).to_string();
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 3);
        let resp = client
            .get(ZSEARCH_CRATES_IO_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("q", clean_q.as_str()),
                ("per_page", per_page.as_str()),
                ("sort", "downloads"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("crates.io failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("crates.io HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_crates_io_json(&payload, ctx.limit))
    }
}

pub fn parse_crates_io_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("crates")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name").and_then(Value::as_str)?.trim();
                    let version = item
                        .get("max_stable_version")
                        .or_else(|| item.get("newest_version"))
                        .and_then(Value::as_str)
                        .unwrap_or("0.0.0");
                    let desc = item
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let downloads = item.get("downloads").and_then(Value::as_u64).unwrap_or(0);
                    let url = format!("{ZSEARCH_CRATES_PAGE_BASE}{name}");
                    let snippet = format!("v{version} · {downloads} downloads — {desc}");
                    let mut entry = WebSearchResultItem::basic(
                        format!("{name} ({version}) — crates.io"),
                        url,
                        snippet,
                        Some("crates_io".into()),
                    );
                    entry.published = item
                        .get("updated_at")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 5. npm Registry Search API (JSON, zero-key) ────────────────────────────

struct NpmConnector;

#[async_trait]
impl SearchConnector for NpmConnector {
    fn id(&self) -> &'static str {
        "npm"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let size = ctx.limit.min(8).to_string();
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 3);
        let resp = client
            .get(ZSEARCH_NPM_SEARCH_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("text", clean_q.as_str()), ("size", size.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("npm failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("npm HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_npm_json(&payload, ctx.limit))
    }
}

pub fn parse_npm_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("objects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|obj| {
                    let pkg = obj.get("package")?;
                    let name = pkg.get("name").and_then(Value::as_str)?.trim();
                    let version = pkg.get("version").and_then(Value::as_str).unwrap_or("");
                    let desc = pkg.get("description").and_then(Value::as_str).unwrap_or("").trim();
                    let url = pkg
                        .get("links")
                        .and_then(|l| l.get("npm"))
                        .and_then(Value::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| format!("{}{name}", zenko_core::NPM_PACKAGE_URL_PREFIX));
                    let mut entry = WebSearchResultItem::basic(
                        format!("{name} ({version}) — npm"),
                        url,
                        desc,
                        Some("npm".into()),
                    );
                    entry.published = pkg
                        .get("date")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 6. StackExchange / StackOverflow Search API (JSON, zero-key) ───────────

struct StackExchangeConnector;

#[async_trait]
impl SearchConnector for StackExchangeConnector {
    fn id(&self) -> &'static str {
        "stackexchange"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let pagesize = ctx.limit.min(8).to_string();
        let resp = client
            .get(ZSEARCH_STACKEXCHANGE_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("order", "desc"),
                ("sort", "relevance"),
                ("q", ctx.query.as_str()),
                ("site", "stackoverflow"),
                ("pagesize", pagesize.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("stackexchange failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "stackexchange HTTP {}",
                resp.status()
            )));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_stackexchange_json(&payload, ctx.limit))
    }
}

pub fn parse_stackexchange_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("items")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let title = decode_html_entities(item.get("title").and_then(Value::as_str)?);
                    let url = item.get("link").and_then(Value::as_str)?.trim();
                    let score = item.get("score").and_then(Value::as_i64).unwrap_or(0);
                    let answers = item.get("answer_count").and_then(Value::as_u64).unwrap_or(0);
                    let answered = item
                        .get("is_answered")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let tags: Vec<&str> = item
                        .get("tags")
                        .and_then(Value::as_array)
                        .map(|t| t.iter().filter_map(Value::as_str).take(5).collect())
                        .unwrap_or_default();
                    let status = match answered {
                        true => "answered",
                        false => "open",
                    };
                    let snippet = format!(
                        "score={score}, answers={answers} ({status}) [{}]",
                        tags.join(", ")
                    );
                    Some(WebSearchResultItem::basic(
                        title,
                        url,
                        snippet,
                        Some("stackexchange".into()),
                    ))
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 7. arXiv Atom API (XML FSM, zero-key) ──────────────────────────────────

struct ArxivConnector;

#[async_trait]
impl SearchConnector for ArxivConnector {
    fn id(&self) -> &'static str {
        "arxiv"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let max_results = ctx.limit.min(8).to_string();
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_SCIENCE_API_STOPWORDS, 5);
        let terms: Vec<String> = clean_q
            .split_whitespace()
            .filter(|w| w.len() >= 2)
            .map(|w| format!("all:{w}"))
            .collect();
        let search_query = match terms.is_empty() {
            true => format!("all:{}", ctx.query),
            false => terms.join(" AND "),
        };
        let resp = client
            .get(ZSEARCH_ARXIV_API_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .query(&[
                ("search_query", search_query.as_str()),
                ("start", "0"),
                ("max_results", max_results.as_str()),
                ("sortBy", "relevance"),
                ("sortOrder", "descending"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("arxiv failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("arxiv HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let xml = String::from_utf8_lossy(&bytes);
        let entries = parse_atom_entries(&xml, ctx.limit.saturating_add(3));
        Ok(entries
            .into_iter()
            .filter(|e| !e.title.to_ascii_lowercase().contains("paper has been withdrawn"))
            .take(ctx.limit)
            .map(|e| {
                let by = match e.authors.is_empty() {
                    true => String::new(),
                    false => format!("By {} — ", e.authors.join(", ")),
                };
                let mut item = WebSearchResultItem::basic(
                    e.title,
                    e.link,
                    format!("{by}{}", e.summary),
                    Some("arxiv".into()),
                );
                item.published = e.published.map(|p| p.chars().take(10).collect());
                item
            })
            .collect())
    }
}

// ─── 8. CrossRef Works API (JSON, zero-key) ─────────────────────────────────

struct CrossRefConnector;

#[async_trait]
impl SearchConnector for CrossRefConnector {
    fn id(&self) -> &'static str {
        "crossref"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let rows = ctx.limit.min(8).to_string();
        let resp = client
            .get(ZSEARCH_CROSSREF_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("query", ctx.query.as_str()), ("rows", rows.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("crossref failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("crossref HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_crossref_json(&payload, ctx.limit))
    }
}

pub fn parse_crossref_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let title = item
                        .get("title")
                        .and_then(Value::as_array)
                        .and_then(|t| t.first())
                        .and_then(Value::as_str)?
                        .trim();
                    let url = item
                        .get("URL")
                        .and_then(Value::as_str)
                        .map(String::from)
                        .or_else(|| {
                            item.get("DOI")
                                .and_then(Value::as_str)
                                .map(|d| format!("{}{d}", zenko_core::DOI_URL_PREFIX))
                        })?;
                    let journal = item
                        .get("container-title")
                        .and_then(Value::as_array)
                        .and_then(|c| c.first())
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let year = item
                        .get("published")
                        .or_else(|| item.get("created"))
                        .and_then(|p| p.get("date-parts"))
                        .and_then(Value::as_array)
                        .and_then(|a| a.first())
                        .and_then(Value::as_array)
                        .and_then(|parts| parts.first())
                        .and_then(Value::as_i64)
                        .map(|y| y.to_string());
                    let cites = item
                        .get("is-referenced-by-count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let snippet = match journal.is_empty() {
                        true => format!("Peer-reviewed DOI · {cites} citations"),
                        false => format!("{journal} · {cites} citations"),
                    };
                    let mut entry =
                        WebSearchResultItem::basic(title, url, snippet, Some("crossref".into()));
                    entry.published = year;
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 9. Hacker News Algolia API (JSON, zero-key) ────────────────────────────

struct HackerNewsConnector;

#[async_trait]
impl SearchConnector for HackerNewsConnector {
    fn id(&self) -> &'static str {
        "hackernews"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let hits = ctx.limit.min(10).to_string();
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 6);
        let q = match clean_q.is_empty() {
            true => ctx.query.as_str(),
            false => clean_q.as_str(),
        };
        let mut params: Vec<(&str, String)> = vec![
            ("query", q.to_string()),
            ("tags", "story".to_string()),
            ("hitsPerPage", hits),
        ];
        // Algolia defaults to strict AND; for multi-word (3+) natural-language queries, pass
        // `optionalWords` so stories matching the highest subset of keywords rank first instead
        // of returning zero results when no single HN headline contains every word.
        if q.split_whitespace().count() >= 3 {
            params.push(("optionalWords", q.to_string()));
        }
        if let Some(cutoff) = recency_unix_cutoff(ctx.recency, chrono::Utc::now().timestamp()) {
            params.push(("numericFilters", format!("created_at_i>{cutoff}")));
        }
        let resp = client
            .get(ZSEARCH_HN_ALGOLIA_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&params)
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("hackernews failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("hackernews HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_hackernews_json(&payload, ctx.limit))
    }
}

pub fn parse_hackernews_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("hits")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|hit| {
                    let title = hit.get("title").and_then(Value::as_str)?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let obj_id = hit.get("objectID").and_then(Value::as_str).unwrap_or("");
                    let url = hit
                        .get("url")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| format!("{ZSEARCH_HN_ITEM_BASE}{obj_id}"));
                    let points = hit.get("points").and_then(Value::as_u64).unwrap_or(0);
                    let comments = hit.get("num_comments").and_then(Value::as_u64).unwrap_or(0);
                    let snippet = format!("HN: {points} points, {comments} comments");
                    let mut entry =
                        WebSearchResultItem::basic(title, url, snippet, Some("hackernews".into()));
                    entry.published = hit
                        .get("created_at")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(entry)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 10. Google News RSS (XML FSM, zero-key) ────────────────────────────────

struct GoogleNewsRssConnector;

#[async_trait]
impl SearchConnector for GoogleNewsRssConnector {
    fn id(&self) -> &'static str {
        "google_news"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let q = match ctx.recency {
            Some("day") => format!("{} when:1d", ctx.query),
            Some("week") => format!("{} when:7d", ctx.query),
            Some("month") => format!("{} when:30d", ctx.query),
            Some("year") => format!("{} when:1y", ctx.query),
            _ => ctx.query.clone(),
        };
        let resp = client
            .get(ZSEARCH_GOOGLE_NEWS_RSS_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .query(&[
                ("q", q.as_str()),
                ("hl", "en-US"),
                ("gl", "US"),
                ("ceid", "US:en"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("google_news failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "google_news HTTP {}",
                resp.status()
            )));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let xml = String::from_utf8_lossy(&bytes);
        Ok(parse_rss_items(&xml, ctx.limit)
            .into_iter()
            .map(|e| {
                let snip = match (&e.source_name, e.summary.is_empty()) {
                    (Some(src), true) => format!("Source: {src}"),
                    (Some(src), false) => format!("{src} — {}", e.summary),
                    (None, _) => e.summary,
                };
                let mut item =
                    WebSearchResultItem::basic(e.title, e.link, snip, Some("google_news".into()));
                item.published = e.published;
                item
            })
            .collect())
    }
}

// ─── 11. Bing News RSS (XML FSM + Direct URL Unwrap, zero-key) ──────────────

struct BingNewsRssConnector;

#[async_trait]
impl SearchConnector for BingNewsRssConnector {
    fn id(&self) -> &'static str {
        "bing_news"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let resp = client
            .get(ZSEARCH_BING_NEWS_RSS_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .query(&[("q", ctx.query.as_str()), ("format", "rss")])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("bing_news failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("bing_news HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let xml = String::from_utf8_lossy(&bytes);
        Ok(parse_rss_items(&xml, ctx.limit)
            .into_iter()
            .map(|e| {
                let snip = match (&e.source_name, e.summary.is_empty()) {
                    (Some(src), true) => format!("Source: {src}"),
                    (Some(src), false) => format!("{src} — {}", e.summary),
                    (None, _) => e.summary,
                };
                let mut item =
                    WebSearchResultItem::basic(e.title, e.link, snip, Some("bing_news".into()));
                item.published = e.published;
                item
            })
            .collect())
    }
}

// ─── 12. Yahoo Finance Live Quotes + Chart + News (JSON, zero-key) ──────────

struct YahooFinanceConnector;

#[async_trait]
impl SearchConnector for YahooFinanceConnector {
    fn id(&self) -> &'static str {
        "yahoo_finance"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean_q = clean_finance_query(&ctx.query);
        let mut payload = fetch_yahoo_search_payload(client, &clean_q).await?;
        let has_quotes = payload
            .get("quotes")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if !has_quotes {
            let tokens: Vec<&str> = clean_q.split_whitespace().collect();
            let fallback_query: Option<String> = if tokens.len() >= 2 {
                Some(format!("{} {}", tokens[0], tokens[1]))
            } else {
                None
            };
            if let Some(fb) = fallback_query
                && fb != clean_q
                && let Ok(fallback_payload) = fetch_yahoo_search_payload(client, &fb).await
            {
                payload = fallback_payload;
            }
        }
        let mut results = parse_yahoo_finance_json(&payload, ctx.limit);

        // Enrich top matched equity symbol with live Yahoo Chart quote metadata (price, 52W range, % change)
        if let Some(top_symbol) = extract_top_yahoo_symbol(&payload, &ctx.query)
            && let Ok(Some(live_summary)) = fetch_yahoo_chart_quote(client, &top_symbol).await
            && let Some(first) = results.first_mut()
        {
            first.snippet = match first.snippet.is_empty() {
                true => live_summary,
                false => format!("{live_summary} | {}", first.snippet),
            };
        }
        Ok(results)
    }
}

async fn fetch_yahoo_search_payload(client: &Client, query: &str) -> Result<Value> {
    let resp = client
        .get(ZSEARCH_YAHOO_FINANCE_SEARCH_URL)
        .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
        .header("Accept", "application/json")
        .query(&[
            ("q", query),
            ("quotesCount", "5"),
            ("newsCount", "6"),
            ("enableFuzzyQuery", "false"),
        ])
        .send()
        .await
        .map_err(|e| ZenkoError::Tool(format!("yahoo_finance failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(ZenkoError::Tool(format!(
            "yahoo_finance HTTP {}",
            resp.status()
        )));
    }
    let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn strip_api_stopwords(raw: &str, stopwords: &[&str], max_terms: usize) -> String {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut filtered: Vec<&str> = Vec::new();
    for w in raw.split_whitespace() {
        let clean = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        let lw = clean.to_ascii_lowercase();
        if lw.is_empty() || stopwords.contains(&lw.as_str()) {
            continue;
        }
        if seen.insert(lw) {
            filtered.push(clean);
            if filtered.len() >= max_terms.max(1) {
                break;
            }
        }
    }
    match filtered.is_empty() {
        true => raw.trim().to_string(),
        false => filtered.join(" "),
    }
}

/// Builds a high-precision GitHub repository search query (zero regex):
/// - Preserves explicit GitHub qualifiers (`language:rust`, `org:tokio-rs`) untouched.
/// - For multi-entity comparison queries naming `>= 2` branded/proper-noun projects (e.g.
///   `SearXNG Meilisearch Typesense` or `Elasticsearch OpenSearch Vespa Solr`), emits a native
///   GitHub `OR` query (capped at 5 terms / 4 `OR` operators) instead of strict `AND` that
///   would match zero repositories.
/// - Otherwise strips generic filler stopwords and keeps up to 5 meaningful terms for GitHub's
///   native best-match BM25 + popularity ranker.
pub fn build_github_search_query(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.split_whitespace().any(|w| w.contains(':')) {
        return trimmed.to_string();
    }

    let mut has_comparison_cue = false;
    let mut seen_brand: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut branded: Vec<&str> = Vec::new();
    let mut seen_all: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut general: Vec<&str> = Vec::new();

    for (idx, w) in trimmed.split_whitespace().enumerate() {
        let clean = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        let lw = clean.to_ascii_lowercase();
        if lw.is_empty() {
            continue;
        }
        if ZSEARCH_COMPARISON_CUES.contains(&lw.as_str()) {
            has_comparison_cue = true;
        }
        if ZSEARCH_CODE_API_STOPWORDS.contains(&lw.as_str()) {
            continue;
        }
        if seen_all.insert(lw.clone()) && general.len() < 5 {
            general.push(clean);
        }
        let has_inner_upper = clean.chars().skip(1).any(|c| c.is_ascii_uppercase());
        let is_non_initial_cap = idx > 0
            && clean
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase());
        let has_alnum_mix = clean.chars().any(|c| c.is_ascii_digit())
            && clean.chars().any(|c| c.is_ascii_alphabetic());
        if (has_inner_upper || is_non_initial_cap || has_alnum_mix)
            && clean.len() >= 4
            && seen_brand.insert(lw)
            && branded.len() < 5
        {
            branded.push(clean);
        }
    }

    if branded.len() >= 2 && (has_comparison_cue || general.len() >= 4) {
        return branded.join(" OR ");
    }
    match general.is_empty() {
        true => trimmed.to_string(),
        false => general.join(" "),
    }
}

fn clean_finance_query(raw: &str) -> String {
    strip_api_stopwords(raw, ZSEARCH_FINANCE_API_STOPWORDS, 4)
}

fn extract_top_yahoo_symbol(payload: &Value, original_query: &str) -> Option<String> {
    let quotes = payload.get("quotes")?.as_array()?;
    let lower_q = original_query.to_ascii_lowercase();
    let prefer_india = lower_q.contains("india") || lower_q.contains("nse") || lower_q.contains("bse");
    if prefer_india
        && let Some(sym) = quotes.iter().find_map(|q| {
            let s = q.get("symbol").and_then(Value::as_str)?;
            match s.ends_with(".NS") || s.ends_with(".BO") {
                true => Some(s.to_string()),
                false => None,
            }
        })
    {
        return Some(sym);
    }
    quotes
        .iter()
        .find_map(|q| q.get("symbol").and_then(Value::as_str).map(String::from))
}

async fn fetch_yahoo_chart_quote(client: &Client, symbol: &str) -> Result<Option<String>> {
    let url = format!("{ZSEARCH_YAHOO_FINANCE_CHART_URL}/{symbol}");
    let resp = client
        .get(&url)
        .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
        .header("Accept", "application/json")
        .query(&[("range", "1d"), ("interval", "1d")])
        .send()
        .await
        .map_err(|e| ZenkoError::Tool(format!("yahoo chart failed: {e}")))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let bytes = read_capped_bytes(resp, 128 * 1024).await?;
    let payload: Value = serde_json::from_slice(&bytes)?;
    Ok(parse_yahoo_chart_meta(&payload))
}

pub fn parse_yahoo_chart_meta(payload: &Value) -> Option<String> {
    let meta = payload
        .get("chart")?
        .get("result")?
        .as_array()?
        .first()?
        .get("meta")?;
    let price = meta.get("regularMarketPrice").and_then(Value::as_f64)?;
    let currency = meta.get("currency").and_then(Value::as_str).unwrap_or("");
    let exchange = meta.get("exchangeName").and_then(Value::as_str).unwrap_or("");
    let prev = meta
        .get("regularMarketPreviousClose")
        .or_else(|| meta.get("previousClose"))
        .or_else(|| meta.get("chartPreviousClose"))
        .and_then(Value::as_f64);
    let hi52 = meta.get("fiftyTwoWeekHigh").and_then(Value::as_f64);
    let lo52 = meta.get("fiftyTwoWeekLow").and_then(Value::as_f64);

    let mut parts = vec![format!("Price: {currency} {price:.2} ({exchange})")];
    if let Some(p) = prev
        && p > 0.0
    {
        let diff = price - p;
        let pct = (diff / p) * 100.0;
        let sign = match diff >= 0.0 {
            true => "+",
            false => "",
        };
        parts.push(format!("Change: {sign}{diff:.2} ({sign}{pct:.2}%)"));
    }
    if let (Some(lo), Some(hi)) = (lo52, hi52) {
        parts.push(format!("52W: {lo:.2}–{hi:.2}"));
    }
    Some(parts.join(" · "))
}

pub fn parse_yahoo_finance_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    let mut out = Vec::new();
    if let Some(quotes) = payload.get("quotes").and_then(Value::as_array) {
        // Deduplicate dual-listed equities (e.g. CUPID.NS + CUPID.BO) by company name so
        // `read_top` covers BOTH the primary exchange quote AND live financial news!
        let mut seen_companies: std::collections::HashSet<String> = std::collections::HashSet::new();
        for q in quotes {
            if out.len() >= 2 {
                break;
            }
            let Some(symbol) = q.get("symbol").and_then(Value::as_str) else {
                continue;
            };
            let name = q
                .get("longname")
                .or_else(|| q.get("shortname"))
                .and_then(Value::as_str)
                .unwrap_or(symbol);
            let company_key = name.trim().to_ascii_lowercase();
            if !seen_companies.insert(company_key) {
                continue;
            }
            let exch = q
                .get("exchDisp")
                .or_else(|| q.get("exchange"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let sector = q.get("sectorDisp").or_else(|| q.get("sector")).and_then(Value::as_str).unwrap_or("");
            let industry = q.get("industryDisp").or_else(|| q.get("industry")).and_then(Value::as_str).unwrap_or("");
            let snippet = [exch, sector, industry]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let url = format!("{ZSEARCH_YAHOO_FINANCE_QUOTE_BASE}{symbol}/");
            out.push(WebSearchResultItem::basic(
                format!("{name} ({symbol})"),
                url,
                snippet,
                Some("yahoo_finance".into()),
            ));
        }
    }
    if let Some(news) = payload.get("news").and_then(Value::as_array) {
        for n in news {
            if out.len() >= limit {
                break;
            }
            let Some(title) = n.get("title").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = n.get("link").and_then(Value::as_str) else {
                continue;
            };
            let pub_name = n.get("publisher").and_then(Value::as_str).unwrap_or("Yahoo Finance");
            out.push(WebSearchResultItem::basic(
                title,
                url,
                format!("Publisher: {pub_name}"),
                Some("yahoo_finance".into()),
            ));
        }
    }
    out.truncate(limit);
    out
}

// ─── 13-15. Optional Keyed / Self-Hosted Connectors (SearXNG, Tavily, Brave) ─

struct SearxngConnector;

#[async_trait]
impl SearchConnector for SearxngConnector {
    fn id(&self) -> &'static str {
        "searxng"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        self.search_full(client, ctx).await.map(|o| o.items)
    }

    async fn search_full(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<ConnectorOutput> {
        let replicas = split_searxng_replicas(&ctx.config.searxng_url);
        if replicas.is_empty() {
            return Err(ZenkoError::Config("searxng_url is empty".into()));
        }
        let pageno_str = ctx.pageno.max(1).to_string();
        let safe_str = ctx.safesearch.map(|s| s.min(2).to_string());
        let searx_category = map_searxng_category(ctx.category);
        let passthrough_engines: Vec<&str> = ctx
            .explicit_engines
            .iter()
            .map(String::as_str)
            .filter(|e| !e.eq_ignore_ascii_case("searxng"))
            .collect();
        let engines_csv = passthrough_engines.join(",");

        let mut params: Vec<(&str, &str)> = vec![
            ("q", ctx.domain_scoped_query.as_str()),
            ("format", "json"),
            ("categories", searx_category),
            ("pageno", pageno_str.as_str()),
        ];
        if let Some(tr) = ctx.recency {
            params.push(("time_range", tr));
        }
        if let Some(ref lang) = ctx.language
            && !lang.trim().is_empty()
        {
            params.push(("language", lang.trim()));
        }
        if let Some(ref ss) = safe_str {
            params.push(("safesearch", ss.as_str()));
        }
        if !engines_csv.is_empty() {
            params.push(("engines", engines_csv.as_str()));
        }

        let mut last_err: Option<ZenkoError> = None;
        for base in &replicas {
            let endpoint = format!("{base}/search");
            if !ctx.config.allow_private_searxng {
                if let Err(e) = verify_url_safe(&endpoint).await {
                    last_err = Some(e);
                    continue;
                }
            }
            let resp = match client
                .get(&endpoint)
                .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
                .query(&params)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(ZenkoError::Tool(format!("searxng ({base}) failed: {e}")));
                    continue;
                }
            };
            if let Err(e) = check_http_status("searxng", &resp) {
                last_err = Some(e);
                continue;
            }
            let bytes = match read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await {
                Ok(b) => b,
                Err(e) => {
                    last_err = Some(e);
                    continue;
                }
            };
            let payload: Value = match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(e) => {
                    last_err = Some(ZenkoError::Tool(format!("searxng ({base}) invalid JSON: {e}")));
                    continue;
                }
            };
            let parsed = parse_searxng_full_json(&payload, ctx.limit);
            if !parsed.items.is_empty() || !parsed.answers.is_empty() || !parsed.infoboxes.is_empty() {
                return Ok(ConnectorOutput {
                    items: parsed.items,
                    answers: parsed.answers,
                    infoboxes: parsed.infoboxes,
                    suggestions: parsed.suggestions,
                });
            }
            last_err = Some(ZenkoError::Tool(format!("searxng ({base}) returned 0 results")));
        }

        Err(last_err.unwrap_or_else(|| ZenkoError::Tool("all searxng replicas failed".into())))
    }
}

fn map_searxng_category(cat: ZSearchCategory) -> &'static str {
    match cat {
        ZSearchCategory::Auto | ZSearchCategory::General | ZSearchCategory::Finance => "general",
        ZSearchCategory::It => "it",
        ZSearchCategory::Science => "science",
        ZSearchCategory::News => "news",
        ZSearchCategory::Videos => "videos",
    }
}

// ─── 13. PyPI JSON API (zero-key Python package metadata) ───────────────────

struct PyPiConnector;

#[async_trait]
impl SearchConnector for PyPiConnector {
    fn id(&self) -> &'static str {
        "pypi"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 3);
        let candidates: Vec<String> = build_pypi_package_candidates(&clean);
        let mut results = Vec::new();

        for pkg in candidates.into_iter().take(ctx.limit.min(3)) {
            let url = format!("{ZSEARCH_PYPI_JSON_BASE}/{}/json", percent_encode_segment(&pkg));
            let Ok(resp) = client
                .get(&url)
                .header("User-Agent", ZSEARCH_API_USER_AGENT)
                .header("Accept", "application/json")
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(bytes) = read_capped_bytes(resp, 256 * 1024).await else {
                continue;
            };
            let Ok(payload) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            if let Some(item) = parse_pypi_json(&payload) {
                results.push(item);
            }
        }
        Ok(results)
    }
}

fn build_pypi_package_candidates(cleaned: &str) -> Vec<String> {
    let tokens: Vec<String> = cleaned
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .to_ascii_lowercase()
        })
        .filter(|w| w.len() >= 2 && w != "python" && w != "pip" && w != "pypi")
        .collect();
    let mut out = Vec::new();
    if tokens.len() >= 2 {
        out.push(tokens[..2].join("-"));
    }
    for tok in tokens {
        if !out.contains(&tok) {
            out.push(tok);
        }
    }
    out
}

pub fn parse_pypi_json(payload: &Value) -> Option<WebSearchResultItem> {
    let info = payload.get("info")?;
    let name = info.get("name").and_then(Value::as_str)?.trim();
    if name.is_empty() {
        return None;
    }
    let version = info.get("version").and_then(Value::as_str).unwrap_or("").trim();
    let summary = info.get("summary").and_then(Value::as_str).unwrap_or("").trim();
    let req_py = info
        .get("requires_python")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let url = info
        .get("package_url")
        .or_else(|| info.get("project_url"))
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("http"))
        .map(String::from)
        .unwrap_or_else(|| format!("{}{name}/", zenko_core::PYPI_PROJECT_URL_PREFIX));
    let title = match version.is_empty() {
        true => format!("{name} — PyPI"),
        false => format!("{name} {version} — PyPI"),
    };
    let mut snippet = summary.to_string();
    if !req_py.is_empty() {
        if !snippet.is_empty() {
            snippet.push_str(" · ");
        }
        snippet.push_str(&format!("Python {req_py}"));
    }
    Some(WebSearchResultItem::basic(
        title,
        url,
        snippet,
        Some("pypi".into()),
    ))
}

// ─── 14. Semantic Scholar Graph API (zero-key academic citations) ───────────

struct SemanticScholarConnector;

#[async_trait]
impl SearchConnector for SemanticScholarConnector {
    fn id(&self) -> &'static str {
        "semantic_scholar"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_SCIENCE_API_STOPWORDS, 8);
        let lim = ctx.limit.min(8).to_string();
        let offset = (ctx.pageno.saturating_sub(1) * ctx.limit.min(8)).to_string();
        let resp = client
            .get(ZSEARCH_SEMANTIC_SCHOLAR_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("query", clean_q.as_str()),
                ("limit", lim.as_str()),
                ("offset", offset.as_str()),
                ("fields", "title,url,abstract,year,citationCount,authors"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("semantic_scholar failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "semantic_scholar HTTP {}",
                resp.status()
            )));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_semantic_scholar_json(&payload, ctx.limit))
    }
}

pub fn parse_semantic_scholar_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let title = p.get("title").and_then(Value::as_str)?.trim();
                    let url = p.get("url").and_then(Value::as_str)?.trim();
                    if title.is_empty() || url.is_empty() {
                        return None;
                    }
                    let year = p.get("year").and_then(Value::as_u64);
                    let cites = p.get("citationCount").and_then(Value::as_u64).unwrap_or(0);
                    let authors: Vec<&str> = p
                        .get("authors")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|au| au.get("name").and_then(Value::as_str))
                                .take(3)
                                .collect()
                        })
                        .unwrap_or_default();
                    let abs = p
                        .get("abstract")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let clipped_abs = match abs.len() > 220 {
                        true => format!("{}…", &abs[..abs.floor_char_boundary(219)]),
                        false => abs,
                    };
                    let mut meta = vec![format!("citations={cites}")];
                    if !authors.is_empty() {
                        meta.push(authors.join(", "));
                    }
                    let snippet = match clipped_abs.is_empty() {
                        true => meta.join(" · "),
                        false => format!("{} — {clipped_abs}", meta.join(" · ")),
                    };
                    let mut item = WebSearchResultItem::basic(
                        title,
                        url,
                        snippet,
                        Some("semantic_scholar".into()),
                    );
                    item.published = year.map(|y| y.to_string());
                    Some(item)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 15. PubMed NCBI E-Utilities API (zero-key biomedical literature) ───────

struct PubMedConnector;

#[async_trait]
impl SearchConnector for PubMedConnector {
    fn id(&self) -> &'static str {
        "pubmed"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean_q = strip_api_stopwords(&ctx.query, ZSEARCH_SCIENCE_API_STOPWORDS, 8);
        let lim = ctx.limit.min(8).to_string();
        let retstart = (ctx.pageno.saturating_sub(1) * ctx.limit.min(8)).to_string();
        let search_resp = client
            .get(ZSEARCH_PUBMED_ESEARCH_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .query(&[
                ("db", "pubmed"),
                ("retmode", "json"),
                ("retmax", lim.as_str()),
                ("retstart", retstart.as_str()),
                ("term", clean_q.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("pubmed esearch failed: {e}")))?;
        if !search_resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "pubmed esearch HTTP {}",
                search_resp.status()
            )));
        }
        let search_bytes = read_capped_bytes(search_resp, 256 * 1024).await?;
        let search_val: Value = serde_json::from_slice(&search_bytes)?;
        let ids: Vec<String> = search_val
            .get("esearchresult")
            .and_then(|r| r.get("idlist"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .take(ctx.limit.min(8))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let id_csv = ids.join(",");
        let sum_resp = client
            .get(ZSEARCH_PUBMED_ESUMMARY_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .query(&[("db", "pubmed"), ("retmode", "json"), ("id", id_csv.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("pubmed esummary failed: {e}")))?;
        if !sum_resp.status().is_success() {
            return Err(ZenkoError::Tool(format!(
                "pubmed esummary HTTP {}",
                sum_resp.status()
            )));
        }
        let sum_bytes = read_capped_bytes(sum_resp, WEB_SEARCH_MAX_BYTES).await?;
        let sum_val: Value = serde_json::from_slice(&sum_bytes)?;
        Ok(parse_pubmed_esummary_json(&sum_val, &ids, ctx.limit))
    }
}

pub fn parse_pubmed_esummary_json(
    payload: &Value,
    ordered_ids: &[String],
    limit: usize,
) -> Vec<WebSearchResultItem> {
    let Some(res_obj) = payload.get("result").and_then(Value::as_object) else {
        return Vec::new();
    };
    ordered_ids
        .iter()
        .filter_map(|pmid| {
            let entry = res_obj.get(pmid)?;
            let title = entry.get("title").and_then(Value::as_str)?.trim();
            if title.is_empty() {
                return None;
            }
            let journal = entry
                .get("fulljournalname")
                .or_else(|| entry.get("source"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let pubdate = entry
                .get("pubdate")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let authors: Vec<&str> = entry
                .get("authors")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|au| au.get("name").and_then(Value::as_str))
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            let snippet = [journal, &authors.join(", ")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let mut item = WebSearchResultItem::basic(
                title,
                format!("{ZSEARCH_PUBMED_ARTICLE_BASE}/{pmid}/"),
                snippet,
                Some("pubmed".into()),
            );
            if !pubdate.is_empty() {
                item.published = Some(pubdate.to_string());
            }
            Some(item)
        })
        .take(limit)
        .collect()
}

struct TavilyConnector;

#[async_trait]
impl SearchConnector for TavilyConnector {
    fn id(&self) -> &'static str {
        "tavily"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let key = ctx
            .tavily_key
            .as_deref()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| ZenkoError::Config("missing Tavily API key".into()))?;
        let mut body = json!({
            "api_key": key,
            "query": ctx.query,
            "max_results": ctx.limit,
            "include_answer": false
        });
        if !ctx.allowed_domains.is_empty() {
            body["include_domains"] = json!(ctx.allowed_domains);
        }
        if !ctx.blocked_domains.is_empty() {
            body["exclude_domains"] = json!(ctx.blocked_domains);
        }
        if let Some(tr) = ctx.recency {
            body["time_range"] = json!(tr);
        }
        let resp = client
            .post(WEB_SEARCH_TAVILY_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .json(&body)
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("tavily failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("tavily HTTP {}", resp.status())));
        }
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_tavily_json(&payload, ctx.limit))
    }
}

struct BraveConnector;

#[async_trait]
impl SearchConnector for BraveConnector {
    fn id(&self) -> &'static str {
        "brave"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let key = ctx
            .brave_key
            .as_deref()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| ZenkoError::Config("missing Brave API key".into()))?;
        let count = ctx.limit.to_string();
        let mut params: Vec<(&str, &str)> = vec![
            ("q", ctx.domain_scoped_query.as_str()),
            ("count", count.as_str()),
        ];
        if let Some(tr) = ctx.recency {
            let freshness = match tr {
                "day" => "pd",
                "week" => "pw",
                "month" => "pm",
                _ => "py",
            };
            params.push(("freshness", freshness));
        }
        let resp = client
            .get(WEB_SEARCH_BRAVE_URL)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .header("Accept", "application/json")
            .header("X-Subscription-Token", key)
            .query(&params)
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("brave failed: {e}")))?;
        check_http_status("brave", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_brave_json(&payload, ctx.limit))
    }
}

// ─── 18. DuckDuckGo Instant Answer API (zero-key Answers, Infoboxes & Links) ─

struct DdgInstantConnector;

#[async_trait]
impl SearchConnector for DdgInstantConnector {
    fn id(&self) -> &'static str {
        "ddg_instant"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        self.search_full(client, ctx).await.map(|o| o.items)
    }

    async fn search_full(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<ConnectorOutput> {
        let resp = client
            .get(ZSEARCH_DDG_INSTANT_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("q", ctx.query.as_str()),
                ("format", "json"),
                ("no_html", "1"),
                ("skip_disambig", "1"),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("ddg_instant failed: {e}")))?;
        check_http_status("ddg_instant", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_ddg_instant_json(&payload, ctx.limit))
    }
}

pub fn parse_ddg_instant_json(payload: &Value, limit: usize) -> ConnectorOutput {
    let mut out = ConnectorOutput::default();
    let heading = payload
        .get("Heading")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    for key in ["Answer", "Definition", "AbstractText"] {
        if let Some(txt) = payload.get(key).and_then(Value::as_str).map(str::trim)
            && !txt.is_empty()
        {
            let clean = collapse_ws(txt);
            if !out.answers.contains(&clean) && out.answers.len() < 3 {
                out.answers.push(clean);
            }
        }
    }

    // Structured infobox facts (mirrors SearXNG infoboxes with zero SearXNG server).
    if let Some(content) = payload
        .get("Infobox")
        .and_then(|ib| ib.get("content"))
        .and_then(Value::as_array)
    {
        let mut facts: Vec<String> = Vec::new();
        for row in content.iter().take(6) {
            let label = row.get("label").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let val = row.get("value").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if !label.is_empty() && !val.is_empty() && val.len() <= 80 {
                facts.push(format!("{label}: {val}"));
            }
        }
        if !facts.is_empty() {
            let title = match heading.is_empty() {
                true => "Infobox",
                false => heading,
            };
            out.infoboxes.push(format!("{title} — {}", facts.join(" | ")));
        }
    }

    let mut push_item = |title: String, url: String, snippet: String| {
        if out.items.len() >= limit || url.is_empty() {
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        if out.items.iter().any(|existing| existing.url == url) {
            return;
        }
        out.items.push(WebSearchResultItem::basic(
            collapse_ws(&title),
            url,
            collapse_ws(&snippet),
            Some("ddg_instant".into()),
        ));
    };

    if let Some(official) = payload
        .get("OfficialWebsite")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| !u.is_empty())
    {
        let title = match heading.is_empty() {
            true => official.to_string(),
            false => format!("{heading} (Official Website)"),
        };
        let snip = payload
            .get("AbstractText")
            .and_then(Value::as_str)
            .unwrap_or("Official website")
            .to_string();
        push_item(title, official.to_string(), snip);
    }

    if let Some(abs_url) = payload
        .get("AbstractURL")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| !u.is_empty())
    {
        let title = match heading.is_empty() {
            true => abs_url.to_string(),
            false => heading.to_string(),
        };
        let snip = payload
            .get("AbstractText")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        push_item(title, abs_url.to_string(), snip);
    }

    let collect_topic = |entry: &Value, sink: &mut Vec<(String, String, String)>| {
        let Some(url) = entry.get("FirstURL").and_then(Value::as_str).map(str::trim) else {
            return;
        };
        let text = entry.get("Text").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if url.is_empty() || text.is_empty() {
            return;
        }
        let (title, snip) = match text.split_once(" - ") {
            Some((t, s)) => (t.to_string(), s.to_string()),
            None => (text.chars().take(90).collect(), text.to_string()),
        };
        sink.push((title, url.to_string(), snip));
    };

    let mut topic_rows: Vec<(String, String, String)> = Vec::new();
    for arr_key in ["Results", "RelatedTopics"] {
        if let Some(arr) = payload.get(arr_key).and_then(Value::as_array) {
            for entry in arr {
                if let Some(sub) = entry.get("Topics").and_then(Value::as_array) {
                    for nested in sub {
                        collect_topic(nested, &mut topic_rows);
                    }
                } else {
                    collect_topic(entry, &mut topic_rows);
                }
            }
        }
    }
    for (t, u, s) in topic_rows {
        push_item(t, u, s);
    }
    out
}

// ─── 19. OpenAlex Academic Works API (zero-key, 250M+ scientific works) ─────

struct OpenAlexConnector;

#[async_trait]
impl SearchConnector for OpenAlexConnector {
    fn id(&self) -> &'static str {
        "openalex"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean = strip_api_stopwords(&ctx.query, ZSEARCH_SCIENCE_API_STOPWORDS, 5);
        let q = match clean.is_empty() {
            true => ctx.query.as_str(),
            false => clean.as_str(),
        };
        let per_page = ctx.limit.min(10).to_string();
        let page = ctx.pageno.max(1).to_string();
        let resp = client
            .get(ZSEARCH_OPENALEX_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("search", q),
                ("per-page", per_page.as_str()),
                ("page", page.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("openalex failed: {e}")))?;
        check_http_status("openalex", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_openalex_json(&payload, ctx.limit))
    }
}

pub fn parse_openalex_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|w| {
                    let title = w.get("title").and_then(Value::as_str)?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let primary = w.get("primary_location");
                    let url = primary
                        .and_then(|p| p.get("landing_page_url"))
                        .and_then(Value::as_str)
                        .or_else(|| w.get("doi").and_then(Value::as_str))
                        .or_else(|| w.get("id").and_then(Value::as_str))?
                        .trim();
                    if url.is_empty() {
                        return None;
                    }
                    let year = w.get("publication_year").and_then(Value::as_u64);
                    let cites = w.get("cited_by_count").and_then(Value::as_u64).unwrap_or(0);
                    let venue = primary
                        .and_then(|p| p.get("source"))
                        .and_then(|s| s.get("display_name"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let mut meta = Vec::new();
                    if let Some(y) = year {
                        meta.push(format!("{y}"));
                    }
                    if cites > 0 {
                        meta.push(format!("{cites} citations"));
                    }
                    if let Some(v) = venue {
                        meta.push(v.to_string());
                    }
                    let mut item = WebSearchResultItem::basic(
                        collapse_ws(title),
                        url.to_string(),
                        meta.join(" · "),
                        Some("openalex".into()),
                    );
                    item.published = year.map(|y| y.to_string());
                    Some(item)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 20. GitLab Public Projects API (zero-key open-source repos) ────────────

struct GitLabConnector;

#[async_trait]
impl SearchConnector for GitLabConnector {
    fn id(&self) -> &'static str {
        "gitlab"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 4);
        let q = match clean.is_empty() {
            true => ctx.query.as_str(),
            false => clean.as_str(),
        };
        let per_page = ctx.limit.min(10).to_string();
        let page = ctx.pageno.max(1).to_string();
        let resp = client
            .get(ZSEARCH_GITLAB_PROJECTS_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("search", q),
                ("order_by", "star_count"),
                ("sort", "desc"),
                ("simple", "true"),
                ("per_page", per_page.as_str()),
                ("page", page.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("gitlab failed: {e}")))?;
        check_http_status("gitlab", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_gitlab_json(&payload, ctx.limit))
    }
}

pub fn parse_gitlab_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    let mut rows: Vec<(u64, WebSearchResultItem)> = payload
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let name = p
                        .get("name_with_namespace")
                        .or_else(|| p.get("path_with_namespace"))
                        .and_then(Value::as_str)?
                        .trim();
                    let url = p.get("web_url").and_then(Value::as_str)?.trim();
                    if name.is_empty()
                        || url.is_empty()
                        || name.to_ascii_lowercase().contains("deletion_scheduled")
                    {
                        return None;
                    }
                    let stars = p.get("star_count").and_then(Value::as_u64).unwrap_or(0);
                    let desc = p
                        .get("description")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let snippet = match (stars > 0, desc.is_empty()) {
                        (true, false) => format!("★ {stars} · {desc}"),
                        (true, true) => format!("★ {stars} · GitLab repository"),
                        (false, false) => desc,
                        (false, true) => "GitLab repository".to_string(),
                    };
                    let mut item = WebSearchResultItem::basic(
                        collapse_ws(name),
                        url.to_string(),
                        snippet,
                        Some("gitlab".into()),
                    );
                    item.published = p
                        .get("last_activity_at")
                        .and_then(Value::as_str)
                        .and_then(|s| s.get(..10))
                        .map(String::from);
                    Some((stars, item))
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().take(limit).map(|(_, item)| item).collect()
}

// ─── 21. Docker Hub Repositories API (zero-key container images) ────────────

struct DockerHubConnector;

#[async_trait]
impl SearchConnector for DockerHubConnector {
    fn id(&self) -> &'static str {
        "dockerhub"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let clean = strip_api_stopwords(&ctx.query, ZSEARCH_CODE_API_STOPWORDS, 3);
        let q = match clean.is_empty() {
            true => ctx.query.as_str(),
            false => clean.as_str(),
        };
        let page_size = ctx.limit.min(10).to_string();
        let page = ctx.pageno.max(1).to_string();
        let resp = client
            .get(ZSEARCH_DOCKERHUB_SEARCH_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("query", q),
                ("page_size", page_size.as_str()),
                ("page", page.as_str()),
            ])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("dockerhub failed: {e}")))?;
        check_http_status("dockerhub", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_dockerhub_json(&payload, ctx.limit))
    }
}

pub fn parse_dockerhub_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    let repo_name = r.get("repo_name").and_then(Value::as_str)?.trim();
                    if repo_name.is_empty() {
                        return None;
                    }
                    let is_official = r
                        .get("is_official")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let url = match is_official || !repo_name.contains('/') {
                        true => format!("{ZSEARCH_DOCKERHUB_OFFICIAL_BASE}{repo_name}"),
                        false => format!("{ZSEARCH_DOCKERHUB_REPO_BASE}{repo_name}"),
                    };
                    let stars = r.get("star_count").and_then(Value::as_u64).unwrap_or(0);
                    let desc = r
                        .get("short_description")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let badge = match is_official {
                        true => "Official · ",
                        false => "",
                    };
                    let snippet = match desc.is_empty() {
                        true => format!("{badge}★ {stars} · Docker Hub image"),
                        false => format!("{badge}★ {stars} · {desc}"),
                    };
                    Some(WebSearchResultItem::basic(
                        format!("docker:{repo_name}"),
                        url,
                        snippet,
                        Some("dockerhub".into()),
                    ))
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 20. Reddit Discussions (Direct JSON -> Zero-Key Domain-Scoped Fallback) ─

/// Shared zero-key domain-scoped web fallback (DuckDuckGo -> Bing Web) used when
/// direct social endpoints return 401/403 on unauthenticated or datacenter egress.
async fn search_domain_scoped_web_fallback(
    client: &Client,
    ctx: &SearchQueryCtx,
    site_scope: &str,
    engine_tag: &'static str,
) -> Result<Vec<WebSearchResultItem>> {
    let mut scoped = ctx.clone();
    scoped.domain_scoped_query = format!("site:{site_scope} {}", ctx.query);
    let mut items = BingWebConnector
        .search(client, &scoped)
        .await
        .unwrap_or_default();
    if items.is_empty() {
        items = DuckDuckGoConnector
            .search(client, &scoped)
            .await
            .unwrap_or_default();
    }
    // Some web indices return zero hits when `site:` is combined with strict recency filter tags;
    // relax recency once on fallback so real discussions still surface cleanly.
    if items.is_empty() && scoped.recency.is_some() {
        scoped.recency = None;
        items = BingWebConnector
            .search(client, &scoped)
            .await
            .unwrap_or_default();
        if items.is_empty() {
            items = DuckDuckGoConnector
                .search(client, &scoped)
                .await
                .unwrap_or_default();
        }
    }
    let host_needle = site_scope.split('/').next().unwrap_or(site_scope);
    let filtered: Vec<WebSearchResultItem> = items
        .into_iter()
        .filter(|it| it.url.to_ascii_lowercase().contains(host_needle))
        .map(|mut it| {
            it.source = Some(engine_tag.to_string());
            it.engines = vec![engine_tag.to_string()];
            if engine_tag == "reddit"
                && let Some(sub) = extract_reddit_subreddit_from_url(&it.url)
                && !it.snippet.contains(&sub)
            {
                it.snippet = match it.snippet.is_empty() {
                    true => sub,
                    false => format!("{sub} — {}", it.snippet),
                };
            }
            it
        })
        .take(ctx.limit)
        .collect();
    Ok(filtered)
}

fn extract_reddit_subreddit_from_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let idx = lower.find("/r/")?;
    let rest = &url[idx + 3..];
    let sub = rest.split(['/', '?', '#']).next()?.trim();
    (!sub.is_empty()).then(|| format!("r/{sub}"))
}

fn recency_unix_cutoff(recency: Option<&str>, now_ts: i64) -> Option<i64> {
    let key = recency?;
    ZSEARCH_RECENCY_WINDOW_SECS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, secs)| now_ts.saturating_sub(*secs))
}

struct RedditConnector;

#[async_trait]
impl SearchConnector for RedditConnector {
    fn id(&self) -> &'static str {
        "reddit"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let lim = ctx.limit.min(12).to_string();
        let t_param = match ctx.recency {
            Some("day") => "day",
            Some("week") => "week",
            Some("month") => "month",
            Some("year") => "year",
            _ => "year",
        };
        let sort = match ctx.recency {
            Some("day" | "week" | "month") => "top",
            _ => "relevance",
        };
        let direct = tokio::time::timeout(
            std::time::Duration::from_secs(ZSEARCH_REDDIT_DIRECT_TIMEOUT_SECS),
            client
                .get(ZSEARCH_REDDIT_SEARCH_URL)
                .header("User-Agent", ZSEARCH_API_USER_AGENT)
                .header("Accept", "application/json")
                .query(&[
                    ("q", ctx.query.as_str()),
                    ("sort", sort),
                    ("t", t_param),
                    ("limit", lim.as_str()),
                    ("raw_json", "1"),
                ])
                .send(),
        )
        .await;

        let direct_err = match direct {
            Ok(Ok(resp)) => match check_http_status("reddit", &resp) {
                Ok(()) => match read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await {
                    Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                        Ok(payload) => {
                            let parsed = parse_reddit_json(&payload, ctx.limit);
                            if !parsed.is_empty() {
                                return Ok(parsed);
                            }
                            None
                        }
                        Err(e) => Some(ZenkoError::Tool(format!("reddit json: {e}"))),
                    },
                    Err(e) => Some(e),
                },
                Err(e) => Some(e),
            },
            Ok(Err(e)) => Some(ZenkoError::Tool(format!("reddit failed: {e}"))),
            Err(_) => Some(ZenkoError::Tool("reddit direct timed out".into())),
        };

        let fallback =
            search_domain_scoped_web_fallback(client, ctx, ZSEARCH_REDDIT_DOMAIN, "reddit").await?;
        match (fallback.is_empty(), direct_err) {
            (false, _) => Ok(fallback),
            (true, Some(e)) => Err(e),
            (true, None) => Ok(Vec::new()),
        }
    }
}

pub fn parse_reddit_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("data")
        .and_then(|d| d.get("children"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|child| {
                    let post = child.get("data")?;
                    let title = post.get("title").and_then(Value::as_str)?.trim();
                    let permalink = post.get("permalink").and_then(Value::as_str)?.trim();
                    if title.is_empty() || permalink.is_empty() {
                        return None;
                    }
                    let url = match permalink.starts_with("http://") || permalink.starts_with("https://") {
                        true => permalink.to_string(),
                        false => format!("{ZSEARCH_REDDIT_BASE}{permalink}"),
                    };
                    let sub = post
                        .get("subreddit_name_prefixed")
                        .and_then(Value::as_str)
                        .map(String::from)
                        .or_else(|| {
                            post.get("subreddit")
                                .and_then(Value::as_str)
                                .map(|s| format!("r/{s}"))
                        })
                        .unwrap_or_else(|| "r/all".into());
                    let score = post.get("score").and_then(Value::as_i64).unwrap_or(0);
                    let comments = post.get("num_comments").and_then(Value::as_u64).unwrap_or(0);
                    let body = post
                        .get("selftext")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .unwrap_or_default();
                    let clipped = match body.len() > 180 {
                        true => format!("{}…", &body[..body.floor_char_boundary(179)]),
                        false => body,
                    };
                    let meta = format!("{sub} · ▲{score} · 💬{comments}");
                    let snippet = match clipped.is_empty() {
                        true => meta,
                        false => format!("{meta} — {clipped}"),
                    };
                    let mut item =
                        WebSearchResultItem::basic(title, url, snippet, Some("reddit".into()));
                    if let Some(ts) = post.get("created_utc").and_then(Value::as_f64)
                        && let Some(dt) = chrono::DateTime::from_timestamp(ts as i64, 0)
                    {
                        item.published = Some(dt.format("%Y-%m-%d").to_string());
                    }
                    Some(item)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 21. Bluesky Public Pulse (ATProto AppView -> Public Mirror -> Web Fallback) ─

struct BlueskyConnector;

#[async_trait]
impl SearchConnector for BlueskyConnector {
    fn id(&self) -> &'static str {
        "bluesky"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let lim = ctx.limit.min(12).to_string();
        let sort = match ctx.recency {
            Some("day") => "latest",
            _ => "top",
        };
        let endpoints = [ZSEARCH_BLUESKY_SEARCH_URL, ZSEARCH_BLUESKY_PUBLIC_SEARCH_URL];
        let mut last_err: Option<ZenkoError> = None;
        for endpoint in endpoints {
            let resp = match client
                .get(endpoint)
                .header("User-Agent", ZSEARCH_API_USER_AGENT)
                .header("Accept", "application/json")
                .query(&[
                    ("q", ctx.query.as_str()),
                    ("limit", lim.as_str()),
                    ("sort", sort),
                ])
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(ZenkoError::Tool(format!("bluesky failed: {e}")));
                    continue;
                }
            };
            if let Err(e) = check_http_status("bluesky", &resp) {
                last_err = Some(e);
                continue;
            }
            let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
            let payload: Value = serde_json::from_slice(&bytes)?;
            let parsed = parse_bluesky_json(&payload, ctx.limit);
            if !parsed.is_empty() {
                return Ok(parsed);
            }
            return Ok(Vec::new());
        }
        let fallback = search_domain_scoped_web_fallback(
            client,
            ctx,
            &format!("{ZSEARCH_BLUESKY_DOMAIN}/profile"),
            "bluesky",
        )
        .await?;
        match (fallback.is_empty(), last_err) {
            (false, _) => Ok(fallback),
            (true, Some(e)) => Err(e),
            (true, None) => Ok(Vec::new()),
        }
    }
}

pub fn parse_bluesky_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    payload
        .get("posts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let handle = p
                        .get("author")
                        .and_then(|a| a.get("handle"))
                        .and_then(Value::as_str)?
                        .trim();
                    let uri = p.get("uri").and_then(Value::as_str)?.trim();
                    let rkey = uri.rsplit('/').next()?.trim();
                    let text = p
                        .get("record")
                        .and_then(|r| r.get("text"))
                        .and_then(Value::as_str)
                        .map(collapse_ws)?;
                    if handle.is_empty() || rkey.is_empty() || text.is_empty() {
                        return None;
                    }
                    let url = format!("{ZSEARCH_BLUESKY_POST_BASE}/{handle}/post/{rkey}");
                    let likes = p.get("likeCount").and_then(Value::as_u64).unwrap_or(0);
                    let reposts = p.get("repostCount").and_then(Value::as_u64).unwrap_or(0);
                    let replies = p.get("replyCount").and_then(Value::as_u64).unwrap_or(0);
                    let short = match text.len() > 96 {
                        true => format!("{}…", &text[..text.floor_char_boundary(95)]),
                        false => text.clone(),
                    };
                    let title = format!("@{handle}: {short}");
                    let clipped = match text.len() > 220 {
                        true => format!("{}…", &text[..text.floor_char_boundary(219)]),
                        false => text,
                    };
                    let snippet = format!("♥{likes} · ↻{reposts} · 💬{replies} — {clipped}");
                    let mut item =
                        WebSearchResultItem::basic(title, url, snippet, Some("bluesky".into()));
                    item.published = p
                        .get("indexedAt")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(10).collect());
                    Some(item)
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

// ─── 22. Polymarket Live Prediction Markets (Gamma Public JSON, zero-key) ───

struct PolymarketConnector;

#[async_trait]
impl SearchConnector for PolymarketConnector {
    fn id(&self) -> &'static str {
        "polymarket"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let resp = client
            .get(ZSEARCH_POLYMARKET_SEARCH_URL)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("q", ctx.query.as_str())])
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("polymarket failed: {e}")))?;
        check_http_status("polymarket", &resp)?;
        let bytes = read_capped_bytes(resp, WEB_SEARCH_MAX_BYTES).await?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_polymarket_json_for_query(&payload, &ctx.query, ctx.limit))
    }
}

fn parse_polymarket_string_vec(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| {
                v.as_str()
                    .map(String::from)
                    .or_else(|| v.as_f64().map(|n| n.to_string()))
            })
            .collect(),
        Some(Value::String(s)) => serde_json::from_str::<Vec<Value>>(s)
            .ok()
            .map(|arr| {
                arr.into_iter()
                    .filter_map(|v| {
                        v.as_str()
                            .map(String::from)
                            .or_else(|| v.as_f64().map(|n| n.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn format_compact_usd(v: f64) -> String {
    if v >= 1_000_000.0 {
        format!("${:.1}M", v / 1_000_000.0)
    } else if v >= 1_000.0 {
        format!("${:.1}K", v / 1_000.0)
    } else {
        format!("${v:.0}")
    }
}

pub fn parse_polymarket_json(payload: &Value, limit: usize) -> Vec<WebSearchResultItem> {
    parse_polymarket_json_for_query(payload, "", limit)
}

/// Active-market & deterministic multi-token lexical relevance filter for Polymarket Gamma events
/// so single-token collisions (e.g. `"Rust"` matching `"Kamala Rust Belt"`) and resolved markets
/// never pollute unrelated tech/news queries.
pub fn parse_polymarket_json_for_query(
    payload: &Value,
    query: &str,
    limit: usize,
) -> Vec<WebSearchResultItem> {
    let events = payload
        .get("events")
        .and_then(Value::as_array)
        .or_else(|| payload.as_array());
    let Some(arr) = events else {
        return Vec::new();
    };
    let query_tokens: Vec<String> = query
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 2)
        .collect();
    let include_closed = query_tokens
        .iter()
        .any(|t| ZSEARCH_HISTORICAL_QUERY_CUES.contains(&t.as_str()));
    let meaningful_tokens: Vec<&str> = query_tokens
        .iter()
        .map(String::as_str)
        .filter(|t| t.len() >= 3 && !ZSEARCH_DECOY_GUARD_STOPWORDS.contains(t))
        .collect();
    let required_matches = match meaningful_tokens.len() {
        0 => 0,
        1 => 1,
        _ => 2,
    };

    arr.iter()
        .filter_map(|ev| {
            let is_closed = ev.get("closed").and_then(Value::as_bool) == Some(true)
                || ev.get("active").and_then(Value::as_bool) == Some(false);
            if is_closed && !include_closed {
                return None;
            }
            let title = ev.get("title").and_then(Value::as_str)?.trim();
            let slug = ev.get("slug").and_then(Value::as_str)?.trim();
            if title.is_empty() || slug.is_empty() {
                return None;
            }
            if required_matches > 0 {
                let hay_words: std::collections::HashSet<String> = format!("{title} {slug}")
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|w| w.len() >= 2)
                    .map(|w| w.to_ascii_lowercase())
                    .collect();
                let matched = meaningful_tokens
                    .iter()
                    .filter(|tok| hay_words.contains(**tok))
                    .count();
                if matched < required_matches {
                    return None;
                }
            }
            let url = format!("{ZSEARCH_POLYMARKET_EVENT_BASE}{slug}");
            let volume = ev
                .get("volume")
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0.0);
            let mut odds_parts: Vec<String> = Vec::new();
            if let Some(markets) = ev.get("markets").and_then(Value::as_array) {
                for m in markets.iter().take(2) {
                    let outcomes = parse_polymarket_string_vec(m.get("outcomes"));
                    let prices = parse_polymarket_string_vec(m.get("outcomePrices"));
                    let q_lbl = m
                        .get("groupItemTitle")
                        .or_else(|| m.get("question"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    let pairs: Vec<String> = outcomes
                        .iter()
                        .zip(prices.iter())
                        .filter_map(|(o, p)| {
                            let prob = p.parse::<f64>().ok()?;
                            Some(format!("{o} {:.0}%", (prob * 100.0).clamp(0.0, 100.0)))
                        })
                        .take(2)
                        .collect();
                    if !pairs.is_empty() {
                        match q_lbl.is_empty() || q_lbl.eq_ignore_ascii_case(title) {
                            true => odds_parts.push(pairs.join(" / ")),
                            false => odds_parts.push(format!("{q_lbl}: {}", pairs.join(" / "))),
                        }
                    }
                }
            }
            let mut meta: Vec<String> = Vec::new();
            if !odds_parts.is_empty() {
                meta.push(odds_parts.join(" | "));
            }
            if volume > 0.0 {
                meta.push(format!("Vol {}", format_compact_usd(volume)));
            }
            let snippet = match meta.is_empty() {
                true => "Polymarket prediction market".into(),
                false => format!("Polymarket · {}", meta.join(" · ")),
            };
            let mut item =
                WebSearchResultItem::basic(title, url, snippet, Some("polymarket".into()));
            item.published = ev
                .get("updatedAt")
                .or_else(|| ev.get("endDate"))
                .and_then(Value::as_str)
                .map(|s| s.chars().take(10).collect());
            Some(item)
        })
        .take(limit)
        .collect()
}

// ─── 23. YouTube Native Search (InnerTube POST JSON primary + HTML FSM fallback; captions via `extract.rs`) ─

struct YouTubeConnector;

#[async_trait]
impl SearchConnector for YouTubeConnector {
    fn id(&self) -> &'static str {
        "youtube"
    }

    async fn search(&self, client: &Client, ctx: &SearchQueryCtx) -> Result<Vec<WebSearchResultItem>> {
        let now_ts = chrono::Utc::now().timestamp();
        let sp = ctx.recency.and_then(|r| {
            ZSEARCH_YOUTUBE_RECENCY_SP_TABLE
                .iter()
                .find(|(k, _)| *k == r)
                .map(|(_, v)| *v)
        });

        let mut body = json!({
            "context": {
                "client": {
                    "clientName": ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_NAME,
                    "clientVersion": ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_VERSION,
                    "hl": "en",
                    "gl": "US"
                }
            },
            "query": ctx.query.as_str(),
        });
        if let (Some(sp_val), Some(obj)) = (sp, body.as_object_mut()) {
            obj.insert("params".into(), json!(sp_val));
        }

        if let Ok(resp) = client
            .post(ZSEARCH_YOUTUBE_INNERTUBE_SEARCH_URL)
            .header("User-Agent", ZSEARCH_WEB_HTML_USER_AGENT)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            && resp.status().is_success()
            && let Ok(bytes) = read_capped_bytes(resp, ZSEARCH_YOUTUBE_MAX_BYTES).await
            && let Ok(root) = serde_json::from_slice::<Value>(&bytes)
        {
            let items = extract_youtube_videos_from_value(&root, ctx.limit, now_ts);
            if !items.is_empty() {
                return Ok(items);
            }
        }

        let mut params: Vec<(&str, &str)> = vec![("search_query", ctx.query.as_str())];
        if let Some(sp_val) = sp {
            params.push(("sp", sp_val));
        }
        let resp = client
            .get(ZSEARCH_YOUTUBE_SEARCH_URL)
            .header("User-Agent", ZSEARCH_WEB_HTML_USER_AGENT)
            .header("Accept", "text/html,application/xhtml+xml")
            .header("Accept-Language", "en-US,en;q=0.9")
            .query(&params)
            .send()
            .await
            .map_err(|e| ZenkoError::Tool(format!("youtube failed: {e}")))?;
        check_http_status("youtube", &resp)?;
        let bytes = read_capped_bytes(resp, ZSEARCH_YOUTUBE_MAX_BYTES).await?;
        let html = String::from_utf8_lossy(&bytes);
        Ok(parse_youtube_search_html_at(&html, ctx.limit, now_ts))
    }
}

/// Deterministic zero-regex relative-date parser converting strings like `"2 weeks ago"`,
/// `"Streamed 3 days ago"`, or `"11 hours ago"` into ISO-8601 `YYYY-MM-DD`.
pub fn parse_relative_time_to_iso_date(text: &str, now_ts: i64) -> Option<String> {
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    for pair in tokens.windows(2) {
        if let Ok(amount) = pair[0].parse::<i64>()
            && let Some((_, unit_secs)) = ZSEARCH_RELATIVE_TIME_UNITS_SECS
                .iter()
                .find(|(u, _)| pair[1].starts_with(u))
            && let Some(dt) =
                chrono::DateTime::from_timestamp(now_ts.saturating_sub(amount.saturating_mul(*unit_secs)), 0)
        {
            return Some(dt.format("%Y-%m-%d").to_string());
        }
    }
    None
}

/// Deterministic zero-regex string-aware balanced-brace JSON object extractor.
fn extract_balanced_json_object(src: &str, start_brace: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    if bytes.get(start_brace).copied() != Some(b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escape = false;
    for (idx, &b) in bytes[start_brace..].iter().enumerate() {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&src[start_brace..=start_brace + idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn yt_text(node: Option<&Value>) -> String {
    let Some(v) = node else {
        return String::new();
    };
    if let Some(s) = v.get("simpleText").and_then(Value::as_str) {
        return collapse_ws(s);
    }
    if let Some(runs) = v.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        return collapse_ws(&joined);
    }
    String::new()
}

pub fn parse_youtube_search_html(html: &str, limit: usize) -> Vec<WebSearchResultItem> {
    parse_youtube_search_html_at(html, limit, chrono::Utc::now().timestamp())
}

pub fn parse_youtube_search_html_at(
    html: &str,
    limit: usize,
    now_ts: i64,
) -> Vec<WebSearchResultItem> {
    let marker_pos = html
        .find("var ytInitialData = ")
        .map(|p| p + "var ytInitialData = ".len())
        .or_else(|| {
            html.find("ytInitialData = ")
                .map(|p| p + "ytInitialData = ".len())
        });
    let Some(pos) = marker_pos else {
        return Vec::new();
    };
    let Some(rel_brace) = html[pos..].find('{') else {
        return Vec::new();
    };
    let Some(json_slice) = extract_balanced_json_object(html, pos + rel_brace) else {
        return Vec::new();
    };
    let Ok(root) = serde_json::from_str::<Value>(json_slice) else {
        return Vec::new();
    };
    extract_youtube_videos_from_value(&root, limit, now_ts)
}

/// Iterative DFS stack walker extracting `videoRenderer` nodes from either YouTube InnerTube JSON
/// or embedded `ytInitialData`, converting relative upload timestamps into ISO-8601 dates.
pub fn extract_youtube_videos_from_value(
    root: &Value,
    limit: usize,
    now_ts: i64,
) -> Vec<WebSearchResultItem> {
    let mut out: Vec<WebSearchResultItem> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut stack: Vec<&Value> = vec![root];

    while let Some(cur) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        match cur {
            Value::Object(map) => {
                if let Some(vr) = map.get("videoRenderer").and_then(Value::as_object) {
                    if let Some(vid) = vr.get("videoId").and_then(Value::as_str)
                        && !vid.is_empty()
                        && seen.insert(vid.to_string())
                    {
                        let title = yt_text(vr.get("title"));
                        if !title.is_empty() {
                            let channel = yt_text(vr.get("ownerText"))
                                .or_fallback(|| yt_text(vr.get("longBylineText")));
                            let len = yt_text(vr.get("lengthText"));
                            let views = yt_text(vr.get("shortViewCountText"))
                                .or_fallback(|| yt_text(vr.get("viewCountText")));
                            let pub_txt = yt_text(vr.get("publishedTimeText"));
                            let mut parts: Vec<String> = Vec::new();
                            if !channel.is_empty() {
                                parts.push(channel);
                            }
                            if !len.is_empty() {
                                parts.push(len);
                            }
                            if !views.is_empty() {
                                parts.push(views);
                            }
                            let url = format!("{ZSEARCH_YOUTUBE_WATCH_BASE}{vid}");
                            let snippet = match parts.is_empty() {
                                true => "YouTube video".into(),
                                false => format!("YouTube · {}", parts.join(" · ")),
                            };
                            let mut item = WebSearchResultItem::basic(
                                title,
                                url,
                                snippet,
                                Some("youtube".into()),
                            );
                            if !pub_txt.is_empty() {
                                item.published = Some(
                                    parse_relative_time_to_iso_date(&pub_txt, now_ts)
                                        .unwrap_or(pub_txt),
                                );
                            }
                            out.push(item);
                        }
                    }
                    continue;
                }
                for v in map.values().rev() {
                    if matches!(v, Value::Object(_) | Value::Array(_)) {
                        stack.push(v);
                    }
                }
            }
            Value::Array(arr) => {
                for v in arr.iter().rev() {
                    if matches!(v, Value::Object(_) | Value::Array(_)) {
                        stack.push(v);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

trait EmptyFallback {
    fn or_fallback<F: FnOnce() -> String>(self, f: F) -> String;
}

impl EmptyFallback for String {
    fn or_fallback<F: FnOnce() -> String>(self, f: F) -> String {
        match self.is_empty() {
            true => f(),
            false => self,
        }
    }
}

// ─── Small Deterministic Helpers ────────────────────────────────────────────

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn percent_encode_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'(' | b')') {
            true => out.push(b as char),
            false => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn extract_attr_ci(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let pos = lower.find(&needle)? + needle.len();
    let rest = tag[pos..].trim_start();
    match rest.as_bytes().first().copied() {
        Some(q @ (b'"' | b'\'')) => {
            let inner = &rest[1..];
            let end = inner.find(q as char).unwrap_or(inner.len());
            Some(inner[..end].to_string())
        }
        Some(_) => {
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(rest.len());
            Some(rest[..end].to_string())
        }
        None => None,
    }
}

fn unwrap_ddg_href(href: &str) -> String {
    let trimmed = href.trim();
    if let Some((_, query)) = trimmed.split_once('?') {
        for pair in query.split('&') {
            if let Some(encoded) = pair.strip_prefix("uddg=") {
                let decoded = crate::zsearch::xml_fsm::percent_decode_url(encoded);
                if decoded.starts_with("http://") || decoded.starts_with("https://") {
                    return decoded;
                }
            }
        }
    }
    match trimmed.starts_with("//") {
        true => format!("https:{trimmed}"),
        false => trimmed.to_string(),
    }
}

#[cfg(test)]
mod v094_tests {
    use super::*;

    #[test]
    fn parses_reddit_bluesky_polymarket_and_youtube_payloads() {
        let reddit = json!({
            "data": {
                "children": [{
                    "data": {
                        "title": "Rust 1.90 release discussion",
                        "permalink": "/r/rust/comments/abc123/rust_190/",
                        "subreddit_name_prefixed": "r/rust",
                        "score": 842,
                        "num_comments": 195,
                        "selftext": "Big compile-time wins across workspaces.",
                        "created_utc": 1764633600.0
                    }
                }]
            }
        });
        let r_items = parse_reddit_json(&reddit, 5);
        assert_eq!(r_items.len(), 1);
        assert_eq!(r_items[0].url, "https://www.reddit.com/r/rust/comments/abc123/rust_190/");
        assert!(r_items[0].snippet.contains("r/rust · ▲842 · 💬195"));

        let bsky = json!({
            "posts": [{
                "uri": "at://did:plc:123/app.bsky.feed.post/3kxyz",
                "author": { "handle": "alice.bsky.social" },
                "record": { "text": "Testing pure-Rust search engines today." },
                "likeCount": 42,
                "repostCount": 7,
                "replyCount": 3,
                "indexedAt": "2026-12-01T12:00:00Z"
            }]
        });
        let b_items = parse_bluesky_json(&bsky, 5);
        assert_eq!(b_items.len(), 1);
        assert_eq!(b_items[0].url, "https://bsky.app/profile/alice.bsky.social/post/3kxyz");
        assert!(b_items[0].snippet.contains("♥42 · ↻7 · 💬3"));

        let poly = json!({
            "events": [{
                "title": "Fed rate cut in December?",
                "slug": "fed-rate-cut-december",
                "volume": 2450000.0,
                "updatedAt": "2026-12-01T10:00:00Z",
                "markets": [{
                    "question": "Fed rate cut in December?",
                    "outcomes": "[\"Yes\", \"No\"]",
                    "outcomePrices": "[\"0.72\", \"0.28\"]"
                }]
            }]
        });
        let p_items = parse_polymarket_json(&poly, 5);
        assert_eq!(p_items.len(), 1);
        assert_eq!(p_items[0].url, "https://polymarket.com/event/fed-rate-cut-december");
        assert!(p_items[0].snippet.contains("Yes 72% / No 28%"));
        assert!(p_items[0].snippet.contains("$2.5M"));

        let yt_html = r#"<html><script>var ytInitialData = {"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"videoRenderer":{"videoId":"dQw4w9WgXcQ","title":{"runs":[{"text":"Rust Async Deep Dive"}]},"ownerText":{"runs":[{"text":"Jon Gjengset"}]},"lengthText":{"simpleText":"42:10"},"shortViewCountText":{"simpleText":"120K views"},"publishedTimeText":{"simpleText":"3 days ago"}}}]}}]}}}}};</script></html>"#;
        let y_items = parse_youtube_search_html_at(yt_html, 5, 1764633600);
        assert_eq!(y_items.len(), 1);
        assert_eq!(y_items[0].url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(y_items[0].snippet.contains("Jon Gjengset · 42:10 · 120K views"));
        assert_eq!(y_items[0].published.as_deref(), Some("2025-11-29"));
    }

    #[test]
    fn v095_algorithms_handle_truncated_json_relative_dates_and_polymarket_gating() {
        // Streaming byte-FSM extracts complete JSON items from truncated >512KB HF API payload
        let truncated = br#"[{"paper":{"id":"2611.00001","title":"Fast Speculative Decoding","summary":"A \"quoted\" {brace} summary"}},{"paper":{"id":"2611.00002","title":"Second Paper"}},{"paper":{"id":"2611.00003","title":"Truncated mid-str"#;
        let items = parse_json_array_prefix_items(truncated, 10);
        assert_eq!(items.len(), 2);
        let hf = parse_huggingface_papers_json(&Value::Array(items), 5);
        assert_eq!(hf.len(), 2);
        assert_eq!(hf[0].title, "Fast Speculative Decoding");

        // Relative time conversion to deterministic ISO date
        let now_ts = 1796212800; // 2026-12-02T12:00:00Z
        assert_eq!(
            parse_relative_time_to_iso_date("Streamed 2 weeks ago", now_ts).as_deref(),
            Some("2026-11-18")
        );
        assert_eq!(
            parse_relative_time_to_iso_date("3 days ago", now_ts).as_deref(),
            Some("2026-11-29")
        );

        // Polymarket rejects closed markets & single-token collisions ("Rust" -> "Rust Belt")
        let poly = json!({
            "events": [
                {
                    "title": "Kamala Rust Belt swing state sweep?",
                    "slug": "kamala-rust-belt-swing-state-sweep",
                    "closed": true,
                    "active": false,
                    "volume": 424600.0
                },
                {
                    "title": "Will Rust Belt GDP grow in 2026?",
                    "slug": "rust-belt-gdp-2026",
                    "closed": false,
                    "active": true,
                    "volume": 90000.0
                },
                {
                    "title": "Will Rust WebKit browser ship on iOS?",
                    "slug": "rust-webkit-browser-ios",
                    "closed": false,
                    "active": true,
                    "volume": 120000.0
                }
            ]
        });
        let filtered = parse_polymarket_json_for_query(&poly, "Rust WebKit browser", 5);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].slug_or_url_check(), "https://polymarket.com/event/rust-webkit-browser-ios");

        assert_eq!(
            extract_reddit_subreddit_from_url("https://www.reddit.com/r/rust/comments/xyz/title/").as_deref(),
            Some("r/rust")
        );
    }

    trait TestUrlExt {
        fn slug_or_url_check(&self) -> &str;
    }
    impl TestUrlExt for WebSearchResultItem {
        fn slug_or_url_check(&self) -> &str {
            &self.url
        }
    }
}
