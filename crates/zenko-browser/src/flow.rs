//! Pure-Rust API Flow Discovery, Header Security Classification & Parameterized Replay Templates
//! for `zbrowser(action="flow")` (inspired by `vercel-labs/agent-browser` native `flow` &
//! `browser-act/skills` API-first Skill Forge; zero regex, zero secret persistence).

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use zenko_core::{
    HUB_SUBDIR_ARTIFACTS_FLOWS, Result, ZBROWSER_FLOW_CREDENTIAL_HEADERS,
    ZBROWSER_FLOW_DROPPED_HEADERS, ZBROWSER_FLOW_STATIC_EXTENSIONS,
    ZBROWSER_FLOW_TELEMETRY_MARKERS, ZenkoError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowHeaderClass {
    /// Carries auth/CSRF token — NEVER persisted to saved flow templates.
    Credential,
    /// Per-connection or tracing header — omitted from saved flow templates.
    Dropped,
    /// Safe functional header (`accept`, `content-type`, etc.) kept in templates.
    Kept,
}

/// Deterministic zero-regex header security classifier (zero secret leakage on disk).
pub fn classify_flow_header(name: &str) -> FlowHeaderClass {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return FlowHeaderClass::Dropped;
    }
    if ZBROWSER_FLOW_CREDENTIAL_HEADERS.contains(&lower.as_str())
        || lower.contains("token")
        || lower.contains("csrf")
        || lower.contains("secret")
        || lower.contains("auth")
    {
        return FlowHeaderClass::Credential;
    }
    if ZBROWSER_FLOW_DROPPED_HEADERS.contains(&lower.as_str()) || lower.starts_with("sec-") {
        return FlowHeaderClass::Dropped;
    }
    FlowHeaderClass::Kept
}

/// Returns `true` when a captured URL is telemetry/analytics or a static asset rather than an API.
pub fn is_telemetry_or_static_url(url: &str, mime: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return true;
    }
    if ZBROWSER_FLOW_TELEMETRY_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return true;
    }
    let path_only = lower
        .split('?')
        .next()
        .unwrap_or(&lower)
        .split('#')
        .next()
        .unwrap_or(&lower);
    if ZBROWSER_FLOW_STATIC_EXTENSIONS
        .iter()
        .any(|ext| path_only.ends_with(ext))
    {
        return true;
    }
    let mime_lo = mime.trim().to_ascii_lowercase();
    matches!(
        mime_lo.as_str(),
        m if m.starts_with("image/")
            || m.starts_with("font/")
            || m.starts_with("audio/")
            || m.starts_with("video/")
            || m.contains("javascript")
            || m.contains("text/css")
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowParamSlot {
    pub name: String,
    pub default_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredApiEndpoint {
    pub method: String,
    pub raw_url: String,
    pub url_template: String,
    pub origin: String,
    pub status: i64,
    pub mime: String,
    pub ms: f64,
    pub first_party: bool,
    pub params: Vec<FlowParamSlot>,
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedApiFlow {
    pub schema_version: u32,
    pub name: String,
    pub page_url: String,
    pub origin: String,
    pub method: String,
    pub url_template: String,
    pub headers: BTreeMap<String, String>,
    pub params: Vec<FlowParamSlot>,
    pub saved_at: String,
}

/// Extracts `scheme://host[:port]` origin from an HTTP(S) URL with zero regex.
pub fn extract_url_origin(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return String::new();
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_port.is_empty() {
        return String::new();
    }
    format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        host_port.to_ascii_lowercase()
    )
}

fn registrable_tail(origin: &str) -> String {
    let host = origin
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let parts: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        n => format!("{}.{}", parts[n - 2], parts[n - 1]),
    }
}

/// Converts query parameters on `raw_url` into a deterministic `{{param}}` URL template + defaults.
pub fn parameterize_url_query(raw_url: &str) -> (String, Vec<FlowParamSlot>) {
    let without_frag = raw_url.split('#').next().unwrap_or(raw_url).trim();
    let Some((base, query)) = without_frag.split_once('?') else {
        return (without_frag.to_string(), Vec::new());
    };
    let mut slots: Vec<FlowParamSlot> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut parts: Vec<String> = Vec::new();

    for pair in query.split('&').filter(|s| !s.is_empty()).take(24) {
        match pair.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() => {
                let key = k.trim();
                let safe_slot: String = key
                    .chars()
                    .map(|c| match c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        true => c,
                        false => '_',
                    })
                    .collect();
                if !safe_slot.is_empty() && seen.insert(safe_slot.clone()) {
                    slots.push(FlowParamSlot {
                        name: safe_slot.clone(),
                        default_value: v.to_string(),
                    });
                    parts.push(format!("{key}={{{{{safe_slot}}}}}"));
                } else {
                    parts.push(pair.to_string());
                }
            }
            _ => parts.push(pair.to_string()),
        }
    }
    let template = match parts.is_empty() {
        true => base.to_string(),
        false => format!("{base}?{}", parts.join("&")),
    };
    (template, slots)
}

/// Deterministic zero-regex template renderer substituting `{{slot}}` placeholders with percent-encoded values.
pub fn render_flow_url(
    url_template: &str,
    defaults: &[FlowParamSlot],
    overrides: &BTreeMap<String, String>,
) -> String {
    let mut resolved: BTreeMap<&str, String> = BTreeMap::new();
    for slot in defaults {
        let val = overrides
            .get(&slot.name)
            .cloned()
            .unwrap_or_else(|| slot.default_value.clone());
        resolved.insert(slot.name.as_str(), val);
    }
    let mut out = String::with_capacity(url_template.len() + 32);
    let mut rest = url_template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 2..];
        if let Some(close) = after_open.find("}}") {
            let key = after_open[..close].trim();
            if let Some(val) = overrides.get(key).or_else(|| resolved.get(key)) {
                // Only percent-encode override values; defaults from captured URLs may already be encoded.
                match overrides.contains_key(key) {
                    true => out.push_str(&percent_encode_query_val(val)),
                    false => out.push_str(val),
                }
            } else {
                out.push_str("{{");
                out.push_str(key);
                out.push_str("}}");
            }
            rest = &after_open[close + 2..];
        } else {
            out.push_str(&rest[open..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

fn percent_encode_query_val(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            true => out.push(b as char),
            false if b == b' ' => out.push_str("%20"),
            false => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Discovers and ranks candidate first-party API endpoints from `zbrowser`'s captured network entries.
pub fn discover_api_flows(
    page_url: &str,
    entries: &[Value],
    filter: &str,
) -> Vec<DiscoveredApiEndpoint> {
    let page_origin = extract_url_origin(page_url);
    let page_tail = registrable_tail(&page_origin);
    let filter_lo = filter.trim().to_ascii_lowercase();
    let mut seen_templates: HashSet<String> = HashSet::new();
    let mut out: Vec<DiscoveredApiEndpoint> = Vec::new();

    for entry in entries {
        let url = entry.get("url").and_then(Value::as_str).unwrap_or("").trim();
        let mime = entry
            .get("mime")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let method = entry
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let status = entry.get("status").and_then(Value::as_i64).unwrap_or(0);
        let ms = entry.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
        let kind = entry
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();

        if url.is_empty() || is_telemetry_or_static_url(url, mime) {
            continue;
        }
        if !filter_lo.is_empty() && !url.to_ascii_lowercase().contains(&filter_lo) {
            continue;
        }
        let origin = extract_url_origin(url);
        let first_party = !page_tail.is_empty() && registrable_tail(&origin) == page_tail;
        let mime_lo = mime.to_ascii_lowercase();
        let url_lo = url.to_ascii_lowercase();

        let is_json = mime_lo.contains("json") || url_lo.contains(".json");
        let is_api_path = url_lo.contains("/api/")
            || url_lo.contains("/v1/")
            || url_lo.contains("/v2/")
            || url_lo.contains("/graphql")
            || url_lo.contains("/search")
            || url_lo.contains("/query")
            || kind == "fetch"
            || kind == "xhr";

        if !is_json && !is_api_path {
            continue;
        }

        let (url_template, params) = parameterize_url_query(url);
        let dedupe_key = format!("{method} {url_template}");
        if !seen_templates.insert(dedupe_key) {
            continue;
        }

        let mut score = 0u32;
        if is_json {
            score += 40;
        }
        if first_party {
            score += 30;
        }
        if (200..300).contains(&status) {
            score += 20;
        }
        if !params.is_empty() {
            score += 10;
        }
        if url_lo.contains("/api/") || url_lo.contains("/graphql") {
            score += 15;
        }

        out.push(DiscoveredApiEndpoint {
            method,
            raw_url: url.to_string(),
            url_template,
            origin,
            status,
            mime: mime.to_string(),
            ms,
            first_party,
            params,
            score,
        });
    }

    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.raw_url.cmp(&b.raw_url)));
    out
}

pub fn sanitize_flow_slug(raw: &str) -> String {
    let slug: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            true => c,
            false => '-',
        })
        .collect();
    let trimmed = slug.trim_matches('-');
    match trimmed.is_empty() {
        true => "api-flow".to_string(),
        false => trimmed.chars().take(64).collect(),
    }
}

pub fn save_flow_to_hub(
    hub_dir: &Path,
    name: &str,
    page_url: &str,
    endpoint: &DiscoveredApiEndpoint,
    extra_headers: &BTreeMap<String, String>,
) -> Result<(SavedApiFlow, String)> {
    let slug = sanitize_flow_slug(name);
    let mut clean_headers = BTreeMap::new();
    clean_headers.insert("accept".into(), "application/json, text/plain, */*".into());
    for (k, v) in extra_headers {
        if classify_flow_header(k) == FlowHeaderClass::Kept {
            clean_headers.insert(k.to_ascii_lowercase(), v.clone());
        }
    }
    let flow = SavedApiFlow {
        schema_version: 1,
        name: slug.clone(),
        page_url: page_url.to_string(),
        origin: endpoint.origin.clone(),
        method: endpoint.method.clone(),
        url_template: endpoint.url_template.clone(),
        headers: clean_headers,
        params: endpoint.params.clone(),
        saved_at: Utc::now().to_rfc3339(),
    };
    let dir = hub_dir.join(HUB_SUBDIR_ARTIFACTS_FLOWS);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{slug}.json"));
    let body = serde_json::to_string_pretty(&flow)?;
    std::fs::write(&path, body)?;
    Ok((flow, format!("hub:{HUB_SUBDIR_ARTIFACTS_FLOWS}/{slug}.json")))
}

pub fn load_saved_flow(hub_dir: &Path, name: &str) -> Result<SavedApiFlow> {
    let slug = sanitize_flow_slug(name);
    let path = hub_dir
        .join(HUB_SUBDIR_ARTIFACTS_FLOWS)
        .join(format!("{slug}.json"));
    let raw = std::fs::read_to_string(&path).map_err(|_| {
        ZenkoError::NotFound(format!(
            "saved API flow `{slug}` not found in `hub:{HUB_SUBDIR_ARTIFACTS_FLOWS}/`"
        ))
    })?;
    serde_json::from_str(&raw)
        .map_err(|e| ZenkoError::Tool(format!("invalid saved API flow `{slug}`: {e}")))
}

pub fn list_saved_flows(hub_dir: &Path) -> Result<Vec<SavedApiFlow>> {
    let dir = hub_dir.join(HUB_SUBDIR_ARTIFACTS_FLOWS);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut flows = Vec::new();
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(raw) = std::fs::read_to_string(&p)
            && let Ok(flow) = serde_json::from_str::<SavedApiFlow>(&raw)
        {
            flows.push(flow);
        }
    }
    flows.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(flows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn flow_discovery_filters_telemetry_scrubs_credentials_and_parameterizes_queries() {
        assert_eq!(classify_flow_header("Authorization"), FlowHeaderClass::Credential);
        assert_eq!(classify_flow_header("X-CSRF-Token"), FlowHeaderClass::Credential);
        assert_eq!(classify_flow_header("Cookie"), FlowHeaderClass::Dropped);
        assert_eq!(classify_flow_header("traceparent"), FlowHeaderClass::Dropped);
        assert_eq!(classify_flow_header("Accept"), FlowHeaderClass::Kept);

        let entries = vec![
            json!({"kind": "fetch", "method": "POST", "url": "https://www.google-analytics.com/g/collect?v=2", "status": 204, "mime": "text/plain", "ms": 12}),
            json!({"kind": "script", "method": "GET", "url": "https://shop.example.com/static/app.js", "status": 200, "mime": "application/javascript", "ms": 20}),
            json!({"kind": "fetch", "method": "GET", "url": "https://api.example.com/v1/products?q=espresso&page=2", "status": 200, "mime": "application/json", "ms": 48}),
        ];
        let found = discover_api_flows("https://shop.example.com/search", &entries, "");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].url_template, "https://api.example.com/v1/products?q={{q}}&page={{page}}");
        assert!(found[0].first_party);
        assert_eq!(found[0].params.len(), 2);

        let mut overrides = BTreeMap::new();
        overrides.insert("q".into(), "cold brew".into());
        let rendered = render_flow_url(&found[0].url_template, &found[0].params, &overrides);
        assert_eq!(rendered, "https://api.example.com/v1/products?q=cold%20brew&page=2");

        // Save/load roundtrip strictly strips credential headers.
        let hub = std::env::temp_dir().join(format!("zenko_flow_test_{}", zenko_core::new_id()));
        let mut hdrs = BTreeMap::new();
        hdrs.insert("Authorization".into(), "Bearer secret-123".into());
        hdrs.insert("X-Requested-With".into(), "XMLHttpRequest".into());
        let (saved, hub_path) =
            save_flow_to_hub(&hub, "Shop Search", "https://shop.example.com", &found[0], &hdrs)
                .expect("save flow");
        assert_eq!(hub_path, "hub:artifacts/flows/shop-search.json");
        assert!(!saved.headers.contains_key("authorization"));
        assert_eq!(
            saved.headers.get("x-requested-with").map(String::as_str),
            Some("XMLHttpRequest")
        );
        let reloaded = load_saved_flow(&hub, "shop-search").expect("load flow");
        assert_eq!(reloaded.url_template, saved.url_template);
        assert_eq!(list_saved_flows(&hub).expect("list").len(), 1);
        let _ = std::fs::remove_dir_all(&hub);
    }
}
