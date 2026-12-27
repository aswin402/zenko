//! Dynamic live model discovery, metadata hydration (`models.dev` + Ollama `/api/show`),
//! working-model filtering, and free-first deterministic ranking.
//! Zero hardcoded model IDs, zero hardcoded context windows, zero regex, zero `if/else` ladders.

use chrono::{DateTime, NaiveDate, Utc};
use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;
use zenko_core::{
    DEPRECATED_MODEL_STATUSES, LLAMA_CPP_OWNED_BY_MARKER, LLAMA_CPP_PROPS_TIMEOUT_SECS,
    LLAMA_CPP_THINKING_TEMPLATE_MARKERS, LLAMA_CPP_TOOL_TEMPLATE_MARKERS,
    MODEL_METADATA_REGISTRY_URL, ModelInfo, NON_CHAT_MODEL_SEGMENTS, OLLAMA_SHOW_CONCURRENCY,
    OLLAMA_SHOW_TIMEOUT_SECS, PROVIDER_ID_LLAMA_CPP, PROVIDER_REGISTRY, ProviderDescriptor, Result,
    ZenkoError,
};

/// Normalized metadata hydrated dynamically from `models.dev/api.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalModelMeta {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_price_per_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_price_per_m: Option<f64>,
    #[serde(default)]
    pub supports_tools: bool,
    #[serde(default)]
    pub supports_reasoning: bool,
    #[serde(default)]
    pub is_deprecated: bool,
    #[serde(default = "default_true")]
    pub outputs_text: bool,
}

fn default_true() -> bool {
    true
}

/// Compact, zero-bloat metadata index holding ONLY providers registered in `PROVIDER_REGISTRY`.
/// Reduces `models.dev/api.json` (~6.8 MB raw JSON / ~55 MB `Value` tree) down to ~145 KB on disk
/// and ~250 KB in RAM with zero deep-cloning (`Arc<CompactModelRegistry>`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompactModelRegistry {
    pub providers: HashMap<String, Vec<ExternalModelMeta>>,
}

impl CompactModelRegistry {
    fn is_tracked_provider_key(key: &str) -> bool {
        PROVIDER_REGISTRY
            .iter()
            .any(|p| p.metadata_keys.contains(&key))
    }

    /// Streams raw `models.dev/api.json` bytes and skips all ~316 non-Zenko provider blocks via
    /// `serde::de::IgnoredAny` without ever materializing the full 50+ MB `serde_json::Value` tree.
    pub fn parse_raw_models_dev_bytes(bytes: &[u8]) -> Option<Self> {
        struct ModelsDevVisitor;

        impl<'de> Visitor<'de> for ModelsDevVisitor {
            type Value = CompactModelRegistry;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("models.dev top-level provider map")
            }

            fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut providers = HashMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !CompactModelRegistry::is_tracked_provider_key(&key) {
                        let _ = map.next_value::<IgnoredAny>()?;
                        continue;
                    }
                    let provider_val: Value = map.next_value()?;
                    if let Some(models_obj) = provider_val.get("models").and_then(Value::as_object) {
                        let mut list = Vec::with_capacity(models_obj.len());
                        for (model_id, m) in models_obj {
                            list.push(parse_external_model(model_id, m));
                        }
                        providers.insert(key, list);
                    }
                }
                Ok(CompactModelRegistry { providers })
            }
        }

        let mut de = serde_json::Deserializer::from_slice(bytes);
        let parsed = de.deserialize_map(ModelsDevVisitor).ok()?;
        match parsed.providers.is_empty() {
            true => None,
            false => Some(parsed),
        }
    }

    pub fn from_compact_json(raw: &str) -> Option<Self> {
        let parsed: Self = serde_json::from_str(raw).ok()?;
        match parsed.providers.is_empty() {
            true => None,
            false => Some(parsed),
        }
    }

    pub fn to_compact_json(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    pub fn models_for_keys(&self, provider_keys: &[&str]) -> Vec<ExternalModelMeta> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for key in provider_keys {
            if let Some(models) = self.providers.get(*key) {
                for m in models {
                    if seen.insert(m.id.as_str()) {
                        out.push(m.clone());
                    }
                }
            }
        }
        out
    }

    /// Looks up model metadata by ID across preferred provider keys first, then across all
    /// tracked providers (exact match, ASCII case-insensitive match, or vendor-stripped suffix).
    pub fn lookup_model(&self, provider_keys: &[&str], model_id: &str) -> Option<&ExternalModelMeta> {
        let trimmed = model_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        let stripped = trimmed.rsplit('/').next().unwrap_or(trimmed);
        let matches_id = |m: &&ExternalModelMeta| {
            m.id == trimmed
                || m.id.eq_ignore_ascii_case(trimmed)
                || m.id == stripped
                || m.id.eq_ignore_ascii_case(stripped)
        };
        for key in provider_keys {
            if let Some(hit) = self
                .providers
                .get(*key)
                .and_then(|models| models.iter().find(matches_id))
            {
                return Some(hit);
            }
        }
        self.providers
            .values()
            .find_map(|models| models.iter().find(matches_id))
    }
}

/// Raw model record extracted from a provider's live `/models` endpoint.
#[derive(Debug, Clone)]
pub struct RawProviderModel {
    pub id: String,
    pub name: Option<String>,
    pub context_length: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub prompt_price_per_m: Option<f64>,
    pub completion_price_per_m: Option<f64>,
    pub request_price: f64,
    pub has_negative_price: bool,
    pub supports_tools: Option<bool>,
    pub supports_reasoning: Option<bool>,
    pub is_expired_or_deprecated: bool,
    pub outputs_text: bool,
    pub is_llama_cpp: bool,
}

/// Fetches and immediately compacts the live `models.dev/api.json` payload (best-effort; returns `None` when offline).
pub async fn fetch_metadata_registry(client: &Client) -> Option<Arc<CompactModelRegistry>> {
    let resp = client
        .get(MODEL_METADATA_REGISTRY_URL)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    CompactModelRegistry::parse_raw_models_dev_bytes(&bytes).map(Arc::new)
}

/// Extracts active/known models for `provider_keys` from a `models.dev/api.json` document.
pub fn extract_external_models(
    registry_json: &Value,
    provider_keys: &[&str],
) -> Vec<ExternalModelMeta> {
    let Some(root) = registry_json.as_object() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for key in provider_keys {
        let Some(models_obj) = root
            .get(*key)
            .and_then(|p| p.get("models"))
            .and_then(Value::as_object)
        else {
            continue;
        };

        for (model_id, m) in models_obj {
            if !seen.insert(model_id.clone()) {
                continue;
            }
            out.push(parse_external_model(model_id, m));
        }
    }

    out
}

fn parse_external_model(model_id: &str, m: &Value) -> ExternalModelMeta {
    let name = m
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(model_id)
        .to_string();

    let context_length = m
        .get("limit")
        .and_then(|l| l.get("context").or_else(|| l.get("input")))
        .and_then(value_as_nonzero_u64);

    let max_output_tokens = m
        .get("limit")
        .and_then(|l| l.get("output"))
        .and_then(value_as_nonzero_u64);

    let prompt_price_per_m = m
        .get("cost")
        .and_then(|c| c.get("input"))
        .and_then(value_as_nonneg_f64);

    let completion_price_per_m = m
        .get("cost")
        .and_then(|c| c.get("output"))
        .and_then(value_as_nonneg_f64);

    let caps = m.get("capabilities");
    let supports_tools = m
        .get("tool_call")
        .and_then(Value::as_bool)
        .or_else(|| caps.and_then(|c| c.get("tool_call")).and_then(Value::as_bool))
        .unwrap_or(false);

    let supports_reasoning = m
        .get("reasoning")
        .and_then(Value::as_bool)
        .or_else(|| caps.and_then(|c| c.get("reasoning")).and_then(Value::as_bool))
        .unwrap_or(false);

    let status_lower = m
        .get("status")
        .and_then(Value::as_str)
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let is_deprecated = DEPRECATED_MODEL_STATUSES
        .iter()
        .any(|bad| status_lower == *bad);

    let outputs_text = match m
        .get("modalities")
        .and_then(|md| md.get("output"))
        .and_then(Value::as_array)
    {
        Some(arr) if !arr.is_empty() => arr
            .iter()
            .filter_map(Value::as_str)
            .any(|s| s.eq_ignore_ascii_case("text")),
        _ => true,
    };

    ExternalModelMeta {
        id: model_id.to_string(),
        name,
        context_length,
        max_output_tokens,
        prompt_price_per_m,
        completion_price_per_m,
        supports_tools,
        supports_reasoning,
        is_deprecated,
        outputs_text,
    }
}

/// Parses live `/models` JSON across OpenRouter, OpenAI, DeepSeek, MiniMax, Gemini, Ollama & vLLM.
pub fn parse_provider_models_json(val: &Value, now: DateTime<Utc>) -> Vec<RawProviderModel> {
    let entries = val
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| val.get("models").and_then(Value::as_array));

    let Some(items) = entries else {
        return Vec::new();
    };

    items
        .iter()
        .filter_map(|m| parse_single_provider_model(m, now))
        .collect()
}

fn parse_single_provider_model(m: &Value, now: DateTime<Utc>) -> Option<RawProviderModel> {
    // OpenAI ChatGPT OAuth `/v1/models` exposes `visibility` ("list" vs hidden internal slugs).
    if let Some(vis) = m.get("visibility").and_then(Value::as_str)
        && !vis.eq_ignore_ascii_case("list")
    {
        return None;
    }

    let id = m
        .get("id")
        .or_else(|| m.get("slug"))
        .or_else(|| m.get("name"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }

    let name = m
        .get("display_name")
        .or_else(|| m.get("name"))
        .or_else(|| m.get("displayName"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(String::from);

    let top = m.get("top_provider");
    let meta = m.get("meta");
    let context_length = m
        .get("context_length")
        .and_then(value_as_nonzero_u64)
        .or_else(|| m.get("context_window").and_then(value_as_nonzero_u64))
        .or_else(|| top.and_then(|t| t.get("context_length")).and_then(value_as_nonzero_u64))
        .or_else(|| m.get("input_token_limit").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("inputTokenLimit").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("max_context_length").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("max_model_len").and_then(value_as_nonzero_u64))
        .or_else(|| meta.and_then(|mt| mt.get("n_ctx_train")).and_then(value_as_nonzero_u64));
    let is_llama_cpp = m
        .get("owned_by")
        .and_then(Value::as_str)
        .is_some_and(|o| o.eq_ignore_ascii_case(LLAMA_CPP_OWNED_BY_MARKER));

    let max_output_tokens = top
        .and_then(|t| t.get("max_completion_tokens"))
        .and_then(value_as_nonzero_u64)
        .or_else(|| m.get("max_completion_tokens").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("max_output_tokens").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("output_token_limit").and_then(value_as_nonzero_u64))
        .or_else(|| m.get("outputTokenLimit").and_then(value_as_nonzero_u64));

    let pricing = m.get("pricing");
    let raw_prompt = pricing.and_then(|p| p.get("prompt")).and_then(value_as_f64);
    let raw_completion = pricing
        .and_then(|p| p.get("completion"))
        .and_then(value_as_f64);
    let raw_request = pricing
        .and_then(|p| p.get("request"))
        .and_then(value_as_f64)
        .unwrap_or(0.0);

    let has_negative_price = raw_prompt.map(|v| v < 0.0).unwrap_or(false)
        || raw_completion.map(|v| v < 0.0).unwrap_or(false)
        || raw_request < 0.0;

    // Provider `/models` endpoints (e.g. OpenRouter) report per-token USD strings; convert to USD / 1M tokens.
    let prompt_price_per_m = raw_prompt
        .filter(|v| *v >= 0.0)
        .map(|v| v * 1_000_000.0);
    let completion_price_per_m = raw_completion
        .filter(|v| *v >= 0.0)
        .map(|v| v * 1_000_000.0);

    let params = m.get("supported_parameters").and_then(Value::as_array);
    let supports_tools = params
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .any(|p| p == "tools" || p == "tool_choice")
        })
        .or_else(|| {
            m.get("supports_parallel_tool_calls")
                .and_then(Value::as_bool)
        })
        .or_else(|| m.get("supports_tools").and_then(Value::as_bool))
        .or_else(|| m.get("tool_call").and_then(Value::as_bool));
    let supports_reasoning = params
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .any(|p| p == "reasoning" || p == "include_reasoning")
        })
        .or_else(|| {
            let has_levels = m
                .get("supported_reasoning_levels")
                .and_then(Value::as_array)
                .is_some_and(|arr| !arr.is_empty());
            let has_summaries = m
                .get("supports_reasoning_summaries")
                .and_then(Value::as_bool);
            match (has_levels, has_summaries) {
                (true, _) => Some(true),
                (false, Some(b)) => Some(b),
                (false, None) => None,
            }
        });

    let status_lower = m
        .get("status")
        .and_then(Value::as_str)
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let deprecated_status = DEPRECATED_MODEL_STATUSES
        .iter()
        .any(|bad| status_lower == *bad);
    let expired = m
        .get("expiration_date")
        .and_then(Value::as_str)
        .map(|exp| is_date_expired(exp, now))
        .unwrap_or(false);

    let outputs_text = parse_outputs_text(m.get("architecture"));

    Some(RawProviderModel {
        id,
        name,
        context_length,
        max_output_tokens,
        prompt_price_per_m,
        completion_price_per_m,
        request_price: raw_request,
        has_negative_price,
        supports_tools,
        supports_reasoning,
        is_expired_or_deprecated: deprecated_status || expired,
        outputs_text,
        is_llama_cpp,
    })
}

fn parse_outputs_text(arch: Option<&Value>) -> bool {
    let Some(a) = arch else {
        return true;
    };
    if let Some(arr) = a.get("output_modalities").and_then(Value::as_array)
        && !arr.is_empty() {
            return arr
                .iter()
                .filter_map(Value::as_str)
                .any(|s| s.eq_ignore_ascii_case("text"));
        }
    if let Some(mod_str) = a.get("modality").and_then(Value::as_str)
        && let Some((_, rhs)) = mod_str.split_once("->") {
            return rhs.to_ascii_lowercase().contains("text");
        }
    true
}

fn is_date_expired(raw: &str, now: DateTime<Utc>) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return dt.with_timezone(&Utc) < now;
    }
    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return date < now.date_naive();
    }
    false
}

/// Checks if a model ID clearly denotes a non-chat modality (audio/embedding/image/video).
fn is_non_chat_id(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    NON_CHAT_MODEL_SEGMENTS
        .iter()
        .any(|seg| lower.contains(seg))
}

fn value_as_nonzero_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .filter(|n| *n > 0)
}

fn value_as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

fn value_as_nonneg_f64(v: &Value) -> Option<f64> {
    value_as_f64(v).filter(|n| *n >= 0.0)
}

/// Extracts exact `*.context_length` and capabilities from Ollama's `/api/show` payload.
pub fn parse_ollama_show_json(val: &Value) -> (Option<u64>, bool, bool) {
    let ctx = val
        .get("model_info")
        .and_then(Value::as_object)
        .and_then(|obj| {
            obj.iter()
                .find(|(k, _)| k.ends_with(".context_length"))
                .and_then(|(_, v)| value_as_nonzero_u64(v))
        });

    let caps = val.get("capabilities").and_then(Value::as_array);
    let tools = caps
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .any(|c| c.eq_ignore_ascii_case("tools"))
        })
        .unwrap_or(false);
    let thinking = caps
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .any(|c| c.eq_ignore_ascii_case("thinking"))
        })
        .unwrap_or(false);

    (ctx, tools, thinking)
}

/// Extracts active KV context (`n_ctx`), display model name, and tool/reasoning capabilities
/// from a `llama-server` / `ik_llama.cpp` `GET /props` payload (zero regex, zero hardcoding).
pub fn parse_llama_cpp_props_json(val: &Value) -> (Option<u64>, Option<String>, bool, bool) {
    let n_ctx = val
        .get("default_generation_settings")
        .and_then(|s| s.get("n_ctx"))
        .and_then(value_as_nonzero_u64)
        .or_else(|| val.get("n_ctx").and_then(value_as_nonzero_u64));

    let model_name = val
        .get("model_alias")
        .or_else(|| val.get("model_name"))
        .or_else(|| val.get("model_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.rsplit('/').next().unwrap_or(s).to_string());

    let tmpl = val
        .get("chat_template")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let supports_tools = val
        .get("chat_template_caps")
        .and_then(|c| c.get("supports_tools"))
        .and_then(Value::as_bool)
        .unwrap_or_else(|| {
            LLAMA_CPP_TOOL_TEMPLATE_MARKERS
                .iter()
                .any(|m| tmpl.contains(m))
        });
    let supports_reasoning = LLAMA_CPP_THINKING_TEMPLATE_MARKERS
        .iter()
        .any(|m| tmpl.contains(m));

    (n_ctx, model_name, supports_tools, supports_reasoning)
}

/// Extracts `total_slots` from a `llama-server` `GET /props` response when advertised.
pub fn parse_llama_cpp_props_total_slots(val: &Value) -> Option<usize> {
    val.get("total_slots")
        .and_then(value_as_nonzero_u64)
        .map(|n| {
            (n as usize).clamp(
                zenko_core::LLAMA_CPP_SLOTS_DEFAULT_COUNT,
                zenko_core::LLAMA_CPP_SLOTS_MAX_COUNT,
            )
        })
}

/// Parses a `llama-server` `GET /slots` JSON array and returns the active parallel slot count.
pub fn parse_llama_cpp_slots_json(val: &Value) -> Option<usize> {
    let arr = val.as_array()?;
    match arr.is_empty() {
        true => None,
        false => Some(arr.len().clamp(
            zenko_core::LLAMA_CPP_SLOTS_DEFAULT_COUNT,
            zenko_core::LLAMA_CPP_SLOTS_MAX_COUNT,
        )),
    }
}

/// Probes `GET /slots` (falling back to `GET /props` `total_slots`) on a local `llama-server`
/// to discover the active parallel KV slot count (`-np`).
pub async fn probe_llama_cpp_slot_count(client: &Client, base_url: &str) -> Option<usize> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let origin = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let slots_url = format!("{origin}{}", zenko_core::LLAMA_CPP_SLOTS_PATH);
    if let Ok(resp) = client
        .get(&slots_url)
        .timeout(Duration::from_secs(LLAMA_CPP_PROPS_TIMEOUT_SECS))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let Some(n) = parse_llama_cpp_slots_json(&v)
    {
        return Some(n);
    }
    let props_url = format!("{origin}/props");
    if let Ok(resp) = client
        .get(&props_url)
        .timeout(Duration::from_secs(LLAMA_CPP_PROPS_TIMEOUT_SECS))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
    {
        return parse_llama_cpp_props_total_slots(&v);
    }
    None
}

fn clean_gguf_display_name(raw_id: &str) -> String {
    let base = raw_id.rsplit('/').next().unwrap_or(raw_id).trim();
    base.strip_suffix(".gguf")
        .or_else(|| base.strip_suffix(".GGUF"))
        .unwrap_or(base)
        .to_string()
}

/// Enriches local `llama.cpp` / `ik_llama.cpp` models with true runtime `n_ctx` and template
/// capabilities from `GET /props` (always preferring live `n_ctx` over `n_ctx_train`).
async fn enrich_llama_cpp_models(
    client: &Client,
    base_url: &str,
    models: Vec<RawProviderModel>,
) -> Vec<ModelInfo> {
    let trimmed = base_url.trim_end_matches('/');
    let origin = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
    let props_url = format!("{origin}/props");

    let (props_ctx, props_name, props_tools, props_reasoning) = match client
        .get(&props_url)
        .timeout(Duration::from_secs(LLAMA_CPP_PROPS_TIMEOUT_SECS))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp
            .json::<Value>()
            .await
            .ok()
            .map(|v| parse_llama_cpp_props_json(&v))
            .unwrap_or((None, None, false, false)),
        _ => (None, None, false, false),
    };

    let mut enriched: Vec<ModelInfo> = models
        .into_iter()
        .filter(|m| !m.is_expired_or_deprecated && m.outputs_text && !is_non_chat_id(&m.id))
        .map(|m| {
            let display = m
                .name
                .or_else(|| props_name.clone())
                .map(|s| clean_gguf_display_name(&s))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| clean_gguf_display_name(&m.id));
            ModelInfo {
                name: display,
                id: m.id,
                context_length: props_ctx.or(m.context_length),
                max_output_tokens: m.max_output_tokens,
                prompt_price_per_m: Some(0.0),
                completion_price_per_m: Some(0.0),
                is_free: true,
                supports_tools: m.supports_tools.unwrap_or(props_tools),
                supports_reasoning: m.supports_reasoning.unwrap_or(props_reasoning),
                source: PROVIDER_ID_LLAMA_CPP.to_string(),
            }
        })
        .collect();

    rank_models(&mut enriched);
    enriched
}

fn is_loopback_base_url(base_url: &str) -> bool {
    let lower = base_url.trim().to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
}

/// Concurrently enriches local Ollama models with exact context window via `/api/show`.
async fn enrich_ollama_models(
    client: &Client,
    base_url: &str,
    models: Vec<RawProviderModel>,
) -> Vec<ModelInfo> {
    let trimmed = base_url.trim_end_matches('/');
    let origin = trimmed.strip_suffix("/v1").unwrap_or(trimmed).to_string();
    let show_url = format!("{origin}/api/show");

    let mut enriched: Vec<ModelInfo> = stream::iter(models)
        .filter(|m| {
            let keep = !m.is_expired_or_deprecated && m.outputs_text && !is_non_chat_id(&m.id);
            futures_util::future::ready(keep)
        })
        .map(|m| {
            let http = client.clone();
            let url = show_url.clone();
            async move {
                let (ctx, tools, thinking) = match http
                    .post(&url)
                    .timeout(Duration::from_secs(OLLAMA_SHOW_TIMEOUT_SECS))
                    .json(&json!({ "name": m.id }))
                    .send()
                    .await
                {
                    Ok(resp) if resp.status().is_success() => resp
                        .json::<Value>()
                        .await
                        .ok()
                        .map(|v| parse_ollama_show_json(&v))
                        .unwrap_or((None, false, false)),
                    _ => (None, false, false),
                };

                ModelInfo {
                    name: m.name.unwrap_or_else(|| m.id.clone()),
                    id: m.id,
                    context_length: m.context_length.or(ctx),
                    max_output_tokens: m.max_output_tokens,
                    prompt_price_per_m: Some(0.0),
                    completion_price_per_m: Some(0.0),
                    is_free: true,
                    supports_tools: m.supports_tools.unwrap_or(tools),
                    supports_reasoning: m.supports_reasoning.unwrap_or(thinking),
                    source: "ollama".to_string(),
                }
            }
        })
        .buffer_unordered(OLLAMA_SHOW_CONCURRENCY)
        .collect()
        .await;

    rank_models(&mut enriched);
    enriched
}

fn build_external_lookup(external: &[ExternalModelMeta]) -> HashMap<String, &ExternalModelMeta> {
    let mut map = HashMap::with_capacity(external.len() * 2);
    for meta in external {
        map.insert(meta.id.clone(), meta);
        map.insert(meta.id.to_ascii_lowercase(), meta);
        if let Some((_, short)) = meta.id.rsplit_once('/') {
            map.entry(short.to_ascii_lowercase()).or_insert(meta);
        }
    }
    map
}

fn find_external<'a>(
    index: &HashMap<String, &'a ExternalModelMeta>,
    id: &str,
) -> Option<&'a ExternalModelMeta> {
    let lower = id.to_ascii_lowercase();
    let base_without_tier = lower
        .strip_suffix(":free")
        .or_else(|| lower.strip_suffix("-free"))
        .unwrap_or(&lower);
    let short_slug = base_without_tier
        .rsplit_once('/')
        .map(|(_, s)| s)
        .unwrap_or(base_without_tier);

    index
        .get(id)
        .or_else(|| index.get(&lower))
        .or_else(|| index.get(base_without_tier))
        .or_else(|| index.get(short_slug))
        .copied()
}

/// Pure merge, working-model filter, free detection, and free-first ranking.
pub fn merge_and_rank_models(
    live: Vec<RawProviderModel>,
    external: Vec<ExternalModelMeta>,
    desc: &ProviderDescriptor,
) -> Vec<ModelInfo> {
    let ext_index = build_external_lookup(&external);
    let is_local_free = desc.is_local_free;
    let is_plan_included = desc.uses_oauth;

    let mut resolved: Vec<ModelInfo> = match (live.is_empty(), external.is_empty()) {
        // Provider returned live `/models`: treat as authoritative working inventory and hydrate missing metadata.
        (false, _) => live
            .into_iter()
            .filter_map(|raw| {
                let ext = find_external(&ext_index, &raw.id);
                let deprecated = raw.is_expired_or_deprecated
                    || ext.map(|e| e.is_deprecated).unwrap_or(false);
                let outputs_text =
                    raw.outputs_text && ext.map(|e| e.outputs_text).unwrap_or(true);

                if deprecated || raw.has_negative_price || !outputs_text || is_non_chat_id(&raw.id)
                {
                    return None;
                }

                // OAuth subscription providers (e.g., Sign in with ChatGPT) bill against the user's
                // plan quota rather than pay-per-token API rates; never hydrate API USD/1M pricing.
                let (prompt_price, completion_price) = match is_plan_included {
                    true => (Some(0.0), Some(0.0)),
                    false => (
                        raw.prompt_price_per_m
                            .or_else(|| ext.and_then(|e| e.prompt_price_per_m)),
                        raw.completion_price_per_m
                            .or_else(|| ext.and_then(|e| e.completion_price_per_m)),
                    ),
                };

                let is_free = is_verified_free(
                    &raw.id,
                    is_local_free || is_plan_included,
                    prompt_price,
                    completion_price,
                    raw.request_price,
                );

                let (final_prompt, final_completion) = match is_free {
                    true => (Some(0.0), Some(0.0)),
                    false => (prompt_price, completion_price),
                };

                let source = match ext.is_some() {
                    true => "provider+registry",
                    false => "provider",
                };

                Some(ModelInfo {
                    name: raw
                        .name
                        .or_else(|| ext.map(|e| e.name.clone()))
                        .unwrap_or_else(|| raw.id.clone()),
                    id: raw.id,
                    context_length: raw
                        .context_length
                        .or_else(|| ext.and_then(|e| e.context_length)),
                    max_output_tokens: raw
                        .max_output_tokens
                        .or_else(|| ext.and_then(|e| e.max_output_tokens)),
                    prompt_price_per_m: final_prompt,
                    completion_price_per_m: final_completion,
                    is_free,
                    supports_tools: raw
                        .supports_tools
                        .unwrap_or_else(|| ext.map(|e| e.supports_tools).unwrap_or(false)),
                    supports_reasoning: raw
                        .supports_reasoning
                        .unwrap_or_else(|| ext.map(|e| e.supports_reasoning).unwrap_or(false)),
                    source: source.to_string(),
                })
            })
            .collect(),

        // Provider `/models` unavailable (e.g., MiniMax plan without `/v1/models` or key not yet entered):
        // hydrate directly from live `models.dev` active text-chat entries for this provider.
        (true, false) => external
            .into_iter()
            .filter(|e| !e.is_deprecated && e.outputs_text && !is_non_chat_id(&e.id))
            .map(|e| {
                let (prompt_price, completion_price) = match is_plan_included {
                    true => (Some(0.0), Some(0.0)),
                    false => (e.prompt_price_per_m, e.completion_price_per_m),
                };
                let is_free = is_verified_free(
                    &e.id,
                    is_local_free || is_plan_included,
                    prompt_price,
                    completion_price,
                    0.0,
                );
                ModelInfo {
                    id: e.id,
                    name: e.name,
                    context_length: e.context_length,
                    max_output_tokens: e.max_output_tokens,
                    prompt_price_per_m: prompt_price,
                    completion_price_per_m: completion_price,
                    is_free,
                    supports_tools: e.supports_tools,
                    supports_reasoning: e.supports_reasoning,
                    source: "registry".to_string(),
                }
            })
            .collect(),

        (true, true) => Vec::new(),
    };

    rank_models(&mut resolved);
    resolved
}

/// Strictly distinguishes verified free models from unknown-price models.
fn is_verified_free(
    id: &str,
    is_local_free: bool,
    prompt_price: Option<f64>,
    completion_price: Option<f64>,
    request_price: f64,
) -> bool {
    let explicit_zero = matches!(
        (prompt_price, completion_price),
        (Some(p), Some(c)) if p == 0.0 && c == 0.0 && request_price <= 0.0
    );
    let lower = id.to_ascii_lowercase();
    is_local_free || lower.ends_with(":free") || lower.ends_with("-free") || explicit_zero
}

/// Deterministic multi-key ranking:
/// 1. FREE models first
/// 2. Tool-capable models first (essential for Zenko autonomous tool loop)
/// 3. Reasoning-capable models first
/// 4. Largest real max context window first
/// 5. Lowest total USD/1M cost first (for paid models)
/// 6. Lexicographical ID tie-breaker
pub fn rank_models(models: &mut [ModelInfo]) {
    models.sort_by(|a, b| {
        let primary = (
            !a.is_free,
            !a.supports_tools,
            !a.supports_reasoning,
            Reverse(a.context_length.unwrap_or(0)),
        )
            .cmp(&(
                !b.is_free,
                !b.supports_tools,
                !b.supports_reasoning,
                Reverse(b.context_length.unwrap_or(0)),
            ));

        match primary {
            Ordering::Equal => {
                let cost_a = total_cost_key(a);
                let cost_b = total_cost_key(b);
                cost_a
                    .total_cmp(&cost_b)
                    .then_with(|| a.id.cmp(&b.id))
            }
            other => other,
        }
    });
}

fn total_cost_key(m: &ModelInfo) -> f64 {
    match (m.prompt_price_per_m, m.completion_price_per_m) {
        (Some(p), Some(c)) => p + c,
        (Some(p), None) => p,
        (None, Some(c)) => c,
        (None, None) => f64::INFINITY,
    }
}

/// Full live discovery pipeline for any registered provider (zero hardcoded models).
pub async fn discover_provider_models(
    client: &Client,
    desc: &ProviderDescriptor,
    base_url: &str,
    api_key: Option<&str>,
    registry: Option<&CompactModelRegistry>,
) -> Result<Vec<ModelInfo>> {
    let endpoint = format!("{}/models", base_url.trim_end_matches('/'));
    let mut req = client.get(&endpoint).timeout(Duration::from_secs(10));
    if let Some(k) = api_key
        && !k.trim().is_empty()
    {
        req = match desc.dialect == zenko_core::ProviderDialect::Anthropic {
            true => req
                .header("x-api-key", k.trim())
                .header("anthropic-version", zenko_core::ANTHROPIC_API_VERSION),
            false => req.bearer_auth(k.trim()),
        };
    }

    let live_res = req.send().await;
    let live_models = match live_res {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(val) => parse_provider_models_json(&val, Utc::now()),
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    };

    if desc.id == "ollama" && !live_models.is_empty() {
        return Ok(enrich_ollama_models(client, base_url, live_models).await);
    }

    let is_llama_cpp_server = desc.id == PROVIDER_ID_LLAMA_CPP
        || live_models.iter().any(|m| m.is_llama_cpp)
        || (desc.id == "custom" && is_loopback_base_url(base_url) && !live_models.is_empty());
    if is_llama_cpp_server && !live_models.is_empty() {
        let enriched = enrich_llama_cpp_models(client, base_url, live_models).await;
        if !enriched.is_empty() {
            return Ok(enriched);
        }
        return Err(ZenkoError::Provider(format!(
            "no live chat models returned by {} ({endpoint})",
            desc.label
        )));
    }

    let external_models = registry
        .map(|reg| reg.models_for_keys(desc.metadata_keys))
        .unwrap_or_default();

    let merged = merge_and_rank_models(live_models, external_models, desc);
    match merged.is_empty() {
        true => Err(ZenkoError::Provider(format!(
            "no live models returned by {} ({endpoint})",
            desc.label
        ))),
        false => Ok(merged),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::find_provider;

    #[test]
    fn filters_expired_non_chat_negative_sentinels_and_sorts_free_first() {
        let now = DateTime::parse_from_rfc3339("2026-11-20T12:00:00Z")
            .expect("now")
            .with_timezone(&Utc);

        let openrouter_payload = json!({
            "data": [
                {
                    "id": "openrouter/auto",
                    "name": "Auto Router",
                    "context_length": 2000000,
                    "pricing": { "prompt": "-1", "completion": "-1" },
                    "supported_parameters": ["tools"]
                },
                {
                    "id": "vendor/expired-free:free",
                    "name": "Old Expired Model",
                    "context_length": 128000,
                    "expiration_date": "2025-01-01",
                    "pricing": { "prompt": "0", "completion": "0" },
                    "supported_parameters": ["tools"]
                },
                {
                    "id": "vendor/flux-image",
                    "name": "Flux Image Gen",
                    "context_length": 4096,
                    "architecture": { "output_modalities": ["image"] },
                    "pricing": { "prompt": "0", "completion": "0" }
                },
                {
                    "id": "paid/frontier-model",
                    "name": "Frontier Paid",
                    "context_length": 1000000,
                    "top_provider": { "max_completion_tokens": 65536 },
                    "pricing": { "prompt": "0.000003", "completion": "0.000015" },
                    "supported_parameters": ["tools", "reasoning"]
                },
                {
                    "id": "free/chat-only:free",
                    "name": "Free Chat Only",
                    "context_length": 256000,
                    "pricing": { "prompt": "0", "completion": "0" },
                    "supported_parameters": ["temperature"]
                },
                {
                    "id": "free/agent-tools:free",
                    "name": "Free Agent Tools",
                    "context_length": 131072,
                    "pricing": { "prompt": "0", "completion": "0" },
                    "supported_parameters": ["tools", "reasoning"]
                }
            ]
        });

        let raw = parse_provider_models_json(&openrouter_payload, now);
        let ranked = merge_and_rank_models(raw, Vec::new(), find_provider("openrouter"));

        assert_eq!(ranked.len(), 3);
        // Free + tools + reasoning must be #1!
        assert_eq!(ranked[0].id, "free/agent-tools:free");
        assert!(ranked[0].is_free);
        assert!(ranked[0].supports_tools);
        assert!(ranked[0].supports_reasoning);
        assert_eq!(ranked[0].context_length, Some(131072));
        // Other free model #2!
        assert_eq!(ranked[1].id, "free/chat-only:free");
        assert!(ranked[1].is_free);
        // Paid model #3 with exact USD/1M pricing & max output tokens!
        assert_eq!(ranked[2].id, "paid/frontier-model");
        assert!(!ranked[2].is_free);
        assert_eq!(ranked[2].context_length, Some(1_000_000));
        assert_eq!(ranked[2].max_output_tokens, Some(65536));
        assert!((ranked[2].prompt_price_per_m.expect("prompt") - 3.0).abs() < 1e-6);
    }

    #[test]
    fn hydrates_minimax_from_models_dev_and_filters_speech_or_deprecated() {
        let models_dev = json!({
            "minimax": {
                "models": {
                    "MiniMax-M3.1-Flash": {
                        "name": "MiniMax M3.1 Flash",
                        "status": "active",
                        "limit": { "context": 1000000, "output": 131072 },
                        "cost": { "input": 0.30, "output": 1.20 },
                        "tool_call": true,
                        "reasoning": true,
                        "modalities": { "input": ["text"], "output": ["text"] }
                    },
                    "MiniMax-Speech-2.8": {
                        "name": "MiniMax Speech",
                        "status": "active",
                        "modalities": { "input": ["text"], "output": ["audio"] }
                    },
                    "MiniMax-Old": {
                        "name": "Old Deprecated",
                        "status": "deprecated",
                        "limit": { "context": 32000 },
                        "modalities": { "input": ["text"], "output": ["text"] }
                    }
                }
            }
        });

        let desc = find_provider("minimax");
        let ext = extract_external_models(&models_dev, desc.metadata_keys);

        // Case A: provider `/models` returns bare ID without context/pricing -> hydrated from models.dev!
        let live_bare = parse_provider_models_json(
            &json!({"data": [{"id": "MiniMax-M3.1-Flash"}]}),
            Utc::now(),
        );
        let merged = merge_and_rank_models(live_bare, ext.clone(), desc);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, "MiniMax-M3.1-Flash");
        assert_eq!(merged[0].context_length, Some(1_000_000));
        assert_eq!(merged[0].max_output_tokens, Some(131_072));
        assert_eq!(merged[0].prompt_price_per_m, Some(0.30));
        assert!(merged[0].supports_tools);
        assert!(merged[0].supports_reasoning);
        assert_eq!(merged[0].source, "provider+registry");

        // Case B: provider `/models` unavailable -> falls back cleanly to live models.dev entries!
        let from_reg = merge_and_rank_models(Vec::new(), ext, desc);
        assert_eq!(from_reg.len(), 1);
        assert_eq!(from_reg[0].id, "MiniMax-M3.1-Flash");
        assert_eq!(from_reg[0].source, "registry");
    }

    #[test]
    fn parses_ollama_show_context_length_without_regex() {
        let show = json!({
            "model_info": {
                "general.architecture": "qwen2",
                "qwen2.context_length": 131072
            },
            "capabilities": ["completion", "tools", "thinking"]
        });
        assert_eq!(parse_ollama_show_json(&show), (Some(131072), true, true));
    }

    #[test]
    fn compact_registry_streams_only_registered_zenko_providers() {
        let raw = serde_json::to_vec(&json!({
            "unused_vendor_a": { "models": { "foo": { "name": "Ignored" } } },
            "minimax": {
                "models": {
                    "MiniMax-M3.1-Flash": {
                        "name": "MiniMax M3.1 Flash",
                        "limit": { "context": 1000000, "output": 131072 },
                        "cost": { "input": 0.30, "output": 1.20 },
                        "tool_call": true,
                        "reasoning": true
                    }
                }
            },
            "unused_vendor_b": { "models": { "bar": { "name": "Ignored 2" } } }
        }))
        .expect("raw bytes");

        let compact = CompactModelRegistry::parse_raw_models_dev_bytes(&raw).expect("compact");
        assert_eq!(compact.providers.len(), 1);
        assert!(compact.providers.contains_key("minimax"));
        assert!(!compact.providers.contains_key("unused_vendor_a"));
        let roundtrip_json = compact.to_compact_json().expect("json");
        let restored = CompactModelRegistry::from_compact_json(&roundtrip_json).expect("restore");
        let models = restored.models_for_keys(&["minimax"]);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "MiniMax-M3.1-Flash");
        assert_eq!(models[0].context_length, Some(1_000_000));
    }

    #[test]
    fn compact_registry_lookup_resolves_omitted_provider_models_and_router_suffixes() {
        let raw = serde_json::to_vec(&json!({
            "minimax": {
                "models": {
                    "MiniMax-M2.7": {
                        "name": "MiniMax M2.7",
                        "limit": { "context": 204800, "output": 131072 },
                        "tool_call": true,
                        "reasoning": true
                    }
                }
            }
        }))
        .expect("raw bytes");

        let compact = CompactModelRegistry::parse_raw_models_dev_bytes(&raw).expect("compact");
        let exact = compact
            .lookup_model(&["minimax", "minimax-cn"], "MiniMax-M2.7")
            .expect("exact match");
        assert_eq!(exact.context_length, Some(204_800));
        assert_eq!(exact.max_output_tokens, Some(131_072));
        assert!(exact.supports_reasoning);

        let ci_and_prefixed = compact
            .lookup_model(&["openrouter"], "minimax/minimax-m2.7")
            .expect("fallback suffix match");
        assert_eq!(ci_and_prefixed.context_length, Some(204_800));
        assert!(compact.lookup_model(&["minimax"], "").is_none());
    }

    #[test]
    fn recognizes_opencode_zen_dash_free_models_and_ranks_them_first() {
        let now = Utc::now();
        let payload = json!({
            "data": [
                { "id": "opencode/paid-model", "name": "Paid Model" },
                { "id": "opencode/deepseek-v4.1-flash-free", "name": "DeepSeek Flash Free" }
            ]
        });
        let raw = parse_provider_models_json(&payload, now);
        let ranked = merge_and_rank_models(raw, Vec::new(), find_provider("opencode_zen"));
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].id, "opencode/deepseek-v4.1-flash-free");
        assert!(ranked[0].is_free);
        assert!(!ranked[1].is_free);
    }

    #[test]
    fn parses_openai_codex_models_with_context_window_capabilities_and_zero_plan_cost() {
        let now = Utc::now();
        let payload = json!({
            "models": [
                {
                    "slug": "gpt-6.3-astra",
                    "display_name": "GPT-6.3-Astra",
                    "visibility": "list",
                    "context_window": 272000,
                    "supports_parallel_tool_calls": true,
                    "supports_reasoning_summaries": true,
                    "supported_reasoning_levels": [{"effort": "low"}, {"effort": "xhigh"}]
                },
                {
                    "slug": "gpt-6.2-sol",
                    "display_name": "GPT-6.2-Sol",
                    "visibility": "list",
                    "context_window": 500000,
                    "supports_parallel_tool_calls": true,
                    "supports_reasoning_summaries": true,
                    "supported_reasoning_levels": [{"effort": "low"}, {"effort": "high"}]
                },
                { "slug": "internal-hidden-exp", "display_name": "Hidden", "visibility": "hide" }
            ]
        });
        let raw = parse_provider_models_json(&payload, now);
        assert_eq!(raw.len(), 2);
        assert_eq!(raw[0].id, "gpt-6.3-astra");
        assert_eq!(raw[0].context_length, Some(272_000));
        assert_eq!(raw[0].supports_tools, Some(true));
        assert_eq!(raw[0].supports_reasoning, Some(true));

        let ext = vec![ExternalModelMeta {
            id: "gpt-6.2-sol".into(),
            name: "GPT-6.2-Sol".into(),
            context_length: Some(1_050_000),
            max_output_tokens: Some(128_000),
            prompt_price_per_m: Some(2.0),
            completion_price_per_m: Some(10.0),
            supports_tools: true,
            supports_reasoning: true,
            is_deprecated: false,
            outputs_text: true,
        }];
        let merged = merge_and_rank_models(raw, ext, find_provider("openai_codex"));
        assert_eq!(merged.len(), 2);
        // Live `context_window` (500k) wins over stale models.dev (1.05M), and OAuth plan cost stays $0.
        let sol = merged.iter().find(|m| m.id == "gpt-6.2-sol").expect("sol");
        assert_eq!(sol.context_length, Some(500_000));
        assert_eq!(sol.prompt_price_per_m, Some(0.0));
        assert_eq!(sol.completion_price_per_m, Some(0.0));
        assert!(sol.is_free);
        // Brand-new model absent from models.dev keeps full tools + reasoning + 272k context!
        let astra = merged.iter().find(|m| m.id == "gpt-6.3-astra").expect("astra");
        assert_eq!(astra.context_length, Some(272_000));
        assert!(astra.supports_tools);
        assert!(astra.supports_reasoning);
        assert_eq!(astra.prompt_price_per_m, Some(0.0));
    }

    #[test]
    fn parses_llama_cpp_models_and_props_with_live_n_ctx_and_capabilities() {
        let now = Utc::now();
        let models_payload = json!({
            "data": [{
                "id": "/home/aswin/llama.cpp/models/LFM3-1.7B-QAD-Q4_0.gguf",
                "object": "model",
                "owned_by": "llamacpp",
                "max_model_len": 32768,
                "meta": { "n_ctx_train": 262144, "n_params": 1728801920 }
            }]
        });
        let raw = parse_provider_models_json(&models_payload, now);
        assert_eq!(raw.len(), 1);
        assert!(raw[0].is_llama_cpp);
        assert_eq!(raw[0].context_length, Some(32_768));

        let props_payload = json!({
            "default_generation_settings": { "n_ctx": 32768 },
            "model_name": "LFM3-1.7B-QAD-Q4_0.gguf",
            "chat_template": "{% if tools %}<tools>{{ tools }}</tools>{% endif %}<think></think><tool_call>"
        });
        let (ctx, name, tools, thinking) = parse_llama_cpp_props_json(&props_payload);
        assert_eq!(ctx, Some(32_768));
        assert_eq!(name.as_deref(), Some("LFM3-1.7B-QAD-Q4_0.gguf"));
        assert!(tools);
        assert!(thinking);
        assert_eq!(
            clean_gguf_display_name("/home/aswin/llama.cpp/models/LFM3-1.7B-QAD-Q4_0.gguf"),
            "LFM3-1.7B-QAD-Q4_0"
        );
        assert_eq!(
            parse_llama_cpp_props_total_slots(&json!({ "total_slots": 4 })),
            Some(4)
        );
        assert_eq!(
            parse_llama_cpp_slots_json(&json!([{ "id": 0 }, { "id": 1 }, { "id": 2 }])),
            Some(3)
        );
        assert_eq!(parse_llama_cpp_slots_json(&json!([])), None);
    }
}
