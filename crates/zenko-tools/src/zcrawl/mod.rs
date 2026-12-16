//! `zcrawl` — Native Rust resilient adaptive crawler & structured data extraction engine
//! synthesizing Crawlee, Crawl4AI, Scrapling, Lightpanda, and rust-webscraper:
//! - Polymorphic frontier (`best_first` keyword-relevance priority heap, `bfs`, or `dfs`)
//! - Learned per-domain Static-HTTP vs. JS-Browser cache (`AdaptivePlaywrightCrawler`)
//! - Live `/proc` RAM/CPU concurrency governor (`AutoscaledPool`)
//! - Per-domain cookie jar & `429`/`503` jitter backoff (`SessionPool`)
//! - SQLite-cached RFC 9309 `robots.txt` compliance & pause/resume crawl checkpoints
//! - Crawl4AI Fit Markdown block pruning (`fit_markdown`) & numbered citation footnotes (`citations`)
//! - Zero-LLM declarative CSS schema extraction (`extract_schema`) + quick `selector` + `similar_to`
//! - Scrapling-style SQLite adaptive element fingerprinting & self-healing relocation (`adaptive`)
//! - Jailed secret-scrubbed JSON dataset export (`hub:artifacts/scrapes/<slug>.json`)
//! - Automatic SQLite FTS5 indexing into `zsearch_recall` for 0ms offline follow-up search.

pub mod adaptive;
pub mod dom;
pub mod llms_txt;
pub mod resilience;
pub mod robots;
pub mod structured;

use crate::glob::CompiledGlob;
use crate::html_md::{
    html_to_readable_markdown, markdown_with_citations, prune_to_fit_markdown, should_parse_as_html,
};
use crate::web::{build_ssrf_safe_http_client, parse_http_url, resolve_redirect_url, verify_url_safe};
use crate::zcrawl::adaptive::{
    ElementFingerprint, find_similar_elements, load_fingerprint, relocate_all_matching,
    save_fingerprint,
};
use crate::zcrawl::dom::{
    CssSelectorList, DomTree, extract_by_schema, extract_by_selector,
    extract_records_from_base_nodes, format_matched_nodes,
};
use crate::zcrawl::resilience::{
    DomainSessionPool, ProxyClientPool, compute_autoscaled_concurrency, sample_host_health,
};
use crate::zcrawl::robots::{RobotsRules, discover_sitemap_urls, load_robots_rules};
use crate::zcrawl::structured::{
    extract_html_links_with_anchors, extract_structured_data, format_csv_row,
    format_structured_markdown, records_to_csv, tables_to_csv,
};
use crate::zsearch::extract::{
    ExtractedPage, chunk_markdown_by_headers, looks_like_empty_spa_shell, pack_excerpts_by_bm25,
    persist_page_chunks, read_capped_bytes,
};
use crate::zsearch::fusion::canonicalize_search_url;
use crate::zsearch::pdf::{extract_pdf_text, is_pdf_payload};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use zenko_browser::BrowserManager;
use zenko_core::{
    CrawlExportFormat, CrawlRenderMode, CrawlStrategy, CssExtractSchema,
    DEFAULT_WEB_FETCH_MAX_REDIRECTS, DEFAULT_WEB_FETCH_USER_AGENT, DomainRenderHint,
    HUB_SUBDIR_ARTIFACTS_SCRAPES, Result, RiskLevel, SecretVault, StructuredPageData, TOOL_ZCRAWL,
    Tool, ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, WebExtractFormat, WebSearchConfig, ZCRAWL_ADAPTIVE_MIN_SCORE,
    ZCRAWL_BROWSER_POOL_MAX_TABS, ZCRAWL_CHECKPOINT_MAX_FAILED, ZCRAWL_CHECKPOINT_MAX_FRONTIER,
    ZCRAWL_CHECKPOINT_MAX_SEEN, ZCRAWL_DEFAULT_CONCURRENCY, ZCRAWL_DEFAULT_FIT_THRESHOLD,
    ZCRAWL_DEFAULT_MAX_CHARS, ZCRAWL_DEFAULT_MAX_DEPTH, ZCRAWL_DEFAULT_MAX_PAGES,
    ZCRAWL_EXPORT_FORMATS, ZCRAWL_EXTRACT_FORMATS, ZCRAWL_HARD_MAX_CHARS, ZCRAWL_HARD_MAX_DEPTH,
    ZCRAWL_HARD_MAX_PAGES, ZCRAWL_HIGH_SIGNAL_PATH_TOKENS, ZCRAWL_KV_CHECKPOINT_PREFIX,
    ZCRAWL_LOW_SIGNAL_PATH_TOKENS, ZCRAWL_MAP_DEFAULT_LIMIT, ZCRAWL_MAP_MAX_LIMIT,
    ZCRAWL_MAX_CONCURRENCY, ZCRAWL_MIN_CONCURRENCY, ZCRAWL_MODES, ZCRAWL_RENDER_MODES, ZCRAWL_SCHEMA_MAX_RECORDS, ZCRAWL_SCORE_DEPTH_DECAY,
    ZCRAWL_SCORE_HIGH_SIGNAL_BONUS, ZCRAWL_SCORE_KEYWORD_BOOST, ZCRAWL_SCORE_LOW_SIGNAL_PENALTY,
    ZCRAWL_STRATEGIES, ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS, ZCRAWL_VIRTUAL_SCROLL_MAX_STEPS,
    ZSEARCH_CHUNK_MAX_CHARS, ZSEARCH_MAX_PAGE_BYTES, ZSEARCH_PAGE_TIMEOUT_SECS,
    ZSEARCH_PDF_MAX_BYTES, ZSEARCH_PDF_MAX_CHARS, ZenkoError, sanitize_untrusted_markup,
    scrub_secrets,
};
use zenko_memory::SqliteStore;
use zenko_memory::algorithms::tokenize_terms;

pub struct ZCrawlTool {
    client: Client,
    store: SqliteStore,
    browser: Arc<BrowserManager>,
    vault: Arc<SecretVault>,
    web_search_cfg: Arc<RwLock<WebSearchConfig>>,
}

impl ZCrawlTool {
    pub fn new(
        fallback_client: Client,
        store: SqliteStore,
        browser: Arc<BrowserManager>,
        vault: Arc<SecretVault>,
        web_search_cfg: Arc<RwLock<WebSearchConfig>>,
    ) -> Self {
        let client = build_ssrf_safe_http_client().unwrap_or(fallback_client);
        Self {
            client,
            store,
            browser,
            vault,
            web_search_cfg,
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
        ToolExposure::Deferred
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        ctx.web_search_enabled
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_ZCRAWL.into(),
            description: "Native Rust resilient multi-page adaptive crawler, fast site topology mapper (`mode=\"map\"`), & structured extractor (Crawlee + Crawl4AI + Scrapling + Firecrawl Map). Use `mode=\"map\"` to discover 100-500 ranked URLs from `robots.txt` + `sitemap.xml` + homepage links in ~1s without downloading every page body; use `mode=\"crawl\"` (default) for `best_first`/`bfs`/`dfs` crawling, Fit Markdown (`fit_markdown`), numbered `citations`, CSS `extract_schema`, `similar_to` peer matching, SQLite adaptive relocation, pause/resume checkpoints, jailed JSON/JSONL/CSV export, and 0ms FTS5 indexing into `zsearch_recall`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "mode": {
                        "type": "string",
                        "enum": ZCRAWL_MODES,
                        "description": "Operation mode: `crawl` (default, full extraction) or `map` (Firecrawl-style fast URL discovery from `robots.txt`/`sitemap.xml`/root links ranked by `query`/`keywords`, without downloading every page)."
                    },
                    "map_limit": {
                        "type": "integer",
                        "description": "Maximum ranked URLs returned when `mode=\"map\"` (default 120, max 500)."
                    },
                    "url": { "type": "string", "description": "Primary seed HTTP/HTTPS URL to crawl or map." },
                    "seed_urls": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional list of additional seed URLs."
                    },
                    "strategy": {
                        "type": "string",
                        "enum": ZCRAWL_STRATEGIES,
                        "description": "Frontier traversal strategy: `best_first` (priority heap scored by query/keywords + URL/anchor relevance; default when `query`/`keywords` is set), `bfs` (breadth-first), or `dfs` (depth-first)."
                    },
                    "keywords": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional priority keywords for `best_first` URL & anchor-text relevance scoring."
                    },
                    "max_pages": { "type": "integer", "description": "Maximum pages to crawl (default 10, max 40)." },
                    "max_depth": { "type": "integer", "description": "Maximum link hop depth from seed URLs (default 2, max 4; 0 = seed URL(s) only)." },
                    "query": { "type": "string", "description": "Optional research question/keywords — drives `best_first` link prioritization and packs the most relevant BM25 excerpts across crawled pages." },
                    "render_mode": { "type": "string", "enum": ZCRAWL_RENDER_MODES, "description": "Rendering strategy: `adaptive` (default, static HTTP with learned/automatic JS escalation), `http` (fast static only), or `browser` (force `zbrowser`)." },
                    "format": { "type": "string", "enum": ZCRAWL_EXTRACT_FORMATS, "description": "Output focus: `markdown` (default), `structured` (Schema.org JSON-LD, OpenGraph, feeds, HTML tables), or `both`." },
                    "fit_markdown": { "type": "boolean", "description": "Apply Crawl4AI-style block pruning filter to remove nav/footer boilerplate (default true)." },
                    "fit_threshold": { "type": "number", "description": "Pruning quality threshold in 0.10..0.90 for `fit_markdown` (default 0.42)." },
                    "citations": { "type": "boolean", "description": "Convert inline links into numbered `[1]` footnotes with a deduplicated `## References` footer (default false)." },
                    "extract_schema": {
                        "type": "object",
                        "description": "Zero-LLM declarative CSS schema (`{name, base_selector, adaptive_key?, fields: [{name, selector, type: text|attribute|list|attr_list|nested, attribute?, fields?}]}`) to extract structured JSON records directly from HTML."
                    },
                    "selector": { "type": "string", "description": "Quick one-shot CSS selector returning structured `[{tag, text, attrs}]` matches." },
                    "similar_to": { "type": "string", "description": "CSS selector for one seed element — discovers structurally similar peer cards/elements on the page (`find_similar`)." },
                    "adaptive": { "type": "boolean", "description": "Enable Scrapling-style SQLite element fingerprinting & automatic structural relocation when `extract_schema` or `selector` breaks after a site redesign (default false)." },
                    "adaptive_key": { "type": "string", "description": "Optional stable identifier for persisting adaptive fingerprints in SQLite (defaults to schema `name` or selector)." },
                    "checkpoint_id": { "type": "string", "description": "Optional crawl checkpoint slug persisted in SQLite to pause and resume multi-wave crawls without re-fetching seen URLs." },
                    "reset_checkpoint": { "type": "boolean", "description": "Clear any saved checkpoint for `checkpoint_id` before starting (default false)." },
                    "retry_failed": { "type": "boolean", "description": "When resuming a `checkpoint_id`, re-enqueue persisted dead-letter failed URLs back into the frontier for retry (default false)." },
                    "export_name": { "type": "string", "description": "Optional filename slug to export secret-scrubbed datasets into `hub:artifacts/scrapes/<slug>.<ext>`." },
                    "export_format": { "type": "string", "enum": ZCRAWL_EXPORT_FORMATS, "description": "Dataset export format when `export_name` is set: `json` (default), `jsonl` (newline-delimited records), or `csv` (RFC 4180 CSV from schema records, HTML tables, or pages)." },
                    "virtual_scroll": { "type": "boolean", "description": "When rendering via browser, perform incremental infinite-scroll capture until scrollHeight settles before extracting DOM/Markdown (default false)." },
                    "scroll_steps": { "type": "integer", "description": "Maximum incremental scroll steps for `virtual_scroll=true` (1..20, default 6)." },
                    "same_domain": { "type": "boolean", "description": "Restrict discovered links to the seed host(s) (default true)." },
                    "include_glob": { "type": "string", "description": "Optional path glob filter to include (e.g. `/docs/**`, `**/guide*`)." },
                    "exclude_glob": { "type": "string", "description": "Optional path glob filter to exclude (e.g. `**/blog/**`)." },
                    "respect_robots": { "type": "boolean", "description": "Respect cached `/robots.txt` Allow/Disallow & Crawl-delay rules (default true)." },
                    "use_sitemap": { "type": "boolean", "description": "Seed the crawl frontier automatically from `robots.txt` `Sitemap:` entries or `/sitemap.xml` (supports `<sitemapindex>` and `.xml.gz`, default false)." },
                    "use_llms_txt": { "type": "boolean", "description": "Probe `/llms-full.txt`, `/llms.txt`, and `/.well-known/llms.txt` fast-path before crawling HTML docs (default true)." },
                    "concurrency": { "type": "integer", "description": "Desired max parallel fetches (default 4, max 8; dynamically throttled by host RAM/CPU)." },
                    "max_chars": { "type": "integer", "description": "Output character budget (default 14000, max 32000)." }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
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

        let checkpoint_id = args
            .get("checkpoint_id")
            .and_then(Value::as_str)
            .map(sanitize_slug)
            .filter(|s| !s.is_empty());
        let reset_checkpoint = args
            .get("reset_checkpoint")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        if seeds.is_empty() && checkpoint_id.is_none() {
            return Err(ZenkoError::Tool(
                "`zcrawl` requires `url`, non-empty `seed_urls`, or an existing `checkpoint_id`"
                    .into(),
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
        let use_sitemap = args
            .get("use_sitemap")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let use_llms_txt = args
            .get("use_llms_txt")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let mut keywords: Vec<String> = args
            .get("keywords")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .flat_map(tokenize_terms)
                    .collect()
            })
            .unwrap_or_default();
        if !query.is_empty() {
            for tok in tokenize_terms(&query) {
                if !keywords.contains(&tok) {
                    keywords.push(tok);
                }
            }
        }
        let strategy = match args.get("strategy").and_then(Value::as_str) {
            Some(raw) => CrawlStrategy::parse(raw).ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "invalid `strategy` `{raw}` (expected: {})",
                    ZCRAWL_STRATEGIES.join(", ")
                ))
            })?,
            None => match keywords.is_empty() {
                true => CrawlStrategy::Bfs,
                false => CrawlStrategy::BestFirst,
            },
        };
        let fit_markdown = args
            .get("fit_markdown")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let fit_threshold = args
            .get("fit_threshold")
            .and_then(Value::as_f64)
            .map(|v| (v as f32).clamp(0.10, 0.90))
            .unwrap_or(ZCRAWL_DEFAULT_FIT_THRESHOLD);
        let citations = args
            .get("citations")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let extract_schema: Option<CssExtractSchema> = match args.get("extract_schema") {
            Some(v) if !v.is_null() => Some(serde_json::from_value(v.clone()).map_err(|e| {
                ZenkoError::Tool(format!("invalid `extract_schema`: {e}"))
            })?),
            _ => None,
        };
        let selector = args
            .get("selector")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let similar_to = args
            .get("similar_to")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let adaptive = args
            .get("adaptive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let adaptive_key = args
            .get("adaptive_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let export_name = args
            .get("export_name")
            .and_then(Value::as_str)
            .map(sanitize_slug)
            .filter(|s| !s.is_empty());
        let export_format = match args.get("export_format").and_then(Value::as_str) {
            Some(raw) => CrawlExportFormat::parse(raw).ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "invalid `export_format` `{raw}` (expected: {})",
                    ZCRAWL_EXPORT_FORMATS.join(", ")
                ))
            })?,
            None => CrawlExportFormat::Json,
        };
        let retry_failed = args
            .get("retry_failed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let virtual_scroll = args
            .get("virtual_scroll")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let scroll_steps = args
            .get("scroll_steps")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS)
            .clamp(1, ZCRAWL_VIRTUAL_SCROLL_MAX_STEPS);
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

        let mode = args
            .get("mode")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "crawl".into());
        if mode == "map" {
            let map_limit = args
                .get("map_limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(ZCRAWL_MAP_DEFAULT_LIMIT)
                .clamp(1, ZCRAWL_MAP_MAX_LIMIT);
            let report = run_site_map(
                &self.client,
                &self.store,
                &seeds,
                &keywords,
                &query,
                same_domain,
                include_glob.as_ref(),
                exclude_glob.as_ref(),
                map_limit,
                max_chars,
                &self.vault.all_values(),
                &cancel,
            )
            .await?;
            let mut out = ToolOutput::ok(report.rendered);
            out.metadata = Some(report.metadata);
            return Ok(out);
        } else if mode != "crawl" {
            return Err(ZenkoError::Tool(format!(
                "invalid `mode` `{mode}` (expected: {})",
                ZCRAWL_MODES.join(", ")
            )));
        }

        let cfg = CrawlParams {
            seeds,
            strategy,
            keywords,
            max_pages,
            max_depth,
            desired_concurrency,
            max_chars,
            render_mode,
            format,
            fit_markdown,
            fit_threshold,
            citations,
            extract_schema,
            selector,
            similar_to,
            adaptive,
            adaptive_key,
            checkpoint_id,
            reset_checkpoint,
            retry_failed,
            export_name,
            export_format,
            virtual_scroll,
            scroll_steps,
            same_domain,
            respect_robots,
            use_sitemap,
            use_llms_txt,
            query,
            include_glob,
            exclude_glob,
        };

        let proxy_urls = self
            .web_search_cfg
            .read()
            .map(|g| g.proxy_urls.clone())
            .unwrap_or_default();
        let proxy_pool = Arc::new(ProxyClientPool::new(self.client.clone(), &proxy_urls));

        let report = run_adaptive_crawl(
            &self.client,
            proxy_pool,
            &self.store,
            self.browser.clone(),
            &ctx.hub_dir,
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

/// Fast site topology mapper (`zcrawl(mode="map")`): discovers URLs via `robots.txt` Sitemaps +
/// `/sitemap.xml` (including nested sitemap indexes) + lightweight root HTML link scan, applies
/// domain/glob filters, ranks by query/keyword relevance, and returns a compact URL inventory
/// without downloading full page bodies.
#[allow(clippy::too_many_arguments)]
async fn run_site_map(
    client: &Client,
    store: &SqliteStore,
    seeds: &[String],
    keywords: &[String],
    query: &str,
    same_domain: bool,
    include_glob: Option<&CompiledGlob>,
    exclude_glob: Option<&CompiledGlob>,
    map_limit: usize,
    max_chars: usize,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<CrawlReport> {
    let started = Instant::now();
    if seeds.is_empty() {
        return Err(ZenkoError::Tool(
            "`zcrawl(mode=\"map\")` requires `url` or non-empty `seed_urls`".into(),
        ));
    }

    let mut allowed_hosts: HashSet<String> = HashSet::new();
    let mut seed_origins: Vec<String> = Vec::new();
    let mut seen_origins: HashSet<String> = HashSet::new();
    let mut seed_path_prefixes: Vec<String> = Vec::new();
    for raw in seeds {
        verify_url_safe(raw).await?;
        let parsed = parse_http_url(raw)?;
        allowed_hosts.insert(parsed.host.to_ascii_lowercase());
        if let Some((_, rest)) = raw.split_once("://")
            && let Some((_, path_part)) = rest.split_once('/')
            && let Some(first_seg) = path_part.split(['/', '?', '#']).next().filter(|s| !s.is_empty())
        {
            let prefix = format!("/{}/", first_seg.to_ascii_lowercase());
            if !seed_path_prefixes.contains(&prefix) {
                seed_path_prefixes.push(prefix);
            }
        }
        let orig_key = parsed.origin.to_ascii_lowercase();
        if seen_origins.insert(orig_key) {
            seed_origins.push(parsed.origin);
        }
    }

    let mut discovered: HashMap<String, (String, String, f32, &'static str)> = HashMap::new();
    let mut insert_candidate = |url: String, anchor: String, source: &'static str, depth: usize| {
        if !passes_crawl_filters(&url, &allowed_hosts, same_domain, include_glob, exclude_glob) {
            return;
        }
        let canon = canonicalize_search_url(&url);
        let score = score_crawl_candidate(&url, &anchor, depth, keywords);
        match discovered.get_mut(&canon) {
            Some(existing) => {
                if score > existing.2 {
                    existing.2 = score;
                }
                if existing.1.is_empty() && !anchor.is_empty() {
                    existing.1 = anchor;
                }
            }
            None => {
                discovered.insert(canon, (url, anchor, score, source));
            }
        }
    };

    for seed in seeds {
        insert_candidate(seed.clone(), String::new(), "seed", 0);
    }

    let mut llms_txt_hits = 0usize;
    for origin in &seed_origins {
        if cancel.is_cancelled() {
            return Err(ZenkoError::Cancelled);
        }
        if let Some(doc) = llms_txt::probe_llms_txt(client, origin, false, cancel).await {
            llms_txt_hits += doc.links.len();
            for link in doc.links {
                let anchor = match link.description.is_empty() {
                    true => link.title,
                    false => format!("{} — {}", link.title, link.description),
                };
                insert_candidate(link.url, anchor, "llms_txt", 0);
            }
        }
    }

    let mut sitemap_hits = 0usize;
    for origin in &seed_origins {
        if cancel.is_cancelled() {
            return Err(ZenkoError::Cancelled);
        }
        let rules = load_robots_rules(client, Some(store), origin, cancel).await;
        let sm_urls = discover_sitemap_urls(client, origin, &rules.sitemaps, cancel).await;
        sitemap_hits += sm_urls.len();
        for u in sm_urls {
            insert_candidate(u, String::new(), "sitemap", 1);
        }
    }

    let mut root_link_hits = 0usize;
    for seed in seeds.iter().take(3) {
        if cancel.is_cancelled() {
            return Err(ZenkoError::Cancelled);
        }
        let fut = client
            .get(seed)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .header("Accept", "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8")
            .send();
        let res = tokio::select! {
            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
            r = tokio::time::timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS), fut) => r,
        };
        let Ok(Ok(resp)) = res else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(bytes) = read_capped_bytes(resp, ZSEARCH_MAX_PAGE_BYTES).await else {
            continue;
        };
        let html = String::from_utf8_lossy(&bytes);
        if let Ok(parsed) = parse_http_url(seed) {
            let links = extract_html_links_with_anchors(&html, &parsed.origin, &parsed.base_dir);
            root_link_hits += links.len();
            for (u, anchor) in links {
                insert_candidate(u, anchor, "root_html", 1);
            }
        }
    }

    let mut ranked: Vec<(String, String, f32, &'static str)> = discovered.into_values().collect();
    // On multi-project hosts (e.g. `docs.rs/tokio/...`, `org.github.io/repo/...`), keep subpath-scoped
    // URLs clean by dropping unrelated global-host sitemap entries whenever in-scope URLs exist.
    if include_glob.is_none() && !seed_path_prefixes.is_empty() {
        let in_scope_count = ranked
            .iter()
            .filter(|(u, _, _, src)| {
                *src == "seed" || url_matches_seed_prefix(u, &seed_path_prefixes)
            })
            .count();
        if in_scope_count >= 3 {
            ranked.retain(|(u, _, _, src)| {
                *src != "sitemap" || url_matches_seed_prefix(u, &seed_path_prefixes)
            });
        }
    }
    ranked.sort_by(|a, b| {
        b.2.partial_cmp(&a.2)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.len().cmp(&b.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let total_found = ranked.len();
    ranked.truncate(map_limit);

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let query_tag = match query.trim().is_empty() {
        true => String::new(),
        false => format!(" · ranked for `{}`", query.trim()),
    };
    let mut rendered = format!(
        "ZCrawl Site Map: {} URL(s) shown ({} total discovered in {}ms; llms_txt={}, sitemap={}, root_links={}){query_tag}\n",
        ranked.len(),
        total_found,
        elapsed_ms,
        llms_txt_hits,
        sitemap_hits,
        root_link_hits
    );
    let mut json_urls: Vec<Value> = Vec::with_capacity(ranked.len());
    for (idx, (url, anchor, score, src)) in ranked.iter().enumerate() {
        let clean_anchor = scrub_secrets(&sanitize_untrusted_markup(anchor.trim()), secrets);
        let line = match clean_anchor.is_empty() {
            true => format!("{}. {} [{}]\n", idx + 1, url, src),
            false => format!(
                "{}. {} — {} [{}]\n",
                idx + 1,
                url,
                zenko_core::compact_preview(&clean_anchor, 80),
                src
            ),
        };
        if rendered.len() + line.len() <= max_chars {
            rendered.push_str(&line);
        }
        json_urls.push(json!({
            "url": url,
            "anchor": clean_anchor,
            "score": score,
            "source": src,
        }));
    }
    let metadata = json!({
        "mode": "map",
        "total_discovered": total_found,
        "shown": ranked.len(),
        "llms_txt_hits": llms_txt_hits,
        "sitemap_hits": sitemap_hits,
        "root_link_hits": root_link_hits,
        "elapsed_ms": elapsed_ms,
        "urls": json_urls,
    });
    Ok(CrawlReport { rendered, metadata })
}

fn url_matches_seed_prefix(url: &str, prefixes: &[String]) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some((_, rest)) = lower.split_once("://") else {
        return false;
    };
    let Some((_, path)) = rest.split_once('/') else {
        return false;
    };
    let normalized = format!("/{path}/");
    prefixes.iter().any(|p| normalized.contains(p.as_str()))
}

struct CrawlParams {
    seeds: Vec<String>,
    strategy: CrawlStrategy,
    keywords: Vec<String>,
    max_pages: usize,
    max_depth: usize,
    desired_concurrency: usize,
    max_chars: usize,
    render_mode: CrawlRenderMode,
    format: WebExtractFormat,
    fit_markdown: bool,
    fit_threshold: f32,
    citations: bool,
    extract_schema: Option<CssExtractSchema>,
    selector: Option<String>,
    similar_to: Option<String>,
    adaptive: bool,
    adaptive_key: Option<String>,
    checkpoint_id: Option<String>,
    reset_checkpoint: bool,
    retry_failed: bool,
    export_name: Option<String>,
    export_format: CrawlExportFormat,
    virtual_scroll: bool,
    scroll_steps: usize,
    same_domain: bool,
    respect_robots: bool,
    use_sitemap: bool,
    use_llms_txt: bool,
    query: String,
    include_glob: Option<CompiledGlob>,
    exclude_glob: Option<CompiledGlob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FrontierEntry {
    url: String,
    depth: usize,
    score_milli: u32,
    seq: u64,
}

impl PartialEq for FrontierEntry {
    fn eq(&self, other: &Self) -> bool {
        self.score_milli == other.score_milli && self.seq == other.seq
    }
}
impl Eq for FrontierEntry {}

impl PartialOrd for FrontierEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FrontierEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.score_milli
            .cmp(&other.score_milli)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

/// Polymorphic crawl frontier supporting `BestFirst` (max-heap), `Bfs` (FIFO), and `Dfs` (LIFO).
struct CrawlFrontier {
    strategy: CrawlStrategy,
    deque: VecDeque<FrontierEntry>,
    heap: BinaryHeap<FrontierEntry>,
    next_seq: u64,
}

impl CrawlFrontier {
    fn new(strategy: CrawlStrategy) -> Self {
        Self {
            strategy,
            deque: VecDeque::new(),
            heap: BinaryHeap::new(),
            next_seq: 0,
        }
    }

    fn is_empty(&self) -> bool {
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.is_empty(),
            CrawlStrategy::Bfs | CrawlStrategy::Dfs => self.deque.is_empty(),
        }
    }

    fn len(&self) -> usize {
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.len(),
            CrawlStrategy::Bfs | CrawlStrategy::Dfs => self.deque.len(),
        }
    }

    fn push(&mut self, url: String, depth: usize, score: f32) {
        let entry = FrontierEntry {
            url,
            depth,
            score_milli: (score.clamp(0.0, 100.0) * 1000.0) as u32,
            seq: self.next_seq,
        };
        self.next_seq = self.next_seq.saturating_add(1);
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.push(entry),
            CrawlStrategy::Bfs | CrawlStrategy::Dfs => self.deque.push_back(entry),
        }
    }

    fn push_front(&mut self, entry: FrontierEntry) {
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.push(entry),
            CrawlStrategy::Bfs => self.deque.push_front(entry),
            CrawlStrategy::Dfs => self.deque.push_back(entry),
        }
    }

    fn pop(&mut self) -> Option<FrontierEntry> {
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.pop(),
            CrawlStrategy::Bfs => self.deque.pop_front(),
            CrawlStrategy::Dfs => self.deque.pop_back(),
        }
    }

    fn snapshot_entries(&self, cap: usize) -> Vec<FrontierEntry> {
        match self.strategy {
            CrawlStrategy::BestFirst => self.heap.iter().take(cap).cloned().collect(),
            CrawlStrategy::Bfs | CrawlStrategy::Dfs => self.deque.iter().take(cap).cloned().collect(),
        }
    }

    fn restore_entries(&mut self, entries: Vec<FrontierEntry>) {
        for entry in entries {
            self.next_seq = self.next_seq.max(entry.seq.saturating_add(1));
            match self.strategy {
                CrawlStrategy::BestFirst => self.heap.push(entry),
                CrawlStrategy::Bfs | CrawlStrategy::Dfs => self.deque.push_back(entry),
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FailedCrawlEntry {
    url: String,
    depth: usize,
    reason: String,
    #[serde(default)]
    attempts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CrawlCheckpoint {
    allowed_hosts: Vec<String>,
    seen: Vec<String>,
    frontier: Vec<FrontierEntry>,
    total_crawled: usize,
    #[serde(default)]
    failed: Vec<FailedCrawlEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveRelocationReceipt {
    pub key: String,
    pub original_selector: String,
    pub relocated_selector: String,
    pub score: f32,
    pub matched_count: usize,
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
    schema_records: Vec<Value>,
    selector_matches: Vec<Value>,
    similar_matches: Vec<Value>,
    relocations: Vec<AdaptiveRelocationReceipt>,
    outbound_links: Vec<(String, String)>,
    used_browser: bool,
    extracted_page: ExtractedPage,
}

#[derive(Default)]
struct CrawlStats {
    static_count: usize,
    browser_count: usize,
    failed_count: usize,
    retried_failed_count: usize,
    robots_skipped: usize,
    peak_concurrency: usize,
    total_chunks_indexed: usize,
    resumed_from_checkpoint: bool,
    proxies_active: usize,
}

/// Crawl4AI-inspired deterministic `KeywordRelevanceScorer` for `BestFirst` deep crawling.
pub(crate) fn score_crawl_candidate(
    url: &str,
    anchor: &str,
    depth: usize,
    keywords: &[String],
) -> f32 {
    let path_lower = extract_path_only(url).to_ascii_lowercase();
    let combined_lower = format!("{path_lower} {}", anchor.to_ascii_lowercase());
    let cand_tokens: HashSet<String> = tokenize_terms(&combined_lower).into_iter().collect();

    let mut score = 1.0f32;
    if !keywords.is_empty() {
        let hits = keywords
            .iter()
            .filter(|kw| cand_tokens.contains(kw.as_str()) || path_lower.contains(kw.as_str()))
            .count();
        let overlap = (hits as f32) / (keywords.len().max(1) as f32);
        score += overlap * ZCRAWL_SCORE_KEYWORD_BOOST;
    }

    if ZCRAWL_HIGH_SIGNAL_PATH_TOKENS
        .iter()
        .any(|tok| path_lower.contains(tok))
    {
        score += ZCRAWL_SCORE_HIGH_SIGNAL_BONUS;
    }
    if ZCRAWL_LOW_SIGNAL_PATH_TOKENS
        .iter()
        .any(|tok| path_lower.contains(tok))
    {
        score = (score - ZCRAWL_SCORE_LOW_SIGNAL_PENALTY).max(0.05);
    }

    let depth_decay = 1.0 / (1.0 + (depth as f32) * ZCRAWL_SCORE_DEPTH_DECAY);
    (score * depth_decay).max(0.01)
}

#[allow(clippy::too_many_arguments)]
async fn run_adaptive_crawl(
    client: &Client,
    proxy_pool: Arc<ProxyClientPool>,
    store: &SqliteStore,
    browser: Arc<BrowserManager>,
    hub_dir: &Path,
    secrets: &[String],
    params: CrawlParams,
    cancel: &CancellationToken,
) -> Result<CrawlReport> {
    let started = Instant::now();
    let mut allowed_hosts: HashSet<String> = HashSet::new();
    let mut frontier = CrawlFrontier::new(params.strategy);
    let mut seen: HashSet<String> = HashSet::new();
    let mut dead_letters: Vec<FailedCrawlEntry> = Vec::new();
    let mut stats = CrawlStats {
        proxies_active: proxy_pool.proxy_count(),
        ..CrawlStats::default()
    };
    let mut prior_total_crawled = 0usize;

    // Optional pause/resume SQLite crawl checkpoint restore (+ dead-letter retry queue)
    if let Some(ref ck_id) = params.checkpoint_id
        && !params.reset_checkpoint
        && let Some(ck) = load_checkpoint(store, ck_id)
    {
        stats.resumed_from_checkpoint = true;
        prior_total_crawled = ck.total_crawled;
        for h in ck.allowed_hosts {
            allowed_hosts.insert(h);
        }
        for s in ck.seen {
            seen.insert(s);
        }
        frontier.restore_entries(ck.frontier);
        if params.retry_failed {
            for item in ck.failed {
                let canon = canonicalize_search_url(&item.url);
                seen.remove(&canon);
                if seen.insert(canon) {
                    let score = score_crawl_candidate(&item.url, "", item.depth, &params.keywords);
                    frontier.push(item.url, item.depth, score);
                    stats.retried_failed_count += 1;
                }
            }
        } else {
            dead_letters = ck.failed;
        }
    }

    let mut seed_origins: Vec<String> = Vec::new();
    for seed in &params.seeds {
        let parsed = parse_http_url(seed)?;
        verify_url_safe(seed).await?;
        allowed_hosts.insert(parsed.host.to_ascii_lowercase());
        if !seed_origins.contains(&parsed.origin) {
            seed_origins.push(parsed.origin.clone());
        }
        let canon = canonicalize_search_url(seed);
        if seen.insert(canon) {
            let s = score_crawl_candidate(seed, "", 0, &params.keywords) + 5.0;
            frontier.push(seed.clone(), 0, s);
        }
    }

    let sessions = Arc::new(Mutex::new(DomainSessionPool::default()));
    // Bridge live authenticated cookies (including HttpOnly on CDP/WebKit) from an already-running
    // `zbrowser` session into `zcrawl`'s static HTTP pool without spawning an idle browser.
    for seed in &params.seeds {
        if let Ok(parsed) = parse_http_url(seed)
            && let Some(cookie_hdr) = browser.cookies_header_for_url(seed).await
        {
            sessions
                .lock()
                .await
                .seed_cookie_header(&parsed.host, &cookie_hdr);
        }
    }
    let mut robots_cache: HashMap<String, RobotsRules> = HashMap::new();
    let allow_llms_fastpath = params.use_llms_txt
        && params.extract_schema.is_none()
        && params.selector.is_none()
        && params.similar_to.is_none()
        && !stats.resumed_from_checkpoint;
    if allow_llms_fastpath {
        for origin in &seed_origins {
            if let Some(doc) = llms_txt::probe_llms_txt(client, origin, true, cancel).await {
                if doc.is_full_bundle && params.format == WebExtractFormat::Markdown {
                    let clean_body = scrub_secrets(&sanitize_untrusted_markup(&doc.body), secrets);
                    let title = match doc.title.is_empty() {
                        true => origin.clone(),
                        false => doc.title.clone(),
                    };
                    let canon = canonicalize_search_url(&doc.url);
                    let chunks = chunk_markdown_by_headers(&title, &clean_body, ZSEARCH_CHUNK_MAX_CHARS);
                    let indexed = chunks.len();
                    persist_page_chunks(Some(store), &doc.url, &canon, &title, "docs", &chunks);
                    let page = ExtractedPage {
                        url: doc.url.clone(),
                        canonical_url: canon.clone(),
                        title,
                        chunks,
                        from_cache: false,
                    };
                    let packed = match params.query.is_empty() {
                        true => clean_body.chars().take(params.max_chars).collect::<String>(),
                        false => {
                            let excerpts =
                                pack_excerpts_by_bm25(&params.query, &[page], params.max_chars);
                            excerpts
                                .get(&canon)
                                .cloned()
                                .unwrap_or_else(|| clean_body.chars().take(params.max_chars).collect())
                        }
                    };
                    let elapsed_ms = started.elapsed().as_millis() as u64;
                    let rendered = format!(
                        "ZCrawl llms.txt Fast-Path: `{}` ({} chars, {} FTS5 chunks indexed in {}ms)\n\n{}",
                        doc.url,
                        clean_body.len(),
                        indexed,
                        elapsed_ms,
                        packed
                    );
                    let metadata = json!({
                        "mode": "crawl",
                        "fast_path": "llms_full_txt",
                        "llms_txt_url": doc.url,
                        "pages_crawled": 1,
                        "chunks_indexed": indexed,
                        "elapsed_ms": elapsed_ms,
                    });
                    return Ok(CrawlReport { rendered, metadata });
                }
                for link in doc.links {
                    if !passes_crawl_filters(
                        &link.url,
                        &allowed_hosts,
                        params.same_domain,
                        params.include_glob.as_ref(),
                        params.exclude_glob.as_ref(),
                    ) {
                        continue;
                    }
                    let canon = canonicalize_search_url(&link.url);
                    if seen.insert(canon) {
                        let anchor = format!("{} {}", link.title, link.description);
                        let score = score_crawl_candidate(&link.url, &anchor, 0, &params.keywords) + 2.5;
                        frontier.push(link.url, 0, score);
                    }
                }
            }
        }
    }
    if params.use_sitemap {
        for origin in &seed_origins {
            let origin_key = origin.to_ascii_lowercase();
            let rules = match robots_cache.get(&origin_key) {
                Some(r) => r.clone(),
                None => {
                    let loaded = load_robots_rules(client, Some(store), origin, cancel).await;
                    robots_cache.insert(origin_key, loaded.clone());
                    loaded
                }
            };
            let sm_urls = discover_sitemap_urls(client, origin, &rules.sitemaps, cancel).await;
            for link in sm_urls {
                if !passes_crawl_filters(
                    &link,
                    &allowed_hosts,
                    params.same_domain,
                    params.include_glob.as_ref(),
                    params.exclude_glob.as_ref(),
                ) {
                    continue;
                }
                let canon = canonicalize_search_url(&link);
                if seen.insert(canon) {
                    let score = score_crawl_candidate(&link, "", 1, &params.keywords);
                    frontier.push(link, 1, score);
                }
            }
        }
    }
    let mut results: Vec<CrawledPageResult> = Vec::new();

    let extract_opts = PageExtractOptions {
        fit_markdown: params.fit_markdown,
        fit_threshold: params.fit_threshold,
        citations: params.citations,
        extract_schema: params.extract_schema.clone(),
        selector: params.selector.clone(),
        similar_to: params.similar_to.clone(),
        adaptive: params.adaptive,
        adaptive_key: params.adaptive_key.clone(),
        virtual_scroll: params.virtual_scroll,
        scroll_steps: params.scroll_steps,
    };

    while !frontier.is_empty() && results.len() < params.max_pages && !cancel.is_cancelled() {
        let health = sample_host_health();
        let raw_wave_cap = compute_autoscaled_concurrency(params.desired_concurrency, health);
        let wave_cap = match params.render_mode {
            CrawlRenderMode::Browser => raw_wave_cap.min(ZCRAWL_BROWSER_POOL_MAX_TABS),
            _ => raw_wave_cap,
        };
        stats.peak_concurrency = stats.peak_concurrency.max(wave_cap);
        let remaining_slots = params.max_pages.saturating_sub(results.len());
        let batch_limit = wave_cap.min(remaining_slots).max(1);

        let mut batch: Vec<FrontierEntry> = Vec::with_capacity(batch_limit);
        while batch.len() < batch_limit {
            let Some(entry) = frontier.pop() else {
                break;
            };
            if params.respect_robots
                && let Ok(parsed) = parse_http_url(&entry.url)
            {
                let origin_key = parsed.origin.to_ascii_lowercase();
                if !robots_cache.contains_key(&origin_key) {
                    let rules =
                        load_robots_rules(client, Some(store), &parsed.origin, cancel).await;
                    robots_cache.insert(origin_key.clone(), rules);
                }
                if let Some(rules) = robots_cache.get(&origin_key) {
                    let path_q = extract_path_and_query(&entry.url);
                    if !rules.is_allowed(path_q) {
                        stats.robots_skipped += 1;
                        continue;
                    }
                    if let Some(delay_ms) = rules.crawl_delay_ms
                        && delay_ms > 0
                        && !batch.is_empty()
                    {
                        frontier.push_front(entry);
                        break;
                    }
                }
            }
            batch.push(entry);
        }

        if batch.is_empty() {
            continue;
        }

        let mut join_set: JoinSet<(String, usize, Result<CrawledPageResult>)> = JoinSet::new();
        for (slot_idx, entry) in batch.into_iter().enumerate() {
            let proxy_pool_cl = proxy_pool.clone();
            let store_cl = store.clone();
            let browser_cl = browser.clone();
            let sessions_cl = sessions.clone();
            let secrets_cl = secrets.to_vec();
            let cancel_cl = cancel.clone();
            let render_mode = params.render_mode;
            let format = params.format;
            let opts_cl = extract_opts.clone();
            let collect_links = entry.depth < params.max_depth;
            let worker_slot = slot_idx % ZCRAWL_BROWSER_POOL_MAX_TABS;

            join_set.spawn(async move {
                let url_owned = entry.url.clone();
                let depth = entry.depth;
                let res = crawl_single_page(
                    &proxy_pool_cl,
                    &store_cl,
                    &browser_cl,
                    &sessions_cl,
                    &url_owned,
                    depth,
                    worker_slot,
                    render_mode,
                    format,
                    &opts_cl,
                    collect_links,
                    &secrets_cl,
                    &cancel_cl,
                )
                .await;
                (url_owned, depth, res)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            match joined {
                Ok((_, _, Ok(page))) => {
                    if page.used_browser {
                        stats.browser_count += 1;
                    } else {
                        stats.static_count += 1;
                    }
                    stats.total_chunks_indexed += page.extracted_page.chunks.len();

                    if page.depth < params.max_depth {
                        for (link, anchor) in &page.outbound_links {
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
                                let score = score_crawl_candidate(
                                    link,
                                    anchor,
                                    page.depth + 1,
                                    &params.keywords,
                                );
                                frontier.push(link.clone(), page.depth + 1, score);
                            }
                        }
                    }
                    results.push(page);
                }
                Ok((failed_url, depth, Err(err))) => {
                    stats.failed_count += 1;
                    if dead_letters.len() < ZCRAWL_CHECKPOINT_MAX_FAILED {
                        dead_letters.push(FailedCrawlEntry {
                            url: failed_url,
                            depth,
                            reason: err.to_string(),
                            attempts: 1,
                        });
                    }
                }
                Err(_) => {
                    stats.failed_count += 1;
                }
            }
        }
    }

    // Persist pause/resume checkpoint + dead-letter failed queue
    if let Some(ref ck_id) = params.checkpoint_id {
        let ck = CrawlCheckpoint {
            allowed_hosts: allowed_hosts.iter().cloned().collect(),
            seen: seen
                .iter()
                .take(ZCRAWL_CHECKPOINT_MAX_SEEN)
                .cloned()
                .collect(),
            frontier: frontier.snapshot_entries(ZCRAWL_CHECKPOINT_MAX_FRONTIER),
            total_crawled: prior_total_crawled + results.len(),
            failed: dead_letters
                .iter()
                .take(ZCRAWL_CHECKPOINT_MAX_FAILED)
                .cloned()
                .collect(),
        };
        save_checkpoint(store, ck_id, &ck);
    }

    if results.is_empty() {
        return Err(ZenkoError::Tool(format!(
            "zcrawl failed to fetch any pages (failed={}, robots_skipped={}, frontier_remaining={})",
            stats.failed_count,
            stats.robots_skipped,
            frontier.len()
        )));
    }

    // Optional jailed JSON export (`hub:artifacts/scrapes/<slug>.json`)
    let export_hub_path = match params.export_name.as_deref() {
        Some(slug) => Some(write_jailed_scrape_export(
            hub_dir,
            slug,
            &params,
            &results,
            secrets,
        )?),
        None => None,
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let rendered = format_crawl_report(
        &params,
        &results,
        &stats,
        frontier.len(),
        export_hub_path.as_deref(),
        elapsed_ms,
    );

    let all_records: Vec<Value> = results
        .iter()
        .flat_map(|p| p.schema_records.iter().cloned())
        .take(ZCRAWL_SCHEMA_MAX_RECORDS)
        .collect();
    let all_relocations: Vec<AdaptiveRelocationReceipt> = results
        .iter()
        .flat_map(|p| p.relocations.iter().cloned())
        .collect();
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
                "schema_records": p.schema_records.len(),
                "selector_matches": p.selector_matches.len(),
                "similar_matches": p.similar_matches.len(),
                "relocations": p.relocations.len(),
            })
        })
        .collect();

    Ok(CrawlReport {
        rendered,
        metadata: json!({
            "strategy": params.strategy.as_str(),
            "pages_crawled": results.len(),
            "static_pages": stats.static_count,
            "browser_pages": stats.browser_count,
            "failed_pages": stats.failed_count,
            "dead_letter_count": dead_letters.len(),
            "retried_failed_count": stats.retried_failed_count,
            "proxies_active": stats.proxies_active,
            "robots_skipped": stats.robots_skipped,
            "peak_concurrency": stats.peak_concurrency,
            "chunks_indexed": stats.total_chunks_indexed,
            "frontier_remaining": frontier.len(),
            "resumed_from_checkpoint": stats.resumed_from_checkpoint,
            "checkpoint_id": params.checkpoint_id,
            "export_hub_path": export_hub_path,
            "export_format": params.export_format.as_str(),
            "extracted_records_count": all_records.len(),
            "relocations": all_relocations,
            "elapsed_ms": elapsed_ms,
            "pages": page_meta,
        }),
    })
}

#[derive(Clone)]
struct PageExtractOptions {
    fit_markdown: bool,
    fit_threshold: f32,
    citations: bool,
    extract_schema: Option<CssExtractSchema>,
    selector: Option<String>,
    similar_to: Option<String>,
    adaptive: bool,
    adaptive_key: Option<String>,
    virtual_scroll: bool,
    scroll_steps: usize,
}

#[allow(clippy::too_many_arguments)]
async fn crawl_single_page(
    proxy_pool: &ProxyClientPool,
    store: &SqliteStore,
    browser: &BrowserManager,
    sessions: &Arc<Mutex<DomainSessionPool>>,
    url: &str,
    depth: usize,
    worker_slot: usize,
    render_mode: CrawlRenderMode,
    format: WebExtractFormat,
    opts: &PageExtractOptions,
    collect_links: bool,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<CrawledPageResult> {
    let parsed = parse_http_url(url)?;
    let host = parsed.host.to_ascii_lowercase();
    let canonical = canonicalize_search_url(url);
    let slot_name = format!("zcrawl_w{worker_slot}");

    let backoff = sessions.lock().await.wait_duration_for(&host);
    if !backoff.is_zero() {
        tokio::select! {
            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
            _ = tokio::time::sleep(backoff.min(Duration::from_secs(5))) => {}
        }
    }

    let learned_requires_browser = render_mode == CrawlRenderMode::Adaptive
        && store
            .get_web_domain_profile(&host)
            .ok()
            .flatten()
            .is_some_and(|p| p.render_hint == DomainRenderHint::RequiresBrowser);

    if render_mode == CrawlRenderMode::Browser || learned_requires_browser {
        if let Ok(rendered) = browser
            .render_spa_page_ex(
                url,
                18_000,
                opts.virtual_scroll,
                opts.scroll_steps,
                &slot_name,
            )
            .await
            && (!rendered.markdown.trim().is_empty() || !rendered.html.trim().is_empty())
        {
            let _ = store.record_web_domain_outcome(&host, true, false);
            let has_html = !rendered.html.trim().is_empty();
            let structured_data = match has_html {
                true => Some(extract_structured_data(
                    &rendered.html,
                    Some(&parsed.origin),
                    Some(&parsed.base_dir),
                )),
                false => None,
            };
            let outbound_links = match has_html && collect_links {
                true => {
                    extract_html_links_with_anchors(&rendered.html, &parsed.origin, &parsed.base_dir)
                }
                false => Vec::new(),
            };
            let (schema_records, selector_matches, similar_matches, relocations) = match has_html
                && (opts.extract_schema.is_some()
                    || opts.selector.is_some()
                    || opts.similar_to.is_some())
            {
                true => run_dom_extractions(
                    store,
                    &host,
                    &rendered.html,
                    Some(&parsed.origin),
                    Some(&parsed.base_dir),
                    opts,
                    secrets,
                )?,
                false => (Vec::new(), Vec::new(), Vec::new(), Vec::new()),
            };
            let md = apply_markdown_filters(
                &rendered.markdown,
                opts.fit_markdown,
                opts.fit_threshold,
                opts.citations,
            );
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
            let title = scrub_secrets(
                &sanitize_untrusted_markup(rendered.title.as_deref().unwrap_or(&host)),
                secrets,
            );
            let safe_md = scrub_secrets(&sanitize_untrusted_markup(&combined_md), secrets);
            let chunks = chunk_markdown_by_headers(&title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
            persist_page_chunks(store_opt(store), url, &canonical, &title, "crawl", &chunks);
            return Ok(CrawledPageResult {
                url: url.to_string(),
                depth,
                title: title.clone(),
                markdown: safe_md,
                structured: structured_data,
                schema_records,
                selector_matches,
                similar_matches,
                relocations,
                outbound_links,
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

    let req_client = proxy_pool.next_client();
    let (final_url, content_type, raw_bytes) =
        fetch_with_session(&req_client, sessions, store, url, cancel).await?;
    if is_pdf_payload(content_type.as_deref(), &final_url, &raw_bytes)
        && let Some(pdf_text) = extract_pdf_text(&raw_bytes, ZSEARCH_PDF_MAX_CHARS)
    {
        let safe_title = scrub_secrets(&sanitize_untrusted_markup(&final_url), secrets);
        let safe_md = scrub_secrets(&sanitize_untrusted_markup(&pdf_text), secrets);
        let chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(
            store_opt(store),
            &final_url,
            &canonical,
            &safe_title,
            "crawl",
            &chunks,
        );
        return Ok(CrawledPageResult {
            url: final_url.clone(),
            depth,
            title: safe_title.clone(),
            markdown: safe_md,
            structured: None,
            schema_records: Vec::new(),
            selector_matches: Vec::new(),
            similar_matches: Vec::new(),
            relocations: Vec::new(),
            outbound_links: Vec::new(),
            used_browser: false,
            extracted_page: ExtractedPage {
                url: final_url,
                canonical_url: canonical,
                title: safe_title,
                chunks,
                from_cache: false,
            },
        });
    }
    let body = String::from_utf8_lossy(&raw_bytes).into_owned();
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
        true => extract_html_links_with_anchors(&body, origin, base_dir),
        false => Vec::new(),
    };

    // Pure-Rust DOM extraction: Crawl4AI CSS schema, rust-webscraper selector, Scrapling adaptive & find_similar
    let (schema_records, selector_matches, similar_matches, relocations) = match is_html
        && (opts.extract_schema.is_some() || opts.selector.is_some() || opts.similar_to.is_some())
    {
        true => run_dom_extractions(
            store,
            &final_host,
            &body,
            Some(origin),
            Some(base_dir),
            opts,
            secrets,
        )?,
        false => (Vec::new(), Vec::new(), Vec::new(), Vec::new()),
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
        && let Ok(spa) = browser
            .render_spa_page_ex(
                &final_url,
                18_000,
                opts.virtual_scroll,
                opts.scroll_steps,
                &slot_name,
            )
            .await
        && spa.markdown.trim().len() > md.trim().len()
    {
        if spa.title.is_some() {
            title_opt = spa.title;
        }
        md = spa.markdown;
        used_browser = true;
    }

    let _ = store.record_web_domain_outcome(&final_host, used_browser, false);

    if is_html {
        md = apply_markdown_filters(&md, opts.fit_markdown, opts.fit_threshold, opts.citations);
    }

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
        schema_records,
        selector_matches,
        similar_matches,
        relocations,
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

fn apply_markdown_filters(md: &str, fit_markdown: bool, fit_threshold: f32, citations: bool) -> String {
    let mut out = match fit_markdown {
        true => prune_to_fit_markdown(md, fit_threshold),
        false => md.to_string(),
    };
    if citations {
        out = markdown_with_citations(&out);
    }
    out
}

/// Executes declarative CSS schema, quick selector, Scrapling adaptive save/relocate, and
/// `find_similar` extraction over a single flat-arena `DomTree` pass.
fn run_dom_extractions(
    store: &SqliteStore,
    host: &str,
    html: &str,
    origin: Option<&str>,
    base_dir: Option<&str>,
    opts: &PageExtractOptions,
    secrets: &[String],
) -> Result<(Vec<Value>, Vec<Value>, Vec<Value>, Vec<AdaptiveRelocationReceipt>)> {
    let dom = DomTree::parse(html);
    let mut schema_records = Vec::new();
    let mut selector_matches = Vec::new();
    let mut similar_matches = Vec::new();
    let mut relocations = Vec::new();

    if let Some(ref schema) = opts.extract_schema {
        let key = schema
            .adaptive_key
            .as_deref()
            .or(opts.adaptive_key.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match schema.name.trim().is_empty() {
                true => schema.base_selector.as_str(),
                false => schema.name.as_str(),
            });

        let (initial_nodes, initial_records) = extract_by_schema(&dom, schema, origin, base_dir)?;
        let (resolved_nodes, relocated) = resolve_nodes_with_adaptive(
            store,
            host,
            &dom,
            &schema.base_selector,
            key,
            initial_nodes,
            opts.adaptive,
            &mut relocations,
        );
        let records = match relocated {
            true => extract_records_from_base_nodes(&dom, &resolved_nodes, &schema.fields, origin, base_dir)?,
            false => initial_records,
        };
        schema_records = scrub_json_values(records, secrets);
    }

    if let Some(ref sel) = opts.selector {
        let key = opts.adaptive_key.as_deref().unwrap_or(sel.as_str());
        let (initial_nodes, initial_items) =
            extract_by_selector(&dom, sel, origin, base_dir, ZCRAWL_SCHEMA_MAX_RECORDS)?;
        let (resolved_nodes, relocated) = resolve_nodes_with_adaptive(
            store,
            host,
            &dom,
            sel,
            key,
            initial_nodes,
            opts.adaptive,
            &mut relocations,
        );
        let items = match relocated {
            true => format_matched_nodes(&dom, &resolved_nodes, origin, base_dir),
            false => initial_items,
        };
        selector_matches = scrub_json_values(items, secrets);
    }

    if let Some(ref seed_sel) = opts.similar_to {
        let compiled = CssSelectorList::parse(seed_sel)?;
        if let Some(&seed_node) = dom.select(0, &compiled).first() {
            let peers = find_similar_elements(&dom, seed_node, ZCRAWL_ADAPTIVE_MIN_SCORE, 60);
            let mut ids = vec![seed_node];
            ids.extend(peers.iter().map(|p| p.node_id));
            similar_matches =
                scrub_json_values(format_matched_nodes(&dom, &ids, origin, base_dir), secrets);
        }
    }

    Ok((schema_records, selector_matches, similar_matches, relocations))
}

/// Shared adaptive save/relocate resolver (zero duplication between `extract_schema` and `selector`).
#[allow(clippy::too_many_arguments)]
fn resolve_nodes_with_adaptive(
    store: &SqliteStore,
    host: &str,
    dom: &DomTree,
    original_selector: &str,
    key: &str,
    initial_nodes: Vec<usize>,
    adaptive: bool,
    relocations: &mut Vec<AdaptiveRelocationReceipt>,
) -> (Vec<usize>, bool) {
    match (initial_nodes.is_empty(), adaptive) {
        (false, true) => {
            if let Some(fp) = ElementFingerprint::capture(dom, initial_nodes[0], original_selector) {
                save_fingerprint(store, host, key, &fp);
            }
            (initial_nodes, false)
        }
        (false, false) | (true, false) => (initial_nodes, false),
        (true, true) => {
            let Some(saved_fp) = load_fingerprint(store, host, key) else {
                return (Vec::new(), false);
            };
            let relocated = relocate_all_matching(
                dom,
                0,
                &saved_fp,
                ZCRAWL_ADAPTIVE_MIN_SCORE,
                ZCRAWL_SCHEMA_MAX_RECORDS,
            );
            let Some(first) = relocated.first() else {
                return (Vec::new(), false);
            };
            let ids: Vec<usize> = relocated.iter().map(|m| m.node_id).collect();
            relocations.push(AdaptiveRelocationReceipt {
                key: key.to_string(),
                original_selector: original_selector.to_string(),
                relocated_selector: first.generated_selector.clone(),
                score: first.score,
                matched_count: relocated.len(),
            });
            if let Some(refreshed) =
                ElementFingerprint::capture(dom, first.node_id, &first.generated_selector)
            {
                save_fingerprint(store, host, key, &refreshed);
            }
            (ids, true)
        }
    }
}

fn scrub_json_values(items: Vec<Value>, secrets: &[String]) -> Vec<Value> {
    items
        .into_iter()
        .map(|v| scrub_json_value(v, secrets))
        .collect()
}

fn scrub_json_value(v: Value, secrets: &[String]) -> Value {
    match v {
        Value::String(s) => Value::String(scrub_secrets(&sanitize_untrusted_markup(&s), secrets)),
        Value::Array(arr) => Value::Array(arr.into_iter().map(|i| scrub_json_value(i, secrets)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, val)| (k, scrub_json_value(val, secrets)))
                .collect(),
        ),
        other => other,
    }
}

fn checkpoint_kv_key(slug: &str) -> String {
    format!("{ZCRAWL_KV_CHECKPOINT_PREFIX}{slug}")
}

fn load_checkpoint(store: &SqliteStore, slug: &str) -> Option<CrawlCheckpoint> {
    let raw = store.get_kv(&checkpoint_kv_key(slug)).ok()??;
    serde_json::from_str(&raw).ok()
}

fn save_checkpoint(store: &SqliteStore, slug: &str, ck: &CrawlCheckpoint) {
    if let Ok(raw) = serde_json::to_string(ck) {
        let _ = store.set_kv(&checkpoint_kv_key(slug), &raw);
    }
}

fn write_jailed_scrape_export(
    hub_dir: &Path,
    slug: &str,
    params: &CrawlParams,
    results: &[CrawledPageResult],
    secrets: &[String],
) -> Result<String> {
    let dir = hub_dir.join(HUB_SUBDIR_ARTIFACTS_SCRAPES);
    std::fs::create_dir_all(&dir)
        .map_err(|e| ZenkoError::Tool(format!("failed to create scrapes export dir: {e}")))?;
    let ext = params.export_format.extension();
    let filename = format!("{slug}.{ext}");
    let full_path = dir.join(&filename);

    let serialized = match params.export_format {
        CrawlExportFormat::Json => {
            let payload = json!({
                "strategy": params.strategy.as_str(),
                "query": params.query,
                "pages": results.iter().map(|p| json!({
                    "url": p.url,
                    "title": p.title,
                    "depth": p.depth,
                    "used_browser": p.used_browser,
                    "schema_records": p.schema_records,
                    "selector_matches": p.selector_matches,
                    "similar_matches": p.similar_matches,
                    "relocations": p.relocations,
                    "structured": p.structured,
                })).collect::<Vec<_>>(),
            });
            serde_json::to_string_pretty(&payload)
                .map_err(|e| ZenkoError::Tool(format!("failed to serialize scrape export: {e}")))?
        }
        CrawlExportFormat::Jsonl => {
            let mut lines: Vec<String> = Vec::new();
            for p in results {
                let items: &[Value] = if !p.schema_records.is_empty() {
                    &p.schema_records
                } else if !p.selector_matches.is_empty() {
                    &p.selector_matches
                } else {
                    &[]
                };
                if items.is_empty() {
                    let row = json!({
                        "url": p.url,
                        "title": p.title,
                        "depth": p.depth,
                        "used_browser": p.used_browser,
                        "markdown": p.markdown,
                    });
                    if let Ok(line) = serde_json::to_string(&row) {
                        lines.push(line);
                    }
                } else {
                    for rec in items {
                        let mut obj = match rec.clone() {
                            Value::Object(m) => m,
                            other => {
                                let mut m = serde_json::Map::new();
                                m.insert("value".into(), other);
                                m
                            }
                        };
                        obj.entry("_source_url".to_string())
                            .or_insert_with(|| Value::String(p.url.clone()));
                        if let Ok(line) = serde_json::to_string(&Value::Object(obj)) {
                            lines.push(line);
                        }
                    }
                }
            }
            lines.join("\n")
        }
        CrawlExportFormat::Csv => {
            let records: Vec<Value> = results
                .iter()
                .flat_map(|p| {
                    let src = match !p.schema_records.is_empty() {
                        true => p.schema_records.as_slice(),
                        false => p.selector_matches.as_slice(),
                    };
                    src.iter().cloned()
                })
                .collect();
            if !records.is_empty() {
                records_to_csv(&records)
            } else {
                let tables: Vec<_> = results
                    .iter()
                    .filter_map(|p| p.structured.as_ref())
                    .flat_map(|s| s.tables.iter().cloned())
                    .collect();
                if !tables.is_empty() {
                    tables_to_csv(&tables)
                } else {
                    let mut out = format_csv_row(&[
                        "url".into(),
                        "title".into(),
                        "depth".into(),
                        "used_browser".into(),
                    ]);
                    out.push('\n');
                    for p in results {
                        out.push_str(&format_csv_row(&[
                            p.url.clone(),
                            p.title.clone(),
                            p.depth.to_string(),
                            p.used_browser.to_string(),
                        ]));
                        out.push('\n');
                    }
                    out
                }
            }
        }
    };

    let scrubbed = scrub_secrets(&serialized, secrets);
    std::fs::write(&full_path, scrubbed)
        .map_err(|e| ZenkoError::Tool(format!("failed to write scrape export: {e}")))?;
    Ok(format!("hub:{HUB_SUBDIR_ARTIFACTS_SCRAPES}/{filename}"))
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in raw.trim().chars() {
        match ch {
            c if c.is_ascii_alphanumeric() => {
                out.push(c.to_ascii_lowercase());
                prev_sep = false;
            }
            '-' | '_' | ' ' | '.' if !prev_sep => {
                out.push('-');
                prev_sep = true;
            }
            _ => {}
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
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
) -> Result<(String, Option<String>, Vec<u8>)> {
    let mut attempt = 0u8;
    loop {
        let mut current = initial_url.to_string();
        let mut redirects = 0usize;
        let outcome = loop {
            let parsed = verify_url_safe(&current).await?;
            current = parsed.normalized.clone();
            let cookie_hdr = sessions.lock().await.cookie_header(&parsed.host);

            let mut req = client
                .get(&parsed.normalized)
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
                sessions.lock().await.absorb_set_cookie_headers(
                    &parsed.host,
                    set_cookies.iter().map(String::as_str),
                );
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
                break Err((
                    true,
                    wait,
                    format!("HTTP {} from {}", status.as_u16(), current),
                ));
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
            let is_pdf = ct
                .as_deref()
                .is_some_and(|c| c.to_ascii_lowercase().contains("application/pdf"))
                || extract_path_only(&current).to_ascii_lowercase().ends_with(".pdf");
            let byte_cap = match is_pdf {
                true => ZSEARCH_PDF_MAX_BYTES,
                false => ZSEARCH_MAX_PAGE_BYTES,
            };
            let bytes = read_capped_bytes(resp, byte_cap).await?;
            break Ok((current, ct, bytes));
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
    let after_scheme = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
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
    frontier_remaining: usize,
    export_hub_path: Option<&str>,
    elapsed_ms: u64,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "ZCrawl Summary: {} page(s) crawled in {}ms (strategy={}, static={}, browser={}, failed={}, robots_skipped={}, peak_concurrency={}, fts5_chunks_indexed={}, frontier_remaining={})\n",
        results.len(),
        elapsed_ms,
        params.strategy.as_str(),
        stats.static_count,
        stats.browser_count,
        stats.failed_count,
        stats.robots_skipped,
        stats.peak_concurrency,
        stats.total_chunks_indexed,
        frontier_remaining,
    ));
    if let Some(ref ck) = params.checkpoint_id {
        out.push_str(&format!(
            "Checkpoint `{ck}` updated (resumed={}, remaining_frontier={frontier_remaining}).\n",
            stats.resumed_from_checkpoint
        ));
    }
    if let Some(hub_path) = export_hub_path {
        out.push_str(&format!(
            "Structured {} dataset exported to `{hub_path}`.\n",
            params.export_format.as_str().to_ascii_uppercase()
        ));
    }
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

    // Surface adaptive self-healing selector relocations clearly
    let relocations: Vec<&AdaptiveRelocationReceipt> =
        results.iter().flat_map(|p| p.relocations.iter()).collect();
    if !relocations.is_empty() {
        out.push_str("## Adaptive Self-Healing Relocations\n");
        for r in &relocations {
            out.push_str(&format!(
                "- key=`{}`: `{}` -> `{}` (confidence={:.2}, matches={})\n",
                r.key, r.original_selector, r.relocated_selector, r.score, r.matched_count
            ));
        }
        out.push('\n');
    }

    // Surface zero-LLM CSS schema records / selector matches / find_similar peers first
    let all_records: Vec<Value> = results
        .iter()
        .flat_map(|p| p.schema_records.iter().cloned())
        .take(50)
        .collect();
    if !all_records.is_empty() {
        out.push_str(&format!(
            "## Extracted Schema Records ({} shown)\n```json\n{}\n```\n\n",
            all_records.len(),
            serde_json::to_string_pretty(&all_records).unwrap_or_default()
        ));
    }

    let all_sel: Vec<Value> = results
        .iter()
        .flat_map(|p| p.selector_matches.iter().cloned())
        .take(30)
        .collect();
    if !all_sel.is_empty() {
        out.push_str(&format!(
            "## Selector Matches ({} shown)\n```json\n{}\n```\n\n",
            all_sel.len(),
            serde_json::to_string_pretty(&all_sel).unwrap_or_default()
        ));
    }

    let all_sim: Vec<Value> = results
        .iter()
        .flat_map(|p| p.similar_matches.iter().cloned())
        .take(30)
        .collect();
    if !all_sim.is_empty() {
        out.push_str(&format!(
            "## Similar Elements ({} shown)\n```json\n{}\n```\n\n",
            all_sim.len(),
            serde_json::to_string_pretty(&all_sim).unwrap_or_default()
        ));
    }

    let remaining_budget = params.max_chars.saturating_sub(out.len()).max(800);
    match (
        params.query.is_empty(),
        all_records.is_empty() && all_sel.is_empty() && all_sim.is_empty(),
    ) {
        (false, _) => {
            let extracted_pages: Vec<ExtractedPage> =
                results.iter().map(|r| r.extracted_page.clone()).collect();
            let packed = pack_excerpts_by_bm25(&params.query, &extracted_pages, remaining_budget);
            out.push_str(&format!("## BM25 Ranked Excerpts for `{}`\n\n", params.query));
            for p in results {
                if let Some(excerpt) = packed.get(&p.url) {
                    out.push_str(&format!("### {} — {}\n{}\n\n", p.title, p.url, excerpt));
                }
            }
        }
        (true, true) => {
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
        (true, false) => {}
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
    use zenko_core::{CssExtractField, CssExtractFieldKind};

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

    #[test]
    fn best_first_frontier_prioritizes_keyword_matching_docs_over_low_signal_links() {
        let kws = vec!["rust".to_string(), "async".to_string(), "tokio".to_string()];
        let mut frontier = CrawlFrontier::new(CrawlStrategy::BestFirst);

        let low = score_crawl_candidate("https://site.dev/login", "Sign in", 1, &kws);
        let mid = score_crawl_candidate("https://site.dev/about", "About Us", 1, &kws);
        let high = score_crawl_candidate(
            "https://site.dev/docs/rust-async-guide",
            "Tokio Async Rust Reference",
            1,
            &kws,
        );
        frontier.push("https://site.dev/login".into(), 1, low);
        frontier.push("https://site.dev/about".into(), 1, mid);
        frontier.push("https://site.dev/docs/rust-async-guide".into(), 1, high);

        assert_eq!(
            frontier.pop().expect("first").url,
            "https://site.dev/docs/rust-async-guide"
        );
        assert_eq!(frontier.pop().expect("second").url, "https://site.dev/about");
        assert_eq!(frontier.pop().expect("third").url, "https://site.dev/login");
    }

    #[test]
    fn adaptive_schema_extraction_persists_sqlite_fingerprint_and_heals_after_redesign() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("zenko_zcrawl_p9_{nonce}"));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let store = SqliteStore::open(&tmp.join("test.db")).expect("db");

        let schema = CssExtractSchema {
            name: "releases".into(),
            base_selector: "article.release-card".into(),
            adaptive_key: Some("release_card".into()),
            fields: vec![
                CssExtractField {
                    name: "title".into(),
                    selector: "h2".into(),
                    kind: CssExtractFieldKind::Text,
                    attribute: None,
                    fields: vec![],
                },
                CssExtractField {
                    name: "tag".into(),
                    selector: "span".into(),
                    kind: CssExtractFieldKind::Text,
                    attribute: None,
                    fields: vec![],
                },
            ],
        };
        let opts = PageExtractOptions {
            fit_markdown: true,
            fit_threshold: ZCRAWL_DEFAULT_FIT_THRESHOLD,
            citations: false,
            extract_schema: Some(schema),
            selector: None,
            similar_to: None,
            adaptive: true,
            adaptive_key: Some("release_card".into()),
            virtual_scroll: false,
            scroll_steps: ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS,
        };

        // Day 1: original layout succeeds and saves fingerprint in SQLite KV
        let html_day1 = r#"
        <html><body><main id="releases">
          <article class="release-card" data-testid="release-item"><h2>Zenko v0.0.69</h2><span>v0.0.69</span></article>
          <article class="release-card" data-testid="release-item"><h2>Zenko v0.0.68</h2><span>v0.0.68</span></article>
        </main></body></html>"#;
        let (recs1, _, _, relocs1) = run_dom_extractions(
            &store,
            "zenko.dev",
            html_day1,
            Some("https://zenko.dev"),
            Some("/"),
            &opts,
            &[],
        )
        .expect("day1");
        assert_eq!(recs1.len(), 2);
        assert!(relocs1.is_empty());

        // Day 2: site renames `.release-card` -> `.changelog-box css-9a8b7c`
        let html_day2 = r#"
        <html><body><main id="releases">
          <article class="changelog-box css-9a8b7c" data-testid="release-item"><h2>Zenko v0.0.70</h2><span>v0.0.70</span></article>
          <article class="changelog-box css-9a8b7c" data-testid="release-item"><h2>Zenko v0.0.69</h2><span>v0.0.69</span></article>
        </main></body></html>"#;
        let (recs2, _, _, relocs2) = run_dom_extractions(
            &store,
            "zenko.dev",
            html_day2,
            Some("https://zenko.dev"),
            Some("/"),
            &opts,
            &[],
        )
        .expect("day2");
        assert_eq!(recs2.len(), 2);
        assert_eq!(recs2[0]["title"], "Zenko v0.0.70");
        assert_eq!(recs2[1]["tag"], "v0.0.69");
        assert_eq!(relocs2.len(), 1);
        assert!(relocs2[0].score >= ZCRAWL_ADAPTIVE_MIN_SCORE);

        // Checkpoint save & load roundtrip (including dead-letter failed queue) + jailed JSON/JSONL/CSV export with secret scrubbing
        let ck = CrawlCheckpoint {
            allowed_hosts: vec!["zenko.dev".into()],
            seen: vec!["https://zenko.dev/".into()],
            frontier: vec![FrontierEntry {
                url: "https://zenko.dev/docs".into(),
                depth: 1,
                score_milli: 2500,
                seq: 1,
            }],
            total_crawled: 1,
            failed: vec![FailedCrawlEntry {
                url: "https://zenko.dev/flaky".into(),
                depth: 1,
                reason: "HTTP 503".into(),
                attempts: 1,
            }],
        };
        save_checkpoint(&store, "docs-wave", &ck);
        let loaded = load_checkpoint(&store, "docs-wave").expect("loaded checkpoint");
        assert_eq!(loaded.frontier.len(), 1);
        assert_eq!(loaded.frontier[0].url, "https://zenko.dev/docs");
        assert_eq!(loaded.failed.len(), 1);
        assert_eq!(loaded.failed[0].url, "https://zenko.dev/flaky");

        let mut dummy_params = CrawlParams {
            seeds: vec!["https://zenko.dev".into()],
            strategy: CrawlStrategy::BestFirst,
            keywords: vec!["zenko".into()],
            max_pages: 5,
            max_depth: 1,
            desired_concurrency: 2,
            max_chars: 4000,
            render_mode: CrawlRenderMode::Http,
            format: WebExtractFormat::Markdown,
            fit_markdown: true,
            fit_threshold: ZCRAWL_DEFAULT_FIT_THRESHOLD,
            citations: true,
            extract_schema: None,
            selector: None,
            similar_to: None,
            adaptive: true,
            adaptive_key: None,
            checkpoint_id: Some("docs-wave".into()),
            reset_checkpoint: false,
            retry_failed: true,
            export_name: Some("My Releases!".into()),
            export_format: CrawlExportFormat::Json,
            virtual_scroll: false,
            scroll_steps: ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS,
            same_domain: true,
            respect_robots: true,
            use_sitemap: false,
            use_llms_txt: false,
            query: "zenko".into(),
            include_glob: None,
            exclude_glob: None,
        };
        let dummy_page = CrawledPageResult {
            url: "https://zenko.dev".into(),
            depth: 0,
            title: "Zenko Releases".into(),
            markdown: "Token sk-live-secret-999".into(),
            structured: None,
            schema_records: vec![json!({"title": "v0.0.70", "token": "sk-live-secret-999"})],
            selector_matches: vec![],
            similar_matches: vec![],
            relocations: relocs2,
            outbound_links: vec![],
            used_browser: false,
            extracted_page: ExtractedPage {
                url: "https://zenko.dev".into(),
                canonical_url: "https://zenko.dev".into(),
                title: "Zenko Releases".into(),
                chunks: vec![],
                from_cache: false,
            },
        };
        let hub_path = write_jailed_scrape_export(
            &tmp,
            &sanitize_slug("My Releases!"),
            &dummy_params,
            &[dummy_page],
            &["sk-live-secret-999".to_string()],
        )
        .expect("export");
        assert_eq!(hub_path, "hub:artifacts/scrapes/my-releases.json");
        let exported =
            std::fs::read_to_string(tmp.join(HUB_SUBDIR_ARTIFACTS_SCRAPES).join("my-releases.json"))
                .expect("read export");
        assert!(exported.contains("v0.0.70"));
        assert!(!exported.contains("sk-live-secret-999"), "secret must be scrubbed");

        // Verify JSONL and CSV exports with secret scrubbing
        let dummy_page2 = CrawledPageResult {
            url: "https://zenko.dev".into(),
            depth: 0,
            title: "Zenko Releases".into(),
            markdown: String::new(),
            structured: None,
            schema_records: vec![json!({"title": "v0.0.73", "token": "sk-live-secret-999"})],
            selector_matches: vec![],
            similar_matches: vec![],
            relocations: vec![],
            outbound_links: vec![],
            used_browser: false,
            extracted_page: ExtractedPage {
                url: "https://zenko.dev".into(),
                canonical_url: "https://zenko.dev".into(),
                title: "Zenko Releases".into(),
                chunks: vec![],
                from_cache: false,
            },
        };
        dummy_params.export_format = CrawlExportFormat::Jsonl;
        let jsonl_hub = write_jailed_scrape_export(
            &tmp,
            "my-releases",
            &dummy_params,
            std::slice::from_ref(&dummy_page2),
            &["sk-live-secret-999".to_string()],
        )
        .expect("jsonl export");
        assert_eq!(jsonl_hub, "hub:artifacts/scrapes/my-releases.jsonl");
        let jsonl_raw = std::fs::read_to_string(
            tmp.join(HUB_SUBDIR_ARTIFACTS_SCRAPES).join("my-releases.jsonl"),
        )
        .expect("read jsonl");
        assert!(jsonl_raw.contains("\"_source_url\":\"https://zenko.dev\""));
        assert!(!jsonl_raw.contains("sk-live-secret-999"));

        dummy_params.export_format = CrawlExportFormat::Csv;
        let csv_hub = write_jailed_scrape_export(
            &tmp,
            "my-releases",
            &dummy_params,
            &[dummy_page2],
            &["sk-live-secret-999".to_string()],
        )
        .expect("csv export");
        assert_eq!(csv_hub, "hub:artifacts/scrapes/my-releases.csv");
        let csv_raw = std::fs::read_to_string(
            tmp.join(HUB_SUBDIR_ARTIFACTS_SCRAPES).join("my-releases.csv"),
        )
        .expect("read csv");
        assert!(csv_raw.starts_with("title,token\n"));
        assert!(!csv_raw.contains("sk-live-secret-999"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
