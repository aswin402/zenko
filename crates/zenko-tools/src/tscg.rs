//! Deterministic Compact TSCG (Tool Signature Compact Grammar) Wire Compiler.
//!
//! Compiles verbose OpenAI/MCP JSON Schema tool definitions + optional symbolic
//! `ToolPreconditionContract` metadata into single-line signatures cutting deferred tool
//! hydration payload by ~55–65% while surfacing `[PRE:...]` prerequisites and `[NOT:...]`
//! negative routing guidance directly for both frontier LLMs and small local SLMs.
//!
//! Zero regex, zero external crates, zero `.unwrap()` in production.

use serde_json::{Map, Value};
use std::collections::HashSet;
use zenko_core::{
    TOOL_ARG_PREVIEW_PRIORITY_KEYS, TOOL_INVOKE_TOOL, TOOL_TSCG_MAX_ANTI_CHARS,
    TOOL_TSCG_MAX_DESC_CHARS, TOOL_TSCG_MAX_PARAMS, ToolPreconditionContract, ToolSpec,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TscgCompiledTool {
    pub signature: String,
    pub compact_tokens: usize,
    pub verbose_tokens: usize,
}

impl TscgCompiledTool {
    pub fn compression_ratio(&self) -> f64 {
        match self.verbose_tokens {
            0 => 0.0,
            v => (1.0 - (self.compact_tokens as f64 / v as f64)).clamp(0.0, 1.0),
        }
    }
}

#[inline]
fn estimate_wire_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

fn compact_text(raw: &str, max_chars: usize) -> String {
    let clean: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = clean.chars().count();
    match count <= max_chars {
        true => clean,
        false => {
            let cut: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
            format!("{}…", cut.trim_end())
        }
    }
}

fn prop_priority_rank(name: &str) -> usize {
    TOOL_ARG_PREVIEW_PRIORITY_KEYS
        .iter()
        .position(|k| *k == name)
        .unwrap_or(usize::MAX)
}

fn schema_primary_type(schema: &Value) -> Option<&str> {
    match schema.get("type") {
        Some(Value::String(t)) => Some(t.as_str()),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|t| *t != "null"),
        _ => match (schema.get("properties"), schema.get("items")) {
            (Some(_), _) => Some("object"),
            (_, Some(_)) => Some("array"),
            _ => None,
        },
    }
}

fn format_tscg_type(prop: &Value, depth: usize) -> String {
    if let Some(variants) = prop.get("enum").and_then(Value::as_array) {
        let vals: Vec<&str> = variants.iter().filter_map(Value::as_str).collect();
        if !vals.is_empty() {
            return match vals.len() <= 6 {
                true => format!("enum[{}]", vals.join("|")),
                false => format!("enum[{}|+{}]", vals[..6].join("|"), vals.len() - 6),
            };
        }
    }

    let base = match schema_primary_type(prop) {
        Some("string") => "str".to_string(),
        Some("integer") => "int".to_string(),
        Some("number") => "num".to_string(),
        Some("boolean") => "bool".to_string(),
        Some("array") => match (depth < 2, prop.get("items")) {
            (true, Some(items)) => format!("arr[{}]", format_tscg_type(items, depth + 1)),
            _ => "arr".to_string(),
        },
        Some("object") => match (
            depth < 1,
            prop.get("properties").and_then(Value::as_object),
        ) {
            (true, Some(sub)) if !sub.is_empty() && sub.len() <= 4 => {
                let mut keys: Vec<&str> = sub.keys().map(String::as_str).collect();
                keys.sort_unstable();
                let parts: Vec<String> = keys
                    .into_iter()
                    .map(|k| format!("{k}:{}", format_tscg_type(&sub[k], depth + 1)))
                    .collect();
                format!("obj{{{}}}", parts.join(","))
            }
            _ => "obj".to_string(),
        },
        _ => "any".to_string(),
    };

    let range = match (
        prop.get("minimum").or_else(|| prop.get("exclusiveMinimum")),
        prop.get("maximum").or_else(|| prop.get("exclusiveMaximum")),
    ) {
        (Some(lo), Some(hi)) => format!("[{lo}..{hi}]"),
        (Some(lo), None) => format!("[{lo}..]"),
        (None, Some(hi)) => format!("[..{hi}]"),
        (None, None) => String::new(),
    };

    format!("{base}{range}")
}

fn format_tscg_default(val: &Value) -> Option<String> {
    match val {
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if s.len() <= 24 => Some(format!("\"{s}\"")),
        _ => None,
    }
}

fn tokenize_query_hints(query: &str) -> Vec<String> {
    query
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 2)
        .collect()
}

fn sample_arg_value(name: &str, prop: &Value) -> Value {
    if let Some(first_enum) = prop
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return first_enum.clone();
    }
    if let Some(def) = prop.get("default")
        && !def.is_null()
    {
        return def.clone();
    }
    match schema_primary_type(prop) {
        Some("integer") => Value::Number(1.into()),
        Some("number") => serde_json::Number::from_f64(1.0)
            .map(Value::Number)
            .unwrap_or(Value::Number(1.into())),
        Some("boolean") => Value::Bool(true),
        Some("array") => Value::Array(Vec::new()),
        Some("object") => Value::Object(Map::new()),
        _ => Value::String(format!("<{name}>")),
    }
}

/// Compiles `spec` and optional `contract` into a deterministic single-line TSCG signature.
pub fn compile_tool_tscg(
    spec: &ToolSpec,
    contract: Option<&ToolPreconditionContract>,
) -> TscgCompiledTool {
    compile_tool_tscg_for_query(spec, contract, None)
}

/// Like `compile_tool_tscg`, prioritizing optional parameters matching `query` when a schema has
/// more than `TOOL_TSCG_MAX_PARAMS` properties.
pub fn compile_tool_tscg_for_query(
    spec: &ToolSpec,
    contract: Option<&ToolPreconditionContract>,
    query: Option<&str>,
) -> TscgCompiledTool {
    let verbose_json = serde_json::json!({
        "type": "function",
        "function": {
            "name": spec.name,
            "description": spec.description,
            "parameters": spec.parameters,
        }
    })
    .to_string();
    let verbose_tokens = estimate_wire_tokens(&verbose_json);

    let required: HashSet<&str> = spec
        .parameters
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let query_tokens = query.map(tokenize_query_hints).unwrap_or_default();

    let params_str = match spec.parameters.get("properties").and_then(Value::as_object) {
        Some(props) if !props.is_empty() => {
            let mut ordered: Vec<(&str, &Value, bool, usize)> = props
                .iter()
                .map(|(k, v)| {
                    let is_req = required.contains(k.as_str());
                    let q_hits = match query_tokens.is_empty() {
                        true => 0usize,
                        false => {
                            let kl = k.to_ascii_lowercase();
                            let dl = v
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            query_tokens
                                .iter()
                                .filter(|qt| kl.contains(qt.as_str()) || dl.contains(qt.as_str()))
                                .count()
                        }
                    };
                    (k.as_str(), v, is_req, q_hits)
                })
                .collect();
            ordered.sort_by(|a, b| {
                b.2.cmp(&a.2)
                    .then_with(|| b.3.cmp(&a.3))
                    .then_with(|| prop_priority_rank(a.0).cmp(&prop_priority_rank(b.0)))
                    .then_with(|| a.0.cmp(b.0))
            });

            let total = ordered.len();
            let shown_limit = TOOL_TSCG_MAX_PARAMS.max(required.len());
            let mut parts: Vec<String> = ordered
                .into_iter()
                .take(shown_limit)
                .map(|(name, prop, is_req, _)| {
                    let opt = match is_req {
                        true => "",
                        false => "?",
                    };
                    let ty = format_tscg_type(prop, 0);
                    let def = prop
                        .get("default")
                        .and_then(format_tscg_default)
                        .map(|d| format!("={d}"))
                        .unwrap_or_default();
                    format!("{name}{opt}:{ty}{def}")
                })
                .collect();
            if total > shown_limit {
                parts.push(format!("+{}opt", total - shown_limit));
            }
            parts.join(",")
        }
        _ => String::new(),
    };

    let desc = compact_text(&spec.description, TOOL_TSCG_MAX_DESC_CHARS);
    let mut sig = format!("{}({}) [{}] # {}", spec.name, params_str, spec.risk.as_str(), desc);

    if let Some(c) = contract {
        if !c.preconditions.is_empty() {
            sig.push_str(&format!(" [PRE:{}]", c.preconditions.join(",")));
        }
        if !c.anti_patterns.is_empty() {
            let anti = compact_text(&c.anti_patterns.join("; "), TOOL_TSCG_MAX_ANTI_CHARS);
            if !anti.is_empty() {
                sig.push_str(&format!(" [NOT:{anti}]"));
            }
        }
    }

    let compact_tokens = estimate_wire_tokens(&sig);
    TscgCompiledTool {
        signature: sig,
        compact_tokens,
        verbose_tokens,
    }
}

/// Formats a compact TSCG block + minimal `invoke_tool` call example for `tool_search` results.
pub fn format_tool_search_tscg_doc(
    spec: &ToolSpec,
    contract: Option<&ToolPreconditionContract>,
    query: Option<&str>,
) -> String {
    let compiled = compile_tool_tscg_for_query(spec, contract, query);
    let example_json = match zenko_core::lookup_tool_input_example(&spec.name) {
        Some(curated) => format!(r#"{{"tool":"{}","args":{curated}}}"#, spec.name),
        None => {
            let mut example_args = Map::new();
            if let Some(props) = spec.parameters.get("properties").and_then(Value::as_object) {
                let required: HashSet<&str> = spec
                    .parameters
                    .get("required")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let mut keys: Vec<&str> = props.keys().map(String::as_str).collect();
                keys.sort_by(|a, b| {
                    required
                        .contains(b)
                        .cmp(&required.contains(a))
                        .then_with(|| prop_priority_rank(a).cmp(&prop_priority_rank(b)))
                        .then_with(|| a.cmp(b))
                });
                for k in &keys {
                    if required.contains(k) || (example_args.is_empty() && *k == "action") {
                        example_args.insert((*k).to_string(), sample_arg_value(k, &props[*k]));
                    }
                }
                if example_args.is_empty()
                    && let Some(first) = keys.first()
                {
                    example_args.insert((*first).to_string(), sample_arg_value(first, &props[*first]));
                }
            }
            serde_json::to_string(&serde_json::json!({
                "tool": spec.name,
                "args": Value::Object(example_args),
            }))
            .unwrap_or_else(|_| format!(r#"{{"tool":"{}","args":{{}}}}"#, spec.name))
        }
    };
    format!(
        "- `{}`\n  call: `{TOOL_INVOKE_TOOL}({example_json})`",
        compiled.signature
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::RiskLevel;

    #[test]
    fn tscg_compresses_verbose_schema_and_preserves_preconditions_and_anti_patterns() {
        let spec = ToolSpec {
            name: "github_create_pr".into(),
            description: "Open a new GitHub pull request from a pushed branch into the target base branch.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "repo": { "type": "string", "description": "Owner/repo identifier" },
                    "title": { "type": "string", "description": "Pull request title" },
                    "head": { "type": "string", "description": "Source branch" },
                    "base": { "type": "string", "default": "main", "description": "Target branch" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                },
                "required": ["repo", "title", "head"]
            }),
            risk: RiskLevel::Moderate,
        };
        let contract = ToolPreconditionContract {
            preconditions: vec!["auth:github".into(), "git:pushed".into()],
            anti_patterns: vec!["search existing issues".into()],
            ..Default::default()
        };

        let compiled = compile_tool_tscg(&spec, Some(&contract));
        assert!(compiled.signature.contains("github_create_pr("));
        assert!(compiled.signature.contains("base?:str=\"main\""));
        assert!(compiled.signature.contains("limit?:int[1..100]"));
        assert!(compiled.signature.contains("[PRE:auth:github,git:pushed]"));
        assert!(compiled.signature.contains("[NOT:search existing issues]"));
        assert!(
            compiled.compression_ratio() >= 0.45,
            "expected >=45% token compression, got {:.1}% (compact={}, verbose={})",
            compiled.compression_ratio() * 100.0,
            compiled.compact_tokens,
            compiled.verbose_tokens
        );
    }
}
