//! OpenAI Responses API (`/v1/responses`) wire serializer & SSE stream parser.
//!
//! Powers Zenko's official "Sign in with ChatGPT" (`openai_codex`) provider with full native
//! tool calling, streaming text/reasoning deltas, multimodal images, prompt cache keys, and
//! token usage telemetry — zero regex, deterministic KV-cache-aligned tool ordering.

use crate::dialect::canonicalize_json_value;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tokio::sync::mpsc;
use zenko_core::{
    ChatRequest, EventRole, LlmDelta, OPENAI_RESPONSES_COMMENTARY_HINT,
    OPENAI_RESPONSES_DEFAULT_INSTRUCTIONS, OPENAI_RESPONSES_INCLUDE_ENCRYPTED_REASONING, Result,
    ToolCall, ToolSpec, UsageStats, ZenkoError,
};

/// Builds an official OpenAI Responses API (`POST /v1/responses`) payload from Zenko's `ChatRequest`.
///
/// Always sets `"store": false` and `"stream": true` as required by OpenAI's `chatgpt.tokens.use.direct`
/// plan-usage specification, requests `"reasoning": { "summary": "detailed" }` by default so full
/// reasoning summaries stream live across all Codex models, and omits `temperature` for broad
/// GPT-5 / GPT-6 / o-series compatibility.
pub fn build_responses_request_body(req: &ChatRequest) -> Value {
    build_responses_request_body_with_reasoning(req, true)
}

const RESPONSES_MAX_CALL_ID_LEN: usize = 64;

/// Normalizes a historical `tool_call_id` to satisfy OpenAI Responses API `call_id` constraints
/// (non-empty, `<= 64` ASCII-safe chars) deterministically so `function_call` and
/// `function_call_output` always stay paired even after switching providers mid-session.
fn normalize_responses_call_id(raw: &str, fallback_idx: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return format!("call_hist_{fallback_idx}");
    }
    if trimmed.len() <= RESPONSES_MAX_CALL_ID_LEN
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return trimmed.to_string();
    }
    // Deterministic FNV-1a 64-bit hash keeps both call & output sides identically paired.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in trimmed.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("call_{hash:016x}")
}

pub fn build_responses_request_body_with_reasoning(
    req: &ChatRequest,
    include_reasoning: bool,
) -> Value {
    let mut instruction_parts: Vec<&str> = Vec::new();
    if !req.system_prompt.trim().is_empty() {
        instruction_parts.push(req.system_prompt.trim());
    }

    let mut input_items: Vec<Value> = Vec::with_capacity(req.messages.len());
    let mut empty_id_queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut empty_id_seq: usize = 0;

    for msg in &req.messages {
        match msg.role {
            EventRole::System => {
                if !msg.content.trim().is_empty() {
                    instruction_parts.push(msg.content.trim());
                }
            }
            EventRole::User => {
                if msg.images.is_empty() {
                    input_items.push(json!({
                        "type": "message",
                        "role": "user",
                        "content": [{ "type": "input_text", "text": msg.content }]
                    }));
                } else {
                    let mut parts = Vec::with_capacity(msg.images.len() + 1);
                    parts.push(json!({ "type": "input_text", "text": msg.content }));
                    for img in &msg.images {
                        parts.push(json!({
                            "type": "input_image",
                            "image_url": format!("data:{};base64,{}", img.mime_type, img.data_base64)
                        }));
                    }
                    input_items.push(json!({
                        "type": "message",
                        "role": "user",
                        "content": parts
                    }));
                }
            }
            EventRole::Assistant => {
                if include_reasoning {
                    for item in &msg.reasoning_items {
                        if item.get("type").and_then(Value::as_str) == Some("reasoning")
                            && item
                                .get("encrypted_content")
                                .and_then(Value::as_str)
                                .is_some_and(|s| !s.trim().is_empty())
                        {
                            input_items.push(item.clone());
                        }
                    }
                }
                if !msg.content.trim().is_empty() {
                    input_items.push(json!({
                        "type": "message",
                        "role": "assistant",
                        "content": [{ "type": "output_text", "text": msg.content }]
                    }));
                }
                for tc in &msg.tool_calls {
                    let call_id = match tc.id.trim().is_empty() {
                        true => {
                            let id = normalize_responses_call_id("", empty_id_seq);
                            empty_id_seq = empty_id_seq.saturating_add(1);
                            empty_id_queue.push_back(id.clone());
                            id
                        }
                        false => normalize_responses_call_id(&tc.id, 0),
                    };
                    input_items.push(json!({
                        "type": "function_call",
                        "call_id": call_id,
                        "name": tc.name,
                        "arguments": canonicalize_json_value(&tc.arguments).to_string()
                    }));
                }
            }
            EventRole::Tool => {
                let raw_id = msg.tool_call_id.as_deref().unwrap_or("");
                let call_id = match raw_id.trim().is_empty() {
                    true => empty_id_queue.pop_front().unwrap_or_else(|| {
                        let id = normalize_responses_call_id("", empty_id_seq);
                        empty_id_seq = empty_id_seq.saturating_add(1);
                        id
                    }),
                    false => normalize_responses_call_id(raw_id, 0),
                };
                input_items.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": msg.content
                }));
            }
        }
    }

    // Keep `instructions` byte-identical across tool turns and wrap-up synthesis (`disable_tool_calls: true`)
    // so OpenAI's prompt cache prefix NEVER busts at peak context length on the final synthesis call.
    if !req.tools.is_empty() {
        instruction_parts.push(OPENAI_RESPONSES_COMMENTARY_HINT);
    }

    let instructions = match instruction_parts.is_empty() {
        true => OPENAI_RESPONSES_DEFAULT_INSTRUCTIONS.to_string(),
        false => instruction_parts.join("\n\n"),
    };

    let mut body = json!({
        "model": req.model,
        "instructions": instructions,
        "input": input_items,
        "store": false,
        "stream": true,
    });

    if let Some(obj) = body.as_object_mut() {
        if !req.tools.is_empty() {
            let mut sorted_tools: Vec<&ToolSpec> = req.tools.iter().collect();
            sorted_tools.sort_by(|a, b| {
                a.name
                    .cmp(&b.name)
                    .then_with(|| a.description.cmp(&b.description))
            });
            let tools: Vec<Value> = sorted_tools
                .into_iter()
                .map(|t| {
                    let (params, is_strict) = match req.disable_strict_schemas {
                        true => (crate::schema::sanitize_tool_parameters(&t.parameters, false), false),
                        false => match crate::schema::compile_strict_json_schema(&t.parameters) {
                            Some(strict_schema) => (strict_schema, true),
                            None => (crate::schema::sanitize_tool_parameters(&t.parameters, false), false),
                        },
                    };
                    json!({
                        "type": "function",
                        "name": t.name,
                        "description": t.description,
                        "parameters": params,
                        "strict": is_strict
                    })
                })
                .collect();
            obj.insert("tools".into(), Value::Array(tools));
            obj.insert(
                "tool_choice".into(),
                Value::String(
                    match req.disable_tool_calls {
                        true => "none",
                        false => "auto",
                    }
                    .into(),
                ),
            );
        }

        if include_reasoning {
            let mut reasoning_obj = serde_json::Map::new();
            reasoning_obj.insert("summary".into(), Value::String("detailed".into()));
            if let Some(effort) = req.reasoning_effort {
                reasoning_obj.insert(
                    "effort".into(),
                    Value::String(effort.openai_responses_effort_str().into()),
                );
            }
            obj.insert("reasoning".into(), Value::Object(reasoning_obj));
            obj.insert(
                "include".into(),
                Value::Array(vec![Value::String(
                    OPENAI_RESPONSES_INCLUDE_ENCRYPTED_REASONING.into(),
                )]),
            );
        }

        if !req.disable_strict_schemas
            && (req.tools.is_empty() || req.disable_tool_calls)
            && let Some(ref out_schema) = req.output_schema
        {
            let (compiled, is_strict) = match crate::schema::compile_strict_json_schema(out_schema) {
                Some(strict_s) => (strict_s, true),
                None => (crate::schema::sanitize_tool_parameters(out_schema, false), false),
            };
            obj.insert(
                "text".into(),
                json!({
                    "format": {
                        "type": "json_schema",
                        "name": zenko_core::STRUCTURED_OUTPUT_SCHEMA_NAME,
                        "strict": is_strict,
                        "schema": compiled,
                    }
                }),
            );
        }

        if req.enable_prompt_caching
            && let Some(ref key) = req.prompt_cache_key
            && !key.trim().is_empty()
        {
            obj.insert("prompt_cache_key".into(), Value::String(key.clone()));
        }
        if req.enable_prompt_caching
            && let Some(ref ttl) = req.prompt_cache_ttl
            && matches!(ttl.trim(), "24h" | "in_memory")
        {
            obj.insert(
                "prompt_cache_retention".into(),
                Value::String(ttl.trim().to_string()),
            );
        }
    }

    body
}

#[derive(Default)]
struct PendingResponsesToolCall {
    call_id: String,
    name: String,
    args_buf: String,
}

#[derive(Default)]
pub struct ResponsesSseAccumulator {
    pending_calls: BTreeMap<usize, PendingResponsesToolCall>,
    emitted_indices: BTreeSet<usize>,
    emitted_reasoning_indices: BTreeSet<usize>,
    emitted_reasoning_state_indices: BTreeSet<usize>,
    emitted_text_indices: BTreeSet<usize>,
    commentary_indices: BTreeSet<usize>,
    started_commentary_indices: BTreeSet<usize>,
    emitted_any_text: bool,
    emitted_any_thinking: bool,
    reasoning_parts_seen: usize,
    emitted_any_tool: bool,
    pub finish_reason: Option<String>,
}

impl ResponsesSseAccumulator {
    async fn emit_call(
        &mut self,
        idx: usize,
        call: PendingResponsesToolCall,
        tx: &mpsc::Sender<Result<LlmDelta>>,
    ) {
        if call.name.trim().is_empty() || !self.emitted_indices.insert(idx) {
            return;
        }
        let args = parse_tool_args_or_wrap(&call.args_buf);
        let id = match call.call_id.trim().is_empty() {
            true => format!("call_{idx}"),
            false => call.call_id,
        };
        self.emitted_any_tool = true;
        let _ = tx
            .send(Ok(LlmDelta::ToolCallComplete(ToolCall {
                id,
                name: call.name,
                arguments: args,
                extra_content: None,
            })))
            .await;
    }

    pub async fn flush_all(&mut self, tx: &mpsc::Sender<Result<LlmDelta>>) {
        let remaining: Vec<(usize, PendingResponsesToolCall)> =
            std::mem::take(&mut self.pending_calls).into_iter().collect();
        for (idx, call) in remaining {
            self.emit_call(idx, call, tx).await;
        }
    }
}

fn parse_tool_args_or_wrap(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| json!({ "_raw": trimmed }))
}

fn extract_reasoning_item_text(item: &Value) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for key in ["summary", "content"] {
        if let Some(arr) = item.get(key).and_then(Value::as_array) {
            for entry in arr {
                if let Some(txt) = entry.get("text").and_then(Value::as_str) {
                    let clean = txt.trim();
                    if !clean.is_empty() {
                        parts.push(clean);
                    }
                }
            }
        }
    }
    parts.join("\n\n")
}

/// Extracts a clean, replayable OpenAI Responses `reasoning` output item when it carries
/// `encrypted_content` (required for stateless `store: false` multi-turn reasoning continuity).
fn extract_replayable_reasoning_item(item: &Value) -> Option<Value> {
    if item.get("type").and_then(Value::as_str) != Some("reasoning") {
        return None;
    }
    let encrypted = item
        .get("encrypted_content")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())?;
    let mut clean = serde_json::Map::new();
    clean.insert("type".into(), Value::String("reasoning".into()));
    if let Some(id) = item
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        clean.insert("id".into(), Value::String(id.to_string()));
    }
    let summary = item
        .get("summary")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    clean.insert("summary".into(), Value::Array(summary));
    clean.insert(
        "encrypted_content".into(),
        Value::String(encrypted.to_string()),
    );
    Some(Value::Object(clean))
}

/// Processes a single SSE line from OpenAI `/v1/responses`.
/// Returns `Ok(true)` when the stream reaches a terminal completion event.
pub async fn process_responses_sse_line(
    line: &str,
    acc: &mut ResponsesSseAccumulator,
    tx: &mpsc::Sender<Result<LlmDelta>>,
) -> Result<bool> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') || trimmed.starts_with("event:") {
        return Ok(false);
    }

    let Some(data) = trimmed.strip_prefix("data:") else {
        return Ok(false);
    };
    let payload = data.trim();
    if payload.is_empty() {
        return Ok(false);
    }
    if payload == "[DONE]" {
        acc.flush_all(tx).await;
        return Ok(true);
    }

    let val: Value = match serde_json::from_str(payload) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };

    let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match ev_type {
        "response.output_text.delta" => {
            if let Some(delta) = val.get("delta").and_then(Value::as_str)
                && !delta.is_empty()
            {
                let idx = val
                    .get("output_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                acc.emitted_text_indices.insert(idx);
                if acc.commentary_indices.contains(&idx) {
                    if acc.started_commentary_indices.insert(idx) && acc.emitted_any_thinking {
                        let _ = tx.send(Ok(LlmDelta::Thinking("\n\n".to_string()))).await;
                    }
                    acc.emitted_any_thinking = true;
                    let _ = tx.send(Ok(LlmDelta::Thinking(delta.to_string()))).await;
                } else {
                    acc.emitted_any_text = true;
                    let _ = tx.send(Ok(LlmDelta::Text(delta.to_string()))).await;
                }
            }
        }
        "response.reasoning_summary_part.added" => {
            if acc.reasoning_parts_seen > 0 && acc.emitted_any_thinking {
                let _ = tx.send(Ok(LlmDelta::Thinking("\n\n".to_string()))).await;
            }
            acc.reasoning_parts_seen = acc.reasoning_parts_seen.saturating_add(1);
        }
        "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
            if let Some(delta) = val.get("delta").and_then(Value::as_str)
                && !delta.is_empty()
            {
                let idx = val
                    .get("output_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                acc.emitted_reasoning_indices.insert(idx);
                acc.emitted_any_thinking = true;
                let _ = tx.send(Ok(LlmDelta::Thinking(delta.to_string()))).await;
            }
        }
        "response.output_item.added" => {
            let idx = val
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if let Some(item) = val.get("item") {
                match item.get("type").and_then(Value::as_str).unwrap_or("") {
                    "message" => {
                        if item
                            .get("phase")
                            .and_then(Value::as_str)
                            .is_some_and(|p| p.eq_ignore_ascii_case("commentary"))
                        {
                            acc.commentary_indices.insert(idx);
                        }
                    }
                    "function_call" => {
                        let entry = acc.pending_calls.entry(idx).or_default();
                        if let Some(cid) = item
                            .get("call_id")
                            .or_else(|| item.get("id"))
                            .and_then(Value::as_str)
                        {
                            entry.call_id = cid.to_string();
                        }
                        if let Some(name) = item.get("name").and_then(Value::as_str) {
                            entry.name = name.to_string();
                        }
                        if let Some(args) = item.get("arguments").and_then(Value::as_str)
                            && !args.is_empty()
                        {
                            entry.args_buf = args.to_string();
                        }
                    }
                    _ => {}
                }
            }
        }
        "response.function_call_arguments.delta" => {
            let idx = val
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if let Some(delta) = val.get("delta").and_then(Value::as_str) {
                acc.pending_calls
                    .entry(idx)
                    .or_default()
                    .args_buf
                    .push_str(delta);
            }
        }
        "response.function_call_arguments.done" => {
            let idx = val
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if let Some(args) = val.get("arguments").and_then(Value::as_str) {
                let entry = acc.pending_calls.entry(idx).or_default();
                if !args.is_empty() {
                    entry.args_buf = args.to_string();
                }
            }
        }
        "response.output_item.done" => {
            let idx = val
                .get("output_index")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if let Some(item) = val.get("item") {
                match item.get("type").and_then(Value::as_str).unwrap_or("") {
                    "reasoning" => {
                        if !acc.emitted_reasoning_indices.contains(&idx) {
                            let summary_text = extract_reasoning_item_text(item);
                            if !summary_text.is_empty() {
                                if acc.emitted_any_thinking {
                                    let _ =
                                        tx.send(Ok(LlmDelta::Thinking("\n\n".to_string()))).await;
                                }
                                acc.emitted_reasoning_indices.insert(idx);
                                acc.emitted_any_thinking = true;
                                let _ = tx.send(Ok(LlmDelta::Thinking(summary_text))).await;
                            }
                        }
                        if !acc.emitted_reasoning_state_indices.contains(&idx)
                            && let Some(replayable) = extract_replayable_reasoning_item(item)
                        {
                            acc.emitted_reasoning_state_indices.insert(idx);
                            let _ = tx.send(Ok(LlmDelta::ReasoningItem(replayable))).await;
                        }
                    }
                    "function_call" => {
                        let mut call = acc.pending_calls.remove(&idx).unwrap_or_default();
                        if let Some(cid) = item
                            .get("call_id")
                            .or_else(|| item.get("id"))
                            .and_then(Value::as_str)
                            && !cid.is_empty()
                        {
                            call.call_id = cid.to_string();
                        }
                        if let Some(name) = item.get("name").and_then(Value::as_str)
                            && !name.is_empty()
                        {
                            call.name = name.to_string();
                        }
                        if let Some(args) = item.get("arguments").and_then(Value::as_str)
                            && !args.is_empty()
                        {
                            call.args_buf = args.to_string();
                        }
                        acc.emit_call(idx, call, tx).await;
                    }
                    _ => {}
                }
            }
        }
        "response.completed" | "response.incomplete" => {
            // Backfill final output items if the upstream omitted incremental deltas.
            if let Some(output_arr) = val
                .get("response")
                .and_then(|r| r.get("output"))
                .and_then(Value::as_array)
            {
                let response_has_tools = acc.emitted_any_tool
                    || !acc.pending_calls.is_empty()
                    || output_arr
                        .iter()
                        .any(|it| it.get("type").and_then(Value::as_str) == Some("function_call"));
                let response_has_non_commentary_message =
                    output_arr.iter().enumerate().any(|(i, it)| {
                        it.get("type").and_then(Value::as_str) == Some("message")
                            && !(acc.commentary_indices.contains(&i)
                                || it
                                    .get("phase")
                                    .and_then(Value::as_str)
                                    .is_some_and(|p| p.eq_ignore_ascii_case("commentary")))
                            && it
                                .get("content")
                                .and_then(Value::as_array)
                                .is_some_and(|parts| {
                                    parts.iter().any(|p| {
                                        p.get("text")
                                            .and_then(Value::as_str)
                                            .is_some_and(|t| !t.is_empty())
                                    })
                                })
                    });

                for (idx, item) in output_arr.iter().enumerate() {
                    match item.get("type").and_then(Value::as_str).unwrap_or("") {
                        "reasoning" => {
                            if !acc.emitted_reasoning_indices.contains(&idx) {
                                let summary_text = extract_reasoning_item_text(item);
                                if !summary_text.is_empty() {
                                    if acc.emitted_any_thinking {
                                        let _ = tx
                                            .send(Ok(LlmDelta::Thinking("\n\n".to_string())))
                                            .await;
                                    }
                                    acc.emitted_reasoning_indices.insert(idx);
                                    acc.emitted_any_thinking = true;
                                    let _ = tx.send(Ok(LlmDelta::Thinking(summary_text))).await;
                                }
                            }
                            if !acc.emitted_reasoning_state_indices.contains(&idx)
                                && let Some(replayable) = extract_replayable_reasoning_item(item)
                            {
                                acc.emitted_reasoning_state_indices.insert(idx);
                                let _ = tx.send(Ok(LlmDelta::ReasoningItem(replayable))).await;
                            }
                        }
                        "message" => {
                            let is_commentary = acc.commentary_indices.contains(&idx)
                                || item
                                    .get("phase")
                                    .and_then(Value::as_str)
                                    .is_some_and(|p| p.eq_ignore_ascii_case("commentary"));
                            let already_streamed = acc.emitted_text_indices.contains(&idx);
                            let keep_as_commentary = is_commentary
                                && (response_has_tools
                                    || response_has_non_commentary_message
                                    || acc.emitted_any_text);
                            if let Some(parts) = item.get("content").and_then(Value::as_array) {
                                let mut emitted_this_msg = false;
                                for part in parts {
                                    let Some(txt) = part.get("text").and_then(Value::as_str)
                                    else {
                                        continue;
                                    };
                                    if txt.is_empty() {
                                        continue;
                                    }
                                    if keep_as_commentary {
                                        if !already_streamed {
                                            if !emitted_this_msg && acc.emitted_any_thinking {
                                                let _ = tx
                                                    .send(Ok(LlmDelta::Thinking(
                                                        "\n\n".to_string(),
                                                    )))
                                                    .await;
                                            }
                                            emitted_this_msg = true;
                                            acc.emitted_any_thinking = true;
                                            let _ =
                                                tx.send(Ok(LlmDelta::Thinking(txt.to_string())))
                                                    .await;
                                        }
                                    } else if !already_streamed || is_commentary {
                                        // Normal unstreamed message backfill, or promote commentary-only
                                        // replies when no tool call or final_answer message occurred.
                                        emitted_this_msg = true;
                                        acc.emitted_any_text = true;
                                        let _ = tx.send(Ok(LlmDelta::Text(txt.to_string()))).await;
                                    }
                                }
                                if emitted_this_msg {
                                    acc.emitted_text_indices.insert(idx);
                                }
                            }
                        }
                        "function_call" if !acc.emitted_indices.contains(&idx) => {
                            let call = PendingResponsesToolCall {
                                call_id: item
                                    .get("call_id")
                                    .or_else(|| item.get("id"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                name: item
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                args_buf: item
                                    .get("arguments")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                            };
                            acc.pending_calls.remove(&idx);
                            acc.emit_call(idx, call, tx).await;
                        }
                        _ => {}
                    }
                }
            }
            acc.flush_all(tx).await;

            if let Some(u) = val.get("response").and_then(|r| r.get("usage")) {
                let prompt_tokens = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let completion_tokens =
                    u.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                let cache_read_tokens = u
                    .get("input_tokens_details")
                    .and_then(|d| d.get("cached_tokens"))
                    .and_then(Value::as_u64)
                    .or_else(|| {
                        u.get("prompt_tokens_details")
                            .and_then(|d| d.get("cached_tokens"))
                            .and_then(Value::as_u64)
                    })
                    .or_else(|| u.get("cache_read_input_tokens").and_then(Value::as_u64))
                    .or_else(|| u.get("prompt_cache_hit_tokens").and_then(Value::as_u64))
                    .or_else(|| u.get("cached_tokens").and_then(Value::as_u64))
                    .unwrap_or(0);
                let _ = tx
                    .send(Ok(LlmDelta::Usage(UsageStats {
                        prompt_tokens,
                        completion_tokens,
                        cache_read_tokens,
                        cost_usd: 0.0,
                    })))
                    .await;
            }

            acc.finish_reason = Some(
                match (ev_type == "response.incomplete", acc.emitted_any_tool) {
                    (true, _) => "length",
                    (false, true) => "tool_calls",
                    (false, false) => "stop",
                }
                .to_string(),
            );
            return Ok(true);
        }
        "response.failed" | "error" => {
            let msg = val
                .get("response")
                .and_then(|r| r.get("error"))
                .or_else(|| val.get("error"))
                .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
                .or_else(|| val.get("message").and_then(Value::as_str))
                .unwrap_or("OpenAI Responses stream failed");
            return Err(ZenkoError::Provider(msg.to_string()));
        }
        _ => {}
    }

    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{ChatMessage, ReasoningEffort, RiskLevel};

    #[test]
    fn builds_responses_payload_with_flat_tools_and_multi_turn_calls() {
        let req = ChatRequest {
            session_id: "s1".into(),
            model: "gpt-6.1-sol".into(),
            fallbacks: vec![],
            system_prompt: "Be concise.".into(),
            messages: vec![
                ChatMessage {
                    role: EventRole::User,
                    content: "read Cargo.toml".into(),
                    tool_calls: vec![],
                    tool_call_id: None,
                    name: None,
                    reasoning_content: None,
                    reasoning_items: vec![],
                    images: vec![],
                },
                ChatMessage {
                    role: EventRole::Assistant,
                    content: String::new(),
                    tool_calls: vec![ToolCall {
                        id: "call_1".into(),
                        name: "read_file".into(),
                        arguments: json!({"path": "Cargo.toml"}),
                        extra_content: None,
                    }],
                    tool_call_id: None,
                    name: None,
                    reasoning_content: None,
                    reasoning_items: vec![json!({
                        "type": "reasoning",
                        "id": "rs_prev",
                        "summary": [{"type": "summary_text", "text": "Checking Cargo.toml"}],
                        "encrypted_content": "enc_blob_123"
                    })],
                    images: vec![],
                },
                ChatMessage {
                    role: EventRole::Tool,
                    content: "[package]".into(),
                    tool_calls: vec![],
                    tool_call_id: Some("call_1".into()),
                    name: Some("read_file".into()),
                    reasoning_content: None,
                    reasoning_items: vec![],
                    images: vec![],
                },
            ],
            tools: vec![ToolSpec {
                name: "read_file".into(),
                description: "Read a file".into(),
                parameters: json!({"type": "object", "properties": {"path": {"type": "string"}}}),
                risk: RiskLevel::Safe,
            }],
            disable_tool_calls: false,
            temperature: 0.2,
            max_tokens: 4096,
            enable_streaming: true,
            enable_prompt_caching: true,
            sticky_session_routing: false,
            provider_sort: String::new(),
            reasoning_effort: Some(ReasoningEffort::Medium),
            prompt_cache_key: Some("zenko:s1".into()),
            output_schema: None,
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: false,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls::default(),
        };

        let body = build_responses_request_body(&req);
        assert_eq!(body["model"], "gpt-6.1-sol");
        assert_eq!(body["store"], false);
        assert_eq!(body["stream"], true);
        assert_eq!(
            body["instructions"],
            format!("Be concise.\n\n{OPENAI_RESPONSES_COMMENTARY_HINT}")
        );
        assert!(body.get("temperature").is_none());
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["name"], "read_file");
        assert!(body["tools"][0].get("function").is_none());
        // Encrypted reasoning item replays verbatim right before its function_call.
        assert_eq!(body["input"][1]["type"], "reasoning");
        assert_eq!(body["input"][1]["encrypted_content"], "enc_blob_123");
        assert_eq!(body["input"][2]["type"], "function_call");
        assert_eq!(body["input"][2]["call_id"], "call_1");
        assert_eq!(body["input"][3]["type"], "function_call_output");
        assert_eq!(body["reasoning"]["effort"], "medium");
        assert_eq!(body["reasoning"]["summary"], "detailed");
        assert_eq!(
            body["include"],
            json!([OPENAI_RESPONSES_INCLUDE_ENCRYPTED_REASONING])
        );
        assert_eq!(body["prompt_cache_key"], "zenko:s1");

        // Max reasoning effort maps to `xhigh` on OpenAI Responses API.
        let mut max_req = req.clone();
        max_req.reasoning_effort = Some(ReasoningEffort::Max);
        let max_body = build_responses_request_body(&max_req);
        assert_eq!(max_body["reasoning"]["effort"], "xhigh");
        assert_eq!(max_body["reasoning"]["summary"], "detailed");

        // Adaptive/default (`reasoning_effort: None`) still requests `reasoning.summary: "detailed"`.
        let mut adaptive_req = req.clone();
        adaptive_req.reasoning_effort = None;
        let adaptive_body = build_responses_request_body(&adaptive_req);
        assert_eq!(adaptive_body["reasoning"]["summary"], "detailed");
        assert!(adaptive_body["reasoning"].get("effort").is_none());

        // Oversized or non-alphanumeric cross-provider tool call IDs normalize identically across call + output.
        let long_id = format!("functions.read_file:{}", "x".repeat(80));
        let mut xprov_req = req.clone();
        xprov_req.messages[1].tool_calls[0].id = long_id.clone();
        xprov_req.messages[2].tool_call_id = Some(long_id);
        let xprov_body = build_responses_request_body(&xprov_req);
        let fc_id = xprov_body["input"][2]["call_id"].as_str().unwrap();
        let fco_id = xprov_body["input"][3]["call_id"].as_str().unwrap();
        assert_eq!(fc_id, fco_id);
        assert!(fc_id.len() <= RESPONSES_MAX_CALL_ID_LEN);

        // Non-reasoning fallback omits `reasoning`, `include`, and replayed `reasoning` items.
        let stripped = build_responses_request_body_with_reasoning(&adaptive_req, false);
        assert!(stripped.get("reasoning").is_none());
        assert!(stripped.get("include").is_none());
        assert_eq!(stripped["input"][1]["type"], "function_call");

        // Wrap-up synthesis (`disable_tool_calls: true` with frozen `tools[]`) keeps `instructions`
        // byte-identical to normal tool turns so OpenAI's KV cache does not bust at peak context!
        let mut wrapup_req = req.clone();
        wrapup_req.disable_tool_calls = true;
        let wrapup_body = build_responses_request_body(&wrapup_req);
        assert_eq!(wrapup_body["instructions"], body["instructions"]);
        assert_eq!(wrapup_body["tool_choice"], "none");

        // Commentary hint IS omitted when the request actually carries zero tools.
        let mut no_tools_req = req.clone();
        no_tools_req.tools.clear();
        let no_tools_body = build_responses_request_body(&no_tools_req);
        assert_eq!(no_tools_body["instructions"], "Be concise.");

        // Empty historical tool call IDs pair identically between `function_call` and `function_call_output`.
        let mut empty_id_req = req.clone();
        empty_id_req.messages[1].tool_calls[0].id.clear();
        empty_id_req.messages[2].tool_call_id = Some(String::new());
        let empty_id_body = build_responses_request_body(&empty_id_req);
        assert_eq!(
            empty_id_body["input"][2]["call_id"],
            empty_id_body["input"][3]["call_id"]
        );
    }

    #[tokio::test]
    async fn parses_responses_sse_text_reasoning_tool_call_and_usage() {
        let (tx, mut rx) = mpsc::channel(32);
        let mut acc = ResponsesSseAccumulator::default();
        let lines = [
            r#"data: {"type":"response.reasoning_summary_text.delta","delta":"Checking file..."}"#,
            r#"data: {"type":"response.output_text.delta","delta":"Hello "}"#,
            r#"data: {"type":"response.output_text.delta","delta":"world"}"#,
            r#"data: {"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"fc_9","name":"read_file","arguments":""}}"#,
            r#"data: {"type":"response.function_call_arguments.delta","output_index":1,"delta":"{\"path\":"}"#,
            r#"data: {"type":"response.function_call_arguments.delta","output_index":1,"delta":"\"README.md\"}"}"#,
            r#"data: {"type":"response.output_item.done","output_index":1,"item":{"type":"function_call","call_id":"fc_9","name":"read_file","arguments":"{\"path\":\"README.md\"}"}}"#,
            r#"data: {"type":"response.completed","response":{"usage":{"input_tokens":400,"output_tokens":25,"input_tokens_details":{"cached_tokens":128}}}}"#,
        ];

        let mut finished = false;
        for line in lines {
            if process_responses_sse_line(line, &mut acc, &tx).await.unwrap() {
                finished = true;
            }
        }
        assert!(finished);
        assert_eq!(acc.finish_reason.as_deref(), Some("tool_calls"));
        drop(tx);

        let mut thinking = String::new();
        let mut text = String::new();
        let mut calls = Vec::new();
        let mut usage = None;
        while let Some(Ok(ev)) = rx.recv().await {
            match ev {
                LlmDelta::Thinking(s) => thinking.push_str(&s),
                LlmDelta::ReasoningItem(_) => {}
                LlmDelta::Text(s) => text.push_str(&s),
                LlmDelta::ToolCallComplete(tc) => calls.push(tc),
                LlmDelta::Usage(u) => usage = Some(u),
                LlmDelta::Done { .. } => {}
            }
        }
        assert_eq!(thinking, "Checking file...");
        assert_eq!(text, "Hello world");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "fc_9");
        assert_eq!(calls[0].name, "read_file");
        assert_eq!(calls[0].arguments["path"], "README.md");
        let u = usage.unwrap();
        assert_eq!(u.prompt_tokens, 400);
        assert_eq!(u.completion_tokens, 25);
        assert_eq!(u.cache_read_tokens, 128);
    }

    #[tokio::test]
    async fn separates_multi_part_reasoning_summaries_and_backfills_reasoning_items() {
        let (tx, mut rx) = mpsc::channel(16);
        let mut acc = ResponsesSseAccumulator::default();
        let multi = [
            r#"data: {"type":"response.reasoning_summary_part.added","summary_index":0}"#,
            r#"data: {"type":"response.reasoning_summary_text.delta","delta":"Step one."}"#,
            r#"data: {"type":"response.reasoning_summary_part.added","summary_index":1}"#,
            r#"data: {"type":"response.reasoning_summary_text.delta","delta":"Step two."}"#,
            r#"data: {"type":"response.completed","response":{}}"#,
        ];
        for line in multi {
            let _ = process_responses_sse_line(line, &mut acc, &tx).await.unwrap();
        }
        drop(tx);
        let mut joined = String::new();
        while let Some(Ok(LlmDelta::Thinking(s))) = rx.recv().await {
            joined.push_str(&s);
        }
        assert_eq!(joined, "Step one.\n\nStep two.");

        let (tx2, mut rx2) = mpsc::channel(16);
        let mut acc2 = ResponsesSseAccumulator::default();
        let backfill = r#"data: {"type":"response.output_item.done","output_index":0,"item":{"type":"reasoning","summary":[{"type":"summary_text","text":"Batched thought summary."}]}}"#;
        let _ = process_responses_sse_line(backfill, &mut acc2, &tx2).await.unwrap();
        drop(tx2);
        let mut out2 = String::new();
        while let Some(Ok(LlmDelta::Thinking(s))) = rx2.recv().await {
            out2.push_str(&s);
        }
        assert_eq!(out2, "Batched thought summary.");
    }

    #[tokio::test]
    async fn routes_commentary_phase_to_thinking_and_extracts_encrypted_reasoning() {
        // Case 1: commentary + encrypted reasoning item + tool call -> commentary stays in Thinking.
        let (tx, mut rx) = mpsc::channel(32);
        let mut acc = ResponsesSseAccumulator::default();
        let lines = [
            r#"data: {"type":"response.output_item.done","output_index":0,"item":{"type":"reasoning","id":"rs_1","summary":[{"type":"summary_text","text":"**Checking docs**"}],"encrypted_content":"enc_abc"}}"#,
            r#"data: {"type":"response.output_item.added","output_index":1,"item":{"type":"message","role":"assistant","phase":"commentary","content":[]}}"#,
            r#"data: {"type":"response.output_text.delta","output_index":1,"delta":"Searching both repos now."}"#,
            r#"data: {"type":"response.output_item.done","output_index":2,"item":{"type":"function_call","call_id":"fc_1","name":"web_search","arguments":"{\"query\":\"rust\"}"}}"#,
            r#"data: {"type":"response.completed","response":{"output":[{"type":"reasoning","id":"rs_1","summary":[{"type":"summary_text","text":"**Checking docs**"}],"encrypted_content":"enc_abc"},{"type":"message","phase":"commentary","content":[{"type":"output_text","text":"Searching both repos now."}]},{"type":"function_call","call_id":"fc_1","name":"web_search","arguments":"{\"query\":\"rust\"}"}]}}"#,
        ];
        for line in lines {
            let _ = process_responses_sse_line(line, &mut acc, &tx).await.unwrap();
        }
        drop(tx);

        let mut thinking = String::new();
        let mut text = String::new();
        let mut reasoning_items = Vec::new();
        let mut calls = Vec::new();
        while let Some(Ok(ev)) = rx.recv().await {
            match ev {
                LlmDelta::Thinking(s) => thinking.push_str(&s),
                LlmDelta::ReasoningItem(ri) => reasoning_items.push(ri),
                LlmDelta::Text(s) => text.push_str(&s),
                LlmDelta::ToolCallComplete(tc) => calls.push(tc),
                LlmDelta::Usage(_) | LlmDelta::Done { .. } => {}
            }
        }
        assert_eq!(thinking, "**Checking docs**\n\nSearching both repos now.");
        assert!(text.is_empty());
        assert_eq!(calls.len(), 1);
        assert_eq!(reasoning_items.len(), 1);
        assert_eq!(reasoning_items[0]["encrypted_content"], "enc_abc");

        // Case 2: commentary-only turn without tool calls or final_answer promotes to Text.
        let (tx2, mut rx2) = mpsc::channel(16);
        let mut acc2 = ResponsesSseAccumulator::default();
        let solo_lines = [
            r#"data: {"type":"response.output_item.added","output_index":0,"item":{"type":"message","role":"assistant","phase":"commentary","content":[]}}"#,
            r#"data: {"type":"response.output_text.delta","output_index":0,"delta":"Direct reply."}"#,
            r#"data: {"type":"response.completed","response":{"output":[{"type":"message","phase":"commentary","content":[{"type":"output_text","text":"Direct reply."}]}]}}"#,
        ];
        for line in solo_lines {
            let _ = process_responses_sse_line(line, &mut acc2, &tx2).await.unwrap();
        }
        drop(tx2);

        let mut solo_text = String::new();
        while let Some(Ok(ev)) = rx2.recv().await {
            if let LlmDelta::Text(s) = ev {
                solo_text.push_str(&s);
            }
        }
        assert_eq!(solo_text, "Direct reply.");
    }

    #[test]
    fn malformed_responses_tool_args_wrap_under_underscore_raw_for_coercion() {
        let wrapped = parse_tool_args_or_wrap("{\"path\":\"src/main.rs\",");
        assert_eq!(wrapped["_raw"], json!("{\"path\":\"src/main.rs\","));
        assert!(wrapped.get("raw").is_none());
    }

    #[test]
    fn responses_emits_strict_for_eligible_tools_and_native_text_format_for_output_schema() {
        let req = ChatRequest {
            session_id: "s_strict".into(),
            model: "gpt-6.2-sol".into(),
            fallbacks: vec![],
            system_prompt: "Be concise.".into(),
            messages: vec![ChatMessage {
                role: EventRole::User,
                content: "summarize".into(),
                tool_calls: vec![],
                tool_call_id: None,
                name: None,
                reasoning_content: None,
                reasoning_items: vec![],
                images: vec![],
            }],
            tools: vec![
                ToolSpec {
                    name: "read_file".into(),
                    description: "Read file".into(),
                    parameters: json!({
                        "type": "object",
                        "properties": { "path": { "type": "string" }, "limit": { "type": "integer" } },
                        "required": ["path"]
                    }),
                    risk: RiskLevel::Safe,
                },
                ToolSpec {
                    name: "invoke_tool".into(),
                    description: "Invoke deferred tool".into(),
                    parameters: json!({
                        "type": "object",
                        "properties": { "tool": { "type": "string" }, "args": { "type": "object" } },
                        "required": ["tool"]
                    }),
                    risk: RiskLevel::Safe,
                },
            ],
            disable_tool_calls: true,
            temperature: 0.1,
            max_tokens: 1024,
            enable_streaming: true,
            enable_prompt_caching: true,
            sticky_session_routing: false,
            provider_sort: String::new(),
            reasoning_effort: None,
            prompt_cache_key: None,
            output_schema: Some(json!({
                "type": "object",
                "properties": { "verdict": { "type": "string" } },
                "required": ["verdict"]
            })),
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: false,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls::default(),
        };
        let body = build_responses_request_body(&req);
        let tools = body["tools"].as_array().expect("tools");
        let invoke = tools.iter().find(|t| t["name"] == "invoke_tool").expect("invoke");
        let read = tools.iter().find(|t| t["name"] == "read_file").expect("read");
        assert_eq!(invoke["strict"], json!(false));
        assert_eq!(read["strict"], json!(true));
        assert_eq!(read["parameters"]["additionalProperties"], json!(false));
        assert_eq!(body["text"]["format"]["type"], json!("json_schema"));
        assert_eq!(body["text"]["format"]["strict"], json!(true));
    }
}
