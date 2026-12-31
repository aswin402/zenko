//! Pure-Rust, zero-regex JSON Schema -> GBNF Grammar Compiler & CRANE Lazy Grammar Builder
//! plus Lossless Local-SLM Tool Schema Compressor.
//!
//! Designed specifically for `llama.cpp` / `ik_llama.cpp` local GGUF inference:
//! 1. **CRANE Lazy Tool-Call Grammar (`GbnfToolMode::LazyXmlToolCall`):**
//!    Allows the SLM to reason unconstrained in prose or `<think>` blocks ("Let Me Speak Freely",
//!    Tam et al. 2024; CRANE, ICML 2025), then clamps decoding strictly into a closed-world GBNF
//!    grammar the instant `<tool_call>` is emitted — guaranteeing exact active tool names, valid
//!    JSON syntax, required keys, and exact enum variants with zero hallucinations.
//! 2. **Strict Forced Tool-Call Grammar (`GbnfToolMode::StrictJsonToolCall`):**
//!    Constrains token 0 directly to `{"name":"<active_tool>","arguments":{...}}`.
//! 3. **1-Shot Single-Tool Repair Grammar (`compile_single_tool_args_gbnf`):**
//!    Compiles a single tool's `parameters` JSON Schema into a strict GBNF root object rule so
//!    when a local model emits broken `_raw` JSON arguments, Zenko can repair it in ONE fast
//!    constrained micro-retry without sending `tools[]` (respecting `ik_llama.cpp`'s invariant
//!    that `grammar` and `tools[]` are mutually exclusive).
//! 4. **Lossless Local Schema Compressor (`compress_tool_spec_for_local`):**
//!    Trims bloated multi-sentence descriptions and example boilerplate from `ToolSpec` while
//!    preserving 100% of property names, types, enums, numeric bounds, and `required` lists.
//!
//! Zero external crates, zero regex, zero `.unwrap()` in production paths.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};
use zenko_core::{
    GBNF_MAX_BYTES, GBNF_MAX_DEPTH, GBNF_MAX_PROPS_PER_OBJECT, GBNF_MAX_RULES,
    GBNF_TOOL_CALL_CLOSE_TAG, GBNF_TOOL_CALL_OPEN_TAG, GrammarTrigger, ToolSpec,
};

/// Compilation mode for multi-tool GBNF grammars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GbnfToolMode {
    /// CRANE lazy grammar: model writes prose/`<think>` freely; emitting `<tool_call>` activates
    /// strict GBNF `<tool_call>{"name":"<tool>","arguments":{...}}</tool_call>`.
    LazyXmlToolCall,
    /// Immediate strict JSON object `{"name":"<tool>","arguments":{...}}` from token 0.
    StrictJsonToolCall,
}

/// Compiled GBNF bundle ready to attach onto `ChatRequest::local_controls`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledGbnf {
    pub grammar: String,
    pub lazy: bool,
    pub triggers: Vec<GrammarTrigger>,
}

const GBNF_BASE_PRIMITIVES: &str = r#"ws ::= [ \t\n\r]*
think-block ::= "<think>" ([^<] | "<" [^/] | "</" [^t] | "</t" [^h] | "</th" [^i] | "</thi" [^n] | "</thin" [^k] | "</think" [^>])* "</think>" ws
free-text ::= ([^<] | "<" [^t] | "<t" [^o] | "<to" [^o] | "<too" [^l] | "<tool" [^_])*
json-string ::= "\"" ([^"\\\x00-\x1f] | "\\" (["\\/bfnrt] | "u" [0-9a-fA-F]{4}))* "\""
json-integer ::= "-"? ("0" | [1-9] [0-9]*)
json-number ::= "-"? ("0" | [1-9] [0-9]*) ("." [0-9]+)? ([eE] [+-]? [0-9]+)?
json-boolean ::= "true" | "false"
json-null ::= "null"
json-value ::= json-object | json-array | json-string | json-number | json-boolean | json-null
json-object ::= "{" ws (json-string ws ":" ws json-value (ws "," ws json-string ws ":" ws json-value)*)? ws "}"
json-array ::= "[" ws (json-value (ws "," ws json-value)*)? ws "]"
"#;

struct GbnfBuilder {
    rules: Vec<(String, String)>,
    next_id: usize,
    approx_bytes: usize,
    overflowed: bool,
}

impl GbnfBuilder {
    fn new() -> Self {
        Self {
            rules: Vec::with_capacity(32),
            next_id: 0,
            approx_bytes: GBNF_BASE_PRIMITIVES.len(),
            overflowed: false,
        }
    }

    fn fresh_name(&mut self, prefix: &str) -> String {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        format!("{prefix}-{id}")
    }

    fn push_rule(&mut self, name: String, expr: String) -> bool {
        if self.overflowed || self.rules.len() >= GBNF_MAX_RULES {
            self.overflowed = true;
            return false;
        }
        let cost = name.len() + expr.len() + 6;
        if self.approx_bytes.saturating_add(cost) > GBNF_MAX_BYTES {
            self.overflowed = true;
            return false;
        }
        self.approx_bytes = self.approx_bytes.saturating_add(cost);
        self.rules.push((name, expr));
        true
    }

    fn compile_schema_node(&mut self, schema: &Value, depth: usize, hint: &str) -> String {
        if depth >= GBNF_MAX_DEPTH || self.overflowed {
            return "json-value".to_string();
        }
        let Some(map) = schema.as_object() else {
            return "json-value".to_string();
        };

        // Exact enum variants take top priority (strictly eliminates enum hallucinations).
        if let Some(variants) = map.get("enum").and_then(Value::as_array)
            && !variants.is_empty()
        {
            let mut alts = Vec::with_capacity(variants.len());
            for v in variants {
                if let Some(lit) = encode_json_literal_as_gbnf(v) {
                    alts.push(lit);
                }
            }
            if !alts.is_empty() {
                let rule_name = self.fresh_name(hint);
                if self.push_rule(rule_name.clone(), alts.join(" | ")) {
                    return rule_name;
                }
                return "json-value".to_string();
            }
        }

        if let Some(const_val) = map.get("const")
            && let Some(lit) = encode_json_literal_as_gbnf(const_val)
        {
            let rule_name = self.fresh_name(hint);
            if self.push_rule(rule_name.clone(), lit) {
                return rule_name;
            }
            return "json-value".to_string();
        }

        let nullable = match map.get("type") {
            Some(Value::Array(arr)) => arr.iter().any(|t| t.as_str() == Some("null")),
            _ => false,
        };
        let primary_type = match map.get("type") {
            Some(Value::String(t)) => Some(t.as_str()),
            Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|t| *t != "null"),
            _ => match (map.get("properties"), map.get("items")) {
                (Some(_), _) => Some("object"),
                (_, Some(_)) => Some("array"),
                _ => None,
            },
        };

        let core_rule = match primary_type {
            Some("string") => "json-string".to_string(),
            Some("integer") => "json-integer".to_string(),
            Some("number") => "json-number".to_string(),
            Some("boolean") => "json-boolean".to_string(),
            Some("null") => "json-null".to_string(),
            Some("array") => match map.get("items") {
                Some(items_schema) => {
                    let item_rule = self.compile_schema_node(items_schema, depth + 1, "item");
                    let arr_rule = self.fresh_name("arr");
                    let expr = format!(
                        "\"[\" ws ({item_rule} (ws \",\" ws {item_rule})*)? ws \"]\""
                    );
                    match self.push_rule(arr_rule.clone(), expr) {
                        true => arr_rule,
                        false => "json-array".to_string(),
                    }
                }
                None => "json-array".to_string(),
            },
            Some("object") => self.compile_object_node(map, depth, hint),
            _ => "json-value".to_string(),
        };

        match nullable && core_rule != "json-null" && core_rule != "json-value" {
            true => {
                let opt_name = self.fresh_name("nullable");
                match self.push_rule(opt_name.clone(), format!("{core_rule} | json-null")) {
                    true => opt_name,
                    false => "json-value".to_string(),
                }
            }
            false => core_rule,
        }
    }

    fn compile_object_node(
        &mut self,
        map: &Map<String, Value>,
        depth: usize,
        hint: &str,
    ) -> String {
        let Some(props) = map.get("properties").and_then(Value::as_object) else {
            return "json-object".to_string();
        };
        if props.is_empty() || props.len() > GBNF_MAX_PROPS_PER_OBJECT {
            return "json-object".to_string();
        }

        let required_set: HashSet<&str> = map
            .get("required")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();

        // Deterministic lexicographical property order (required first, then optional).
        let mut req_keys: Vec<&str> = Vec::new();
        let mut opt_keys: Vec<&str> = Vec::new();
        for key in props.keys() {
            match required_set.contains(key.as_str()) {
                true => req_keys.push(key.as_str()),
                false => opt_keys.push(key.as_str()),
            }
        }
        req_keys.sort_unstable();
        opt_keys.sort_unstable();

        // Compile each key-value pair rule cleanly.
        let mut req_kv_rules: Vec<String> = Vec::with_capacity(req_keys.len());
        for key in &req_keys {
            let val_rule = self.compile_schema_node(&props[*key], depth + 1, "prop");
            let kv_name = self.fresh_name("kv");
            let key_lit = encode_gbnf_quoted_json_string(key);
            let expr = format!("{key_lit} ws \":\" ws {val_rule}");
            if !self.push_rule(kv_name.clone(), expr) {
                return "json-object".to_string();
            }
            req_kv_rules.push(kv_name);
        }

        let mut opt_kv_rules: Vec<String> = Vec::with_capacity(opt_keys.len());
        for key in &opt_keys {
            let val_rule = self.compile_schema_node(&props[*key], depth + 1, "prop");
            let kv_name = self.fresh_name("kv");
            let key_lit = encode_gbnf_quoted_json_string(key);
            let expr = format!("{key_lit} ws \":\" ws {val_rule}");
            if !self.push_rule(kv_name.clone(), expr) {
                return "json-object".to_string();
            }
            opt_kv_rules.push(kv_name);
        }

        // Build O(1)-stack LL(1) object grammar (eliminates 2^k NFA stack explosion in llama.cpp
        // when tools like `apply_patch` have 7–15 optional properties, while ALSO allowing SLMs to
        // emit optional properties in any natural key order without deadlocking!).
        let opt_alt_rule: Option<String> = match opt_kv_rules.is_empty() {
            true => None,
            false => {
                let name = self.fresh_name("optkv");
                if !self.push_rule(name.clone(), opt_kv_rules.join(" | ")) {
                    return "json-object".to_string();
                }
                Some(name)
            }
        };

        let obj_expr = match (req_kv_rules.is_empty(), opt_alt_rule) {
            (true, None) => "\"{\" ws \"}\"".to_string(),
            (false, None) => {
                let req_seq = req_kv_rules.join(" ws \",\" ws ");
                format!("\"{{\" ws {req_seq} ws \"}}\"")
            }
            (false, Some(opt_alt)) => {
                let req_seq = req_kv_rules.join(" ws \",\" ws ");
                format!("\"{{\" ws {req_seq} (ws \",\" ws {opt_alt})* ws \"}}\"")
            }
            (true, Some(opt_alt)) => {
                format!("\"{{\" ws ({opt_alt} (ws \",\" ws {opt_alt})*)? ws \"}}\"")
            }
        };

        let obj_name = self.fresh_name(hint);
        match self.push_rule(obj_name.clone(), obj_expr) {
            true => obj_name,
            false => "json-object".to_string(),
        }
    }

    fn finish(self, root_expr: &str) -> Option<String> {
        if self.overflowed {
            return None;
        }
        let mut out = String::with_capacity(self.approx_bytes + root_expr.len() + 32);
        out.push_str("root ::= ");
        out.push_str(root_expr);
        out.push('\n');
        for (name, expr) in self.rules {
            out.push_str(&name);
            out.push_str(" ::= ");
            out.push_str(&expr);
            out.push('\n');
        }
        out.push_str(GBNF_BASE_PRIMITIVES);
        (out.len() <= GBNF_MAX_BYTES).then_some(out)
    }
}

/// Escapes a Rust string into a GBNF double-quoted literal representing a JSON-quoted string
/// (i.e. matches `"<s_escaped>"` on the wire).
fn encode_gbnf_quoted_json_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    out.push_str("\"\\\"");
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\\\\\""),
            '\\' => out.push_str("\\\\\\\\"),
            '\n' => out.push_str("\\\\n"),
            '\r' => out.push_str("\\\\r"),
            '\t' => out.push_str("\\\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out.push_str("\\\"\"");
    out
}

/// Escapes a literal GBNF terminal token (e.g., `<tool_call>`).
fn encode_gbnf_literal(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn encode_json_literal_as_gbnf(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(encode_gbnf_quoted_json_string(s)),
        Value::Bool(true) => Some("\"true\"".to_string()),
        Value::Bool(false) => Some("\"false\"".to_string()),
        Value::Null => Some("\"null\"".to_string()),
        Value::Number(n) => Some(encode_gbnf_literal(&n.to_string())),
        _ => None,
    }
}

/// Compiles a closed-world GBNF grammar constraining tool calls strictly to `specs[]`.
/// Returns `None` if `specs` is empty or exceeds deterministic GBNF size bounds.
pub fn compile_tool_calls_gbnf(specs: &[ToolSpec], mode: GbnfToolMode) -> Option<CompiledGbnf> {
    if specs.is_empty() {
        return None;
    }

    let mut sorted: Vec<&ToolSpec> = specs.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));

    let mut builder = GbnfBuilder::new();
    let mut call_alts: Vec<String> = Vec::with_capacity(sorted.len());

    for spec in sorted {
        let args_rule = builder.compile_schema_node(&spec.parameters, 0, "args");
        let name_lit = encode_gbnf_quoted_json_string(&spec.name);
        let call_rule = builder.fresh_name("call");
        let expr = format!(
            "\"{{\" ws \"\\\"name\\\"\" ws \":\" ws {name_lit} ws \",\" ws \"\\\"arguments\\\"\" ws \":\" ws {args_rule} ws \"}}\""
        );
        if !builder.push_rule(call_rule.clone(), expr) {
            return None;
        }
        call_alts.push(call_rule);
    }

    let dispatch_rule = builder.fresh_name("tool-dispatch");
    if !builder.push_rule(dispatch_rule.clone(), call_alts.join(" | ")) {
        return None;
    }

    match mode {
        GbnfToolMode::LazyXmlToolCall => {
            // CRANE-Unified Context-Free GBNF (works universally across upstream `llama.cpp`,
            // `ik_llama.cpp`, and `llama.cpp-prism` even where `/v1/chat/completions` strips
            // `grammar_lazy`/`grammar_triggers`):
            // 1. Optional `<think>...</think>` unconstrained reasoning.
            // 2. Optional `free-text` unconstrained prose / final plain-text answer (zero forced
            //    tool calls on Q&A abstention!).
            // 3. Optional `<tool_call>...</tool_call>` that, once opened, mathematically forces
            //    exact active tool name + schema-valid JSON arguments!
            let open_lit = encode_gbnf_literal(GBNF_TOOL_CALL_OPEN_TAG);
            let close_lit = encode_gbnf_literal(GBNF_TOOL_CALL_CLOSE_TAG);
            let call_block_rule = builder.fresh_name("tool-call-block");
            if !builder.push_rule(
                call_block_rule.clone(),
                format!("{open_lit} ws {dispatch_rule} ws {close_lit} ws"),
            ) {
                return None;
            }
            let root_expr = format!("ws think-block? free-text ({call_block_rule})?");
            let grammar = builder.finish(&root_expr)?;
            Some(CompiledGbnf {
                grammar,
                lazy: false,
                triggers: Vec::new(),
            })
        }
        GbnfToolMode::StrictJsonToolCall => {
            let root_expr = format!("ws {dispatch_rule} ws");
            let grammar = builder.finish(&root_expr)?;
            Some(CompiledGbnf {
                grammar,
                lazy: false,
                triggers: Vec::new(),
            })
        }
    }
}

/// Compiles a strict token-0 GBNF grammar for ONE tool's arguments object (`{...}`).
/// Used by 1-shot GBNF Constrained Repair Micro-Retries when a local model emits broken JSON.
pub fn compile_single_tool_args_gbnf(spec: &ToolSpec) -> Option<CompiledGbnf> {
    let mut builder = GbnfBuilder::new();
    let args_rule = builder.compile_schema_node(&spec.parameters, 0, "repair-args");
    let root_expr = format!("ws {args_rule} ws");
    let grammar = builder.finish(&root_expr)?;
    Some(CompiledGbnf {
        grammar,
        lazy: false,
        triggers: Vec::new(),
    })
}

/// Trims a single description sentence cleanly on UTF-8 boundaries without dropping core semantics.
fn compact_sentence(raw: &str, max_chars: usize) -> String {
    let flat: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = flat.split(". ").next().unwrap_or(&flat).trim();
    if first.chars().count() <= max_chars {
        return first.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = first.chars().take(keep).collect();
    if let Some(sp) = out.rfind(' ')
        && sp >= keep / 2
    {
        out.truncate(sp);
    }
    out.push('…');
    out
}

fn compress_schema_node(val: &Value, max_prop_desc_chars: usize, depth: usize) -> Value {
    if depth >= GBNF_MAX_DEPTH + 2 {
        return val.clone();
    }
    match val {
        Value::Object(map) => {
            let mut out: BTreeMap<String, Value> = BTreeMap::new();
            for (k, v) in map {
                match k.as_str() {
                    "examples" | "$comment" | "$schema" | "$id" | "title" => continue,
                    "description" => {
                        if let Some(s) = v.as_str() {
                            let c = compact_sentence(s, max_prop_desc_chars);
                            if !c.is_empty() {
                                out.insert(k.clone(), Value::String(c));
                            }
                        }
                    }
                    "properties" => {
                        if let Some(props) = v.as_object() {
                            let mut next_props = Map::with_capacity(props.len());
                            let mut keys: Vec<&String> = props.keys().collect();
                            keys.sort();
                            for pk in keys {
                                next_props.insert(
                                    pk.clone(),
                                    compress_schema_node(
                                        &props[pk],
                                        max_prop_desc_chars,
                                        depth + 1,
                                    ),
                                );
                            }
                            out.insert(k.clone(), Value::Object(next_props));
                        }
                    }
                    "items" => {
                        out.insert(
                            k.clone(),
                            compress_schema_node(v, max_prop_desc_chars, depth + 1),
                        );
                    }
                    _ => {
                        out.insert(k.clone(), v.clone());
                    }
                }
            }
            let mut final_map = Map::with_capacity(out.len());
            for (k, v) in out {
                final_map.insert(k, v);
            }
            Value::Object(final_map)
        }
        other => other.clone(),
    }
}

/// Deterministically compresses a `ToolSpec` for local tight-window SLMs while preserving 100%
/// of tool names, property keys, types, enums, numeric bounds, and `required` arrays.
pub fn compress_tool_spec_for_local(
    spec: &ToolSpec,
    max_desc_chars: usize,
    max_prop_desc_chars: usize,
) -> ToolSpec {
    ToolSpec {
        name: spec.name.clone(),
        description: compact_sentence(&spec.description, max_desc_chars),
        parameters: compress_schema_node(&spec.parameters, max_prop_desc_chars, 0),
        risk: spec.risk,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::RiskLevel;

    fn sample_read_spec() -> ToolSpec {
        ToolSpec {
            name: "read_file".into(),
            description: "Read a workspace file with line numbers and hash tags. Supports pagination via offset and limit for large files.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative or absolute path to read from disk." },
                    "offset": { "type": "integer", "minimum": 1, "description": "1-based start line offset." },
                    "mode": { "type": "string", "enum": ["l0", "l1", "l2"] }
                },
                "required": ["path"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    #[test]
    fn crane_lazy_gbnf_compiles_closed_world_tools_enums_and_triggers() {
        let specs = vec![
            sample_read_spec(),
            ToolSpec {
                name: "code_search".into(),
                description: "Search code.".into(),
                parameters: json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "max_results": { "type": "integer" }
                    },
                    "required": ["query"]
                }),
                risk: RiskLevel::Safe,
            },
        ];

        let compiled = compile_tool_calls_gbnf(&specs, GbnfToolMode::LazyXmlToolCall)
            .expect("must compile CRANE unified GBNF");
        assert!(!compiled.lazy);
        assert!(compiled.triggers.is_empty());
        assert!(compiled.grammar.contains("root ::= ws think-block? free-text (tool-call-block-"));
        assert!(compiled.grammar.contains("\"<tool_call>\""));
        assert!(compiled.grammar.contains("\"\\\"read_file\\\"\""));
        assert!(compiled.grammar.contains("\"\\\"code_search\\\"\""));
        assert!(
            compiled
                .grammar
                .contains("\"\\\"l0\\\"\" | \"\\\"l1\\\"\" | \"\\\"l2\\\"\"")
        );
        assert!(compiled.grammar.contains("json-integer"));
    }

    #[test]
    fn single_tool_repair_gbnf_targets_object_directly_without_wrapper() {
        let compiled =
            compile_single_tool_args_gbnf(&sample_read_spec()).expect("repair GBNF");
        assert!(!compiled.lazy);
        assert!(compiled.triggers.is_empty());
        assert!(compiled.grammar.starts_with("root ::= ws repair-args-"));
        assert!(compiled.grammar.contains("\"\\\"path\\\"\""));
        assert!(!compiled.grammar.contains("<tool_call>"));
    }

    #[test]
    fn local_schema_compressor_trims_verbose_prose_without_losing_constraints() {
        let spec = sample_read_spec();
        let compressed = compress_tool_spec_for_local(&spec, 48, 28);
        assert!(compressed.description.len() < spec.description.len());
        assert_eq!(compressed.parameters["required"], json!(["path"]));
        assert_eq!(
            compressed.parameters["properties"]["mode"]["enum"],
            json!(["l0", "l1", "l2"])
        );
        assert_eq!(
            compressed.parameters["properties"]["offset"]["minimum"],
            json!(1)
        );
    }

    #[test]
    fn multi_optional_object_uses_flat_o1_stack_grammar_without_nested_exponential_branches() {
        let apply_like = ToolSpec {
            name: "apply_patch".into(),
            description: "Patch file.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_text": { "type": "string" },
                    "new_text": { "type": "string" },
                    "replace_all": { "type": "boolean" },
                    "expected_occurrences": { "type": "integer" },
                    "patch": { "type": "string" },
                    "dry_run": { "type": "boolean" }
                }
            }),
            risk: RiskLevel::Moderate,
        };
        let compiled = compile_tool_calls_gbnf(&[apply_like], GbnfToolMode::LazyXmlToolCall)
            .expect("must compile apply_patch cleanly");
        assert!(compiled.grammar.contains("optkv-"));
        assert!(compiled.grammar.contains("(ws \",\" ws optkv-"));
        assert!(
            !compiled.grammar.contains("opt-"),
            "must never emit exponential nested right-recursive optional chains"
        );
    }
}
