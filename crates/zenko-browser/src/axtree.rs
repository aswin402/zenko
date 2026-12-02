//! Pure-Rust, zero-regex CDP Accessibility Tree (AXTree) compressor and structural snapshot differ.
//! Inspired by `flashbrowse` (AXTree-first 3x-23x token compression) and `agent-browser` (`diff`).

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use zenko_core::{
    ZBROWSER_AXTREE_INTERACTIVE_ROLES, ZBROWSER_AXTREE_MAX_DEPTH, ZBROWSER_AXTREE_MAX_NODES,
    ZBROWSER_AXTREE_NOISE_ROLES,
};

/// Fast deterministic 64-bit FNV-1a fingerprint for quiet-window tree stability checks.
pub fn fingerprint_text(raw: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in raw.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Case-insensitive wildcard matcher supporting `*` and `?` with zero regex (two-pointer DP).
pub fn wildcard_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<u8> = pattern.bytes().map(|b| b.to_ascii_lowercase()).collect();
    let t: Vec<u8> = text.bytes().map(|b| b.to_ascii_lowercase()).collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None::<usize>, 0usize);
    while ti < t.len() {
        match (p.get(pi).copied(), star_pi) {
            (Some(b'?'), _) => {
                pi += 1;
                ti += 1;
            }
            (Some(pb), _) if pb == t[ti] => {
                pi += 1;
                ti += 1;
            }
            (Some(b'*'), _) => {
                star_pi = Some(pi);
                pi += 1;
                star_ti = ti;
            }
            (_, Some(sp)) => {
                pi = sp + 1;
                star_ti += 1;
                ti = star_ti;
            }
            _ => return false,
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

/// Compresses a raw CDP `Accessibility.getFullAXTree` node array into a token-lean semantic tree.
pub fn compress_ax_tree(
    nodes: &[Value],
    url: &str,
    title: &str,
    query: &str,
    role_filter: &str,
    max_chars: usize,
) -> Value {
    compress_ax_tree_with_limit(nodes, url, title, query, role_filter, max_chars, None)
}

/// Compresses a raw CDP AXTree with an optional explicit node display cap (`limit`).
pub fn compress_ax_tree_with_limit(
    nodes: &[Value],
    url: &str,
    title: &str,
    query: &str,
    role_filter: &str,
    max_chars: usize,
    limit: Option<usize>,
) -> Value {
    let line_cap = limit
        .filter(|&n| n > 0)
        .map(|n| n.clamp(1, ZBROWSER_AXTREE_MAX_NODES))
        .unwrap_or(ZBROWSER_AXTREE_MAX_NODES);
    let mut by_id: HashMap<&str, &Value> = HashMap::with_capacity(nodes.len());
    let mut child_ids: HashSet<&str> = HashSet::new();
    for node in nodes {
        if let Some(id) = node.get("nodeId").and_then(Value::as_str) {
            // Chromium can emit duplicate `nodeId`s for `InlineTextBox` layout noise;
            // never overwrite an existing semantic node with an ignored/noise duplicate.
            let role = ax_str(node, "role");
            let ignored = node
                .get("ignored")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let is_layout_noise = ignored || ZBROWSER_AXTREE_NOISE_ROLES.contains(&role.as_str());
            if !by_id.contains_key(id) || !is_layout_noise {
                by_id.insert(id, node);
            }
        }
        if let Some(kids) = node.get("childIds").and_then(Value::as_array) {
            for k in kids.iter().filter_map(Value::as_str) {
                child_ids.insert(k);
            }
        }
    }

    let root_id = nodes
        .iter()
        .filter_map(|n| n.get("nodeId").and_then(Value::as_str))
        .find(|id| !child_ids.contains(id))
        .or_else(|| nodes.first().and_then(|n| n.get("nodeId").and_then(Value::as_str)));

    let query_lc = query.trim().to_ascii_lowercase();
    let role_lc = role_filter.trim().to_ascii_lowercase();
    let mut lines: Vec<String> = Vec::new();
    let mut total_kept = 0usize;
    let mut visited: HashSet<&str> = HashSet::new();
    let mut ax_backend_ids: serde_json::Map<String, Value> = serde_json::Map::new();

    if let Some(rid) = root_id {
        let mut stack: Vec<(&str, usize, String)> = vec![(rid, 0, String::new())];
        while let Some((nid, depth, parent_name)) = stack.pop() {
            if total_kept >= ZBROWSER_AXTREE_MAX_NODES
                || depth > ZBROWSER_AXTREE_MAX_DEPTH
                || !visited.insert(nid)
            {
                continue;
            }
            let Some(node) = by_id.get(nid).copied() else {
                continue;
            };
            let ignored = node
                .get("ignored")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let role = ax_str(node, "role");
            let name = compact_inline(&ax_str(node, "name"), 140);
            let val = compact_inline(&ax_str(node, "value"), 80);

            let is_noise =
                ignored || role.is_empty() || ZBROWSER_AXTREE_NOISE_ROLES.contains(&role.as_str());
            // Retain every distinct visible text value at least once; only drop child `StaticText`
            // when the parent accessible name already carries the exact text.
            let is_dup_text =
                role == "StaticText" && !name.is_empty() && parent_name.contains(name.as_str());
            let next_depth = match is_noise {
                true => depth,
                false => depth + 1,
            };
            let next_parent_name = match !name.is_empty() && !is_noise {
                true => name.clone(),
                false => parent_name.clone(),
            };

            if !is_noise && !is_dup_text && (!name.is_empty() || !val.is_empty() || is_interactive_role(&role))
            {
                let mut flags: Vec<String> = Vec::new();
                if let Some(props) = node.get("properties").and_then(Value::as_array) {
                    for prop in props {
                        let pname = prop.get("name").and_then(Value::as_str).unwrap_or("");
                        let pval = prop.get("value").and_then(|v| v.get("value"));
                        match pname {
                            "disabled" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(disabled)".into());
                            }
                            "checked" if pval == Some(&Value::String("true".into())) || pval == Some(&Value::Bool(true)) => {
                                flags.push("(checked)".into());
                            }
                            "expanded" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(expanded)".into());
                            }
                            "selected" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(selected)".into());
                            }
                            "required" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(required)".into());
                            }
                            "readonly" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(readonly)".into());
                            }
                            "focused" if pval == Some(&Value::Bool(true)) => {
                                flags.push("(focused)".into());
                            }
                            "invalid" if pval == Some(&Value::String("true".into())) || pval == Some(&Value::Bool(true)) => {
                                flags.push("(invalid)".into());
                            }
                            "level" => {
                                if let Some(lvl) = pval.and_then(Value::as_u64) {
                                    flags.push(format!("h{lvl}"));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let ax_ref = format!("ax{}", total_kept + 1);
                if let Some(bid) = node.get("backendDOMNodeId").and_then(Value::as_i64) {
                    ax_backend_ids.insert(ax_ref.clone(), json!(bid));
                }
                let indent = "  ".repeat(depth.min(6));
                let mut parts = vec![format!("{indent}[{ax_ref}] {role}")];
                if !name.is_empty() {
                    parts.push(format!("\"{name}\""));
                }
                if !val.is_empty() && val != name {
                    parts.push(format!("val=\"{val}\""));
                }
                for f in flags {
                    parts.push(f);
                }
                let line = parts.join(" ");
                total_kept += 1;

                let role_ok = role_lc.is_empty() || role.to_ascii_lowercase().contains(&role_lc);
                let query_ok =
                    query_lc.is_empty() || line.to_ascii_lowercase().contains(&query_lc);
                if role_ok && query_ok && lines.len() < line_cap {
                    lines.push(line);
                }
            }

            if let Some(kids) = node.get("childIds").and_then(Value::as_array) {
                for k in kids.iter().rev().filter_map(Value::as_str) {
                    stack.push((k, next_depth, next_parent_name.clone()));
                }
            }
        }
    }

    let header = format!(
        "URL: {url}\nTitle: {}\nAXTree: {} raw -> {} compressed ({} shown)\n",
        compact_inline(title, 120),
        nodes.len(),
        total_kept,
        lines.len()
    );
    let mut text = format!("{header}\n{}", lines.join("\n"));
    if text.len() > max_chars {
        let cut = text.floor_char_boundary(max_chars.saturating_sub(24));
        text.truncate(cut);
        text.push_str("\n…[truncated at max_chars]");
    }
    let fp = fingerprint_text(&text);
    json!({
        "url": url,
        "title": title,
        "mode": "axtree",
        "raw_nodes": nodes.len(),
        "total": total_kept,
        "shown": lines.len(),
        "fingerprint": format!("{fp:016x}"),
        "ax_backend_ids": Value::Object(ax_backend_ids),
        "text": text,
    })
}

/// Computes a deterministic structural diff between a saved baseline snapshot and current snapshot.
pub fn diff_snapshots(
    baseline_name: &str,
    baseline_text: &str,
    current_text: &str,
    max_chars: usize,
) -> Value {
    let before_lines: Vec<&str> = extract_body_lines(baseline_text);
    let after_lines: Vec<&str> = extract_body_lines(current_text);
    let before_set: HashSet<&str> = before_lines.iter().copied().collect();
    let after_set: HashSet<&str> = after_lines.iter().copied().collect();

    let added: Vec<String> = after_lines
        .iter()
        .filter(|l| !before_set.contains(**l))
        .take(60)
        .map(|l| format!("+ {l}"))
        .collect();
    let removed: Vec<String> = before_lines
        .iter()
        .filter(|l| !after_set.contains(**l))
        .take(60)
        .map(|l| format!("- {l}"))
        .collect();

    let mut sections: Vec<String> = Vec::new();
    if !added.is_empty() {
        sections.push(format!("Added ({}):\n{}", added.len(), added.join("\n")));
    }
    if !removed.is_empty() {
        sections.push(format!("Removed ({}):\n{}", removed.len(), removed.join("\n")));
    }
    let body = match sections.is_empty() {
        true => "(identical — zero structural differences vs baseline)".to_string(),
        false => sections.join("\n\n"),
    };
    let mut text = format!(
        "Snapshot Diff vs baseline `{baseline_name}` (+{} / -{}):\n\n{body}",
        added.len(),
        removed.len()
    );
    if text.len() > max_chars {
        let cut = text.floor_char_boundary(max_chars.saturating_sub(24));
        text.truncate(cut);
        text.push_str("\n…[truncated at max_chars]");
    }
    json!({
        "ok": true,
        "baseline": baseline_name,
        "changed": !added.is_empty() || !removed.is_empty(),
        "added_count": added.len(),
        "removed_count": removed.len(),
        "text": text,
    })
}

fn extract_body_lines(snapshot: &str) -> Vec<&str> {
    snapshot
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("URL:")
                && !l.starts_with("Title:")
                && !l.starts_with("Elements:")
                && !l.starts_with("AXTree:")
        })
        .collect()
}

fn ax_str(node: &Value, field: &str) -> String {
    node.get(field)
        .and_then(|f| f.get("value"))
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default()
}

fn is_interactive_role(role: &str) -> bool {
    let lower = role.to_ascii_lowercase();
    ZBROWSER_AXTREE_INTERACTIVE_ROLES.contains(&lower.as_str())
}

fn compact_inline(raw: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_ws && !out.is_empty() {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
        if out.len() >= max_len {
            break;
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compress_ax_tree_prunes_ignored_and_deduplicates_child_static_text() {
        let nodes = vec![
            json!({"nodeId": "1", "role": {"value": "RootWebArea"}, "name": {"value": "Demo"}, "childIds": ["2", "3", "5", "6"]}),
            json!({"nodeId": "2", "ignored": true, "role": {"value": "generic"}, "childIds": []}),
            json!({"nodeId": "3", "role": {"value": "button"}, "name": {"value": "Submit Order"}, "childIds": ["4"]}),
            json!({"nodeId": "3", "ignored": true, "role": {"value": "InlineTextBox"}, "name": {"value": "dup noise"}, "childIds": []}),
            json!({"nodeId": "4", "role": {"value": "StaticText"}, "name": {"value": "Submit Order"}, "childIds": []}),
            json!({"nodeId": "5", "role": {"value": "checkbox"}, "name": {"value": "Accept"}, "properties": [{"name": "checked", "value": {"value": "true"}}], "childIds": []}),
            json!({"nodeId": "6", "role": {"value": "textbox"}, "name": {"value": "Email"}, "properties": [{"name": "required", "value": {"value": true}}, {"name": "invalid", "value": {"value": "true"}}], "childIds": []}),
        ];
        let res = compress_ax_tree(&nodes, "https://example.com", "Demo", "", "", 4000);
        let text = res["text"].as_str().unwrap_or("");
        assert!(text.contains("button \"Submit Order\""));
        assert!(!text.contains("StaticText \"Submit Order\""));
        assert!(text.contains("checkbox \"Accept\" (checked)"));
        assert!(text.contains("textbox \"Email\" (required) (invalid)"));
        assert_eq!(res["raw_nodes"], 7);

        let limited = compress_ax_tree_with_limit(&nodes, "https://example.com", "Demo", "", "", 4000, Some(2));
        assert_eq!(limited["shown"], 2);
    }

    #[test]
    fn wildcard_and_diff_snapshots_work_deterministically_without_regex() {
        assert!(wildcard_match_ci("*/api/v1/users*", "https://app.example.com/api/v1/users?id=7"));
        assert!(!wildcard_match_ci("*/api/v2/*", "https://app.example.com/api/v1/users"));

        let d = diff_snapshots(
            "before",
            "URL: https://a\n\n[0] button \"Save\"\n[1] link \"Old\"",
            "URL: https://a\n\n[0] button \"Save\"\n[1] link \"New\"",
            2000,
        );
        assert_eq!(d["changed"], true);
        assert_eq!(d["added_count"], 1);
        assert_eq!(d["removed_count"], 1);
        assert!(d["text"].as_str().unwrap_or("").contains("+ [1] link \"New\""));
        assert!(d["text"].as_str().unwrap_or("").contains("- [1] link \"Old\""));
    }
}
