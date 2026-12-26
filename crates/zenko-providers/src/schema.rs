//! Deterministic, zero-regex JSON Schema sanitizer and cross-provider tool-call ID normalizer.
//!
//! Guarantees two wire invariants across all 22+ Zenko providers:
//! 1. **Schema compatibility:** canonical lexicographical keys (`BTreeMap`) for KV-cache byte
//!    stability, no empty `"required": []`, no propertyless `"type": "object"` on strict Gemini /
//!    Vertex protobuf validators, no raw `$schema`/`$defs`/`const`/nullable type arrays.
//! 2. **Paired tool-call IDs:** deterministic FNV-1a remapping for strict providers (e.g. Mistral
//!    requiring exact 9-char `[A-Za-z0-9]{9}`, Anthropic rejecting `:` / `.` from Gemini failover)
//!    so `assistant.tool_calls[].id` and `tool.tool_call_id` ALWAYS stay identically paired.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const MAX_TOOL_CALL_ID_LEN: usize = 64;
const MISTRAL_TOOL_CALL_ID_LEN: usize = 9;
const BASE62_ALPHABET: &[u8; 62] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Keywords stripped from provider tool parameter schemas because strict validators
/// (Gemini OpenAI-compat, Mistral, Cohere, Groq, Ollama) reject or fail on them.
const STRIPPED_SCHEMA_KEYWORDS: &[&str] = &[
    "$schema",
    "$id",
    "$comment",
    "$defs",
    "definitions",
    "examples",
    "default",
];

/// Compiles a JSON Schema into the OpenAI / XGrammar / `llguidance` `strict: true` subset:
/// - Every object node MUST have non-empty `properties` (freeform dict schemas return `None`)
/// - Every object node gets `"additionalProperties": false`
/// - Every object node lists 100% of its `properties` keys in sorted `"required"`
/// - Originally optional properties become nullable (`["T", "null"]` or `anyOf: [prop, {type: "null"}]`)
/// - Enforces bounded depth (`STRICT_SCHEMA_MAX_DEPTH`) and property count (`STRICT_SCHEMA_MAX_PROPS`)
///   so grammar compilation latency stays sub-10ms.
pub fn compile_strict_json_schema(schema: &Value) -> Option<Value> {
    let mut total_props = 0usize;
    let compiled = compile_strict_node(schema, 0, &mut total_props)?;
    match compiled.get("type").and_then(Value::as_str) == Some("object") {
        true => Some(compiled),
        false => None,
    }
}

fn compile_strict_node(val: &Value, depth: usize, total_props: &mut usize) -> Option<Value> {
    if depth > zenko_core::STRICT_SCHEMA_MAX_DEPTH {
        return None;
    }
    let map = val.as_object()?;
    for &bad in zenko_core::STRICT_SCHEMA_UNSUPPORTED_KEYWORDS {
        if map.contains_key(bad) {
            return None;
        }
    }
    if map.get("additionalProperties") == Some(&Value::Bool(true)) {
        return None;
    }

    let primary_type = match map.get("type") {
        Some(Value::String(t)) => Some(t.as_str()),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|t| *t != "null"),
        _ => match (map.get("properties"), map.get("items")) {
            (Some(_), _) => Some("object"),
            (_, Some(_)) => Some("array"),
            _ => None,
        },
    }?;

    let mut sorted: BTreeMap<String, Value> = BTreeMap::new();
    match primary_type {
        "object" => {
            let props = map.get("properties").and_then(Value::as_object)?;
            if props.is_empty() {
                return None;
            }
            *total_props = total_props.saturating_add(props.len());
            if *total_props > zenko_core::STRICT_SCHEMA_MAX_PROPS {
                return None;
            }
            let orig_required: std::collections::HashSet<&str> = map
                .get("required")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();

            let mut compiled_props: BTreeMap<String, Value> = BTreeMap::new();
            let mut all_required: Vec<Value> = Vec::with_capacity(props.len());
            let mut keys: Vec<&String> = props.keys().collect();
            keys.sort();

            for pk in keys {
                let pv = props.get(pk)?;
                let child = compile_strict_node(pv, depth + 1, total_props)?;
                let final_child = match orig_required.contains(pk.as_str()) {
                    true => child,
                    false => make_strict_nullable(child),
                };
                compiled_props.insert(pk.clone(), final_child);
                all_required.push(Value::String(pk.clone()));
            }

            let mut props_obj = Map::with_capacity(compiled_props.len());
            for (k, v) in compiled_props {
                props_obj.insert(k, v);
            }
            sorted.insert("type".into(), Value::String("object".into()));
            if let Some(desc) = map.get("description").and_then(Value::as_str) {
                sorted.insert("description".into(), Value::String(desc.to_string()));
            }
            sorted.insert("properties".into(), Value::Object(props_obj));
            sorted.insert("required".into(), Value::Array(all_required));
            sorted.insert("additionalProperties".into(), Value::Bool(false));
        }
        "array" => {
            let items = map.get("items")?;
            let compiled_items = compile_strict_node(items, depth + 1, total_props)?;
            sorted.insert("type".into(), Value::String("array".into()));
            if let Some(desc) = map.get("description").and_then(Value::as_str) {
                sorted.insert("description".into(), Value::String(desc.to_string()));
            }
            sorted.insert("items".into(), compiled_items);
        }
        "string" | "integer" | "number" | "boolean" => {
            sorted.insert("type".into(), Value::String(primary_type.into()));
            for (k, v) in map {
                if zenko_core::STRICT_SCHEMA_STRIPPED_KEYWORDS.contains(&k.as_str()) || k == "type" {
                    continue;
                }
                match k.as_str() {
                    "const" => {
                        sorted
                            .entry("enum".into())
                            .or_insert_with(|| Value::Array(vec![v.clone()]));
                    }
                    "description" | "enum" => {
                        sorted.insert(k.clone(), v.clone());
                    }
                    _ => {}
                }
            }
        }
        _ => return None,
    }

    let mut out = Map::with_capacity(sorted.len());
    for (k, v) in sorted {
        out.insert(k, v);
    }
    Some(Value::Object(out))
}

fn make_strict_nullable(mut node: Value) -> Value {
    let Some(obj) = node.as_object_mut() else {
        return node;
    };
    let ty = obj
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_string);
    match ty.as_deref() {
        Some("string" | "integer" | "number" | "boolean") => {
            if let Some(t) = ty {
                obj.insert("type".into(), json!([t, "null"]));
            }
            if let Some(Value::Array(arr)) = obj.get_mut("enum")
                && !arr.iter().any(Value::is_null)
            {
                arr.push(Value::Null);
            }
            node
        }
        _ => {
            let desc = obj.remove("description");
            let mut wrapper = Map::new();
            wrapper.insert("anyOf".into(), json!([node, { "type": "null" }]));
            if let Some(d) = desc {
                wrapper.insert("description".into(), d);
            }
            Value::Object(wrapper)
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = zenko_core::FNV1A_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(zenko_core::FNV1A_PRIME);
    }
    hash
}

fn encode_base62_fixed(mut value: u64, len: usize) -> String {
    let mut out = vec![b'0'; len];
    for idx in (0..len).rev() {
        out[idx] = BASE62_ALPHABET[(value % 62) as usize];
        value /= 62;
    }
    String::from_utf8(out).unwrap_or_else(|_| "000000000".into())
}

/// Deterministically normalizes a historical `tool_call_id` for `/chat/completions` providers so
/// cross-provider fallbacks (e.g. Gemini `functions.read_file:0` -> Mistral 9-char alnum or
/// Anthropic via OpenRouter) stay valid and identically paired across call and tool result turns.
pub fn normalize_chat_tool_call_id(
    raw: &str,
    provider_id: Option<&str>,
    fallback_idx: usize,
) -> String {
    let trimmed = raw.trim();
    let is_mistral = provider_id == Some(zenko_core::PROVIDER_ID_MISTRAL);
    if is_mistral {
        if trimmed.len() == MISTRAL_TOOL_CALL_ID_LEN
            && trimmed.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return trimmed.to_string();
        }
        let seed = match trimmed.is_empty() {
            true => format!("zenko_fallback_{fallback_idx}"),
            false => trimmed.to_string(),
        };
        return encode_base62_fixed(fnv1a_64(seed.as_bytes()), MISTRAL_TOOL_CALL_ID_LEN);
    }

    if trimmed.is_empty() {
        return format!("call_hist_{fallback_idx}");
    }
    if trimmed.len() <= MAX_TOOL_CALL_ID_LEN
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return trimmed.to_string();
    }
    format!("call_{:016x}", fnv1a_64(trimmed.as_bytes()))
}

/// Sanitizes and canonicalizes a JSON Schema `parameters` object for wire transmission.
///
/// When `strict_object_props` is `true` (e.g. Google Gemini / Vertex validators), any
/// `"type": "object"` node with missing or empty `"properties"` receives a minimal placeholder
/// property so protobuf `Schema` validation never rejects freeform objects (`batch_tools.args`,
/// `invoke_tool.args`, `spawn_agent.output_schema`, dynamic MCP schemas) with HTTP 400.
pub fn sanitize_tool_parameters(schema: &Value, strict_object_props: bool) -> Value {
    sanitize_node(schema, strict_object_props, 0)
}

fn sanitize_node(val: &Value, strict_object_props: bool, depth: usize) -> Value {
    if depth >= 32 {
        return json!({ "type": "string" });
    }
    match val {
        Value::Object(map) => {
            let mut sorted: BTreeMap<String, Value> = BTreeMap::new();
            for (k, v) in map {
                if STRIPPED_SCHEMA_KEYWORDS.contains(&k.as_str()) {
                    continue;
                }
                match k.as_str() {
                    // Omit empty `"required": []` arrays (rejected by strict validators)
                    "required" => {
                        if let Some(arr) = v.as_array()
                            && !arr.is_empty()
                        {
                            sorted.insert(k.clone(), sanitize_node(v, strict_object_props, depth + 1));
                        }
                    }
                    // Convert `"const": X` -> single-item `"enum": [X]`
                    "const" => {
                        sorted
                            .entry("enum".to_string())
                            .or_insert_with(|| Value::Array(vec![v.clone()]));
                    }
                    // Flatten nullable type arrays `["string", "null"]` -> `"string"`
                    "type" => {
                        if let Some(arr) = v.as_array() {
                            let primary = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .find(|t| *t != "null")
                                .unwrap_or("string");
                            sorted.insert(k.clone(), Value::String(primary.to_string()));
                        } else {
                            sorted.insert(k.clone(), v.clone());
                        }
                    }
                    // Sanitize properties map recursively (preserving property names verbatim)
                    "properties" => {
                        if let Some(prop_map) = v.as_object() {
                            let mut clean_props: BTreeMap<String, Value> = BTreeMap::new();
                            for (pk, pv) in prop_map {
                                let clean_pv = match pv {
                                    Value::Object(_) => {
                                        sanitize_node(pv, strict_object_props, depth + 1)
                                    }
                                    // Recover if an MCP complexity cap produced a non-object schema
                                    _ => json!({ "type": "string" }),
                                };
                                clean_props.insert(pk.clone(), clean_pv);
                            }
                            let mut props_obj = Map::with_capacity(clean_props.len());
                            for (pk, pv) in clean_props {
                                props_obj.insert(pk, pv);
                            }
                            sorted.insert(k.clone(), Value::Object(props_obj));
                        }
                    }
                    // Gemini rejects `additionalProperties` on nested schemas; strip under strict mode
                    "additionalProperties" if strict_object_props => {}
                    _ => {
                        sorted.insert(k.clone(), sanitize_node(v, strict_object_props, depth + 1));
                    }
                }
            }

            let is_object_type = sorted.get("type").and_then(Value::as_str) == Some("object");
            if is_object_type {
                let props_empty = sorted
                    .get("properties")
                    .and_then(Value::as_object)
                    .is_none_or(Map::is_empty);
                if props_empty {
                    match (strict_object_props, depth == 0) {
                        (true, _) => {
                            sorted.insert(
                                "properties".to_string(),
                                json!({
                                    "_": {
                                        "type": "string",
                                        "description": "Arbitrary JSON parameter value"
                                    }
                                }),
                            );
                        }
                        (false, true) => {
                            sorted
                                .entry("properties".to_string())
                                .or_insert_with(|| Value::Object(Map::new()));
                        }
                        // Nested freeform objects (e.g. `invoke_tool.args`, `batch_tools.calls[].args`):
                        // NEVER emit empty `"properties": {}` without `"additionalProperties": true`,
                        // because GBNF / XGrammar compilers (`llama.cpp`, vLLM, SGLang) lock
                        // `"type":"object","properties":{}` to the literal empty object `{}`!
                        (false, false) => {
                            sorted.remove("properties");
                            sorted
                                .entry("additionalProperties".to_string())
                                .or_insert(Value::Bool(true));
                        }
                    }
                }
            }

            let mut out = Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|i| sanitize_node(i, strict_object_props, depth + 1))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_empty_required_and_fills_propertyless_objects_for_gemini() {
        let raw = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {
                "args": { "type": "object", "description": "Tool arguments" },
                "kind": { "const": "patch" },
                "opt": { "type": ["string", "null"], "default": "a" }
            },
            "required": []
        });

        let strict = sanitize_tool_parameters(&raw, true);
        assert!(strict.get("$schema").is_none());
        assert!(strict.get("required").is_none());
        assert_eq!(strict["properties"]["kind"]["enum"], json!(["patch"]));
        assert_eq!(strict["properties"]["opt"]["type"], json!("string"));
        assert!(strict["properties"]["opt"].get("default").is_none());
        let nested_props = strict["properties"]["args"]["properties"]
            .as_object()
            .expect("strict object must have non-empty properties");
        assert!(!nested_props.is_empty());

        let normal = sanitize_tool_parameters(&raw, false);
        assert!(
            normal["properties"]["args"].get("properties").is_none(),
            "nested freeform objects must omit empty properties so GBNF/XGrammar compilers allow arbitrary keys"
        );
        assert_eq!(
            normal["properties"]["args"]["additionalProperties"],
            json!(true)
        );
        assert!(normal.get("required").is_none());

        // Root zero-param object (depth 0) retains `"properties": {}` for OpenAI/Anthropic compatibility.
        let root_empty = sanitize_tool_parameters(&json!({ "type": "object" }), false);
        assert!(root_empty["properties"].is_object());
    }

    #[test]
    fn normalize_chat_tool_call_id_handles_mistral_and_gemini_failover_deterministically() {
        let mistral_a = normalize_chat_tool_call_id(
            "functions.read_file:0",
            Some(zenko_core::PROVIDER_ID_MISTRAL),
            0,
        );
        let mistral_b = normalize_chat_tool_call_id(
            "functions.read_file:0",
            Some(zenko_core::PROVIDER_ID_MISTRAL),
            99,
        );
        assert_eq!(mistral_a, mistral_b);
        assert_eq!(mistral_a.len(), 9);
        assert!(mistral_a.bytes().all(|b| b.is_ascii_alphanumeric()));

        // Valid 9-char Mistral ID passes through untouched
        assert_eq!(
            normalize_chat_tool_call_id("AbC123xYz", Some(zenko_core::PROVIDER_ID_MISTRAL), 0),
            "AbC123xYz"
        );

        // Gemini colon/dot IDs sanitize deterministically for OpenRouter/Anthropic failover
        let or_a = normalize_chat_tool_call_id("functions.read_file:0", Some("openrouter"), 0);
        let or_b = normalize_chat_tool_call_id("functions.read_file:0", Some("openrouter"), 5);
        assert_eq!(or_a, or_b);
        assert!(or_a.starts_with("call_"));
        assert!(
            or_a.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        );
    }

    #[test]
    fn strict_json_schema_compiler_transforms_eligible_schemas_and_skips_freeform_dicts() {
        let eligible = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "minLength": 1 },
                "limit": { "type": "integer", "minimum": 1, "maximum": 200 },
                "mode": { "type": "string", "enum": ["full", "outline"] },
                "edits": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "old_text": { "type": "string" },
                            "new_text": { "type": "string" }
                        },
                        "required": ["old_text"]
                    }
                }
            },
            "required": ["path"]
        });
        let compiled = compile_strict_json_schema(&eligible).expect("eligible strict schema");
        assert_eq!(compiled["additionalProperties"], json!(false));
        assert_eq!(compiled["required"], json!(["edits", "limit", "mode", "path"]));
        assert_eq!(compiled["properties"]["path"]["type"], json!("string"));
        assert!(compiled["properties"]["path"].get("minLength").is_none());
        assert_eq!(compiled["properties"]["limit"]["type"], json!(["integer", "null"]));
        assert!(compiled["properties"]["limit"].get("maximum").is_none());
        assert_eq!(compiled["properties"]["mode"]["type"], json!(["string", "null"]));
        assert_eq!(compiled["properties"]["mode"]["enum"], json!(["full", "outline", null]));
        assert!(compiled["properties"]["edits"]["anyOf"].is_array());
        let nested_item = &compiled["properties"]["edits"]["anyOf"][0]["items"];
        assert_eq!(nested_item["additionalProperties"], json!(false));
        assert_eq!(nested_item["required"], json!(["new_text", "old_text"]));
        assert_eq!(nested_item["properties"]["new_text"]["type"], json!(["string", "null"]));

        // Freeform arbitrary-key object (like `invoke_tool.args`) MUST return None cleanly.
        let freeform = json!({
            "type": "object",
            "properties": {
                "tool": { "type": "string" },
                "args": { "type": "object" }
            },
            "required": ["tool"]
        });
        assert!(compile_strict_json_schema(&freeform).is_none());
    }
}
