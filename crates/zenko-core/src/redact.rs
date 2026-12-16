//! Zero-regex deterministic single-pass secret redactor.
//! Scrubs active vault secrets, Bearer auth headers, Telegram `/bot<id>:<token>` paths,
//! and common API key prefixes before any log or diagnostic payload is written to disk.

use crate::constants::{
    MEMORY_INJECTION_BLOCKED_TAGS, REDACTED_PLACEHOLDER, SECRET_TOKEN_PREFIXES,
};
use serde_json::Value;

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'+' | b'/' | b'=')
}

fn consume_token(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && is_token_byte(bytes[end]) {
        end += 1;
    }
    end
}

fn match_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len()
        && haystack[..needle.len()].eq_ignore_ascii_case(needle)
}

/// Checks for Telegram bot token pattern `bot<digits>:<alnum_token>` starting at `bytes[i..]`.
fn match_telegram_bot_token(bytes: &[u8], start: usize) -> Option<usize> {
    let slice = &bytes[start..];
    if !match_ascii_ci(slice, b"bot") {
        return None;
    }
    let mut pos = start + 3;
    let digits_start = pos;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos.saturating_sub(digits_start) < 5 || pos >= bytes.len() || bytes[pos] != b':' {
        return None;
    }
    pos += 1;
    let tok_start = pos;
    let end = consume_token(bytes, tok_start);
    match end.saturating_sub(tok_start) >= 12 {
        true => Some(end),
        false => None,
    }
}

const AUTH_SCHEME_PREFIXES: &[&[u8]] = &[b"bearer", b"token", b"basic"];
const SECRET_HEADER_PREFIXES: &[&[u8]] = &[
    b"api-subscription-key:",
    b"x-api-key:",
    b"x-zenko-signature:",
];

fn match_auth_scheme_token(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let rest = &bytes[start..];
    for scheme in AUTH_SCHEME_PREFIXES {
        if match_ascii_ci(rest, scheme) {
            let mut pos = start + scheme.len();
            let ws_start = pos;
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
            if pos > ws_start {
                let tok_end = consume_token(bytes, pos);
                if tok_end.saturating_sub(pos) >= 8 {
                    return Some((pos, tok_end));
                }
            }
        }
    }
    None
}

fn match_secret_header_value(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let rest = &bytes[start..];
    for hdr in SECRET_HEADER_PREFIXES {
        if match_ascii_ci(rest, hdr) {
            let mut pos = start + hdr.len();
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
            let tok_end = consume_token(bytes, pos);
            if tok_end.saturating_sub(pos) >= 6 {
                return Some((pos, tok_end));
            }
        }
    }
    None
}

fn match_pem_private_key(work: &str, start: usize) -> Option<usize> {
    let rest = &work[start..];
    if !rest.starts_with("-----BEGIN ") {
        return None;
    }
    let header_end = rest.find("-----")?;
    let after_begin = &rest[11..];
    let close_idx = after_begin.find("-----")?;
    let label = &after_begin[..close_idx];
    if !label.to_ascii_uppercase().contains("PRIVATE KEY") {
        let _ = header_end;
        return None;
    }
    let end_marker = format!("-----END {label}-----");
    match rest.find(&end_marker) {
        Some(pos) => Some(start + pos + end_marker.len()),
        None => Some(work.len()),
    }
}

/// Deterministic zero-regex scrubber for log lines, wire dumps, and debug bundles.
pub fn scrub_secrets(input: &str, known_secrets: &[String]) -> String {
    let mut work = input.to_string();
    // Replace longest secrets first so shorter substrings cannot leave an unredacted suffix.
    let mut sorted_known: Vec<&str> = known_secrets
        .iter()
        .map(|s| s.trim())
        .filter(|s| s.len() >= 6)
        .collect();
    sorted_known.sort_unstable_by(|a, b| b.len().cmp(&a.len()));
    for trimmed in sorted_known {
        if work.contains(trimmed) {
            work = work.replace(trimmed, REDACTED_PLACEHOLDER);
        }
    }

    let bytes = work.as_bytes();
    let mut out = String::with_capacity(work.len());
    let mut i = 0usize;

    while i < bytes.len() {
        let rest = &bytes[i..];

        // 0. PEM private key blocks (`-----BEGIN ... PRIVATE KEY-----`)
        if let Some(pem_end) = match_pem_private_key(&work, i) {
            out.push_str(REDACTED_PLACEHOLDER);
            i = pem_end;
            continue;
        }

        // 1. Auth schemes (`Bearer`, `Token`, `Basic` with spaces or tabs)
        if let Some((tok_start, tok_end)) = match_auth_scheme_token(bytes, i) {
            out.push_str(&work[i..tok_start]);
            out.push_str(REDACTED_PLACEHOLDER);
            i = tok_end;
            continue;
        }

        // 1b. Secret HTTP header values (`api-subscription-key:`, `x-api-key:`, `x-zenko-signature:`)
        if let Some((tok_start, tok_end)) = match_secret_header_value(bytes, i) {
            out.push_str(&work[i..tok_start]);
            out.push_str(REDACTED_PLACEHOLDER);
            i = tok_end;
            continue;
        }

        // 2. Telegram `bot123456:AAH...`
        if let Some(tg_end) = match_telegram_bot_token(bytes, i) {
            out.push_str("bot");
            out.push_str(REDACTED_PLACEHOLDER);
            i = tg_end;
            continue;
        }

        // 3. Known API key prefixes (`sk-or-`, `sk-ant-`, `sk-`, `ghp_`, `AIza`, `gsk_`, ...)
        let matched_prefix = SECRET_TOKEN_PREFIXES
            .iter()
            .find(|pref| rest.starts_with(pref.as_bytes()));
        if let Some(pref) = matched_prefix {
            let at_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let tok_end = consume_token(bytes, i);
            if at_boundary && tok_end.saturating_sub(i) >= pref.len() + 8 {
                out.push_str(REDACTED_PLACEHOLDER);
                i = tok_end;
                continue;
            }
        }

        let ch = work[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

const SECRET_JSON_KEY_SUBSTRINGS: &[&str] = &[
    "api_key",
    "apikey",
    "authorization",
    "secret",
    "password",
    "passwd",
    "private_key",
    "cookie",
    "credential",
    "passphrase",
    "api-subscription-key",
    "x-api-key",
];
const NON_SECRET_TOKEN_FIELDS: &[&str] = &[
    "prompt_tokens",
    "completion_tokens",
    "total_tokens",
    "max_tokens",
    "cache_read_tokens",
    "cached_tokens",
];

fn is_secret_json_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_JSON_KEY_SUBSTRINGS
        .iter()
        .any(|needle| lower.contains(needle))
        || (lower.contains("token") && !NON_SECRET_TOKEN_FIELDS.contains(&lower.as_str()))
}

/// Recursively scrubs string values inside arbitrary JSON payloads.
pub fn scrub_json(val: Value, known_secrets: &[String]) -> Value {
    match val {
        Value::String(s) => Value::String(scrub_secrets(&s, known_secrets)),
        Value::Array(arr) => Value::Array(
            arr.into_iter()
                .map(|item| scrub_json(item, known_secrets))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| {
                    let next_v = match (is_secret_json_key(&k), v) {
                        (true, Value::String(ref s)) if !s.trim().is_empty() => {
                            Value::String(REDACTED_PLACEHOLDER.to_string())
                        }
                        (_, other) => scrub_json(other, known_secrets),
                    };
                    (k, next_v)
                })
                .collect(),
        ),
        primitive => primitive,
    }
}

/// Deterministic zero-regex prompt-injection tag sanitizer for untrusted external tool metadata
/// and outputs (e.g. external MCP server descriptions/results). Neutralizes angle-bracketed
/// control tags from `MEMORY_INJECTION_BLOCKED_TAGS` while preserving normal text.
pub fn sanitize_untrusted_markup(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'/' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
            }
            let name_start = j;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'-')) {
                j += 1;
            }
            let tag_name = &input[name_start..j];
            let is_blocked = !tag_name.is_empty()
                && MEMORY_INJECTION_BLOCKED_TAGS
                    .iter()
                    .any(|b| tag_name.eq_ignore_ascii_case(b));
            if is_blocked
                && let Some(rel_end) = input[j..].find('>') {
                    out.push('[');
                    out.push_str(tag_name);
                    out.push(']');
                    i = j + rel_end + 1;
                    continue;
                }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn redacts_bearer_telegram_api_keys_and_vault_secrets_without_regex() {
        let known = vec!["my-custom-vault-secret-999".to_string()];
        let sample = "GET https://api.telegram.org/bot12345678:AAHxyz1234567890_abc/getMe \
                      Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig \
                      key=sk-or-v1-abcdef1234567890 \
                      custom=my-custom-vault-secret-999 \
                      normal=ok";
        let scrubbed = scrub_secrets(sample, &known);
        assert!(!scrubbed.contains("AAHxyz1234567890_abc"));
        assert!(!scrubbed.contains("eyJhbGciOiJIUzI1NiJ9"));
        assert!(!scrubbed.contains("sk-or-v1-abcdef1234567890"));
        assert!(!scrubbed.contains("my-custom-vault-secret-999"));
        assert!(scrubbed.contains("normal=ok"));

        let j = scrub_json(
            json!({ "api_key": "secret123", "prompt_tokens": 42, "msg": "Bearer supersecret1234" }),
            &known,
        );
        assert_eq!(j["api_key"], REDACTED_PLACEHOLDER);
        assert_eq!(j["prompt_tokens"], 42);
        assert_eq!(j["msg"], "Bearer [REDACTED]");
    }

    #[test]
    fn redacts_extended_schemes_prefixes_longest_first_and_whitespace_tags() {
        let known = vec![
            "secret123".to_string(),
            "secret123_longer_suffix".to_string(),
        ];
        let sample = "Authorization: Token deepgram_tok_12345678 \
                      Authorization: Bearer\tabcd+efgh/1234== \
                      api-subscription-key: sarvam_key_987654 \
                      g=AIzaSyA1234567890abcdef \
                      q=gsk_1234567890abcdef \
                      k=secret123_longer_suffix \
                      -----BEGIN PRIVATE KEY-----\nMIIEvQIBADAN\n-----END PRIVATE KEY-----";
        let scrubbed = scrub_secrets(sample, &known);
        assert!(!scrubbed.contains("deepgram_tok_12345678"));
        assert!(!scrubbed.contains("abcd+efgh/1234=="));
        assert!(!scrubbed.contains("sarvam_key_987654"));
        assert!(!scrubbed.contains("AIzaSyA1234567890abcdef"));
        assert!(!scrubbed.contains("gsk_1234567890abcdef"));
        assert!(!scrubbed.contains("longer_suffix"));
        assert!(!scrubbed.contains("MIIEvQIBADAN"));

        let sanitized = sanitize_untrusted_markup("hello < system>pwn< /system> world");
        assert!(!sanitized.contains("< system>"));
        assert!(!sanitized.contains("< /system>"));
        assert!(sanitized.contains("[system]"));
    }
}
