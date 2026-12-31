use crate::constants::*;
use crate::error::{Result, ZenkoError};
use crate::registry::find_provider;
use crate::types::{HUB_CATEGORIES, HubEntry, RiskLevel};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use zenko_browser_core::config::{
    BrowserConfig, BrowserOverlayConfig, StandaloneBrowserSettings,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Strict read-only research & planning mode (blocks all file/shell/memory mutations; rank 0).
    Plan,
    Strict,
    Balanced,
    /// Default full-freedom mode: auto-approves normal coding/shell tools and asks permission
    /// only for dangerous/destructive commands (`rm -rf`, `sudo`, force-push, pipe-to-shell, etc.).
    #[default]
    Autonomous,
}

impl PermissionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Strict => "strict",
            Self::Balanced => "balanced",
            Self::Autonomous => "autonomous",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "plan" | "readonly" | "read_only" => Self::Plan,
            "strict" => Self::Strict,
            "balanced" => Self::Balanced,
            "autonomous" | "auto" => Self::Autonomous,
            _ => Self::Autonomous,
        }
    }

    /// Monotonic privilege rank (`Plan < Strict < Balanced < Autonomous`) for deterministic permission ceilings.
    pub fn rank(self) -> u8 {
        match self {
            Self::Plan => 0,
            Self::Strict => 1,
            Self::Balanced => 2,
            Self::Autonomous => 3,
        }
    }

    /// Returns the stricter (lower-privilege) of two permission modes so child subagents
    /// can never escalate above their parent's permission ceiling (Hermes monotonic guarantee).
    pub fn strictest(a: Self, b: Self) -> Self {
        match a.rank() <= b.rank() {
            true => a,
            false => b,
        }
    }

    pub fn is_read_only_plan(self) -> bool {
        matches!(self, Self::Plan)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    PermissionRequest,
    SubagentStart,
    SubagentStop,
    Stop,
    SessionEnd,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookConfig {
    #[serde(default)]
    pub id: String,
    pub event: HookEvent,
    #[serde(default)]
    pub matcher: String,
    pub command: String,
    #[serde(default = "default_hook_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_hook_min_profile")]
    pub min_profile: crate::types::HookProfile,
}

fn default_hook_timeout() -> u64 {
    crate::constants::DEFAULT_HOOK_TIMEOUT_SECS
}

fn default_hook_min_profile() -> crate::types::HookProfile {
    crate::types::HookProfile::Minimal
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    #[serde(default = "default_data_dir")]
    pub data_dir: String,
    #[serde(default = "default_hub_dir")]
    pub hub_dir: String,
    #[serde(default = "default_workspace_dir")]
    pub workspace_dir: String,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    #[serde(default = "default_max_tool_iterations")]
    pub max_tool_iterations: usize,
    #[serde(default = "default_daily_spend_limit")]
    pub daily_spend_limit_usd: f64,
    #[serde(default)]
    pub setup_completed: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            hub_dir: default_hub_dir(),
            workspace_dir: default_workspace_dir(),
            log_level: default_log_level(),
            max_tool_iterations: default_max_tool_iterations(),
            daily_spend_limit_usd: default_daily_spend_limit(),
            setup_completed: false,
        }
    }
}

fn default_data_dir() -> String {
    DEFAULT_DATA_DIR.to_string()
}
fn default_hub_dir() -> String {
    DEFAULT_HUB_DIR.to_string()
}
fn default_workspace_dir() -> String {
    DEFAULT_WORKSPACE_DIR.to_string()
}
fn default_log_level() -> String {
    DEFAULT_LOG_LEVEL.to_string()
}
fn default_max_tool_iterations() -> usize {
    DEFAULT_MAX_TOOL_ITERATIONS
}
fn default_daily_spend_limit() -> f64 {
    DEFAULT_DAILY_SPEND_LIMIT_USD
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebUiConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_bind")]
    pub bind: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub require_auth: bool,
}

impl Default for WebUiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            bind: default_bind(),
            port: default_port(),
            require_auth: true,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_bind() -> String {
    DEFAULT_WEBUI_BIND.to_string()
}
fn default_port() -> u16 {
    DEFAULT_WEBUI_PORT
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default = "default_provider_kind")]
    pub kind: String,
    #[serde(default = "default_openrouter_url")]
    pub base_url: String,
    #[serde(default = "default_lead_model")]
    pub lead_model: String,
    #[serde(default = "default_fast_model")]
    pub fast_model: String,
    #[serde(default = "default_fast_model")]
    pub plan_model: String,
    #[serde(default = "default_fast_model")]
    pub advisor_model: String,
    #[serde(default = "default_fast_model")]
    pub compaction_model: String,
    #[serde(default = "default_fast_model")]
    pub dream_model: String,
    #[serde(default = "default_fallbacks")]
    pub fallbacks: Vec<String>,
    #[serde(default = "default_provider_sort")]
    pub provider_sort: String,
    #[serde(default = "default_true")]
    pub enable_streaming: bool,
    #[serde(default = "default_true")]
    pub enable_prompt_caching: bool,
    #[serde(default = "default_true")]
    pub sticky_session_routing: bool,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// Optional user-pinned model thinking depth (`low`=Fast, `medium`=Balanced, `high`=Deep,
    /// `max`=Max). `None` delegates to Zenko's adaptive orchestrator (`Auto`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<crate::types::ReasoningEffort>,
    /// Optional provider prompt-cache TTL / retention hint (e.g. Anthropic `"5m"` | `"1h"`,
    /// OpenAI `"24h"` | `"in_memory"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_ttl: Option<String>,
    /// User-configured managed local model launchers (`llama_cpp`, `ollama`, `custom`)
    /// so selecting a local model automatically starts its server script and stops the previous one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_runtimes: Vec<LocalModelRuntimeConfig>,
    /// User-starred favorite `(provider_id, model_id)` shortcuts displayed at the top of the Model Picker
    /// for 1-click cross-provider switching without navigating provider drilldowns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorite_models: Vec<FavoriteModelEntry>,
}

/// Persisted cross-provider favorite model entry for quick 1-click selection in the Model Picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteModelEntry {
    pub provider_id: String,
    pub model_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// Declarative user-configured local server launcher for `llama_cpp`, `ollama`, or `custom` providers.
/// Human-only config (editable via Settings UI or `zenko.toml`; never exposed to AI agent tools).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalModelRuntimeConfig {
    pub id: String,
    pub provider: String,
    pub label: String,
    /// Optional explicit model ID sent to `/v1/chat/completions` (auto-discovered from `/v1/models` if blank).
    #[serde(default)]
    pub model_id: String,
    /// Loopback OpenAI-compatible base URL (e.g. `http://127.0.0.1:8080/v1`).
    pub base_url: String,
    /// Shell command or multi-line launch script (e.g. `lfm3 server 8080`).
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_local_runtime_health_path")]
    pub health_path: String,
    #[serde(default = "default_local_runtime_startup_timeout")]
    pub startup_timeout_secs: u64,
    /// Optional inactivity auto-unload in seconds (`0` = always on 24/7, recommended default).
    #[serde(default = "default_local_runtime_idle_unload")]
    pub idle_unload_secs: u64,
    /// Terminate previously running Zenko-managed local server before starting this model.
    #[serde(default = "default_true")]
    pub stop_on_switch: bool,
    /// Optional explicit `llama-server` parallel KV slot count (`-np`); auto-discovered via `/slots`
    /// when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kv_slot_count: Option<u16>,
    /// Optional host `MemAvailable` headroom floor (MiB) verified via `/proc/meminfo` before
    /// spawning so oversized `--ctx-size` / `--parallel` launches never trigger the Linux OOM killer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_available_ram_mib: Option<u64>,
    /// Optional CPU core affinity list (e.g. `"0-7"` or `"0,2,4,6"`) applied via `taskset -c` on
    /// Linux to protect host-offloaded KV memory bandwidth across NUMA / chiplet boundaries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_affinity: Option<String>,
    /// Tool-calling wire profile (`auto`, `native`, `compact_native`, `compact_tscg_gbnf`).
    #[serde(default)]
    pub tool_profile: crate::types::LocalToolProfile,
    /// Preserve the local `llama-server` launcher's CLI sampling defaults (omits Zenko's global
    /// `temperature` override unless explicit `sampling` overrides are configured below).
    #[serde(default = "default_true")]
    pub use_server_sampling: bool,
    /// Optional per-model sampling overrides (`temperature`, `top_p`, `top_k`, `min_p`, `repeat_penalty`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling: Option<crate::types::LocalSamplingOverrides>,
    /// When `true`, sends `chat_template_kwargs: {"enable_thinking": false}` for ultra-fast
    /// non-thinking local tool dispatch when supported by the model's Jinja template.
    #[serde(default)]
    pub disable_thinking: bool,
}

impl LocalModelRuntimeConfig {
    /// Effective selectable model identifier (explicit `model_id` when set, else launcher `id`).
    pub fn effective_model_id(&self) -> &str {
        let m = self.model_id.trim();
        match m.is_empty() {
            true => self.id.trim(),
            false => m,
        }
    }

    pub fn matches_model_or_id(&self, needle: &str) -> bool {
        let q = needle.trim();
        if q.is_empty() {
            return false;
        }
        self.id.eq_ignore_ascii_case(q)
            || (!self.model_id.trim().is_empty() && self.model_id.trim().eq_ignore_ascii_case(q))
    }

    pub fn clamped_startup_timeout_secs(&self) -> u64 {
        self.startup_timeout_secs.clamp(
            LOCAL_RUNTIME_MIN_STARTUP_TIMEOUT_SECS,
            LOCAL_RUNTIME_MAX_STARTUP_TIMEOUT_SECS,
        )
    }

    /// Validates an optional Linux `taskset -c` CPU affinity spec (pure ASCII digits, `,`, `-`).
    pub fn validated_cpu_affinity(&self) -> Option<&str> {
        let spec = self.cpu_affinity.as_deref()?.trim();
        let valid = !spec.is_empty()
            && spec.len() <= 64
            && spec.bytes().any(|b| b.is_ascii_digit())
            && spec
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b',' || b == b'-');
        valid.then_some(spec)
    }
}

/// Explicit FSM state for Zenko's Local Model Runtime Supervisor (zero `if/else` ladders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalRuntimeStateKind {
    #[default]
    Stopped,
    Starting,
    Running,
    Attached,
    Stopping,
    Failed,
}

/// Live serializable supervisor status snapshot shared by WebUI, Desktop, and `/api/bootstrap`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalRuntimeSnapshot {
    pub status: LocalRuntimeStateKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_entry_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub managed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default)]
    pub idle_unload_secs: u64,
    #[serde(default)]
    pub log_tail: Vec<String>,
    #[serde(default)]
    pub entries: Vec<LocalModelRuntimeConfig>,
}

/// Deterministic zero-regex check verifying `url` targets an HTTP loopback host
/// (`127.0.0.1`, `localhost`, or `[::1]`) so local process management never touches remote URLs.
pub fn is_loopback_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    let rest = match trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("HTTP://"))
    {
        Some(r) => r,
        None => return false,
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(ipv6) => ipv6.split(']').next().unwrap_or(""),
        None => authority.split(':').next().unwrap_or(""),
    };
    LOCAL_RUNTIME_LOOPBACK_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

/// Deterministic zero-regex slug normalizer for local runtime entry IDs (`a-z0-9-_.`).
pub fn sanitize_local_runtime_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        match lower {
            'a'..='z' | '0'..='9' | '.' | '_' => {
                out.push(lower);
                prev_dash = false;
            }
            _ => {
                if !out.is_empty() && !prev_dash {
                    out.push('-');
                    prev_dash = true;
                }
            }
        }
        if out.len() >= 64 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

fn default_local_runtime_health_path() -> String {
    LOCAL_RUNTIME_DEFAULT_HEALTH_PATH.to_string()
}
fn default_local_runtime_startup_timeout() -> u64 {
    LOCAL_RUNTIME_DEFAULT_STARTUP_TIMEOUT_SECS
}
fn default_local_runtime_idle_unload() -> u64 {
    LOCAL_RUNTIME_DEFAULT_IDLE_UNLOAD_SECS
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            kind: default_provider_kind(),
            base_url: default_openrouter_url(),
            lead_model: default_lead_model(),
            fast_model: default_fast_model(),
            plan_model: default_fast_model(),
            advisor_model: default_fast_model(),
            compaction_model: default_fast_model(),
            dream_model: default_fast_model(),
            fallbacks: default_fallbacks(),
            provider_sort: default_provider_sort(),
            enable_streaming: true,
            enable_prompt_caching: true,
            sticky_session_routing: true,
            temperature: default_temperature(),
            max_tokens: default_max_tokens(),
            reasoning_effort: None,
            prompt_cache_ttl: None,
            local_runtimes: Vec::new(),
            favorite_models: Vec::new(),
        }
    }
}

impl ProviderConfig {
    /// Toggles a favorite model entry (`(provider_id, model_id)` case-insensitive on provider,
    /// exact on model ID). Returns `true` when added and `false` when removed.
    pub fn toggle_favorite_model(&mut self, entry: FavoriteModelEntry) -> bool {
        let pid = entry.provider_id.trim();
        let mid = entry.model_id.trim();
        if pid.is_empty() || mid.is_empty() {
            return false;
        }
        if let Some(pos) = self
            .favorite_models
            .iter()
            .position(|f| f.provider_id.eq_ignore_ascii_case(pid) && f.model_id == mid)
        {
            self.favorite_models.remove(pos);
            return false;
        }
        if self.favorite_models.len() >= FAVORITE_MODELS_MAX_ENTRIES {
            self.favorite_models.pop();
        }
        self.favorite_models.insert(
            0,
            FavoriteModelEntry {
                provider_id: pid.to_string(),
                model_id: mid.to_string(),
                label: entry.label.trim().to_string(),
            },
        );
        true
    }
    /// Finds a configured local model launcher matching `(provider_kind, model_or_id)`.
    pub fn find_local_runtime(
        &self,
        provider_kind: &str,
        model_or_id: &str,
    ) -> Option<&LocalModelRuntimeConfig> {
        let desc = find_provider(provider_kind);
        self.local_runtimes
            .iter()
            .find(|e| e.provider.eq_ignore_ascii_case(desc.id) && e.matches_model_or_id(model_or_id))
    }

    /// Finds a configured local model launcher by its unique `id`.
    pub fn find_local_runtime_by_id(&self, id: &str) -> Option<&LocalModelRuntimeConfig> {
        let needle = id.trim();
        self.local_runtimes
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(needle))
    }

    /// Unified single-source-of-truth provider switch logic shared by WebUI Composer,
    /// Setup API, and Ratatui TUI wizard. Resets cross-provider model slots whenever
    /// switching to a different provider kind so stale models never leak across providers,
    /// and adopts a matching local launcher's `base_url` / canonical `model_id` automatically.
    pub fn switch_provider(
        &mut self,
        kind: &str,
        base_url_override: Option<&str>,
        lead_model_override: Option<&str>,
        sync_fast_model: bool,
    ) -> bool {
        let desc = find_provider(kind);
        let matched_launcher = lead_model_override
            .and_then(|m| self.find_local_runtime(desc.id, m))
            .cloned();
        let switched = !self.kind.eq_ignore_ascii_case(desc.id);
        self.kind = desc.id.to_string();
        if let Some(url) = base_url_override.map(str::trim).filter(|s| !s.is_empty()) {
            self.base_url = url.to_string();
        } else if let Some(ref launcher) = matched_launcher
            && !launcher.base_url.trim().is_empty()
        {
            self.base_url = launcher.base_url.trim().to_string();
        } else if switched {
            self.base_url = desc.default_base_url.to_string();
        }
        if switched {
            self.plan_model.clear();
            self.advisor_model.clear();
            self.compaction_model.clear();
            self.dream_model.clear();
            self.fallbacks
                .retain(|f| f.contains(crate::constants::PROVIDER_FALLBACK_SEP));
            if lead_model_override.map(str::trim).unwrap_or("").is_empty() {
                self.lead_model.clear();
                self.fast_model.clear();
            }
        }
        if let Some(m) = lead_model_override.map(str::trim).filter(|s| !s.is_empty()) {
            let effective = matched_launcher
                .as_ref()
                .map(|l| l.effective_model_id().to_string())
                .unwrap_or_else(|| m.to_string());
            self.lead_model = effective.clone();
            if sync_fast_model {
                self.fast_model = effective;
            }
        }
        switched
    }
}

fn default_provider_kind() -> String {
    DEFAULT_PROVIDER_ID.to_string()
}
fn default_openrouter_url() -> String {
    find_provider(DEFAULT_PROVIDER_ID).default_base_url.to_string()
}
fn default_lead_model() -> String {
    String::new()
}
fn default_fast_model() -> String {
    String::new()
}
fn default_fallbacks() -> Vec<String> {
    Vec::new()
}
fn default_provider_sort() -> String {
    DEFAULT_PROVIDER_SORT.to_string()
}
fn default_temperature() -> f32 {
    DEFAULT_TEMPERATURE
}
fn default_max_tokens() -> u32 {
    DEFAULT_MAX_TOKENS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelegramConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_tg_mode")]
    pub mode: String,
    #[serde(default = "default_true")]
    pub stream_drafts: bool,
    #[serde(default = "default_poll_timeout")]
    pub poll_timeout_secs: u64,
    #[serde(default)]
    pub default_permission: PermissionMode,
    #[serde(default)]
    pub bot_username: Option<String>,
}

impl Default for TelegramConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: default_tg_mode(),
            stream_drafts: true,
            poll_timeout_secs: default_poll_timeout(),
            default_permission: PermissionMode::Autonomous,
            bot_username: None,
        }
    }
}

fn default_tg_mode() -> String {
    DEFAULT_TELEGRAM_MODE.to_string()
}
fn default_poll_timeout() -> u64 {
    DEFAULT_TELEGRAM_POLL_TIMEOUT_SECS
}

/// Declarative webhook routing rule (`[[webhooks.rules]]` in `zenko.toml`) using RFC 6901
/// JSON pointer matching (zero regex) with built-in cooldown and hourly rate caps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookRuleConfig {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Source route segment `/api/webhooks/{source}` (or `*` for any source).
    pub source: String,
    /// Optional RFC 6901 JSON pointer into payload (e.g. `"/action"`, `"/ref"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_pointer: Option<String>,
    /// Allowed scalar string values at `match_pointer` (empty matches any existing value).
    #[serde(default)]
    pub match_values: Vec<String>,
    /// Prompt template supporting `{source}`, `{rule_id}`, and `{payload}` placeholders.
    #[serde(default)]
    pub prompt_template: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional Goal Loop ID to wake/resume immediately when this webhook matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_loop_id: Option<String>,
    /// Optional declarative workflow slug (`zenko://workflows/<slug>`) to trigger when this webhook matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_slug: Option<String>,
    #[serde(default = "default_webhook_cooldown")]
    pub cooldown_secs: u64,
    #[serde(default = "default_webhook_max_per_hour")]
    pub max_per_hour: usize,
}

fn default_webhook_cooldown() -> u64 {
    WEBHOOK_DEFAULT_COOLDOWN_SECS
}
fn default_webhook_max_per_hour() -> usize {
    WEBHOOK_DEFAULT_MAX_PER_HOUR
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WebhooksConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub rules: Vec<WebhookRuleConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillOptGateMetric {
    Hard,
    Soft,
    #[default]
    Mixed,
}

impl SkillOptGateMetric {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hard => "hard",
            Self::Soft => "soft",
            Self::Mixed => "mixed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hard" => Some(Self::Hard),
            "soft" => Some(Self::Soft),
            "mixed" => Some(Self::Mixed),
            _ => None,
        }
    }
}

/// Declarative SkillOpt & Skill Compiler tuning knobs (zero hardcoded optimizer thresholds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillOptConfig {
    /// Textual learning-rate cap: maximum atomic `SkillEditOp` mutations allowed per Sleep/Dream cycle.
    #[serde(default = "default_skill_opt_edit_budget")]
    pub edit_budget: usize,
    /// When `true` (default), candidate skill/memory patches must beat baseline on held-out evals.
    #[serde(default = "default_true")]
    pub gate_enabled: bool,
    /// Scoring blend used by the held-out validation gate (`hard`, `soft`, or `mixed`).
    #[serde(default)]
    pub gate_metric: SkillOptGateMetric,
    /// Reject any candidate edit that regresses a single previously passing held-out eval task.
    #[serde(default = "default_true")]
    pub gate_no_regression: bool,
    /// Automatically roll back patched skills flagged `Regressed` and log them in the rejected-edit buffer.
    #[serde(default = "default_true")]
    pub auto_rollback_regressed: bool,
    /// Minimum declarative quality rubric score (`0..=100`) required for compiled/evolved skills.
    #[serde(default = "default_skill_quality_min_score")]
    pub quality_min_score: u8,
    /// Token count above which skills are auto-split into a lean Hub `SKILL.md` + `references/*.md`.
    #[serde(default = "default_skill_split_threshold")]
    pub auto_split_threshold_tokens: usize,
    /// Deterministic paired bootstrap resamples for `evalkit` confidence intervals.
    #[serde(default = "default_skill_opt_bootstrap_iters")]
    pub bootstrap_iterations: usize,
    /// Optional user house-rules injected into Dream/SkillOpt reflection priors.
    #[serde(default)]
    pub preferences: String,
}

impl Default for SkillOptConfig {
    fn default() -> Self {
        Self {
            edit_budget: default_skill_opt_edit_budget(),
            gate_enabled: true,
            gate_metric: SkillOptGateMetric::Mixed,
            gate_no_regression: true,
            auto_rollback_regressed: true,
            quality_min_score: default_skill_quality_min_score(),
            auto_split_threshold_tokens: default_skill_split_threshold(),
            bootstrap_iterations: default_skill_opt_bootstrap_iters(),
            preferences: String::new(),
        }
    }
}

fn default_skill_opt_edit_budget() -> usize {
    SKILL_OPT_DEFAULT_EDIT_BUDGET
}

fn default_skill_quality_min_score() -> u8 {
    SKILL_QUALITY_DEFAULT_MIN_SCORE
}

fn default_skill_split_threshold() -> usize {
    SKILL_SPLIT_THRESHOLD_TOKENS
}

fn default_skill_opt_bootstrap_iters() -> usize {
    SKILL_OPT_DEFAULT_BOOTSTRAP_ITERS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsConfig {
    /// Hermes-style safety gate: agent/Dream-authored skills save as `status = "draft"` (`enabled = false`)
    /// until explicitly approved by the operator via CLI/WebUI/HTTP.
    #[serde(default = "default_true")]
    pub require_approval: bool,
    /// Allow Dream consolidation to propose reusable procedural skills as drafts after complex runs.
    #[serde(default = "default_true")]
    pub dream_propose_skills: bool,
    #[serde(default = "default_skill_max_history")]
    pub max_history_snapshots: usize,
    /// Trust & sanitization boundary for repository-local `.zenko/skills` and `.agents/skills`.
    #[serde(default)]
    pub workspace_policy: crate::types::WorkspaceSkillPolicy,
    /// When `false` (default), workspace skills cannot silently override built-in or global skills by slug.
    #[serde(default)]
    pub allow_workspace_overrides: bool,
    /// Hard token budget cap for Tier-2 `<available_skills>` catalog rendering.
    #[serde(default = "default_skill_catalog_max_tokens")]
    pub catalog_max_tokens: usize,
    /// SkillOpt validated self-evolution & multi-source skill compiler settings.
    #[serde(default)]
    pub opt: SkillOptConfig,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            require_approval: true,
            dream_propose_skills: true,
            max_history_snapshots: default_skill_max_history(),
            workspace_policy: crate::types::WorkspaceSkillPolicy::default(),
            allow_workspace_overrides: false,
            catalog_max_tokens: default_skill_catalog_max_tokens(),
            opt: SkillOptConfig::default(),
        }
    }
}

fn default_skill_max_history() -> usize {
    SKILL_MAX_HISTORY_SNAPSHOTS
}

fn default_skill_catalog_max_tokens() -> usize {
    SKILL_CATALOG_MAX_TOKENS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WatcherActionKind {
    #[default]
    Prompt,
    Script,
    GoalLoop,
    Workflow,
}

impl WatcherActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Script => "script",
            Self::GoalLoop => "goal_loop",
            Self::Workflow => "workflow",
        }
    }
}

/// Declarative low-CPU workspace file-change watcher (`[[watchers]]` in `zenko.toml`)
/// reusing Zenko's zero-regex `CompiledGlob`, debounce, rate caps, and self-edit loop prevention.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceWatcherConfig {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_workspace_dir")]
    pub path: String,
    #[serde(default = "default_watcher_glob")]
    pub glob: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_glob: Option<String>,
    #[serde(default = "default_watcher_poll")]
    pub poll_interval_secs: u64,
    #[serde(default = "default_watcher_debounce")]
    pub debounce_secs: u64,
    #[serde(default = "default_watcher_cooldown")]
    pub cooldown_secs: u64,
    #[serde(default = "default_watcher_max_per_hour")]
    pub max_per_hour: usize,
    #[serde(default)]
    pub action: WatcherActionKind,
    #[serde(default)]
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_loop_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

fn default_watcher_glob() -> String {
    "**/*".to_string()
}
fn default_watcher_poll() -> u64 {
    WATCHER_DEFAULT_POLL_INTERVAL_SECS
}
fn default_watcher_debounce() -> u64 {
    WATCHER_DEFAULT_DEBOUNCE_SECS
}
fn default_watcher_cooldown() -> u64 {
    WATCHER_DEFAULT_COOLDOWN_SECS
}
fn default_watcher_max_per_hour() -> usize {
    WATCHER_DEFAULT_MAX_PER_HOUR
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyConfig {
    #[serde(default)]
    pub mode: PermissionMode,
    #[serde(default = "default_shell_timeout")]
    pub shell_timeout_secs: u64,
    #[serde(default = "default_auto_background_secs")]
    pub auto_background_after_secs: u64,
    #[serde(default = "default_max_output_bytes")]
    pub max_output_bytes: usize,
    /// Enforce OS-native Linux Landlock filesystem write sandboxing on spawned shell commands
    /// (confines writes strictly to workspace, hub, `/tmp`, and `$CARGO_HOME`; gracefully degrades on non-Landlock hosts).
    #[serde(default = "default_true")]
    pub os_sandbox: bool,
    #[serde(default = "default_allowed_shell_prefixes")]
    pub allowed_shell_prefixes: Vec<String>,
    #[serde(default = "default_denied_shell_patterns")]
    pub denied_shell_patterns: Vec<String>,
    /// Runtime strictness profile governing built-in Rust quality-gate hooks & custom lifecycle hooks
    /// (`minimal` | `standard` [default] | `strict`; overridable via `ZENKO_HOOK_PROFILE`).
    #[serde(default)]
    pub hook_profile: crate::types::HookProfile,
    /// Optional hook IDs explicitly disabled in config (merged with `ZENKO_DISABLED_HOOKS`).
    #[serde(default)]
    pub disabled_hooks: Vec<String>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            mode: PermissionMode::Autonomous,
            shell_timeout_secs: default_shell_timeout(),
            auto_background_after_secs: default_auto_background_secs(),
            max_output_bytes: default_max_output_bytes(),
            os_sandbox: true,
            allowed_shell_prefixes: default_allowed_shell_prefixes(),
            denied_shell_patterns: default_denied_shell_patterns(),
            hook_profile: crate::types::HookProfile::default(),
            disabled_hooks: Vec::new(),
        }
    }
}

impl PolicyConfig {
    /// Resolves effective hook profile honoring `ZENKO_HOOK_PROFILE` env override.
    pub fn effective_hook_profile(&self) -> (crate::types::HookProfile, Option<crate::types::HookProfile>) {
        let env_override = std::env::var(ENV_ZENKO_HOOK_PROFILE)
            .ok()
            .and_then(|raw| crate::types::HookProfile::parse_loose(&raw));
        (env_override.unwrap_or(self.hook_profile), env_override)
    }

    /// Parses comma-separated disabled hook IDs from `ZENKO_DISABLED_HOOKS`.
    pub fn env_disabled_hooks() -> Vec<String> {
        std::env::var(ENV_ZENKO_DISABLED_HOOKS)
            .ok()
            .map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Returns `true` when `hook_id` is neither disabled in config/env AND meets `min_profile`.
    pub fn is_hook_active(&self, hook_id: &str, min_profile: crate::types::HookProfile) -> bool {
        let (effective, _) = self.effective_hook_profile();
        if !effective.allows(min_profile) {
            return false;
        }
        let target = hook_id.trim().to_ascii_lowercase();
        if target.is_empty() {
            return true;
        }
        let disabled_in_cfg = self
            .disabled_hooks
            .iter()
            .any(|id| id.trim().eq_ignore_ascii_case(&target));
        let disabled_in_env = Self::env_disabled_hooks()
            .iter()
            .any(|id| id == &target);
        !disabled_in_cfg && !disabled_in_env
    }
}

fn default_shell_timeout() -> u64 {
    DEFAULT_SHELL_TIMEOUT_SECS
}
fn default_auto_background_secs() -> u64 {
    DEFAULT_AUTO_BACKGROUND_SECS
}
fn default_max_output_bytes() -> usize {
    DEFAULT_MAX_OUTPUT_BYTES
}
fn default_allowed_shell_prefixes() -> Vec<String> {
    DEFAULT_ALLOWED_SHELL_PREFIXES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
fn default_denied_shell_patterns() -> Vec<String> {
    DEFAULT_DENIED_SHELL_PATTERNS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersConfig {
    /// Enforcement discipline for Zenko's native plan-first & Iron-Law verification workflow
    /// (`off`, `advisory`, `guided` [default], `strict`).
    #[serde(default)]
    pub mode: crate::types::ZPowersMode,
    /// Idempotently append `.zenko/sessions/` to local `.git/info/exclude` (never mutates `.gitignore`).
    #[serde(default = "default_true")]
    pub auto_git_exclude: bool,
    /// Maximum per-workspace `.zenko/sessions/<id>/` directories retained before pruning oldest entries.
    #[serde(default = "default_zpowers_max_sessions")]
    pub max_sessions_per_workspace: usize,
    /// Maximum age in days before stale `.zenko/sessions/<id>/` folders are pruned.
    #[serde(default = "default_zpowers_retention_days")]
    pub retention_days: u64,
    /// Consecutive failing verification/mutation strikes before triggering `zpowers` systematic Debug mode.
    #[serde(default = "default_zpowers_debug_strike_limit")]
    pub debug_strike_limit: usize,
    /// Automatically mirror `record_brainstorm`, `plan_update`, and `session_task` into `.zenko/sessions/<id>/zpowers/`.
    #[serde(default = "default_true")]
    pub sync_artifacts_to_workspace: bool,
}

fn default_zpowers_max_sessions() -> usize {
    crate::constants::ZPOWERS_DEFAULT_MAX_SESSIONS_PER_WORKSPACE
}

fn default_zpowers_retention_days() -> u64 {
    crate::constants::ZPOWERS_DEFAULT_RETENTION_DAYS
}

fn default_zpowers_debug_strike_limit() -> usize {
    crate::constants::ZPOWERS_DEFAULT_DEBUG_STRIKE_LIMIT
}

impl Default for ZPowersConfig {
    fn default() -> Self {
        Self {
            mode: crate::types::ZPowersMode::Guided,
            auto_git_exclude: true,
            max_sessions_per_workspace: default_zpowers_max_sessions(),
            retention_days: default_zpowers_retention_days(),
            debug_strike_limit: default_zpowers_debug_strike_limit(),
            sync_artifacts_to_workspace: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrchestratorConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub auto_recon: bool,
    #[serde(default = "default_true")]
    pub auto_brainstorm: bool,
    #[serde(default = "default_true")]
    pub phase_gating: bool,
    #[serde(default = "default_true")]
    pub adaptive_model_routing: bool,
    #[serde(default = "default_true")]
    pub adaptive_effort: bool,
    #[serde(default = "default_true")]
    pub loop_circuit_breaker: bool,
    #[serde(default = "default_true")]
    pub verification_gate: bool,
    #[serde(default)]
    pub zpowers: ZPowersConfig,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_recon: false,
            auto_brainstorm: true,
            phase_gating: true,
            adaptive_model_routing: true,
            adaptive_effort: true,
            loop_circuit_breaker: true,
            verification_gate: true,
            zpowers: ZPowersConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_microcompact_ratio")]
    pub microcompact_trigger_ratio: f64,
    #[serde(default = "default_compaction_ratio")]
    pub compaction_trigger_ratio: f64,
    #[serde(default = "default_true")]
    pub artifact_spilling: bool,
    #[serde(default = "default_true")]
    pub deferred_tool_loading: bool,
    /// Freeze the top-level `tools[]` JSON array across turns so activating deferred/MCP tools
    /// via `tool_search` + `invoke_tool` never invalidates provider KV prompt caches.
    #[serde(default = "default_true")]
    pub freeze_tool_schemas: bool,
    #[serde(default = "default_true")]
    pub auto_repo_rules: bool,
    /// Unified Zenko context & efficiency gear (`lite`, `balanced` [default], `high`, `ultra`).
    #[serde(default)]
    pub zmode: crate::types::ZMode,
    /// Native English output compression intensity (`off`, `lite`, `full`, `ultra`).
    #[serde(default)]
    pub concise_mode: crate::types::ConciseMode,
    /// Automatically relax terse phrasing for security warnings, irreversible confirmations, and Plan Mode trade-offs.
    #[serde(default = "default_true")]
    pub auto_clarity: bool,
    /// Enable Read-Less structural compression on bulky tool outputs with 100% verbatim `artifact:` recovery.
    #[serde(default = "default_true")]
    pub read_less: bool,
    /// Minimum byte threshold before Read-Less structural compression evaluates a tool output.
    #[serde(default = "default_read_less_min_bytes")]
    pub read_less_min_bytes: usize,
    /// Proactively compact at logical phase boundaries (`Recon -> Execute` and post-debug pivots)
    /// once context fill crosses 45% to prevent mid-refactor amnesia without waiting for emergency limits.
    #[serde(default = "default_true")]
    pub strategic_phase_compaction: bool,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            microcompact_trigger_ratio: default_microcompact_ratio(),
            compaction_trigger_ratio: default_compaction_ratio(),
            artifact_spilling: true,
            deferred_tool_loading: true,
            freeze_tool_schemas: true,
            auto_repo_rules: true,
            zmode: crate::types::ZMode::Balanced,
            concise_mode: crate::types::ConciseMode::Lite,
            auto_clarity: true,
            read_less: true,
            read_less_min_bytes: default_read_less_min_bytes(),
            strategic_phase_compaction: true,
        }
    }
}

fn default_microcompact_ratio() -> f64 {
    DEFAULT_MICROCOMPACT_TRIGGER_RATIO
}

fn default_compaction_ratio() -> f64 {
    DEFAULT_COMPACTION_TRIGGER_RATIO
}

fn default_read_less_min_bytes() -> usize {
    READ_LESS_DEFAULT_MIN_BYTES
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryConfig {
    #[serde(default = "default_true")]
    pub workspace_scoping: bool,
    #[serde(default = "default_true")]
    pub dedup_enabled: bool,
    #[serde(default = "default_true")]
    pub verify_file_staleness: bool,
    #[serde(default = "default_true")]
    pub dream_enabled: bool,
    #[serde(default = "default_dream_min_sessions")]
    pub dream_min_sessions: usize,
    #[serde(default = "default_dream_cooldown_hours")]
    pub dream_cooldown_hours: u64,
    #[serde(default = "default_true")]
    pub dream_auto_patch_docs: bool,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            workspace_scoping: true,
            dedup_enabled: true,
            verify_file_staleness: true,
            dream_enabled: true,
            dream_min_sessions: default_dream_min_sessions(),
            dream_cooldown_hours: default_dream_cooldown_hours(),
            dream_auto_patch_docs: true,
        }
    }
}

fn default_dream_min_sessions() -> usize {
    DREAM_DEFAULT_MIN_SESSIONS
}

fn default_dream_cooldown_hours() -> u64 {
    DREAM_DEFAULT_COOLDOWN_HOURS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_subagent_max_depth")]
    pub max_depth: u8,
    #[serde(default = "default_subagent_max_concurrent")]
    pub max_concurrent: usize,
    #[serde(default = "default_true")]
    pub worktrees_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_cleanup_worktrees: bool,
    #[serde(default = "default_true")]
    pub allow_fork_context: bool,
    #[serde(default = "default_subagent_wait_secs")]
    pub default_wait_secs: u64,
    #[serde(default = "default_subagent_max_duration_secs")]
    pub max_duration_secs: u64,
    #[serde(default = "default_subagent_max_cost_usd")]
    pub max_cost_usd: f64,
}

impl Default for SubagentsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_depth: default_subagent_max_depth(),
            max_concurrent: default_subagent_max_concurrent(),
            worktrees_enabled: true,
            auto_cleanup_worktrees: true,
            allow_fork_context: true,
            default_wait_secs: default_subagent_wait_secs(),
            max_duration_secs: default_subagent_max_duration_secs(),
            max_cost_usd: default_subagent_max_cost_usd(),
        }
    }
}

fn default_subagent_max_depth() -> u8 {
    MAX_SUBAGENT_DEPTH
}

fn default_subagent_max_concurrent() -> usize {
    MAX_CONCURRENT_SUBAGENTS
}

fn default_subagent_wait_secs() -> u64 {
    SUBAGENT_DEFAULT_WAIT_SECS
}

fn default_subagent_max_duration_secs() -> u64 {
    SUBAGENT_DEFAULT_MAX_DURATION_SECS
}

fn default_subagent_max_cost_usd() -> f64 {
    SUBAGENT_DEFAULT_MAX_COST_USD
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_checkpoint_max_per_session")]
    pub max_per_session: usize,
    #[serde(default = "default_checkpoint_retention_days")]
    pub retention_days: u64,
    #[serde(default = "default_checkpoint_max_file_bytes")]
    pub max_file_bytes: u64,
    #[serde(default = "default_true")]
    pub preserve_manual_edits: bool,
}

impl Default for CheckpointsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_per_session: default_checkpoint_max_per_session(),
            retention_days: default_checkpoint_retention_days(),
            max_file_bytes: default_checkpoint_max_file_bytes(),
            preserve_manual_edits: true,
        }
    }
}

fn default_checkpoint_max_per_session() -> usize {
    CHECKPOINT_MAX_PER_SESSION
}
fn default_checkpoint_retention_days() -> u64 {
    CHECKPOINT_RETENTION_DAYS
}
fn default_checkpoint_max_file_bytes() -> u64 {
    CHECKPOINT_MAX_FILE_BYTES
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// `auto` | `zsearch` | `searxng` | `tavily` | `brave` | `duckduckgo`
    #[serde(default = "default_web_search_provider")]
    pub provider: String,
    #[serde(default)]
    pub searxng_url: String,
    /// Explicit opt-in allowing self-hosted localhost/LAN SearXNG instances (keeps public SSRF guards intact).
    #[serde(default)]
    pub allow_private_searxng: bool,
    #[serde(default = "default_web_search_limit")]
    pub default_limit: usize,
    #[serde(default = "default_web_search_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_zsearch_cache_ttl")]
    pub cache_ttl_secs: u64,
    #[serde(default = "default_zsearch_max_concurrent_engines")]
    pub max_concurrent_engines: usize,
    #[serde(default = "default_zsearch_max_read_pages")]
    pub max_read_pages: usize,
    #[serde(default = "default_zsearch_default_category")]
    pub default_category: String,
    /// Optional operator-configured HTTP/HTTPS/SOCKS5 egress proxy pool rotated round-robin by `zcrawl`.
    #[serde(default)]
    pub proxy_urls: Vec<String>,
}

impl Default for WebSearchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: default_web_search_provider(),
            searxng_url: String::new(),
            allow_private_searxng: false,
            default_limit: default_web_search_limit(),
            timeout_secs: default_web_search_timeout(),
            cache_ttl_secs: default_zsearch_cache_ttl(),
            max_concurrent_engines: default_zsearch_max_concurrent_engines(),
            max_read_pages: default_zsearch_max_read_pages(),
            default_category: default_zsearch_default_category(),
            proxy_urls: Vec::new(),
        }
    }
}

fn default_web_search_provider() -> String {
    WEB_SEARCH_DEFAULT_PROVIDER.to_string()
}
fn default_web_search_limit() -> usize {
    WEB_SEARCH_DEFAULT_LIMIT
}
fn default_web_search_timeout() -> u64 {
    WEB_SEARCH_TIMEOUT_SECS
}
fn default_zsearch_cache_ttl() -> u64 {
    ZSEARCH_QUERY_CACHE_TTL_SECS
}
fn default_zsearch_max_concurrent_engines() -> usize {
    ZSEARCH_MAX_CONCURRENT_ENGINES
}
fn default_zsearch_max_read_pages() -> usize {
    ZSEARCH_MAX_READ_TOP
}
fn default_zsearch_default_category() -> String {
    ZSEARCH_DEFAULT_CATEGORY.to_string()
}

/// Persistent internal Research Vault configuration (hybrid SQLite FTS5 + TurboQuant RAG +
/// `hub:research/` Markdown dossiers + autonomous staging & Dream self-improvement).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchVaultConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Passively stage high-value URLs & chunks from `zsearch(read_top>0)`, `zcrawl`, and `zbrowser`.
    #[serde(default = "default_true")]
    pub auto_stage_sources: bool,
    /// Minimum declarative value score `[0.0..=1.0]` required to passively stage an extracted URL.
    #[serde(default = "default_research_auto_stage_min_score")]
    pub auto_stage_min_score: f64,
    /// Allow idle Dream cycles to consolidate uncaptured research sessions and prune dead unpinned URLs.
    #[serde(default = "default_true")]
    pub dream_consolidation: bool,
    /// Allow idle Dream cycles to conditionally refresh aging/stale pinned topics within daily budget.
    #[serde(default = "default_true")]
    pub dream_refresh_pinned: bool,
    /// Maximum curated research topics retained before unpinned stale archival kicks in.
    #[serde(default = "default_research_max_topics")]
    pub max_topics: usize,
    /// Maximum canonical URLs retained in the permanent Research Vault registry.
    #[serde(default = "default_research_max_sources")]
    pub max_sources: usize,
    /// Optional user-configured domain suffix -> `ResearchSourceTier` overrides (zero hardcoded sites in Rust).
    #[serde(default)]
    pub domain_tier_overrides: std::collections::BTreeMap<String, crate::ResearchSourceTier>,
}

impl Default for ResearchVaultConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_stage_sources: true,
            auto_stage_min_score: default_research_auto_stage_min_score(),
            dream_consolidation: true,
            dream_refresh_pinned: true,
            max_topics: default_research_max_topics(),
            max_sources: default_research_max_sources(),
            domain_tier_overrides: std::collections::BTreeMap::new(),
        }
    }
}

fn default_research_auto_stage_min_score() -> f64 {
    RESEARCH_VAULT_DEFAULT_AUTO_STAGE_MIN_SCORE
}
fn default_research_max_topics() -> usize {
    RESEARCH_VAULT_DEFAULT_MAX_TOPICS
}
fn default_research_max_sources() -> usize {
    RESEARCH_VAULT_DEFAULT_MAX_SOURCES
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspServerOverrideConfig {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub root_markers: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Automatically sync and attach fresh LSP errors to `hash_edit` / `write_file` / `apply_patch`
    /// results when a warm language server is already running for that workspace root (Oh My Pi pattern).
    #[serde(default = "default_true")]
    pub auto_diagnostics_on_edit: bool,
    #[serde(default = "default_lsp_idle_timeout")]
    pub idle_timeout_secs: u64,
    #[serde(default = "default_lsp_diag_wait_ms")]
    pub diagnostics_wait_ms: u64,
    #[serde(default = "default_lsp_req_timeout")]
    pub request_timeout_secs: u64,
    #[serde(default)]
    pub servers: Vec<LspServerOverrideConfig>,
}

impl Default for LspConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_diagnostics_on_edit: true,
            idle_timeout_secs: default_lsp_idle_timeout(),
            diagnostics_wait_ms: default_lsp_diag_wait_ms(),
            request_timeout_secs: default_lsp_req_timeout(),
            servers: Vec::new(),
        }
    }
}

fn default_lsp_idle_timeout() -> u64 {
    LSP_IDLE_TIMEOUT_SECS
}
fn default_lsp_diag_wait_ms() -> u64 {
    LSP_DIAGNOSTICS_WAIT_MS
}
fn default_lsp_req_timeout() -> u64 {
    LSP_REQUEST_TIMEOUT_SECS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    #[default]
    Stdio,
    Http,
}

impl McpTransport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Http => "http",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "http" | "https" | "sse" | "streamable_http" => Self::Http,
            _ => Self::Stdio,
        }
    }
}

/// Declarative external MCP server specification (`[[mcp_servers]]` in `zenko.toml`).
/// Synthesizes Codex CLI's allow/deny/timeout model + Hermes's parallel/HTTP transport + Zenko Vault secret indirection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    #[serde(default)]
    pub transport: McpTransport,
    /// Executable path or command name (for `transport = "stdio"`).
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Streamable HTTP endpoint URL (for `transport = "http"`).
    #[serde(default)]
    pub url: String,
    /// Static non-secret env vars passed to stdio child processes.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Map of `ENV_VAR_NAME -> VAULT_SECRET_KEY` resolved securely from `SecretVault` at spawn time (zero plaintext tokens in TOML!).
    #[serde(default)]
    pub env_secrets: BTreeMap<String, String>,
    /// Optional Vault secret key injected as `Authorization: Bearer <secret>` for Streamable HTTP servers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_header_secret: Option<String>,
    /// Optional extra non-secret HTTP headers.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub required: bool,
    /// Optional allowlist of remote tool names; if non-empty only listed tools are exposed.
    #[serde(default)]
    pub enabled_tools: Vec<String>,
    /// Explicit denylist of remote tool names (always overrides `enabled_tools`).
    #[serde(default)]
    pub disabled_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_override: Option<RiskLevel>,
    /// Explicit opt-in trusting this server's MCP `annotations.readOnlyHint == true` to downgrade
    /// read-only tools to `RiskLevel::Safe` (allowing them in Read-Only Plan Mode). Default `false`.
    #[serde(default)]
    pub trust_read_only_hints: bool,
    /// When true, tools from this MCP server may execute concurrently (`ToolConcurrency::Shared`).
    #[serde(default)]
    pub supports_parallel: bool,
    /// Explicit opt-in allowing localhost/LAN HTTP MCP servers.
    #[serde(default)]
    pub allow_private_url: bool,
    #[serde(default = "default_mcp_startup_timeout")]
    pub startup_timeout_secs: u64,
    #[serde(default = "default_mcp_tool_timeout")]
    pub tool_timeout_secs: u64,
    #[serde(default = "default_mcp_idle_timeout")]
    pub idle_timeout_secs: u64,
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            transport: McpTransport::Stdio,
            command: String::new(),
            args: Vec::new(),
            url: String::new(),
            env: BTreeMap::new(),
            env_secrets: BTreeMap::new(),
            auth_header_secret: None,
            headers: BTreeMap::new(),
            enabled: true,
            required: false,
            enabled_tools: Vec::new(),
            disabled_tools: Vec::new(),
            risk_override: None,
            trust_read_only_hints: false,
            supports_parallel: false,
            allow_private_url: false,
            startup_timeout_secs: default_mcp_startup_timeout(),
            tool_timeout_secs: default_mcp_tool_timeout(),
            idle_timeout_secs: default_mcp_idle_timeout(),
        }
    }
}

impl McpServerConfig {
    /// Deterministic allow/deny filter matching Codex CLI semantics (`disabled_tools` overrides `enabled_tools`).
    pub fn permits_remote_tool(&self, remote_name: &str) -> bool {
        if self.disabled_tools.iter().any(|d| d == remote_name) {
            return false;
        }
        match self.enabled_tools.is_empty() {
            true => true,
            false => self.enabled_tools.iter().any(|e| e == remote_name),
        }
    }
}

fn default_mcp_startup_timeout() -> u64 {
    MCP_STARTUP_TIMEOUT_SECS
}
fn default_mcp_tool_timeout() -> u64 {
    MCP_TOOL_TIMEOUT_SECS
}
fn default_mcp_idle_timeout() -> u64 {
    MCP_IDLE_TIMEOUT_SECS
}

/// Tier-aware Shunt context-protection settings (inspired by Spotify `portal-ai-plugins/shunt`).
/// Intercepts unconstrained full-file reads and unpiped bulk shell dumps (`cat`/`less`/`nl`...)
/// on expensive model tiers while automatically yielding on `fast_model` / Fast-tier subagents.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuntConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: crate::types::ShuntMode,
    #[serde(default = "default_shunt_min_lines")]
    pub min_lines: usize,
}

impl Default for ShuntConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: crate::types::ShuntMode::default(),
            min_lines: default_shunt_min_lines(),
        }
    }
}

fn default_shunt_min_lines() -> usize {
    SHUNT_DEFAULT_MIN_LINES
}

/// Experience-driven cross-session Token Economy settings (inspired by Microsoft TokenEconomizer).
/// All core mechanisms run deterministically with zero extra LLM calls by default.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_micro_skills: bool,
    #[serde(default = "default_true")]
    pub auto_tool_prune: bool,
    #[serde(default = "default_true")]
    pub p90_loop_guard: bool,
    #[serde(default)]
    pub optional_fast_judge: bool,
    #[serde(default = "default_economy_micro_skill_min_sessions")]
    pub micro_skill_min_sessions: u32,
    #[serde(default = "default_economy_tool_prune_min_prompts")]
    pub tool_prune_min_prompts: u32,
    #[serde(default = "default_economy_tool_prune_min_sessions")]
    pub tool_prune_min_sessions: u32,
    #[serde(default = "default_economy_tool_prune_reaudit_tasks")]
    pub tool_prune_reaudit_tasks: u32,
    #[serde(default = "default_economy_p90_multiplier")]
    pub p90_multiplier: f64,
    #[serde(default)]
    pub minimalism_mode: crate::types::CodeMinimalismMode,
    #[serde(default = "default_true")]
    pub auto_bloat_hint: bool,
    #[serde(default)]
    pub shunt: ShuntConfig,
}

impl Default for EconomyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_micro_skills: true,
            auto_tool_prune: true,
            p90_loop_guard: true,
            optional_fast_judge: false,
            micro_skill_min_sessions: default_economy_micro_skill_min_sessions(),
            tool_prune_min_prompts: default_economy_tool_prune_min_prompts(),
            tool_prune_min_sessions: default_economy_tool_prune_min_sessions(),
            tool_prune_reaudit_tasks: default_economy_tool_prune_reaudit_tasks(),
            p90_multiplier: default_economy_p90_multiplier(),
            minimalism_mode: crate::types::CodeMinimalismMode::default(),
            auto_bloat_hint: true,
            shunt: ShuntConfig::default(),
        }
    }
}

fn default_economy_micro_skill_min_sessions() -> u32 {
    ECONOMY_MICRO_SKILL_MIN_SESSIONS
}
fn default_economy_tool_prune_min_prompts() -> u32 {
    ECONOMY_TOOL_PRUNE_MIN_PROMPTS
}
fn default_economy_tool_prune_min_sessions() -> u32 {
    ECONOMY_TOOL_PRUNE_MIN_SESSIONS
}
fn default_economy_tool_prune_reaudit_tasks() -> u32 {
    ECONOMY_TOOL_PRUNE_REAUDIT_TASKS
}
fn default_economy_p90_multiplier() -> f64 {
    ECONOMY_LOOP_P90_MULTIPLIER
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AutocompleteMode {
    Off,
    #[default]
    LocalOnly,
    Hybrid,
    AiOnly,
}

impl AutocompleteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::LocalOnly => "local_only",
            Self::Hybrid => "hybrid",
            Self::AiOnly => "ai_only",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" | "none" => Self::Off,
            "hybrid" => Self::Hybrid,
            "ai_only" | "ai" => Self::AiOnly,
            _ => Self::LocalOnly,
        }
    }
}

/// Declarative configuration for ZenkoSuggest inline ghost-text prompt autocomplete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutocompleteConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: AutocompleteMode,
    #[serde(default = "default_suggest_max_history")]
    pub max_history_prompts: usize,
    #[serde(default = "default_true")]
    pub use_phrase_graph: bool,
    #[serde(default = "default_true")]
    pub use_workspace_slots: bool,
    /// Optional explicit fast model ID for Tier-2 hybrid/AI fallback (defaults to `provider.fast_model`).
    #[serde(default)]
    pub ai_model: String,
    #[serde(default = "default_suggest_debounce_ms")]
    pub debounce_ms: u16,
    #[serde(default = "default_suggest_ai_pause_ms")]
    pub ai_pause_ms: u16,
}

impl Default for AutocompleteConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: AutocompleteMode::LocalOnly,
            max_history_prompts: default_suggest_max_history(),
            use_phrase_graph: true,
            use_workspace_slots: true,
            ai_model: String::new(),
            debounce_ms: default_suggest_debounce_ms(),
            ai_pause_ms: default_suggest_ai_pause_ms(),
        }
    }
}

fn default_suggest_max_history() -> usize {
    SUGGEST_DEFAULT_MAX_HISTORY_PROMPTS
}

fn default_suggest_debounce_ms() -> u16 {
    SUGGEST_DEFAULT_DEBOUNCE_MS
}

fn default_suggest_ai_pause_ms() -> u16 {
    SUGGEST_AI_PAUSE_MS
}

/// Declarative configuration for Zenko Voice (TTS Read Aloud & STT Mic Dictation)
/// supporting English, Tamil (`தமிழ்`), Tanglish, free cloud APIs, and local CPU models.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    #[serde(default = "default_voice_tts_provider")]
    pub tts_provider: String,
    #[serde(default = "default_voice_tts_en")]
    pub tts_voice_en: String,
    #[serde(default = "default_voice_tts_ta")]
    pub tts_voice_ta: String,
    #[serde(default = "default_true")]
    pub tts_auto_detect_tamil: bool,
    #[serde(default = "default_voice_tts_rate")]
    pub tts_rate: f32,
    #[serde(default = "default_voice_local_tts_url")]
    pub tts_local_url: String,
    #[serde(default = "default_voice_tts_model")]
    pub tts_model: String,
    #[serde(default = "default_voice_stt_provider")]
    pub stt_provider: String,
    #[serde(default = "default_voice_stt_language")]
    pub stt_language: String,
    #[serde(default = "default_voice_stt_model")]
    pub stt_model: String,
    #[serde(default = "default_voice_local_stt_url")]
    pub stt_local_url: String,
    /// Dictation workflow mode: `"live_flow"` (Voice Flow live words) or `"recorder"` (Voice Recorder clip).
    #[serde(default = "default_voice_stt_input_mode")]
    pub stt_input_mode: String,
    /// Deterministic zero-regex cleanup of standalone hesitation fillers (`um`, `uh`, `erm`) in Voice Flow.
    #[serde(default = "default_true")]
    pub stt_clean_fillers: bool,
    #[serde(default)]
    pub auto_send_after_dictation: bool,
    #[serde(default = "default_voice_local_tts_model_id")]
    pub active_local_tts_model: String,
    #[serde(default = "default_voice_local_stt_model_id")]
    pub active_local_stt_model: String,
    /// Seconds of inactivity before pure-Rust TTS weights unload from RAM (`0` = unload immediately after speak).
    #[serde(default = "default_voice_idle_unload_secs")]
    pub tts_idle_unload_secs: u64,
    /// Seconds of inactivity before pure-Rust STT weights unload from RAM (`0` = unload immediately after transcribe).
    #[serde(default = "default_voice_idle_unload_secs")]
    pub stt_idle_unload_secs: u64,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            tts_provider: default_voice_tts_provider(),
            tts_voice_en: default_voice_tts_en(),
            tts_voice_ta: default_voice_tts_ta(),
            tts_auto_detect_tamil: true,
            tts_rate: default_voice_tts_rate(),
            tts_local_url: default_voice_local_tts_url(),
            tts_model: default_voice_tts_model(),
            stt_provider: default_voice_stt_provider(),
            stt_language: default_voice_stt_language(),
            stt_model: default_voice_stt_model(),
            stt_local_url: default_voice_local_stt_url(),
            stt_input_mode: default_voice_stt_input_mode(),
            stt_clean_fillers: true,
            auto_send_after_dictation: false,
            active_local_tts_model: default_voice_local_tts_model_id(),
            active_local_stt_model: default_voice_local_stt_model_id(),
            tts_idle_unload_secs: default_voice_idle_unload_secs(),
            stt_idle_unload_secs: default_voice_idle_unload_secs(),
        }
    }
}

fn default_voice_tts_provider() -> String { "edge_tts".into() }
fn default_voice_tts_en() -> String { "en-US-AriaNeural".into() }
fn default_voice_tts_ta() -> String { "ta-IN-PallaviNeural".into() }
fn default_voice_tts_rate() -> f32 { 1.0 }
fn default_voice_local_tts_url() -> String { VOICE_DEFAULT_LOCAL_TTS_URL.into() }
fn default_voice_tts_model() -> String { "kokoro".into() }
fn default_voice_stt_provider() -> String { "browser".into() }
fn default_voice_stt_language() -> String { "auto".into() }
fn default_voice_stt_model() -> String { "whisper-large-v3-turbo".into() }
fn default_voice_local_stt_url() -> String { VOICE_DEFAULT_LOCAL_STT_URL.into() }
fn default_voice_stt_input_mode() -> String { VOICE_INPUT_MODE_LIVE_FLOW.into() }
fn default_voice_local_tts_model_id() -> String { "kokoro-82m-candle".into() }
fn default_voice_local_stt_model_id() -> String { "whisper-tiny-en-q4".into() }
fn default_voice_idle_unload_secs() -> u64 { VOICE_NATIVE_IDLE_UNLOAD_SECS }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToastNotificationsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Show toast when a normal agent reply / thinking turn finishes (OFF by default).
    #[serde(default)]
    pub turn_completed: bool,
    /// Show toast when a tracked Session Task transitions to completed.
    #[serde(default = "default_true")]
    pub task_completed: bool,
    /// Show toast when the agent asks a clarifying question.
    #[serde(default = "default_true")]
    pub clarifications: bool,
    /// Show toast when a tool execution requires approval.
    #[serde(default = "default_true")]
    pub approvals: bool,
    /// Show toast when Skills, Workflows, or Loops are used or modified.
    #[serde(default = "default_true")]
    pub skills_workflows: bool,
    /// Show toast when Memory or Knowledge Graph is updated.
    #[serde(default = "default_true")]
    pub memory_graph: bool,
    /// Show toast when Research Vault dossiers are saved or read.
    #[serde(default = "default_true")]
    pub research_vault: bool,
    /// Show toast for workspace/UI actions (model switch, theme, steering, settings saved).
    #[serde(default = "default_true")]
    pub system_actions: bool,
    /// Show toast when errors or turn interruptions occur.
    #[serde(default = "default_true")]
    pub errors: bool,
}

impl Default for ToastNotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            turn_completed: false,
            task_completed: true,
            clarifications: true,
            approvals: true,
            skills_workflows: true,
            memory_graph: true,
            research_vault: true,
            system_actions: true,
            errors: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtcpSourceConfig {
    pub name: String,
    /// HTTP(S) discovery URL serving a UTCP JSON manual (e.g. `http://127.0.0.1:9000/.well-known/utcp`).
    pub discovery_url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_utcp_timeout_secs")]
    pub timeout_secs: u64,
    /// Fail-closed default (`false`): CLI call templates only execute if explicitly opted in by the user.
    #[serde(default)]
    pub allow_cli_templates: bool,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Maps HTTP header name -> SecretVault key name so API tokens never appear in `zenko.toml`.
    #[serde(default)]
    pub vault_header_keys: BTreeMap<String, String>,
}

fn default_utcp_timeout_secs() -> u64 {
    crate::UTCP_DEFAULT_TIMEOUT_SECS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Optional OTLP/HTTP JSON traces endpoint (e.g. `http://127.0.0.1:4318/v1/traces`).
    #[serde(default)]
    pub otlp_endpoint: String,
    #[serde(default = "default_otlp_service_name")]
    pub service_name: String,
    #[serde(default = "default_otlp_auto_flush_batch")]
    pub auto_flush_batch_size: usize,
}

fn default_otlp_service_name() -> String {
    crate::OTLP_DEFAULT_SERVICE_NAME.to_string()
}

fn default_otlp_auto_flush_batch() -> usize {
    crate::OTLP_DEFAULT_AUTO_FLUSH_BATCH
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            otlp_endpoint: String::new(),
            service_name: default_otlp_service_name(),
            auto_flush_batch_size: default_otlp_auto_flush_batch(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ZenkoConfig {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub webui: WebUiConfig,
    #[serde(default)]
    pub provider: ProviderConfig,
    #[serde(default)]
    pub telegram: TelegramConfig,
    #[serde(default)]
    pub webhooks: WebhooksConfig,
    #[serde(default)]
    pub policy: PolicyConfig,
    #[serde(default)]
    pub orchestrator: OrchestratorConfig,
    #[serde(default)]
    pub context: ContextConfig,
    #[serde(default)]
    pub economy: EconomyConfig,
    #[serde(default)]
    pub memory: MemoryConfig,
    #[serde(default)]
    pub subagents: SubagentsConfig,
    #[serde(default)]
    pub checkpoints: CheckpointsConfig,
    #[serde(default)]
    pub web_search: WebSearchConfig,
    #[serde(default)]
    pub research_vault: ResearchVaultConfig,
    #[serde(default)]
    pub browser: BrowserConfig,
    #[serde(default)]
    pub lsp: LspConfig,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    #[serde(default)]
    pub utcp_sources: Vec<UtcpSourceConfig>,
    #[serde(default)]
    pub telemetry: TelemetryConfig,
    #[serde(default)]
    pub skills: SkillsConfig,
    #[serde(default)]
    pub watchers: Vec<WorkspaceWatcherConfig>,
    #[serde(default)]
    pub hooks: Vec<HookConfig>,
    #[serde(default)]
    pub autocomplete: AutocompleteConfig,
    #[serde(default)]
    pub voice: VoiceConfig,
    #[serde(default)]
    pub notifications: ToastNotificationsConfig,
}

impl ZenkoConfig {
    pub fn default_config_path() -> PathBuf {
        expand_tilde("~/.zenko/zenko.toml")
    }

    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&raw)
            .map_err(|e| ZenkoError::Config(format!("failed to parse {}: {e}", path.display())))?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)
            .map_err(|e| ZenkoError::Config(format!("failed to serialize config: {e}")))?;
        crate::vault::write_owner_only_atomic(path, raw.as_bytes())?;
        Ok(())
    }

    pub fn resolved_data_dir(&self) -> PathBuf {
        expand_tilde(&self.general.data_dir)
    }

    pub fn resolved_hub_dir(&self) -> PathBuf {
        expand_tilde(&self.general.hub_dir)
    }

    /// Creates the default `~/zenko_hub/` categorized directory structure (`projects/`,
    /// `scripts/`, `media/{images,videos,audio}/`, `artifacts/`) if not yet present.
    pub fn ensure_hub_layout(&self) -> Result<PathBuf> {
        let root = self.resolved_hub_dir();
        std::fs::create_dir_all(&root)?;
        for sub in HUB_REQUIRED_SUBDIRS {
            std::fs::create_dir_all(root.join(sub))?;
        }
        Ok(root)
    }

    /// Lists categorized creations inside `~/zenko_hub/` (`projects/`, `scripts/`, `media/`, `artifacts/`).
    pub fn list_hub_entries(
        &self,
        category_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HubEntry>> {
        let hub_root = self.ensure_hub_layout()?;
        Ok(list_hub_entries_at(&hub_root, category_filter, limit))
    }

    pub fn resolved_workspace_dir(&self) -> PathBuf {
        let p = expand_tilde(&self.general.workspace_dir);
        let abs = if p.is_absolute() {
            p
        } else {
            match std::env::current_dir() {
                Ok(cwd) => {
                    let cleaned: PathBuf = p
                        .components()
                        .filter(|c| !matches!(c, std::path::Component::CurDir))
                        .collect();
                    match cleaned.as_os_str().is_empty() {
                        true => cwd,
                        false => cwd.join(cleaned),
                    }
                }
                Err(_) => p,
            }
        };
        abs.canonicalize().unwrap_or(abs)
    }

    pub fn db_path(&self) -> PathBuf {
        self.resolved_data_dir().join("zenko.db")
    }

    pub fn vault_path(&self) -> PathBuf {
        self.resolved_data_dir().join("vault.enc")
    }

    pub fn vault_key_path(&self) -> PathBuf {
        self.resolved_data_dir().join("vault.key")
    }

    pub fn socket_path(&self) -> PathBuf {
        self.resolved_data_dir().join("zenko.sock")
    }
}

pub fn list_hub_entries_at(
    hub_root: &Path,
    category_filter: Option<&str>,
    limit: usize,
) -> Vec<HubEntry> {
    let cap = limit.clamp(1, 200);
    let filter = category_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let mut out: Vec<HubEntry> = Vec::new();

    for cat in HUB_CATEGORIES {
        if let Some(want) = filter
            && !cat.id.eq_ignore_ascii_case(want) {
                continue;
            }
        let base = hub_root.join(cat.subdir);
        collect_hub_dir(&base, &base, cat.id, 0, &mut out);
    }

    out.sort_by_key(|a| std::cmp::Reverse(a.modified_at));
    out.truncate(cap);
    out
}

fn collect_hub_dir(
    root: &Path,
    dir: &Path,
    category: &str,
    depth: usize,
    out: &mut Vec<HubEntry>,
) {
    if depth > 3 || out.len() >= 256 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for dent in rd.flatten() {
        let path = dent.path();
        let Ok(meta) = dent.metadata() else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let modified_at = meta
            .modified()
            .map(chrono::DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());
        if meta.is_dir() {
            if depth == 0 && category == HUB_SUBDIR_PROJECTS {
                out.push(HubEntry {
                    category: category.to_string(),
                    rel_path: rel,
                    is_dir: true,
                    size_bytes: 0,
                    modified_at,
                });
            } else {
                collect_hub_dir(root, &path, category, depth + 1, out);
            }
        } else {
            out.push(HubEntry {
                category: category.to_string(),
                rel_path: rel,
                is_dir: false,
                size_bytes: meta.len(),
                modified_at,
            });
        }
    }
}

impl ZenkoConfig {
    /// Atomically applies a declarative `ZMode` preset (`lite`, `balanced`, `high`, `ultra`)
    /// across `ContextConfig` and `EconomyConfig` while preserving all safety & KV-cache invariants.
    pub fn apply_zmode(&mut self, mode: crate::types::ZMode) {
        let d = crate::registry::find_zmode(mode);
        self.context.zmode = d.mode;
        self.context.concise_mode = d.concise_mode;
        self.context.auto_clarity = true;
        self.context.read_less = d.read_less;
        self.context.read_less_min_bytes = d.read_less_min_bytes;
        self.context.microcompact_trigger_ratio = d.microcompact_trigger_ratio;
        self.context.compaction_trigger_ratio = d.compaction_trigger_ratio;
        self.context.artifact_spilling = true;
        self.context.deferred_tool_loading = true;
        self.context.freeze_tool_schemas = true;

        self.economy.enabled = true;
        self.economy.minimalism_mode = d.minimalism_mode;
        self.economy.auto_bloat_hint = d.auto_bloat_hint;
        self.economy.auto_micro_skills = d.auto_micro_skills;
        self.economy.auto_tool_prune = d.auto_tool_prune;
        self.economy.tool_prune_min_prompts = d.tool_prune_min_prompts;
        self.economy.tool_prune_min_sessions = d.tool_prune_min_sessions;
        self.economy.p90_loop_guard = d.p90_loop_guard;
        self.economy.p90_multiplier = d.p90_multiplier;
    }

    /// Returns `true` when individual context or economy settings diverge from the active `ZMode` preset.
    pub fn is_zmode_customized(&self) -> bool {
        let d = crate::registry::find_zmode(self.context.zmode);
        self.context.concise_mode != d.concise_mode
            || self.context.read_less != d.read_less
            || self.context.read_less_min_bytes != d.read_less_min_bytes
            || (self.context.microcompact_trigger_ratio - d.microcompact_trigger_ratio).abs() > 1e-6
            || (self.context.compaction_trigger_ratio - d.compaction_trigger_ratio).abs() > 1e-6
            || self.economy.minimalism_mode != d.minimalism_mode
            || self.economy.auto_bloat_hint != d.auto_bloat_hint
            || self.economy.auto_micro_skills != d.auto_micro_skills
            || self.economy.auto_tool_prune != d.auto_tool_prune
            || self.economy.p90_loop_guard != d.p90_loop_guard
            || !self.economy.enabled
    }
}

pub fn expand_tilde(input: &str) -> PathBuf {
    if let Some(stripped) = input.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    } else if input == "~"
        && let Some(home) = dirs::home_dir() {
            return home;
        }
    PathBuf::from(input)
}

/// Returns `true` when `path` resolves to the user's bare `$HOME` directory (shared across
/// workspace isolation, checkpoint skipping, and `zstudio` default output routing).
pub fn is_user_home_dir(path: &std::path::Path) -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let canon_p = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let canon_h = std::fs::canonicalize(&home).unwrap_or(home);
    canon_p == canon_h
}

#[cfg(test)]
mod tests {
    use super::ProviderConfig;

    #[test]
    fn switch_provider_resets_cross_provider_model_slots() {
        let mut p = ProviderConfig {
            kind: "openrouter".into(),
            lead_model: "anthropic/claude-sonnet-4".into(),
            fast_model: "openai/gpt-4o-mini".into(),
            fallbacks: vec![
                "openrouter-local-only".into(),
                "groq::openai/gpt-oss-120b".into(),
            ],
            ..Default::default()
        };

        p.switch_provider("minimax", None, Some("MiniMax-M3.1-Flash"), true);
        assert_eq!(p.kind, "minimax");
        assert_eq!(p.lead_model, "MiniMax-M3.1-Flash");
        assert_eq!(p.fast_model, "MiniMax-M3.1-Flash");
        assert_eq!(p.fallbacks, vec!["groq::openai/gpt-oss-120b"]);
        assert!(p.base_url.contains("minimax"));
    }

    #[test]
    fn zmode_default_is_balanced_and_apply_roundtrips_cleanly() {
        let mut cfg = super::ZenkoConfig::default();
        assert_eq!(cfg.context.zmode, crate::types::ZMode::Balanced);
        assert!(
            !cfg.is_zmode_customized(),
            "ZenkoConfig::default() must match ZMode::Balanced exactly"
        );

        for desc in crate::registry::ZMODE_REGISTRY {
            cfg.apply_zmode(desc.mode);
            assert_eq!(cfg.context.zmode, desc.mode);
            assert!(!cfg.is_zmode_customized());
            assert!(cfg.context.freeze_tool_schemas);
            assert!(cfg.context.artifact_spilling);
            assert!(cfg.context.auto_clarity);
            assert!(cfg.economy.enabled);
        }

        cfg.apply_zmode(crate::types::ZMode::Balanced);
        cfg.context.concise_mode = crate::types::ConciseMode::Ultra;
        assert!(cfg.is_zmode_customized());
    }

    #[test]
    fn save_writes_owner_only_mode_and_resolved_workspace_strips_trailing_dot() {
        let dir = std::env::temp_dir().join(format!("zenko_cfg_save_{}", crate::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cfg_path = dir.join("zenko.toml");
        let mut cfg = super::ZenkoConfig::default();
        cfg.general.workspace_dir = ".".into();
        cfg.save(&cfg_path).expect("save config");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&cfg_path).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, crate::constants::FILE_MODE_OWNER_ONLY);
        }

        let resolved = cfg.resolved_workspace_dir();
        let display = resolved.display().to_string();
        assert!(
            !display.ends_with("/."),
            "resolved_workspace_dir should not have trailing `/.`: {display}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn permission_mode_defaults_and_example_config_are_autonomous() {
        assert_eq!(super::PermissionMode::default(), super::PermissionMode::Autonomous);
        let cfg = super::ZenkoConfig::default();
        assert_eq!(cfg.policy.mode, super::PermissionMode::Autonomous);
        assert_eq!(cfg.telegram.default_permission, super::PermissionMode::Autonomous);

        let example: super::ZenkoConfig =
            toml::from_str(include_str!("../../../config/zenko.example.toml"))
                .expect("zenko.example.toml should parse cleanly");
        assert_eq!(example.policy.mode, super::PermissionMode::Autonomous);
        assert_eq!(example.telegram.default_permission, super::PermissionMode::Autonomous);
    }

    #[test]
    fn local_runtime_config_defaults_to_24_7_always_on_and_loopback_validation() {
        assert!(super::is_loopback_http_url("http://127.0.0.1:8080/v1"));
        assert!(super::is_loopback_http_url("http://localhost:11434/v1"));
        assert!(super::is_loopback_http_url("http://[::1]:8080/v1"));
        assert!(!super::is_loopback_http_url("https://api.openai.com/v1"));
        assert!(!super::is_loopback_http_url("http://192.168.1.50:8080/v1"));
        assert!(!super::is_loopback_http_url("http://127.0.0.1@evil.com/v1"));

        assert_eq!(super::sanitize_local_runtime_id("LFM3 1.7B (ik_llama.cpp)"), "lfm3-1.7b-ik_llama.cpp");

        let toml_src = r#"
            id = "lfm3-1.7b"
            provider = "llama_cpp"
            label = "LFM3 1.7B"
            base_url = "http://127.0.0.1:8080/v1"
            command = "lfm3 server 8080"
        "#;
        let entry: super::LocalModelRuntimeConfig = toml::from_str(toml_src).expect("parse entry");
        assert_eq!(entry.idle_unload_secs, 0, "default must be 0 (24/7 always-on)");
        assert!(entry.stop_on_switch);
        assert_eq!(entry.health_path, crate::LOCAL_RUNTIME_DEFAULT_HEALTH_PATH);
        assert_eq!(entry.effective_model_id(), "lfm3-1.7b");

        let mut prov = super::ProviderConfig::default();
        prov.local_runtimes.push(super::LocalModelRuntimeConfig {
            model_id: "/models/LFM3-1.7B.gguf".into(),
            base_url: "http://127.0.0.1:8081/v1".into(),
            ..entry
        });
        prov.switch_provider("llama_cpp", None, Some("lfm3-1.7b"), true);
        assert_eq!(prov.kind, "llama_cpp");
        assert_eq!(prov.base_url, "http://127.0.0.1:8081/v1");
        assert_eq!(prov.lead_model, "/models/LFM3-1.7B.gguf");
        assert_eq!(prov.fast_model, "/models/LFM3-1.7B.gguf");
    }

    #[test]
    fn provider_favorite_models_toggle_dedups_and_enforces_cap() {
        let mut prov = super::ProviderConfig::default();
        assert!(prov.toggle_favorite_model(super::FavoriteModelEntry {
            provider_id: "openai_codex".into(),
            model_id: "gpt-6.2-sol".into(),
            label: "GPT-6.2 Sol".into(),
        }));
        assert_eq!(prov.favorite_models.len(), 1);
        assert!(prov.toggle_favorite_model(super::FavoriteModelEntry {
            provider_id: "llama_cpp".into(),
            model_id: "lfm3-1.7b".into(),
            label: "LFM3 1.7B".into(),
        }));
        assert_eq!(prov.favorite_models.len(), 2);
        assert_eq!(prov.favorite_models[0].model_id, "lfm3-1.7b");

        // Toggling an existing favorite (case-insensitive provider) removes it cleanly
        assert!(!prov.toggle_favorite_model(super::FavoriteModelEntry {
            provider_id: "OPENAI_CODEX".into(),
            model_id: "gpt-6.2-sol".into(),
            label: String::new(),
        }));
        assert_eq!(prov.favorite_models.len(), 1);
        assert_eq!(prov.favorite_models[0].provider_id, "llama_cpp");
    }
}
