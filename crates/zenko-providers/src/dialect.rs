//! Declarative wire-dialect dispatch for OpenRouter, MiniMax, and OpenAI-compatible APIs.
//! Pure `match` expressions over `ProviderDialect` — zero `if/else` ladders, zero hardcoded URLs.

use crate::schema::{
    compile_strict_json_schema, normalize_chat_tool_call_id, sanitize_tool_parameters,
};
use reqwest::RequestBuilder;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use zenko_core::{
    ChatRequest, EventRole, MINIMAX_TEMP_MAX, MINIMAX_TEMP_MIN, PROVIDER_HTTP_REFERER,
    PROVIDER_X_TITLE, ProviderDescriptor, ProviderDialect, ToolSpec, find_provider,
};

/// Recursively canonicalizes JSON object keys in deterministic lexicographical order
/// (`CacheAligner`) so tool schemas (including dynamically discovered MCP schemas)
/// produce byte-identical wire payloads across turns and restarts for provider KV caches.
pub fn canonicalize_json_value(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let sorted: BTreeMap<&str, Value> = map
                .iter()
                .map(|(k, v)| (k.as_str(), canonicalize_json_value(v)))
                .collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.to_string(), v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_json_value).collect()),
        other => other.clone(),
    }
}

/// Resolves wire dialect from explicit provider ID, falling back to host inspection for `custom`.
pub fn resolve_dialect(provider_id: &str, base_url: &str) -> ProviderDialect {
    let desc = find_provider(provider_id);
    match desc.dialect {
        ProviderDialect::OpenAiCompat if desc.id == "custom" => {
            let lower = base_url.to_ascii_lowercase();
            match (
                lower.contains("openrouter.ai"),
                lower.contains("minimax"),
                lower.contains("api.anthropic.com"),
            ) {
                (true, _, _) => ProviderDialect::OpenRouter,
                (_, true, _) => ProviderDialect::MiniMax,
                (_, _, true) => ProviderDialect::Anthropic,
                _ => ProviderDialect::OpenAiCompat,
            }
        }
        explicit => explicit,
    }
}

/// Builds the JSON payload for `/chat/completions` according to the active provider dialect
/// using permissive capability flags (for backward-compatible callers and tests).
pub fn build_request_body(dialect: ProviderDialect, req: &ChatRequest) -> Value {
    build_request_body_with_caps(dialect, None, true, true, true, true, false, false, true, req)
}

/// Builds the JSON payload for `/chat/completions` honoring a provider's declared protocol
/// capabilities (e.g. omitting `stream_options`, `prompt_cache_key`, `extra_content`, and
/// `reasoning_effort` on strict validators like Mistral AI and Cohere to prevent HTTP 400/422 errors).
pub fn build_request_body_for_descriptor(
    dialect: ProviderDialect,
    desc: &ProviderDescriptor,
    req: &ChatRequest,
) -> Value {
    let is_openrouter_gemini = dialect == ProviderDialect::OpenRouter
        && req.model.to_ascii_lowercase().starts_with("google/gemini");
    build_request_body_with_caps(
        dialect,
        Some(desc.id),
        desc.supports_stream_options,
        desc.supports_prompt_cache_key,
        desc.supports_reasoning_effort,
        desc.supports_tool_extra_content,
        desc.id == zenko_core::PROVIDER_ID_GEMINI || is_openrouter_gemini,
        desc.supports_strict_tool_schemas(),
        desc.supports_structured_output_schema(),
        req,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_request_body_with_caps(
    dialect: ProviderDialect,
    provider_id: Option<&str>,
    supports_stream_options: bool,
    supports_prompt_caching: bool,
    supports_reasoning_effort: bool,
    supports_tool_extra_content: bool,
    inject_gemini_thought_signature_fallback: bool,
    supports_strict_tools: bool,
    supports_structured_output: bool,
    req: &ChatRequest,
) -> Value {
    let strict_object_props = provider_id == Some(zenko_core::PROVIDER_ID_GEMINI)
        || (dialect == ProviderDialect::OpenRouter
            && req.model.to_ascii_lowercase().starts_with("google/gemini"));
    // Only emit historical `reasoning_content` on dialects/providers known to accept it
    // (avoiding HTTP 400 unknown-field rejections on strict Mistral/Cohere/Gemini/OpenAI validators).
    let emit_reasoning_content = matches!(
        dialect,
        ProviderDialect::OpenRouter | ProviderDialect::MiniMax
    ) || matches!(
        provider_id,
        None | Some("deepseek")
            | Some("ollama")
            | Some(zenko_core::PROVIDER_ID_LLAMA_CPP)
            | Some("zai")
            | Some("opencode_zen")
            | Some("custom")
    );
    let mut empty_id_queue: VecDeque<String> = VecDeque::new();
    let mut empty_id_seq: usize = 0;
    let mut messages = Vec::with_capacity(req.messages.len() + 1);

    if !req.system_prompt.trim().is_empty() {
        let sys_msg = match (dialect, req.enable_prompt_caching) {
            (ProviderDialect::OpenRouter, true) => json!({
                "role": "system",
                "content": [{
                    "type": "text",
                    "text": req.system_prompt,
                    "cache_control": { "type": "ephemeral" }
                }]
            }),
            _ => json!({
                "role": "system",
                "content": req.system_prompt
            }),
        };
        messages.push(sys_msg);
    }

    let is_deepseek = provider_id == Some("deepseek");
    let is_zai = provider_id == Some("zai");
    let is_qwen = provider_id == Some(zenko_core::PROVIDER_ID_QWEN);
    let is_openai_direct = provider_id == Some("openai");
    let is_llama_cpp = provider_id == Some(zenko_core::PROVIDER_ID_LLAMA_CPP);
    let is_vllm_lmcache_kv = matches!(provider_id, Some("custom") | Some("ollama"));
    let model_lower = req.model.to_ascii_lowercase();
    let is_deepseek_thinking = is_deepseek
        && (model_lower.contains("reasoner")
            || model_lower.contains("r1")
            || model_lower.contains("thinking")
            || req.reasoning_effort.is_some());
    // DashScope Qwen explicit system cache breakpoint alongside OpenRouter
    if is_qwen
        && req.enable_prompt_caching
        && let Some(first_sys) = messages.first_mut()
        && first_sys.get("role").and_then(Value::as_str) == Some("system")
        && let Some(sys_text) = first_sys.get("content").and_then(Value::as_str).map(String::from)
    {
        *first_sys = json!({
            "role": "system",
            "content": [{
                "type": "text",
                "text": sys_text,
                "cache_control": { "type": "ephemeral" }
            }]
        });
    }
    // DeepSeek-V3.2 turn-scoped reasoning invariant: retain `reasoning_content` strictly within
    // the active user turn's tool-call loop (`idx > last_user_idx`), stripping prior turns so
    // prefix cache stays lean and DeepSeek never rejects stale reasoning chains.
    let last_user_idx = req
        .messages
        .iter()
        .rposition(|m| m.role == EventRole::User);

    for (msg_idx, msg) in req.messages.iter().enumerate() {
        match msg.role {
            EventRole::System => {
                messages.push(json!({ "role": "system", "content": msg.content }));
            }
            EventRole::User => {
                if msg.images.is_empty() {
                    messages.push(json!({ "role": "user", "content": msg.content }));
                } else {
                    let mut parts = Vec::with_capacity(msg.images.len() + 1);
                    parts.push(json!({ "type": "text", "text": msg.content }));
                    for img in &msg.images {
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": {
                                "url": format!("data:{};base64,{}", img.mime_type, img.data_base64)
                            }
                        }));
                    }
                    messages.push(json!({ "role": "user", "content": parts }));
                }
            }
            EventRole::Assistant => {
                let mut obj = serde_json::Map::new();
                obj.insert("role".into(), Value::String("assistant".into()));

                let cleaned_content = match is_qwen {
                    true => strip_empty_think_scaffolds(&msg.content),
                    false => msg.content.clone(),
                };
                match msg.tool_calls.is_empty() {
                    true => {
                        obj.insert("content".into(), Value::String(cleaned_content));
                    }
                    false => {
                        let calls: Vec<Value> = msg
                            .tool_calls
                            .iter()
                            .map(|tc| {
                                let norm_id = match tc.id.trim().is_empty() {
                                    true => {
                                        let id = normalize_chat_tool_call_id(
                                            "",
                                            provider_id,
                                            empty_id_seq,
                                        );
                                        empty_id_seq = empty_id_seq.saturating_add(1);
                                        empty_id_queue.push_back(id.clone());
                                        id
                                    }
                                    false => normalize_chat_tool_call_id(&tc.id, provider_id, 0),
                                };
                                let mut call_obj = serde_json::Map::new();
                                call_obj.insert("id".into(), Value::String(norm_id));
                                call_obj.insert("type".into(), Value::String("function".into()));
                                call_obj.insert(
                                    "function".into(),
                                    json!({
                                        "name": tc.name,
                                        "arguments": canonicalize_json_value(&tc.arguments).to_string()
                                    }),
                                );
                                if supports_tool_extra_content {
                                    match tc.extra_content {
                                        Some(ref extra) => {
                                            call_obj.insert("extra_content".into(), extra.clone());
                                        }
                                        None if inject_gemini_thought_signature_fallback => {
                                            call_obj.insert(
                                                "extra_content".into(),
                                                json!({
                                                    "google": {
                                                        "thought_signature": zenko_core::GEMINI_THOUGHT_SIGNATURE_SKIP_SENTINEL
                                                    }
                                                }),
                                            );
                                        }
                                        None => {}
                                    }
                                }
                                Value::Object(call_obj)
                            })
                            .collect();
                        let content_val = match cleaned_content.is_empty() {
                            true => Value::Null,
                            false => Value::String(cleaned_content),
                        };
                        obj.insert("content".into(), content_val);
                        obj.insert("tool_calls".into(), Value::Array(calls));
                    }
                }

                // Preserve interleaved reasoning state across multi-turn tool calls
                // (required by MiniMax M3/M4 & Z.ai GLM; DeepSeek keeps reasoning strictly
                // turn-scoped inside the active user turn after `last_user_idx`).
                let turn_scoped_reasoning =
                    is_deepseek || provider_id == Some(zenko_core::PROVIDER_ID_LLAMA_CPP);
                let allow_msg_reasoning = match turn_scoped_reasoning {
                    true => last_user_idx.is_none_or(|u_idx| msg_idx > u_idx),
                    false => true,
                };
                if emit_reasoning_content
                    && allow_msg_reasoning
                    && let Some(ref rc) = msg.reasoning_content
                    && !rc.trim().is_empty()
                {
                    obj.insert("reasoning_content".into(), Value::String(rc.clone()));
                }

                messages.push(Value::Object(obj));
            }
            EventRole::Tool => {
                let mut obj = serde_json::Map::new();
                obj.insert("role".into(), Value::String("tool".into()));
                let raw_tid = msg.tool_call_id.as_deref().unwrap_or("");
                let norm_tid = match raw_tid.trim().is_empty() {
                    true => empty_id_queue.pop_front().unwrap_or_else(|| {
                        let id = normalize_chat_tool_call_id("", provider_id, empty_id_seq);
                        empty_id_seq = empty_id_seq.saturating_add(1);
                        id
                    }),
                    false => normalize_chat_tool_call_id(raw_tid, provider_id, 0),
                };
                obj.insert("tool_call_id".into(), Value::String(norm_tid));
                if let Some(ref tool_name) = msg.name
                    && !tool_name.trim().is_empty() {
                        obj.insert("name".into(), Value::String(tool_name.clone()));
                    }
                obj.insert("content".into(), Value::String(msg.content.clone()));
                messages.push(Value::Object(obj));
            }
        }
    }

    let temperature = match dialect {
        ProviderDialect::MiniMax => req.temperature.clamp(MINIMAX_TEMP_MIN, MINIMAX_TEMP_MAX),
        _ => req
            .local_controls
            .sampling
            .as_ref()
            .and_then(|s| s.temperature)
            .unwrap_or(req.temperature),
    };

    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": req.enable_streaming,
        "max_tokens": req.max_tokens,
    });
    let explicit_sampling_temp = req
        .local_controls
        .sampling
        .as_ref()
        .and_then(|s| s.temperature)
        .is_some();
    if !is_deepseek_thinking
        && (!req.local_controls.omit_temperature || explicit_sampling_temp)
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert("temperature".into(), Value::from(temperature));
    }

    if let Some(obj) = body.as_object_mut() {
        if req.enable_streaming && supports_stream_options {
            obj.insert("stream_options".into(), json!({ "include_usage": true }));
        }

        if !req.tools.is_empty() {
            // CacheAligner: sort tool specs deterministically by name and canonicalize every
            // parameter schema's JSON keys so wire payloads stay byte-identical for KV caching.
            let mut sorted_tools: Vec<&ToolSpec> = req.tools.iter().collect();
            sorted_tools.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.description.cmp(&b.description)));
            let last_tool_idx = sorted_tools.len().saturating_sub(1);
            let attach_tool_cache =
                dialect == ProviderDialect::OpenRouter && req.enable_prompt_caching;
            let tools: Vec<Value> = sorted_tools
                .into_iter()
                .enumerate()
                .map(|(idx, t)| {
                    let (params, strict_flag) =
                        match supports_strict_tools && !req.disable_strict_schemas {
                            true => match compile_strict_json_schema(&t.parameters) {
                                Some(strict_s) => (strict_s, Some(true)),
                                None => (
                                    sanitize_tool_parameters(&t.parameters, strict_object_props),
                                    None,
                                ),
                            },
                            false => (
                                sanitize_tool_parameters(&t.parameters, strict_object_props),
                                None,
                            ),
                        };
                    let mut func_obj = serde_json::Map::new();
                    func_obj.insert("name".into(), Value::String(t.name.clone()));
                    func_obj.insert("description".into(), Value::String(t.description.clone()));
                    func_obj.insert("parameters".into(), params);
                    if let Some(s) = strict_flag {
                        func_obj.insert("strict".into(), Value::Bool(s));
                    }
                    let mut tool_val = json!({
                        "type": "function",
                        "function": Value::Object(func_obj),
                    });
                    if attach_tool_cache && idx == last_tool_idx
                        && let Some(m) = tool_val.as_object_mut() {
                            m.insert(
                                "cache_control".into(),
                                json!({ "type": "ephemeral" }),
                            );
                        }
                    tool_val
                })
                .collect();
            obj.insert("tools".into(), Value::Array(tools));
            // MiniMax strips `tools[]` server-side whenever `tool_choice == "none"`, invalidating
            // the entire conversation KV cache after the system prompt (~94% cache miss on wrap-up
            // synthesis). Keep `"auto"` on MiniMax so the frozen tool prefix stays byte-identical
            // while synthesis prompt instructions + runtime stream consumer suppress tool execution.
            let tool_choice = match (
                dialect,
                req.disable_tool_calls,
                req.local_controls.tool_choice_override.as_deref(),
            ) {
                (ProviderDialect::MiniMax, _, _) => "auto",
                (_, true, _) => "none",
                (_, false, Some(override_choice)) if !override_choice.trim().is_empty() => {
                    override_choice.trim()
                }
                (_, false, _) => "auto",
            };
            obj.insert("tool_choice".into(), Value::String(tool_choice.into()));
            if let Some(parallel) = req.local_controls.parallel_tool_calls {
                obj.insert(
                    zenko_core::LLAMA_CPP_FIELD_PARALLEL_TOOL_CALLS.into(),
                    Value::Bool(parallel),
                );
            }
        }

        // Native provider constrained decoding (`response_format: { type: "json_schema" }`)
        // activates OpenAI / Ollama / vLLM / SGLang XGrammar & llguidance decoding on final
        // structured responses without interfering with mid-loop tool-calling turns.
        if supports_structured_output
            && !req.disable_strict_schemas
            && (req.tools.is_empty() || req.disable_tool_calls)
            && let Some(ref out_schema) = req.output_schema
        {
            let (compiled, is_strict) = match compile_strict_json_schema(out_schema) {
                Some(strict_s) => (strict_s, true),
                None => (
                    sanitize_tool_parameters(out_schema, strict_object_props),
                    false,
                ),
            };
            obj.insert(
                "response_format".into(),
                json!({
                    "type": "json_schema",
                    "json_schema": {
                        "name": zenko_core::STRUCTURED_OUTPUT_SCHEMA_NAME,
                        "strict": is_strict,
                        "schema": compiled,
                    }
                }),
            );
        }

        // OpenRouter / Qwen DashScope multi-breakpoint KV caching: place a cache breakpoint on
        // the latest stable user/assistant message before the tail (plus midpoint on Qwen >= 8 msgs).
        if (dialect == ProviderDialect::OpenRouter || is_qwen)
            && req.enable_prompt_caching
            && let Some(arr) = obj.get_mut("messages").and_then(Value::as_array_mut)
            && arr.len() >= 4
        {
            let mark_ephemeral_at = |msgs: &mut Vec<Value>, idx: usize| {
                if let Some(mobj) = msgs.get_mut(idx).and_then(Value::as_object_mut)
                    && let Some(text) = mobj.get("content").and_then(Value::as_str).map(String::from)
                    && !text.is_empty()
                {
                    mobj.insert(
                        "content".into(),
                        json!([{
                            "type": "text",
                            "text": text,
                            "cache_control": { "type": "ephemeral" }
                        }]),
                    );
                }
            };
            let target_idx = arr
                .iter()
                .enumerate()
                .take(arr.len() - 1)
                .skip(1)
                .rev()
                .find(|(_, m)| {
                    let role = m.get("role").and_then(Value::as_str);
                    let has_text = m
                        .get("content")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty());
                    has_text && matches!(role, Some("user") | Some("assistant"))
                })
                .map(|(i, _)| i);
            if let Some(idx) = target_idx {
                mark_ephemeral_at(arr, idx);
            }
            if is_qwen && arr.len() >= 8 {
                let mid = arr.len() / 2;
                if target_idx != Some(mid)
                    && matches!(
                        arr[mid].get("role").and_then(Value::as_str),
                        Some("user") | Some("assistant")
                    )
                {
                    mark_ephemeral_at(arr, mid);
                }
            }
        }

        match dialect {
            ProviderDialect::OpenRouter => {
                obj.insert("usage".into(), json!({ "include": true }));
                if req.sticky_session_routing && !req.session_id.is_empty() {
                    obj.insert("session_id".into(), Value::String(req.session_id.clone()));
                }
                if !req.fallbacks.is_empty() {
                    let mut models = Vec::with_capacity(req.fallbacks.len() + 1);
                    models.push(Value::String(req.model.clone()));
                    for fb in &req.fallbacks {
                        if let Some((desc, model_id)) = zenko_core::parse_fallback_route(fb, "openrouter")
                            && desc.id == "openrouter"
                            && model_id != req.model
                        {
                            models.push(Value::String(model_id.to_string()));
                        }
                    }
                    if models.len() > 1 {
                        obj.insert("models".into(), Value::Array(models));
                    }
                }
                if !req.provider_sort.is_empty() {
                    obj.insert(
                        "provider".into(),
                        json!({
                            "sort": req.provider_sort,
                            "allow_fallbacks": true
                        }),
                    );
                }
                if let Some(effort) = req.reasoning_effort {
                    obj.insert(
                        "reasoning".into(),
                        json!({ "effort": effort.openrouter_effort_str() }),
                    );
                }
            }
            ProviderDialect::MiniMax => {
                // Separate thinking into dedicated reasoning_content / reasoning_details fields.
                obj.insert("reasoning_split".into(), Value::Bool(true));
            }
            ProviderDialect::OpenAiCompat
            | ProviderDialect::OpenAiResponses
            | ProviderDialect::Anthropic => {
                // LMCache / vLLM / SGLang / OpenAI sticky prefix-routing key anchored on (SystemBase, ToolCatalog).
                if req.enable_prompt_caching
                    && supports_prompt_caching
                    && let Some(ref key) = req.prompt_cache_key
                    && !key.trim().is_empty()
                {
                    obj.insert("prompt_cache_key".into(), Value::String(key.clone()));
                }
                if is_deepseek && req.reasoning_effort.is_some() && !model_lower.contains("reasoner")
                {
                    obj.insert("thinking".into(), json!({ "type": "enabled" }));
                }
                if is_zai {
                    // Z.ai GLM-4.7/5/5.4 thinking models preserve KV prefix via `clear_thinking: false`;
                    // non-thinking GLM-4-flash/air models without explicit effort stay clean without invalid fields.
                    let is_glm_thinking_family = model_lower.contains("glm-4.7")
                        || model_lower.contains("glm-5")
                        || model_lower.contains("glm-z")
                        || req.reasoning_effort.is_some();
                    if is_glm_thinking_family {
                        obj.insert(
                            "thinking".into(),
                            json!({ "type": "enabled", "clear_thinking": false }),
                        );
                    }
                }
                if is_qwen {
                    let enable_qwen_thinking = req.reasoning_effort.is_some()
                        || model_lower.contains("qwq")
                        || model_lower.contains("thinking");
                    obj.insert("enable_thinking".into(), Value::Bool(enable_qwen_thinking));
                }
                if is_openai_direct
                    && req.enable_prompt_caching
                    && let Some(ref ttl) = req.prompt_cache_ttl
                    && matches!(ttl.trim(), "24h" | "in_memory")
                {
                    obj.insert(
                        "prompt_cache_retention".into(),
                        Value::String(ttl.trim().to_string()),
                    );
                }
                if is_vllm_lmcache_kv && req.enable_prompt_caching {
                    if let Some(ref salt) = req.cache_salt
                        && !salt.trim().is_empty()
                    {
                        obj.insert("cache_salt".into(), Value::String(salt.clone()));
                    }
                    if req.skip_kv_cache_save {
                        obj.insert(
                            "kv_transfer_params".into(),
                            json!({ "lmcache.skip_save": true }),
                        );
                    }
                }
                if is_llama_cpp {
                    // Native llama-server / ik_llama.cpp KV-cache protocol:
                    // `cache_prompt` disables KV persistence on tainted/quarantined sessions,
                    // `id_slot` pins each session to a deterministic KV slot, and `n_keep` pins
                    // Tier-1+Tier-2 prefix tokens across server-side context shifts.
                    let allow_cache = req.enable_prompt_caching && !req.skip_kv_cache_save;
                    obj.insert(
                        zenko_core::LLAMA_CPP_FIELD_CACHE_PROMPT.into(),
                        Value::Bool(allow_cache),
                    );
                    if allow_cache {
                        if let Some(slot_id) = req.llama_slot_id
                            && slot_id >= 0
                        {
                            obj.insert(
                                zenko_core::LLAMA_CPP_FIELD_ID_SLOT.into(),
                                json!(slot_id),
                            );
                        }
                        if let Some(n_keep) = req.llama_n_keep
                            && n_keep > 0
                        {
                            obj.insert(
                                zenko_core::LLAMA_CPP_FIELD_N_KEEP.into(),
                                json!(n_keep),
                            );
                        }
                    }

                    // Local sampling overrides (preserves model-specific CLI settings when unset).
                    if let Some(ref samp) = req.local_controls.sampling {
                        if let Some(top_p) = samp.top_p {
                            obj.insert(zenko_core::LLAMA_CPP_FIELD_TOP_P.into(), Value::from(top_p));
                        }
                        if let Some(top_k) = samp.top_k {
                            obj.insert(zenko_core::LLAMA_CPP_FIELD_TOP_K.into(), Value::from(top_k));
                        }
                        if let Some(min_p) = samp.min_p {
                            obj.insert(zenko_core::LLAMA_CPP_FIELD_MIN_P.into(), Value::from(min_p));
                        }
                        if let Some(rp) = samp.repeat_penalty {
                            obj.insert(
                                zenko_core::LLAMA_CPP_FIELD_REPEAT_PENALTY.into(),
                                Value::from(rp),
                            );
                        }
                        if let Some(pp) = samp.presence_penalty {
                            obj.insert(
                                zenko_core::LLAMA_CPP_FIELD_PRESENCE_PENALTY.into(),
                                Value::from(pp),
                            );
                        }
                    }

                    if let Some(ref kwargs) = req.local_controls.chat_template_kwargs {
                        obj.insert(
                            zenko_core::LLAMA_CPP_FIELD_CHAT_TEMPLATE_KWARGS.into(),
                            kwargs.clone(),
                        );
                    }
                    if let Some(tb) = req.local_controls.thinking_budget_tokens {
                        obj.insert(
                            zenko_core::LLAMA_CPP_FIELD_THINKING_BUDGET_TOKENS.into(),
                            json!(tb),
                        );
                    }

                    // CRITICAL ik_llama.cpp INVARIANT: NEVER emit custom `grammar` alongside
                    // OpenAI `tools[]` (ik_llama.cpp rejects both with HTTP 400 "Cannot use
                    // custom grammar constraints with tools."). Custom GBNF is attached strictly
                    // when `req.tools.is_empty()`.
                    if req.tools.is_empty()
                        && let Some(ref grammar) = req.local_controls.grammar
                        && !grammar.trim().is_empty()
                    {
                        obj.insert(
                            zenko_core::LLAMA_CPP_FIELD_GRAMMAR.into(),
                            Value::String(grammar.clone()),
                        );
                        if req.local_controls.grammar_lazy {
                            obj.insert(
                                zenko_core::LLAMA_CPP_FIELD_GRAMMAR_LAZY.into(),
                                Value::Bool(true),
                            );
                            if !req.local_controls.grammar_triggers.is_empty() {
                                let triggers: Vec<Value> = req
                                    .local_controls
                                    .grammar_triggers
                                    .iter()
                                    .map(|t| {
                                        json!({
                                            "type": zenko_core::LLAMA_CPP_GRAMMAR_TRIGGER_TYPE_WORD,
                                            "value": t.word,
                                        })
                                    })
                                    .collect();
                                obj.insert(
                                    zenko_core::LLAMA_CPP_FIELD_GRAMMAR_TRIGGERS.into(),
                                    Value::Array(triggers),
                                );
                            }
                        }
                    }
                }
                if supports_reasoning_effort && let Some(effort) = req.reasoning_effort {
                    obj.insert(
                        "reasoning_effort".into(),
                        Value::String(effort.openai_effort_str().into()),
                    );
                }
            }
        }
    }

    body
}

/// Strips empty `<think></think>` / `<think>\n\n</think>` Jinja cache-busting scaffolds emitted
/// by Qwen3/3.5/3.6 history templates without touching real reasoning content (zero regex).
pub fn strip_empty_think_scaffolds(raw: &str) -> String {
    let mut s = raw;
    loop {
        let trimmed = s.trim_start();
        let Some(after_open) = trimmed.strip_prefix("<think>") else {
            break;
        };
        let Some(close_idx) = after_open.find("</think>") else {
            break;
        };
        if after_open[..close_idx].trim().is_empty() {
            s = after_open[close_idx + "</think>".len()..].trim_start();
            continue;
        }
        break;
    }
    s.to_string()
}

/// Applies provider-specific HTTP headers onto a request builder.
pub fn apply_chat_headers(
    dialect: ProviderDialect,
    req_builder: RequestBuilder,
    chat_req: &ChatRequest,
) -> RequestBuilder {
    match dialect {
        ProviderDialect::OpenRouter => {
            let mut b = req_builder
                .header("HTTP-Referer", PROVIDER_HTTP_REFERER)
                .header("X-Title", PROVIDER_X_TITLE);
            if chat_req.sticky_session_routing && !chat_req.session_id.is_empty() {
                b = b.header("x-session-id", &chat_req.session_id);
            }
            b
        }
        ProviderDialect::Anthropic => {
            req_builder.header("anthropic-version", zenko_core::ANTHROPIC_API_VERSION)
        }
        ProviderDialect::MiniMax
        | ProviderDialect::OpenAiCompat
        | ProviderDialect::OpenAiResponses => req_builder,
    }
}

/// Primary endpoint used to verify API key connectivity for a given dialect.
pub fn verify_endpoint(dialect: ProviderDialect, base_url: &str) -> String {
    match dialect {
        ProviderDialect::OpenRouter => format!("{base_url}/key"),
        ProviderDialect::Anthropic
        | ProviderDialect::MiniMax
        | ProviderDialect::OpenAiCompat
        | ProviderDialect::OpenAiResponses => format!("{base_url}/models"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{ChatMessage, ToolCall};

    fn sample_request(temp: f32) -> ChatRequest {
        ChatRequest {
            session_id: "sess_1".into(),
            model: "MiniMax-M3.1-Flash".into(),
            fallbacks: vec!["MiniMax-M2.7".into()],
            system_prompt: "You are Zenko.".into(),
            messages: vec![
                ChatMessage {
                    role: EventRole::User,
                    content: "check files".into(),
                    reasoning_content: None,
                    reasoning_items: vec![],
                    tool_calls: vec![],
                    tool_call_id: None,
                    name: None,
                    images: Vec::new(),
                },
                ChatMessage {
                    role: EventRole::Assistant,
                    content: String::new(),
                    reasoning_content: Some("Need to read README first".into()),
                    reasoning_items: vec![],
                    tool_calls: vec![ToolCall {
                        id: "call_1".into(),
                        name: "read_file".into(),
                        arguments: json!({"path": "README.md"}),
                        extra_content: None,
                    }],
                    tool_call_id: None,
                    name: None,
                    images: Vec::new(),
                },
            ],
            tools: vec![],
            disable_tool_calls: false,
            temperature: temp,
            max_tokens: 1024,
            enable_streaming: true,
            enable_prompt_caching: true,
            sticky_session_routing: true,
            provider_sort: "price".into(),
            reasoning_effort: Some(zenko_core::ReasoningEffort::High),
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
        }
    }

    #[test]
    fn openai_compat_dialect_emits_prompt_cache_key_when_caching_enabled() {
        let mut req = sample_request(0.2);
        req.prompt_cache_key = Some("zk-pfx-0123456789abcdef01234567".into());
        let body = build_request_body(ProviderDialect::OpenAiCompat, &req);
        assert_eq!(
            body["prompt_cache_key"],
            Value::String("zk-pfx-0123456789abcdef01234567".into())
        );

        req.enable_prompt_caching = false;
        let disabled = build_request_body(ProviderDialect::OpenAiCompat, &req);
        assert!(disabled.get("prompt_cache_key").is_none());
    }

    #[test]
    fn minimax_dialect_sets_reasoning_split_clamps_temp_and_keeps_thinking() {
        let body = build_request_body(ProviderDialect::MiniMax, &sample_request(0.0));
        assert_eq!(body["reasoning_split"], Value::Bool(true));
        let temp = body["temperature"].as_f64().expect("temp");
        assert!((temp - MINIMAX_TEMP_MIN as f64).abs() < 1e-4);
        assert!(body.get("provider").is_none());
        assert!(body.get("models").is_none());
        assert_eq!(
            body["messages"][2]["reasoning_content"],
            Value::String("Need to read README first".into())
        );

        let high = build_request_body(ProviderDialect::MiniMax, &sample_request(1.9));
        let high_temp = high["temperature"].as_f64().expect("high temp");
        assert!((high_temp - MINIMAX_TEMP_MAX as f64).abs() < 1e-4);
    }

    #[test]
    fn openrouter_dialect_adds_cache_control_fallbacks_and_routing() {
        let mut req = sample_request(0.2);
        req.tools.push(zenko_core::ToolSpec {
            name: "read_file".into(),
            description: "Read file".into(),
            parameters: json!({"type": "object"}),
            risk: zenko_core::RiskLevel::Safe,
        });
        req.messages.push(ChatMessage {
            role: EventRole::Tool,
            content: "README contents".into(),
            reasoning_content: None,
            reasoning_items: Vec::new(),
            tool_calls: vec![],
            tool_call_id: Some("call_1".into()),
            name: Some("read_file".into()),
            images: Vec::new(),
        });
        req.messages.push(ChatMessage {
            role: EventRole::User,
            content: "next step".into(),
            reasoning_content: None,
            reasoning_items: Vec::new(),
            tool_calls: vec![],
            tool_call_id: None,
            name: None,
            images: Vec::new(),
        });
        let body = build_request_body(ProviderDialect::OpenRouter, &req);
        assert!(body["messages"][0]["content"].is_array());
        assert_eq!(body["tools"][0]["cache_control"]["type"], "ephemeral");
        // Tool messages must remain string content (never array blocks) and preserve `name`
        assert!(body["messages"][3]["content"].is_string());
        assert_eq!(body["messages"][3]["name"], Value::String("read_file".into()));
        // Penultimate user message receives the 3rd KV cache breakpoint
        assert!(body["messages"][1]["content"].is_array());
        assert_eq!(
            body["messages"][1]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert_eq!(body["session_id"], Value::String("sess_1".into()));
        assert_eq!(body["models"][1], Value::String("MiniMax-M2.7".into()));
        assert_eq!(body["provider"]["sort"], Value::String("price".into()));
        assert_eq!(body["reasoning"]["effort"], Value::String("high".into()));
        assert!(body.get("reasoning_split").is_none());
    }

    #[test]
    fn openrouter_dialect_filters_cross_provider_fallbacks_for_runtime_failover() {
        let mut req = sample_request(0.2);
        req.fallbacks = vec![
            "groq::openai/gpt-oss-120b".into(),
            "openrouter::qwen/qwen3-coder:free".into(),
            "gemini::gemini-2.5-flash".into(),
        ];
        let body = build_request_body(ProviderDialect::OpenRouter, &req);
        let models = body["models"].as_array().expect("models array");
        assert_eq!(models.len(), 2);
        assert_eq!(models[1], Value::String("qwen/qwen3-coder:free".into()));

        // Only cross-provider fallbacks -> omit OpenRouter `models` array entirely.
        req.fallbacks = vec!["groq::openai/gpt-oss-120b".into()];
        let body_cross_only = build_request_body(ProviderDialect::OpenRouter, &req);
        assert!(body_cross_only.get("models").is_none());
    }

    #[test]
    fn resolves_custom_minimax_host_dialect() {
        assert_eq!(
            resolve_dialect("minimax", "https://api.minimax.io/v1"),
            ProviderDialect::MiniMax
        );
        assert_eq!(
            resolve_dialect("custom", "https://api.minimaxi.com/v1"),
            ProviderDialect::MiniMax
        );
        assert_eq!(
            resolve_dialect("openrouter", "https://openrouter.ai/api/v1"),
            ProviderDialect::OpenRouter
        );
    }

    #[test]
    fn cache_aligner_sorts_tools_and_canonicalizes_nested_schema_keys() {
        let mut req_a = sample_request(0.2);
        req_a.tools = vec![
            ToolSpec {
                name: "zeta_tool".into(),
                description: "Zeta".into(),
                parameters: json!({
                    "type": "object",
                    "required": ["b", "a"],
                    "properties": {
                        "z": { "type": "string", "description": "last" },
                        "a": { "type": "integer", "minimum": 1 }
                    }
                }),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "alpha_tool".into(),
                description: "Alpha".into(),
                parameters: json!({
                    "properties": { "x": { "type": "boolean" } },
                    "type": "object"
                }),
                risk: zenko_core::RiskLevel::Safe,
            },
        ];

        let mut req_b = sample_request(0.2);
        req_b.tools = vec![
            ToolSpec {
                name: "alpha_tool".into(),
                description: "Alpha".into(),
                parameters: json!({
                    "type": "object",
                    "properties": { "x": { "type": "boolean" } }
                }),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "zeta_tool".into(),
                description: "Zeta".into(),
                parameters: json!({
                    "properties": {
                        "a": { "minimum": 1, "type": "integer" },
                        "z": { "description": "last", "type": "string" }
                    },
                    "required": ["b", "a"],
                    "type": "object"
                }),
                risk: zenko_core::RiskLevel::Safe,
            },
        ];

        let body_a = build_request_body(ProviderDialect::OpenRouter, &req_a);
        let body_b = build_request_body(ProviderDialect::OpenRouter, &req_b);
        assert_eq!(
            serde_json::to_string(&body_a["tools"]).expect("ser a"),
            serde_json::to_string(&body_b["tools"]).expect("ser b"),
        );
        assert_eq!(body_a["tools"][0]["function"]["name"], "alpha_tool");
        assert_eq!(body_a["tools"][1]["function"]["name"], "zeta_tool");
        assert_eq!(body_a["tools"][1]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn disable_tool_calls_preserves_frozen_tools_prefix_with_tool_choice_none() {
        let mut active_req = sample_request(0.2);
        active_req.tools = vec![ToolSpec {
            name: "read_file".into(),
            description: "Read a file".into(),
            parameters: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            risk: zenko_core::RiskLevel::Safe,
        }];
        active_req.disable_tool_calls = false;

        let mut synth_req = active_req.clone();
        synth_req.disable_tool_calls = true;

        let active_mm = build_request_body(ProviderDialect::MiniMax, &active_req);
        let synth_mm = build_request_body(ProviderDialect::MiniMax, &synth_req);
        assert_eq!(active_mm["tool_choice"], "auto");
        assert_eq!(synth_mm["tool_choice"], "auto");
        assert_eq!(
            serde_json::to_string(&active_mm["tools"]).expect("ser active mm tools"),
            serde_json::to_string(&synth_mm["tools"]).expect("ser synth mm tools"),
        );

        let active_or = build_request_body(ProviderDialect::OpenRouter, &active_req);
        let synth_or = build_request_body(ProviderDialect::OpenRouter, &synth_req);
        assert_eq!(active_or["tool_choice"], "auto");
        assert_eq!(synth_or["tool_choice"], "none");
        assert_eq!(
            serde_json::to_string(&active_or["tools"]).expect("ser active or tools"),
            serde_json::to_string(&synth_or["tools"]).expect("ser synth or tools"),
        );
    }

    #[test]
    fn reasoning_effort_aliases_and_dialect_wire_mapping() {
        use zenko_core::ReasoningEffort;
        assert_eq!(ReasoningEffort::parse("fast"), Some(ReasoningEffort::Low));
        assert_eq!(ReasoningEffort::parse("balanced"), Some(ReasoningEffort::Medium));
        assert_eq!(ReasoningEffort::parse("deep"), Some(ReasoningEffort::High));
        assert_eq!(ReasoningEffort::parse("max"), Some(ReasoningEffort::Max));
        assert_eq!(ReasoningEffort::parse("xhigh"), Some(ReasoningEffort::Max));

        let mut req = sample_request(0.2);
        req.model = "openai/o3-mini".into();
        req.reasoning_effort = Some(ReasoningEffort::Max);

        let or_body = build_request_body(ProviderDialect::OpenRouter, &req);
        assert_eq!(or_body["reasoning"]["effort"], Value::String("xhigh".into()));

        let oai_body = build_request_body(ProviderDialect::OpenAiCompat, &req);
        assert_eq!(oai_body["reasoning_effort"], Value::String("high".into()));

        let mm_body = build_request_body(ProviderDialect::MiniMax, &req);
        assert_eq!(mm_body["reasoning_split"], Value::Bool(true));
        assert!(mm_body.get("reasoning_effort").is_none());
    }

    #[test]
    fn descriptor_caps_strip_unsupported_fields_for_mistral_and_cohere() {
        let mut req = sample_request(0.2);
        req.prompt_cache_key = Some("zk-pfx-abcdef".into());
        req.enable_streaming = true;
        req.enable_prompt_caching = true;
        req.reasoning_effort = Some(zenko_core::ReasoningEffort::High);

        for provider_id in ["mistral", "cohere"] {
            let desc = find_provider(provider_id);
            let body = build_request_body_for_descriptor(desc.dialect, desc, &req);
            assert!(
                body.get("stream_options").is_none(),
                "{provider_id} must omit stream_options to prevent HTTP 422"
            );
            assert!(
                body.get("prompt_cache_key").is_none(),
                "{provider_id} must omit prompt_cache_key"
            );
            assert!(
                body.get("reasoning_effort").is_none(),
                "{provider_id} must omit reasoning_effort"
            );
        }

        let groq = find_provider("groq");
        let groq_body = build_request_body_for_descriptor(groq.dialect, groq, &req);
        assert!(groq_body.get("stream_options").is_some());
        assert!(groq_body.get("prompt_cache_key").is_none());
        assert_eq!(
            groq_body["reasoning_effort"],
            Value::String("high".into())
        );

        // Gemini, DeepSeek, and xAI support provider-side prefix caching but reject unknown
        // OpenAI `prompt_cache_key` fields with HTTP 400 on `/chat/completions`.
        for provider_id in ["gemini", "deepseek", "xai"] {
            let desc = find_provider(provider_id);
            assert!(desc.supports_prompt_caching);
            assert!(!desc.supports_prompt_cache_key);
            let body = build_request_body_for_descriptor(desc.dialect, desc, &req);
            assert!(
                body.get("prompt_cache_key").is_none(),
                "{provider_id} must omit prompt_cache_key to avoid HTTP 400 unknown-field errors"
            );
        }

        let openai = find_provider("openai");
        let openai_body = build_request_body_for_descriptor(openai.dialect, openai, &req);
        assert_eq!(
            openai_body["prompt_cache_key"],
            Value::String("zk-pfx-abcdef".into())
        );

        // Gemini 2.5+ & OpenRouter echo `extra_content.google.thought_signature` on tool calls,
        // while strict providers (Mistral, Groq, OpenAI) strip it cleanly on failover.
        req.messages[1].tool_calls[0].extra_content = Some(json!({
            "google": { "thought_signature": "sig_gemini_turn1" }
        }));
        for provider_id in ["gemini", "openrouter"] {
            let desc = find_provider(provider_id);
            let body = build_request_body_for_descriptor(desc.dialect, desc, &req);
            assert_eq!(
                body["messages"][2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
                Value::String("sig_gemini_turn1".into()),
                "{provider_id} must echo Gemini thought_signature extra_content"
            );
        }
        for provider_id in ["mistral", "groq", "openai"] {
            let desc = find_provider(provider_id);
            let body = build_request_body_for_descriptor(desc.dialect, desc, &req);
            assert!(
                body["messages"][2]["tool_calls"][0].get("extra_content").is_none(),
                "{provider_id} must strip extra_content to prevent unknown-field errors on failover"
            );
        }

        // Cross-provider failover back to Gemini: when a historical tool call came from another
        // model (extra_content == None), Gemini receives Google's official validator skip sentinel
        // while OpenRouter/Mistral do NOT inject a synthetic sentinel.
        req.messages[1].tool_calls[0].extra_content = None;
        let gem_desc = find_provider("gemini");
        let gem_body = build_request_body_for_descriptor(gem_desc.dialect, gem_desc, &req);
        assert_eq!(
            gem_body["messages"][2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
            Value::String(zenko_core::GEMINI_THOUGHT_SIGNATURE_SKIP_SENTINEL.into())
        );
        let or_desc = find_provider("openrouter");
        let or_body = build_request_body_for_descriptor(or_desc.dialect, or_desc, &req);
        assert!(or_body["messages"][2]["tool_calls"][0].get("extra_content").is_none());
    }

    #[test]
    fn deepseek_turn_scoped_reasoning_and_zai_preserved_thinking() {
        let mk_user = |text: &str| ChatMessage {
            role: EventRole::User,
            content: text.into(),
            name: None,
            tool_call_id: None,
            tool_calls: vec![],
            reasoning_content: None,
            reasoning_items: vec![],
            images: vec![],
        };
        let mut req = sample_request(0.4);
        req.model = "deepseek-reasoner".into();
        req.reasoning_effort = Some(zenko_core::ReasoningEffort::Medium);
        req.messages = vec![
            mk_user("Turn 1 question"),
            ChatMessage {
                role: EventRole::Assistant,
                content: "Turn 1 answer".into(),
                name: None,
                tool_call_id: None,
                tool_calls: vec![],
                reasoning_content: Some("Old turn 1 thinking should be stripped".into()),
                reasoning_items: vec![],
                images: vec![],
            },
            mk_user("Turn 2 follow-up"),
            ChatMessage {
                role: EventRole::Assistant,
                content: String::new(),
                name: None,
                tool_call_id: None,
                tool_calls: vec![ToolCall::new("c1", "read_file", json!({"path": "a.rs"}))],
                reasoning_content: Some("Active turn 2 thinking must be preserved".into()),
                reasoning_items: vec![],
                images: vec![],
            },
            ChatMessage {
                role: EventRole::Tool,
                content: "fn a() {}".into(),
                name: Some("read_file".into()),
                tool_call_id: Some("c1".into()),
                tool_calls: vec![],
                reasoning_content: None,
                reasoning_items: vec![],
                images: vec![],
            },
        ];

        let ds = find_provider("deepseek");
        let ds_body = build_request_body_for_descriptor(ds.dialect, ds, &req);
        assert!(ds_body.get("temperature").is_none(), "DeepSeek thinking omits temperature");
        assert!(ds_body.get("reasoning_effort").is_none(), "DeepSeek does not use OpenAI reasoning_effort");
        assert!(
            ds_body["messages"][2].get("reasoning_content").is_none(),
            "Prior user-turn reasoning_content must be stripped on DeepSeek"
        );
        assert_eq!(
            ds_body["messages"][4]["reasoning_content"],
            Value::String("Active turn 2 thinking must be preserved".into())
        );

        let zai = find_provider("zai");
        req.model = "glm-5".into();
        let zai_body = build_request_body_for_descriptor(zai.dialect, zai, &req);
        assert_eq!(zai_body["thinking"]["type"], "enabled");
        assert_eq!(zai_body["thinking"]["clear_thinking"], false);
    }

    #[test]
    fn qwen_dashscope_hygiene_and_self_hosted_kv_cache_salt_and_skip_save() {
        let mut req = sample_request(0.2);
        req.model = "qwen3-coder-plus".into();
        req.enable_prompt_caching = true;
        req.reasoning_effort = Some(zenko_core::ReasoningEffort::High);
        req.messages[1].content = "<think>\n   \n</think>Done!".into();
        req.cache_salt = Some("salt_deadbeef12345678".into());
        req.skip_kv_cache_save = true;
        req.prompt_cache_ttl = Some("24h".into());

        // Qwen DashScope strips empty <think></think> scaffolds, emits enable_thinking + system breakpoint
        let qwen = find_provider(zenko_core::PROVIDER_ID_QWEN);
        let q_body = build_request_body_for_descriptor(qwen.dialect, qwen, &req);
        assert_eq!(q_body["enable_thinking"], Value::Bool(true));
        assert_eq!(
            q_body["messages"][0]["content"][0]["cache_control"]["type"],
            Value::String("ephemeral".into())
        );
        assert_eq!(
            q_body["messages"][2]["content"],
            Value::String("Done!".into())
        );

        // Self-hosted vLLM/SGLang/llama.cpp receives RFC 2104 cache_salt + lmcache.skip_save
        let custom = find_provider("custom");
        let c_body = build_request_body_for_descriptor(custom.dialect, custom, &req);
        assert_eq!(c_body["cache_salt"], Value::String("salt_deadbeef12345678".into()));
        assert_eq!(
            c_body["kv_transfer_params"]["lmcache.skip_save"],
            Value::Bool(true)
        );

        // OpenAI emits prompt_cache_retention when requested and omits self-hosted cache_salt
        let oai = find_provider("openai");
        let o_body = build_request_body_for_descriptor(oai.dialect, oai, &req);
        assert_eq!(o_body["prompt_cache_retention"], Value::String("24h".into()));
        assert!(o_body.get("cache_salt").is_none());
    }

    #[test]
    fn llama_cpp_dialect_emits_native_kv_slot_n_keep_and_taint_guard() {
        let mut req = sample_request(0.2);
        req.llama_slot_id = Some(2);
        req.llama_n_keep = Some(1024);
        req.cache_salt = Some("salt_should_not_emit_on_llama".into());
        let llama = find_provider(zenko_core::PROVIDER_ID_LLAMA_CPP);
        let body = build_request_body_for_descriptor(llama.dialect, llama, &req);
        assert_eq!(body["cache_prompt"], Value::Bool(true));
        assert_eq!(body["id_slot"], json!(2));
        assert_eq!(body["n_keep"], json!(1024));
        assert!(body.get("kv_transfer_params").is_none());
        assert!(body.get("cache_salt").is_none());

        // Tainted session disables cache_prompt and omits slot/n_keep pinning
        req.skip_kv_cache_save = true;
        let tainted = build_request_body_for_descriptor(llama.dialect, llama, &req);
        assert_eq!(tainted["cache_prompt"], Value::Bool(false));
        assert!(tainted.get("id_slot").is_none());
        assert!(tainted.get("n_keep").is_none());
    }

    #[test]
    fn llama_cpp_dialect_enforces_grammar_tools_mutual_exclusion_and_server_sampling() {
        let llama = find_provider(zenko_core::PROVIDER_ID_LLAMA_CPP);
        let mut req = sample_request(0.1);
        req.local_controls.omit_temperature = true;
        req.local_controls.grammar = Some("root ::= \"ok\"".into());
        req.local_controls.grammar_lazy = true;
        req.local_controls.grammar_triggers = vec![zenko_core::GrammarTrigger {
            word: "<tool_call>".into(),
            at_start: false,
        }];
        req.local_controls.sampling = Some(zenko_core::LocalSamplingOverrides {
            temperature: None,
            top_p: Some(0.95),
            top_k: Some(40),
            min_p: Some(0.05),
            repeat_penalty: Some(1.1),
            presence_penalty: None,
        });
        req.local_controls.chat_template_kwargs = Some(json!({ "enable_thinking": false }));

        // With `tools: []`, custom GBNF + CRANE lazy triggers emit cleanly and `temperature` is omitted.
        let body = build_request_body_for_descriptor(llama.dialect, llama, &req);
        assert!(body.get("temperature").is_none());
        assert_eq!(body["grammar"], Value::String("root ::= \"ok\"".into()));
        assert_eq!(body["grammar_lazy"], Value::Bool(true));
        assert_eq!(body["grammar_triggers"][0]["type"], json!(1));
        assert_eq!(body["grammar_triggers"][0]["value"], "<tool_call>");
        assert_eq!(body["top_k"], json!(40));
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], Value::Bool(false));

        // With non-empty `tools[]`, `grammar` MUST be suppressed so ik_llama.cpp never throws HTTP 400.
        req.tools.push(ToolSpec {
            name: "read_file".into(),
            description: "Read file".into(),
            parameters: json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] }),
            risk: zenko_core::RiskLevel::Safe,
        });
        req.local_controls.parallel_tool_calls = Some(false);
        req.local_controls.tool_choice_override = Some("required".into());
        let with_tools = build_request_body_for_descriptor(llama.dialect, llama, &req);
        assert!(with_tools.get("grammar").is_none());
        assert!(with_tools.get("grammar_lazy").is_none());
        assert_eq!(with_tools["tool_choice"], Value::String("required".into()));
        assert_eq!(with_tools["parallel_tool_calls"], Value::Bool(false));
    }
}
