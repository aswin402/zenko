//! Native Anthropic Messages API (`/v1/messages`) request builder and SSE stream parser.
//!
//! Features:
//! - Strict user/assistant role alternation with merged `tool_result` blocks inside `user` turns
//! - Canonical sorted `tools[]` (`input_schema`) with explicit 3-breakpoint `cache_control`
//!   (`system`, last tool, penultimate message) supporting Anthropic's `5m` ephemeral cache TTL
//! - Opaque `thinking` (`signature`) & `redacted_thinking` block round-trip preservation
//! - Extended thinking `budget_tokens` derived cleanly from `ReasoningEffort` (strictly `< max_tokens`)
//!   with automatic `temperature` omission when extended thinking is active (Anthropic API invariant)

use crate::dialect::canonicalize_json_value;
use crate::schema::sanitize_tool_parameters;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use tokio::sync::mpsc;
use zenko_core::{
    ANTHROPIC_CACHE_TTL_1H, ANTHROPIC_CACHE_TTL_5M, ChatRequest, EventRole, LlmDelta,
    ReasoningEffort, Result, ToolCall, ToolSpec, UsageStats, ZenkoError,
};

fn thinking_budget_for_effort(effort: ReasoningEffort, max_tokens: u32) -> Option<u32> {
    let desired: u32 = match effort {
        ReasoningEffort::Low => 2_048,
        ReasoningEffort::Medium => 6_144,
        ReasoningEffort::High => 12_288,
        ReasoningEffort::Max => 24_576,
    };
    // Anthropic requires `thinking.budget_tokens >= 1024` and strictly `< max_tokens`.
    let ceiling = max_tokens.saturating_sub(1_024);
    (ceiling >= 1_024).then(|| desired.min(ceiling))
}

fn cache_control_ephemeral(ttl_opt: Option<&str>) -> Value {
    let ttl = match ttl_opt.map(str::trim) {
        Some(ANTHROPIC_CACHE_TTL_1H) => ANTHROPIC_CACHE_TTL_1H,
        _ => ANTHROPIC_CACHE_TTL_5M,
    };
    json!({ "type": "ephemeral", "ttl": ttl })
}

fn push_anthropic_role_blocks(
    messages: &mut Vec<Value>,
    role: &'static str,
    mut blocks: Vec<Value>,
) {
    if blocks.is_empty() {
        return;
    }
    let can_merge = messages
        .last()
        .and_then(|m| m.get("role"))
        .and_then(Value::as_str)
        == Some(role);
    if can_merge
        && let Some(last_arr) = messages
            .last_mut()
            .and_then(|m| m.get_mut("content"))
            .and_then(Value::as_array_mut)
    {
        last_arr.append(&mut blocks);
        return;
    }
    messages.push(json!({
        "role": role,
        "content": blocks,
    }));
}

/// Builds a protocol-strict Anthropic `/v1/messages` request payload.
pub fn build_anthropic_request_body(req: &ChatRequest) -> Value {
    let mut messages: Vec<Value> = Vec::with_capacity(req.messages.len());
    let mut empty_id_queue: VecDeque<String> = VecDeque::new();
    let mut empty_id_seq: usize = 0;

    let mut extra_system_blocks: Vec<String> = Vec::new();
    for msg in &req.messages {
        match msg.role {
            EventRole::System => {
                if !msg.content.trim().is_empty() {
                    extra_system_blocks.push(msg.content.clone());
                }
            }
            EventRole::User => {
                let mut blocks = Vec::with_capacity(msg.images.len() + 1);
                for img in &msg.images {
                    blocks.push(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": img.mime_type,
                            "data": img.data_base64,
                        }
                    }));
                }
                let text = match msg.content.trim().is_empty() && blocks.is_empty() {
                    true => " ".to_string(),
                    false => msg.content.clone(),
                };
                if !text.is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                push_anthropic_role_blocks(&mut messages, "user", blocks);
            }
            EventRole::Assistant => {
                let mut blocks: Vec<Value> = Vec::new();
                // Replay opaque signed Anthropic `thinking` / `redacted_thinking` blocks first.
                for item in &msg.reasoning_items {
                    let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
                    if matches!(kind, "thinking" | "redacted_thinking") {
                        blocks.push(item.clone());
                    }
                }
                if !msg.content.is_empty() {
                    blocks.push(json!({ "type": "text", "text": msg.content }));
                }
                for tc in &msg.tool_calls {
                    let norm_id = match tc.id.trim().is_empty() {
                        true => {
                            let id = format!("toolu_zenko_{empty_id_seq}");
                            empty_id_seq = empty_id_seq.saturating_add(1);
                            empty_id_queue.push_back(id.clone());
                            id
                        }
                        false => tc.id.clone(),
                    };
                    let input_obj = match canonicalize_json_value(&tc.arguments) {
                        Value::Object(m) => Value::Object(m),
                        _ => json!({}),
                    };
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": norm_id,
                        "name": tc.name,
                        "input": input_obj,
                    }));
                }
                if blocks.is_empty() {
                    blocks.push(json!({ "type": "text", "text": " " }));
                }
                push_anthropic_role_blocks(&mut messages, "assistant", blocks);
            }
            EventRole::Tool => {
                let raw_tid = msg.tool_call_id.as_deref().unwrap_or("");
                let tid = match raw_tid.trim().is_empty() {
                    true => empty_id_queue.pop_front().unwrap_or_else(|| {
                        let id = format!("toolu_zenko_{empty_id_seq}");
                        empty_id_seq = empty_id_seq.saturating_add(1);
                        id
                    }),
                    false => raw_tid.to_string(),
                };
                let content = match msg.content.is_empty() {
                    true => "(empty output)".to_string(),
                    false => msg.content.clone(),
                };
                let blocks = vec![json!({
                    "type": "tool_result",
                    "tool_use_id": tid,
                    "content": content,
                })];
                push_anthropic_role_blocks(&mut messages, "user", blocks);
            }
        }
    }

    // Anthropic requires the conversation to begin with a `user` message.
    if messages
        .first()
        .and_then(|m| m.get("role"))
        .and_then(Value::as_str)
        != Some("user")
    {
        messages.insert(
            0,
            json!({
                "role": "user",
                "content": [{ "type": "text", "text": "Continue." }]
            }),
        );
    }

    // 3rd prompt-cache breakpoint: mark the penultimate message's final block so long
    // multi-turn agentic loops achieve incremental KV prefix hits without busting the tail.
    if req.enable_prompt_caching && messages.len() >= 3 {
        let target_idx = messages.len() - 2;
        if let Some(last_block) = messages[target_idx]
            .get_mut("content")
            .and_then(Value::as_array_mut)
            .and_then(|arr| arr.last_mut())
            .and_then(Value::as_object_mut)
        {
            last_block.insert(
                "cache_control".into(),
                cache_control_ephemeral(req.prompt_cache_ttl.as_deref()),
            );
        }
    }

    let thinking_budget = req
        .reasoning_effort
        .and_then(|eff| thinking_budget_for_effort(eff, req.max_tokens));

    let mut body = serde_json::Map::new();
    body.insert("model".into(), Value::String(req.model.clone()));
    body.insert("max_tokens".into(), Value::from(req.max_tokens.max(1)));
    body.insert("stream".into(), Value::Bool(req.enable_streaming));
    body.insert("messages".into(), Value::Array(messages));

    // Anthropic prohibits explicit `temperature` overrides when extended `thinking` is enabled.
    if let Some(budget) = thinking_budget {
        body.insert(
            "thinking".into(),
            json!({
                "type": "enabled",
                "budget_tokens": budget,
            }),
        );
    } else {
        body.insert("temperature".into(), Value::from(req.temperature));
    }

    // System prompt with 1st explicit `cache_control` breakpoint
    let mut sys_parts: Vec<Value> = Vec::new();
    if !req.system_prompt.trim().is_empty() {
        let mut blk = json!({ "type": "text", "text": req.system_prompt });
        if req.enable_prompt_caching
            && let Some(m) = blk.as_object_mut()
        {
            m.insert(
                "cache_control".into(),
                cache_control_ephemeral(req.prompt_cache_ttl.as_deref()),
            );
        }
        sys_parts.push(blk);
    }
    for extra in extra_system_blocks {
        sys_parts.push(json!({ "type": "text", "text": extra }));
    }
    if !sys_parts.is_empty() {
        body.insert("system".into(), Value::Array(sys_parts));
    }

    // Canonical sorted `tools[]` with 2nd explicit `cache_control` breakpoint on last tool
    if !req.tools.is_empty() {
        let mut sorted: Vec<&ToolSpec> = req.tools.iter().collect();
        sorted.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.description.cmp(&b.description)));
        let last_idx = sorted.len().saturating_sub(1);
        let tools_arr: Vec<Value> = sorted
            .into_iter()
            .enumerate()
            .map(|(idx, t)| {
                let mut tool_val = json!({
                    "name": t.name,
                    "description": t.description,
                    "input_schema": canonicalize_json_value(&sanitize_tool_parameters(&t.parameters, false)),
                });
                if req.enable_prompt_caching
                    && idx == last_idx
                    && let Some(m) = tool_val.as_object_mut()
                {
                    m.insert(
                        "cache_control".into(),
                        cache_control_ephemeral(req.prompt_cache_ttl.as_deref()),
                    );
                }
                tool_val
            })
            .collect();
        body.insert("tools".into(), Value::Array(tools_arr));
        if req.disable_tool_calls {
            body.insert("tool_choice".into(), json!({ "type": "none" }));
        } else {
            body.insert("tool_choice".into(), json!({ "type": "auto" }));
        }
    }

    Value::Object(body)
}

#[derive(Default)]
struct AnthropicBlockState {
    kind: String,
    id: String,
    name: String,
    json_buf: String,
    thinking_buf: String,
    signature_buf: String,
    redacted_data: String,
}

#[derive(Default)]
pub struct AnthropicSseAccumulator {
    blocks: BTreeMap<usize, AnthropicBlockState>,
    pub finish_reason: Option<String>,
    usage: UsageStats,
    usage_dirty: bool,
}

impl AnthropicSseAccumulator {
    pub async fn flush_all(&mut self, tx: &mpsc::Sender<Result<LlmDelta>>) {
        let pending = std::mem::take(&mut self.blocks);
        for (_, blk) in pending {
            Self::emit_completed_block(blk, tx).await;
        }
        if self.usage_dirty {
            self.usage_dirty = false;
            let _ = tx.send(Ok(LlmDelta::Usage(self.usage.clone()))).await;
        }
    }

    async fn emit_completed_block(
        blk: AnthropicBlockState,
        tx: &mpsc::Sender<Result<LlmDelta>>,
    ) {
        match blk.kind.as_str() {
            "tool_use" if !blk.name.is_empty() => {
                let args: Value = match blk.json_buf.trim().is_empty() {
                    true => json!({}),
                    false => serde_json::from_str(&blk.json_buf)
                        .unwrap_or_else(|_| json!({ "_raw": blk.json_buf.trim() })),
                };
                let _ = tx
                    .send(Ok(LlmDelta::ToolCallComplete(ToolCall::new(
                        blk.id, blk.name, args,
                    ))))
                    .await;
            }
            "thinking" if !blk.signature_buf.is_empty() => {
                let _ = tx
                    .send(Ok(LlmDelta::ReasoningItem(json!({
                        "type": "thinking",
                        "thinking": blk.thinking_buf,
                        "signature": blk.signature_buf,
                    }))))
                    .await;
            }
            "redacted_thinking" if !blk.redacted_data.is_empty() => {
                let _ = tx
                    .send(Ok(LlmDelta::ReasoningItem(json!({
                        "type": "redacted_thinking",
                        "data": blk.redacted_data,
                    }))))
                    .await;
            }
            _ => {}
        }
    }
}

/// Processes one SSE line from Anthropic `/v1/messages`. Returns `Ok(true)` on `message_stop`.
pub async fn process_anthropic_sse_line(
    line: &str,
    acc: &mut AnthropicSseAccumulator,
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
    let val: Value = match serde_json::from_str(payload) {
        Ok(v) => v,
        Err(_) => return Ok(false),
    };

    let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match ev_type {
        "error" => {
            let msg = val
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Anthropic streaming error");
            return Err(ZenkoError::Provider(format!("Anthropic API error: {msg}")));
        }
        "message_start" => {
            if let Some(u) = val.get("message").and_then(|m| m.get("usage")) {
                let input = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let cache_read = u
                    .get("cache_read_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let cache_create = u
                    .get("cache_creation_input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                acc.usage.prompt_tokens = input.saturating_add(cache_read).saturating_add(cache_create);
                acc.usage.cache_read_tokens = cache_read;
                acc.usage_dirty = true;
            }
        }
        "content_block_start" => {
            let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(cb) = val.get("content_block") {
                let kind = cb
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let mut state = AnthropicBlockState {
                    kind: kind.clone(),
                    id: cb
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    name: cb
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    ..AnthropicBlockState::default()
                };
                if kind == "redacted_thinking" {
                    state.redacted_data = cb
                        .get("data")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                } else if kind == "text"
                    && let Some(t) = cb.get("text").and_then(Value::as_str)
                    && !t.is_empty()
                {
                    let _ = tx.send(Ok(LlmDelta::Text(t.to_string()))).await;
                } else if kind == "thinking"
                    && let Some(t) = cb.get("thinking").and_then(Value::as_str)
                    && !t.is_empty()
                {
                    state.thinking_buf.push_str(t);
                    let _ = tx.send(Ok(LlmDelta::Thinking(t.to_string()))).await;
                }
                acc.blocks.insert(idx, state);
            }
        }
        "content_block_delta" => {
            let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(delta) = val.get("delta") {
                match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                    "text_delta" => {
                        if let Some(t) = delta.get("text").and_then(Value::as_str)
                            && !t.is_empty()
                        {
                            let _ = tx.send(Ok(LlmDelta::Text(t.to_string()))).await;
                        }
                    }
                    "thinking_delta" => {
                        if let Some(t) = delta.get("thinking").and_then(Value::as_str)
                            && !t.is_empty()
                        {
                            if let Some(blk) = acc.blocks.get_mut(&idx) {
                                blk.thinking_buf.push_str(t);
                            }
                            let _ = tx.send(Ok(LlmDelta::Thinking(t.to_string()))).await;
                        }
                    }
                    "signature_delta" => {
                        if let Some(sig) = delta.get("signature").and_then(Value::as_str)
                            && let Some(blk) = acc.blocks.get_mut(&idx)
                        {
                            blk.signature_buf.push_str(sig);
                        }
                    }
                    "input_json_delta" => {
                        if let Some(pj) = delta.get("partial_json").and_then(Value::as_str)
                            && let Some(blk) = acc.blocks.get_mut(&idx)
                        {
                            blk.json_buf.push_str(pj);
                        }
                    }
                    _ => {}
                }
            }
        }
        "content_block_stop" => {
            let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            if let Some(blk) = acc.blocks.remove(&idx) {
                AnthropicSseAccumulator::emit_completed_block(blk, tx).await;
            }
        }
        "message_delta" => {
            if let Some(sr) = val
                .get("delta")
                .and_then(|d| d.get("stop_reason"))
                .and_then(Value::as_str)
            {
                acc.finish_reason = Some(sr.to_string());
            }
            if let Some(out_tok) = val
                .get("usage")
                .and_then(|u| u.get("output_tokens"))
                .and_then(Value::as_u64)
            {
                acc.usage.completion_tokens = out_tok;
                acc.usage_dirty = true;
            }
        }
        "message_stop" => {
            acc.flush_all(tx).await;
            return Ok(true);
        }
        _ => {}
    }

    Ok(false)
}

/// Emits deltas from a non-streaming Anthropic `/v1/messages` JSON response.
pub async fn emit_anthropic_non_streaming_response(
    val: &Value,
    tx: &mpsc::Sender<Result<LlmDelta>>,
) -> Result<()> {
    if let Some(err_msg) = val
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
    {
        return Err(ZenkoError::Provider(format!(
            "Anthropic API error: {err_msg}"
        )));
    }
    if let Some(content) = val.get("content").and_then(Value::as_array) {
        for blk in content {
            match blk.get("type").and_then(Value::as_str).unwrap_or("") {
                "thinking" => {
                    if let Some(t) = blk.get("thinking").and_then(Value::as_str)
                        && !t.is_empty()
                    {
                        let _ = tx.send(Ok(LlmDelta::Thinking(t.to_string()))).await;
                    }
                    if blk.get("signature").and_then(Value::as_str).is_some() {
                        let _ = tx.send(Ok(LlmDelta::ReasoningItem(blk.clone()))).await;
                    }
                }
                "redacted_thinking" => {
                    let _ = tx.send(Ok(LlmDelta::ReasoningItem(blk.clone()))).await;
                }
                "text" => {
                    if let Some(t) = blk.get("text").and_then(Value::as_str)
                        && !t.is_empty()
                    {
                        let _ = tx.send(Ok(LlmDelta::Text(t.to_string()))).await;
                    }
                }
                "tool_use" => {
                    let id = blk
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let name = blk
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let input = blk.get("input").cloned().unwrap_or_else(|| json!({}));
                    if !name.is_empty() {
                        let _ = tx
                            .send(Ok(LlmDelta::ToolCallComplete(ToolCall::new(id, name, input))))
                            .await;
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(u) = val.get("usage") {
        let input = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache_read = u
            .get("cache_read_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let cache_create = u
            .get("cache_creation_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let out_tok = u.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
        let _ = tx
            .send(Ok(LlmDelta::Usage(UsageStats {
                prompt_tokens: input.saturating_add(cache_read).saturating_add(cache_create),
                completion_tokens: out_tok,
                cache_read_tokens: cache_read,
                cost_usd: 0.0,
            })))
            .await;
    }
    let finish_reason = val
        .get("stop_reason")
        .and_then(Value::as_str)
        .map(String::from);
    let _ = tx.send(Ok(LlmDelta::Done { finish_reason })).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{ChatMessage, RiskLevel};

    fn mk_user(text: &str) -> ChatMessage {
        ChatMessage {
            role: EventRole::User,
            content: text.into(),
            name: None,
            tool_call_id: None,
            tool_calls: vec![],
            reasoning_content: None,
            reasoning_items: vec![],
            images: vec![],
        }
    }

    fn mk_tool(id: &str, name: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: EventRole::Tool,
            content: content.into(),
            name: Some(name.into()),
            tool_call_id: Some(id.into()),
            tool_calls: vec![],
            reasoning_content: None,
            reasoning_items: vec![],
            images: vec![],
        }
    }

    #[test]
    fn anthropic_request_enforces_alternation_cache_breakpoints_and_thinking_temp_rule() {
        let req = ChatRequest {
            session_id: "s1".into(),
            model: "claude-sonnet-4-6".into(),
            fallbacks: vec![],
            system_prompt: "You are Zenko.".into(),
            messages: vec![
                mk_user("Read foo.rs"),
                ChatMessage {
                    role: EventRole::Assistant,
                    content: String::new(),
                    name: None,
                    tool_call_id: None,
                    tool_calls: vec![ToolCall::new("toolu_1", "read_file", json!({"path": "foo.rs"}))],
                    reasoning_content: None,
                    reasoning_items: vec![json!({
                        "type": "thinking",
                        "thinking": "Need to read foo.rs",
                        "signature": "sig_opaque_123"
                    })],
                    images: vec![],
                },
                mk_tool("toolu_1", "read_file", "fn main() {}"),
                mk_user("Now explain it"),
            ],
            tools: vec![ToolSpec {
                name: "read_file".into(),
                description: "Read file".into(),
                parameters: json!({"type": "object", "properties": {}}),
                risk: RiskLevel::Safe,
            }],
            disable_tool_calls: false,
            temperature: 0.2,
            max_tokens: 16_384,
            enable_streaming: true,
            enable_prompt_caching: true,
            sticky_session_routing: false,
            provider_sort: String::new(),
            reasoning_effort: Some(ReasoningEffort::Medium),
            prompt_cache_key: None,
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

        let body = build_anthropic_request_body(&req);
        assert!(body.get("temperature").is_none(), "temperature must be omitted when thinking is enabled");
        assert_eq!(body["thinking"]["budget_tokens"], 6_144);
        assert_eq!(body["system"][0]["cache_control"]["ttl"], "5m");
        assert!(body["tools"][0].get("cache_control").is_some());
        // Adjacent tool_result + user message must merge cleanly into ONE `user` turn
        let msgs = body["messages"].as_array().expect("messages array");
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[1]["content"][0]["type"], "thinking");
        assert_eq!(msgs[1]["content"][0]["signature"], "sig_opaque_123");
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[2]["content"][0]["type"], "tool_result");
        assert_eq!(msgs[2]["content"][1]["type"], "text");

        // Verify explicit 1h prompt_cache_ttl override propagates to cache_control breakpoints
        let mut req_1h = req;
        req_1h.prompt_cache_ttl = Some("1h".into());
        let body_1h = build_anthropic_request_body(&req_1h);
        assert_eq!(body_1h["system"][0]["cache_control"]["ttl"], "1h");
        assert_eq!(body_1h["tools"][0]["cache_control"]["ttl"], "1h");
    }

    #[tokio::test]
    async fn malformed_anthropic_tool_json_preserves_underscore_raw_for_repair() {
        let (tx, mut rx) = mpsc::channel(4);
        let blk = AnthropicBlockState {
            kind: "tool_use".into(),
            id: "toolu_bad".into(),
            name: "read_file".into(),
            json_buf: "{\"path\":\"Cargo.toml\",".into(),
            ..Default::default()
        };
        AnthropicSseAccumulator::emit_completed_block(blk, &tx).await;
        drop(tx);
        let Some(Ok(LlmDelta::ToolCallComplete(tc))) = rx.recv().await else {
            panic!("expected ToolCallComplete");
        };
        assert_eq!(tc.arguments["_raw"], json!("{\"path\":\"Cargo.toml\","));
    }
}
