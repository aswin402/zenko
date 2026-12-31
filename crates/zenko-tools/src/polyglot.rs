//! Universal zero-regex Polyglot Tool-Call Fallback Parser.
//!
//! Applies Postel's Law (from `tool-lattice` / Hammer / Qwen3 / Hermes / Mistral / MiniMax):
//! when a model (especially 1.2B–32B SLMs or reasoning models) emits structured tool-call
//! markup in assistant text instead of native provider tool-call slots, deterministically
//! extract executable `ToolCall`s and strip the markup from prose — avoiding wasted retry turns.
//!
//! Supported formats (strictly outside markdown fenced code blocks):
//! 1. `<tool_call>{...}</tool_call>` (Qwen2.5 / Hermes JSON) & `<tool_call><function=...></tool_call>`
//! 2. `<function=name><parameter=k>v</parameter></function>` (Qwen3-Coder XML)
//! 3. `<minimax:tool_call>...</minimax:tool_call>`, `]<]minimax[>[...`, `<invoke name="...">` (MiniMax / XML)
//! 4. `[TOOL_CALLS] [...]` (Mistral / Devstral)
//! 5. `<|tool_call_start|>[tool(k="v")]<|tool_call_end|>` (LFM / Pythonic SLMs)

use serde_json::{Map, Number, Value, json};
use zenko_core::{
    POLYGLOT_GEMMA4_CALL_MARKER, POLYGLOT_GEMMA4_CLOSE_MARKER, POLYGLOT_LLAMA3_PYTHON_MARKER,
    POLYGLOT_MINIMAX_BRACKET_MARKER, POLYGLOT_MISTRAL_MARKER, POLYGLOT_TAG_MINIMAX,
    POLYGLOT_TAG_PYTHONIC, POLYGLOT_TAG_TOOL_CALL, POLYGLOT_TOOL_CALL_MAX_EXTRACTED,
    POLYGLOT_TOOL_IDENT_MAX_LEN, POLYGLOT_XML_ENTITY_MAP, ToolCall,
};

use crate::coerce::repair_json_value;

#[derive(Debug, Clone, Default)]
pub struct PolyglotExtraction {
    pub calls: Vec<ToolCall>,
    pub cleaned_text: String,
}

#[derive(Debug, Clone)]
struct SpanCall {
    start: usize,
    end: usize,
    calls: Vec<(String, Value)>,
}

/// Deterministically extracts structured tool calls embedded in assistant text while ignoring
/// markdown fenced code blocks (` ``` ` / `~~~`) so documentation examples are never executed.
pub fn extract_polyglot_tool_calls(text: &str) -> PolyglotExtraction {
    extract_polyglot_tool_calls_with_registry(text, |_| false)
}

/// Registry-aware Polyglot Tool-Call Extractor: runs all structured envelope extractors
/// (`<tool_call>`, Qwen3 XML, MiniMax, Mistral `[TOOL_CALLS]`, LFM `<|tool_call_start|>`,
/// Gemma-4 `<|call>call:fn{...}<|call|>`, Llama-3 `<|python_tag|>`, plus EOF-truncated tags),
/// and when none matched, safely rescues bare JSON envelopes (`{"tool":"...","path":"..."}`),
/// bare Pythonic `tool(k="v")`, and hybrid `tool({...})` strictly gated by `is_known_tool`.
pub fn extract_polyglot_tool_calls_with_registry<F>(
    text: &str,
    is_known_tool: F,
) -> PolyglotExtraction
where
    F: Fn(&str) -> bool,
{
    if text.trim().is_empty() {
        return PolyglotExtraction {
            calls: Vec::new(),
            cleaned_text: text.to_string(),
        };
    }

    let fenced_ranges = find_fenced_code_ranges(text);
    let mut spans: Vec<SpanCall> = Vec::new();

    let xml_envelopes: &[((&str, &str), fn(&str) -> Vec<(String, Value)>)] = &[
        (POLYGLOT_TAG_TOOL_CALL, parse_tool_call_body),
        (POLYGLOT_TAG_MINIMAX, parse_invoke_xml_body),
        (POLYGLOT_TAG_PYTHONIC, parse_pythonic_batch_body),
    ];
    for &((open_tag, close_tag), parser) in xml_envelopes {
        collect_xml_tag_spans(text, open_tag, close_tag, &fenced_ranges, &mut spans, parser);
    }
    collect_gemma4_call_spans(text, &fenced_ranges, &mut spans);
    collect_llama3_python_spans(text, &fenced_ranges, &mut spans);
    collect_minimax_bracket_spans(text, &fenced_ranges, &mut spans);
    collect_qwen3_function_spans(text, &fenced_ranges, &mut spans);
    collect_standalone_invoke_spans(text, &fenced_ranges, &mut spans);
    collect_mistral_tool_calls_spans(text, &fenced_ranges, &mut spans);

    if spans.is_empty() {
        collect_bare_registered_json_spans(text, &fenced_ranges, &is_known_tool, &mut spans);
    }
    if spans.is_empty() {
        collect_bare_registered_call_spans(text, &fenced_ranges, &is_known_tool, &mut spans);
    }

    if spans.is_empty() {
        return PolyglotExtraction {
            calls: Vec::new(),
            cleaned_text: text.to_string(),
        };
    }

    // Sort spans by start offset (longer outer wrapper wins on equal start) and drop overlaps.
    spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.end.cmp(&a.end)));
    let mut non_overlapping: Vec<SpanCall> = Vec::with_capacity(spans.len());
    let mut cursor = 0usize;
    for span in spans {
        if span.start >= cursor && !span.calls.is_empty() {
            cursor = span.end;
            non_overlapping.push(span);
        }
    }

    let mut calls = Vec::new();
    let mut cleaned = String::with_capacity(text.len());
    let mut pos = 0usize;
    for span in non_overlapping {
        if span.start > pos {
            cleaned.push_str(&text[pos..span.start]);
        }
        pos = span.end;
        for (name, args) in span.calls {
            if calls.len() >= POLYGLOT_TOOL_CALL_MAX_EXTRACTED {
                break;
            }
            let idx = calls.len();
            calls.push(ToolCall::new(format!("polyglot_{idx}"), name, args));
        }
    }
    if pos < text.len() {
        cleaned.push_str(&text[pos..]);
    }

    PolyglotExtraction {
        calls,
        cleaned_text: cleaned.trim().to_string(),
    }
}

fn find_fenced_code_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut open_fence: Option<(usize, char, usize)> = None;
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence_char = match trimmed.as_bytes().first() {
            Some(b'`') => Some('`'),
            Some(b'~') => Some('~'),
            _ => None,
        };
        if let Some(ch) = fence_char {
            let count = trimmed.chars().take_while(|&c| c == ch).count();
            if count >= 3 {
                match open_fence {
                    None => open_fence = Some((offset, ch, count)),
                    Some((start, open_ch, open_count))
                        if ch == open_ch
                            && count >= open_count
                            && trimmed[count..].trim().is_empty() =>
                    {
                        ranges.push((start, offset + line.len()));
                        open_fence = None;
                    }
                    _ => {}
                }
            }
        }
        offset += line.len();
    }
    if let Some((start, _, _)) = open_fence {
        ranges.push((start, text.len()));
    }
    ranges
}

fn is_inside_fenced(offset: usize, fenced: &[(usize, usize)]) -> bool {
    fenced.iter().any(|&(s, e)| offset >= s && offset < e)
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() || from >= haystack.len() {
        return None;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len().saturating_sub(from) {
        return None;
    }
    for i in from..=(h.len() - n.len()) {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

fn collect_xml_tag_spans<F>(
    text: &str,
    open_tag: &str,
    close_tag: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
    parser: F,
) where
    F: Fn(&str) -> Vec<(String, Value)>,
{
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, open_tag, search_from) {
        let body_start = start + open_tag.len();
        if is_inside_fenced(start, fenced) {
            search_from = body_start;
            continue;
        }
        let (close_idx, end) = match find_ascii_ci(text, close_tag, body_start) {
            Some(idx) => (idx, idx + close_tag.len()),
            // Rescue EOF-truncated SLM tool calls (e.g. `<tool_call>{"name":"read_file",...`
            // cut off at `max_tokens` right before `</tool_call>`).
            None => (text.len(), text.len()),
        };
        let body = &text[body_start..close_idx];
        let parsed = parser(body);
        if !parsed.is_empty() {
            out.push(SpanCall {
                start,
                end,
                calls: parsed,
            });
        }
        if end >= text.len() {
            break;
        }
        search_from = end;
    }
}

/// Parses Gemma-4 native `<|call>call:tool_name{k:v}<|call|>` (or JSON object after name).
fn collect_gemma4_call_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, POLYGLOT_GEMMA4_CALL_MARKER, search_from) {
        let after = start + POLYGLOT_GEMMA4_CALL_MARKER.len();
        if is_inside_fenced(start, fenced) {
            search_from = after;
            continue;
        }
        let (close_idx, end) = match find_ascii_ci(text, POLYGLOT_GEMMA4_CLOSE_MARKER, after) {
            Some(idx) => (idx, idx + POLYGLOT_GEMMA4_CLOSE_MARKER.len()),
            None => (text.len(), text.len()),
        };
        let body = text[after..close_idx].trim();
        if let Some(brace) = body.find('{') {
            let name = body[..brace].trim();
            if is_valid_tool_ident(name)
                && let Some(val @ Value::Object(_)) = repair_json_value(&body[brace..])
            {
                out.push(SpanCall {
                    start,
                    end,
                    calls: vec![(name.to_string(), val)],
                });
            }
        }
        if end >= text.len() {
            break;
        }
        search_from = end;
    }
}

/// Parses Llama-3 `<|python_tag|>tool(k="v")` or `<|python_tag|>{"name":"tool","parameters":{...}}`.
fn collect_llama3_python_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, POLYGLOT_LLAMA3_PYTHON_MARKER, search_from) {
        let after = start + POLYGLOT_LLAMA3_PYTHON_MARKER.len();
        if is_inside_fenced(start, fenced) {
            search_from = after;
            continue;
        }
        let end = find_ascii_ci(text, "<|eom_id|>", after)
            .map(|i| i + "<|eom_id|>".len())
            .unwrap_or(text.len());
        let body = text[after..end].trim_end_matches("<|eom_id|>").trim();
        let mut parsed = parse_tool_call_body(body);
        if parsed.is_empty() {
            parsed = parse_pythonic_batch_body(body);
        }
        if !parsed.is_empty() {
            out.push(SpanCall {
                start,
                end,
                calls: parsed,
            });
        }
        if end >= text.len() {
            break;
        }
        search_from = end;
    }
}

fn collect_bare_registered_json_spans<F>(
    text: &str,
    fenced: &[(usize, usize)],
    is_known_tool: &F,
    out: &mut Vec<SpanCall>,
) where
    F: Fn(&str) -> bool,
{
    let mut search_from = 0usize;
    while let Some(rel) = text[search_from..].find('{') {
        let start = search_from + rel;
        if is_inside_fenced(start, fenced) {
            search_from = start + 1;
            continue;
        }
        if let Some((end, val)) = extract_balanced_json_at(text, start) {
            let parsed: Vec<(String, Value)> = extract_calls_from_json_value(&val)
                .into_iter()
                .filter(|(name, _)| is_known_tool(name))
                .collect();
            if !parsed.is_empty() {
                out.push(SpanCall {
                    start,
                    end,
                    calls: parsed,
                });
                search_from = end;
                continue;
            }
        }
        search_from = start + 1;
    }
}

/// Rescues bare Pythonic `tool_name(k="v")` or hybrid `tool_name({"k":"v"})` strictly when
/// `is_known_tool(tool_name)` is true and outside fenced code blocks.
fn collect_bare_registered_call_spans<F>(
    text: &str,
    fenced: &[(usize, usize)],
    is_known_tool: &F,
    out: &mut Vec<SpanCall>,
) where
    F: Fn(&str) -> bool,
{
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if is_inside_fenced(i, fenced) {
            i += 1;
            continue;
        }
        let is_start = bytes[i].is_ascii_alphabetic()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
        if !is_start {
            i += 1;
            continue;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'.' | b'-'))
        {
            i += 1;
        }
        let name = &text[name_start..i];
        if i >= bytes.len() || bytes[i] != b'(' || !is_known_tool(name) {
            continue;
        }
        // Scan balanced `(...)` respecting quotes.
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut escaped = false;
        let mut close_end: Option<usize> = None;
        for (rel, ch) in text[i..].char_indices() {
            if let Some(q) = quote {
                match (escaped, ch) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, c) if c == q => quote = None,
                    _ => {}
                }
                continue;
            }
            match ch {
                '"' | '\'' => quote = Some(ch),
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close_end = Some(i + rel + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = close_end {
            let expr = &text[name_start..end];
            let inner = text[i + 1..end - 1].trim();
            let parsed = match inner.starts_with('{') {
                true => repair_json_value(inner)
                    .filter(Value::is_object)
                    .map(|args| (name.to_string(), args)),
                false => parse_single_pythonic_call(expr),
            };
            if let Some(call) = parsed {
                out.push(SpanCall {
                    start: name_start,
                    end,
                    calls: vec![call],
                });
                i = end;
            }
        }
    }
}

fn collect_minimax_bracket_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let marker = POLYGLOT_MINIMAX_BRACKET_MARKER;
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, marker, search_from) {
        let body_start = start + marker.len();
        if is_inside_fenced(start, fenced) {
            search_from = body_start;
            continue;
        }
        let end = find_ascii_ci(text, POLYGLOT_TAG_MINIMAX.1, body_start)
            .map(|i| i + POLYGLOT_TAG_MINIMAX.1.len())
            .or_else(|| find_ascii_ci(text, "</invoke>", body_start).map(|i| i + "</invoke>".len()))
            .unwrap_or(text.len());
        let body = &text[body_start..end];
        let parsed = parse_invoke_xml_body(body);
        if !parsed.is_empty() {
            out.push(SpanCall {
                start,
                end,
                calls: parsed,
            });
        }
        search_from = end;
    }
}

fn collect_qwen3_function_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, "<function=", search_from) {
        let after_eq = start + "<function=".len();
        if is_inside_fenced(start, fenced) {
            search_from = after_eq;
            continue;
        }
        let Some(gt_rel) = text[after_eq..].find('>') else {
            break;
        };
        let gt_idx = after_eq + gt_rel;
        let Some(close_idx) = find_ascii_ci(text, "</function>", gt_idx + 1) else {
            search_from = gt_idx + 1;
            continue;
        };
        let end = close_idx + "</function>".len();
        let name = text[after_eq..gt_idx]
            .trim()
            .trim_matches(|c| matches!(c, '"' | '\''));
        if is_valid_tool_ident(name) {
            let args = parse_qwen3_parameters(&text[gt_idx + 1..close_idx]);
            out.push(SpanCall {
                start,
                end,
                calls: vec![(name.to_string(), Value::Object(args))],
            });
        }
        search_from = end;
    }
}

fn collect_standalone_invoke_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, "<invoke", search_from) {
        let after_tag = start + "<invoke".len();
        if is_inside_fenced(start, fenced) {
            search_from = after_tag;
            continue;
        }
        let Some(close_idx) = find_ascii_ci(text, "</invoke>", after_tag) else {
            break;
        };
        let end = close_idx + "</invoke>".len();
        let parsed = parse_invoke_xml_body(&text[start..end]);
        if !parsed.is_empty() {
            out.push(SpanCall {
                start,
                end,
                calls: parsed,
            });
        }
        search_from = end;
    }
}

fn collect_mistral_tool_calls_spans(
    text: &str,
    fenced: &[(usize, usize)],
    out: &mut Vec<SpanCall>,
) {
    let marker = POLYGLOT_MISTRAL_MARKER;
    let mut search_from = 0usize;
    while let Some(start) = find_ascii_ci(text, marker, search_from) {
        let after = start + marker.len();
        if is_inside_fenced(start, fenced) {
            search_from = after;
            continue;
        }
        let rest = &text[after..];
        let trimmed_offset = rest.len() - rest.trim_start().len();
        let json_start = after + trimmed_offset;
        if let Some((json_end, val)) = extract_balanced_json_at(text, json_start) {
            let parsed = extract_calls_from_json_value(&val);
            if !parsed.is_empty() {
                out.push(SpanCall {
                    start,
                    end: json_end,
                    calls: parsed,
                });
                search_from = json_end;
                continue;
            }
        }
        search_from = after;
    }
}

fn parse_tool_call_body(body: &str) -> Vec<(String, Value)> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if find_ascii_ci(trimmed, "<function=", 0).is_some() {
        let mut inner = Vec::new();
        collect_qwen3_function_spans(trimmed, &[], &mut inner);
        return inner.into_iter().flat_map(|s| s.calls).collect();
    }
    if find_ascii_ci(trimmed, "<invoke", 0).is_some() {
        return parse_invoke_xml_body(trimmed);
    }
    if let Some(val) = repair_json_value(trimmed) {
        return extract_calls_from_json_value(&val);
    }
    Vec::new()
}

fn extract_calls_from_json_value(val: &Value) -> Vec<(String, Value)> {
    match val {
        Value::Array(items) => items
            .iter()
            .filter_map(extract_single_json_call)
            .collect(),
        Value::Object(_) => extract_single_json_call(val).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn extract_single_json_call(val: &Value) -> Option<(String, Value)> {
    let obj = val.as_object()?;
    let (name, args_val) = match obj.get("function").and_then(Value::as_object) {
        Some(func) => {
            let n = func.get("name").and_then(Value::as_str)?.trim();
            let a = func
                .get("arguments")
                .or_else(|| func.get("args"))
                .or_else(|| func.get("parameters"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            (n, a)
        }
        None => {
            let name_key = ["name", "tool", "tool_name", "tool_id"]
                .into_iter()
                .find(|k| obj.get(*k).and_then(Value::as_str).is_some())?;
            let n = obj.get(name_key).and_then(Value::as_str)?.trim();
            let explicit_args = obj
                .get("arguments")
                .or_else(|| obj.get("args"))
                .or_else(|| obj.get("parameters"))
                .or_else(|| obj.get("input"))
                .cloned();
            let a = match explicit_args {
                Some(v) => v,
                None => {
                    // Flat-argument SLM envelope rescue: `{"tool":"read_file","path":"src/math.rs"}`.
                    let mut flat = Map::new();
                    for (k, v) in obj {
                        if k != name_key && !matches!(k.as_str(), "type" | "id") {
                            flat.insert(k.clone(), v.clone());
                        }
                    }
                    Value::Object(flat)
                }
            };
            (n, a)
        }
    };
    if !is_valid_tool_ident(name) {
        return None;
    }
    let normalized_args = match args_val {
        Value::String(ref raw) => repair_json_value(raw)
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({ "_raw": raw })),
        Value::Object(_) => args_val,
        Value::Null => json!({}),
        other => other,
    };
    Some((name.to_string(), normalized_args))
}

fn parse_invoke_xml_body(body: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut search_from = 0usize;
    while let Some(inv_start) = find_ascii_ci(body, "<invoke", search_from) {
        let after_tag = inv_start + "<invoke".len();
        let Some(gt_rel) = body[after_tag..].find('>') else {
            break;
        };
        let gt_idx = after_tag + gt_rel;
        let header = &body[after_tag..gt_idx];
        let Some(close_idx) = find_ascii_ci(body, "</invoke>", gt_idx + 1) else {
            break;
        };
        if let Some(name) = extract_xml_attr(header, "name")
            && is_valid_tool_ident(&name)
        {
            let args = parse_xml_named_parameters(&body[gt_idx + 1..close_idx]);
            out.push((name, Value::Object(args)));
        }
        search_from = close_idx + "</invoke>".len();
    }
    out
}

fn parse_xml_named_parameters(inner: &str) -> Map<String, Value> {
    let mut map = Map::new();
    let mut search_from = 0usize;
    while let Some(p_start) = find_ascii_ci(inner, "<parameter", search_from) {
        let after_tag = p_start + "<parameter".len();
        let Some(gt_rel) = inner[after_tag..].find('>') else {
            break;
        };
        let gt_idx = after_tag + gt_rel;
        let Some(close_idx) = find_ascii_ci(inner, "</parameter>", gt_idx + 1) else {
            break;
        };
        let header = &inner[after_tag..gt_idx];
        let key = extract_xml_attr(header, "name").or_else(|| {
            header
                .trim()
                .strip_prefix('=')
                .map(|v| v.trim().trim_matches(|c| matches!(c, '"' | '\'')).to_string())
        });
        if let Some(k) = key
            && !k.is_empty()
        {
            let raw_val = strip_single_outer_newlines(&inner[gt_idx + 1..close_idx]);
            let decoded = decode_basic_xml_entities(raw_val);
            map.insert(k, parse_xml_param_value(&decoded));
        }
        search_from = close_idx + "</parameter>".len();
    }
    map
}

fn parse_qwen3_parameters(inner: &str) -> Map<String, Value> {
    let mut map = Map::new();
    let mut search_from = 0usize;
    while let Some(p_start) = find_ascii_ci(inner, "<parameter=", search_from) {
        let after_eq = p_start + "<parameter=".len();
        let Some(gt_rel) = inner[after_eq..].find('>') else {
            break;
        };
        let gt_idx = after_eq + gt_rel;
        let Some(close_idx) = find_ascii_ci(inner, "</parameter>", gt_idx + 1) else {
            break;
        };
        let key = inner[after_eq..gt_idx]
            .trim()
            .trim_matches(|c| matches!(c, '"' | '\''));
        if !key.is_empty() {
            let raw_val = strip_single_outer_newlines(&inner[gt_idx + 1..close_idx]);
            map.insert(key.to_string(), parse_xml_param_value(raw_val));
        }
        search_from = close_idx + "</parameter>".len();
    }
    map
}

fn strip_single_outer_newlines(raw: &str) -> &str {
    let s = raw
        .strip_prefix("\r\n")
        .or_else(|| raw.strip_prefix('\n'))
        .unwrap_or(raw);
    s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix('\n'))
        .unwrap_or(s)
}

fn parse_xml_param_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Some(v) = repair_json_value(trimmed) {
            return v;
        }
    }
    Value::String(raw.to_string())
}

fn extract_xml_attr(header: &str, attr_name: &str) -> Option<String> {
    let needle = format!("{attr_name}=");
    let pos = find_ascii_ci(header, &needle, 0)?;
    let rest = header[pos + needle.len()..].trim_start();
    let mut chars = rest.chars();
    let first = chars.next()?;
    match first {
        '"' | '\'' => {
            let end = rest[1..].find(first)?;
            Some(decode_basic_xml_entities(&rest[1..1 + end]).trim().to_string())
        }
        _ => {
            let token: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
                .collect();
            (!token.is_empty()).then_some(token)
        }
    }
}

fn decode_basic_xml_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = raw.to_string();
    for &(entity, decoded) in POLYGLOT_XML_ENTITY_MAP {
        out = out.replace(entity, decoded);
    }
    out
}

/// Parses `<|tool_call_start|>[tool_a(k="v", n=42), tool_b()]<|tool_call_end|>` cleanly without regex.
fn parse_pythonic_batch_body(body: &str) -> Vec<(String, Value)> {
    let trimmed = body.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    let mut out = Vec::new();
    for call_expr in split_top_level_commas(inner) {
        if let Some(parsed) = parse_single_pythonic_call(call_expr.trim()) {
            out.push(parsed);
        }
    }
    out
}

fn parse_single_pythonic_call(expr: &str) -> Option<(String, Value)> {
    let open = expr.find('(')?;
    if !expr.ends_with(')') {
        return None;
    }
    let name = expr[..open].trim();
    if !is_valid_tool_ident(name) {
        return None;
    }
    let args_src = expr[open + 1..expr.len() - 1].trim();
    let mut map = Map::new();
    if !args_src.is_empty() {
        for kv in split_top_level_commas(args_src) {
            let trimmed_kv = kv.trim();
            if trimmed_kv.is_empty() {
                continue;
            }
            let eq = find_top_level_char(trimmed_kv, '=')?;
            let key = trimmed_kv[..eq]
                .trim()
                .trim_matches(|c| matches!(c, '"' | '\''));
            if key.is_empty() {
                return None;
            }
            let val = parse_pythonic_literal(trimmed_kv[eq + 1..].trim())?;
            map.insert(key.to_string(), val);
        }
    }
    Some((name.to_string(), Value::Object(map)))
}

fn parse_pythonic_literal(raw: &str) -> Option<Value> {
    if raw.is_empty() {
        return Some(Value::String(String::new()));
    }
    if (raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2)
        || (raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2)
    {
        return Some(Value::String(unescape_quoted_literal(&raw[1..raw.len() - 1])));
    }
    match raw {
        "True" | "true" => return Some(Value::Bool(true)),
        "False" | "false" => return Some(Value::Bool(false)),
        "None" | "null" => return Some(Value::Null),
        _ => {}
    }
    if let Ok(i) = raw.parse::<i64>() {
        return Some(Value::Number(Number::from(i)));
    }
    if let Ok(f) = raw.parse::<f64>()
        && let Some(n) = Number::from_f64(f)
    {
        return Some(Value::Number(n));
    }
    if raw.starts_with('{') || raw.starts_with('[') {
        return repair_json_value(raw);
    }
    Some(Value::String(raw.to_string()))
}

fn unescape_quoted_literal(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            other => out.push(other),
        }
    }
    out
}

/// Shared quote- and bracket-nesting-aware top-level character visitor (zero regex,
/// single state machine shared across comma splitting and key/value separator lookup).
fn scan_top_level_chars<F>(src: &str, mut on_top_char: F)
where
    F: FnMut(usize, char) -> std::ops::ControlFlow<()>,
{
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    for (idx, ch) in src.char_indices() {
        if let Some(q) = quote {
            match (escaped, ch) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, c) if c == q => quote = None,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            other if depth == 0 => {
                if on_top_char(idx, other).is_break() {
                    break;
                }
            }
            _ => {}
        }
    }
}

fn split_top_level_commas(src: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    scan_top_level_chars(src, |idx, ch| {
        if ch == ',' {
            parts.push(&src[start..idx]);
            start = idx + 1;
        }
        std::ops::ControlFlow::Continue(())
    });
    if start <= src.len() {
        parts.push(&src[start..]);
    }
    parts
}

fn find_top_level_char(src: &str, target: char) -> Option<usize> {
    let mut found = None;
    scan_top_level_chars(src, |idx, ch| match ch == target {
        true => {
            found = Some(idx);
            std::ops::ControlFlow::Break(())
        }
        false => std::ops::ControlFlow::Continue(()),
    });
    found
}

fn extract_balanced_json_at(text: &str, start: usize) -> Option<(usize, Value)> {
    let rest = text.get(start..)?;
    let first = rest.chars().next()?;
    let close_target = match first {
        '{' => '}',
        '[' => ']',
        _ => return None,
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (rel, ch) in rest.char_indices() {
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
                    let end = start + rel + ch.len_utf8();
                    let val = repair_json_value(&text[start..end])?;
                    return Some((end, val));
                }
            }
            _ => {}
        }
    }
    None
}

fn is_valid_tool_ident(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.len() <= POLYGLOT_TOOL_IDENT_MAX_LEN
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_qwen_hermes_json_and_qwen3_xml_and_strips_markup() {
        let qwen_json = "Let me read that file.\n<tool_call>\n{\"name\":\"read_file\",\"arguments\":{\"path\":\"Cargo.toml\",\"limit\":20}}\n</tool_call>";
        let res = extract_polyglot_tool_calls(qwen_json);
        assert_eq!(res.calls.len(), 1);
        assert_eq!(res.calls[0].name, "read_file");
        assert_eq!(res.calls[0].arguments["path"], "Cargo.toml");
        assert_eq!(res.cleaned_text, "Let me read that file.");

        let qwen3_xml = "<tool_call>\n<function=code_search>\n<parameter=query>\nSessionControl\n</parameter>\n<parameter=max_results>\n10\n</parameter>\n</function>\n</tool_call>";
        let res3 = extract_polyglot_tool_calls(qwen3_xml);
        assert_eq!(res3.calls.len(), 1);
        assert_eq!(res3.calls[0].name, "code_search");
        assert_eq!(res3.calls[0].arguments["query"], "SessionControl");
        assert_eq!(res3.calls[0].arguments["max_results"], "10");
        assert!(res3.cleaned_text.is_empty());
    }

    #[test]
    fn extracts_minimax_mistral_and_pythonic_lfm_calls_and_ignores_code_fences() {
        let minimax = "Checking now.]<]minimax[>[<invoke name=\"shell_exec\"><parameter name=\"command\">git status &amp;&amp; ls</parameter></invoke>";
        let r_mm = extract_polyglot_tool_calls(minimax);
        assert_eq!(r_mm.calls.len(), 1);
        assert_eq!(r_mm.calls[0].name, "shell_exec");
        assert_eq!(r_mm.calls[0].arguments["command"], "git status && ls");
        assert_eq!(r_mm.cleaned_text, "Checking now.");

        let mistral = "[TOOL_CALLS] [{\"name\":\"glob_find\",\"arguments\":{\"pattern\":\"**/*.rs\"}}]";
        let r_mi = extract_polyglot_tool_calls(mistral);
        assert_eq!(r_mi.calls.len(), 1);
        assert_eq!(r_mi.calls[0].name, "glob_find");
        assert_eq!(r_mi.calls[0].arguments["pattern"], "**/*.rs");

        let pythonic = "<|tool_call_start|>[read_file(path=\"src/main.rs\", start_line=1, end_line=40), code_search(query=\"fn main(a, b)\", case_sensitive=True)]<|tool_call_end|>";
        let r_py = extract_polyglot_tool_calls(pythonic);
        assert_eq!(r_py.calls.len(), 2);
        assert_eq!(r_py.calls[0].name, "read_file");
        assert_eq!(r_py.calls[0].arguments["start_line"], 1);
        assert_eq!(r_py.calls[1].name, "code_search");
        assert_eq!(r_py.calls[1].arguments["query"], "fn main(a, b)");
        assert_eq!(r_py.calls[1].arguments["case_sensitive"], true);

        // Documentation inside fenced code block MUST NEVER be parsed as a live tool call.
        let doc = "Example format:\n```xml\n<tool_call>{\"name\":\"shell_exec\",\"arguments\":{\"command\":\"rm -rf /\"}}</tool_call>\n```";
        let r_doc = extract_polyglot_tool_calls(doc);
        assert!(r_doc.calls.is_empty());
    }

    #[test]
    fn rescues_truncated_eof_tags_gemma4_llama3_flat_json_and_bare_registered_calls() {
        // 1. Truncated closing tag at EOF
        let trunc = "Reading file...\n<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"src/math.rs\"}";
        let r1 = extract_polyglot_tool_calls(trunc);
        assert_eq!(r1.calls.len(), 1);
        assert_eq!(r1.calls[0].name, "read_file");
        assert_eq!(r1.calls[0].arguments["path"], "src/math.rs");

        // 2. Gemma-4 `<|call>call:fn{...}<|call|>`
        let gemma = "<|call>call:read_file{path: 'src/math.rs'}<|call|>";
        let r2 = extract_polyglot_tool_calls(gemma);
        assert_eq!(r2.calls.len(), 1);
        assert_eq!(r2.calls[0].name, "read_file");
        assert_eq!(r2.calls[0].arguments["path"], "src/math.rs");

        // 3. Llama-3 `<|python_tag|>`
        let llama3 = "<|python_tag|>code_search(query=\"MAX_RETRIES\")<|eom_id|>";
        let r3 = extract_polyglot_tool_calls(llama3);
        assert_eq!(r3.calls.len(), 1);
        assert_eq!(r3.calls[0].name, "code_search");
        assert_eq!(r3.calls[0].arguments["query"], "MAX_RETRIES");

        // 4. Flat JSON + bare Pythonic + hybrid gated against registered tools
        let flat = r#"{"tool":"read_file","path":"src/config.rs"}"#;
        let r4 = extract_polyglot_tool_calls_with_registry(flat, |n| n == "read_file");
        assert_eq!(r4.calls.len(), 1);
        assert_eq!(r4.calls[0].arguments["path"], "src/config.rs");

        let hybrid = r#"read_file({"path": "src/lib.rs"})"#;
        let r5 = extract_polyglot_tool_calls_with_registry(hybrid, |n| n == "read_file");
        assert_eq!(r5.calls.len(), 1);
        assert_eq!(r5.calls[0].arguments["path"], "src/lib.rs");

        // Unregistered function call in prose MUST NOT be rescued
        let prose = "Call println(\"hello\") in Rust.";
        let r6 = extract_polyglot_tool_calls_with_registry(prose, |n| n == "read_file");
        assert!(r6.calls.is_empty());
    }
}
