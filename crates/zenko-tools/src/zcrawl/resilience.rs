//! Crawlee-inspired resilience primitives (zero external crates):
//! - `AutoscaledPool`: reads live host RAM (`/proc/meminfo`) & CPU load (`/proc/loadavg`) to
//!   scale crawl concurrency safely without OOMs or CPU saturation.
//! - `DomainSessionPool`: tracks per-domain cookie jars and exponential backoff on HTTP 429/503.

use reqwest::Client;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use zenko_core::{
    DEFAULT_WEB_FETCH_USER_AGENT, ZCRAWL_HIGH_LOAD_RATIO, ZCRAWL_MAX_CONCURRENCY,
    ZCRAWL_MIN_CONCURRENCY, ZCRAWL_MIN_FREE_RAM_MB,
};

#[derive(Debug, Clone, Copy)]
pub struct HostHealthSample {
    pub available_ram_mb: Option<u64>,
    pub load_ratio: Option<f64>,
}

/// Samples current host memory & CPU pressure directly from Linux `/proc` (falls back gracefully on non-Linux).
pub fn sample_host_health() -> HostHealthSample {
    let available_ram_mb = read_proc_mem_available_mb();
    let load_ratio = read_proc_load_ratio();
    HostHealthSample {
        available_ram_mb,
        load_ratio,
    }
}

/// Computes safe live concurrency (`AutoscaledPool`) given desired max concurrency and current host health.
pub fn compute_autoscaled_concurrency(desired: usize, health: HostHealthSample) -> usize {
    let cap = desired.clamp(ZCRAWL_MIN_CONCURRENCY, ZCRAWL_MAX_CONCURRENCY);
    if let Some(avail_mb) = health.available_ram_mb
        && avail_mb < ZCRAWL_MIN_FREE_RAM_MB
    {
        return ZCRAWL_MIN_CONCURRENCY;
    }
    if let Some(ratio) = health.load_ratio {
        if ratio >= 1.25 {
            return ZCRAWL_MIN_CONCURRENCY;
        }
        if ratio >= ZCRAWL_HIGH_LOAD_RATIO {
            return (cap / 2).max(ZCRAWL_MIN_CONCURRENCY);
        }
    }
    cap
}

fn read_proc_mem_available_mb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            let kb = rest.split_ascii_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

fn read_proc_load_ratio() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    let load1 = text.split_ascii_whitespace().next()?.parse::<f64>().ok()?;
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(4.0)
        .max(1.0);
    Some(load1 / cpus)
}

#[derive(Debug, Default)]
struct DomainSession {
    cookies: HashMap<String, String>,
    backoff_until: Option<Instant>,
    consecutive_blocks: u32,
}

/// Per-domain session jar & rate-limit backoff tracker (`SessionPool` pattern).
#[derive(Debug, Default)]
pub struct DomainSessionPool {
    domains: HashMap<String, DomainSession>,
}

impl DomainSessionPool {
    pub fn cookie_header(&self, host: &str) -> Option<String> {
        let sess = self.domains.get(&host.to_ascii_lowercase())?;
        if sess.cookies.is_empty() {
            return None;
        }
        let pairs: Vec<String> = sess
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        Some(pairs.join("; "))
    }

    pub fn seed_cookie_header(&mut self, host: &str, cookie_header: &str) {
        let sess = self.domains.entry(host.to_ascii_lowercase()).or_default();
        for pair in cookie_header.split(';') {
            if sess.cookies.len() >= 24 {
                break;
            }
            if let Some((name, val)) = pair.trim().split_once('=') {
                let k = name.trim();
                let v = val.trim();
                if !k.is_empty() && k.len() <= 64 && v.len() <= 512 {
                    sess.cookies.insert(k.to_string(), v.to_string());
                }
            }
        }
    }

    pub fn absorb_set_cookie_headers<'a>(&mut self, host: &str, headers: impl Iterator<Item = &'a str>) {
        let sess = self.domains.entry(host.to_ascii_lowercase()).or_default();
        for raw in headers {
            if sess.cookies.len() >= 24 {
                break;
            }
            let first = raw.split(';').next().unwrap_or("").trim();
            if let Some((name, val)) = first.split_once('=') {
                let k = name.trim();
                let v = val.trim();
                if !k.is_empty() && k.len() <= 64 && v.len() <= 512 {
                    sess.cookies.insert(k.to_string(), v.to_string());
                }
            }
        }
    }

    pub fn wait_duration_for(&self, host: &str) -> Duration {
        let Some(sess) = self.domains.get(&host.to_ascii_lowercase()) else {
            return Duration::ZERO;
        };
        match sess.backoff_until {
            Some(until) => until.saturating_duration_since(Instant::now()),
            None => Duration::ZERO,
        }
    }

    pub fn record_success(&mut self, host: &str) {
        if let Some(sess) = self.domains.get_mut(&host.to_ascii_lowercase()) {
            sess.consecutive_blocks = 0;
            sess.backoff_until = None;
        }
    }

    /// Applies bounded exponential backoff on HTTP 429/503 (respects `Retry-After` seconds if present).
    pub fn record_rate_limit(&mut self, host: &str, retry_after_secs: Option<u64>) -> Duration {
        let sess = self.domains.entry(host.to_ascii_lowercase()).or_default();
        sess.consecutive_blocks = sess.consecutive_blocks.saturating_add(1);
        let exp_ms = 500u64.saturating_mul(1u64 << sess.consecutive_blocks.min(4));
        let delay_ms = match retry_after_secs {
            Some(s) => (s.clamp(1, 15)) * 1000,
            None => exp_ms.clamp(500, 10_000),
        };
        let dur = Duration::from_millis(delay_ms);
        sess.backoff_until = Some(Instant::now() + dur);
        dur
    }
}

/// Crawlee-inspired round-robin egress HTTP client pool for operator-configured `[web_search].proxy_urls`.
/// Always falls back cleanly to the base direct `Client` when no proxies are configured.
pub struct ProxyClientPool {
    direct: Client,
    proxied: Vec<Client>,
    cursor: AtomicUsize,
}

impl ProxyClientPool {
    pub fn new(direct: Client, proxy_urls: &[String]) -> Self {
        let mut proxied = Vec::new();
        for raw in proxy_urls {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(proxy) = reqwest::Proxy::all(trimmed)
                && let Ok(cli) = Client::builder()
                    .proxy(proxy)
                    .dns_resolver(std::sync::Arc::new(crate::web::SsrfSafeResolver))
                    .user_agent(DEFAULT_WEB_FETCH_USER_AGENT)
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
            {
                proxied.push(cli);
            }
        }
        Self {
            direct,
            proxied,
            cursor: AtomicUsize::new(0),
        }
    }

    pub fn proxy_count(&self) -> usize {
        self.proxied.len()
    }

    pub fn next_client(&self) -> Client {
        match self.proxied.is_empty() {
            true => self.direct.clone(),
            false => {
                let idx = self.cursor.fetch_add(1, Ordering::Relaxed) % self.proxied.len();
                self.proxied[idx].clone()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoscaled_pool_throttles_under_low_ram_or_high_load() {
        assert_eq!(
            compute_autoscaled_concurrency(
                6,
                HostHealthSample {
                    available_ram_mb: Some(200),
                    load_ratio: Some(0.2),
                }
            ),
            1
        );
        assert_eq!(
            compute_autoscaled_concurrency(
                6,
                HostHealthSample {
                    available_ram_mb: Some(4096),
                    load_ratio: Some(0.95),
                }
            ),
            3
        );
        assert_eq!(
            compute_autoscaled_concurrency(
                6,
                HostHealthSample {
                    available_ram_mb: Some(4096),
                    load_ratio: Some(0.30),
                }
            ),
            6
        );
    }

    #[test]
    fn session_pool_captures_cookies_and_applies_backoff() {
        let mut pool = DomainSessionPool::default();
        pool.absorb_set_cookie_headers(
            "docs.example.com",
            ["sid=abc123; Path=/; HttpOnly", "theme=dark; Max-Age=3600"].into_iter(),
        );
        let hdr = pool.cookie_header("docs.example.com").expect("cookies");
        assert!(hdr.contains("sid=abc123"));
        assert!(hdr.contains("theme=dark"));

        let d1 = pool.record_rate_limit("docs.example.com", None);
        assert!(d1 >= Duration::from_millis(500));
        assert!(pool.wait_duration_for("docs.example.com") > Duration::ZERO);
        pool.record_success("docs.example.com");
        assert_eq!(pool.wait_duration_for("docs.example.com"), Duration::ZERO);
    }

    #[test]
    fn proxy_client_pool_rotates_and_falls_back_cleanly() {
        let base = Client::new();
        let empty = ProxyClientPool::new(base.clone(), &[]);
        assert_eq!(empty.proxy_count(), 0);
        let _ = empty.next_client();

        let multi = ProxyClientPool::new(
            base,
            &[
                "http://127.0.0.1:8080".into(),
                "http://127.0.0.1:8081".into(),
            ],
        );
        assert_eq!(multi.proxy_count(), 2);
        let _ = multi.next_client();
        let _ = multi.next_client();
    }
}
