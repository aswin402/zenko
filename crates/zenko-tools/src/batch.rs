//! Wave-Aware Composable Dataflow Batch Tool (`batch_tools`) & KV-Cache-Safe Universal
//! Deferred Dispatcher (`invoke_tool`).
//!
//! - `batch_tools`: Pure-Rust, zero-Python programmatic tool chaining — executes 1..=12
//!   heterogeneous tool calls with parallel wave concurrency (`stop_on_error: false`),
//!   sequential short-circuit pipelines (`stop_on_error: true`), OR stateful variable-bound
//!   dataflow pipelines (`as`, `quiet`, `extract`, `${var}` / `${var.first_line}` / `${var.line[i]}`).
//! - `invoke_tool`: Ultra-lean eager proxy allowing the LLM to invoke ANY permitted deferred
//!   or external MCP tool discovered via `tool_search` while keeping the top-level provider
//!   `tools[]` JSON array 100% byte-frozen across the entire session (zero KV prompt cache busts!).
//!
//! Every inner call passes through the runtime's full role scope, Plan Mode, `ExecPolicy`,
//! argument coercion, hooks, `SessionFileTracker`, and warm LSP Diagnostics-on-Edit.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    BATCH_EXTRACTS, BATCH_MAX_VAR_BYTES, BATCH_TOOLS_DEFAULT_STEP_CHARS, BATCH_TOOLS_MAX_CALLS,
    BATCH_TOOLS_MAX_STEP_CHARS, BATCH_TOOLS_MIN_STEP_CHARS, BatchToolCallItem, BatchToolRequest,
    HUB_PATH_PREFIX, Result, RiskLevel, TOOL_BATCH_TOOLS, TOOL_INVOKE_TOOL, Tool, ToolBatchBridge,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZenkoError,
    unwrap_invoke_proxy_args,
};

// ─── Zero-Regex Dataflow Projection & Template Interpolation ──────────────────

/// Returns `true` when any step in `calls` binds a variable (`as`) or references a `${...}` template.
pub fn batch_uses_dataflow(calls: &[BatchToolCallItem]) -> bool {
    calls
        .iter()
        .any(|c| c.bind_as.is_some() || json_contains_template(&c.args))
}

/// Extracts every root variable name referenced via `${var}` or `${var.*}` inside `val` (zero regex).
pub fn referenced_template_vars(val: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    collect_template_vars(val, &mut out);
    out
}

fn collect_template_vars(val: &Value, out: &mut HashSet<String>) {
    match val {
        Value::String(s) => {
            let mut rest = s.as_str();
            while let Some(open) = rest.find("${") {
                let after = &rest[open + 2..];
                let Some(close) = after.find('}') else {
                    break;
                };
                let expr = after[..close].trim();
                let root = expr.split('.').next().unwrap_or(expr).trim();
                if !root.is_empty() {
                    out.insert(root.to_string());
                }
                rest = &after[close + 1..];
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_template_vars(v, out);
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                collect_template_vars(v, out);
            }
        }
        _ => {}
    }
}

/// Partitions `calls` into deterministic topological DAG execution waves based on `as`/`${var}`
/// dependencies: independent steps execute concurrently in the same wave while dependent steps
/// wait strictly for their producer wave(s) to finish.
pub fn compute_batch_dag_waves(calls: &[BatchToolCallItem]) -> Vec<Vec<usize>> {
    if calls.is_empty() {
        return Vec::new();
    }
    let mut producer_of: HashMap<&str, usize> = HashMap::new();
    let mut levels: Vec<usize> = vec![0; calls.len()];
    let mut max_level = 0usize;

    for (idx, item) in calls.iter().enumerate() {
        let mut level = 0usize;
        for var_name in referenced_template_vars(&item.args) {
            if let Some(&prod_idx) = producer_of.get(var_name.as_str())
                && prod_idx < idx
            {
                level = level.max(levels[prod_idx] + 1);
            }
        }
        levels[idx] = level;
        max_level = max_level.max(level);
        if let Some(ref bind) = item.bind_as {
            producer_of.insert(bind.as_str(), idx);
        }
    }

    let mut waves: Vec<Vec<usize>> = vec![Vec::new(); max_level + 1];
    for (idx, lv) in levels.into_iter().enumerate() {
        waves[lv].push(idx);
    }
    waves.into_iter().filter(|w| !w.is_empty()).collect()
}

/// Computes exact per-step prerequisite indices `deps[i]` (sorted producer indices `< i` whose
/// `bind_as` variable is referenced in `calls[i].args`) for dynamic ready-frontier DAG dispatch
/// without synchronous level-barriers.
pub fn compute_batch_dag_deps(calls: &[BatchToolCallItem]) -> Vec<Vec<usize>> {
    let mut producer_of: HashMap<&str, usize> = HashMap::new();
    let mut deps: Vec<Vec<usize>> = Vec::with_capacity(calls.len());
    for (idx, item) in calls.iter().enumerate() {
        let mut step_deps: Vec<usize> = Vec::new();
        for var_name in referenced_template_vars(&item.args) {
            if let Some(&prod_idx) = producer_of.get(var_name.as_str())
                && prod_idx < idx
                && !step_deps.contains(&prod_idx)
            {
                step_deps.push(prod_idx);
            }
        }
        step_deps.sort_unstable();
        deps.push(step_deps);
        if let Some(ref bind) = item.bind_as {
            producer_of.insert(bind.as_str(), idx);
        }
    }
    deps
}

fn json_contains_template(val: &Value) -> bool {
    match val {
        Value::String(s) => s.contains("${"),
        Value::Array(arr) => arr.iter().any(json_contains_template),
        Value::Object(map) => map.values().any(json_contains_template),
        _ => false,
    }
}

/// Pure-Rust zero-regex deterministic output projection for dataflow `batch_tools` steps.
/// Supports `raw`, `lines`, `first_line`, `paths`, `len`, `contains:<needle>`, `head:<n>`, `tail:<n>`, and `json:<path>`.
pub fn extract_step_output(raw: &str, expr: Option<&str>) -> String {
    let Some(spec) = expr.map(str::trim).filter(|s| !s.is_empty()) else {
        return cap_var_bytes(raw);
    };
    let lower = spec.to_ascii_lowercase();
    let result = match lower.as_str() {
        "raw" => raw.to_string(),
        "len" | "len()" => compute_projected_len(raw).to_string(),
        "first_line" => raw
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string(),
        "lines" => raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        "paths" => extract_unique_paths(raw).join("\n"),
        _ => match spec.split_once(':') {
            Some((op, arg)) => match op.trim().to_ascii_lowercase().as_str() {
                "contains" => {
                    let needle = arg.to_ascii_lowercase();
                    let matched = raw
                        .lines()
                        .filter(|l| l.to_ascii_lowercase().contains(&needle))
                        .collect::<Vec<_>>()
                        .join("\n");
                    match matched.is_empty() && !raw.trim().is_empty() {
                        true => {
                            let head = raw
                                .lines()
                                .map(str::trim)
                                .find(|l| !l.is_empty())
                                .unwrap_or("");
                            let head_preview = truncate_chars_bounded(head, 160);
                            format!(
                                "[extract `contains:{arg}` matched 0 lines; head: {head_preview}]"
                            )
                        }
                        false => matched,
                    }
                }
                "head" => {
                    let n = arg.trim().parse::<usize>().unwrap_or(20).clamp(1, 500);
                    raw.lines().take(n).collect::<Vec<_>>().join("\n")
                }
                "tail" => {
                    let n = arg.trim().parse::<usize>().unwrap_or(20).clamp(1, 500);
                    let all: Vec<&str> = raw.lines().collect();
                    let start = all.len().saturating_sub(n);
                    all[start..].join("\n")
                }
                "json" => extract_json_path(raw, arg.trim()),
                _ => raw.to_string(),
            },
            None => raw.to_string(),
        },
    };
    cap_var_bytes(&result)
}

fn cap_var_bytes(s: &str) -> String {
    match s.len() <= BATCH_MAX_VAR_BYTES {
        true => s.to_string(),
        false => s[..s.floor_char_boundary(BATCH_MAX_VAR_BYTES)].to_string(),
    }
}

fn extract_unique_paths(raw: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("---")
            || trimmed.starts_with("Matches")
            || trimmed.starts_with("Matched ")
            || trimmed.starts_with("Found ")
            || trimmed.starts_with("No ")
            || trimmed.ends_with(':')
        {
            continue;
        }
        let without_bullet = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .unwrap_or(trimmed)
            .trim();
        // Strip `path:line:...` search suffix while preserving `hub:path` prefix cleanly.
        let candidate = match without_bullet.strip_prefix(HUB_PATH_PREFIX) {
            Some(rest) => {
                let path_part = rest.split(':').next().unwrap_or(rest).trim();
                format!("{HUB_PATH_PREFIX}{path_part}")
            }
            None => without_bullet
                .split([':', ' ', '\t'])
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
        };
        let clean = candidate.trim_matches(['`', '"', '\'']).to_string();
        if !clean.is_empty()
            && (clean.contains('/') || clean.contains('.') || clean.starts_with(HUB_PATH_PREFIX))
            && seen.insert(clean.clone())
        {
            out.push(clean);
        }
    }
    out
}

/// Recursively substitutes `${var}`, `${var.first_line}`, `${var.last_line}`, and `${var.line[i]}`
/// placeholders inside a step's JSON arguments using previously bound variables (zero regex).
pub fn interpolate_args_templates(val: Value, vars: &HashMap<String, String>) -> Value {
    if vars.is_empty() {
        return val;
    }
    match val {
        Value::String(s) => Value::String(interpolate_string_templates(&s, vars)),
        Value::Array(arr) => Value::Array(
            arr.into_iter()
                .map(|v| interpolate_args_templates(v, vars))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, interpolate_args_templates(v, vars)))
                .collect(),
        ),
        other => other,
    }
}

fn interpolate_string_templates(input: &str, vars: &HashMap<String, String>) -> String {
    if !input.contains("${") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find("${") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 2..];
        let Some(close) = after_open.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let expr = after_open[..close].trim();
        match resolve_template_expr(expr, vars) {
            Some(val) => out.push_str(&val),
            None => {
                out.push_str("${");
                out.push_str(expr);
                out.push('}');
            }
        }
        rest = &after_open[close + 1..];
    }
    out.push_str(rest);
    out
}

fn compute_projected_len(val: &str) -> usize {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
        return match parsed {
            Value::Array(a) => a.len(),
            Value::Object(m) => m.len(),
            Value::String(s) => s.chars().count(),
            Value::Null => 0,
            Value::Bool(_) | Value::Number(_) => 1,
        };
    }
    trimmed.lines().filter(|l| !l.trim().is_empty()).count()
}

fn resolve_template_expr(expr: &str, vars: &HashMap<String, String>) -> Option<String> {
    if let Some(exact) = vars.get(expr) {
        return Some(exact.clone());
    }
    let (var_name, selector) = expr.split_once('.')?;
    let val = vars.get(var_name.trim())?;
    let sel = selector.trim();
    match sel {
        "first_line" => Some(
            val.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("")
                .to_string(),
        ),
        "last_line" => Some(
            val.lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("")
                .to_string(),
        ),
        "count" => Some(
            val.lines()
                .filter(|l| !l.trim().is_empty())
                .count()
                .to_string(),
        ),
        "len" | "len()" => Some(compute_projected_len(val).to_string()),
        _ => {
            if let Some(jpath) = sel.strip_prefix("json:") {
                return Some(extract_json_path(val, jpath.trim()));
            }
            let idx_str = sel
                .strip_prefix("line[")
                .or_else(|| sel.strip_prefix("paths["))
                .and_then(|s| s.strip_suffix(']'))?;
            let idx = idx_str.trim().parse::<usize>().ok()?;
            Some(
                val.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .nth(idx)
                    .unwrap_or("")
                    .to_string(),
            )
        }
    }
}

#[derive(Debug, Clone)]
enum JsonPathSeg {
    Key(String),
    Index(usize),
    Slice(usize, usize),
    Wildcard,
}

fn parse_bracket_segment(clean: &str) -> Option<JsonPathSeg> {
    match clean {
        "" => None,
        "*" => Some(JsonPathSeg::Wildcard),
        other => match other.split_once("..") {
            Some((a, b)) => {
                let cap = zenko_core::BATCH_JSON_PATH_MAX_ITEMS;
                let lo = a.trim().parse::<usize>().unwrap_or(0);
                let hi = b.trim().parse::<usize>().unwrap_or(lo.saturating_add(cap));
                Some(JsonPathSeg::Slice(lo, hi.min(lo.saturating_add(cap))))
            }
            None => match other.parse::<usize>() {
                Ok(idx) => Some(JsonPathSeg::Index(idx)),
                Err(_) => {
                    let unquoted = other.trim_matches(|c| matches!(c, '"' | '\''));
                    (!unquoted.is_empty()).then(|| JsonPathSeg::Key(unquoted.to_string()))
                }
            },
        },
    }
}

fn parse_json_path_segments(path_expr: &str) -> Vec<JsonPathSeg> {
    let trimmed = path_expr.trim().trim_start_matches('$').trim_start_matches('.');
    let mut segs = Vec::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '.' => i += 1,
            '[' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
                let inner: String = chars[start..i].iter().collect();
                if let Some(seg) = parse_bracket_segment(inner.trim()) {
                    segs.push(seg);
                }
                if i < chars.len() && chars[i] == ']' {
                    i += 1;
                }
            }
            _ => {
                let start = i;
                while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                    i += 1;
                }
                let key: String = chars[start..i].iter().collect();
                let clean = key.trim();
                if !clean.is_empty() {
                    segs.push(JsonPathSeg::Key(clean.to_string()));
                }
            }
        }
    }
    segs
}

fn eval_json_path_segments<'a>(
    roots: Vec<&'a Value>,
    segs: &[JsonPathSeg],
) -> Vec<&'a Value> {
    let mut cur = roots;
    for seg in segs {
        let mut next = Vec::new();
        for node in cur {
            match (seg, node) {
                (JsonPathSeg::Key(k), Value::Object(map)) => {
                    if let Some(child) = map.get(k) {
                        next.push(child);
                    }
                }
                (JsonPathSeg::Index(idx), Value::Array(arr)) => {
                    if let Some(child) = arr.get(*idx) {
                        next.push(child);
                    }
                }
                (JsonPathSeg::Slice(lo, hi), Value::Array(arr)) => {
                    let end = (*hi).min(arr.len());
                    if *lo < end {
                        for child in &arr[*lo..end] {
                            next.push(child);
                        }
                    }
                }
                (JsonPathSeg::Wildcard, Value::Array(arr)) => {
                    for child in arr.iter().take(zenko_core::BATCH_JSON_PATH_MAX_ITEMS) {
                        next.push(child);
                    }
                }
                _ => {}
            }
        }
        cur = next;
        if cur.is_empty() {
            break;
        }
    }
    cur
}

/// Deterministic zero-regex JSON-path projector (`data.id`, `items[0..5].name`, `users[*].email`).
pub fn extract_json_path(raw: &str, path_expr: &str) -> String {
    let Some(root) = crate::coerce::repair_json_value(raw) else {
        return format!("[extract `json:{path_expr}`: output is not valid JSON]");
    };
    let segs = parse_json_path_segments(path_expr);
    let matches = match segs.is_empty() {
        true => vec![&root],
        false => eval_json_path_segments(vec![&root], &segs),
    };
    if matches.is_empty() {
        return format!("[extract `json:{path_expr}` matched 0 values]");
    }
    let format_scalar = |v: &Value| -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Null => "null".to_string(),
            other => serde_json::to_string(other).unwrap_or_default(),
        }
    };
    if matches.len() == 1 {
        return format_scalar(matches[0]);
    }
    let all_scalars = matches
        .iter()
        .all(|v| matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_) | Value::Null));
    match all_scalars {
        true => matches
            .into_iter()
            .map(format_scalar)
            .collect::<Vec<_>>()
            .join("\n"),
        false => serde_json::to_string(&matches).unwrap_or_default(),
    }
}

// ─── batch_tools ──────────────────────────────────────────────────────────────

pub struct BatchToolsTool {
    bridge: Arc<dyn ToolBatchBridge>,
}

impl BatchToolsTool {
    pub fn new(bridge: Arc<dyn ToolBatchBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for BatchToolsTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_BATCH_TOOLS.into(),
            description: format!(
                "Run 1..=12 tool calls in parallel or sequentially (`stop_on_error`, `as`/`${{var}}` chaining). Example: {}",
                zenko_core::lookup_tool_input_example(TOOL_BATCH_TOOLS).unwrap_or("{}")
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "calls": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "tool": { "type": "string" },
                                "args": { "type": "object" },
                                "as": { "type": "string" },
                                "extract": { "type": "string", "description": BATCH_EXTRACTS.join("|") },
                                "quiet": { "type": "boolean" }
                            },
                            "required": ["tool"]
                        }
                    },
                    "stop_on_error": { "type": "boolean" },
                    "max_chars_per_call": { "type": "integer" }
                },
                "required": ["calls"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_calls = args
            .get("calls")
            .and_then(Value::as_array)
            .ok_or_else(|| ZenkoError::Tool("missing `calls` array".into()))?;
        if raw_calls.is_empty() {
            return Ok(ToolOutput::err(
                "`calls` must contain at least one tool invocation.",
            ));
        }
        if raw_calls.len() > BATCH_TOOLS_MAX_CALLS {
            return Ok(ToolOutput::err(format!(
                "`calls` exceeds maximum batch size of {BATCH_TOOLS_MAX_CALLS} (got {}). Split into smaller batches.",
                raw_calls.len()
            )));
        }

        let mut calls = Vec::with_capacity(raw_calls.len());
        for (idx, item) in raw_calls.iter().enumerate() {
            let raw_tool = item
                .get("tool")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ZenkoError::Tool(format!("calls[{idx}] is missing non-empty `tool` name"))
                })?;
            let mut raw_call_args = zenko_core::PROXY_ARG_CONTAINER_KEYS
                .iter()
                .find_map(|k| item.get(*k))
                .cloned()
                .unwrap_or_else(|| json!({}));
            if let (Some(step_obj), Some(inner_obj)) =
                (item.as_object(), raw_call_args.as_object_mut())
            {
                for (k, v) in step_obj {
                    if !zenko_core::BATCH_STEP_META_KEYS.contains(&k.as_str())
                        && !inner_obj.contains_key(k)
                    {
                        inner_obj.insert(k.clone(), v.clone());
                    }
                }
            }
            let (tool, call_args) = match raw_tool {
                TOOL_BATCH_TOOLS => {
                    return Ok(ToolOutput::err(format!(
                        "Recursive `{TOOL_BATCH_TOOLS}` inside `{TOOL_BATCH_TOOLS}` is forbidden."
                    )));
                }
                TOOL_INVOKE_TOOL => match unwrap_invoke_proxy_args(&raw_call_args) {
                    Ok(unwrapped) => unwrapped,
                    Err(msg) => return Ok(ToolOutput::err(msg)),
                },
                other => (other.to_string(), raw_call_args),
            };
            let bind_as = item
                .get("as")
                .or_else(|| item.get("bind_as"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let quiet = item
                .get("quiet")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let extract = item
                .get("extract")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            calls.push(BatchToolCallItem {
                tool,
                args: call_args,
                bind_as,
                quiet,
                extract,
            });
        }

        let stop_on_error = args
            .get("stop_on_error")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let max_chars_per_call = args
            .get("max_chars_per_call")
            .and_then(Value::as_u64)
            .unwrap_or(BATCH_TOOLS_DEFAULT_STEP_CHARS as u64)
            .clamp(
                BATCH_TOOLS_MIN_STEP_CHARS as u64,
                BATCH_TOOLS_MAX_STEP_CHARS as u64,
            ) as usize;

        let req = BatchToolRequest {
            calls,
            stop_on_error,
            max_chars_per_call,
        };
        let outcomes = self.bridge.execute_batch(ctx, req, cancel).await?;

        let total = outcomes.len();
        let failed = outcomes.iter().filter(|o| o.is_error && !o.skipped).count();
        let skipped = outcomes.iter().filter(|o| o.skipped).count();
        let succeeded = total.saturating_sub(failed + skipped);

        let mut rendered = format!(
            "Batch completed ({succeeded}/{total} ok, {failed} error(s), {skipped} skipped):\n"
        );
        let mut combined_diffs = Vec::new();
        let mut step_meta = Vec::with_capacity(total);
        let mut vision_paths: Vec<String> = Vec::new();

        for step in &outcomes {
            let status_tag = match (step.skipped, step.is_error) {
                (true, _) => "SKIPPED",
                (false, true) => "ERROR",
                (false, false) => "OK",
            };
            match step.quiet && !step.is_error && !step.skipped {
                true => {
                    let var_note = match step.bound_var.as_deref() {
                        Some(v) => format!("bound `${v}` = {} chars", step.content.len()),
                        None => format!("{} chars suppressed", step.content.len()),
                    };
                    rendered.push_str(&format!(
                        "\n--- [{}/{}] `{}` ({status_tag}, quiet, {}ms; {var_note}) ---\n",
                        step.index + 1,
                        total,
                        step.tool,
                        step.duration_ms
                    ));
                }
                false => {
                    let body = truncate_chars_bounded(&step.content, max_chars_per_call);
                    rendered.push_str(&format!(
                        "\n--- [{}/{}] `{}` ({status_tag}, {}ms) ---\n{}\n",
                        step.index + 1,
                        total,
                        step.tool,
                        step.duration_ms,
                        body
                    ));
                }
            }
            if let Some(ref d) = step.diff
                && !d.is_empty()
            {
                combined_diffs.push(d.clone());
            }
            let mut step_obj = json!({
                "index": step.index,
                "tool": step.tool,
                "status": status_tag.to_ascii_lowercase(),
                "duration_ms": step.duration_ms,
                "quiet": step.quiet,
            });
            if let Some(obj) = step_obj.as_object_mut() {
                if let Some(ref cmd) = step.shell_command {
                    obj.insert("shell_command".into(), Value::String(cmd.clone()));
                }
                if let Some(ref preview) = step.raw_output_preview {
                    obj.insert("output_preview".into(), Value::String(preview.clone()));
                }
                if step.read_less_tokens_saved > 0 {
                    obj.insert(
                        "read_less_tokens_saved".into(),
                        Value::Number(step.read_less_tokens_saved.into()),
                    );
                }
                if step.output_dedup_tokens_saved > 0 {
                    obj.insert(
                        "output_dedup_tokens_saved".into(),
                        Value::Number(step.output_dedup_tokens_saved.into()),
                    );
                }
                if step.shunt_tokens_saved > 0 {
                    obj.insert(
                        zenko_core::SHUNT_BATCH_STEP_TOKENS_SAVED_KEY.into(),
                        Value::Number(step.shunt_tokens_saved.into()),
                    );
                }
                if step.ccr_recovery {
                    obj.insert("ccr_recovery".into(), Value::Bool(true));
                }
            }
            if !step.is_error
                && !step.skipped
                && let Some(ref vp) = step.vision_image_path
                && !vision_paths.contains(vp)
                && vision_paths.len() < zenko_core::ZBROWSER_VISION_MAX_ATTACHMENTS_PER_TURN
            {
                vision_paths.push(vp.clone());
            }
            step_meta.push(step_obj);
        }

        let diff = match combined_diffs.is_empty() {
            true => None,
            false => Some(combined_diffs.join("\n")),
        };
        let all_failed = succeeded == 0 && failed > 0;
        let mut meta = json!({
            "total": total,
            "succeeded": succeeded,
            "failed": failed,
            "skipped": skipped,
            "steps": step_meta,
        });
        if !vision_paths.is_empty()
            && let Some(obj) = meta.as_object_mut()
        {
            obj.insert("vision_attached".into(), Value::Bool(true));
            obj.insert(
                "preview_image_path".into(),
                Value::String(vision_paths[0].clone()),
            );
            obj.insert("preview_image_paths".into(), json!(vision_paths));
        }
        Ok(ToolOutput {
            content: rendered,
            is_error: all_failed,
            diff,
            metadata: Some(meta),
        })
    }
}

// ─── invoke_tool (KV-Cache-Safe Universal Deferred/MCP Dispatcher) ────────────

pub struct InvokeToolProxy {
    bridge: Arc<dyn ToolBatchBridge>,
}

impl InvokeToolProxy {
    pub fn new(bridge: Arc<dyn ToolBatchBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for InvokeToolProxy {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency(&self) -> ToolConcurrency {
        // Refined dynamically to target tool's concurrency in `tool_router::classify_tool_call`.
        ToolConcurrency::Global
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_INVOKE_TOOL.into(),
            description: format!(
                "Invoke any permitted deferred or `mcp__*` tool by name while keeping top-level `tools[]` KV-cache-frozen (full policy & coercion). Example: {}",
                zenko_core::lookup_tool_input_example(TOOL_INVOKE_TOOL).unwrap_or("{}")
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tool": { "type": "string", "description": "Target deferred or `mcp__*` tool name (e.g. `git_tool`, `lsp_tool`, `web_fetch`, `memory_tool`)" },
                    "args": { "type": "object", "additionalProperties": true, "description": "JSON arguments object for the target tool (pass {} if the tool takes no parameters)" }
                },
                "required": ["tool", "args"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let (target, target_args) = match unwrap_invoke_proxy_args(&args) {
            Ok(pair) => pair,
            Err(msg) if msg == "missing `tool` name" => return Err(ZenkoError::Tool(msg)),
            Err(msg) => return Ok(ToolOutput::err(msg)),
        };
        self.bridge
            .invoke_single(ctx, target, target_args, cancel)
            .await
    }
}

fn truncate_chars_bounded(s: &str, max_chars: usize) -> String {
    let char_count = s.chars().count();
    match char_count <= max_chars {
        true => s.to_string(),
        false => {
            let head: String = s.chars().take(max_chars).collect();
            format!(
                "{head}\n... [batch step truncated: showed {max_chars}/{char_count} chars]"
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;
    use zenko_core::BatchToolStepOutcome;

    struct DummyBatchBridge;

    #[async_trait]
    impl ToolBatchBridge for DummyBatchBridge {
        async fn execute_batch(
            &self,
            _ctx: &ToolContext,
            req: BatchToolRequest,
            _cancel: CancellationToken,
        ) -> Result<Vec<BatchToolStepOutcome>> {
            Ok(req
                .calls
                .into_iter()
                .enumerate()
                .map(|(index, item)| BatchToolStepOutcome {
                    index,
                    tool: item.tool,
                    is_error: false,
                    skipped: false,
                    quiet: item.quiet,
                    bound_var: item.bind_as,
                    duration_ms: 1,
                    content: format!("ran {}", item.args),
                    diff: None,
                    shell_command: None,
                    raw_output_preview: None,
                    read_less_tokens_saved: 0,
                    output_dedup_tokens_saved: 0,
                    shunt_tokens_saved: 0,
                    ccr_recovery: false,
                    vision_image_path: None,
                })
                .collect())
        }
    }

    fn dummy_ctx() -> ToolContext {
        ToolContext {
            session_id: "s1".into(),
            workspace_dir: std::env::temp_dir(),
            data_dir: std::env::temp_dir(),
            hub_dir: std::env::temp_dir(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 0,
            max_output_bytes: 16_384,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        }
    }

    #[test]
    fn dataflow_extract_and_template_interpolation_work_without_regex() {
        let search_out = "src/main.rs:12: fn main()\nsrc/lib.rs:4: pub mod app;\nsrc/main.rs:20: println!()\n";
        let paths = extract_step_output(search_out, Some("paths"));
        assert_eq!(paths, "src/main.rs\nsrc/lib.rs");
        assert_eq!(
            extract_step_output(search_out, Some("contains:pub mod")),
            "src/lib.rs:4: pub mod app;"
        );
        let zero_match = extract_step_output(
            "HTTP 403 — https://api.github.com/repos/x/y\n{\"message\":\"API rate limit exceeded\"}",
            Some("contains:stargazers_count"),
        );
        assert!(
            zero_match.contains("matched 0 lines") && zero_match.contains("HTTP 403"),
            "zero-match extract must preserve diagnostic head instead of blank output: {zero_match}"
        );
        assert_eq!(extract_step_output(&paths, Some("first_line")), "src/main.rs");

        let mut vars = HashMap::new();
        vars.insert("hits".into(), paths);
        let args = interpolate_args_templates(
            json!({
                "path": "${hits.first_line}",
                "second": "${hits.line[1]}",
                "count": "${hits.count}",
                "unknown": "${missing}"
            }),
            &vars,
        );
        assert_eq!(args["path"], "src/main.rs");
        assert_eq!(args["second"], "src/lib.rs");
        assert_eq!(args["count"], "2");
        assert_eq!(args["unknown"], "${missing}");
    }

    #[tokio::test]
    async fn batch_tools_and_invoke_tool_reject_recursion_and_run_valid_calls() {
        let bridge = Arc::new(DummyBatchBridge);
        let batch = BatchToolsTool::new(bridge.clone());
        let rec = batch
            .execute(
                &dummy_ctx(),
                json!({ "calls": [{ "tool": "batch_tools", "args": {} }] }),
                CancellationToken::new(),
            )
            .await
            .expect("rec");
        assert!(rec.is_error);
        assert!(rec.content.contains("Recursive"));

        let ok = batch
            .execute(
                &dummy_ctx(),
                json!({
                    "calls": [
                        { "tool": "read_file", "args": { "path": "a.rs" }, "as": "a", "quiet": true },
                        { "tool": "glob_find", "args": { "pattern": "*.rs" } }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("ok");
        assert!(!ok.is_error);
        assert!(ok.content.contains("Batch completed (2/2 ok"));
        assert!(ok.content.contains("bound `$a`"));

        // Single-level `invoke_tool` wrapper inside `batch_tools` unwraps transparently, while
        // nested `invoke_tool` -> `batch_tools` or `invoke_tool` -> `invoke_tool` stays rejected.
        let batch_unwrap = batch
            .execute(
                &dummy_ctx(),
                json!({
                    "calls": [
                        {
                            "tool": "invoke_tool",
                            "args": { "tool": "code_minimalism", "args": { "action": "audit_diff" } }
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("batch unwrap");
        assert!(!batch_unwrap.is_error);
        assert!(batch_unwrap.content.contains("code_minimalism"));
        assert!(batch_unwrap.content.contains("audit_diff"));

        let batch_nested_rec = batch
            .execute(
                &dummy_ctx(),
                json!({
                    "calls": [
                        {
                            "tool": "invoke_tool",
                            "args": { "tool": "batch_tools", "args": { "calls": [] } }
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("batch nested rec");
        assert!(batch_nested_rec.is_error);
        assert!(batch_nested_rec.content.contains("Recursive"));

        let proxy = InvokeToolProxy::new(bridge);
        let proxy_rec = proxy
            .execute(
                &dummy_ctx(),
                json!({ "tool": "invoke_tool", "args": {} }),
                CancellationToken::new(),
            )
            .await
            .expect("proxy_rec");
        assert!(proxy_rec.is_error);

        let proxy_ok = proxy
            .execute(
                &dummy_ctx(),
                json!({ "tool": "git_tool", "args": { "action": "status" } }),
                CancellationToken::new(),
            )
            .await
            .expect("proxy_ok");
        assert!(!proxy_ok.is_error);
        assert!(proxy_ok.content.contains("status"));

        // Stray sibling parameters placed beside `args` (e.g. top-level `url`) are salvaged cleanly.
        let proxy_salvage = proxy
            .execute(
                &dummy_ctx(),
                json!({
                    "tool": "web_fetch",
                    "args": { "format": "markdown" },
                    "url": "https://industmt.com/blog/fe-550d"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("proxy_salvage");
        assert!(!proxy_salvage.is_error);
        assert!(
            proxy_salvage.content.contains("https://industmt.com/blog/fe-550d"),
            "expected salvaged url inside forwarded args, got: {}",
            proxy_salvage.content
        );
    }

    #[test]
    fn dag_waves_run_independent_producers_in_parallel_and_json_path_extracts_cleanly() {
        let calls = vec![
            BatchToolCallItem {
                tool: "read_file".into(),
                args: json!({ "path": "a.json" }),
                bind_as: Some("a".into()),
                quiet: true,
                extract: Some("json:items[0..2].id".into()),
            },
            BatchToolCallItem {
                tool: "read_file".into(),
                args: json!({ "path": "b.json" }),
                bind_as: Some("b".into()),
                quiet: true,
                extract: None,
            },
            BatchToolCallItem {
                tool: "shell_exec".into(),
                args: json!({ "command": "echo ${a} ${b.json:meta.tag}" }),
                bind_as: Some("c".into()),
                quiet: false,
                extract: None,
            },
            BatchToolCallItem {
                tool: "glob_find".into(),
                args: json!({ "pattern": "*.rs" }),
                bind_as: None,
                quiet: false,
                extract: None,
            },
            BatchToolCallItem {
                tool: "write_file".into(),
                args: json!({ "path": "out.txt", "content": "${c}" }),
                bind_as: None,
                quiet: false,
                extract: None,
            },
        ];
        // Independent producers [0, 1] AND independent step [3] all execute concurrently in Wave 0;
        // consumer [2] waits for Wave 0 in Wave 1; downstream consumer [4] runs in Wave 2.
        let waves = compute_batch_dag_waves(&calls);
        assert_eq!(waves, vec![vec![0, 1, 3], vec![2], vec![4]]);

        let payload = r#"{"meta":{"tag":"v1"},"items":[{"id":10,"name":"alpha"},{"id":20,"name":"beta"},{"id":30,"name":"gamma"}]}"#;
        assert_eq!(extract_step_output(payload, Some("json:items[0..2].id")), "10\n20");
        assert_eq!(extract_json_path(payload, "items[*].name"), "alpha\nbeta\ngamma");
        assert_eq!(extract_json_path(payload, "$.meta.tag"), "v1");

        let mut vars = HashMap::new();
        vars.insert("resp".into(), payload.to_string());
        let resolved = interpolate_args_templates(
            json!({
                "tag": "${resp.json:meta.tag}",
                "second_name": "${resp.json:items[1].name}"
            }),
            &vars,
        );
        assert_eq!(resolved["tag"], "v1");
        assert_eq!(resolved["second_name"], "beta");
    }

    #[test]
    fn dynamic_dag_deps_and_len_projection_work_cleanly() {
        let calls = vec![
            BatchToolCallItem {
                tool: "read_file".into(),
                args: json!({ "path": "fast.json" }),
                bind_as: Some("fast".into()),
                quiet: true,
                extract: None,
            },
            BatchToolCallItem {
                tool: "read_file".into(),
                args: json!({ "path": "slow.json" }),
                bind_as: Some("slow".into()),
                quiet: true,
                extract: None,
            },
            BatchToolCallItem {
                tool: "shell_exec".into(),
                args: json!({ "command": "echo ${fast.len()}" }),
                bind_as: Some("fast_out".into()),
                quiet: false,
                extract: None,
            },
            BatchToolCallItem {
                tool: "shell_exec".into(),
                args: json!({ "command": "echo ${fast_out} ${slow.len}" }),
                bind_as: None,
                quiet: false,
                extract: None,
            },
        ];
        // Step 2 depends ONLY on step 0 (does NOT wait for slow step 1); step 3 depends on [1, 2].
        let deps = compute_batch_dag_deps(&calls);
        assert_eq!(deps, vec![vec![], vec![], vec![0], vec![1, 2]]);

        let mut vars = HashMap::new();
        vars.insert("arr".into(), r#"[1, 2, 3, 4]"#.into());
        vars.insert("obj".into(), r#"{"a":1,"b":2}"#.into());
        vars.insert("lines".into(), "src/a.rs\nsrc/b.rs\n\nsrc/c.rs".into());
        let resolved = interpolate_args_templates(
            json!({
                "arr_len": "${arr.len()}",
                "obj_len": "${obj.len}",
                "line_len": "${lines.len()}"
            }),
            &vars,
        );
        assert_eq!(resolved["arr_len"], "4");
        assert_eq!(resolved["obj_len"], "2");
        assert_eq!(resolved["line_len"], "3");
        assert_eq!(extract_step_output(r#"[10,20,30]"#, Some("len()")), "3");
    }
}
