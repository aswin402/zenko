//! Concurrent bounded page extraction, Markdown-header chunking, SQLite FTS5 caching,
//! and BM25 token-budget excerpt packing for `zsearch` (zero regex, SSRF-hardened).

use crate::html_md::{html_to_readable_markdown, should_parse_as_html};
use crate::social_fastpath::try_fetch_social_fastpath;
use crate::web::{parse_http_url, verify_url_safe};
use crate::zcrawl::structured::{extract_structured_data, format_structured_markdown};
use crate::zsearch::fusion::{canonicalize_search_url, url_host_matches_domain};
use crate::zsearch::pdf::{extract_pdf_text, is_pdf_payload};
use crate::zsearch::xml_fsm::parse_timedtext_captions;
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use zenko_browser::BrowserManager;
use zenko_core::{
    DEFAULT_WEB_FETCH_MAX_REDIRECTS, DEFAULT_WEB_FETCH_USER_AGENT, DomainRenderHint, Result,
    WebResearchChunkInput, ZBROWSER_SPA_MAX_TEXT_CHARS, ZBROWSER_SPA_MIN_HTML_BYTES,
    ZBROWSER_SPA_SHELL_MARKERS, ZSEARCH_API_USER_AGENT, ZSEARCH_BM25_B, ZSEARCH_BM25_K1,
    ZSEARCH_CHUNK_MAX_CHARS, ZSEARCH_CHUNK_MIN_CHARS, ZSEARCH_CRATES_IO_URL,
    ZSEARCH_DOCS_CACHE_TTL_SECS, ZSEARCH_DOCS_DOMAINS, ZSEARCH_GITHUB_RAW_BASE,
    ZSEARCH_MAX_CHUNKS_PER_PAGE, ZSEARCH_MAX_CONCURRENT_READS, ZSEARCH_MAX_PAGE_BYTES,
    ZSEARCH_PAGE_CACHE_TTL_SECS, ZSEARCH_PAGE_TIMEOUT_SECS, ZSEARCH_PDF_MAX_BYTES,
    ZSEARCH_PDF_MAX_CHARS, ZSEARCH_WEB_HTML_USER_AGENT, ZSEARCH_YOUTUBE_CAPTION_MAX_CHARS,
    ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_NAME, ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_VERSION,
    ZSEARCH_YOUTUBE_INNERTUBE_PLAYER_URL, ZenkoError, sanitize_untrusted_markup, scrub_secrets,
};
use zenko_memory::SqliteStore;
use zenko_memory::algorithms::tokenize_terms;

#[derive(Debug, Clone)]
pub struct ExtractedPage {
    pub url: String,
    pub canonical_url: String,
    pub title: String,
    pub chunks: Vec<WebResearchChunkInput>,
    pub from_cache: bool,
}

/// Concurrently fetches (or loads from SQLite cache) up to `max_pages` URLs, converts HTML via
/// Readability Markdown extraction, splits into Markdown-header-aware chunks, caches chunks in
/// SQLite FTS5, and packs the highest BM25-relevant excerpts for each URL within `budget_chars`.
#[allow(clippy::too_many_arguments)]
pub async fn read_and_pack_top_pages(
    client: &Client,
    store: Option<&SqliteStore>,
    browser: Option<Arc<BrowserManager>>,
    targets: Vec<(String, String)>,
    category: &str,
    query: &str,
    max_pages: usize,
    budget_chars: usize,
    secrets: &[String],
    cancel: &CancellationToken,
) -> HashMap<String, String> {
    if max_pages == 0 || targets.is_empty() || budget_chars < 200 {
        return HashMap::new();
    }

    let sem = Arc::new(Semaphore::new(ZSEARCH_MAX_CONCURRENT_READS));
    let mut join_set: JoinSet<Option<ExtractedPage>> = JoinSet::new();

    for (url, fallback_title) in targets.into_iter().take(max_pages) {
        let client_cl = client.clone();
        let store_cl = store.cloned();
        let browser_cl = browser.clone();
        let cat_cl = category.to_string();
        let secrets_cl = secrets.to_vec();
        let cancel_cl = cancel.clone();
        let sem_cl = sem.clone();

        join_set.spawn(async move {
            let Ok(_permit) = sem_cl.acquire_owned().await else {
                return None;
            };
            if cancel_cl.is_cancelled() {
                return None;
            }
            extract_single_page(
                &client_cl,
                store_cl.as_ref(),
                browser_cl.as_deref(),
                &url,
                &fallback_title,
                &cat_cl,
                &secrets_cl,
                &cancel_cl,
            )
            .await
            .ok()
        });
    }

    let mut pages: Vec<ExtractedPage> = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(page)) = res
            && !page.chunks.is_empty()
        {
            pages.push(page);
        }
    }

    pack_excerpts_by_bm25(query, &pages, budget_chars)
}

#[allow(clippy::too_many_arguments)]
async fn extract_single_page(
    client: &Client,
    store: Option<&SqliteStore>,
    browser: Option<&BrowserManager>,
    url: &str,
    fallback_title: &str,
    category: &str,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<ExtractedPage> {
    let canonical = canonicalize_search_url(url);

    // 1. Check fresh SQLite page cache first (0 HTTP cost on hit!)
    if let Some(db) = store
        && let Ok(Some((cached_title, cached_chunks))) = db.get_fresh_web_research_page(&canonical)
        && !cached_chunks.is_empty()
    {
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title: cached_title,
            chunks: cached_chunks,
            from_cache: true,
        });
    }

    // 2. Fast-path: crates.io crate URL (Ember SPA) -> fetch structured crates.io API JSON + README!
    if let Some(crate_name) = parse_crates_io_name(url)
        && let Some((cr_title, cr_md)) = fetch_crates_io_detail(client, &crate_name, cancel).await
    {
        let title = cr_title.unwrap_or_else(|| fallback_title.trim().to_string());
        let sanitized = scrub_secrets(&sanitize_untrusted_markup(&cr_md), secrets);
        let chunks = chunk_markdown_by_headers(&title, &sanitized, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &title, category, &chunks);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title,
            chunks,
            from_cache: false,
        });
    }

    // 3. Fast-path: GitHub repository root -> try raw README.md first (far cleaner & smaller than HTML!)
    if let Some((owner, repo)) = parse_github_repo_root(url)
        && let Some(readme) = fetch_github_readme(client, &owner, &repo, cancel).await
    {
        let title = match fallback_title.trim().is_empty() {
            true => format!("{owner}/{repo}"),
            false => fallback_title.trim().to_string(),
        };
        let sanitized = scrub_secrets(&sanitize_untrusted_markup(&readme), secrets);
        let chunks = chunk_markdown_by_headers(&title, &sanitized, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &title, category, &chunks);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title,
            chunks,
            from_cache: false,
        });
    }

    // 3. Fast-path: X/Twitter status & Bluesky post/thread URLs -> zero-browser structured Markdown
    if let Some(social) = try_fetch_social_fastpath(client, url, cancel).await {
        let raw_title = match social.title.trim().is_empty() {
            true => fallback_title.trim().to_string(),
            false => social.title,
        };
        let title = scrub_secrets(&sanitize_untrusted_markup(&raw_title), secrets);
        let sanitized = scrub_secrets(&sanitize_untrusted_markup(&social.markdown), secrets);
        let chunks = chunk_markdown_by_headers(&title, &sanitized, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &title, category, &chunks);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title,
            chunks,
            from_cache: false,
        });
    }

    // 4. Fast-path: YouTube watch/short URL -> fetch page & extract caption track if available
    if let Some(video_id) = parse_youtube_video_id(url)
        && let Some((yt_title, transcript)) = fetch_youtube_captions(client, &video_id, cancel).await
    {
        let title = yt_title.unwrap_or_else(|| fallback_title.trim().to_string());
        let sanitized = scrub_secrets(&sanitize_untrusted_markup(&transcript), secrets);
        let chunks = chunk_markdown_by_headers(&title, &sanitized, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &title, category, &chunks);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title,
            chunks,
            from_cache: false,
        });
    }

    // 4. Crawlee-style learned per-domain shortcut: if this host is already profiled as
    // `RequiresBrowser`, skip the wasted static HTTP fetch and render directly via `zbrowser`.
    let initial_host = parse_http_url(url).ok().map(|p| p.host);
    if let (Some(db), Some(host), Some(br)) = (store, initial_host.as_deref(), browser)
        && let Ok(Some(profile)) = db.get_web_domain_profile(host)
        && profile.render_hint == DomainRenderHint::RequiresBrowser
        && let Ok((spa_title, spa_md)) = br.render_spa_markdown(url, 16_000).await
        && !spa_md.trim().is_empty()
    {
        let raw_title = spa_title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| fallback_title.trim().to_string());
        let safe_title = scrub_secrets(&sanitize_untrusted_markup(&raw_title), secrets);
        let safe_md = scrub_secrets(&sanitize_untrusted_markup(&spa_md), secrets);
        let chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &safe_title, category, &chunks);
        let _ = db.record_web_domain_outcome(host, true, false);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title: safe_title,
            chunks,
            from_cache: false,
        });
    }

    // 5. General SSRF-hardened bounded fetch + PDF / Readability Markdown / structured extraction
    let (final_url, content_type, raw_bytes) = fetch_ssrf_safe_bytes(client, url, cancel).await?;
    if is_pdf_payload(content_type.as_deref(), &final_url, &raw_bytes)
        && let Some(pdf_text) = extract_pdf_text(&raw_bytes, ZSEARCH_PDF_MAX_CHARS)
    {
        let raw_title = match fallback_title.trim().is_empty() {
            true => final_url.clone(),
            false => fallback_title.trim().to_string(),
        };
        let safe_title = scrub_secrets(&sanitize_untrusted_markup(&raw_title), secrets);
        let safe_md = scrub_secrets(&sanitize_untrusted_markup(&pdf_text), secrets);
        let chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
        persist_page_chunks(store, url, &canonical, &safe_title, category, &chunks);
        return Ok(ExtractedPage {
            url: url.to_string(),
            canonical_url: canonical,
            title: safe_title,
            chunks,
            from_cache: false,
        });
    }
    let body = String::from_utf8_lossy(&raw_bytes).into_owned();
    let parsed_final = parse_http_url(&final_url).ok();
    let final_host = parsed_final.as_ref().map(|p| p.host.as_str());
    let origin = parsed_final.as_ref().map(|p| p.origin.as_str());
    let base_dir = parsed_final.as_ref().map(|p| p.base_dir.as_str());

    let is_html = should_parse_as_html(content_type.as_deref(), &body);
    let (mut title_opt, mut extracted) = match is_html {
        true => html_to_readable_markdown(&body, origin, base_dir),
        false => (None, body.clone()),
    };

    // Enrich thin static HTML pages with structured JSON-LD / OpenGraph / tables when available.
    if is_html && extracted.trim().len() < 420 {
        let structured = extract_structured_data(&body, origin, base_dir);
        if title_opt.is_none() {
            title_opt = structured.title.clone();
        }
        let struct_md = format_structured_markdown(&structured);
        if !struct_md.is_empty() {
            if extracted.trim().is_empty() {
                extracted = struct_md;
            } else {
                extracted.push_str("\n\n");
                extracted.push_str(&struct_md);
            }
        }
    }

    // Stage 4: Automatic zero-regex SPA shell escalation via `zbrowser` (only when static
    // HTML returned a JS-required empty shell; normal pages never touch the browser).
    let mut escalated_to_browser = false;
    if is_html
        && looks_like_empty_spa_shell(&body, &extracted)
        && let Some(br) = browser
        && let Ok((spa_title, spa_md)) = br.render_spa_markdown(&final_url, 16_000).await
        && spa_md.trim().len() > extracted.trim().len()
    {
        if spa_title.is_some() {
            title_opt = spa_title;
        }
        extracted = spa_md;
        escalated_to_browser = true;
    }

    if let (Some(db), Some(host)) = (store, final_host) {
        let _ = db.record_web_domain_outcome(host, escalated_to_browser, false);
    }

    let raw_title = title_opt
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| fallback_title.trim().to_string());
    let safe_title = scrub_secrets(&sanitize_untrusted_markup(&raw_title), secrets);
    let safe_md = scrub_secrets(&sanitize_untrusted_markup(&extracted), secrets);

    let chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
    persist_page_chunks(store, url, &canonical, &safe_title, category, &chunks);

    Ok(ExtractedPage {
        url: url.to_string(),
        canonical_url: canonical,
        title: safe_title,
        chunks,
        from_cache: false,
    })
}

/// Deterministic zero-regex detector for client-rendered JS SPA shells that contain
/// substantial HTML scaffolding but almost zero readable body text without JS execution.
pub fn looks_like_empty_spa_shell(raw_html: &str, extracted_md: &str) -> bool {
    let text_len = extracted_md.trim().len();
    if text_len >= ZBROWSER_SPA_MAX_TEXT_CHARS {
        return false;
    }
    if raw_html.len() >= ZBROWSER_SPA_MIN_HTML_BYTES {
        return true;
    }
    let sample_end = raw_html.floor_char_boundary(raw_html.len().min(8_192));
    let lower = raw_html[..sample_end].to_ascii_lowercase();
    ZBROWSER_SPA_SHELL_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

type ResearchStageState = (
    bool,
    f64,
    std::collections::BTreeMap<String, zenko_core::ResearchSourceTier>,
);

static RESEARCH_STAGE_CFG: std::sync::OnceLock<std::sync::RwLock<ResearchStageState>> =
    std::sync::OnceLock::new();

fn research_stage_cfg_lock() -> &'static std::sync::RwLock<ResearchStageState> {
    RESEARCH_STAGE_CFG.get_or_init(|| {
        std::sync::RwLock::new((
            true,
            zenko_core::RESEARCH_VAULT_DEFAULT_AUTO_STAGE_MIN_SCORE,
            std::collections::BTreeMap::new(),
        ))
    })
}

/// Synchronizes live `[research_vault]` passive staging toggles & domain overrides from config startup/hot-reload.
pub fn set_research_vault_stage_config(cfg: &zenko_core::ResearchVaultConfig) {
    if let Ok(mut guard) = research_stage_cfg_lock().write() {
        *guard = (
            cfg.enabled && cfg.auto_stage_sources,
            cfg.auto_stage_min_score.clamp(0.0, 1.0),
            cfg.domain_tier_overrides.clone(),
        );
    }
}

pub(crate) fn persist_page_chunks(
    store: Option<&SqliteStore>,
    url: &str,
    canonical: &str,
    title: &str,
    category: &str,
    chunks: &[WebResearchChunkInput],
) {
    let Some(db) = store else {
        return;
    };
    if chunks.is_empty() {
        return;
    }
    let is_docs = ZSEARCH_DOCS_DOMAINS
        .iter()
        .any(|d| url_host_matches_domain(url, d));
    let ttl = match is_docs {
        true => ZSEARCH_DOCS_CACHE_TTL_SECS,
        false => ZSEARCH_PAGE_CACHE_TTL_SECS,
    };
    let _ = db.upsert_web_research_page(url, canonical, title, category, chunks, ttl);

    // Passive high-value source staging into the permanent Research Vault (hybrid FTS5 + TurboQuant).
    let (stage_enabled, min_score, overrides) = research_stage_cfg_lock()
        .read()
        .map(|g| g.clone())
        .unwrap_or_else(|_| {
            (
                true,
                zenko_core::RESEARCH_VAULT_DEFAULT_AUTO_STAGE_MIN_SCORE,
                std::collections::BTreeMap::new(),
            )
        });
    if !stage_enabled {
        return;
    }
    let (_, domain, _path) = zenko_memory::research_dossier::canonicalize_research_url(url);
    if !domain.is_empty() {
        let tier = zenko_core::resolve_domain_tier_override(&domain, &overrides).unwrap_or_default();
        let text_density = zenko_core::compute_structural_content_density(chunks);
        let prior_rep = zenko_core::compute_bayesian_domain_reputation(0, 0, 0, 0);
        let value_score = zenko_core::compute_research_source_value(
            tier,
            prior_rep,
            1,
            text_density,
            0,
            0,
            1,
            false,
        );
        if value_score >= min_score {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            for ch in chunks {
                hasher.update(ch.content.as_bytes());
                hasher.update(b"\n");
            }
            let sha_hex: String = hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let _ = db.upsert_research_source(
                &zenko_core::ResearchSourceInput {
                    url: url.to_string(),
                    title: Some(title.to_string()),
                    source_tier: Some(tier),
                    role: zenko_core::ResearchSourceRole::Primary,
                    pinned: false,
                    etag: None,
                    last_modified: None,
                    content_sha256: Some(sha_hex),
                    http_status: Some(200),
                    engine_consensus: Some(1),
                    text_density: Some(text_density),
                    chunks: chunks.to_vec(),
                },
                &[],
            );
        }
    }
}

async fn fetch_ssrf_safe_bytes(
    client: &Client,
    start_url: &str,
    cancel: &CancellationToken,
) -> Result<(String, Option<String>, Vec<u8>)> {
    let mut current = start_url.trim().to_string();
    let timeout = Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS);

    for _hop in 0..=DEFAULT_WEB_FETCH_MAX_REDIRECTS {
        verify_url_safe(&current).await?;
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
            res = tokio::time::timeout(
                timeout,
                client
                    .get(&current)
                    .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
                    .header("Accept", "text/html,application/xhtml+xml,text/markdown,application/pdf;q=0.9,text/plain;q=0.9,*/*;q=0.5")
                    .send()
            ) => match res {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => return Err(ZenkoError::Tool(format!("page fetch failed: {e}"))),
                Err(_) => return Err(ZenkoError::Tool("page fetch timed out".into())),
            }
        };

        if resp.status().is_redirection() {
            let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) else {
                return Err(ZenkoError::Tool("redirect missing Location header".into()));
            };
            current = resolve_redirect_url(&current, loc)?;
            continue;
        }
        if !resp.status().is_success() {
            return Err(ZenkoError::Tool(format!("HTTP {}", resp.status())));
        }
        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let looks_pdf = ct
            .as_deref()
            .is_some_and(|c| c.to_ascii_lowercase().contains("application/pdf"))
            || current
                .split(['?', '#'])
                .next()
                .unwrap_or(&current)
                .to_ascii_lowercase()
                .ends_with(".pdf");
        let byte_cap = match looks_pdf {
            true => ZSEARCH_PDF_MAX_BYTES,
            false => ZSEARCH_MAX_PAGE_BYTES,
        };
        let bytes = read_capped_bytes(resp, byte_cap).await?;
        return Ok((current, ct, bytes));
    }
    Err(ZenkoError::Tool("too many redirects".into()))
}

async fn fetch_ssrf_safe_body(
    client: &Client,
    start_url: &str,
    cancel: &CancellationToken,
) -> Result<(String, Option<String>, String)> {
    let (final_url, ct, bytes) = fetch_ssrf_safe_bytes(client, start_url, cancel).await?;
    Ok((final_url, ct, String::from_utf8_lossy(&bytes).into_owned()))
}

pub(crate) fn resolve_redirect_url(current: &str, location: &str) -> Result<String> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_string());
    }
    let parsed = parse_http_url(current)?;
    match (loc.starts_with("//"), loc.starts_with('/')) {
        (true, _) => Ok(format!("{}:{loc}", parsed.scheme)),
        (false, true) => Ok(format!("{}{loc}", parsed.origin)),
        (false, false) => Ok(format!("{}{}{loc}", parsed.origin, parsed.base_dir)),
    }
}

pub async fn read_capped_bytes(mut resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(max_bytes.min(32 * 1024));
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| ZenkoError::Tool(format!("stream read failed: {e}")))?
    {
        let rem = max_bytes.saturating_sub(buf.len());
        match chunk.len() <= rem {
            true => buf.extend_from_slice(&chunk),
            false => {
                buf.extend_from_slice(&chunk[..rem]);
                break;
            }
        }
    }
    Ok(buf)
}

fn parse_crates_io_name(url: &str) -> Option<String> {
    let parsed = parse_http_url(url).ok()?;
    if !parsed.host.eq_ignore_ascii_case("crates.io") {
        return None;
    }
    let after = url
        .split_once("crates.io/crates/")
        .map(|(_, rest)| rest.split(['?', '#', '/']).next().unwrap_or(""))?;
    match !after.is_empty()
        && after
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        true => Some(after.to_string()),
        false => None,
    }
}

async fn fetch_crates_io_detail(
    client: &Client,
    crate_name: &str,
    cancel: &CancellationToken,
) -> Option<(Option<String>, String)> {
    let meta_url = format!("{ZSEARCH_CRATES_IO_URL}/{crate_name}");
    let timeout = Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS);
    let resp = tokio::select! {
        _ = cancel.cancelled() => return None,
        r = tokio::time::timeout(
            timeout,
            client
                .get(&meta_url)
                .header("User-Agent", ZSEARCH_API_USER_AGENT)
                .header("Accept", "application/json")
                .send()
        ) => r.ok()?.ok()?
    };
    if !resp.status().is_success() {
        return None;
    }
    let bytes = read_capped_bytes(resp, 256 * 1024).await.ok()?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let krate = payload.get("crate")?;
    let name = krate.get("name").and_then(serde_json::Value::as_str).unwrap_or(crate_name);
    let version = krate
        .get("max_stable_version")
        .or_else(|| krate.get("newest_version"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("0.0.0");
    let desc = krate.get("description").and_then(serde_json::Value::as_str).unwrap_or("");
    let downloads = krate.get("downloads").and_then(serde_json::Value::as_u64).unwrap_or(0);
    let recent_downloads = krate.get("recent_downloads").and_then(serde_json::Value::as_u64).unwrap_or(0);
    let repo = krate.get("repository").and_then(serde_json::Value::as_str).unwrap_or("");
    let docs = krate.get("documentation").and_then(serde_json::Value::as_str).unwrap_or("");

    let latest_ver_obj = payload
        .get("versions")
        .and_then(serde_json::Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|v| v.get("num").and_then(serde_json::Value::as_str) == Some(version))
                .or_else(|| arr.first())
        });
    let rust_version = latest_ver_obj
        .and_then(|v| v.get("rust_version"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let features: Vec<String> = latest_ver_obj
        .and_then(|v| v.get("features"))
        .and_then(serde_json::Value::as_object)
        .map(|obj| obj.keys().take(24).cloned().collect())
        .unwrap_or_default();

    let mut md = format!("# {name} v{version}\n\n{desc}\n\n");
    md.push_str(&format!("- Total downloads: {downloads} (recent 90d: {recent_downloads})\n"));
    if !rust_version.is_empty() {
        md.push_str(&format!("- MSRV (rust-version): {rust_version}\n"));
    }
    if !repo.is_empty() {
        md.push_str(&format!("- Repository: {repo}\n"));
    }
    if !docs.is_empty() {
        md.push_str(&format!("- Documentation: {docs}\n"));
    }
    if !features.is_empty() {
        md.push_str(&format!("- Cargo features: {}\n", features.join(", ")));
    }

    // Fetch rendered HTML README from crates.io API endpoint and convert cleanly to Markdown
    let readme_url = format!("{ZSEARCH_CRATES_IO_URL}/{name}/{version}/readme");
    if let Ok(Ok(readme_resp)) = tokio::time::timeout(
        timeout,
        client
            .get(&readme_url)
            .header("User-Agent", ZSEARCH_API_USER_AGENT)
            .send(),
    )
    .await
        && readme_resp.status().is_success()
        && let Ok(rbytes) = read_capped_bytes(readme_resp, 256 * 1024).await
    {
        let rhtml = String::from_utf8_lossy(&rbytes);
        let (_, rmd) = html_to_readable_markdown(&rhtml, Some("https://crates.io"), Some("/"));
        if !rmd.trim().is_empty() {
            md.push_str("\n## README\n\n");
            md.push_str(&rmd);
        }
    }

    Some((Some(format!("{name} ({version}) — crates.io")), md))
}

fn parse_github_repo_root(url: &str) -> Option<(String, String)> {
    let parsed = parse_http_url(url).ok()?;
    if !parsed.host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let path = url
        .split_once("github.com/")
        .map(|(_, rest)| rest.split(['?', '#']).next().unwrap_or(rest))?;
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() != 2 {
        return None;
    }
    let (owner, repo) = (segs[0], segs[1].trim_end_matches(".git"));
    if matches!(owner, "search" | "topics" | "orgs" | "users" | "settings" | "marketplace") {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

async fn fetch_github_readme(
    client: &Client,
    owner: &str,
    repo: &str,
    cancel: &CancellationToken,
) -> Option<String> {
    for branch in ["HEAD", "main", "master"] {
        let raw_url = format!("{ZSEARCH_GITHUB_RAW_BASE}/{owner}/{repo}/{branch}/README.md");
        if let Ok((_, _, body)) = fetch_ssrf_safe_body(client, &raw_url, cancel).await
            && body.trim().len() >= 80
        {
            return Some(body);
        }
    }
    None
}

fn parse_youtube_video_id(url: &str) -> Option<String> {
    let parsed = parse_http_url(url).ok()?;
    let host = parsed.host.trim_start_matches("www.").to_ascii_lowercase();
    if host == "youtu.be" {
        let id = url
            .split_once("youtu.be/")
            .map(|(_, r)| r.split(['?', '#', '/']).next().unwrap_or(""))
            .unwrap_or("");
        return match id.len() == 11 {
            true => Some(id.to_string()),
            false => None,
        };
    }
    if host == "youtube.com" || host == "m.youtube.com" {
        let (_, query) = url.split_once('?')?;
        for pair in query.split('&') {
            if let Some(v) = pair.strip_prefix("v=") {
                let id = v.split('#').next().unwrap_or(v);
                if id.len() == 11 {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

async fn fetch_youtube_captions(
    client: &Client,
    video_id: &str,
    cancel: &CancellationToken,
) -> Option<(Option<String>, String)> {
    // Priority 1: InnerTube `/youtubei/v1/player` (WEB client matching `ZSEARCH_WEB_HTML_USER_AGENT`)
    // — returns compact structured JSON with `captionTracks[].baseUrl` + `videoDetails`.
    let player_body = serde_json::json!({
        "context": {
            "client": {
                "clientName": ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_NAME,
                "clientVersion": ZSEARCH_YOUTUBE_INNERTUBE_CLIENT_VERSION,
                "hl": "en",
                "gl": "US"
            }
        },
        "videoId": video_id,
    });
    let player_fut = client
        .post(ZSEARCH_YOUTUBE_INNERTUBE_PLAYER_URL)
        .header("User-Agent", ZSEARCH_WEB_HTML_USER_AGENT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .json(&player_body)
        .send();
    let player_res = tokio::select! {
        _ = cancel.cancelled() => return None,
        r = tokio::time::timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS), player_fut) => r,
    };
    if let Ok(Ok(resp)) = player_res
        && resp.status().is_success()
        && let Ok(bytes) = read_capped_bytes(resp, ZSEARCH_MAX_PAGE_BYTES).await
        && let Ok(root) = serde_json::from_slice::<serde_json::Value>(&bytes)
    {
        let details = root.get("videoDetails");
        let title = details
            .and_then(|d| d.get("title"))
            .and_then(serde_json::Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let author = details
            .and_then(|d| d.get("author"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let short_desc = details
            .and_then(|d| d.get("shortDescription"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .unwrap_or("");

        if let Some(tracks) = root
            .get("captions")
            .and_then(|c| c.get("playerCaptionsTracklistRenderer"))
            .and_then(|r| r.get("captionTracks"))
            .and_then(serde_json::Value::as_array)
        {
            let best_url = tracks
                .iter()
                .find(|t| {
                    t.get("languageCode")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|lc| lc.eq_ignore_ascii_case("en") || lc.starts_with("en-"))
                })
                .or_else(|| tracks.first())
                .and_then(|t| t.get("baseUrl"))
                .and_then(serde_json::Value::as_str);
            if let Some(cap_url) = best_url
                && cap_url.starts_with("https://")
                && let Ok((_, _, xml)) = fetch_ssrf_safe_body(client, cap_url, cancel).await
            {
                let transcript = parse_timedtext_captions(&xml, ZSEARCH_YOUTUBE_CAPTION_MAX_CHARS);
                if transcript.trim().len() >= 60 {
                    let header = match (title.as_deref(), author.is_empty()) {
                        (Some(t), false) => format!("# {t}\nChannel: {author}\n\n## Transcript\n"),
                        (Some(t), true) => format!("# {t}\n\n## Transcript\n"),
                        (None, _) => String::from("## Transcript\n"),
                    };
                    return Some((title, format!("{header}{transcript}")));
                }
            }
        }
        if short_desc.len() >= 60 {
            let header = match (title.as_deref(), author.is_empty()) {
                (Some(t), false) => format!("# {t}\nChannel: {author}\n\n## Video Description\n"),
                (Some(t), true) => format!("# {t}\n\n## Video Description\n"),
                (None, _) => String::from("## Video Description\n"),
            };
            return Some((title, format!("{header}{short_desc}")));
        }
    }

    // Priority 2: Watch HTML captionTracks scan fallback (zero regex!)
    let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
    let (_, _, html) = fetch_ssrf_safe_body(client, &watch_url, cancel).await.ok()?;
    let title = crate::html_md::extract_html_title(&html);

    let marker = "\"captionTracks\":[";
    let start = html.find(marker)? + marker.len();
    let url_marker = "\"baseUrl\":\"";
    let url_rel = html[start..html.len().min(start + 8_192)].find(url_marker)?;
    let val_start = start + url_rel + url_marker.len();
    let val_end = html[val_start..].find('"')? + val_start;
    let raw_caption_url = html[val_start..val_end].replace("\\u0026", "&");
    if !raw_caption_url.starts_with("https://") {
        return None;
    }
    let (_, _, xml) = fetch_ssrf_safe_body(client, &raw_caption_url, cancel).await.ok()?;
    let transcript = parse_timedtext_captions(&xml, ZSEARCH_YOUTUBE_CAPTION_MAX_CHARS);
    match transcript.trim().len() >= 60 {
        true => Some((title, transcript)),
        false => None,
    }
}

/// Deterministic Markdown-header-aware chunker preserving heading breadcrumb trails
/// (`[Title > H1 > H2]`) so every chunk is self-contained for FTS5 and BM25 excerpt packing.
pub fn chunk_markdown_by_headers(
    title: &str,
    markdown: &str,
    max_chunk_chars: usize,
) -> Vec<WebResearchChunkInput> {
    let cap = max_chunk_chars.max(ZSEARCH_CHUNK_MIN_CHARS);
    let mut heading_stack: Vec<(usize, String)> = Vec::new();
    let mut chunks: Vec<WebResearchChunkInput> = Vec::new();
    let mut current_buf = String::new();
    let mut current_path = title.trim().to_string();
    let mut in_fence = false;

    let flush = |chunks: &mut Vec<WebResearchChunkInput>, path: &str, buf: &mut String| {
        let trimmed = buf.trim();
        if trimmed.len() >= 24 && chunks.len() < ZSEARCH_MAX_CHUNKS_PER_PAGE {
            let idx = chunks.len();
            chunks.push(WebResearchChunkInput {
                heading_path: path.to_string(),
                chunk_index: idx,
                content: trimmed.to_string(),
            });
        }
        buf.clear();
    };

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
        }

        if !in_fence
            && let Some((level, heading_text)) = parse_md_heading(trimmed)
        {
            flush(&mut chunks, &current_path, &mut current_buf);
            while heading_stack.last().is_some_and(|(lvl, _)| *lvl >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, heading_text));
            current_path = build_heading_breadcrumb(title, &heading_stack);
            continue;
        }

        if !current_buf.is_empty() && current_buf.len() + line.len() + 1 > cap {
            flush(&mut chunks, &current_path, &mut current_buf);
            if chunks.len() >= ZSEARCH_MAX_CHUNKS_PER_PAGE {
                break;
            }
        }
        if !current_buf.is_empty() {
            current_buf.push('\n');
        }
        current_buf.push_str(line);
    }
    flush(&mut chunks, &current_path, &mut current_buf);

    // Guarantee at least one chunk if the document was very short but non-empty
    if chunks.is_empty() && !markdown.trim().is_empty() {
        let end = markdown.floor_char_boundary(markdown.len().min(cap));
        chunks.push(WebResearchChunkInput {
            heading_path: title.trim().to_string(),
            chunk_index: 0,
            content: markdown[..end].trim().to_string(),
        });
    }
    chunks
}

fn parse_md_heading(trimmed: &str) -> Option<(usize, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed[hashes..].strip_prefix(' ')?.trim();
    match rest.is_empty() {
        true => None,
        false => Some((hashes, rest.to_string())),
    }
}

fn build_heading_breadcrumb(title: &str, stack: &[(usize, String)]) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(stack.len() + 1);
    let clean_title = title.trim();
    if !clean_title.is_empty() {
        parts.push(clean_title);
    }
    for (_, h) in stack {
        if !parts.iter().any(|p| p.eq_ignore_ascii_case(h)) {
            parts.push(h.as_str());
        }
    }
    parts.join(" > ")
}

/// BM25 Token-Budget Excerpt Packer: scores every chunk across all read pages against the
/// query terms using Okapi BM25 and packs the highest-signal excerpts per URL within `budget_chars`.
pub fn pack_excerpts_by_bm25(
    query: &str,
    pages: &[ExtractedPage],
    budget_chars: usize,
) -> HashMap<String, String> {
    let q_terms: Vec<String> = tokenize_terms(query);

    struct Candidate<'a> {
        url: &'a str,
        chunk: &'a WebResearchChunkInput,
        terms: Vec<String>,
        score: f64,
    }

    let mut all: Vec<Candidate<'_>> = Vec::new();
    for page in pages {
        for chunk in &page.chunks {
            let combined = format!("{} {}", chunk.heading_path, chunk.content);
            let terms = tokenize_terms(&combined);
            all.push(Candidate {
                url: page.url.as_str(),
                chunk,
                terms,
                score: 0.0,
            });
        }
    }
    if all.is_empty() {
        return HashMap::new();
    }

    let n_docs = all.len() as f64;
    let avg_dl = (all.iter().map(|c| c.terms.len()).sum::<usize>() as f64 / n_docs).max(1.0);
    let mut df: HashMap<String, usize> = HashMap::new();
    for cand in &all {
        let uniq: HashSet<&str> = cand.terms.iter().map(String::as_str).collect();
        for tok in uniq {
            *df.entry(tok.to_string()).or_insert(0) += 1;
        }
    }

    for cand in &mut all {
        let dl = cand.terms.len().max(1) as f64;
        let mut s = 0.0f64;
        for qt in &q_terms {
            let tf = cand
                .terms
                .iter()
                .filter(|t| *t == qt || (qt.len() >= 4 && t.starts_with(qt.as_str())))
                .count() as f64;
            if tf > 0.0 {
                let doc_freq = *df.get(qt.as_str()).unwrap_or(&0) as f64;
                let idf = ((n_docs - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                s += idf
                    * ((tf * (ZSEARCH_BM25_K1 + 1.0))
                        / (tf + ZSEARCH_BM25_K1 * (1.0 - ZSEARCH_BM25_B + ZSEARCH_BM25_B * (dl / avg_dl))));
            }
        }
        // Small lead-paragraph bias so opening summary chunks break ties cleanly
        let lead_bonus = match cand.chunk.chunk_index {
            0 => 0.35,
            1 => 0.15,
            _ => 0.0,
        };
        cand.score = s + lead_bonus;
    }

    all.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.chunk.chunk_index.cmp(&b.chunk.chunk_index))
    });

    // Pack highest-scoring chunks globally while respecting per-page fairness & total budget
    let per_page_cap = (budget_chars / pages.len().max(1)).clamp(600, 3_600);
    let mut used_total = 0usize;
    let mut by_url: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    let mut per_url_chars: HashMap<&str, usize> = HashMap::new();

    for cand in all {
        if used_total >= budget_chars {
            break;
        }
        let url_used = *per_url_chars.get(cand.url).unwrap_or(&0);
        if url_used >= per_page_cap {
            continue;
        }
        let formatted = match cand.chunk.heading_path.is_empty() {
            true => cand.chunk.content.clone(),
            false => format!("[{}]\n{}", cand.chunk.heading_path, cand.chunk.content),
        };
        let room = (budget_chars - used_total).min(per_page_cap - url_used);
        let piece = match formatted.len() <= room {
            true => formatted,
            false => {
                let cut = formatted.floor_char_boundary(room.saturating_sub(1));
                format!("{}…", formatted[..cut].trim_end())
            }
        };
        if piece.trim().len() < 40 {
            continue;
        }
        used_total += piece.len();
        *per_url_chars.entry(cand.url).or_insert(0) += piece.len();
        by_url
            .entry(cand.url.to_string())
            .or_default()
            .push((cand.chunk.chunk_index, piece));
    }

    by_url
        .into_iter()
        .map(|(url, mut parts)| {
            parts.sort_by_key(|(idx, _)| *idx);
            let joined = parts
                .into_iter()
                .map(|(_, text)| text)
                .collect::<Vec<_>>()
                .join("\n...\n");
            (url, joined)
        })
        .collect()
}
