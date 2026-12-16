//! SSRF-safe, streaming-bounded HTTP fetcher with deterministic URL parsing and
//! RFC-compliant IP range filtering — zero regex, zero unbounded RAM reads.

use crate::html_md::{
    html_to_markdown, html_to_plain_text, html_to_readable_markdown, markdown_with_citations,
    prune_to_fit_markdown, should_parse_as_html,
};
use crate::social_fastpath::try_fetch_social_fastpath;
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DEFAULT_WEB_FETCH_MAX_BYTES, DEFAULT_WEB_FETCH_MAX_REDIRECTS, DEFAULT_WEB_FETCH_TIMEOUT_SECS,
    DEFAULT_WEB_FETCH_USER_AGENT, Result, RiskLevel, TOOL_WEB_FETCH, Tool, ToolContext,
    ToolExposure, ToolOutput, ToolSpec, WEB_FETCH_CACHE_MAX_ENTRIES, WEB_FETCH_CACHE_TTL_SECS,
    WEB_FETCH_DEFAULT_MAX_CHARS, WEB_FETCH_FORMATS, WEB_FETCH_GITHUB_README_CANDIDATES,
    WEB_FETCH_HARD_MAX_CHARS, WEB_FETCH_MIN_MAX_CHARS, WEB_FETCH_SOFT_BLOCK_MARKERS,
    WEB_FETCH_SOFT_BLOCK_MAX_CHARS, WebFetchFormat,
    ZCRAWL_DEFAULT_FIT_THRESHOLD, ZSEARCH_GITHUB_RAW_BASE, ZenkoError, sanitize_untrusted_markup,
};

pub(crate) struct SsrfSafeResolver;

impl reqwest::dns::Resolve for SsrfSafeResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            if is_blocked_hostname(&host) {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("blocked local/internal host `{host}` (SSRF protection)"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
                if is_blocked_ip(ip) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("blocked private/loopback IP `{ip}` (SSRF protection)"),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
                let addrs: reqwest::dns::Addrs =
                    Box::new(std::iter::once(std::net::SocketAddr::new(ip, 0)));
                return Ok(addrs);
            }
            let resolved: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
                .collect();
            for sock in &resolved {
                if is_blocked_ip(sock.ip()) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "host `{host}` resolved to private/loopback IP `{}` (SSRF protection)",
                            sock.ip()
                        ),
                    )) as Box<dyn std::error::Error + Send + Sync>);
                }
            }
            if resolved.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("DNS returned no addresses for `{host}`"),
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let addrs: reqwest::dns::Addrs = Box::new(resolved.into_iter());
            Ok(addrs)
        })
    }
}

pub(crate) fn build_ssrf_safe_http_client() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(SsrfSafeResolver))
        .pool_max_idle_per_host(4)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| ZenkoError::Tool(format!("failed to build SSRF-safe HTTP client: {e}")))
}

pub(crate) fn build_ssrf_safe_search_client() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(SsrfSafeResolver))
        .pool_max_idle_per_host(4)
        .connect_timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| ZenkoError::Tool(format!("failed to build SSRF-safe search client: {e}")))
}

/// Streams a `reqwest::Response` body up to `max_bytes`, preventing unbounded OOM allocation.
pub(crate) async fn read_bounded_response_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let cap = resp
        .content_length()
        .map(|n| (n as usize).min(max_bytes))
        .unwrap_or_else(|| max_bytes.min(16 * 1024));
    let mut buf = Vec::with_capacity(cap);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| ZenkoError::Tool(format!("HTTP body read failed: {e}")))?
    {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if take < chunk.len() {
            break;
        }
    }
    Ok(buf)
}

fn sanitize_header_value(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>'))
        .take(max_chars)
        .collect();
    let trimmed = cleaned.trim();
    match trimmed.is_empty() {
        true => None,
        false => Some(trimmed.to_string()),
    }
}

#[derive(Debug, Clone, Default)]
struct FetchHttpMeta {
    ttfb_ms: Option<u64>,
    raw_bytes: Option<usize>,
    content_encoding: Option<String>,
    cache_control: Option<String>,
    hsts: bool,
}

impl FetchHttpMeta {
    fn format_inline(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ms) = self.ttfb_ms {
            parts.push(format!("{ms}ms"));
        }
        if let Some(bytes) = self.raw_bytes {
            let kb = (bytes as f64) / 1024.0;
            parts.push(format!("{kb:.1} KB"));
        }
        if let Some(ref enc) = self.content_encoding {
            parts.push(format!("encoding={enc}"));
        }
        if self.hsts {
            parts.push("hsts=yes".to_string());
        }
        if let Some(ref cc) = self.cache_control {
            parts.push(format!("cache-control={cc}"));
        }
        match parts.is_empty() {
            true => String::new(),
            false => format!(" · {}", parts.join(" · ")),
        }
    }
}

#[derive(Debug, Clone)]
struct CachedFetchEntry {
    request_url: String,
    final_url: String,
    status_code: u16,
    content_type: Option<String>,
    body: String,
    byte_capped: bool,
    fast_path_label: Option<&'static str>,
    http_meta: FetchHttpMeta,
    fetched_at: Instant,
}

pub struct WebFetchTool {
    client: Option<Client>,
    browser: Option<Arc<zenko_browser::BrowserManager>>,
    cache: Mutex<VecDeque<CachedFetchEntry>>,
}

impl WebFetchTool {
    pub fn new(_fallback_client: Client) -> Self {
        Self {
            client: build_ssrf_safe_http_client().ok(),
            browser: None,
            cache: Mutex::new(VecDeque::with_capacity(WEB_FETCH_CACHE_MAX_ENTRIES)),
        }
    }

    pub fn with_browser(mut self, browser: Arc<zenko_browser::BrowserManager>) -> Self {
        self.browser = Some(browser);
        self
    }

    fn cache_get(&self, request_url: &str) -> Option<CachedFetchEntry> {
        let ttl = Duration::from_secs(WEB_FETCH_CACHE_TTL_SECS);
        let mut guard = self.cache.lock().ok()?;
        guard.retain(|e| e.fetched_at.elapsed() < ttl);
        let pos = guard.iter().position(|e| e.request_url == request_url)?;
        let entry = guard.remove(pos)?;
        guard.push_back(entry.clone());
        Some(entry)
    }

    fn cache_put(&self, entry: CachedFetchEntry) {
        let ttl = Duration::from_secs(WEB_FETCH_CACHE_TTL_SECS);
        if let Ok(mut guard) = self.cache.lock() {
            guard.retain(|e| e.fetched_at.elapsed() < ttl && e.request_url != entry.request_url);
            while guard.len() >= WEB_FETCH_CACHE_MAX_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(entry);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedHttpUrl {
    pub(crate) scheme: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) origin: String,
    pub(crate) base_dir: String,
    pub(crate) normalized: String,
}

pub(crate) fn parse_http_url(raw: &str) -> Result<ParsedHttpUrl> {
    let trimmed = raw.trim();
    let Some((raw_scheme, rest)) = trimmed.split_once("://") else {
        return Err(ZenkoError::PolicyDenied(
            "only http:// and https:// URLs are supported".into(),
        ));
    };
    if !raw_scheme.eq_ignore_ascii_case("http") && !raw_scheme.eq_ignore_ascii_case("https") {
        return Err(ZenkoError::PolicyDenied(
            "only http:// and https:// URLs are supported".into(),
        ));
    }
    // Reject backslash before path/query/fragment to defeat WHATWG backslash authority-confusion SSRF
    // (e.g. `http://169.254.169.254\@public.example/`).
    let pre_path_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if rest[..pre_path_end].contains('\\') {
        return Err(ZenkoError::PolicyDenied(
            "backslash in URL authority is forbidden (SSRF protection)".into(),
        ));
    }

    let parsed = url::Url::parse(trimmed)
        .map_err(|e| ZenkoError::Tool(format!("invalid HTTP URL: {e}")))?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(ZenkoError::PolicyDenied(
            "only http:// and https:// URLs are supported".into(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ZenkoError::PolicyDenied(
            "URLs with embedded userinfo credentials are blocked (SSRF protection)".into(),
        ));
    }
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| ZenkoError::Tool("missing port in URL".into()))?;
    let host = match parsed.host() {
        Some(url::Host::Domain(d)) if !d.is_empty() => d.to_string(),
        Some(url::Host::Ipv4(v4)) => v4.to_string(),
        Some(url::Host::Ipv6(v6)) => v6.to_string(),
        _ => return Err(ZenkoError::Tool("missing hostname in URL".into())),
    };
    let origin = parsed.origin().ascii_serialization();
    let path_only = parsed.path();
    let base_dir = match path_only.rfind('/') {
        Some(idx) => path_only[..=idx].to_string(),
        None => "/".to_string(),
    };
    Ok(ParsedHttpUrl {
        scheme: scheme.to_string(),
        host,
        port,
        origin,
        base_dir,
        normalized: parsed.as_str().to_string(),
    })
}

/// Bitwise/structural RFC 6890 / 8190 / 6052 / 4291 IP classifier blocking loopback,
/// RFC1918 private, link-local / cloud metadata (`169.254.0.0/16`, `fd00:ec2::254`),
/// CGNAT (`100.64.0.0/10`), multicast, unspecified, ULA (`fc00::/7`), NAT64, 6to4, Teredo,
/// and IPv4-mapped / IPv4-compatible IPv6 bypasses.
pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

fn is_blocked_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || (a == 100 && (b & 0b1100_0000) == 64) // 100.64.0.0/10 CGNAT & Alibaba IMDS
        || (a == 192 && b == 0 && c == 0) // 192.0.0.0/24 IETF protocol assignments
        || (a == 192 && b == 88 && c == 99) // 192.88.99.0/24 6to4 relay anycast
        || (a == 198 && (b & 0b1111_1110) == 18) // 198.18.0.0/15 benchmark
        || a >= 240 // 240.0.0.0/4 reserved
}

fn is_blocked_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped_v4) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(mapped_v4);
    }
    let segs = ip.segments();
    // IPv4-compatible `::/96` (RFC 4291) & SIIT `::ffff:0:0:0/96` (RFC 2765)
    if segs[0..6] == [0, 0, 0, 0, 0, 0] || segs[0..6] == [0, 0, 0, 0, 0xffff, 0] {
        let embedded = Ipv4Addr::new(
            (segs[6] >> 8) as u8,
            (segs[6] & 0xff) as u8,
            (segs[7] >> 8) as u8,
            (segs[7] & 0xff) as u8,
        );
        if is_blocked_ipv4(embedded) {
            return true;
        }
    }
    // NAT64 well-known `64:ff9b::/96` (RFC 6052) -> check embedded IPv4
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2..6] == [0, 0, 0, 0] {
        let embedded = Ipv4Addr::new(
            (segs[6] >> 8) as u8,
            (segs[6] & 0xff) as u8,
            (segs[7] >> 8) as u8,
            (segs[7] & 0xff) as u8,
        );
        return is_blocked_ipv4(embedded);
    }
    // NAT64 local-use `64:ff9b:1::/48` (RFC 8215)
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0x0001 {
        return true;
    }
    // 6to4 `2002::/16` (RFC 3056) -> check embedded IPv4
    if segs[0] == 0x2002 {
        let embedded = Ipv4Addr::new(
            (segs[1] >> 8) as u8,
            (segs[1] & 0xff) as u8,
            (segs[2] >> 8) as u8,
            (segs[2] & 0xff) as u8,
        );
        if is_blocked_ipv4(embedded) {
            return true;
        }
    }
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (segs[0] & 0xfe00) == 0xfc00 // fc00::/7 Unique Local (incl. AWS IMDSv2 fd00:ec2::254)
        || (segs[0] & 0xffc0) == 0xfe80 // fe80::/10 Link-Local
        || (segs[0] & 0xffc0) == 0xfec0 // fec0::/10 Deprecated Site-Local
        || (segs[0] == 0x0100 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0) // 100::/64 Discard
        || (segs[0] == 0x2001 && segs[1] == 0x0db8) // 2001:db8::/32 Documentation
        || (segs[0] == 0x2001 && (segs[1] & 0xfe00) == 0x0000) // 2001::/23 IETF Protocol / Teredo
        || (segs[0] == 0x3fff && (segs[1] & 0xf000) == 0x0000) // 3fff::/20 Documentation (RFC 9637)
}

fn is_blocked_hostname(host: &str) -> bool {
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || matches!(
            lower.as_str(),
            "metadata.google.internal"
                | "metadata.goog"
                | "metadata"
                | "instance-data"
                | "instance-data.ec2.internal"
        )
}

pub(crate) async fn verify_url_safe(raw: &str) -> Result<ParsedHttpUrl> {
    let parsed = parse_http_url(raw)?;
    if is_blocked_hostname(&parsed.host) {
        return Err(ZenkoError::PolicyDenied(format!(
            "blocked local/internal host `{}` (SSRF protection)",
            parsed.host
        )));
    }

    if let Ok(ip) = parsed.host.parse::<IpAddr>() {
        return match is_blocked_ip(ip) {
            true => Err(ZenkoError::PolicyDenied(format!(
                "blocked private/loopback IP `{ip}` (SSRF protection)"
            ))),
            false => Ok(parsed),
        };
    }

    let addrs = tokio::net::lookup_host((parsed.host.as_str(), parsed.port))
        .await
        .map_err(|e| ZenkoError::Tool(format!("DNS resolution failed for `{}`: {e}", parsed.host)))?;

    let mut resolved_any = false;
    for sock in addrs {
        resolved_any = true;
        if is_blocked_ip(sock.ip()) {
            return Err(ZenkoError::PolicyDenied(format!(
                "host `{}` resolved to private/loopback IP `{}` (SSRF protection)",
                parsed.host,
                sock.ip()
            )));
        }
    }

    match resolved_any {
        true => Ok(parsed),
        false => Err(ZenkoError::Tool(format!(
            "DNS returned no addresses for `{}`",
            parsed.host
        ))),
    }
}

fn has_explicit_scheme(loc: &str) -> bool {
    let Some(colon) = loc.find(':') else {
        return false;
    };
    if colon == 0 {
        return false;
    }
    let bytes = loc.as_bytes();
    bytes[0].is_ascii_alphabetic()
        && bytes[1..colon]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

pub(crate) fn resolve_redirect_url(base: &ParsedHttpUrl, location: &str) -> String {
    let loc = location.trim();
    if has_explicit_scheme(loc) {
        return loc.to_string();
    }
    if let Ok(base_url) = url::Url::parse(&base.normalized)
        && let Ok(joined) = base_url.join(loc)
    {
        return joined.as_str().to_string();
    }
    match (loc.starts_with("//"), loc.starts_with('/')) {
        (true, _) => format!("{}:{loc}", base.scheme),
        (_, true) => format!("{}{loc}", base.origin),
        _ => format!("{}{}{loc}", base.origin, base.base_dir),
    }
}

#[async_trait]
impl Tool for WebFetchTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Web
    }

    fn concurrency(&self) -> zenko_core::ToolConcurrency {
        zenko_core::ToolConcurrency::Shared
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_WEB_FETCH.into(),
            description: "Fetch a public HTTP/HTTPS URL safely (SSRF-protected, streaming byte-bounded, 15-min LRU cache, zero-browser fast-paths for GitHub raw READMEs, X/Twitter posts & Bluesky threads, plus SPA fallback) and return structured Markdown (default), plain text, or raw body. Supports `detailed` full-DOM Markdown, `fit_markdown`, `citations`, `headings_only`, `section`, and `start_char` pagination over cached pages at 0ms.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Public HTTP or HTTPS URL to fetch" },
                    "format": {
                        "type": "string",
                        "enum": WEB_FETCH_FORMATS,
                        "description": "Output format: `markdown` (default, preserves headings/code/links/lists), `text`, or `raw`"
                    },
                    "start_char": {
                        "type": "integer",
                        "description": "Optional character offset to paginate through long cached pages (default 0)"
                    },
                    "max_chars": {
                        "type": "integer",
                        "description": format!("Maximum characters to return (default {WEB_FETCH_DEFAULT_MAX_CHARS}, range {WEB_FETCH_MIN_MAX_CHARS}..={WEB_FETCH_HARD_MAX_CHARS})")
                    },
                    "headings_only": {
                        "type": "boolean",
                        "description": "Return only the Markdown heading outline with char offsets so you can jump straight to a section (default false)"
                    },
                    "section": {
                        "type": "string",
                        "description": "Extract only the Markdown section matching this heading name (case-insensitive exact or substring match)"
                    },
                    "bypass_cache": {
                        "type": "boolean",
                        "description": "Set true to skip the 15-minute local response cache and fetch fresh content (default false)"
                    },
                    "fit_markdown": {
                        "type": "boolean",
                        "description": "Apply Crawl4AI-style block density pruning to strip boilerplate nav/footer noise in markdown mode (default false)"
                    },
                    "detailed": {
                        "type": "boolean",
                        "description": "Convert the full cleaned HTML DOM to Markdown (skipping only scripts/styles/svg) instead of Readability main-article cropping, preserving sidebars/tables/navigation (default false)"
                    },
                    "citations": {
                        "type": "boolean",
                        "description": "Convert inline markdown hyperlinks into numbered `[1]` footnotes with a deduplicated `## References` footer (default false)"
                    },
                    "prefer_llms_txt": {
                        "type": "boolean",
                        "description": "When true, probe `/llms-full.txt` and `/llms.txt` on the target origin first for clean LLM-ready documentation markdown (default false)"
                    }
                },
                "required": ["url"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        _ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let initial_url = args
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ZenkoError::Tool("missing `url`".into()))?;
        let format = match args.get("format").and_then(Value::as_str) {
            Some(raw) => WebFetchFormat::parse(raw).ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "Invalid `format` `{raw}`. Valid formats: {}.",
                    WEB_FETCH_FORMATS.join(", ")
                ))
            })?,
            None => WebFetchFormat::Markdown,
        };
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .unwrap_or(WEB_FETCH_DEFAULT_MAX_CHARS as u64)
            .clamp(
                WEB_FETCH_MIN_MAX_CHARS as u64,
                WEB_FETCH_HARD_MAX_CHARS as u64,
            ) as usize;
        let start_char = args
            .get("start_char")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let headings_only = args
            .get("headings_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let section = args
            .get("section")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let bypass_cache = args
            .get("bypass_cache")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let fit_markdown = args
            .get("fit_markdown")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let detailed = args
            .get("detailed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let citations = args
            .get("citations")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let prefer_llms_txt = args
            .get("prefer_llms_txt")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let (entry, cache_hit) = match (!bypass_cache).then(|| self.cache_get(initial_url)).flatten()
        {
            Some(hit) => (hit, true),
            None => {
                // Zero-browser fast-paths: optional llms.txt -> GitHub raw README -> X/Twitter & Bluesky threads (~200ms, 0 MB browser RAM).
                let llms_entry = match prefer_llms_txt && format != WebFetchFormat::Raw {
                    true => match self.client.as_ref() {
                        Some(client) => crate::zcrawl::llms_txt::probe_llms_txt(
                            client,
                            initial_url,
                            true,
                            &cancel,
                        )
                        .await
                        .map(|doc| CachedFetchEntry {
                            request_url: initial_url.to_string(),
                            final_url: doc.url,
                            status_code: 200,
                            content_type: Some("text/markdown".into()),
                            body: doc.body,
                            byte_capped: false,
                            fast_path_label: Some("llms.txt fast-path"),
                            http_meta: FetchHttpMeta::default(),
                            fetched_at: Instant::now(),
                        }),
                        None => None,
                    },
                    false => None,
                };
                let fast_entry = match llms_entry {
                    Some(hit) => Some(hit),
                    None => match format != WebFetchFormat::Raw {
                        true => match self.try_fetch_github_readme(initial_url, cancel.clone()).await {
                            Some(gh) => Some(gh),
                            None => self.try_fetch_social_post(initial_url, cancel.clone()).await,
                        },
                        false => None,
                    },
                };
                match fast_entry {
                    Some(fresh) => {
                        self.cache_put(fresh.clone());
                        (fresh, false)
                    }
                    None => {
                        let fetch_fut = self.fetch_with_verified_redirects(initial_url, cancel.clone());
                        let (final_url, status, content_type, raw_bytes, byte_capped, http_meta) = tokio::select! {
                            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                            res = tokio::time::timeout(Duration::from_secs(DEFAULT_WEB_FETCH_TIMEOUT_SECS), fetch_fut) => {
                                match res {
                                    Ok(inner) => inner?,
                                    Err(_) => return Ok(ToolOutput::err(format!("Fetch timed out after {DEFAULT_WEB_FETCH_TIMEOUT_SECS}s"))),
                                }
                            }
                        };
                        let body = String::from_utf8_lossy(&raw_bytes).into_owned();
                        let is_soft_block = looks_like_soft_block_page(&body);
                        let fresh = CachedFetchEntry {
                            request_url: initial_url.to_string(),
                            final_url,
                            status_code: status.as_u16(),
                            content_type,
                            body,
                            byte_capped,
                            fast_path_label: None,
                            http_meta,
                            fetched_at: Instant::now(),
                        };
                        if status.is_success() && !is_soft_block {
                            self.cache_put(fresh.clone());
                        }
                        (fresh, false)
                    }
                }
            }
        };

        let mut formatted = format_fetched_body(
            &entry.final_url,
            entry.content_type.as_deref(),
            &entry.body,
            format,
            fit_markdown,
            detailed,
            citations,
        );
        let mut spa_rendered = false;
        if format != WebFetchFormat::Raw
            && entry.status_code < 400
            && entry.fast_path_label.is_none()
            && should_parse_as_html(entry.content_type.as_deref(), &entry.body)
            && crate::zsearch::extract::looks_like_empty_spa_shell(&entry.body, &formatted)
            && let Some(ref br) = self.browser
            && let Ok((spa_title, mut spa_md)) =
                br.render_spa_markdown(&entry.final_url, max_chars.max(16_000)).await
            && spa_md.trim().len() > formatted.trim().len().saturating_add(120)
        {
            if let Some(title) = spa_title.filter(|t| !t.trim().is_empty())
                && !spa_md.starts_with("# ")
            {
                spa_md = format!("# {title}\n\n{spa_md}");
            }
            if format == WebFetchFormat::Markdown {
                if fit_markdown {
                    spa_md = prune_to_fit_markdown(&spa_md, ZCRAWL_DEFAULT_FIT_THRESHOLD);
                }
                if citations {
                    spa_md = markdown_with_citations(&spa_md);
                }
            }
            formatted = spa_md;
            spa_rendered = true;
        }
        let cleaned = sanitize_untrusted_markup(&formatted);
        let view = match (headings_only, section) {
            (true, _) => format_markdown_outline(&cleaned),
            (false, Some(sec_query)) => extract_markdown_section(&cleaned, sec_query),
            (false, None) => cleaned,
        };
        let final_text = paginate_utf8_text(&view, start_char, max_chars);
        let cap_note = match entry.byte_capped {
            true => format!(" [body capped at {} KB]", DEFAULT_WEB_FETCH_MAX_BYTES / 1024),
            false => String::new(),
        };
        let cache_note = match cache_hit {
            true => " [cached]",
            false => "",
        };
        let fast_note = match entry.fast_path_label {
            Some(lbl) => format!(" [{lbl}]"),
            None => String::new(),
        };
        let detailed_note = match detailed && format == WebFetchFormat::Markdown {
            true => " [detailed]",
            false => "",
        };
        let spa_note = match spa_rendered {
            true => " [zbrowser SPA fallback]",
            false => "",
        };

        let soft_blocked = entry.status_code < 400
            && !spa_rendered
            && entry.fast_path_label.is_none()
            && looks_like_soft_block_page(&final_text);
        let block_note = match soft_blocked {
            true => " [blocked/challenge page]",
            false => "",
        };
        let meta_note = entry.http_meta.format_inline();
        let rendered = format!(
            "HTTP {} — {} ({}){meta_note}{cache_note}{fast_note}{detailed_note}{cap_note}{spa_note}{block_note}\n\n{final_text}",
            entry.status_code,
            entry.final_url,
            format.as_str()
        );
        Ok(match entry.status_code >= 400 || soft_blocked {
            true => ToolOutput::err(rendered),
            false => ToolOutput::ok(rendered),
        })
    }
}

/// Detects HTTP 200 WAF / CDN soft-block pages (e.g. Akamai EdgeSuite `Access Denied` or
/// Cloudflare `Just a moment...`) so `web_fetch` surfaces an error instead of caching garbage.
pub fn looks_like_soft_block_page(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > WEB_FETCH_SOFT_BLOCK_MAX_CHARS {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    WEB_FETCH_SOFT_BLOCK_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

fn format_fetched_body(
    final_url: &str,
    content_type: Option<&str>,
    body: &str,
    format: WebFetchFormat,
    fit_markdown: bool,
    detailed: bool,
    citations: bool,
) -> String {
    match format {
        WebFetchFormat::Raw => body.to_string(),
        WebFetchFormat::Markdown => match should_parse_as_html(content_type, body) {
            true => {
                let parsed = parse_http_url(final_url).ok();
                let origin = parsed.as_ref().map(|p| p.origin.as_str());
                let base_dir = parsed.as_ref().map(|p| p.base_dir.as_str());
                let mut md = match detailed {
                    true => html_to_markdown(body, origin, base_dir),
                    false => html_to_readable_markdown(body, origin, base_dir).1,
                };
                if fit_markdown {
                    md = prune_to_fit_markdown(&md, ZCRAWL_DEFAULT_FIT_THRESHOLD);
                }
                if citations {
                    md = markdown_with_citations(&md);
                }
                md
            }
            false => body.to_string(),
        },
        WebFetchFormat::Text => match should_parse_as_html(content_type, body) {
            true => html_to_plain_text(body),
            false => body.to_string(),
        },
    }
}

impl WebFetchTool {
    async fn try_fetch_social_post(
        &self,
        initial_url: &str,
        cancel: CancellationToken,
    ) -> Option<CachedFetchEntry> {
        let client = self.client.as_ref()?;
        let doc = try_fetch_social_fastpath(client, initial_url, &cancel).await?;
        Some(CachedFetchEntry {
            request_url: initial_url.to_string(),
            final_url: doc.source_url,
            status_code: 200,
            content_type: Some("text/markdown; charset=utf-8".into()),
            body: doc.markdown,
            byte_capped: false,
            fast_path_label: Some(doc.label),
            http_meta: FetchHttpMeta::default(),
            fetched_at: Instant::now(),
        })
    }

    async fn try_fetch_github_readme(
        &self,
        initial_url: &str,
        cancel: CancellationToken,
    ) -> Option<CachedFetchEntry> {
        let (owner, repo) = parse_github_repo_root(initial_url)?;
        for candidate in WEB_FETCH_GITHUB_README_CANDIDATES {
            if cancel.is_cancelled() {
                return None;
            }
            let raw_url = format!("{ZSEARCH_GITHUB_RAW_BASE}/{owner}/{repo}/{candidate}");
            let fetch_fut = self.fetch_with_verified_redirects(&raw_url, cancel.clone());
            let Ok(Ok((final_url, status, _ct, raw_bytes, byte_capped, http_meta))) =
                tokio::time::timeout(Duration::from_secs(6), fetch_fut).await
            else {
                continue;
            };
            if status.is_success() && !raw_bytes.is_empty() {
                let body = String::from_utf8_lossy(&raw_bytes).into_owned();
                if !body.trim().is_empty() {
                    return Some(CachedFetchEntry {
                        request_url: initial_url.to_string(),
                        final_url,
                        status_code: status.as_u16(),
                        content_type: Some("text/markdown; charset=utf-8".into()),
                        body,
                        byte_capped,
                        fast_path_label: Some("github raw README"),
                        http_meta,
                        fetched_at: Instant::now(),
                    });
                }
            }
        }
        None
    }

    async fn fetch_with_verified_redirects(
        &self,
        start_url: &str,
        cancel: CancellationToken,
    ) -> Result<(String, reqwest::StatusCode, Option<String>, Vec<u8>, bool, FetchHttpMeta)> {
        let client = self.client.as_ref().ok_or_else(|| {
            ZenkoError::Tool("SSRF-safe HTTP client failed to initialize".into())
        })?;
        let mut current_url = start_url.to_string();

        for _hop in 0..=DEFAULT_WEB_FETCH_MAX_REDIRECTS {
            let parsed = verify_url_safe(&current_url).await?;
            current_url = parsed.normalized.clone();
            let hop_started = Instant::now();
            let resp = tokio::select! {
                _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                res = client.get(&parsed.normalized).header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT).send() => {
                    res.map_err(|e| ZenkoError::Tool(format!("fetch failed: {e}")))?
                }
            };
            let ttfb_ms = hop_started.elapsed().as_millis() as u64;

            let status = resp.status();
            if status.is_redirection() {
                let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) else {
                    return Err(ZenkoError::Tool("redirect response missing Location header".into()));
                };
                current_url = resolve_redirect_url(&parsed, loc);
                continue;
            }

            let headers = resp.headers();
            let content_type = headers
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let content_encoding = headers
                .get(reqwest::header::CONTENT_ENCODING)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| sanitize_header_value(s, 32));
            let cache_control = headers
                .get(reqwest::header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| sanitize_header_value(s, 80));
            let hsts = headers.contains_key(reqwest::header::STRICT_TRANSPORT_SECURITY);

            let mut resp = resp;
            let mut buf = Vec::with_capacity(DEFAULT_WEB_FETCH_MAX_BYTES.min(32_768));
            let mut capped = false;
            while let Some(chunk) = resp
                .chunk()
                .await
                .map_err(|e| ZenkoError::Tool(format!("read body failed: {e}")))?
            {
                let remaining = DEFAULT_WEB_FETCH_MAX_BYTES.saturating_sub(buf.len());
                match chunk.len() <= remaining {
                    true => buf.extend_from_slice(&chunk),
                    false => {
                        buf.extend_from_slice(&chunk[..remaining]);
                        capped = true;
                        break;
                    }
                }
            }
            let http_meta = FetchHttpMeta {
                ttfb_ms: Some(ttfb_ms),
                raw_bytes: Some(buf.len()),
                content_encoding,
                cache_control,
                hsts,
            };
            return Ok((current_url, status, content_type, buf, capped, http_meta));
        }

        Err(ZenkoError::Tool(format!(
            "exceeded maximum redirects ({DEFAULT_WEB_FETCH_MAX_REDIRECTS})"
        )))
    }
}

const GITHUB_NON_REPO_PATHS: &[&str] = &[
    "settings",
    "search",
    "explore",
    "topics",
    "trending",
    "orgs",
    "marketplace",
    "sponsors",
    "features",
    "pricing",
    "login",
    "signup",
    "notifications",
    "issues",
    "pulls",
    "about",
    "enterprise",
    "collections",
];

/// Matches root repository URLs like `https://github.com/owner/repo` (optionally `.git`, `/`, `#readme`)
/// while leaving subpaths (`/issues`, `/blob/...`, `/pull/...`) untouched.
pub fn parse_github_repo_root(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let (host, path_and_q) = rest.split_once('/')?;
    if !host.eq_ignore_ascii_case("github.com") && !host.eq_ignore_ascii_case("www.github.com") {
        return None;
    }
    let path_only = path_and_q.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path_only.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() != 2 {
        return None;
    }
    let owner = segments[0];
    let repo = segments[1].strip_suffix(".git").unwrap_or(segments[1]);
    if owner.is_empty()
        || repo.is_empty()
        || GITHUB_NON_REPO_PATHS
            .iter()
            .any(|p| p.eq_ignore_ascii_case(owner))
    {
        return None;
    }
    let valid_ident = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    match valid_ident(owner) && valid_ident(repo) {
        true => Some((owner.to_string(), repo.to_string())),
        false => None,
    }
}

#[derive(Debug, Clone)]
struct MarkdownHeading {
    level: u8,
    title: String,
    byte_offset: usize,
    char_offset: usize,
}

fn scan_markdown_headings(md: &str) -> Vec<MarkdownHeading> {
    let mut headings = Vec::new();
    let mut in_fence = false;
    let mut byte_offset = 0usize;
    let mut char_offset = 0usize;

    for raw_line in md.split_inclusive('\n') {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && trimmed.starts_with('#') {
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) {
                let after = &trimmed[hashes..];
                if after.starts_with(' ') || after.starts_with('\t') {
                    let title = after.trim().trim_end_matches('#').trim();
                    if !title.is_empty() {
                        headings.push(MarkdownHeading {
                            level: hashes as u8,
                            title: title.to_string(),
                            byte_offset,
                            char_offset,
                        });
                    }
                }
            }
        }
        byte_offset += raw_line.len();
        char_offset += raw_line.chars().count();
    }
    headings
}

pub fn format_markdown_outline(md: &str) -> String {
    let headings = scan_markdown_headings(md);
    if headings.is_empty() {
        return format!(
            "(no Markdown headings detected; total {} chars — omit `headings_only` to read content)",
            md.chars().count()
        );
    }
    let total_chars = md.chars().count();
    let mut out = format!(
        "Document Outline ({} heading(s), {} total chars — pass `section=\"...\"` or `start_char=N` to read):\n",
        headings.len(),
        total_chars
    );
    for h in &headings {
        let hashes = "#".repeat(h.level as usize);
        out.push_str(&format!("- {hashes} {} (char {})\n", h.title, h.char_offset));
    }
    out
}

pub fn extract_markdown_section(md: &str, query: &str) -> String {
    let want = query.trim().to_ascii_lowercase();
    let headings = scan_markdown_headings(md);
    let matched_idx = headings
        .iter()
        .position(|h| h.title.to_ascii_lowercase() == want)
        .or_else(|| {
            headings
                .iter()
                .position(|h| h.title.to_ascii_lowercase().contains(&want))
        });

    let Some(idx) = matched_idx else {
        let outline = format_markdown_outline(md);
        return format!("Section `{query}` not found.\n\n{outline}");
    };

    let start_byte = headings[idx].byte_offset;
    let level = headings[idx].level;
    let end_byte = headings[idx + 1..]
        .iter()
        .find(|h| h.level <= level)
        .map(|h| h.byte_offset)
        .unwrap_or(md.len());

    md[start_byte..end_byte].trim().to_string()
}

pub fn paginate_utf8_text(text: &str, start_char: usize, max_chars: usize) -> String {
    let total_chars = text.chars().count();
    if start_char >= total_chars {
        return format!(
            "[start_char={start_char} is past end of document ({total_chars} total chars)]"
        );
    }
    let start_byte = text
        .char_indices()
        .nth(start_char)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len());
    let rest = &text[start_byte..];
    let remaining_chars = total_chars.saturating_sub(start_char);
    match remaining_chars > max_chars {
        true => {
            let end_rel = rest
                .char_indices()
                .nth(max_chars)
                .map(|(idx, _)| idx)
                .unwrap_or(rest.len());
            let next_start = start_char + max_chars;
            format!(
                "{}\n\n[chars {start_char}..{next_start} of {total_chars} — pass `start_char={next_start}` to continue]",
                &rest[..end_rel]
            )
        }
        false if start_char > 0 => {
            format!("{rest}\n\n[chars {start_char}..{total_chars} of {total_chars} — end of document]")
        }
        false => rest.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_classifier_blocks_local_private_metadata_and_mapped_ips() {
        for blocked in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.1.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            let ip: IpAddr = blocked.parse().expect("valid ip");
            assert!(is_blocked_ip(ip), "expected {blocked} to be blocked");
        }

        for public in ["1.1.1.1", "8.8.8.8", "93.184.216.34", "2606:4700:4700::1111"] {
            let ip: IpAddr = public.parse().expect("valid ip");
            assert!(!is_blocked_ip(ip), "expected {public} to be allowed");
        }

        assert!(is_blocked_hostname("localhost"));
        assert!(is_blocked_hostname("metadata.google.internal"));
        assert!(!is_blocked_hostname("docs.rs"));
    }

    #[test]
    fn html_state_machine_converts_markdown_and_plain_text_and_caches() {
        let html = "<html><style>body{color:red}</style><script>alert(1)</script><nav><a href=\"/pricing\">Pricing</a></nav><main><h1>Zenko</h1><p>Fast <a href=\"/docs\">Rust</a></p></main></html>";
        let md = format_fetched_body(
            "https://zenko.dev/index.html",
            Some("text/html; charset=utf-8"),
            html,
            WebFetchFormat::Markdown,
            false,
            false,
            false,
        );
        assert!(md.contains("# Zenko"), "md={md}");
        assert!(md.contains("[Rust](https://zenko.dev/docs)"), "md={md}");
        assert!(!md.contains("alert(1)"));

        let detailed_md = format_fetched_body(
            "https://zenko.dev/index.html",
            Some("text/html; charset=utf-8"),
            html,
            WebFetchFormat::Markdown,
            false,
            true,
            false,
        );
        assert!(
            detailed_md.contains("[Pricing](https://zenko.dev/pricing)")
                && detailed_md.contains("# Zenko"),
            "detailed_md={detailed_md}"
        );

        let txt = format_fetched_body(
            "https://zenko.dev/index.html",
            Some("text/html"),
            html,
            WebFetchFormat::Text,
            false,
            false,
            false,
        );
        assert!(txt.contains("Zenko") && txt.contains("Fast"), "txt={txt}");

        let tool = WebFetchTool::new(Client::new());
        tool.cache_put(CachedFetchEntry {
            request_url: "https://zenko.dev".into(),
            final_url: "https://zenko.dev/".into(),
            status_code: 200,
            content_type: Some("text/plain".into()),
            body: "hello".into(),
            byte_capped: false,
            fast_path_label: None,
            http_meta: FetchHttpMeta::default(),
            fetched_at: Instant::now(),
        });
        assert_eq!(
            tool.cache_get("https://zenko.dev").map(|e| e.body),
            Some("hello".into())
        );
    }

    #[test]
    fn parse_http_url_rejects_malformed_ipv6_trailing_garbage() {
        let p1 = parse_http_url("https://[::1]:8080/a").expect("valid ipv6 with port");
        assert_eq!(p1.host, "::1");
        assert_eq!(p1.port, 8080);

        let p2 = parse_http_url("https://[2606:4700::1111]/ok").expect("valid ipv6");
        assert_eq!(p2.host, "2606:4700::1111");

        assert!(parse_http_url("https://[::1]evil.com/a").is_err());
        assert!(parse_http_url("https://[::1]:notaport/a").is_err());
    }

    #[test]
    fn resolve_redirect_url_preserves_directory_and_passes_bad_schemes_to_validator() {
        let base = parse_http_url("https://docs.rs/zenko/latest/index.html").expect("base");
        assert_eq!(
            resolve_redirect_url(&base, "guide.html"),
            "https://docs.rs/zenko/latest/guide.html"
        );
        assert_eq!(resolve_redirect_url(&base, "/root"), "https://docs.rs/root");
        assert_eq!(
            resolve_redirect_url(&base, "HTTPS://example.com/b"),
            "HTTPS://example.com/b"
        );
        let file_redir = resolve_redirect_url(&base, "file:///etc/passwd");
        assert!(parse_http_url(&file_redir).is_err());
        let js_redir = resolve_redirect_url(&base, "javascript:alert(1)");
        assert!(parse_http_url(&js_redir).is_err());
    }

    #[test]
    fn github_repo_root_parser_matches_roots_and_skips_subpaths() {
        assert_eq!(
            parse_github_repo_root("https://github.com/tokio-rs/tokio"),
            Some(("tokio-rs".into(), "tokio".into()))
        );
        assert_eq!(
            parse_github_repo_root("https://github.com/aswin402/zenko.git#readme"),
            Some(("aswin402".into(), "zenko".into()))
        );
        assert_eq!(
            parse_github_repo_root("https://github.com/tokio-rs/tokio/issues/42"),
            None
        );
        assert_eq!(
            parse_github_repo_root("https://github.com/settings/tokens"),
            None
        );
    }

    #[test]
    fn markdown_outline_section_and_utf8_pagination_skip_code_fences() {
        let doc = "# Zenko\nIntro\n\n## Install\nRun:\n```bash\n# Not a heading\ncargo install zenko\n```\n\n### Linux\nUse apt.\n\n## Usage\nHello 🚀 world!";
        let outline = format_markdown_outline(doc);
        assert!(outline.contains("- # Zenko (char 0)"), "{outline}");
        assert!(outline.contains("- ## Install"), "{outline}");
        assert!(outline.contains("- ### Linux"), "{outline}");
        assert!(outline.contains("- ## Usage"), "{outline}");
        assert!(!outline.contains("Not a heading"), "fenced comment leaked: {outline}");

        let sec = extract_markdown_section(doc, "install");
        assert!(sec.starts_with("## Install"), "{sec}");
        assert!(sec.contains("### Linux"), "nested subsection missing: {sec}");
        assert!(!sec.contains("## Usage"), "next sibling heading leaked: {sec}");

        let missing = extract_markdown_section(doc, "nonexistent");
        assert!(missing.contains("not found") && missing.contains("Document Outline"));

        let page1 = paginate_utf8_text("Hello 🚀 world! More text here.", 0, 10);
        assert!(page1.contains("Hello 🚀 wo") && page1.contains("start_char=10"), "{page1}");
        let page2 = paginate_utf8_text("Hello 🚀 world! More text here.", 10, 50);
        assert!(page2.contains("rld! More text here.") && page2.contains("end of document"), "{page2}");
    }

    #[test]
    fn soft_block_detector_catches_akamai_and_cloudflare_http_200_walls() {
        let akamai = "# Access Denied\n\nYou don't have permission to access \"http://www.theweek.in/...\" on this server.\nhttps://errors.edgesuite.net/18.abc";
        assert!(looks_like_soft_block_page(akamai));
        let cf = "Just a moment...\nEnable JavaScript and cookies to continue";
        assert!(looks_like_soft_block_page(cf));
        let normal = "# Warren Buffett\nWarren Edward Buffett was an American investor and philanthropist.";
        assert!(!looks_like_soft_block_page(normal));
    }

    #[test]
    fn ssrf_parser_blocks_backslash_confusion_userinfo_octal_hex_and_ipv6_ranges() {
        assert!(parse_http_url("http://169.254.169.254\\@public.example/latest/meta-data/").is_err());
        assert!(parse_http_url("https://user:pass@example.com/path").is_err());
        assert!(parse_http_url("http://127.0.0.1@example.com/").is_err());

        // WHATWG URL canonicalizes hex/octal IPv4 into typed `127.0.0.1` -> blocked by is_blocked_ip!
        let hex_ip = parse_http_url("http://0x7f000001/").expect("canonicalized hex IP");
        assert_eq!(hex_ip.host, "127.0.0.1");
        assert!(is_blocked_ip(hex_ip.host.parse().expect("ip")));

        assert!(is_blocked_ip("64:ff9b::169.254.169.254".parse().expect("nat64")));
        assert!(is_blocked_ip("64:ff9b:1::1".parse().expect("nat64 local")));
        assert!(is_blocked_ip("fd00:ec2::254".parse().expect("imds v6")));
        assert!(is_blocked_ip("2002:7f00:0001::1".parse().expect("6to4 loopback")));
        assert!(is_blocked_ip("2001:0::1".parse().expect("teredo")));
        assert!(is_blocked_hostname("metadata.goog"));
        assert!(is_blocked_hostname("instance-data.ec2.internal"));
    }

    #[test]
    fn fetch_http_meta_formats_inline_and_sanitizes_headers() {
        assert_eq!(FetchHttpMeta::default().format_inline(), "");

        let meta = FetchHttpMeta {
            ttfb_ms: Some(142),
            raw_bytes: Some(25_600),
            content_encoding: sanitize_header_value(" br \r\n", 32),
            cache_control: sanitize_header_value("public, max-age=3600<script>", 80),
            hsts: true,
        };
        let rendered = meta.format_inline();
        assert_eq!(
            rendered,
            " · 142ms · 25.0 KB · encoding=br · hsts=yes · cache-control=public, max-age=3600script"
        );
        assert_eq!(sanitize_header_value(" \r\n<> ", 32), None);
    }

    #[tokio::test]
    async fn ssrf_dns_pinning_resolver_blocks_localhost_and_internal_hosts_at_dial_time() {
        let client = build_ssrf_safe_http_client().expect("build ssrf client");
        for blocked_url in [
            "http://localhost:1/",
            "http://metadata.google.internal/computeMetadata/v1/",
            "http://instance-data/",
        ] {
            let err = client
                .get(blocked_url)
                .send()
                .await
                .expect_err("SSRF DNS-pinning resolver must reject blocked host at dial time");
            let msg = format!("{err:?}");
            assert!(
                msg.contains("SSRF protection") || err.is_connect(),
                "expected SSRF connect rejection for `{blocked_url}`, got: {msg}"
            );
        }
    }
}
