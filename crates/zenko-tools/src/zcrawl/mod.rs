//! `zcrawl` — Crawlee-inspired resilient adaptive multi-page web crawler & structured data
//! extractor. Combines:
//! - Bounded BFS frontier with canonical deduplication & zero-regex `CompiledGlob` filters
//! - Learned per-domain Static-HTTP vs. JS-Browser cache (`AdaptivePlaywrightCrawler`)
//! - Live `/proc` RAM/CPU concurrency governor (`AutoscaledPool`)
//! - Per-domain cookie jar & `429`/`503` jitter backoff (`SessionPool`)
//! - SQLite-cached RFC 9309 `robots.txt` compliance
//! - Zero-regex Schema.org JSON-LD, OpenGraph, feed & HTML table extraction
//! - Automatic SQLite FTS5 indexing into `zsearch_recall` for 0ms offline follow-up search.

pub mod resilience;
pub mod robots;
pub mod structured;

use crate::glob::CompiledGlob;
use crate::html_md::{html_to_readable_markdown, should_parse_as_html};
use crate::web::{parse_http_url, resolve_redirect_url, verify_url_safe};
use crate::zcrawl::resilience::{
    DomainSessionPool, compute_autoscaled_concurrency, sample_host_health,
};
use crate::zcrawl::robots::{RobotsRules, load_robots_rules};
use crate::zcrawl::structured::{
    extract_html_links, extract_structured_data, format_structured_markdown,
};
use crate::zsearch::extract::{
    ExtractedPage, chunk_markdown_by_headers, looks_like_empty_spa_shell, pack_excerpts_by_bm25,
    persist_page_chunks, read_capped_bytes,
};
use crate::zsearch::fusion::canonicalize_search_url;
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use zenko_browser::BrowserManager;
use zenko_core::{
    CrawlRenderMode, DEFAULT_WEB_FETCH_MAX_REDIRECTS, DEFAULT_WEB_FETCH_USER_AGENT,
    DomainRenderHint, Result, RiskLevel, SecretVault, StructuredPageData, TOOL_ZCRAWL, Tool,
    ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, WebExtractFormat, ZCRAWL_DEFAULT_CONCURRENCY, ZCRAWL_DEFAULT_MAX_CHARS,
    ZCRAWL_DEFAULT_MAX_DEPTH, ZCRAWL_DEFAULT_MAX_PAGES, ZCRAWL_EXTRACT_FORMATS,
    ZCRAWL_HARD_MAX_CHARS, ZCRAWL_HARD_MAX_DEPTH, ZCRAWL_HARD_MAX_PAGES, ZCRAWL_MAX_CONCURRENCY,
    ZCRAWL_MIN_CONCURRENCY, ZCRAWL_RENDER_MODES, ZSEARCH_CHUNK_MAX_CHARS, ZSEARCH_MAX_PAGE_BYTES,
    ZSEARCH_PAGE_TIMEOUT_SECS, ZenkoError, sanitize_untrusted_markup, scrub_secrets,
};
use zenko_memory::SqliteStore;

pub struct ZCrawlTool {
    client: Client,
    store: SqliteStore,
    browser: Arc<BrowserManager>,
    vault: Arc<SecretVault>,
}

impl ZCrawlTool {
    pub fn new(
        client: Client,
        store: SqliteStore,
        browser: Arc<BrowserManager>,
        vault: Arc<SecretVault>,
    ) -> Self {
        Self {
            client,
            store,
            browser,
            vault,
        }
    }
}

#[async_trait]
impl Tool for ZCrawlTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Web
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        ctx.web_search_enabled
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_ZCRAWL.into(),
            description: "Resilient multi-page adaptive site crawler & structured data extractor (Crawlee + Lightpanda architecture). Crawls bounded linked pages in parallel with live CPU/RAM autoscaling, learned per-domain static-HTTP vs. JS-browser switching, `robots.txt` compliance, JSON-LD/OpenGraph/HTML table extraction, and auto-indexes every page into `zsearch_recall` for 0ms offline follow-up search.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Primary seed HTTP/HTTPS URL to crawl." },
                    "seed_urls": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of additional seed URLs."
                    },
                    "max_pages": { "type": "integer", "description": "Maximum pages to crawl (default 10, max 40)." },
                    "max_depth": { "type": "integer", "description": "Maximum link hop depth from seed URLs (default 2, max 4; 0 = seed URL(s) only)." },
                    "query": { "type": "string", "description": "Optional research question/keywords — ranks & packs the most relevant BM25 excerpts across all crawled pages." },
                    "render_mode": { "type": "string", "enum": ZCRAWL_RENDER_MODES, "description": "Rendering strategy: `adaptive` (default, static HTTP with learned/automatic JS escalation), `http` (fast static only), or `browser` (force `zbrowser`)." },
                    "format": { "type": "string", "enum": ZCRAWL_EXTRACT_FORMATS, "description": "Output focus: `markdown` (default), `structured` (Schema.org JSON-LD, OpenGraph, feeds, HTML tables), or `both`." },
                    "same_domain": { "type": "boolean", "description": "Restrict discovered links to the seed host(s) (default true)." },
                    "include_glob": { "type": "string", "description": "Optional path glob filter to include (e.g. `/docs/**`, `**/guide*`)." },
                    "exclude_glob": { "type": "string", "description": "Optional path glob filter to exclude (e.g. `**/blog/**`)." },
                    "respect_robots": { "type": "boolean", "description": "Respect cached `/robots.txt` Allow/Disallow & Crawl-delay rules (default true)." },
                    "concurrency": { "type": "integer", "description": "Desired max parallel fetches (default 4, max 8; dynamically throttled by host RAM/CPU)." },
                    "max_chars": { "type": "integer", "description": "Output character budget (default 14000, max 32000)." }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        _ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let mut seeds: Vec<String> = Vec::new();
        if let Some(u) = args
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            seeds.push(u.to_string());
        }
        if let Some(arr) = args.get("seed_urls").and_then(Value::as_array) {
            for v in arr {
                if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    seeds.push(s.to_string());
                }
            }
        }
        if seeds.is_empty() {
            return Err(ZenkoError::Tool(
                "`zcrawl` requires `url` or non-empty `seed_urls`".into(),
            ));
        }

        let max_pages = args
            .get("max_pages")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(ZCRAWL_DEFAULT_MAX_PAGES)
            .clamp(1, ZCRAWL_HARD_MAX_PAGES);
        let max_depth = args
            .get("max_depth")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(ZCRAWL_DEFAULT_MAX_DEPTH)
            .clamp(0, ZCRAWL_HARD_MAX_DEPTH);
        let desired_concurrency = args
            .get("concurrency")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(ZCRAWL_DEFAULT_CONCURRENCY)
            .clamp(ZCRAWL_MIN_CONCURRENCY, ZCRAWL_MAX_CONCURRENCY);
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(ZCRAWL_DEFAULT_MAX_CHARS)
            .clamp(1_200, ZCRAWL_HARD_MAX_CHARS);
        let render_mode = args
            .get("render_mode")
            .and_then(Value::as_str)
            .and_then(CrawlRenderMode::parse)
            .unwrap_or_default();
        let format = args
            .get("format")
            .and_then(Value::as_str)
            .and_then(WebExtractFormat::parse)
            .unwrap_or_default();
        let same_domain = args
            .get("same_domain")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let respect_robots = args
            .get("respect_robots")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let include_glob = args
            .get("include_glob")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(CompiledGlob::compile);
        let exclude_glob = args
            .get("exclude_glob")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(CompiledGlob::compile);

        let cfg = CrawlParams {
            seeds,
            max_pages,
            max_depth,
            desired_concurrency,
            max_chars,
            render_mode,
            format,
            same_domain,
            respect_robots,
            query,
            include_glob,
            exclude_glob,
        };

        let report = run_adaptive_crawl(
            &self.client,
            &self.store,
            self.browser.clone(),
            &self.vault.all_values(),
            cfg,
            &cancel,
        )
        .await?;

        let mut out = ToolOutput::ok(report.rendered);
        out.metadata = Some(report.metadata);
        Ok(out)
    }
}

struct CrawlParams {
    seeds: Vec<String>,
    max_pages: usize,
    max_depth: usize,
    desired_concurrency: usize,
    max_chars: usize,
    render_mode: CrawlRenderMode,
    format: WebExtractFormat,
    same_domain: bool,
    respect_robots: bool,
    query: String,
    include_glob: Option<CompiledGlob>,
    exclude_glob: Option<CompiledGlob>,
}

struct CrawlReport {
    rendered: String,
    metadata: Value,
}

#[derive(Debug)]
struct CrawledPageResult {
    url: String,
    depth: usize,
    title: String,
    markdown: String,
    structured: Option<StructuredPageData>,
    outbound_links: Vec<String>,
    used_browser: bool,
    extracted_page: ExtractedPage,
}

#[derive(Default)]
struct CrawlStats {
    static_count: usize,
    browser_count: usize,
    failed_count: usize,
    robots_skipped: usize,
    peak_concurrency: usize,
    total_chunks_indexed: usize,
}

async fn run_adaptive_crawl(
    client: &Client,
    store: &SqliteStore,
    browser: Arc<BrowserManager>,
    secrets: &[String],
    params: CrawlParams,
    cancel: &CancellationToken,
) -> Result<CrawlReport> {
    let started = Instant::now();
    let mut allowed_hosts: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    let mut seen: HashSet<String> = HashSet::new();

    for seed in &params.seeds {
        let parsed = parse_http_url(seed)?;
        verify_url_safe(seed).await?;
        allowed_hosts.insert(parsed.host.to_ascii_lowercase());
        let canon = canonicalize_search_url(seed);
        if seen.insert(canon) {
            queue.push_back((seed.clone(), 0));
        }
    }

    let sessions = Arc::new(Mutex::new(DomainSessionPool::default()));
    let mut robots_cache: HashMap<String, RobotsRules> = HashMap::new();
    let mut results: Vec<CrawledPageResult> = Vec::new();
    let mut stats = CrawlStats::default();

    while !queue.is_empty() && results.len() < params.max_pages && !cancel.is_cancelled() {
        let health = sample_host_health();
        let wave_cap = compute_autoscaled_concurrency(params.desired_concurrency, health);
        stats.peak_concurrency = stats.peak_concurrency.max(wave_cap);
        let remaining_slots = params.max_pages.saturating_sub(results.len());
        let batch_limit = wave_cap.min(remaining_slots).max(1);

        let mut batch: Vec<(String, usize)> = Vec::with_capacity(batch_limit);
        while batch.len() < batch_limit {
            let Some((url, depth)) = queue.pop_front() else {
                break;
            };
            if params.respect_robots
                && let Ok(parsed) = parse_http_url(&url)
            {
                let origin_key = parsed.origin.to_ascii_lowercase();
                if !robots_cache.contains_key(&origin_key) {
                    let rules = load_robots_rules(client, Some(store), &parsed.origin, cancel).await;
                    robots_cache.insert(origin_key.clone(), rules);
                }
                if let Some(rules) = robots_cache.get(&origin_key) {
                    let path_q = extract_path_and_query(&url);
                    if !rules.is_allowed(path_q) {
                        stats.robots_skipped += 1;
                        continue;
                    }
                    if let Some(delay_ms) = rules.crawl_delay_ms
                        && delay_ms > 0
                        && !batch.is_empty()
                    {
                        // Respect domain crawl-delay by not bursting concurrent requests in same wave.
                        queue.push_front((url, depth));
                        break;
                    }
                }
            }
            batch.push((url, depth));
        }

        if batch.is_empty() {
            continue;
        }

        let mut join_set: JoinSet<Result<CrawledPageResult>> = JoinSet::new();
        for (url, depth) in batch {
            let client_cl = client.clone();
            let store_cl = store.clone();
            let browser_cl = browser.clone();
            let sessions_cl = sessions.clone();
            let secrets_cl = secrets.to_vec();
            let cancel_cl = cancel.clone();
            let render_mode = params.render_mode;
            let format = params.format;
            let collect_links = depth < params.max_depth;

            join_set.spawn(async move {
                crawl_single_page(
                    &client_cl,
                    &store_cl,
                    &browser_cl,
                    &sessions_cl,
                    &url,
                    depth,
                    render_mode,
                    format,
                    collect_links,
                    &secrets_cl,
                    &cancel_cl,
                )
                .await
            });
        }

        while let Some(joined) = join_set.join_next().await {
            match joined {
                Ok(Ok(page)) => {
                    if page.used_browser {
                        stats.browser_count += 1;
                    } else {
                        stats.static_count += 1;
                    }
                    stats.total_chunks_indexed += page.extracted_page.chunks.len();

                    if page.depth < params.max_depth {
                        for link in &page.outbound_links {
                            if !passes_crawl_filters(
                                link,
                                &allowed_hosts,
                                params.same_domain,
                                params.include_glob.as_ref(),
                                params.exclude_glob.as_ref(),
                            ) {
                                continue;
                            }
                            let canon = canonicalize_search_url(link);
                            if seen.insert(canon) {
                                queue.push_back((link.clone(), page.depth + 1));
                            }
                        }
                    }
                    results.push(page);
                }
                Ok(Err(_)) | Err(_) => {
                    stats.failed_count += 1;
                }
            }
        }
    }

    if results.is_empty() {
        return Err(ZenkoError::Tool(format!(
            "zcrawl failed to fetch any pages (failed={}, robots_skipped={})",
            stats.failed_count, stats.robots_skipped
        )));
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let rendered = format_crawl_report(&params, &results, &stats, elapsed_ms);
    let page_meta: Vec<Value> = results
        .iter()
        .map(|p| {
            json!({
                "url": p.url,
                "title": p.title,
                "depth": p.depth,
                "used_browser": p.used_browser,
                "chunks": p.extracted_page.chunks.len(),
                "json_ld_count": p.structured.as_ref().map(|s| s.json_ld.len()).unwrap_or(0),
                "table_count": p.structured.as_ref().map(|s| s.tables.len()).unwrap_or(0),
            })
        })
        .collect();

    Ok(CrawlReport {
        rendered,
        metadata: json!({
            "pages_crawled": results.len(),
            "static_pages": stats.static_count,
            "browser_pages": stats.browser_count,
            "failed_pages": stats.failed_count,
            "robots_skipped": stats.robots_skipped,
            "peak_concurrency": stats.peak_concurrency,
            "chunks_indexed": stats.total_chunks_indexed,
            "elapsed_ms": elapsed_ms,
            "pages": page_meta,
        }),
    })
}

#[allow(clippy::too_many_arguments)]
async fn crawl_single_page(
    client: &Client,
    store: &SqliteStore,
    browser: &BrowserManager,
    sessions: &Arc<Mutex<DomainSessionPool>>,
    url: &str,
    depth: usize,
    render_mode: CrawlRenderMode,
    format: WebExtractFormat,
    collect_links: bool,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<CrawledPageResult> {
    let parsed = parse_http_url(url)?;
    let host = parsed.host.to_ascii_lowercase();
    let canonical = canonicalize_search_url(url);

    // Honor any active per-domain backoff from `SessionPool`.
    let backoff = sessions.lock().await.wait_duration_for(&host);
    if !backoff.is_zero() {
        tokio::select! {
            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
            _ = tokio::time::sleep(backoff.min(Duration::from_secs(5))) => {}
        }
    }

    // Decide whether to go straight to browser via explicit mode or learned SQLite domain profile.
    let learned_requires_browser = render_mode == CrawlRenderMode::Adaptive
        && store
            .get_web_domain_profile(&host)
            .ok()
            .flatten()
            .is_some_and(|p| p.render_hint == DomainRenderHint::RequiresBrowser);

    if render_mode == CrawlRenderMode::Browser || learned_requires_browser {
        if let Ok((title_opt, md)) = browser.render_spa_markdown(url, 18_000).await
            && !md.trim().is_empty()
        {
            let _ = store.record_web_domain_outcome(&host, true, false);
            let title = scrub_secrets(
                &sanitize_untrusted_markup(title_opt.as_deref().unwrap_or(&host)),
                secrets,
            );
            let safe_md = scrub_secrets(&sanitize_untrusted_markup(&md), secrets);
            let chunks = chunk_markdown_by_headers(&title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
            persist_page_chunks(store_opt(store), url, &canonical, &title, "crawl", &chunks);
            return Ok(CrawledPageResult {
                url: url.to_string(),
                depth,
                title: title.clone(),
                markdown: safe_md,
                structured: None,
                outbound_links: Vec::new(),
                used_browser: true,
                extracted_page: ExtractedPage {
                    url: url.to_string(),
                    canonical_url: canonical,
                    title,
                    chunks,
                    from_cache: false,
                },
            });
        }
    }

    // Static SSRF-safe HTTP fetch with SessionPool cookies + 1 retry on 429/503.
    let (final_url, content_type, body) =
        fetch_with_session(client, sessions, store, url, cancel).await?;
    let parsed_final = parse_http_url(&final_url).ok();
    let final_host = parsed_final
        .as_ref()
        .map(|p| p.host.to_ascii_lowercase())
        .unwrap_or(host);
    let origin = parsed_final
        .as_ref()
        .map(|p| p.origin.as_str())
        .unwrap_or(&parsed.origin);
    let base_dir = parsed_final
        .as_ref()
        .map(|p| p.base_dir.as_str())
        .unwrap_or(&parsed.base_dir);

    let is_html = should_parse_as_html(content_type.as_deref(), &body);
    let structured_data = match is_html {
        true => Some(extract_structured_data(&body, Some(origin), Some(base_dir))),
        false => None,
    };
    let outbound_links = match is_html && collect_links {
        true => extract_html_links(&body, origin, base_dir),
        false => Vec::new(),
    };
    let (mut title_opt, mut md) = match is_html {
        true => html_to_readable_markdown(&body, Some(origin), Some(base_dir)),
        false => (None, body.clone()),
    };
    if title_opt.is_none() {
        title_opt = structured_data.as_ref().and_then(|s| s.title.clone());
    }

    let mut used_browser = false;
    if is_html
        && render_mode == CrawlRenderMode::Adaptive
        && looks_like_empty_spa_shell(&body, &md)
        && let Ok((spa_title, spa_md)) = browser.render_spa_markdown(&final_url, 18_000).await
        && spa_md.trim().len() > md.trim().len()
    {
        if spa_title.is_some() {
            title_opt = spa_title;
        }
        md = spa_md;
        used_browser = true;
    }

    let _ = store.record_web_domain_outcome(&final_host, used_browser, false);

    let structured_md = structured_data
        .as_ref()
        .map(format_structured_markdown)
        .unwrap_or_default();
    let combined_md = match format {
        WebExtractFormat::Markdown => md,
        WebExtractFormat::Structured => match structured_md.is_empty() {
            true => md,
            false => structured_md,
        },
        WebExtractFormat::Both => match structured_md.is_empty() {
            true => md,
            false => format!("{structured_md}\n\n### Page Content\n{md}"),
        },
    };

    let raw_title = title_opt
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| final_url.clone());
    let safe_title = scrub_secrets(&sanitize_untrusted_markup(&raw_title), secrets);
    let safe_md = scrub_secrets(&sanitize_untrusted_markup(&combined_md), secrets);
    let chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
    persist_page_chunks(
        store_opt(store),
        &final_url,
        &canonical,
        &safe_title,
        "crawl",
        &chunks,
    );

    Ok(CrawledPageResult {
        url: final_url.clone(),
        depth,
        title: safe_title.clone(),
        markdown: safe_md,
        structured: structured_data,
        outbound_links,
        used_browser,
        extracted_page: ExtractedPage {
            url: final_url,
            canonical_url: canonical,
            title: safe_title,
            chunks,
            from_cache: false,
        },
    })
}

fn store_opt(store: &SqliteStore) -> Option<&SqliteStore> {
    Some(store)
}

async fn fetch_with_session(
    client: &Client,
    sessions: &Arc<Mutex<DomainSessionPool>>,
    store: &SqliteStore,
    initial_url: &str,
    cancel: &CancellationToken,
) -> Result<(String, Option<String>, String)> {
    let mut attempt = 0u8;
    loop {
        let mut current = initial_url.to_string();
        let mut redirects = 0usize;
        let outcome = loop {
            verify_url_safe(&current).await?;
            let parsed = parse_http_url(&current)?;
            let cookie_hdr = sessions.lock().await.cookie_header(&parsed.host);

            let mut req = client
                .get(&current)
                .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
                .header(
                    reqwest::header::ACCEPT,
                    "text/html,application/xhtml+xml,text/markdown,application/json;q=0.9,*/*;q=0.5",
                )
                .timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS));
            if let Some(c) = cookie_hdr {
                req = req.header(reqwest::header::COOKIE, c);
            }

            let resp = tokio::select! {
                _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                r = req.send() => r.map_err(|e| ZenkoError::Tool(format!("crawl fetch failed: {e}")))?,
            };

            let set_cookies: Vec<String> = resp
                .headers()
                .get_all(reqwest::header::SET_COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok().map(String::from))
                .collect();
            if !set_cookies.is_empty() {
                sessions
                    .lock()
                    .await
                    .absorb_set_cookie_headers(&parsed.host, set_cookies.iter().map(String::as_str));
            }

            let status = resp.status();
            if status.is_redirection() {
                redirects += 1;
                if redirects > DEFAULT_WEB_FETCH_MAX_REDIRECTS {
                    return Err(ZenkoError::Tool("too many redirects during crawl".into()));
                }
                let loc = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| ZenkoError::Tool("redirect missing Location header".into()))?;
                current = resolve_redirect_url(&parsed, loc);
                continue;
            }
            if status.as_u16() == 429 || status.as_u16() == 503 {
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let wait = sessions
                    .lock()
                    .await
                    .record_rate_limit(&parsed.host, retry_after);
                let _ = store.record_web_domain_outcome(&parsed.host, false, true);
                break Err((true, wait, format!("HTTP {} from {}", status.as_u16(), current)));
            }
            if !status.is_success() {
                break Err((
                    false,
                    Duration::ZERO,
                    format!("HTTP {} from {}", status.as_u16(), current),
                ));
            }
            sessions.lock().await.record_success(&parsed.host);
            let ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let bytes = read_capped_bytes(resp, ZSEARCH_MAX_PAGE_BYTES).await?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            break Ok((current, ct, text));
        };

        match outcome {
            Ok(ok) => return Ok(ok),
            Err((true, wait, _)) if attempt == 0 => {
                attempt += 1;
                tokio::select! {
                    _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                    _ = tokio::time::sleep(wait.min(Duration::from_secs(4))) => {}
                }
            }
            Err((_, _, msg)) => return Err(ZenkoError::Tool(msg)),
        }
    }
}

fn passes_crawl_filters(
    url: &str,
    allowed_hosts: &HashSet<String>,
    same_domain: bool,
    include_glob: Option<&CompiledGlob>,
    exclude_glob: Option<&CompiledGlob>,
) -> bool {
    let Ok(parsed) = parse_http_url(url) else {
        return false;
    };
    if same_domain && !allowed_hosts.contains(&parsed.host.to_ascii_lowercase()) {
        return false;
    }
    let path_norm = extract_path_only(url).trim_start_matches('/');
    if let Some(inc) = include_glob
        && !inc.matches(path_norm)
        && !inc.matches(&format!("/{path_norm}"))
    {
        return false;
    }
    if let Some(exc) = exclude_glob
        && (exc.matches(path_norm) || exc.matches(&format!("/{path_norm}")))
    {
        return false;
    }
    true
}

fn extract_path_and_query(url: &str) -> &str {
    let after_scheme = url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url);
    match after_scheme.find('/') {
        Some(idx) => &after_scheme[idx..],
        None => "/",
    }
}

fn extract_path_only(url: &str) -> &str {
    extract_path_and_query(url)
        .split('?')
        .next()
        .unwrap_or("/")
}

fn format_crawl_report(
    params: &CrawlParams,
    results: &[CrawledPageResult],
    stats: &CrawlStats,
    elapsed_ms: u64,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "ZCrawl Summary: {} page(s) crawled in {}ms (static={}, browser={}, failed={}, robots_skipped={}, peak_concurrency={}, fts5_chunks_indexed={})\n",
        results.len(),
        elapsed_ms,
        stats.static_count,
        stats.browser_count,
        stats.failed_count,
        stats.robots_skipped,
        stats.peak_concurrency,
        stats.total_chunks_indexed,
    ));
    out.push_str("All crawled pages are indexed in `zsearch_recall` for 0ms offline FTS5 follow-up queries.\n\n");

    let mut toc = String::from("## Crawled Pages\n");
    for (i, p) in results.iter().enumerate() {
        let mode_tag = match p.used_browser {
            true => "browser",
            false => "http",
        };
        toc.push_str(&format!(
            "{}. [{}]({}) (depth={}, mode={})\n",
            i + 1,
            p.title,
            p.url,
            p.depth,
            mode_tag
        ));
    }
    out.push_str(&toc);
    out.push('\n');

    let remaining_budget = params.max_chars.saturating_sub(out.len()).max(800);
    if !params.query.is_empty() {
        let extracted_pages: Vec<ExtractedPage> =
            results.iter().map(|r| r.extracted_page.clone()).collect();
        let packed = pack_excerpts_by_bm25(&params.query, &extracted_pages, remaining_budget);
        out.push_str(&format!("## BM25 Ranked Excerpts for `{}`\n\n", params.query));
        for p in results {
            if let Some(excerpt) = packed.get(&p.url) {
                out.push_str(&format!("### {} — {}\n{}\n\n", p.title, p.url, excerpt));
            }
        }
    } else {
        let per_page = (remaining_budget / results.len().max(1)).max(500);
        for p in results {
            let body = match p.markdown.len() > per_page {
                true => format!(
                    "{}…",
                    &p.markdown[..p.markdown.floor_char_boundary(per_page.saturating_sub(1))]
                ),
                false => p.markdown.clone(),
            };
            out.push_str(&format!("### {} — {}\n{}\n\n", p.title, p.url, body));
        }
    }

    if out.len() > params.max_chars {
        let cut = out.floor_char_boundary(params.max_chars.saturating_sub(24));
        out.truncate(cut);
        out.push_str("\n…[truncated at max_chars]");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crawl_filters_enforce_same_domain_and_zero_regex_globs() {
        let mut hosts = HashSet::new();
        hosts.insert("docs.zenko.dev".to_string());
        let inc = CompiledGlob::compile("docs/**");
        let exc = CompiledGlob::compile("docs/legacy/**");

        assert!(passes_crawl_filters(
            "https://docs.zenko.dev/docs/api/zsearch",
            &hosts,
            true,
            Some(&inc),
            Some(&exc),
        ));
        assert!(!passes_crawl_filters(
            "https://docs.zenko.dev/docs/legacy/v0",
            &hosts,
            true,
            Some(&inc),
            Some(&exc),
        ));
        assert!(!passes_crawl_filters(
            "https://other.site/docs/api",
            &hosts,
            true,
            Some(&inc),
            Some(&exc),
        ));
    }
}
