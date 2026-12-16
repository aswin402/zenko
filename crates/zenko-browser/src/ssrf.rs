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
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| ZenkoError::PolicyDenied(format!("URL `{trimmed}` must use http:// or https://")))?;
    let scheme_lc = scheme.to_ascii_lowercase();
    if scheme_lc != "http" && scheme_lc != "https" {
        return Err(ZenkoError::PolicyDenied(format!(
            "scheme `{scheme_lc}://` is blocked in zbrowser (only http/https permitted)"
        )));
    }
    let pre_path_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if rest[..pre_path_end].contains('\\') {
        return Err(ZenkoError::PolicyDenied(
            "backslash in URL authority is forbidden in zbrowser (SSRF protection)".into(),
        ));
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|e| ZenkoError::Tool(format!("invalid URL `{trimmed}`: {e}")))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ZenkoError::PolicyDenied(
            "URLs with embedded userinfo credentials are blocked in zbrowser (SSRF protection)"
                .into(),
        ));
    }
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| ZenkoError::Tool(format!("invalid port in `{trimmed}`")))?;
    let host = match parsed.host() {
        Some(url::Host::Domain(d)) if !d.is_empty() => d.to_string(),
        Some(url::Host::Ipv4(v4)) => v4.to_string(),
        Some(url::Host::Ipv6(v6)) => v6.to_string(),
        _ => return Err(ZenkoError::Tool(format!("URL `{trimmed}` is missing a host"))),
    };
    Ok(ParsedNavUrl {
        scheme: parsed.scheme().to_string(),
        host,
        port,
        normalized: parsed.as_str().to_string(),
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
    // Alibaba metadata (100.100.100.200), multicast, broadcast, documentation, benchmark, and reserved.
    let always_blocked = o[0] == 0
        || (o[0] == 169 && o[1] == 254)
        || ip == Ipv4Addr::new(100, 100, 100, 200)
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || o[0] >= 240;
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
    // IPv4-compatible `::/96` & SIIT `::ffff:0:0:0/96`
    if segs[0..6] == [0, 0, 0, 0, 0, 0] || segs[0..6] == [0, 0, 0, 0, 0xffff, 0] {
        let embedded = Ipv4Addr::new(
            (segs[6] >> 8) as u8,
            (segs[6] & 0xff) as u8,
            (segs[7] >> 8) as u8,
            (segs[7] & 0xff) as u8,
        );
        return check_ipv4_allowed(embedded, cfg, host);
    }
    // NAT64 well-known `64:ff9b::/96` -> validate embedded IPv4
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2..6] == [0, 0, 0, 0] {
        let embedded = Ipv4Addr::new(
            (segs[6] >> 8) as u8,
            (segs[6] & 0xff) as u8,
            (segs[7] >> 8) as u8,
            (segs[7] & 0xff) as u8,
        );
        return check_ipv4_allowed(embedded, cfg, host);
    }
    // 6to4 `2002::/16` -> validate embedded IPv4
    if segs[0] == 0x2002 {
        let embedded = Ipv4Addr::new(
            (segs[1] >> 8) as u8,
            (segs[1] & 0xff) as u8,
            (segs[2] >> 8) as u8,
            (segs[2] & 0xff) as u8,
        );
        return check_ipv4_allowed(embedded, cfg, host);
    }
    // Unconditionally block AWS IPv6 IMDS (`fd00:ec2::254`) even when `allow_private_lan = true`.
    let is_aws_imds_v6 = ip == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254);
    let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
    let is_site_local = (segs[0] & 0xffc0) == 0xfec0;
    let is_nat64_local = segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0x0001;
    let is_discard = segs[0] == 0x0100 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0;
    let is_teredo_or_ietf = segs[0] == 0x2001 && (segs[1] & 0xfe00) == 0x0000;
    let is_doc = (segs[0] == 0x2001 && segs[1] == 0x0db8)
        || (segs[0] == 0x3fff && (segs[1] & 0xf000) == 0x0000);
    if is_aws_imds_v6
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_link_local
        || is_site_local
        || is_nat64_local
        || is_discard
        || is_teredo_or_ietf
        || is_doc
    {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_ssrf_blocks_backslash_confusion_userinfo_imds_v6_and_nat64() {
        assert!(parse_nav_url("http://169.254.169.254\\@public.example/").is_err());
        assert!(parse_nav_url("http://user:pass@public.example/").is_err());

        let mut lan_cfg = BrowserConfig::default();
        lan_cfg.allow_private_lan = true;
        lan_cfg.allow_localhost = true;

        // AWS IPv6 IMDS and NAT64 -> IPv4 IMDS remain blocked even when allow_private_lan=true
        assert!(check_ip_allowed("fd00:ec2::254".parse().expect("ip"), &lan_cfg, "imds").is_err());
        assert!(
            check_ip_allowed("64:ff9b::169.254.169.254".parse().expect("ip"), &lan_cfg, "nat64")
                .is_err()
        );
    }
}
