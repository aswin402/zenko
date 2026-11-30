//! Pure-Rust, zero-regex SSRF & protocol guard for `zbrowser` navigation.
//! Blocks non-HTTP(S) schemes (`file://`, `chrome://`, `javascript:`, `data:`), always blocks
//! cloud metadata endpoints (`169.254.169.254`, `metadata.google.internal`, `100.100.100.200`),
//! and honors declarative `allow_localhost` / `allow_private_lan` policy flags.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use zenko_core::{BrowserConfig, Result, ZenkoError};

#[derive(Debug, Clone)]
pub struct ParsedNavUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub normalized: String,
}

/// Validates and normalizes a navigation URL deterministically before sending it to the browser.
pub async fn validate_browser_url(raw: &str, cfg: &BrowserConfig) -> Result<ParsedNavUrl> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ZenkoError::Tool("browser URL cannot be empty".into()));
    }
    let parsed = parse_nav_url(trimmed)?;
    let lower_host = parsed.host.trim_end_matches('.').to_ascii_lowercase();

    // Always block cloud instance metadata endpoints unconditionally.
    if is_metadata_hostname(&lower_host) {
        return Err(ZenkoError::PolicyDenied(format!(
            "blocked metadata host `{lower_host}` (zbrowser SSRF protection)"
        )));
    }

    if !is_host_in_allowed_domains(&lower_host, &cfg.allowed_domains) {
        return Err(ZenkoError::PolicyDenied(format!(
            "blocked host `{lower_host}` — not in `[browser].allowed_domains` ({})",
            cfg.allowed_domains.join(", ")
        )));
    }

    let is_local_name = lower_host == "localhost" || lower_host.ends_with(".localhost");
    if is_local_name && !cfg.allow_localhost {
        return Err(ZenkoError::PolicyDenied(format!(
            "blocked localhost host `{lower_host}` (`[browser].allow_localhost = false`)"
        )));
    }
    if (lower_host.ends_with(".local") || lower_host.ends_with(".internal"))
        && !cfg.allow_private_lan
    {
        return Err(ZenkoError::PolicyDenied(format!(
            "blocked internal host `{lower_host}` (`[browser].allow_private_lan = false`)"
        )));
    }

    if let Ok(ip) = lower_host.parse::<IpAddr>() {
        check_ip_allowed(ip, cfg, &lower_host)?;
        return Ok(parsed);
    }

    let addrs = tokio::net::lookup_host((lower_host.as_str(), parsed.port))
        .await
        .map_err(|e| ZenkoError::Tool(format!("DNS resolution failed for `{lower_host}`: {e}")))?;
    let mut resolved = false;
    for sock in addrs {
        resolved = true;
        check_ip_allowed(sock.ip(), cfg, &lower_host)?;
    }
    match resolved {
        true => Ok(parsed),
        false => Err(ZenkoError::Tool(format!(
            "DNS returned no addresses for `{lower_host}`"
        ))),
    }
}

pub fn parse_nav_url(raw: &str) -> Result<ParsedNavUrl> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| ZenkoError::PolicyDenied(format!("URL `{raw}` must use http:// or https://")))?;
    let scheme_lc = scheme.to_ascii_lowercase();
    let default_port = match scheme_lc.as_str() {
        "http" => 80u16,
        "https" => 443u16,
        _ => {
            return Err(ZenkoError::PolicyDenied(format!(
                "scheme `{scheme_lc}://` is blocked in zbrowser (only http/https permitted)"
            )));
        }
    };

    let authority_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err(ZenkoError::Tool(format!("URL `{raw}` is missing a host")));
    }
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);

    let (host, port) = match host_port.starts_with('[') {
        true => {
            let close = host_port
                .find(']')
                .ok_or_else(|| ZenkoError::Tool(format!("malformed IPv6 host in `{raw}`")))?;
            let h = &host_port[1..close];
            let tail = &host_port[close + 1..];
            let p = match tail.is_empty() {
                true => default_port,
                false => tail
                    .strip_prefix(':')
                    .and_then(|s| s.parse::<u16>().ok())
                    .ok_or_else(|| ZenkoError::Tool(format!("invalid port in `{raw}`")))?,
            };
            (h.to_string(), p)
        }
        false => match host_port.rsplit_once(':') {
            Some((h, p_str)) if !h.contains(':') => {
                let p = p_str
                    .parse::<u16>()
                    .map_err(|_| ZenkoError::Tool(format!("invalid port in `{raw}`")))?;
                (h.to_string(), p)
            }
            _ => (host_port.to_string(), default_port),
        },
    };
    if host.is_empty() {
        return Err(ZenkoError::Tool(format!("URL `{raw}` is missing a host")));
    }
    Ok(ParsedNavUrl {
        scheme: scheme_lc,
        host,
        port,
        normalized: raw.to_string(),
    })
}

/// Pure-Rust zero-regex domain allowlist check: exact host or subdomain match (`example.com` matches `app.example.com`).
pub fn is_host_in_allowed_domains(host: &str, allowed_domains: &[String]) -> bool {
    if allowed_domains.is_empty() {
        return true;
    }
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    allowed_domains.iter().any(|raw| {
        let mut pat = raw.trim().to_ascii_lowercase();
        if let Some((_, rest)) = pat.split_once("://") {
            pat = rest.to_string();
        }
        if let Some((authority, _)) = pat.split_once('/') {
            pat = authority.to_string();
        }
        if let Some((only_host, _)) = pat.split_once(':') {
            pat = only_host.to_string();
        }
        let pat = pat
            .trim_start_matches("*.")
            .trim_start_matches('.')
            .trim_end_matches('.');
        !pat.is_empty() && (h == pat || h.ends_with(&format!(".{pat}")))
    })
}

fn is_metadata_hostname(host: &str) -> bool {
    matches!(
        host,
        "metadata.google.internal"
            | "metadata.goog"
            | "metadata"
            | "instance-data"
            | "instance-data.ec2.internal"
    )
}

fn check_ip_allowed(ip: IpAddr, cfg: &BrowserConfig, host: &str) -> Result<()> {
    match ip {
        IpAddr::V4(v4) => check_ipv4_allowed(v4, cfg, host),
        IpAddr::V6(v6) => check_ipv6_allowed(v6, cfg, host),
    }
}

fn check_ipv4_allowed(ip: Ipv4Addr, cfg: &BrowserConfig, host: &str) -> Result<()> {
    let o = ip.octets();
    // Always block unspecified (0.0.0.0/8), link-local / AWS-GCP-Azure metadata (169.254.0.0/16),
    // Alibaba metadata (100.100.100.200), multicast, and broadcast.
    let always_blocked = o[0] == 0
        || (o[0] == 169 && o[1] == 254)
        || ip == Ipv4Addr::new(100, 100, 100, 200)
        || ip.is_multicast()
        || ip.is_broadcast();
    if always_blocked {
        return Err(ZenkoError::PolicyDenied(format!(
            "host `{host}` resolved to protected metadata/link-local IP `{ip}`"
        )));
    }
    if ip.is_loopback() {
        return match cfg.allow_localhost {
            true => Ok(()),
            false => Err(ZenkoError::PolicyDenied(format!(
                "host `{host}` resolved to loopback IP `{ip}` (`allow_localhost = false`)"
            ))),
        };
    }
    let is_private = ip.is_private() || (o[0] == 100 && (o[1] & 0xc0) == 64);
    if is_private && !cfg.allow_private_lan {
        return Err(ZenkoError::PolicyDenied(format!(
            "host `{host}` resolved to private LAN IP `{ip}` (`allow_private_lan = false`)"
        )));
    }
    Ok(())
}

fn check_ipv6_allowed(ip: Ipv6Addr, cfg: &BrowserConfig, host: &str) -> Result<()> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return check_ipv4_allowed(mapped, cfg, host);
    }
    let segs = ip.segments();
    let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
    if ip.is_unspecified() || ip.is_multicast() || is_link_local {
        return Err(ZenkoError::PolicyDenied(format!(
            "host `{host}` resolved to protected IPv6 address `{ip}`"
        )));
    }
    if ip.is_loopback() {
        return match cfg.allow_localhost {
            true => Ok(()),
            false => Err(ZenkoError::PolicyDenied(format!(
                "host `{host}` resolved to IPv6 loopback `{ip}` (`allow_localhost = false`)"
            ))),
        };
    }
    let is_unique_local = (segs[0] & 0xfe00) == 0xfc00;
    if is_unique_local && !cfg.allow_private_lan {
        return Err(ZenkoError::PolicyDenied(format!(
            "host `{host}` resolved to private IPv6 `{ip}` (`allow_private_lan = false`)"
        )));
    }
    Ok(())
}
