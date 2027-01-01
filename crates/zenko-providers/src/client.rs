//! Unified multi-provider HTTP client supporting OpenRouter, MiniMax, OpenAI, DeepSeek,
//! Gemini, Ollama, and custom OpenAI-compatible endpoints with live model discovery.

use crate::anthropic::{
    AnthropicSseAccumulator, build_anthropic_request_body, emit_anthropic_non_streaming_response,
    process_anthropic_sse_line,
};
use crate::dialect::{
    apply_chat_headers, build_request_body_for_descriptor, resolve_dialect, verify_endpoint,
};
use crate::discovery::{CompactModelRegistry, discover_provider_models, fetch_metadata_registry};
use crate::oauth::{parse_session_json, resolve_fresh_access_token};
use crate::responses::{
    ResponsesSseAccumulator, build_responses_request_body_with_reasoning,
    process_responses_sse_line,
};
use crate::sse::{
    SseAccumulator, SseByteLineDecoder, check_provider_error, emit_non_streaming_response,
    process_sse_line,
};
use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;
use zenko_core::{
    ChatRequest, DEFAULT_PROVIDER_ID, DeltaStream, LlmDelta, LlmProvider, MINIMAX_TEMP_MAX,
    MODEL_CACHE_TTL_SECS, ModelInfo, PROVIDER_ID_OPENAI_CODEX,
    PROVIDER_LOCAL_STREAM_IDLE_TIMEOUT_SECS, PROVIDER_LOCAL_TTFB_TIMEOUT_SECS,
    PROVIDER_REASONING_STREAM_IDLE_TIMEOUT_SECS, PROVIDER_STREAM_IDLE_TIMEOUT_SECS,
    PROVIDER_TRANSPORT_RETRY_BACKOFF_MS, PROVIDER_TRANSPORT_RETRY_MAX,
    PROVIDER_TTFB_TIMEOUT_SECS,
    ProviderDescriptor, ProviderDialect, Result, SecretVault, ZenkoError, find_provider,
};

#[derive(Clone)]
struct ProviderState {
    provider_id: String,
    base_url: String,
    api_key: Option<Zeroizing<String>>,
}

type MetadataCache = Arc<RwLock<Option<(Instant, Arc<CompactModelRegistry>)>>>;

#[derive(Clone)]
pub struct UnifiedLlmProvider {
    client: Client,
    state: Arc<RwLock<ProviderState>>,
    metadata_cache: MetadataCache,
    vault: Option<Arc<SecretVault>>,
    oauth_refresh_lock: Arc<Mutex<()>>,
}

impl UnifiedLlmProvider {
    pub fn for_provider(
        client: Client,
        provider_id: impl Into<String>,
        base_url: impl Into<String>,
        api_key: Option<Zeroizing<String>>,
    ) -> Self {
        Self {
            client,
            state: Arc::new(RwLock::new(ProviderState {
                provider_id: provider_id.into(),
                base_url: base_url.into(),
                api_key,
            })),
            metadata_cache: Arc::new(RwLock::new(None)),
            vault: None,
            oauth_refresh_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn with_vault(mut self, vault: Arc<SecretVault>) -> Self {
        self.vault = Some(vault);
        self
    }

    pub fn new(
        client: Client,
        base_url: impl Into<String>,
        api_key: Option<Zeroizing<String>>,
    ) -> Self {
        let url_str = base_url.into();
        let inferred_id = match resolve_dialect("custom", &url_str) {
            ProviderDialect::MiniMax => "minimax",
            ProviderDialect::OpenRouter => "openrouter",
            ProviderDialect::OpenAiResponses => PROVIDER_ID_OPENAI_CODEX,
            ProviderDialect::Anthropic => "anthropic",
            ProviderDialect::OpenAiCompat => "custom",
        };
        Self::for_provider(client, inferred_id, url_str, api_key)
    }

    async fn resolve_bearer_token(
        &self,
        desc: &ProviderDescriptor,
        provided_key: Option<Zeroizing<String>>,
    ) -> Result<Option<Zeroizing<String>>> {
        if !desc.uses_oauth {
            return Ok(provided_key);
        }
        if let Some(ref vault) = self.vault {
            return resolve_fresh_access_token(&self.client, vault, &self.oauth_refresh_lock)
                .await
                .map(Some);
        }
        if let Some(raw) = provided_key {
            if let Some(sess) = parse_session_json(raw.as_str()) {
                return Ok(Some(Zeroizing::new(sess.access_token)));
            }
            return Ok(Some(raw));
        }
        Ok(None)
    }

    pub fn seed_compact_registry(&self, reg: Arc<CompactModelRegistry>) {
        if let Ok(mut guard) = self.metadata_cache.write() {
            *guard = Some((Instant::now(), reg));
        }
    }

    pub fn cached_metadata_registry(&self) -> Option<Arc<CompactModelRegistry>> {
        self.metadata_cache
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|(_, v)| Arc::clone(v)))
    }

    pub fn evict_expired_metadata_cache(&self) {
        if let Ok(mut guard) = self.metadata_cache.write()
            && let Some((ts, _)) = guard.as_ref()
            && ts.elapsed() >= Duration::from_secs(MODEL_CACHE_TTL_SECS)
        {
            *guard = None;
        }
    }

    pub fn update_provider(
        &self,
        provider_id: Option<String>,
        base_url: Option<String>,
        api_key: Option<Zeroizing<String>>,
    ) {
        if let Ok(mut guard) = self.state.write() {
            if let Some(pid) = provider_id {
                guard.provider_id = pid;
            }
            if let Some(url) = base_url {
                guard.base_url = url;
            }
            guard.api_key = api_key;
        }
    }

    pub fn update_credentials(&self, base_url: Option<String>, api_key: Option<Zeroizing<String>>) {
        self.update_provider(None, base_url, api_key);
    }

    pub fn current_kind(&self) -> String {
        self.state
            .read()
            .map(|g| g.provider_id.clone())
            .unwrap_or_else(|_| DEFAULT_PROVIDER_ID.to_string())
    }

    fn snapshot_state(&self) -> (String, String, ProviderDialect, Option<Zeroizing<String>>) {
        let state = self
            .state
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| ProviderState {
                provider_id: DEFAULT_PROVIDER_ID.to_string(),
                base_url: String::new(),
                api_key: None,
            });
        let default_url = find_provider(&state.provider_id).default_base_url;
        let trimmed = state.base_url.trim_end_matches('/').to_string();
        let base_url = match trimmed.is_empty() {
            true => default_url.to_string(),
            false => trimmed,
        };
        let dialect = resolve_dialect(&state.provider_id, &base_url);
        (state.provider_id, base_url, dialect, state.api_key)
    }

    /// Fetches or reuses the compact `models.dev` registry snapshot (`Arc`-shared, zero deep clones).
    pub async fn load_metadata_registry(&self, force_refresh: bool) -> Option<Arc<CompactModelRegistry>> {
        if !force_refresh
            && let Ok(guard) = self.metadata_cache.read()
                && let Some((ts, val)) = guard.as_ref()
                    && ts.elapsed() < Duration::from_secs(MODEL_CACHE_TTL_SECS) {
                        return Some(Arc::clone(val));
                    }
        if let Some(fresh) = fetch_metadata_registry(&self.client).await {
            if let Ok(mut guard) = self.metadata_cache.write() {
                *guard = Some((Instant::now(), Arc::clone(&fresh)));
            }
            return Some(fresh);
        }
        self.cached_metadata_registry()
    }

    /// Discovers live working models for ANY provider (free models sorted first) without
    /// mutating the active provider state.
    pub async fn discover_models_for(
        &self,
        provider_id: &str,
        base_url: Option<&str>,
        api_key: Option<&str>,
        force_refresh: bool,
    ) -> Result<Vec<ModelInfo>> {
        let desc = find_provider(provider_id);
        let resolved_url = base_url
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(desc.default_base_url);
        let resolved_oauth_key = match desc.uses_oauth {
            true => {
                let provided = api_key
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| Zeroizing::new(s.to_string()));
                self.resolve_bearer_token(desc, provided).await.ok().flatten()
            }
            false => None,
        };
        let effective_key = match desc.uses_oauth {
            true => resolved_oauth_key.as_deref().map(String::as_str),
            false => api_key,
        };
        let registry = match desc.metadata_keys.is_empty() {
            true => None,
            false => self.load_metadata_registry(force_refresh).await,
        };
        discover_provider_models(
            &self.client,
            desc,
            resolved_url,
            effective_key,
            registry.as_deref(),
        )
        .await
    }

    /// MiniMax fallback verification when `/models` returns 404/405: discovers a real live
    /// MiniMax model ID via `models.dev` (zero hardcoding!) and sends a minimal 1-token auth probe.
    async fn verify_minimax_completion_probe(&self, base: &str, key: &str) -> Result<()> {
        let discovered = self
            .discover_models_for(&self.current_kind(), Some(base), Some(key), false)
            .await?;
        let probe_model = discovered
            .first()
            .map(|m| m.id.as_str())
            .ok_or_else(|| ZenkoError::Provider("no MiniMax models discovered for probe".into()))?;

        let endpoint = format!("{base}/chat/completions");
        let probe_body = json!({
            "model": probe_model,
            "messages": [{"role": "user", "content": "ping"}],
            "max_tokens": 1,
            "temperature": MINIMAX_TEMP_MAX,
            "stream": false
        });
        let resp = self
            .client
            .post(&endpoint)
            .bearer_auth(key)
            .json(&probe_body)
            .send()
            .await
            .map_err(|e| ZenkoError::Provider(format!("MiniMax probe failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = read_bounded_error_text(resp, None).await;
            return Err(ZenkoError::Provider(format!(
                "MiniMax verification failed ({status}): {}",
                truncate(&text, 240)
            )));
        }

        let val = resp.json::<Value>().await.map_err(|e| {
            ZenkoError::Provider(format!("MiniMax probe returned non-JSON response: {e}"))
        })?;
        check_provider_error(&val)?;
        Ok(())
    }

    /// Streams a completion against any registered provider without mutating active provider state.
    /// Used for cross-provider failover routing (`provider_id::model_id`).
    pub async fn stream_chat_for_provider(
        &self,
        provider_id: &str,
        base_url: Option<&str>,
        api_key: Option<Zeroizing<String>>,
        req: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream> {
        let desc = find_provider(provider_id);
        let resolved_base = base_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(desc.default_base_url)
            .trim_end_matches('/');
        let dialect = resolve_dialect(desc.id, resolved_base);
        self.stream_chat_with_target(desc.id, resolved_base, dialect, api_key, req, cancel)
            .await
    }

    async fn stream_chat_with_target(
        &self,
        kind: &str,
        base: &str,
        dialect: ProviderDialect,
        key: Option<Zeroizing<String>>,
        req: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream> {
        let desc = find_provider(kind);
        let key = self.resolve_bearer_token(desc, key).await?;

        let key_missing = key.as_deref().map(|k| k.trim().is_empty()).unwrap_or(true);
        if desc.requires_api_key && key_missing {
            let hint = match desc.uses_oauth {
                true => format!(
                    "{} is not signed in. Click \"Sign in with ChatGPT\" in Settings → Providers & Models.",
                    desc.label
                ),
                false => format!(
                    "{} API key not configured. Run `zenko setup` or open Settings in WebUI.",
                    desc.label
                ),
            };
            return Err(ZenkoError::Provider(hint));
        }

        let is_responses_api = dialect == ProviderDialect::OpenAiResponses;
        let is_anthropic_api = dialect == ProviderDialect::Anthropic;
        let endpoint = match dialect {
            ProviderDialect::OpenAiResponses => format!("{base}/responses"),
            ProviderDialect::Anthropic => format!("{base}/messages"),
            _ => format!("{base}/chat/completions"),
        };
        let has_images = req.messages.iter().any(|m| !m.images.is_empty());
        let is_streaming = is_responses_api || req.enable_streaming;
        let accept = match is_streaming {
            true => "text/event-stream",
            false => "application/json",
        };

        let send_once = |payload_req: &ChatRequest, include_reasoning: bool| {
            let body = match dialect {
                ProviderDialect::OpenAiResponses => {
                    build_responses_request_body_with_reasoning(payload_req, include_reasoning)
                }
                ProviderDialect::Anthropic => build_anthropic_request_body(payload_req),
                _ => build_request_body_for_descriptor(dialect, desc, payload_req),
            };
            let mut http_req = self
                .client
                .post(&endpoint)
                .header("Content-Type", "application/json")
                .header("Accept", accept);
            if let Some(ref k) = key
                && !k.trim().is_empty()
            {
                http_req = match is_anthropic_api {
                    true => http_req.header("x-api-key", k.as_str()),
                    false => http_req.bearer_auth(k.as_str()),
                };
            }
            http_req = apply_chat_headers(dialect, http_req, payload_req);
            http_req.json(&body).send()
        };

        let is_local_endpoint = desc.is_local_free
            || base.starts_with("http://127.0.0.1")
            || base.starts_with("http://localhost")
            || base.starts_with("http://[::1]");
        let ttfb_timeout = Duration::from_secs(match is_local_endpoint {
            true => PROVIDER_LOCAL_TTFB_TIMEOUT_SECS,
            false => PROVIDER_TTFB_TIMEOUT_SECS,
        });
        let is_reasoning_stream = is_responses_api
            || req.reasoning_effort.is_some()
            || req.local_controls.thinking_budget_tokens.is_some();
        let stream_idle_timeout = Duration::from_secs(match (is_local_endpoint, is_reasoning_stream) {
            (true, _) => PROVIDER_LOCAL_STREAM_IDLE_TIMEOUT_SECS,
            (false, true) => PROVIDER_REASONING_STREAM_IDLE_TIMEOUT_SECS,
            (false, false) => PROVIDER_STREAM_IDLE_TIMEOUT_SECS,
        });
        let provider_label = desc.label;

        let mut resp = {
            let mut attempt = 0usize;
            loop {
                let req_started = Instant::now();
                let send_res = tokio::select! {
                    _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                    res = tokio::time::timeout(ttfb_timeout, send_once(&req, true)) => match res {
                        Ok(inner) => inner,
                        Err(_) => return Err(ZenkoError::Provider(format!(
                            "HTTP request timed out waiting for {provider_label} response headers ({}s)",
                            ttfb_timeout.as_secs()
                        ))),
                    },
                };
                match send_res {
                    Ok(r) => break r,
                    Err(e)
                        if attempt < PROVIDER_TRANSPORT_RETRY_MAX
                            && !e.is_timeout()
                            && req_started.elapsed() < (ttfb_timeout / 2) =>
                    {
                        attempt += 1;
                        tokio::select! {
                            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                            _ = tokio::time::sleep(Duration::from_millis(PROVIDER_TRANSPORT_RETRY_BACKOFF_MS)) => {}
                        }
                    }
                    Err(e) => {
                        return Err(ZenkoError::Provider(format!("HTTP request failed: {e}")));
                    }
                }
            }
        };

        // Graceful 1-shot fallback when a text-only upstream rejects multimodal `image_url` blocks
        // (skipped when `preserve_vision_payload` is set during vision-preferring failover pass).
        if has_images
            && !req.preserve_vision_payload
            && matches!(
                resp.status(),
                StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
            )
        {
            let mut text_only_req = req.clone();
            for m in &mut text_only_req.messages {
                m.images.clear();
            }
            resp = tokio::select! {
                _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                res = tokio::time::timeout(ttfb_timeout, send_once(&text_only_req, true)) => match res {
                    Ok(inner) => inner.map_err(|e| ZenkoError::Provider(format!("HTTP request failed: {e}")))?,
                    Err(_) => return Err(ZenkoError::Provider(format!(
                        "HTTP request timed out waiting for {provider_label} response headers ({}s)",
                        ttfb_timeout.as_secs()
                    ))),
                },
            };
        }

        // Graceful 1-shot fallback when an upstream rejects `strict: true` / `response_format` /
        // `text.format` OR when a non-reasoning Responses model rejects `reasoning.summary`.
        if matches!(
            resp.status(),
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            let status = resp.status();
            let err_body = read_bounded_error_text(resp, Some(&cancel)).await;
            if cancel.is_cancelled() {
                return Err(ZenkoError::Cancelled);
            }
            let lower = err_body.to_ascii_lowercase();
            let schema_rejected = !req.disable_strict_schemas
                && (!req.tools.is_empty() || req.output_schema.is_some())
                && zenko_core::PROVIDER_STRICT_SCHEMA_REJECT_SIGNATURES
                    .iter()
                    .any(|sig| lower.contains(sig));
            let reasoning_rejected = is_responses_api
                && zenko_core::PROVIDER_REASONING_REJECT_SIGNATURES
                    .iter()
                    .any(|sig| lower.contains(sig));
            let grammar_rejected = req.local_controls.grammar.is_some()
                && zenko_core::PROVIDER_GRAMMAR_REJECT_SIGNATURES
                    .iter()
                    .any(|sig| lower.contains(sig));
            if schema_rejected || reasoning_rejected || grammar_rejected {
                let mut relaxed_req = req.clone();
                if schema_rejected {
                    relaxed_req.disable_strict_schemas = true;
                    relaxed_req.output_schema = None;
                }
                if grammar_rejected {
                    relaxed_req.local_controls.grammar = None;
                    relaxed_req.local_controls.grammar_lazy = false;
                    relaxed_req.local_controls.grammar_triggers.clear();
                }
                let next_include_reasoning = !reasoning_rejected;
                resp = tokio::select! {
                    _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
                    res = tokio::time::timeout(ttfb_timeout, send_once(&relaxed_req, next_include_reasoning)) => match res {
                        Ok(inner) => inner.map_err(|e| ZenkoError::Provider(format!("HTTP request failed: {e}")))?,
                        Err(_) => return Err(ZenkoError::Provider(format!(
                            "HTTP request timed out waiting for {provider_label} response headers ({}s)",
                            ttfb_timeout.as_secs()
                        ))),
                    },
                };
            } else {
                return Err(ZenkoError::Provider(format!(
                    "LLM API error ({status}): {}",
                    truncate(&err_body, 400)
                )));
            }
        }

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = read_bounded_error_text(resp, Some(&cancel)).await;
            if cancel.is_cancelled() {
                return Err(ZenkoError::Cancelled);
            }
            return Err(ZenkoError::Provider(format!(
                "LLM API error ({status}): {}",
                truncate(&err_body, 400)
            )));
        }

        let (tx, rx) = mpsc::channel::<Result<LlmDelta>>(64);

        tokio::spawn(async move {
            if !is_streaming {
                let parsed = tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = tx.send(Err(ZenkoError::Cancelled)).await;
                        return;
                    }
                    res = tokio::time::timeout(ttfb_timeout, resp.json::<Value>()) => match res {
                        Ok(inner) => inner,
                        Err(_) => {
                            let _ = tx
                                .send(Err(ZenkoError::Provider(format!(
                                    "stream read error: {provider_label} response body timed out after {}s",
                                    ttfb_timeout.as_secs()
                                ))))
                                .await;
                            return;
                        }
                    },
                };
                match parsed {
                    Ok(val) => {
                        let emit_res = match is_anthropic_api {
                            true => emit_anthropic_non_streaming_response(&val, &tx).await,
                            false => emit_non_streaming_response(&val, &tx).await,
                        };
                        if let Err(e) = emit_res {
                            let _ = tx.send(Err(e)).await;
                        }
                    }
                    Err(e) => {
                        let _ = tx
                            .send(Err(ZenkoError::Provider(format!(
                                "invalid completion json: {e}"
                            ))))
                            .await;
                    }
                }
                return;
            }

            let mut byte_stream = resp.bytes_stream();
            let mut decoder = SseByteLineDecoder::with_capacity(1024);
            let mut acc = SseAccumulator::default();
            let mut resp_acc = ResponsesSseAccumulator::default();
            let mut anth_acc = AnthropicSseAccumulator::default();

            loop {
                let next_chunk = tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = tx.send(Err(ZenkoError::Cancelled)).await;
                        return;
                    }
                    item = tokio::time::timeout(stream_idle_timeout, byte_stream.next()) => match item {
                        Ok(chunk) => chunk,
                        Err(_) => {
                            let _ = tx
                                .send(Err(ZenkoError::Provider(format!(
                                    "stream read error: {provider_label} SSE stream idle timed out after {}s",
                                    stream_idle_timeout.as_secs()
                                ))))
                                .await;
                            return;
                        }
                    },
                };

                match next_chunk {
                    Some(Ok(bytes)) => {
                        let lines = match decoder.push(&bytes) {
                            Ok(l) => l,
                            Err(e) => {
                                let _ = tx.send(Err(e)).await;
                                return;
                            }
                        };
                        for line in lines {
                            let step = match (is_responses_api, is_anthropic_api) {
                                (true, _) => {
                                    process_responses_sse_line(&line, &mut resp_acc, &tx).await
                                }
                                (_, true) => {
                                    process_anthropic_sse_line(&line, &mut anth_acc, &tx).await
                                }
                                _ => process_sse_line(&line, &mut acc, &tx).await,
                            };
                            match step {
                                Ok(true) => {
                                    let finish_reason = match (is_responses_api, is_anthropic_api) {
                                        (true, _) => resp_acc.finish_reason.take(),
                                        (_, true) => anth_acc.finish_reason.take(),
                                        _ => acc.finish_reason.take(),
                                    };
                                    let _ = tx.send(Ok(LlmDelta::Done { finish_reason })).await;
                                    return;
                                }
                                Ok(false) => {}
                                Err(e) => {
                                    let _ = tx.send(Err(e)).await;
                                    return;
                                }
                            }
                        }
                    }
                    Some(Err(e)) => {
                        let _ = tx
                            .send(Err(ZenkoError::Provider(format!("stream read error: {e}"))))
                            .await;
                        return;
                    }
                    None => {
                        if let Some(tail) = decoder.finish() {
                            let tail_res = match (is_responses_api, is_anthropic_api) {
                                (true, _) => {
                                    process_responses_sse_line(&tail, &mut resp_acc, &tx).await
                                }
                                (_, true) => {
                                    process_anthropic_sse_line(&tail, &mut anth_acc, &tx).await
                                }
                                _ => process_sse_line(&tail, &mut acc, &tx).await,
                            };
                            if let Err(e) = tail_res {
                                let _ = tx.send(Err(e)).await;
                                return;
                            }
                        }
                        let finish_reason = match (is_responses_api, is_anthropic_api) {
                            (true, _) => {
                                resp_acc.flush_all(&tx).await;
                                resp_acc.finish_reason.take()
                            }
                            (_, true) => {
                                anth_acc.flush_all(&tx).await;
                                anth_acc.finish_reason.take()
                            }
                            _ => {
                                acc.flush_all(&tx).await;
                                acc.finish_reason.take()
                            }
                        };
                        let _ = tx.send(Ok(LlmDelta::Done { finish_reason })).await;
                        return;
                    }
                }
            }
        });

        Ok(Box::pin(ReceiverStream::new(rx)))
    }
}

#[async_trait]
impl LlmProvider for UnifiedLlmProvider {
    fn id(&self) -> &str {
        "unified"
    }

    async fn verify_key(&self) -> Result<()> {
        let (kind, base, dialect, raw_key) = self.snapshot_state();
        let desc = find_provider(&kind);
        let key = self.resolve_bearer_token(desc, raw_key).await?;

        let key_missing = key.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
        if desc.requires_api_key && key_missing {
            return Err(ZenkoError::Provider(match desc.uses_oauth {
                true => format!("{} is not signed in with ChatGPT", desc.label),
                false => format!("{} API key is not configured", desc.label),
            }));
        }

        if desc.id == "cloudflare" && base.contains("YOUR_ACCOUNT_ID") {
            return Err(ZenkoError::Provider(
                "Replace YOUR_ACCOUNT_ID in the Cloudflare Workers AI Base URL with your Cloudflare Account ID".into(),
            ));
        }

        let endpoint = verify_endpoint(dialect, &base);
        let mut req = self.client.get(&endpoint);
        if let Some(ref k) = key
            && !k.trim().is_empty()
        {
            req = match dialect == ProviderDialect::Anthropic {
                true => req
                    .header("x-api-key", k.as_str())
                    .header("anthropic-version", zenko_core::ANTHROPIC_API_VERSION),
                false => req.bearer_auth(k.as_str()),
            };
        }

        let resp = req
            .send()
            .await
            .map_err(|e| ZenkoError::Provider(format!("connection failed: {e}")))?;

        if resp.status().is_success() {
            let val = resp.json::<Value>().await.map_err(|e| {
                ZenkoError::Provider(format!(
                    "{} verification returned invalid JSON (possible proxy/HTML page): {e}",
                    desc.label
                ))
            })?;
            check_provider_error(&val)?;
            return Ok(());
        }

        if dialect == ProviderDialect::MiniMax
            && matches!(resp.status(), StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED)
            && let Some(ref k) = key {
                return self.verify_minimax_completion_probe(&base, k.as_str()).await;
            }

        let status = resp.status();
        let text = read_bounded_error_text(resp, None).await;
        Err(ZenkoError::Provider(format!(
            "{} verification failed ({status}): {}",
            desc.label,
            truncate(&text, 240)
        )))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let (kind, base, _, key) = self.snapshot_state();
        self.discover_models_for(&kind, Some(&base), key.as_deref().map(|z| z.as_str()), false)
            .await
    }

    async fn stream_chat(&self, req: ChatRequest, cancel: CancellationToken) -> Result<DeltaStream> {
        let (kind, base, dialect, key) = self.snapshot_state();
        self.stream_chat_with_target(&kind, &base, dialect, key, req, cancel)
            .await
    }
}

const MAX_ERROR_BODY_BYTES: usize = 16 * 1024;

async fn read_bounded_error_text(
    mut resp: reqwest::Response,
    cancel: Option<&CancellationToken>,
) -> String {
    let mut buf = Vec::with_capacity(1024);
    loop {
        let next = match cancel {
            Some(c) => tokio::select! {
                _ = c.cancelled() => break,
                chunk = resp.chunk() => chunk,
            },
            None => resp.chunk().await,
        };
        match next {
            Ok(Some(bytes)) => {
                let remaining = MAX_ERROR_BODY_BYTES.saturating_sub(buf.len());
                if remaining == 0 {
                    break;
                }
                let take = bytes.len().min(remaining);
                buf.extend_from_slice(&bytes[..take]);
                if take < bytes.len() {
                    break;
                }
            }
            _ => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let cut = s.floor_char_boundary(max);
        format!("{}...", &s[..cut])
    }
}
