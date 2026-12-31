//! Pure-Rust, zero-regex Schema-Driven Argument Coercion, Malformed JSON Repair,
//! Fuzzy Unknown-Tool Suggestion, and Compact Schema-Hint Error Formatting.
//!
//! Inspired by Hermes Agent's `arg_coercion` + bounded self-correction, implemented
//! deterministically via `match` dispatch and finite-state byte/char machines (zero regex,
//! zero `.unwrap()`, zero hardcoded tool aliases).

use serde_json::{Map, Number, Value};
use std::collections::HashSet;
use zenko_core::{
    COERCE_SAFE_INT_MAX_F64, TOOL_ARG_PREVIEW_PRIORITY_KEYS, TOOL_COERCE_MAX_DEPTH,
    TOOL_COERCE_MAX_JSON_REPAIR_BYTES, TOOL_FUZZY_EDIT_WEIGHT, TOOL_FUZZY_MIN_SCORE,
    TOOL_FUZZY_SUBSTR_BONUS, TOOL_FUZZY_TOKEN_WEIGHT, TOOL_INVOKE_TOOL, TOOL_PARAM_KEY_ALIASES,
    TOOL_SCHEMA_HINT_MAX_ENUM_OPTIONAL, TOOL_SCHEMA_HINT_MAX_ENUM_REQUIRED,
    TOOL_SCHEMA_HINT_MAX_PROPS, TOOL_SEARCH_SCHEMA_MAX_DESC_CHARS,
    TOOL_VALIDATOR_ALLOWED_META_KEYS, ToolSpec,
};

/// Repairs provider `_raw` malformed JSON payloads (when present) and recursively coerces
/// argument types, key casing (`camelCase` -> schema `snake_case`), and case-insensitive enums
/// strictly against `schema`.
pub fn coerce_and_repair_args(args: Value, schema: &Value) -> Value {
    coerce_and_repair_args_tracked(args, schema).0
}

/// Same as `coerce_and_repair_args`, additionally returning `true` if malformed JSON repair,
/// key-casing normalization, or schema type/enum coercion actually modified the payload.
pub fn coerce_and_repair_args_tracked(args: Value, schema: &Value) -> (Value, bool) {
    coerce_and_repair_args_for_tool(args, schema, false)
}

/// Like `coerce_and_repair_args_tracked`, additionally enabling safety-stratified optional
/// numeric bound clamping strictly for `is_read_only` tools (never clamping required or mutating
/// parameters).
pub fn coerce_and_repair_args_for_tool(
    args: Value,
    schema: &Value,
    is_read_only: bool,
) -> (Value, bool) {
    let original = args.clone();
    let repaired = recover_raw_json_object(args);
    let coerced = coerce_value_to_schema(repaired, schema, 0, is_read_only);
    let changed = coerced != original;
    (coerced, changed)
}

/// Detects `{"_raw": "..."}` SSE fallback wrappers (or bare JSON strings) and runs a
/// deterministic single-pass state-machine JSON repair pass.
fn recover_raw_json_object(val: Value) -> Value {
    match &val {
        Value::Object(map) if map.len() == 1 => match map.get("_raw").and_then(Value::as_str) {
            Some(raw) => repair_json_value(raw)
                .filter(Value::is_object)
                .unwrap_or(val),
            None => val,
        },
        Value::String(raw) => repair_json_value(raw)
            .filter(Value::is_object)
            .unwrap_or(val),
        _ => val,
    }
}

/// Deterministic zero-regex JSON repair state machine:
/// - Strips optional markdown code fences (` ```json ... ``` `)
/// - Preserves SLM regex backslash escapes (`\s`, `\.`, `\w`, `\d`) by escaping them safely
/// - Repairs single-quoted JSON keys/strings and unquoted ASCII identifier keys
/// - Removes trailing commas immediately before `}` or `]` outside strings
/// - Closes unclosed quotes and unclosed `{` / `[` delimiters in LIFO stack order
/// - Recovers the first balanced JSON object when SLMs concatenate `{...}{...}`
pub fn repair_json_value(raw: &str) -> Option<Value> {
    let trimmed = strip_markdown_fence(raw.trim());
    if trimmed.is_empty() || trimmed.len() > TOOL_COERCE_MAX_JSON_REPAIR_BYTES {
        return None;
    }
    if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
        return Some(parsed);
    }

    let start_idx = trimmed.find(['{', '['])?;
    let candidate = &trimmed[start_idx..];

    let sanitized = balance_and_clean_json(candidate);
    if let Ok(val) = serde_json::from_str::<Value>(&sanitized) {
        return Some(val);
    }
    // Concatenated object/array recovery: e.g. `{"path":"a.rs"}{"path":"b.rs"}` or trailing prose.
    if let Some(first_balanced) = extract_first_balanced_span(&sanitized)
        && let Ok(val) = serde_json::from_str::<Value>(first_balanced)
    {
        return Some(val);
    }
    None
}

fn extract_first_balanced_span(input: &str) -> Option<&str> {
    let first = input.chars().next()?;
    let close_target = match first {
        '{' => '}',
        '[' => ']',
        _ => return None,
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if in_str {
            match (escaped, ch) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' | '[' => depth = depth.saturating_add(1),
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && ch == close_target {
                    return Some(&input[..idx + ch.len_utf8()]);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_markdown_fence(s: &str) -> &str {
    let Some(rest) = s.strip_prefix("```") else {
        return s;
    };
    let after_lang = match rest.find('\n') {
        Some(nl) => &rest[nl + 1..],
        None => rest,
    };
    let without_tail = after_lang
        .trim_end()
        .strip_suffix("```")
        .unwrap_or(after_lang);
    without_tail.trim()
}

fn is_valid_json_escape_char(c: char) -> bool {
    matches!(c, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u')
}

fn has_valid_hex4(chars: &[char], start: usize) -> bool {
    chars
        .get(start..start + 4)
        .is_some_and(|slice| slice.iter().all(|c| c.is_ascii_hexdigit()))
}

fn balance_and_clean_json(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(input.len() + 24);
    let mut stack: Vec<char> = Vec::with_capacity(16);
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];
        match (in_string, escaped, ch) {
            (Some(q), true, c) => {
                // Preserve valid RFC 8259 escapes; double-escape invalid SLM regex/path escapes
                // like `\s`, `\.`, `\w`, `\d`, `\'` so `serde_json` accepts them cleanly.
                let valid = match c {
                    'u' => has_valid_hex4(&chars, i + 1),
                    '\'' if q == '\'' => {
                        // Inside single-quoted strings converted to JSON `"..."`, `\'` becomes plain `'`.
                        out.pop();
                        out.push('\'');
                        escaped = false;
                        i += 1;
                        continue;
                    }
                    other => is_valid_json_escape_char(other),
                };
                if !valid {
                    out.push('\\');
                }
                out.push(c);
                escaped = false;
            }
            (Some(_), false, '\\') => {
                out.push('\\');
                escaped = true;
            }
            (Some(q), false, c) if c == q => {
                out.push('"');
                in_string = None;
            }
            (Some('\''), false, '"') => {
                out.push_str("\\\"");
            }
            (Some(_), false, '\n') => out.push_str("\\n"),
            (Some(_), false, '\r') => out.push_str("\\r"),
            (Some(_), false, '\t') => out.push_str("\\t"),
            (Some(_), false, c) => out.push(c),
            (None, _, '"' | '\'') => {
                out.push('"');
                in_string = Some(ch);
            }
            (None, _, '{') => {
                out.push('{');
                stack.push('}');
            }
            (None, _, '[') => {
                out.push('[');
                stack.push(']');
            }
            (None, _, '}' | ']') => {
                out.push(ch);
                if stack.last().copied() == Some(ch) {
                    stack.pop();
                }
            }
            (None, _, ',') => {
                // Skip trailing commas right before a closing `}` or `]` or EOF.
                let mut look = i + 1;
                while look < len && chars[look].is_whitespace() {
                    look += 1;
                }
                let is_trailing = look >= len || matches!(chars[look], '}' | ']');
                if !is_trailing {
                    out.push(',');
                }
            }
            (None, _, c) if c.is_ascii_alphabetic() || c == '_' => {
                // Read identifier token cleanly at boundary.
                let prev_ident =
                    i > 0 && (chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_');
                if prev_ident {
                    out.push(c);
                    i += 1;
                    continue;
                }
                let mut end = i + 1;
                while end < len
                    && (chars[end].is_ascii_alphanumeric() || matches!(chars[end], '_' | '-'))
                {
                    end += 1;
                }
                let mut look = end;
                while look < len && chars[look].is_whitespace() {
                    look += 1;
                }
                // Unquoted JSON object key: `{path: "src/main.rs"}` -> `{"path": "src/main.rs"}`.
                let is_unquoted_key = stack.last().copied() == Some('}')
                    && look < len
                    && chars[look] == ':';
                if is_unquoted_key {
                    out.push('"');
                    for &kc in &chars[i..end] {
                        out.push(kc);
                    }
                    out.push('"');
                    i = end;
                    continue;
                }
                // Deterministically repair Python boolean/null literals (`True`/`False`/`None`).
                const PYTHON_LITERAL_RULES: &[(&[char], &str)] = &[
                    (&['T', 'r', 'u', 'e'], "true"),
                    (&['F', 'a', 'l', 's', 'e'], "false"),
                    (&['N', 'o', 'n', 'e'], "null"),
                ];
                let matched_py = PYTHON_LITERAL_RULES
                    .iter()
                    .find_map(|&(pat, repl)| (chars.get(i..end) == Some(pat)).then_some(repl));
                match matched_py {
                    Some(replacement) => out.push_str(replacement),
                    None => {
                        for &tc in &chars[i..end] {
                            out.push(tc);
                        }
                    }
                }
                i = end;
                continue;
            }
            (None, _, c) => out.push(c),
        }
        i += 1;
    }

    if in_string.is_some() {
        if escaped {
            out.pop();
        }
        out.push('"');
    }
    while let Some(closer) = stack.pop() {
        out.push(closer);
    }
    out
}

fn schema_primary_type(schema: &Value) -> Option<&str> {
    match schema.get("type") {
        Some(Value::String(t)) => Some(t.as_str()),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null"),
        _ => match (schema.get("properties"), schema.get("items")) {
            (Some(_), _) => Some("object"),
            (_, Some(_)) => Some("array"),
            _ => None,
        },
    }
}

fn coerce_value_to_schema(val: Value, schema: &Value, depth: usize, is_read_only: bool) -> Value {
    if depth >= TOOL_COERCE_MAX_DEPTH {
        return val;
    }
    if val.is_null() {
        return val;
    }

    match schema_primary_type(schema) {
        Some("object") => coerce_object(val, schema, depth, is_read_only),
        Some("array") => coerce_array(val, schema, depth, is_read_only),
        Some("integer") => coerce_integer(val),
        Some("number") => coerce_number(val),
        Some("boolean") => coerce_boolean(val),
        Some("string") => coerce_string(val, schema),
        _ => val,
    }
}

fn schema_allows_null(schema: &Value) -> bool {
    match schema.get("type") {
        Some(Value::String(t)) => t == "null",
        Some(Value::Array(arr)) => arr.iter().any(|v| v.as_str() == Some("null")),
        _ => false,
    }
}

fn clamp_optional_read_only_number(val: Value, prop_schema: &Value) -> Value {
    let Value::Number(ref n) = val else {
        return val;
    };
    let min_v = prop_schema.get("minimum").and_then(Value::as_f64);
    let max_v = prop_schema.get("maximum").and_then(Value::as_f64);
    if min_v.is_none() && max_v.is_none() {
        return val;
    }
    let Some(cur) = n.as_f64() else {
        return val;
    };
    let mut clamped = cur;
    if let Some(lo) = min_v
        && clamped < lo
    {
        clamped = lo;
    }
    if let Some(hi) = max_v
        && clamped > hi
    {
        clamped = hi;
    }
    if (clamped - cur).abs() < f64::EPSILON {
        return val;
    }
    match schema_primary_type(prop_schema) {
        Some("integer") => float_to_exact_i64(clamped.round())
            .map(|i| Value::Number(Number::from(i)))
            .unwrap_or(val),
        _ => Number::from_f64(clamped)
            .map(Value::Number)
            .unwrap_or(val),
    }
}

const OPTIONAL_NULL_SENTINELS: &[&str] = &["", "none", "null", "nil", "undefined", "n/a"];

fn is_optional_null_sentinel_for_schema(raw: &str, prop_schema: &Value) -> bool {
    let trimmed = raw.trim();
    if !OPTIONAL_NULL_SENTINELS
        .iter()
        .any(|s| trimmed.eq_ignore_ascii_case(s))
    {
        return false;
    }
    match schema_primary_type(prop_schema) {
        // Non-string optional fields (`integer`, `number`, `boolean`, `array`, `object`)
        // cannot hold `"none"`/`"null"`/`""` — strip so defaults apply instead of failing schema validation.
        Some("integer" | "number" | "boolean" | "array" | "object") => true,
        // Enum string fields (e.g. `pty_action: [exec, send, close, list]`) strip null sentinels
        // strictly when the sentinel is not itself a valid enum variant.
        Some("string") => prop_schema
            .get("enum")
            .and_then(Value::as_array)
            .is_some_and(|variants| {
                !variants.is_empty()
                    && !variants
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|v| v.eq_ignore_ascii_case(trimmed))
            }),
        _ => false,
    }
}

fn coerce_object(val: Value, schema: &Value, depth: usize, is_read_only: bool) -> Value {
    let map = match val {
        Value::Object(m) => m,
        Value::String(ref raw) => match repair_json_value(raw) {
            Some(Value::Object(m)) => m,
            _ => return val,
        },
        other => return other,
    };

    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Value::Object(map);
    };
    let required: HashSet<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut out = Map::with_capacity(map.len());
    let existing_keys: HashSet<String> = map.keys().cloned().collect();

    for (raw_key, raw_val) in map {
        let canonical_key = resolve_schema_property_key(&raw_key, props, &existing_keys);
        let is_req = required.contains(canonical_key.as_str());
        // Strip explicit JSON `null` or string null-sentinels (`"none"`, `"null"`, `""`) for
        // optional non-nullable schema fields (common across open-weight models).
        if !is_req
            && let Some(ps) = props.get(&canonical_key)
        {
            if raw_val.is_null() && !schema_allows_null(ps) {
                continue;
            }
            if let Some(s) = raw_val.as_str()
                && is_optional_null_sentinel_for_schema(s, ps)
            {
                continue;
            }
        }
        let coerced = match props.get(&canonical_key) {
            Some(prop_schema) => {
                let c = coerce_value_to_schema(raw_val, prop_schema, depth + 1, is_read_only);
                match is_read_only && !is_req {
                    true => clamp_optional_read_only_number(c, prop_schema),
                    false => c,
                }
            }
            None => raw_val,
        };
        out.insert(canonical_key, coerced);
    }

    Value::Object(out)
}

/// Maps accidental `camelCase`, wrong-case, or declared parameter aliases (e.g. `startLine` ->
/// `start_line`, `file_path` -> `path`, `cmd` -> `command`) strictly to declared schema property
/// names when the canonical key is not already present.
fn resolve_schema_property_key(
    raw_key: &str,
    props: &Map<String, Value>,
    existing_keys: &HashSet<String>,
) -> String {
    if props.contains_key(raw_key) {
        return raw_key.to_string();
    }
    let snake = camel_to_snake(raw_key);
    if props.contains_key(&snake) && !existing_keys.contains(&snake) {
        return snake;
    }
    for prop_key in props.keys() {
        if prop_key.eq_ignore_ascii_case(raw_key) && !existing_keys.contains(prop_key) {
            return prop_key.clone();
        }
    }
    for &(alias, canonical) in TOOL_PARAM_KEY_ALIASES {
        if (raw_key.eq_ignore_ascii_case(alias) || snake == alias)
            && props.contains_key(canonical)
            && !existing_keys.contains(canonical)
        {
            return canonical.to_string();
        }
    }
    raw_key.to_string()
}

fn camel_to_snake(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    let mut prev_is_lower_or_digit = false;
    for ch in input.chars() {
        match ch {
            '-' => {
                out.push('_');
                prev_is_lower_or_digit = false;
            }
            c if c.is_ascii_uppercase() => {
                if prev_is_lower_or_digit && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
                prev_is_lower_or_digit = false;
            }
            c => {
                out.push(c);
                prev_is_lower_or_digit = c.is_ascii_lowercase() || c.is_ascii_digit();
            }
        }
    }
    out
}

fn coerce_array(val: Value, schema: &Value, depth: usize, is_read_only: bool) -> Value {
    let items_schema = schema.get("items");
    let raw_items = match val {
        Value::Array(arr) => arr,
        Value::String(ref raw) => match repair_json_value(raw) {
            Some(Value::Array(arr)) => arr,
            _ => match items_schema.and_then(schema_primary_type) {
                Some("string" | "integer" | "number" | "boolean") if !raw.trim().is_empty() => {
                    vec![Value::String(raw.clone())]
                }
                _ => return val,
            },
        },
        other @ (Value::Number(_) | Value::Bool(_) | Value::Object(_)) => vec![other],
        other => return other,
    };

    let coerced = match items_schema {
        Some(item_sch) => raw_items
            .into_iter()
            .map(|item| coerce_value_to_schema(item, item_sch, depth + 1, is_read_only))
            .collect(),
        None => raw_items,
    };
    Value::Array(coerced)
}

fn unwrap_singleton_array(val: Value) -> Value {
    match val {
        Value::Array(mut arr) if arr.len() == 1 => arr.pop().unwrap_or(Value::Null),
        other => other,
    }
}

fn float_to_exact_i64(f: f64) -> Option<i64> {
    match f.is_finite()
        && f.fract() == 0.0
        && f >= -COERCE_SAFE_INT_MAX_F64
        && f <= COERCE_SAFE_INT_MAX_F64
    {
        true => Some(f as i64),
        false => None,
    }
}

fn coerce_integer(val: Value) -> Value {
    let val = unwrap_singleton_array(val);
    match val {
        Value::Number(ref n) => match (n.as_i64(), n.as_u64(), n.as_f64().and_then(float_to_exact_i64)) {
            (Some(_), _, _) | (_, Some(_), _) => val,
            (None, None, Some(i)) => Value::Number(Number::from(i)),
            _ => val,
        },
        Value::String(ref s) => {
            let t = s.trim();
            if let Ok(i) = t.parse::<i64>() {
                return Value::Number(Number::from(i));
            }
            if let Ok(u) = t.parse::<u64>() {
                return Value::Number(Number::from(u));
            }
            if let Some(i) = t.parse::<f64>().ok().and_then(float_to_exact_i64) {
                return Value::Number(Number::from(i));
            }
            val
        }
        Value::Bool(b) => Value::Number(Number::from(match b {
            true => 1i64,
            false => 0i64,
        })),
        other => other,
    }
}

fn coerce_number(val: Value) -> Value {
    let val = unwrap_singleton_array(val);
    match val {
        Value::Number(_) => val,
        Value::String(ref s) => match s.trim().parse::<f64>().ok().and_then(Number::from_f64) {
            Some(n) => Value::Number(n),
            None => val,
        },
        Value::Bool(b) => Value::Number(Number::from(match b {
            true => 1i64,
            false => 0i64,
        })),
        other => other,
    }
}

fn coerce_boolean(val: Value) -> Value {
    let val = unwrap_singleton_array(val);
    match val {
        Value::Bool(_) => val,
        Value::String(ref s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Value::Bool(true),
            "false" | "0" | "no" | "off" => Value::Bool(false),
            _ => val,
        },
        Value::Number(ref n) => match n.as_i64() {
            Some(1) => Value::Bool(true),
            Some(0) => Value::Bool(false),
            _ => val,
        },
        other => other,
    }
}

fn normalize_enum_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in camel_to_snake(raw.trim()).chars() {
        match ch {
            ' ' | '-' => {
                if !out.ends_with('_') && !out.is_empty() {
                    out.push('_');
                }
            }
            c => out.push(c.to_ascii_lowercase()),
        }
    }
    out.trim_matches('_').to_string()
}

fn coerce_string(val: Value, schema: &Value) -> Value {
    let val = unwrap_singleton_array(val);
    let raw = match val {
        Value::String(s) => s,
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => return other,
    };

    if let Some(variants) = schema.get("enum").and_then(Value::as_array) {
        let trimmed = raw.trim();
        for variant in variants.iter().filter_map(Value::as_str) {
            if variant == trimmed {
                return Value::String(variant.to_string());
            }
        }
        for variant in variants.iter().filter_map(Value::as_str) {
            if variant.eq_ignore_ascii_case(trimmed) {
                return Value::String(variant.to_string());
            }
        }
        let norm = normalize_enum_ident(trimmed);
        if !norm.is_empty() {
            for variant in variants.iter().filter_map(Value::as_str) {
                if normalize_enum_ident(variant) == norm {
                    return Value::String(variant.to_string());
                }
            }
        }
    }

    Value::String(raw)
}

fn prop_priority_rank(name: &str) -> usize {
    TOOL_ARG_PREVIEW_PRIORITY_KEYS
        .iter()
        .position(|k| *k == name)
        .unwrap_or(usize::MAX)
}

fn truncate_schema_desc(raw: &str, max_chars: usize) -> String {
    let clean: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = clean.chars().count();
    match count <= max_chars {
        true => clean,
        false => {
            let head: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
            format!("{head}…")
        }
    }
}

fn format_schema_type_compact(prop: &Value, depth: usize) -> String {
    let ty = schema_primary_type(prop).unwrap_or("any");
    match ty {
        "array" => match prop.get("items") {
            Some(item_sch) if depth < 2 => {
                format!("array<{}>", format_schema_type_compact(item_sch, depth + 1))
            }
            _ => "array".to_string(),
        },
        "object" => match prop.get("properties").and_then(Value::as_object) {
            Some(sub_props) if !sub_props.is_empty() && depth < 2 => {
                let sub_req: HashSet<&str> = prop
                    .get("required")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let mut entries: Vec<(&str, &Value, bool)> = sub_props
                    .iter()
                    .map(|(k, v)| (k.as_str(), v, sub_req.contains(k.as_str())))
                    .collect();
                entries.sort_by(|a, b| {
                    b.2.cmp(&a.2)
                        .then_with(|| prop_priority_rank(a.0).cmp(&prop_priority_rank(b.0)))
                        .then_with(|| a.0.cmp(b.0))
                });
                let fields: Vec<String> = entries
                    .into_iter()
                    .map(|(k, v, r)| {
                        let star = match r {
                            true => "*",
                            false => "",
                        };
                        format!("{k}{star}:{}", format_schema_type_compact(v, depth + 1))
                    })
                    .collect();
                format!("{{{}}}", fields.join(", "))
            }
            _ => "object".to_string(),
        },
        other => other.to_string(),
    }
}

fn sample_value_for_prop(name: &str, prop: &Value) -> Value {
    if let Some(first_enum) = prop
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return first_enum.clone();
    }
    match schema_primary_type(prop) {
        Some("integer") => Value::Number(1.into()),
        Some("number") => Number::from_f64(1.0)
            .map(Value::Number)
            .unwrap_or(Value::Number(1.into())),
        Some("boolean") => Value::Bool(true),
        Some("array") => Value::Array(Vec::new()),
        Some("object") => Value::Object(Map::new()),
        _ => Value::String(format!("<{name}>")),
    }
}

/// Formats a compact, typed schema document for `tool_search` results — lossless for standard
/// tools (`<= TOOL_SEARCH_SCHEMA_MAX_DETAILED_PROPS`) and query-prioritized bounded rendering for
/// oversized external MCP schemas (e.g. 50–100 properties) while keeping `tools[]` KV-cache-frozen.
pub fn format_tool_search_schema_doc(spec: &ToolSpec) -> String {
    format_tool_search_schema_doc_for_query(spec, None)
}

/// Like `format_tool_search_schema_doc`, prioritizing optional properties whose names or
/// descriptions match `query` tokens when rendering oversized schemas (`> 24` properties).
pub fn format_tool_search_schema_doc_for_query(spec: &ToolSpec, query: Option<&str>) -> String {
    let Some(props) = spec.parameters.get("properties").and_then(Value::as_object) else {
        return format!(
            "  Example: `{TOOL_INVOKE_TOOL}({{\"tool\":\"{}\",\"args\":{{}}}})`",
            spec.name
        );
    };
    if props.is_empty() {
        return format!(
            "  Example: `{TOOL_INVOKE_TOOL}({{\"tool\":\"{}\",\"args\":{{}}}})`",
            spec.name
        );
    }

    let required: HashSet<&str> = spec
        .parameters
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let query_tokens: Vec<String> = query
        .map(split_ident_tokens)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t.len() >= 2)
        .collect();

    let mut ordered: Vec<(&str, &Value, bool, usize)> = props
        .iter()
        .map(|(k, v)| {
            let is_req = required.contains(k.as_str());
            let q_hits = match query_tokens.is_empty() {
                true => 0usize,
                false => {
                    let k_low = k.to_ascii_lowercase();
                    let d_low = v
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    query_tokens
                        .iter()
                        .filter(|qt| k_low.contains(qt.as_str()) || d_low.contains(qt.as_str()))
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

    let is_oversized = ordered.len() > zenko_core::TOOL_SEARCH_SCHEMA_MAX_DETAILED_PROPS;
    let mut lines: Vec<String> = Vec::with_capacity(ordered.len().min(32) + 2);
    let mut bare_optional: Vec<String> = Vec::new();
    let mut example_args = Map::new();
    let mut detailed_optional_shown = 0usize;

    for &(name, prop, is_req, _) in &ordered {
        if is_req || (example_args.is_empty() && name == "action") {
            example_args.insert(name.to_string(), sample_value_for_prop(name, prop));
        }
        let star = match is_req {
            true => "*",
            false => "",
        };
        let ty = format_schema_type_compact(prop, 0);
        let enum_hint = prop
            .get("enum")
            .and_then(Value::as_array)
            .filter(|vals| !vals.is_empty())
            .map(|vals| {
                let opts: Vec<&str> = vals.iter().filter_map(Value::as_str).collect();
                match opts.is_empty() {
                    true => String::new(),
                    false => format!(" [{}]", opts.join("|")),
                }
            })
            .unwrap_or_default();
        let desc = prop
            .get("description")
            .and_then(Value::as_str)
            .map(|d| truncate_schema_desc(d, TOOL_SEARCH_SCHEMA_MAX_DESC_CHARS))
            .filter(|d| !d.is_empty());

        let demote_to_compact_flag = !is_req
            && ((desc.is_none() && enum_hint.is_empty() && !ty.contains('{'))
                || (is_oversized
                    && detailed_optional_shown >= zenko_core::TOOL_SEARCH_SCHEMA_MAX_DETAILED_PROPS));
        if demote_to_compact_flag {
            bare_optional.push(format!("{name}:{ty}"));
        } else {
            if !is_req {
                detailed_optional_shown += 1;
            }
            let desc_suffix = match desc {
                Some(d) => format!(" — {d}"),
                None => String::new(),
            };
            lines.push(format!("    - `{name}{star}` ({ty}{enum_hint}){desc_suffix}"));
        }
    }
    if !bare_optional.is_empty() {
        let cap = zenko_core::TOOL_SEARCH_SCHEMA_MAX_INLINE_OPTIONAL_FLAGS;
        if is_oversized && bare_optional.len() > cap {
            let omitted = bare_optional.len() - cap;
            lines.push(format!(
                "    - optional flags: {} (+{omitted} more optional params)",
                bare_optional[..cap].join(", ")
            ));
        } else {
            lines.push(format!("    - optional flags: {}", bare_optional.join(", ")));
        }
    }
    let example_json = match zenko_core::lookup_tool_input_example(&spec.name) {
        Some(curated_args) => format!(r#"{{"tool":"{}","args":{curated_args}}}"#, spec.name),
        None => {
            if example_args.is_empty()
                && let Some(&(first_name, first_prop, _, _)) = ordered.first()
            {
                example_args.insert(
                    first_name.to_string(),
                    sample_value_for_prop(first_name, first_prop),
                );
            }
            serde_json::to_string(&serde_json::json!({
                "tool": spec.name,
                "args": Value::Object(example_args),
            }))
            .unwrap_or_else(|_| format!(r#"{{"tool":"{}","args":{{}}}}"#, spec.name))
        }
    };
    lines.push(format!("  Example: `{TOOL_INVOKE_TOOL}({example_json})`"));
    lines.join("\n")
}

/// Formats a compact 1-line parameter signature directly from `spec.parameters`
/// so validation failures immediately tell the LLM how to fix its call on the next turn.
pub fn format_compact_schema_hint(spec: &ToolSpec) -> String {
    format_compact_schema_hint_for_invocation(spec, false)
}

/// Like `format_compact_schema_hint`, wrapping the example call inside `invoke_tool`
/// when `via_invoke_proxy` is true so deferred-tool self-correction always uses the exact
/// callable proxy signature.
pub fn format_compact_schema_hint_for_invocation(
    spec: &ToolSpec,
    via_invoke_proxy: bool,
) -> String {
    let Some(props) = spec.parameters.get("properties").and_then(Value::as_object) else {
        return String::new();
    };
    if props.is_empty() {
        return String::new();
    }
    let required: HashSet<&str> = spec
        .parameters
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut ordered: Vec<(&str, &Value, bool)> = props
        .iter()
        .map(|(k, v)| (k.as_str(), v, required.contains(k.as_str())))
        .collect();
    // Required parameters first, then high-signal priority keys (`action`, `path`, `url`, `query`, ...), then alphabetical.
    ordered.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| prop_priority_rank(a.0).cmp(&prop_priority_rank(b.0)))
            .then_with(|| a.0.cmp(b.0))
    });

    let total = ordered.len();
    let shown: Vec<String> = ordered
        .into_iter()
        .take(TOOL_SCHEMA_HINT_MAX_PROPS)
        .map(|(name, prop, is_req)| {
            let star = match is_req {
                true => "*",
                false => "",
            };
            let ty = schema_primary_type(prop).unwrap_or("any");
            let max_enum = match is_req {
                true => TOOL_SCHEMA_HINT_MAX_ENUM_REQUIRED,
                false => TOOL_SCHEMA_HINT_MAX_ENUM_OPTIONAL,
            };
            let enum_hint = prop
                .get("enum")
                .and_then(Value::as_array)
                .filter(|vals| !vals.is_empty())
                .map(|vals| {
                    let opts: Vec<&str> = vals.iter().filter_map(Value::as_str).collect();
                    match opts.is_empty() {
                        true => String::new(),
                        false if opts.len() <= max_enum => format!("[{}]", opts.join("|")),
                        false => format!(
                            "[{}|+{}]",
                            opts[..max_enum].join("|"),
                            opts.len() - max_enum
                        ),
                    }
                })
                .unwrap_or_default();
            let item_hint = match ty {
                "array" => format_array_item_object_hint(prop),
                _ => String::new(),
            };
            format!("{name}{star}: {ty}{item_hint}{enum_hint}")
        })
        .collect();

    let more = match total > TOOL_SCHEMA_HINT_MAX_PROPS {
        true => format!(", +{} more", total - TOOL_SCHEMA_HINT_MAX_PROPS),
        false => String::new(),
    };
    let base = format!(
        "Expected params for `{}` (* = required): {}{more}",
        spec.name,
        shown.join(", ")
    );
    match (zenko_core::lookup_tool_input_example(&spec.name), via_invoke_proxy) {
        (Some(example), true) => format!(
            "{base}\nExample: `{TOOL_INVOKE_TOOL}`({{\"tool\":\"{}\",\"args\":{example}}})",
            spec.name
        ),
        (Some(example), false) => format!("{base}\nExample: `{}`({example})", spec.name),
        (None, _) => base,
    }
}

/// Renders a compact nested object signature (`[{id*, title*, status}]`) when an array
/// parameter declares object `items.properties`, eliminating second-turn schema guesswork.
fn format_array_item_object_hint(prop: &Value) -> String {
    let Some(items) = prop.get("items") else {
        return String::new();
    };
    let Some(item_props) = items.get("properties").and_then(Value::as_object) else {
        return String::new();
    };
    if item_props.is_empty() {
        return String::new();
    }
    let item_req: HashSet<&str> = items
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut keys: Vec<(&str, bool)> = item_props
        .keys()
        .map(|k| (k.as_str(), item_req.contains(k.as_str())))
        .collect();
    keys.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| prop_priority_rank(a.0).cmp(&prop_priority_rank(b.0)))
            .then_with(|| a.0.cmp(b.0))
    });
    let total = keys.len();
    let max_items = zenko_core::TOOL_SCHEMA_HINT_MAX_ITEM_PROPS;
    let shown: Vec<String> = keys
        .into_iter()
        .take(max_items)
        .map(|(k, req)| match req {
            true => format!("{k}*"),
            false => k.to_string(),
        })
        .collect();
    let extra = match total > max_items {
        true => format!(", +{}", total - max_items),
        false => String::new(),
    };
    format!("[{{{}{extra}}}]", shown.join(", "))
}

/// Pre-execution deterministic JSON Schema validator (runs AFTER `coerce_and_repair_args_for_tool`
/// and BEFORE ExecPolicy / HITL approvals / `tool.execute()`).
///
/// Catches missing required fields, type mismatches, invalid enum values, and unknown/misspelled
/// parameter keys with nearest-parameter Damerau-Levenshtein suggestions and compact schema hints.
pub fn validate_tool_arguments(spec: &ToolSpec, args: &Value) -> std::result::Result<(), String> {
    validate_tool_arguments_for_invocation(spec, args, false)
}

pub fn validate_tool_arguments_for_invocation(
    spec: &ToolSpec,
    args: &Value,
    via_invoke_proxy: bool,
) -> std::result::Result<(), String> {
    let schema = &spec.parameters;
    let Some(map) = args.as_object() else {
        return match schema_primary_type(schema) {
            Some("object") => {
                let hint = format_compact_schema_hint_for_invocation(spec, via_invoke_proxy);
                Err(format!(
                    "Schema validation failed for `{}`: expected JSON object arguments, got {}.\n{hint}",
                    spec.name,
                    json_value_kind(args)
                ))
            }
            _ => Ok(()),
        };
    };

    let props = schema.get("properties").and_then(Value::as_object);
    let mut issues: Vec<String> = Vec::new();

    // 1. Required fields
    if let Some(req_arr) = schema.get("required").and_then(Value::as_array) {
        for req_key in req_arr.iter().filter_map(Value::as_str) {
            let prop_schema = props.and_then(|p| p.get(req_key));
            let allow_null = prop_schema.is_some_and(schema_allows_null);
            match map.get(req_key) {
                None => issues.push(format!("missing required parameter `{req_key}`")),
                Some(Value::Null) if !allow_null => {
                    issues.push(format!("required parameter `{req_key}` cannot be null"))
                }
                _ => {}
            }
        }
    }

    // 2. Declared property types, enum membership & unknown/misspelled top-level keys
    if let Some(props_map) = props
        && !props_map.is_empty()
    {
        let allow_additional =
            schema.get("additionalProperties") == Some(&Value::Bool(true));
        let prop_names: Vec<&str> = props_map.keys().map(String::as_str).collect();

        for (k, v) in map {
            match props_map.get(k) {
                Some(prop_schema) => {
                    if v.is_null() {
                        if !schema_allows_null(prop_schema) {
                            issues.push(format!("parameter `{k}` cannot be null"));
                        }
                        continue;
                    }
                    if let Some(expected_ty) = schema_primary_type(prop_schema)
                        && !value_matches_schema_type(v, expected_ty)
                    {
                        issues.push(format!(
                            "parameter `{k}` expected {expected_ty}, got {}",
                            json_value_kind(v)
                        ));
                        continue;
                    }
                    if let Some(variants) = prop_schema.get("enum").and_then(Value::as_array)
                        && let Some(actual_str) = v.as_str()
                    {
                        let str_variants: Vec<&str> =
                            variants.iter().filter_map(Value::as_str).collect();
                        if !str_variants.is_empty() && !str_variants.contains(&actual_str) {
                            let shown: Vec<&str> = str_variants.iter().take(10).copied().collect();
                            let suffix = match str_variants.len() > 10 {
                                true => format!(" (+{} more)", str_variants.len() - 10),
                                false => String::new(),
                            };
                            issues.push(format!(
                                "parameter `{k}` has invalid value `{actual_str}`; allowed: [{}]{suffix}",
                                shown.join(", ")
                            ));
                        }
                    }
                    // Safety-stratified numeric range guard: optional read-only params were
                    // already soft-clamped by `coerce_and_repair_args_for_tool`; any remaining
                    // out-of-range value is either required or on a mutating/financial tool and
                    // MUST fail loudly rather than silently executing.
                    if let Some(num_val) = v.as_f64() {
                        if let Some(min_v) = prop_schema.get("minimum").and_then(Value::as_f64)
                            && num_val < min_v
                        {
                            issues.push(format!(
                                "parameter `{k}` value {num_val} is below minimum {min_v}"
                            ));
                        }
                        if let Some(ex_min) =
                            prop_schema.get("exclusiveMinimum").and_then(Value::as_f64)
                            && num_val <= ex_min
                        {
                            issues.push(format!(
                                "parameter `{k}` value {num_val} must be strictly greater than {ex_min}"
                            ));
                        }
                        if let Some(max_v) = prop_schema.get("maximum").and_then(Value::as_f64)
                            && num_val > max_v
                        {
                            issues.push(format!(
                                "parameter `{k}` value {num_val} exceeds maximum {max_v}"
                            ));
                        }
                        if let Some(ex_max) =
                            prop_schema.get("exclusiveMaximum").and_then(Value::as_f64)
                            && num_val >= ex_max
                        {
                            issues.push(format!(
                                "parameter `{k}` value {num_val} must be strictly less than {ex_max}"
                            ));
                        }
                    }
                }
                None if !allow_additional
                    && !TOOL_VALIDATOR_ALLOWED_META_KEYS.contains(&k.as_str()) =>
                {
                    let suggestion = suggest_similar_tools(k, &prop_names, 2);
                    match suggestion.is_empty() {
                        true => issues.push(format!("unknown parameter `{k}`")),
                        false => issues.push(format!(
                            "unknown parameter `{k}` (did you mean `{}`?)",
                            suggestion.join("` or `")
                        )),
                    }
                }
                None => {}
            }
        }
    }

    if issues.is_empty() {
        return Ok(());
    }
    let hint = format_compact_schema_hint_for_invocation(spec, via_invoke_proxy);
    let body = format!(
        "Schema validation failed for `{}`:\n- {}",
        spec.name,
        issues.join("\n- ")
    );
    match hint.is_empty() {
        true => Err(body),
        false => Err(format!("{body}\n{hint}")),
    }
}

fn json_value_kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn value_matches_schema_type(v: &Value, expected: &str) -> bool {
    match expected {
        "string" => v.is_string(),
        "integer" => v.as_i64().is_some()
            || v.as_u64().is_some()
            || v.as_f64().and_then(float_to_exact_i64).is_some(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => true,
    }
}

/// Deterministic zero-regex fuzzy matcher combining token overlap, substring boost, and
/// Damerau-Levenshtein distance over permitted tool names.
pub fn suggest_similar_tools(query: &str, candidates: &[&str], max_results: usize) -> Vec<String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() || candidates.is_empty() || max_results == 0 {
        return Vec::new();
    }
    let q_tokens = split_ident_tokens(&q);

    let mut scored: Vec<(f64, &str)> = candidates
        .iter()
        .filter_map(|&cand| {
            let c = cand.to_ascii_lowercase();
            let dist = damerau_levenshtein(&q, &c);
            let max_len = q.len().max(c.len()).max(1) as f64;
            let edit_sim = 1.0 - (dist as f64 / max_len);

            let c_tokens = split_ident_tokens(&c);
            let shared = q_tokens
                .iter()
                .filter(|qt| {
                    c_tokens
                        .iter()
                        .any(|ct| ct == *qt || ct.starts_with(qt.as_str()) || qt.starts_with(ct.as_str()))
                })
                .count();
            let union = (q_tokens.len() + c_tokens.len()).saturating_sub(shared).max(1);
            let tok_sim = shared as f64 / union as f64;

            let substr_bonus = match c.contains(&q) || q.contains(&c) {
                true => TOOL_FUZZY_SUBSTR_BONUS,
                false => 0.0,
            };
            let score =
                edit_sim * TOOL_FUZZY_EDIT_WEIGHT + tok_sim * TOOL_FUZZY_TOKEN_WEIGHT + substr_bonus;
            match score >= TOOL_FUZZY_MIN_SCORE {
                true => Some((score, cand)),
                false => None,
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(max_results)
        .map(|(_, name)| name.to_string())
        .collect()
}

fn split_ident_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        match ch.is_ascii_alphanumeric() {
            true => cur.push(ch.to_ascii_lowercase()),
            false => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut d = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in d.iter_mut().enumerate().take(m + 1) {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate().take(n + 1) {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = match a_chars[i - 1] == b_chars[j - 1] {
                true => 0,
                false => 1,
            };
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1
                && j > 1
                && a_chars[i - 1] == b_chars[j - 2]
                && a_chars[i - 2] == b_chars[j - 1]
            {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[m][n]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::RiskLevel;

    #[test]
    fn repairs_raw_fenced_and_truncated_json_objects() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "start_line": { "type": "integer" },
                "include_hidden": { "type": "boolean" },
                "sort": { "type": "string", "enum": ["mtime", "path"] }
            },
            "required": ["path"]
        });

        let raw = json!({
            "_raw": "```json\n{\"path\": \"src/main.rs\", \"startLine\": \"42\", \"include_hidden\": \"true\", \"sort\": \"MTIME\",}\n```"
        });
        let fixed = coerce_and_repair_args(raw, &schema);
        assert_eq!(fixed["path"], json!("src/main.rs"));
        assert_eq!(fixed["start_line"], json!(42));
        assert_eq!(fixed["include_hidden"], json!(true));
        assert_eq!(fixed["sort"], json!("mtime"));

        let unclosed = json!({ "_raw": "{\"path\": \"Cargo.toml\", \"start_line\": \"10\"" });
        let fixed_unclosed = coerce_and_repair_args(unclosed, &schema);
        assert_eq!(fixed_unclosed["path"], json!("Cargo.toml"));
        assert_eq!(fixed_unclosed["start_line"], json!(10));

        // Out-of-range huge float must NEVER silently saturate to i64::MAX
        let huge = coerce_and_repair_args(json!({ "start_line": "1e30" }), &schema);
        assert_eq!(huge["start_line"], json!("1e30"));
    }

    #[test]
    fn coerces_nested_arrays_and_scalar_lifts() {
        let schema = json!({
            "type": "object",
            "properties": {
                "names": { "type": "array", "items": { "type": "string" } },
                "ranges": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "start_line": { "type": "integer" },
                            "end_line": { "type": "integer" }
                        }
                    }
                }
            }
        });
        let input = json!({
            "names": "git_tool",
            "ranges": "[{\"startLine\": \"1\", \"endLine\": \"20\"}]"
        });
        let coerced = coerce_and_repair_args(input, &schema);
        assert_eq!(coerced["names"], json!(["git_tool"]));
        assert_eq!(coerced["ranges"][0]["start_line"], json!(1));
        assert_eq!(coerced["ranges"][0]["end_line"], json!(20));
    }

    #[test]
    fn fuzzy_suggests_closest_permitted_tools_and_formats_schema_hint() {
        let candidates = [
            "read_file",
            "hash_edit",
            "apply_patch",
            "code_search",
            "glob_find",
            "git_tool",
        ];
        let hits = suggest_similar_tools("readfile", &candidates, 3);
        assert_eq!(hits.first().map(String::as_str), Some("read_file"));

        let hits2 = suggest_similar_tools("hashedit", &candidates, 3);
        assert_eq!(hits2.first().map(String::as_str), Some("hash_edit"));

        let spec = ToolSpec {
            name: "glob_find".into(),
            description: "glob".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "sort": { "type": "string", "enum": ["mtime", "path"] }
                },
                "required": ["pattern"]
            }),
            risk: RiskLevel::Safe,
        };
        let hint = format_compact_schema_hint(&spec);
        assert!(hint.contains("pattern*: string"), "hint={hint}");
        assert!(hint.contains("sort: string[mtime|path]"), "hint={hint}");

        let mem_spec = ToolSpec {
            name: "memory_tool".into(),
            description: "mem".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": zenko_core::MEMORY_TOOL_ACTIONS }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        };
        let mem_hint = format_compact_schema_hint(&mem_spec);
        assert!(
            mem_hint.contains("action*: string[search|add_entry|update_entry|"),
            "mem_hint={mem_hint}"
        );
    }

    #[test]
    fn coerce_and_repair_args_tracked_flags_modifications_accurately() {
        let schema = json!({
            "type": "object",
            "properties": {
                "start_line": { "type": "integer" },
                "path": { "type": "string" }
            }
        });
        let (clean, changed_clean) = coerce_and_repair_args_tracked(
            json!({ "path": "src/main.rs", "start_line": 12 }),
            &schema,
        );
        assert!(!changed_clean);
        assert_eq!(clean["start_line"], json!(12));

        let (repaired, changed_repaired) = coerce_and_repair_args_tracked(
            json!({ "path": "src/main.rs", "startLine": "42" }),
            &schema,
        );
        assert!(changed_repaired);
        assert_eq!(repaired["start_line"], json!(42));

        let (from_raw, changed_raw) = coerce_and_repair_args_tracked(
            json!({ "_raw": "{\"path\": \"lib.rs\", \"start_line\": 7,}" }),
            &schema,
        );
        assert!(changed_raw);
        assert_eq!(from_raw["path"], json!("lib.rs"));
    }

    #[test]
    fn universal_coercion_handles_python_literals_nulls_aliases_enums_and_lossless_docs() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Workspace file path" },
                "status": { "type": "string", "enum": ["pending", "in_progress", "done"] },
                "notes": { "type": "string" },
                "dry_run": { "type": "boolean" }
            },
            "required": ["path"]
        });

        let (repaired, changed) = coerce_and_repair_args_tracked(
            json!({ "_raw": "{\"file_path\": \"src/app.rs\", \"status\": \"in-progress\", \"notes\": None, \"dry_run\": True}" }),
            &schema,
        );
        assert!(changed);
        assert_eq!(repaired["path"], json!("src/app.rs"));
        assert_eq!(repaired["status"], json!("in_progress"));
        assert!(repaired.get("notes").is_none(), "optional null key must be stripped");
        assert_eq!(repaired["dry_run"], json!(true));

        let camel_enum = coerce_and_repair_args(
            json!({ "path": "a.rs", "status": "inProgress" }),
            &schema,
        );
        assert_eq!(camel_enum["status"], json!("in_progress"));

        // Lossless `format_tool_search_schema_doc` shows ALL properties + nested shapes + invoke_tool example
        let big_spec = ToolSpec {
            name: "demo_mega".into(),
            description: "Demo tool with 12 props".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["run", "inspect"], "description": "Operation mode" },
                    "z_last_prop": { "type": "string", "description": "Twelfth property must not be truncated" },
                    "stages": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "retries": { "type": "integer" }
                            },
                            "required": ["name"]
                        }
                    },
                    "p1": { "type": "string" }, "p2": { "type": "string" }, "p3": { "type": "string" },
                    "p4": { "type": "string" }, "p5": { "type": "string" }, "p6": { "type": "string" },
                    "p7": { "type": "string" }, "p8": { "type": "string" }, "p9": { "type": "string" }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        };
        let doc = format_tool_search_schema_doc(&big_spec);
        assert!(doc.contains("z_last_prop"), "lossless doc must never hide 12th prop: {doc}");
        assert!(doc.contains("name*:string"), "lossless doc must render nested item shape: {doc}");
        assert!(doc.contains("Example: `invoke_tool("), "must include canonical invoke_tool example: {doc}");
    }

    #[test]
    fn curated_tool_input_examples_are_valid_json_objects_and_render_in_docs_and_hints() {
        assert!(!zenko_core::TOOL_INPUT_EXAMPLES.is_empty());
        for &(name, example) in zenko_core::TOOL_INPUT_EXAMPLES {
            let parsed: serde_json::Value = serde_json::from_str(example)
                .unwrap_or_else(|e| panic!("invalid JSON example for {name}: {e} ({example})"));
            assert!(
                parsed.is_object(),
                "example for {name} must be a JSON object, got: {parsed}"
            );
            assert_eq!(
                zenko_core::lookup_tool_input_example(name),
                Some(example),
                "lookup_tool_input_example failed for {name}"
            );
        }

        let git_spec = ToolSpec {
            name: zenko_core::TOOL_GIT.into(),
            description: "Git status/diff/log".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "diff", "log"] },
                    "limit": { "type": "integer" }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        };
        let search_doc = format_tool_search_schema_doc(&git_spec);
        assert!(
            search_doc.contains(r#""args":{"action":"log","limit":5}"#),
            "search doc must prefer curated example: {search_doc}"
        );
        let compact_hint = format_compact_schema_hint(&git_spec);
        assert!(
            compact_hint.contains(r#"Example: `git_tool`({"action":"log","limit":5})"#),
            "compact hint must append curated example: {compact_hint}"
        );
    }

    #[test]
    fn singleton_unwrap_safety_stratified_clamping_and_pre_exec_validator() {
        let spec = ToolSpec {
            name: "read_file".into(),
            description: "Read file lines".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "mode": { "type": "string", "enum": ["full", "outline", "l0"] },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "required": ["path"]
            }),
            risk: RiskLevel::Safe,
        };

        // Singleton-array unwrapping + safety-stratified clamping on optional read_only param
        let (coerced_ro, changed) = coerce_and_repair_args_for_tool(
            json!({ "path": ["src/main.rs"], "limit": [999] }),
            &spec.parameters,
            true,
        );
        assert!(changed);
        assert_eq!(coerced_ro["path"], json!("src/main.rs"));
        assert_eq!(coerced_ro["limit"], json!(200));
        assert!(validate_tool_arguments(&spec, &coerced_ro).is_ok());

        // Non-read-only tool MUST NOT silently clamp numeric bounds
        let (coerced_mut, _) = coerce_and_repair_args_for_tool(
            json!({ "path": "src/main.rs", "limit": 999 }),
            &spec.parameters,
            false,
        );
        assert_eq!(coerced_mut["limit"], json!(999));

        // Router meta-key `raw: true` passes validator cleanly
        assert!(validate_tool_arguments(&spec, &json!({ "path": "a.rs", "raw": true })).is_ok());

        // Missing required param, bad enum, wrong type, and misspelled unknown key produce crisp feedback
        let err = validate_tool_arguments(
            &spec,
            &json!({ "mode": "bogus", "limit": "not_a_number", "limt": 10 }),
        )
        .expect_err("must reject invalid schema args");
        assert!(err.contains("missing required parameter `path`"), "{err}");
        assert!(err.contains("invalid value `bogus`"), "{err}");
        assert!(err.contains("expected integer"), "{err}");
        assert!(err.contains("did you mean `limit`"), "{err}");
    }

    #[test]
    fn tool_search_schema_doc_bounds_giant_mcp_tools_and_prioritizes_query_matches() {
        let mut props = serde_json::Map::new();
        props.insert(
            "repo".into(),
            json!({ "type": "string", "description": "Repository slug" }),
        );
        for i in 0..55 {
            props.insert(
                format!("opt_field_{i:02}"),
                json!({ "type": "string", "description": format!("Optional config parameter {i}") }),
            );
        }
        props.insert(
            "z_webhook_secret".into(),
            json!({ "type": "string", "description": "Signing secret for webhook verification" }),
        );
        let giant_spec = ToolSpec {
            name: "mcp__github__configure_repo".into(),
            description: "Configure repository settings".into(),
            parameters: json!({
                "type": "object",
                "properties": props,
                "required": ["repo"]
            }),
            risk: RiskLevel::Safe,
        };

        let doc = format_tool_search_schema_doc_for_query(&giant_spec, Some("webhook signing"));
        assert!(doc.contains("`repo*`"), "required prop must appear: {doc}");
        assert!(
            doc.contains("`z_webhook_secret`"),
            "query-matching optional prop must be promoted into detailed section: {doc}"
        );
        assert!(
            doc.contains("optional flags:") && doc.contains("more optional params"),
            "oversized MCP tool must compact overflow optional flags: {doc}"
        );
        let detailed_lines = doc
            .lines()
            .filter(|l| l.trim_start().starts_with("- `"))
            .count();
        assert!(
            detailed_lines <= zenko_core::TOOL_SEARCH_SCHEMA_MAX_DETAILED_PROPS + 2,
            "detailed property lines ({detailed_lines}) must stay bounded:\n{doc}"
        );
    }

    #[test]
    fn safety_stratified_canonicalizer_clamps_optional_readonly_but_rejects_mutating_overflow() {
        let read_spec = ToolSpec {
            name: "list_logs".into(),
            description: "List log lines".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                }
            }),
            risk: RiskLevel::Safe,
        };
        let (coerced_ro, _) =
            coerce_and_repair_args_for_tool(json!({ "limit": [500] }), &read_spec.parameters, true);
        assert_eq!(coerced_ro["limit"], json!(100));
        assert!(validate_tool_arguments(&read_spec, &coerced_ro).is_ok());

        let refund_spec = ToolSpec {
            name: "refund_order".into(),
            description: "Refund a customer order".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "amount_cents": { "type": "integer", "minimum": 1, "maximum": 5000 }
                },
                "required": ["amount_cents"]
            }),
            risk: RiskLevel::Dangerous,
        };
        let (coerced_mut, _) = coerce_and_repair_args_for_tool(
            json!({ "amount_cents": [99999] }),
            &refund_spec.parameters,
            false,
        );
        assert_eq!(coerced_mut["amount_cents"], json!(99999));
        let err = validate_tool_arguments(&refund_spec, &coerced_mut)
            .expect_err("mutating out-of-range amount must fail loudly");
        assert!(err.contains("exceeds maximum 5000"), "{err}");
    }

    #[test]
    fn plan_update_aliases_coerce_cleanly_and_schema_hints_include_array_item_keys() {
        let plan_spec = ToolSpec {
            name: zenko_core::TOOL_PLAN_UPDATE.into(),
            description: "Update plan".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "goal": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "title": { "type": "string" },
                                "status": { "type": "string" }
                            },
                            "required": ["id", "title"]
                        }
                    }
                },
                "required": ["steps"]
            }),
            risk: RiskLevel::Safe,
        };
        let raw = json!({
            "plan": [
                { "step": "Generate mesh", "status": "in_progress" },
                { "task": "Verify GLB", "status": "pending" }
            ]
        });
        let (coerced, changed) = coerce_and_repair_args_tracked(raw, &plan_spec.parameters);
        assert!(changed);
        assert_eq!(coerced["steps"][0]["title"], json!("Generate mesh"));
        assert_eq!(coerced["steps"][1]["title"], json!("Verify GLB"));
        assert!(validate_tool_arguments(&plan_spec, &coerced).is_ok());

        let err = validate_tool_arguments(&plan_spec, &json!({})).expect_err("missing steps");
        assert!(
            err.contains("steps*: array[{id*, title*, status}]"),
            "array-of-object hint should surface item keys: {err}"
        );
        assert!(err.contains("Example:"), "plan_update example should be included: {err}");
    }

    #[test]
    fn optional_null_sentinels_are_stripped_for_non_string_and_enum_params() {
        let spec = ToolSpec {
            name: "shell_exec".into(),
            description: "Run shell command".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "auto_background_after_secs": { "type": "integer" },
                    "wait_ms": { "type": "integer" },
                    "pty_action": { "type": "string", "enum": ["exec", "send", "close", "list"] },
                    "session": { "type": "string" }
                },
                "required": ["command"]
            }),
            risk: RiskLevel::Safe,
        };
        let raw = json!({
            "command": "echo ok",
            "auto_background_after_secs": "none",
            "wait_ms": "null",
            "pty_action": "none"
        });
        let (coerced, changed) = coerce_and_repair_args_tracked(raw, &spec.parameters);
        assert!(changed);
        assert!(coerced.get("auto_background_after_secs").is_none());
        assert!(coerced.get("wait_ms").is_none());
        assert!(coerced.get("pty_action").is_none());
        assert!(validate_tool_arguments(&spec, &coerced).is_ok());
    }

    #[test]
    fn repairs_slm_regex_escapes_single_quotes_unquoted_keys_and_concatenated_json() {
        let regex_raw = r#"{"query": "SELECT\s+.*\.\w+\d+", "path": "src/db.rs",}"#;
        let v1 = repair_json_value(regex_raw).expect("regex escapes must repair");
        assert_eq!(v1["query"], json!(r"SELECT\s+.*\.\w+\d+"));
        assert_eq!(v1["path"], json!("src/db.rs"));

        let single_and_unquoted = "{path: 'src/math.rs', limit: 20, flag: True}";
        let v2 = repair_json_value(single_and_unquoted).expect("single quotes + unquoted keys");
        assert_eq!(v2["path"], json!("src/math.rs"));
        assert_eq!(v2["limit"], json!(20));
        assert_eq!(v2["flag"], json!(true));

        let concat = r#"{"path":"src/a.rs"}{"path":"src/b.rs"}"#;
        let v3 = repair_json_value(concat).expect("first object from concatenated json");
        assert_eq!(v3["path"], json!("src/a.rs"));
    }
}
