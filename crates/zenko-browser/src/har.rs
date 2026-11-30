//! Pure-Rust HAR 1.2 network trace builder for `zbrowser(action="network", export_name=...)`.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use zenko_core::APP_NAME;

/// Converts `zbrowser` network ring-buffer entries into a valid W3C/HTTP Archive (HAR 1.2) JSON document.
pub fn build_har_1_2(page_url: &str, page_title: &str, entries: &[Value]) -> Value {
    let now_iso = Utc::now().to_rfc3339();
    let har_entries: Vec<Value> = entries
        .iter()
        .map(|entry| {
            let method = entry
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET")
                .to_ascii_uppercase();
            let url = entry
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let status = entry.get("status").and_then(Value::as_i64).unwrap_or(0);
            let duration_ms = entry.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
            let mime = entry
                .get("mime")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream");
            let body_size = entry.get("size").and_then(Value::as_i64).unwrap_or(-1);
            let started = entry
                .get("ts")
                .and_then(Value::as_i64)
                .and_then(DateTime::<Utc>::from_timestamp_millis)
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| now_iso.clone());
            let kind = entry.get("kind").and_then(Value::as_str).unwrap_or("fetch");

            json!({
                "pageref": "page_1",
                "startedDateTime": started,
                "time": duration_ms,
                "request": {
                    "method": method,
                    "url": url,
                    "httpVersion": "HTTP/1.1",
                    "cookies": [],
                    "headers": [],
                    "queryString": parse_query_pairs(url),
                    "headersSize": -1,
                    "bodySize": -1
                },
                "response": {
                    "status": status,
                    "statusText": status_text(status),
                    "httpVersion": "HTTP/1.1",
                    "cookies": [],
                    "headers": [],
                    "content": {
                        "size": body_size.max(0),
                        "mimeType": mime
                    },
                    "redirectURL": "",
                    "headersSize": -1,
                    "bodySize": body_size
                },
                "cache": {},
                "timings": {
                    "send": 0,
                    "wait": duration_ms,
                    "receive": 0
                },
                "_resourceType": kind
            })
        })
        .collect();

    json!({
        "log": {
            "version": "1.2",
            "creator": {
                "name": APP_NAME,
                "version": env!("CARGO_PKG_VERSION")
            },
            "pages": [
                {
                    "startedDateTime": now_iso,
                    "id": "page_1",
                    "title": match page_title.is_empty() {
                        true => page_url,
                        false => page_title,
                    },
                    "pageTimings": {
                        "onContentLoad": -1,
                        "onLoad": -1
                    }
                }
            ],
            "entries": har_entries
        }
    })
}

fn parse_query_pairs(url: &str) -> Vec<Value> {
    let Some((_, q)) = url.split_once('?') else {
        return Vec::new();
    };
    let clean = q.split('#').next().unwrap_or(q);
    clean
        .split('&')
        .filter(|s| !s.is_empty())
        .take(32)
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => json!({"name": k, "value": v}),
            None => json!({"name": pair, "value": ""}),
        })
        .collect()
}

fn status_text(code: i64) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_har_1_2_structure_with_query_params() {
        let entries = vec![json!({
            "kind": "fetch",
            "method": "GET",
            "url": "https://api.example.com/v1/items?page=2&limit=20",
            "status": 200,
            "ms": 42,
            "mime": "application/json",
            "size": 1024,
            "ts": 1_700_000_000_000i64
        })];
        let har = build_har_1_2("https://example.com", "Example App", &entries);
        assert_eq!(har["log"]["version"], "1.2");
        assert_eq!(har["log"]["entries"].as_array().map(Vec::len), Some(1));
        assert_eq!(har["log"]["entries"][0]["response"]["statusText"], "OK");
        assert_eq!(har["log"]["entries"][0]["request"]["queryString"][0]["name"], "page");
        assert_eq!(har["log"]["entries"][0]["request"]["queryString"][1]["value"], "20");
    }
}
