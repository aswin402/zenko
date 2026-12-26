//! Deterministic canonical JSON serialization and SHA-256 argument commitment
//! for cryptographic single-use HITL approvals and read-only cache keying.

use crate::constants::{TOOL_APPROVAL_HASH_DOMAIN_SEP, TOOL_APPROVAL_MAC_DOMAIN_SEP};
use crate::security::hmac_sha256_bytes;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use subtle::ConstantTimeEq;

/// Serializes any JSON value into a deterministic, whitespace-free canonical string
/// with all object keys recursively sorted in lexicographical UTF-8 order.
///
/// Guarantees `{"b": 2, "a": 1}` and `{"a":1,"b":2}` produce identical bytes.
pub fn canonicalize_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical_json(value, &mut out);
    out
}

fn write_canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => {
            if let Ok(encoded) = serde_json::to_string(s) {
                out.push_str(&encoded);
            } else {
                out.push('"');
                out.push('"');
            }
        }
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let sorted: BTreeMap<&str, &Value> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            out.push('{');
            for (idx, (k, v)) in sorted.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if let Ok(encoded_key) = serde_json::to_string(k) {
                    out.push_str(&encoded_key);
                } else {
                    out.push('"');
                    out.push('"');
                }
                out.push(':');
                write_canonical_json(v, out);
            }
            out.push('}');
        }
    }
}

/// Computes `sha256("{tool_name}|{canonical_args_json}")` as lowercase hex.
pub fn compute_tool_args_hash(tool_name: &str, arguments: &Value) -> String {
    compute_tool_args_hash_with_payload(tool_name, arguments, None)
}

/// Computes `sha256("{tool_name}|{canonical_args_json}[|{extra_payload}]")` as lowercase hex.
///
/// Used when an action's execution depends on an external on-disk payload (such as
/// `script_block(run)`), pinning both arguments AND script body against TOCTOU edits.
pub fn compute_tool_args_hash_with_payload(
    tool_name: &str,
    arguments: &Value,
    extra_payload: Option<&str>,
) -> String {
    let canonical = canonicalize_json(arguments);
    let mut hasher = Sha256::new();
    hasher.update(tool_name.as_bytes());
    hasher.update(TOOL_APPROVAL_HASH_DOMAIN_SEP.as_bytes());
    hasher.update(canonical.as_bytes());
    if let Some(payload) = extra_payload {
        hasher.update(TOOL_APPROVAL_HASH_DOMAIN_SEP.as_bytes());
        hasher.update(payload.as_bytes());
    }
    hex::encode(hasher.finalize())
}

/// Constant-time comparison for two SHA-256 hex digests.
pub fn verify_tool_args_hash(expected: &str, live: &str) -> bool {
    if expected.is_empty() || expected.len() != live.len() {
        return false;
    }
    bool::from(expected.as_bytes().ct_eq(live.as_bytes()))
}

/// Computes a vault-keyed RFC 2104 HMAC-SHA256 capability MAC binding an approval ticket to
/// `(approval_id, session_id, tool_name, args_hash)` so tickets cannot be forged or replayed
/// across sessions even against a modified local DB row.
pub fn compute_approval_ticket_mac(
    signing_key: &[u8],
    approval_id: &str,
    session_id: &str,
    tool_name: &str,
    args_hash: &str,
) -> String {
    let msg = format!(
        "{TOOL_APPROVAL_MAC_DOMAIN_SEP}|{approval_id}|{session_id}|{tool_name}|{args_hash}"
    );
    hex::encode(hmac_sha256_bytes(signing_key, msg.as_bytes()))
}

/// Constant-time verification of a vault-keyed HITL approval capability MAC.
pub fn verify_approval_ticket_mac(
    signing_key: &[u8],
    approval_id: &str,
    session_id: &str,
    tool_name: &str,
    args_hash: &str,
    expected_mac_hex: &str,
) -> bool {
    let live = compute_approval_ticket_mac(signing_key, approval_id, session_id, tool_name, args_hash);
    verify_tool_args_hash(expected_mac_hex, &live)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonicalize_json_sorts_nested_keys_deterministically() {
        let a = json!({ "z": 1, "a": { "d": true, "b": [3, 2, {"y": "hi", "x": null}] } });
        let b = json!({ "a": { "b": [3, 2, {"x": null, "y": "hi"}], "d": true }, "z": 1 });
        assert_eq!(canonicalize_json(&a), canonicalize_json(&b));
        assert_eq!(
            compute_tool_args_hash("shell_exec", &a),
            compute_tool_args_hash("shell_exec", &b)
        );
    }

    #[test]
    fn hash_binds_tool_name_arguments_and_optional_payload() {
        let args_a = json!({ "command": "echo safe" });
        let args_b = json!({ "command": "rm -rf /tmp/evil" });
        let h1 = compute_tool_args_hash("shell_exec", &args_a);
        let h2 = compute_tool_args_hash("shell_exec", &args_b);
        let h3 = compute_tool_args_hash("other_tool", &args_a);
        let h4 = compute_tool_args_hash_with_payload("script_block", &args_a, Some("echo v1"));
        let h5 = compute_tool_args_hash_with_payload("script_block", &args_a, Some("echo v2"));

        assert_eq!(h1.len(), 64);
        assert!(verify_tool_args_hash(&h1, &h1));
        assert!(!verify_tool_args_hash(&h1, &h2));
        assert!(!verify_tool_args_hash(&h1, &h3));
        assert!(!verify_tool_args_hash(&h4, &h5));
        assert!(!verify_tool_args_hash("", ""));

        let key = b"local-vault-signing-secret";
        let mac = compute_approval_ticket_mac(key, "apr_1", "sess_a", "shell_exec", &h1);
        assert!(verify_approval_ticket_mac(key, "apr_1", "sess_a", "shell_exec", &h1, &mac));
        assert!(!verify_approval_ticket_mac(key, "apr_1", "sess_b", "shell_exec", &h1, &mac));
        assert!(!verify_approval_ticket_mac(key, "apr_1", "sess_a", "shell_exec", &h2, &mac));
    }
}
