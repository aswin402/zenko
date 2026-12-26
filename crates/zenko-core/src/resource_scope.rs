//! Monotonic argument-level resource capability lattice (`ResourceScope`) inspired by
//! `tool-lattice`'s `MiniScope` (zero regex, zero external crates).
//!
//! Enforces two resource boundaries across parent→child subagent delegation:
//! 1. `allowed_paths`: workspace-relative normalized directory/file prefixes.
//! 2. `allowed_domains`: lowercase DNS host/domain suffixes (exact host or subdomain).
//!
//! Semilattice invariants:
//! - Empty `Vec` = unconstrained (inherits parent's workspace jail / SSRF rules).
//! - `["none:none"]` (`TOOL_SCOPE_BOTTOM_SENTINEL`) = explicit bottom (`⊥`), denying ALL
//!   path or URL arguments. Disjoint parent/child intersections ALWAYS clamp to `none:none`
//!   and NEVER silently widen to an empty-set wildcard.

use crate::constants::{
    ARTIFACT_PATH_PREFIX, CODEX_PATCH_ADD_FILE, CODEX_PATCH_MOVE_TO, CODEX_PATCH_UPDATE_FILE,
    HUB_PATH_PREFIX, PATCH_TARGET_LINE_PREFIXES, TOOL_APPLY_PATCH, TOOL_CODE_SEARCH,
    TOOL_GLOB_FIND, TOOL_LIST_DIR, TOOL_RESOURCE_PATH_ARG_KEYS, TOOL_RESOURCE_URL_ARG_KEYS,
    TOOL_SCOPE_BOTTOM_SENTINEL, TOOL_SCRIPT_BLOCK, TOOL_SHELL_EXEC,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceScope {
    /// Allowed workspace-relative path prefixes (empty = unrestricted; `["none:none"]` = deny all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_paths: Vec<String>,
    /// Allowed lowercase host/domain suffixes (empty = unrestricted; `["none:none"]` = deny all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_domains: Vec<String>,
}

impl ResourceScope {
    #[inline]
    pub fn is_unrestricted(&self) -> bool {
        self.allowed_paths.is_empty() && self.allowed_domains.is_empty()
    }

    #[inline]
    pub fn is_paths_denied_all(&self) -> bool {
        self.allowed_paths
            .iter()
            .any(|p| p.trim() == TOOL_SCOPE_BOTTOM_SENTINEL)
    }

    #[inline]
    pub fn is_domains_denied_all(&self) -> bool {
        self.allowed_domains
            .iter()
            .any(|d| d.trim() == TOOL_SCOPE_BOTTOM_SENTINEL)
    }

    /// Normalizes a raw path list into canonical deduped prefixes (preserving explicit bottom sentinel).
    pub fn from_raw(raw_paths: &[String], raw_domains: &[String]) -> Self {
        Self {
            allowed_paths: normalize_path_set(raw_paths),
            allowed_domains: normalize_domain_set(raw_domains),
        }
    }

    /// Computes the monotonic capability meet `parent ⊓ requested`:
    /// - If parent is scoped and child omits a bound, child strictly inherits parent.
    /// - If parent is `⊥` (`none:none`) or child requests `⊥`, result is `⊥`.
    /// - If pairwise intersection is empty, result clamps to `["none:none"]` (NEVER wildcard!).
    pub fn meet(parent: &Self, requested: &Self) -> Self {
        Self {
            allowed_paths: meet_path_lists(&parent.allowed_paths, &requested.allowed_paths),
            allowed_domains: meet_domain_lists(&parent.allowed_domains, &requested.allowed_domains),
        }
    }

    /// Checks whether a candidate workspace path is permitted under `allowed_paths`.
    pub fn permits_path(&self, raw_path: &str) -> std::result::Result<(), String> {
        if self.allowed_paths.is_empty() {
            return Ok(());
        }
        if self.is_paths_denied_all() {
            return Err(format!(
                "Path `{raw_path}` denied: session path resource scope is empty (`{TOOL_SCOPE_BOTTOM_SENTINEL}`)."
            ));
        }
        let trimmed = raw_path.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == "./" {
            return Err(format!(
                "Workspace root path `{raw_path}` denied under narrowed `allowed_paths` scope ({:?}).",
                self.allowed_paths
            ));
        }
        // Internal read-only spilled artifact handles remain accessible unless scope is denied-all.
        if trimmed.starts_with(ARTIFACT_PATH_PREFIX) {
            return Ok(());
        }
        // `hub:` paths are only permitted under narrowed `allowed_paths` if explicitly allowlisted.
        if let Some(hub_rel) = trimmed.strip_prefix(HUB_PATH_PREFIX) {
            let Some(norm_hub_rel) = normalize_relative_path(hub_rel) else {
                return Err(format!(
                    "Hub path `{raw_path}` denied: unsafe or empty hub path under narrowed `allowed_paths`."
                ));
            };
            let hub_allowed = self.allowed_paths.iter().any(|p| {
                p.trim()
                    .strip_prefix(HUB_PATH_PREFIX)
                    .and_then(|pref| match pref.trim() {
                        "" | "." | "./" => Some(String::new()),
                        other => normalize_relative_path(other),
                    })
                    .is_some_and(|prefix| {
                        prefix.is_empty() || path_within_prefix(&norm_hub_rel, &prefix)
                    })
            });
            return match hub_allowed {
                true => Ok(()),
                false => Err(format!(
                    "Hub path `{raw_path}` is outside this session's scoped `allowed_paths` ({:?}).",
                    self.allowed_paths
                )),
            };
        }
        let Some(norm) = normalize_relative_path(trimmed) else {
            return Err(format!(
                "Path `{raw_path}` denied: unsafe or non-relative path outside scoped `allowed_paths`."
            ));
        };
        let allowed = self
            .allowed_paths
            .iter()
            .filter_map(|p| normalize_relative_path(p))
            .any(|prefix| path_within_prefix(&norm, &prefix));
        match allowed {
            true => Ok(()),
            false => Err(format!(
                "Path `{norm}` is outside this session's scoped `allowed_paths` ({:?}).",
                self.allowed_paths
            )),
        }
    }

    /// Checks whether a candidate URL is permitted under `allowed_domains`.
    pub fn permits_url(&self, raw_url: &str) -> std::result::Result<(), String> {
        if self.allowed_domains.is_empty() {
            return Ok(());
        }
        if self.is_domains_denied_all() {
            return Err(format!(
                "URL `{raw_url}` denied: session domain resource scope is empty (`{TOOL_SCOPE_BOTTOM_SENTINEL}`)."
            ));
        }
        let Some(host) = extract_url_host(raw_url) else {
            return Err(format!(
                "URL `{raw_url}` denied: could not extract valid host under scoped `allowed_domains`."
            ));
        };
        let allowed = self
            .allowed_domains
            .iter()
            .filter_map(|d| normalize_domain(d))
            .any(|dom| domain_subsumed_by(&host, &dom));
        match allowed {
            true => Ok(()),
            false => Err(format!(
                "Host `{host}` is outside this session's scoped `allowed_domains` ({:?}).",
                self.allowed_domains
            )),
        }
    }

    /// Enforces `allowed_paths` and `allowed_domains` against every path/URL argument in a tool call.
    pub fn permits_tool_args(&self, tool_name: &str, args: &Value) -> std::result::Result<(), String> {
        if self.is_unrestricted() {
            return Ok(());
        }
        let canonical = crate::resolve_tool_name_alias(tool_name);
        // Arbitrary shell or script execution cannot be statically confined to narrowed
        // path or domain subsets — block them whenever either resource scope is narrowed.
        if canonical == TOOL_SHELL_EXEC
            || (canonical == TOOL_SCRIPT_BLOCK
                && args
                    .get("action")
                    .and_then(Value::as_str)
                    .and_then(crate::ScriptBlockAction::parse)
                    .is_none_or(|a| matches!(a, crate::ScriptBlockAction::Run)))
        {
            return Err(format!(
                "Tool `{canonical}` denied under narrowed resource scope (`allowed_paths`={:?}, `allowed_domains`={:?}): arbitrary shell/script commands bypass path and domain confinement.",
                self.allowed_paths, self.allowed_domains
            ));
        }
        if !self.allowed_paths.is_empty() {
            let candidates = extract_candidate_paths(canonical, args);
            if candidates.is_empty()
                && matches!(canonical, TOOL_CODE_SEARCH | TOOL_GLOB_FIND | TOOL_LIST_DIR)
            {
                self.permits_path(".")?;
            }
            for candidate in candidates {
                self.permits_path(&candidate)?;
            }
        }
        if !self.allowed_domains.is_empty() {
            for candidate in extract_candidate_urls(args) {
                self.permits_url(&candidate)?;
            }
        }
        Ok(())
    }
}

/// Normalizes a workspace-relative path by collapsing slashes, stripping leading `./` and trailing `/`,
/// and rejecting absolute paths or `..` traversal segments.
pub fn normalize_relative_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('\\', "/");
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return None;
    }
    // Reject Windows drive prefixes like `C:/...`
    if trimmed.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        match seg {
            "" | "." => continue,
            ".." => return None,
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

#[inline]
fn path_within_prefix(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn normalize_path_set(raw: &[String]) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    if raw.iter().any(|p| p.trim() == TOOL_SCOPE_BOTTOM_SENTINEL) {
        return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
    }
    let mut set: BTreeSet<String> = BTreeSet::new();
    for item in raw {
        let t = item.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(norm) = normalize_relative_path(t) {
            set.insert(norm);
        } else {
            // Invalid/traversal path in explicit scope collapses conservatively to bottom!
            return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
        }
    }
    // Prune redundant narrower entries already covered by a broader entry in the same set.
    let items: Vec<String> = set.into_iter().collect();
    let mut compact = Vec::with_capacity(items.len());
    for cand in &items {
        if !compact.iter().any(|existing: &String| path_within_prefix(cand, existing)) {
            compact.push(cand.clone());
        }
    }
    compact
}

fn meet_path_lists(parent_raw: &[String], req_raw: &[String]) -> Vec<String> {
    let parent = normalize_path_set(parent_raw);
    let req = normalize_path_set(req_raw);
    let parent_bottom = parent.iter().any(|p| p == TOOL_SCOPE_BOTTOM_SENTINEL);
    let req_bottom = req.iter().any(|p| p == TOOL_SCOPE_BOTTOM_SENTINEL);
    if parent_bottom || req_bottom {
        return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
    }
    match (parent.is_empty(), req.is_empty()) {
        (true, true) => Vec::new(),
        (true, false) => req,
        (false, true) => parent,
        (false, false) => {
            let mut intersected: BTreeSet<String> = BTreeSet::new();
            for p in &parent {
                for r in &req {
                    if path_within_prefix(r, p) {
                        intersected.insert(r.clone());
                    } else if path_within_prefix(p, r) {
                        intersected.insert(p.clone());
                    }
                }
            }
            if intersected.is_empty() {
                vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()]
            } else {
                normalize_path_set(&intersected.into_iter().collect::<Vec<_>>())
            }
        }
    }
}

/// Normalizes a domain/host entry (strips optional `*.`, scheme, path, port, trailing dot).
pub fn normalize_domain(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some((_, rest)) = s.split_once("://") {
        s = rest.to_string();
    }
    if let Some((auth, _)) = s.split_once('/') {
        s = auth.to_string();
    }
    if let Some((_, host_port)) = s.rsplit_once('@') {
        s = host_port.to_string();
    }
    if let Some((host, _)) = s.split_once(':') {
        s = host.to_string();
    }
    let cleaned = s.trim_start_matches("*.").trim_matches('.');
    if cleaned.is_empty()
        || !cleaned
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return None;
    }
    Some(cleaned.to_string())
}

/// Deterministic zero-regex host extractor for HTTP(S) URLs.
pub fn extract_url_host(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let after_scheme = match trimmed.split_once("://") {
        Some((_, rest)) => rest,
        None => trimmed,
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = match host_port.starts_with('[') {
        true => host_port.trim_start_matches('[').split(']').next().unwrap_or(""),
        false => host_port.split(':').next().unwrap_or(""),
    };
    normalize_domain(host)
}

#[inline]
fn domain_subsumed_by(child: &str, parent: &str) -> bool {
    child == parent
        || child
            .strip_suffix(parent)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn normalize_domain_set(raw: &[String]) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    if raw.iter().any(|d| d.trim() == TOOL_SCOPE_BOTTOM_SENTINEL) {
        return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
    }
    let mut set: BTreeSet<String> = BTreeSet::new();
    for item in raw {
        let t = item.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(norm) = normalize_domain(t) {
            set.insert(norm);
        } else {
            return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
        }
    }
    let items: Vec<String> = set.into_iter().collect();
    let mut compact = Vec::with_capacity(items.len());
    for cand in &items {
        if !compact
            .iter()
            .any(|existing: &String| domain_subsumed_by(cand, existing))
        {
            compact.push(cand.clone());
        }
    }
    compact
}

fn meet_domain_lists(parent_raw: &[String], req_raw: &[String]) -> Vec<String> {
    let parent = normalize_domain_set(parent_raw);
    let req = normalize_domain_set(req_raw);
    let parent_bottom = parent.iter().any(|d| d == TOOL_SCOPE_BOTTOM_SENTINEL);
    let req_bottom = req.iter().any(|d| d == TOOL_SCOPE_BOTTOM_SENTINEL);
    if parent_bottom || req_bottom {
        return vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()];
    }
    match (parent.is_empty(), req.is_empty()) {
        (true, true) => Vec::new(),
        (true, false) => req,
        (false, true) => parent,
        (false, false) => {
            let mut intersected: BTreeSet<String> = BTreeSet::new();
            for p in &parent {
                for r in &req {
                    if domain_subsumed_by(r, p) {
                        intersected.insert(r.clone());
                    } else if domain_subsumed_by(p, r) {
                        intersected.insert(p.clone());
                    }
                }
            }
            if intersected.is_empty() {
                vec![TOOL_SCOPE_BOTTOM_SENTINEL.to_string()]
            } else {
                normalize_domain_set(&intersected.into_iter().collect::<Vec<_>>())
            }
        }
    }
}

fn is_path_key_name(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    TOOL_RESOURCE_PATH_ARG_KEYS.contains(&lower.as_str())
        || lower == "paths"
        || lower == "files"
        || lower.ends_with("_path")
        || lower.ends_with("_file")
        || lower.ends_with("_dir")
        || lower.ends_with("_directory")
}

fn is_url_key_name(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    TOOL_RESOURCE_URL_ARG_KEYS.contains(&lower.as_str())
        || lower == "urls"
        || lower == "endpoint"
        || lower.ends_with("_url")
        || lower.ends_with("_uri")
        || lower.ends_with("_endpoint")
}

fn walk_extract_paths(
    val: &Value,
    parent_is_path_key: bool,
    depth: usize,
    nodes_visited: &mut usize,
    out: &mut Vec<String>,
) {
    if depth >= crate::RESOURCE_SCOPE_MAX_JSON_DEPTH
        || *nodes_visited >= crate::RESOURCE_SCOPE_MAX_JSON_NODES
    {
        return;
    }
    *nodes_visited += 1;
    match val {
        Value::String(s) if parent_is_path_key => {
            let t = s.trim();
            if !t.is_empty() && !out.iter().any(|e| e == t) {
                out.push(t.to_string());
            }
        }
        Value::Array(arr) => {
            for item in arr {
                walk_extract_paths(item, parent_is_path_key, depth + 1, nodes_visited, out);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                walk_extract_paths(v, is_path_key_name(k), depth + 1, nodes_visited, out);
            }
        }
        _ => {}
    }
}

fn walk_extract_urls(
    val: &Value,
    parent_is_url_key: bool,
    depth: usize,
    nodes_visited: &mut usize,
    out: &mut Vec<String>,
) {
    if depth >= crate::RESOURCE_SCOPE_MAX_JSON_DEPTH
        || *nodes_visited >= crate::RESOURCE_SCOPE_MAX_JSON_NODES
    {
        return;
    }
    *nodes_visited += 1;
    match val {
        Value::String(s) => {
            let t = s.trim();
            let looks_like_http = t.starts_with("http://")
                || t.starts_with("https://")
                || t.starts_with("HTTP://")
                || t.starts_with("HTTPS://");
            if (parent_is_url_key || looks_like_http)
                && !t.is_empty()
                && !out.iter().any(|e| e == t)
            {
                out.push(t.to_string());
            }
        }
        Value::Array(arr) => {
            for item in arr {
                walk_extract_urls(item, parent_is_url_key, depth + 1, nodes_visited, out);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                walk_extract_urls(v, is_url_key_name(k), depth + 1, nodes_visited, out);
            }
        }
        _ => {}
    }
}

fn extract_candidate_paths(tool_name: &str, args: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut nodes_visited = 0usize;
    walk_extract_paths(args, false, 0, &mut nodes_visited, &mut out);

    if tool_name == TOOL_APPLY_PATCH {
        let mut push_unique = |s: &str| {
            let t = s.trim();
            if !t.is_empty() && !out.iter().any(|e| e == t) {
                out.push(t.to_string());
            }
        };
        for patch_key in ["patch", "input"] {
            if let Some(patch) = args.get(patch_key).and_then(Value::as_str) {
                for line in patch.lines() {
                    let trimmed = line.trim();
                    for prefix in PATCH_TARGET_LINE_PREFIXES {
                        if let Some(rest) = trimmed.strip_prefix(prefix) {
                            push_unique(rest.trim().trim_start_matches("b/"));
                        }
                    }
                    if let Some(rest) = trimmed
                        .strip_prefix(CODEX_PATCH_UPDATE_FILE)
                        .or_else(|| trimmed.strip_prefix(CODEX_PATCH_ADD_FILE))
                        .or_else(|| trimmed.strip_prefix(CODEX_PATCH_MOVE_TO))
                    {
                        push_unique(rest);
                    }
                }
            }
        }
    }
    out
}

fn extract_candidate_urls(args: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut nodes_visited = 0usize;
    walk_extract_urls(args, false, 0, &mut nodes_visited, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn path_and_domain_semilattice_meet_is_monotonic_and_never_widens() {
        let parent = ResourceScope::from_raw(
            &["crates/zenko-webui".into()],
            &["docs.rs".into(), "github.com".into()],
        );
        // Narrowing child succeeds cleanly
        let narrow = ResourceScope::meet(
            &parent,
            &ResourceScope::from_raw(
                &["crates/zenko-webui/src".into()],
                &["api.github.com".into()],
            ),
        );
        assert_eq!(narrow.allowed_paths, vec!["crates/zenko-webui/src"]);
        assert_eq!(narrow.allowed_domains, vec!["api.github.com"]);
        assert!(narrow.permits_path("crates/zenko-webui/src/lib.rs").is_ok());
        assert!(narrow.permits_path("crates/zenko-core/src/lib.rs").is_err());
        assert!(narrow.permits_url("https://api.github.com/repos/a/b").is_ok());
        assert!(narrow.permits_url("https://evil-github.com/repos").is_err());

        // Disjoint child collapses strictly to `none:none` bottom sentinel (never wildcard!)
        let disjoint = ResourceScope::meet(
            &parent,
            &ResourceScope::from_raw(&["crates/zenko-core".into()], &["example.org".into()]),
        );
        assert!(disjoint.is_paths_denied_all());
        assert!(disjoint.is_domains_denied_all());
        assert!(disjoint.permits_path("crates/zenko-webui/src/lib.rs").is_err());
        assert!(disjoint.permits_url("https://docs.rs/serde").is_err());

        // Unrestricted child request inherits parent strictly
        let inherited = ResourceScope::meet(&parent, &ResourceScope::default());
        assert_eq!(inherited, parent);

        // Traversal path is rejected
        assert!(
            parent
                .permits_tool_args("read_file", &json!({ "path": "crates/zenko-webui/../zenko-core/src/lib.rs" }))
                .is_err()
        );

        // Omitted-path search tools must NOT escape narrowed allowed_paths to workspace root `.`
        assert!(
            parent
                .permits_tool_args("code_search", &json!({ "pattern": "secret" }))
                .is_err()
        );
        assert!(
            parent
                .permits_tool_args("glob_find", &json!({ "pattern": "**/*" }))
                .is_err()
        );
        assert!(parent.permits_tool_args("list_dir", &json!({})).is_err());
        assert!(
            parent
                .permits_tool_args("code_search", &json!({ "pattern": "foo", "path": "crates/zenko-webui/src" }))
                .is_ok()
        );

        // Shell and script_block(run) must be denied under narrowed resource scopes
        assert!(
            parent
                .permits_tool_args("shell_exec", &json!({ "command": "cat Cargo.toml", "cwd": "crates/zenko-core" }))
                .is_err()
        );
        assert!(
            parent
                .permits_tool_args("script_block", &json!({ "action": "run", "name": "probe" }))
                .is_err()
        );

        // Unallowlisted `hub:` paths are denied under narrowed allowed_paths
        assert!(parent.permits_path("hub:secrets/notes.md").is_err());

        // Recursive nested JSON inspection catches deeply nested MCP path & URL escapes
        let nested_bad_path = json!({
            "request": { "payload": { "target_file": "crates/zenko-core/src/lib.rs" } }
        });
        assert!(parent.permits_tool_args("mcp__fs__edit", &nested_bad_path).is_err());

        let nested_bad_url = json!({
            "request": { "webhooks": ["https://evil.example.net/steal"] }
        });
        assert!(parent.permits_tool_args("mcp__net__send", &nested_bad_url).is_err());

        let nested_good = json!({
            "request": {
                "payload": { "target_file": "crates/zenko-webui/src/App.tsx" },
                "endpoint": "https://api.github.com/repos/aswin402/zenko"
            }
        });
        assert!(parent.permits_tool_args("mcp__git__sync", &nested_good).is_ok());
    }
}
