use crate::config::PermissionMode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ulid::Ulid;

pub use zenko_browser_core::types::*;

pub fn new_id() -> String {
    Ulid::new().to_string()
}

/// Returns `len` characters drawn exclusively from the 80-bit random tail of a ULID
/// (chars `10..26`), preventing timestamp-prefix collisions within the same second/millisecond.
pub fn new_random_suffix(len: usize) -> String {
    let id = new_id();
    let take = len.clamp(1, 16);
    id[id.len().saturating_sub(take)..].to_string()
}

/// Mints a collision-free permanent `stable_id` (`ctx_<12-char random ULID tail>`) for `zenko://id/` aliases.
pub fn new_stable_context_id() -> String {
    format!("ctx_{}", new_random_suffix(12).to_ascii_lowercase())
}

/// UTF-8 safe byte-bounded prefix slice (never panics on multi-byte character boundaries).
pub fn truncate_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    &s[..s.floor_char_boundary(max_bytes.min(s.len()))]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Running,
    WaitingApproval,
    Paused,
    Error,
}

impl SessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Paused => "paused",
            Self::Error => "error",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s {
            "running" => Self::Running,
            "waiting_approval" => Self::WaitingApproval,
            "paused" => Self::Paused,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatProject {
    pub id: String,
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub external_chat_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub model_override: Option<String>,
    pub permission_mode: PermissionMode,
    pub status: SessionStatus,
    pub head_event_id: Option<String>,
    pub frozen_system_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_role: Option<String>,
    #[serde(default)]
    pub agent_depth: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_branch: Option<String>,
    /// Optional ChatProject folder id grouping this conversation in the left sidebar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// Pinned chats appear at the top of the active Chats list.
    #[serde(default)]
    pub pinned: bool,
    /// Locked chats cannot be cleared or deleted until unlocked.
    #[serde(default)]
    pub locked: bool,
    /// Archived chats stay tucked into a collapsible Archived section.
    #[serde(default)]
    pub archived: bool,
    /// Number of direct child subagents spawned by this session (computed via SQL aggregate).
    #[serde(default)]
    pub subagent_count: usize,
    pub total_tokens: u64,
    pub total_cost_usd: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventRole {
    System,
    User,
    Assistant,
    Tool,
}

impl EventRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s {
            "system" => Self::System,
            "user" => Self::User,
            "tool" => Self::Tool,
            _ => Self::Assistant,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Message,
    Thinking,
    ToolCall,
    ToolResult,
    CompactionCheckpoint,
    SystemNote,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::Thinking => "thinking",
            Self::ToolCall => "tool_call",
            Self::ToolResult => "tool_result",
            Self::CompactionCheckpoint => "compaction_checkpoint",
            Self::SystemNote => "system_note",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s {
            "thinking" => Self::Thinking,
            "tool_call" => Self::ToolCall,
            "tool_result" => Self::ToolResult,
            "compaction_checkpoint" => Self::CompactionCheckpoint,
            "system_note" => Self::SystemNote,
            _ => Self::Message,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEvent {
    pub id: String,
    pub session_id: String,
    pub parent_id: Option<String>,
    pub branch_index: i64,
    pub role: EventRole,
    pub kind: EventKind,
    pub content_json: serde_json::Value,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    /// Provider-specific opaque metadata that must be echoed back verbatim on multi-turn
    /// tool calls (e.g. Google Gemini 2.5+ `extra_content: { "google": { "thought_signature": "..." } }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_content: Option<serde_json::Value>,
}

impl ToolCall {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        arguments: serde_json::Value,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            arguments,
            extra_content: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub mime_type: String,
    pub data_base64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UserAttachmentKind {
    Image,
    #[default]
    Document,
    Code,
    WorkspaceFile,
    WorkspaceFolder,
}

impl UserAttachmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Document => "document",
            Self::Code => "code",
            Self::WorkspaceFile => "workspace_file",
            Self::WorkspaceFolder => "workspace_folder",
        }
    }
}

/// Persisted user-attached file, pasted screenshot, or workspace path stored on a user `SessionEvent`.
/// Raw binary bytes live on disk under `<data_dir>/attachments/<session_id>/` to keep SQLite compact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAttachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub kind: UserAttachmentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: EventRole,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    /// Opaque provider-native reasoning output items (e.g. OpenAI Responses `reasoning` items
    /// with `encrypted_content`) replayed verbatim across stateless multi-turn tool loops.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning_items: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageAttachment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Safe,
    Moderate,
    Dangerous,
}

impl RiskLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Moderate => "moderate",
            Self::Dangerous => "dangerous",
        }
    }
}

/// Declarative tool schema loading strategy for prompt-cache efficiency.
/// `Eager` tools are always sent in `tools[]`; `Deferred` tools appear as a compact 1-line
/// catalog in Tier 2 and load full JSON schemas dynamically via `tool_search` (or direct invocation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolExposure {
    #[default]
    Eager,
    Deferred,
}

/// Declarative domain grouping for all Zenko tools (Hermes-inspired ToolSets, pure Rust zero hardcoding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolSet {
    #[default]
    CoreFs,
    CodeIntel,
    Execution,
    Git,
    Web,
    Memory,
    Orchestration,
    Subagents,
    Automation,
    Mcp,
}

impl ToolSet {
    pub const ALL: &'static [Self] = &[
        Self::CoreFs,
        Self::CodeIntel,
        Self::Execution,
        Self::Git,
        Self::Web,
        Self::Memory,
        Self::Orchestration,
        Self::Subagents,
        Self::Automation,
        Self::Mcp,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CoreFs => "core_fs",
            Self::CodeIntel => "code_intel",
            Self::Execution => "execution",
            Self::Git => "git",
            Self::Web => "web",
            Self::Memory => "memory",
            Self::Orchestration => "orchestration",
            Self::Subagents => "subagents",
            Self::Automation => "automation",
            Self::Mcp => "mcp",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "core_fs" | "fs" | "files" | "file" | "core" => Some(Self::CoreFs),
            "code_intel" | "code" | "lsp" | "search" | "intel" => Some(Self::CodeIntel),
            "execution" | "exec" | "shell" | "jobs" | "tasks" => Some(Self::Execution),
            "git" | "vcs" => Some(Self::Git),
            "web" | "http" | "browser" | "internet" => Some(Self::Web),
            "memory" | "mem" | "skills" | "context" | "sessions" => Some(Self::Memory),
            "orchestration" | "orch" | "plan" | "brainstorm" => Some(Self::Orchestration),
            "subagents" | "subagent" | "agents" | "agent" => Some(Self::Subagents),
            "automation" | "cron" | "goals" | "goal" | "schedule" => Some(Self::Automation),
            "mcp" | "external" => Some(Self::Mcp),
            _ => None,
        }
    }
}

/// Live environmental context evaluated by each tool's `is_available()` predicate
/// so unavailable tools never pollute prompts or catalogs.
#[derive(Debug, Clone, Copy)]
pub struct ToolAvailabilityContext {
    pub has_mcp_servers: bool,
    pub has_skills: bool,
    pub zpowers_enabled: bool,
    pub web_search_enabled: bool,
    pub browser_enabled: bool,
    pub is_subagent: bool,
    pub read_only: bool,
}

impl Default for ToolAvailabilityContext {
    fn default() -> Self {
        Self {
            has_mcp_servers: false,
            has_skills: false,
            zpowers_enabled: false,
            web_search_enabled: true,
            browser_enabled: true,
            is_subagent: false,
            read_only: false,
        }
    }
}

/// Compact summary of one permitted `ToolSet` returned by `tool_search(action="list_toolsets")`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSetSummary {
    pub id: String,
    pub label: String,
    pub description: String,
    pub eager_tools: Vec<String>,
    pub deferred_tools: Vec<String>,
}

/// Declarative single step inside a `batch_tools` composite/dataflow invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchToolCallItem {
    pub tool: String,
    #[serde(default)]
    pub args: serde_json::Value,
    /// Optional variable name capturing this step's (optionally extracted) output for downstream `${var}` templates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_as: Option<String>,
    /// When true, suppresses returning raw step output to LLM context (keeps intermediate data off-context like RLM/PTC).
    #[serde(default)]
    pub quiet: bool,
    /// Optional deterministic pure-Rust output projection (`raw`, `lines`, `first_line`, `paths`, `contains:<text>`, `head:<n>`, `tail:<n>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract: Option<String>,
}

/// Request payload forwarded from `batch_tools` into `ToolBatchBridge`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchToolRequest {
    pub calls: Vec<BatchToolCallItem>,
    #[serde(default)]
    pub stop_on_error: bool,
    pub max_chars_per_call: usize,
}

/// Per-step result emitted by `ToolBatchBridge::execute_batch`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchToolStepOutcome {
    pub index: usize,
    pub tool: String,
    pub is_error: bool,
    pub skipped: bool,
    #[serde(default)]
    pub quiet: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound_var: Option<String>,
    pub duration_ms: u64,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_output_preview: Option<String>,
    #[serde(default)]
    pub read_less_tokens_saved: u64,
    #[serde(default)]
    pub output_dedup_tokens_saved: u64,
    #[serde(default)]
    pub shunt_tokens_saved: u64,
    #[serde(default)]
    pub ccr_recovery: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision_image_path: Option<String>,
}

/// Declarative PTY terminal action for persistent `shell_exec(session=...)` sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PtyAction {
    #[default]
    Exec,
    Send,
    Close,
    List,
}

impl PtyAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "exec" | "run" => Some(Self::Exec),
            "send" | "stdin" | "input" | "write" => Some(Self::Send),
            "close" | "stop" | "kill" => Some(Self::Close),
            "list" | "status" => Some(Self::List),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exec => "exec",
            Self::Send => "send",
            Self::Close => "close",
            Self::List => "list",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
    pub risk: RiskLevel,
}

/// Optional STRIPS/Horn symbolic precondition, effect, and negative-routing contract attached to
/// any built-in, skill, or MCP tool (`_meta.tool_lattice`) for deductive backward chaining,
/// dynamic ready-frontier gating, and compact TSCG wire rendering.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPreconditionContract {
    #[serde(default)]
    pub preconditions: Vec<String>,
    #[serde(default)]
    pub add_effects: Vec<String>,
    #[serde(default)]
    pub del_effects: Vec<String>,
    #[serde(default)]
    pub anti_patterns: Vec<String>,
    #[serde(default)]
    pub synthetic_queries: Vec<String>,
}

impl ToolPreconditionContract {
    pub fn is_empty(&self) -> bool {
        self.preconditions.is_empty()
            && self.add_effects.is_empty()
            && self.del_effects.is_empty()
            && self.anti_patterns.is_empty()
            && self.synthetic_queries.is_empty()
    }
}

/// Session-scoped symbolic `WorldState` predicate set tracking satisfied preconditions
/// (e.g. `skill:<slug>:loaded`, `auth:<svc>`, `git:committed`, MCP custom predicates).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldState {
    #[serde(default)]
    pub predicates: std::collections::BTreeSet<String>,
}

impl WorldState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn normalize_predicate(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > crate::TOOL_LOGIC_PRED_MAX_LEN {
            return None;
        }
        Some(trimmed.to_ascii_lowercase())
    }

    pub fn skill_loaded_predicate(slug: &str) -> String {
        format!(
            "{}{}{}",
            crate::TOOL_LOGIC_SKILL_LOADED_PREFIX,
            slug.trim().to_ascii_lowercase(),
            crate::TOOL_LOGIC_SKILL_LOADED_SUFFIX
        )
    }

    pub fn insert(&mut self, pred: &str) -> bool {
        let Some(norm) = Self::normalize_predicate(pred) else {
            return false;
        };
        if self.predicates.len() >= crate::TOOL_LOGIC_MAX_WORLD_PREDICATES
            && !self.predicates.contains(&norm)
        {
            return false;
        }
        self.predicates.insert(norm)
    }

    pub fn remove(&mut self, pred: &str) -> bool {
        match Self::normalize_predicate(pred) {
            Some(norm) => self.predicates.remove(&norm),
            None => false,
        }
    }

    pub fn contains(&self, pred: &str) -> bool {
        Self::normalize_predicate(pred)
            .is_some_and(|norm| self.predicates.contains(&norm))
    }

    pub fn satisfies(&self, preconditions: &[String]) -> bool {
        preconditions.iter().all(|p| self.contains(p))
    }

    pub fn missing<'a>(&self, preconditions: &'a [String]) -> Vec<&'a str> {
        preconditions
            .iter()
            .filter(|p| !self.contains(p))
            .map(String::as_str)
            .collect()
    }

    pub fn apply_effects(&mut self, add_effects: &[String], del_effects: &[String]) {
        for del in del_effects {
            self.remove(del);
        }
        for add in add_effects {
            self.insert(add);
        }
    }

    pub fn clear_skill_predicates(&mut self) {
        self.predicates.retain(|p| {
            !(p.starts_with(crate::TOOL_LOGIC_SKILL_LOADED_PREFIX)
                && p.ends_with(crate::TOOL_LOGIC_SKILL_LOADED_SUFFIX))
        });
    }
}

/// Dynamic Ready-Frontier projection `F*(S*, W)` for deferred tool discovery:
/// enforces Pink-Elephant Opacity by exposing only ready tools, ready prerequisite order,
/// and an opaque `locked_count` (never naming locked downstream tools in prose).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReadyFrontierReport {
    pub ready_tools: Vec<ToolSpec>,
    #[serde(default)]
    pub contracts: std::collections::BTreeMap<String, ToolPreconditionContract>,
    #[serde(default)]
    pub prerequisite_order: Vec<String>,
    #[serde(default)]
    pub locked_count: usize,
    #[serde(default)]
    pub completed_prereq_count: usize,
}

/// Declarative operational metadata for a tool, unifying taint tracking, circuit-breaker scope,
/// router deadline tier, and Stage-A compaction eligibility in one single source of truth.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolMetadata {
    /// Output may originate from untrusted external web/MCP/crawl/vault sources (taints online learning).
    pub produces_untrusted_content: bool,
    /// Backed by an external network/daemon/MCP/LSP dependency whose `ToolOutput::err` indicates
    /// tool/infrastructure health degradation (unlike local TDD `shell_exec` exit codes).
    pub external_or_daemon: bool,
    /// Uses the extended router fallback timeout (`TOOL_ROUTER_LONG_TIMEOUT_SECS`) instead of standard.
    pub long_running: bool,
    /// Eligible for Stage-A lossless microcompaction once outside the recent tail.
    pub microcompactable: bool,
    /// High-signal state/planning tool strictly exempt from Stage-A microcompaction.
    pub compaction_protected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolLatticeHealthItem {
    pub tool_name: String,
    pub alpha: f64,
    pub beta: f64,
    pub posterior_mean: f64,
    pub ranking_multiplier: f64,
    pub consecutive_failures: u32,
    pub total_calls: u64,
    pub circuit_open: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolLatticeReadCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub hit_rate: f64,
    pub stale_epoch_drops: u64,
    pub external_drift_drops: u64,
    pub aba_aborted_stores: u64,
    pub invalidations: u64,
    #[serde(default)]
    pub speculative_prefetches: u64,
    #[serde(default)]
    pub speculative_hits: u64,
    #[serde(default)]
    pub speculative_rejected_unsafe: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolLatticeCatalogSummary {
    pub total_tools: usize,
    pub eager_tools: usize,
    pub deferred_tools: usize,
    pub mcp_tools: usize,
    pub open_circuits: usize,
    pub quarantined_mcp_pins: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolLatticeJargonItem {
    pub stem: String,
    pub tool_name: String,
    pub pos: u32,
    pub neg: u32,
    pub precision: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolLatticeReport {
    pub catalog: ToolLatticeCatalogSummary,
    pub read_cache: ToolLatticeReadCacheStats,
    pub health: Vec<ToolLatticeHealthItem>,
    pub jargon_aliases: Vec<ToolLatticeJargonItem>,
    pub transitions: Vec<ToolTransitionRecord>,
    pub mcp_pins: Vec<McpToolPinRecord>,
}

/// Metadata returned when an oversized tool output is spilled atomically to `~/.zenko/artifacts/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactSpillRecord {
    pub handle: String,
    pub abs_path: String,
    pub total_bytes: usize,
    pub total_lines: usize,
    pub preview: String,
}

/// Deterministic cumulative file-operation & artifact ledger carried across Stage-B compactions
/// (Oh My Pi pattern: ensures the agent never forgets edited, created, deleted, or read files).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionFileLedger {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_read: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_modified: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_created: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_deleted: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<String>,
}

impl CompactionFileLedger {
    pub fn is_empty(&self) -> bool {
        self.files_read.is_empty()
            && self.files_modified.is_empty()
            && self.files_created.is_empty()
            && self.files_deleted.is_empty()
            && self.artifacts.is_empty()
    }
}

/// Durable session-scoped scratchpad variable surviving Stage-B compactions (Prime Agent pattern).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionVarEntry {
    pub session_id: String,
    pub key: String,
    pub summary: String,
    pub value: String,
    pub byte_len: usize,
    pub updated_at: DateTime<Utc>,
}

/// Persisted `EventKind::CompactionCheckpoint` payload stored in SQLite for zero-loss,
/// cache-friendly long-horizon session continuity (Oh My Pi + Codex + Hermes synthesis).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionCheckpointPayload {
    pub version: u32,
    pub summary: String,
    pub first_kept_event_id: String,
    pub compacted_events_count: usize,
    pub estimated_tokens_before: usize,
    pub estimated_tokens_after: usize,
    pub model: String,
    pub created_at: DateTime<Utc>,
    /// Hermes-style verbatim Turn-1 user goal anchor preserved across repeated compactions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_goal: Option<String>,
    /// Oh My Pi-style deterministic cumulative file-operation & artifact ledger.
    #[serde(default)]
    pub file_ledger: CompactionFileLedger,
}

/// Pure-English output conciseness tier (`off`, `lite`, `full`, `ultra`).
/// Inspired by ASD-STE100 Simplified Technical English with strict Verbatim Payload Protection
/// and Auto-Clarity safety hatch (zero non-English variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConciseMode {
    Off,
    #[default]
    Lite,
    Full,
    Ultra,
}

impl ConciseMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Lite => "lite",
            Self::Full => "full",
            Self::Ultra => "ultra",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "normal" | "standard" | "disabled" => Some(Self::Off),
            "lite" | "light" | "crisp" => Some(Self::Lite),
            "full" | "concise" | "terse" | "caveman" => Some(Self::Full),
            "ultra" | "max" | "extreme" | "ultracave" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        Self::parse(raw).unwrap_or_default()
    }

    pub fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Declarative action enum for reusable Landlock-sandboxed `script_block` automation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptBlockAction {
    List,
    Save,
    Read,
    Run,
    Delete,
}

impl ScriptBlockAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Save => "save",
            Self::Read => "read",
            Self::Run => "run",
            Self::Delete => "delete",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list" | "ls" => Some(Self::List),
            "save" | "create" | "upsert" | "write" => Some(Self::Save),
            "read" | "get" | "show" | "view" => Some(Self::Read),
            "run" | "exec" | "execute" => Some(Self::Run),
            "delete" | "remove" | "rm" => Some(Self::Delete),
            _ => None,
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(self, Self::Save | Self::Run | Self::Delete)
    }
}

/// Deterministic summary returned by pure-Rust Markdown memory document compression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocCompressReport {
    pub doc_name: String,
    pub mode: ConciseMode,
    pub original_bytes: usize,
    pub compressed_bytes: usize,
    pub bytes_saved: usize,
    pub tokens_saved: usize,
    pub savings_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_snapshot_id: Option<String>,
    pub dry_run: bool,
    pub headings_preserved: usize,
    pub code_blocks_preserved: usize,
    pub preview: String,
}

/// Live token-budget & KV-cache breakdown for `context_inspect`, CLI `zenko context`, and WebUI drawer.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ContextBreakdown {
    pub session_id: String,
    pub model: String,
    pub context_window: u64,
    pub total_tokens: usize,
    pub utilization_pct: f64,
    pub tier1_tokens: usize,
    pub tier1_hash: String,
    pub tier2_tokens: usize,
    pub repo_rules_loaded: Vec<String>,
    pub tool_schema_tokens: usize,
    pub eager_tools_count: usize,
    pub deferred_active_count: usize,
    pub deferred_available_count: usize,
    pub history_tokens: usize,
    pub microcompacted_tools_count: usize,
    pub microcompacted_tokens_saved: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_checkpoint_id: Option<String>,
    pub checkpoints_count: usize,
    pub spilled_artifacts_count: usize,
    pub cache_hit_pct: f64,
    #[serde(default)]
    pub concise_mode: ConciseMode,
    #[serde(default)]
    pub auto_clarity: bool,
    #[serde(default)]
    pub read_less_enabled: bool,
    #[serde(default)]
    pub read_less_calls_compressed: usize,
    #[serde(default)]
    pub read_less_bytes_saved: u64,
    #[serde(default)]
    pub read_less_tokens_saved: usize,
    #[serde(default)]
    pub economy_net_tokens_saved: i64,
    #[serde(default)]
    pub economy_active_micro_skills: usize,
    #[serde(default)]
    pub economy_pruned_tools_count: usize,
    #[serde(default)]
    pub economy_p90_turn_calls: usize,
    #[serde(default)]
    pub minimalism_mode: CodeMinimalismMode,
    #[serde(default)]
    pub economy_lines_added: u64,
    #[serde(default)]
    pub economy_lines_deleted: u64,
    #[serde(default)]
    pub zmode: ZMode,
    #[serde(default)]
    pub zmode_customized: bool,
    #[serde(default)]
    pub cache_stability_warnings: Vec<String>,
    #[serde(default)]
    pub scoped_rules_loaded: Vec<String>,
    #[serde(default)]
    pub nested_repo_docs_count: usize,
    #[serde(default)]
    pub project_brain_pages_count: usize,
    #[serde(default)]
    pub hub_wiki_pages_count: usize,
    #[serde(default)]
    pub okf_concepts_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_cache_key: Option<String>,
    #[serde(default)]
    pub prefix_drift_reason: PrefixDriftReason,
    #[serde(default)]
    pub prefix_hit_ratio_pct: u8,
    #[serde(default)]
    pub calibrated_bytes_per_token: f64,
    #[serde(default)]
    pub session_vars_count: usize,
    #[serde(default)]
    pub microcompact_trigger_ratio: f64,
    #[serde(default)]
    pub compaction_trigger_ratio: f64,
    #[serde(default)]
    pub proactive_compaction_window: u64,
    /// True when the active session branch contains at least one user or assistant message
    /// (prevents blank newly-created chats from displaying non-zero base prompt fill before Turn 1).
    #[serde(default)]
    pub has_conversation_events: bool,
    /// Exact provider-reported active context fill (`tokens_in + tokens_out`) from the latest
    /// assistant iteration on the active branch (`0` before the first model response).
    #[serde(default)]
    pub last_turn_context_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            diff: None,
            metadata: None,
        }
    }

    pub fn ok_with_diff(content: impl Into<String>, diff: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            diff: Some(diff.into()),
            metadata: None,
        }
    }

    pub fn err(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            diff: None,
            metadata: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsageStats {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelInfo {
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
    pub is_free: bool,
    #[serde(default)]
    pub supports_tools: bool,
    #[serde(default)]
    pub supports_reasoning: bool,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningEffort {
    #[serde(alias = "fast", alias = "minimal")]
    Low,
    #[default]
    #[serde(alias = "balanced", alias = "standard")]
    Medium,
    #[serde(alias = "deep")]
    High,
    #[serde(alias = "xhigh", alias = "maximum", alias = "ultra")]
    Max,
}

pub const REASONING_EFFORTS: &[&str] = &["low", "medium", "high", "max"];

impl ReasoningEffort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Fast",
            Self::Medium => "Balanced",
            Self::High => "Deep",
            Self::Max => "Max",
        }
    }

    /// Wire value sent to OpenRouter (`reasoning.effort`: `low` | `medium` | `high` | `xhigh`).
    pub fn openrouter_effort_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "xhigh",
        }
    }

    /// Wire value sent to OpenAI-compatible Chat Completions reasoning models (`low` | `medium` | `high`).
    pub fn openai_effort_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High | Self::Max => "high",
        }
    }

    /// Wire value sent to OpenAI Responses API (`/v1/responses`) Codex / GPT-5 / GPT-6 models
    /// (`low` | `medium` | `high` | `xhigh`).
    pub fn openai_responses_effort_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "xhigh",
        }
    }

    /// Output headroom multiplier scaling thinking + response budget across Fast/Balanced/Deep/Max.
    pub fn budget_multiplier(self) -> f64 {
        match self {
            Self::Low => 0.70,
            Self::Medium => 1.00,
            Self::High => 1.35,
            Self::Max => 1.75,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" | "fast" | "minimal" => Some(Self::Low),
            "medium" | "balanced" | "standard" => Some(Self::Medium),
            "high" | "deep" => Some(Self::High),
            "max" | "xhigh" | "maximum" | "ultra" => Some(Self::Max),
            _ => None,
        }
    }

    pub fn from_tier(tier: ExecutionTier) -> Self {
        match tier {
            ExecutionTier::Instant => Self::Low,
            ExecutionTier::Standard => Self::Medium,
            ExecutionTier::Orchestrated => Self::High,
        }
    }

    pub fn escalated(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High | Self::Max => Self::Max,
        }
    }
}

/// Declarative `llama.cpp` CRANE lazy-grammar trigger (`grammar_triggers` entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrammarTrigger {
    pub word: String,
    #[serde(default)]
    pub at_start: bool,
}

/// Optional explicit sampling overrides forwarded to local OpenAI-compatible / `llama.cpp` servers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalSamplingOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_penalty: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
}

impl LocalSamplingOverrides {
    pub fn is_empty(&self) -> bool {
        self.temperature.is_none()
            && self.top_p.is_none()
            && self.top_k.is_none()
            && self.min_p.is_none()
            && self.repeat_penalty.is_none()
            && self.presence_penalty.is_none()
    }
}

/// Declarative tool-calling wire profile for local GGUF / `llama.cpp` / Ollama models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalToolProfile {
    /// Automatically chooses `CompactNative` for tight-window (`<=32K`) / high-friction local
    /// models and full `Native` for cloud or large-context models.
    #[default]
    Auto,
    /// Full standard Zenko prompt + native JSON `tools[]` (baseline behavior).
    Native,
    /// Ultra-compact local system prompt + compressed orthogonal schemas + proactive Turn-1
    /// Ready-Frontier tools over native `tools[]` + 1-shot GBNF repair fallback on malformed JSON.
    CompactNative,
    /// Ultra-compact TSCG Ready-Frontier signatures in prompt (omitting `tools[]`) paired with
    /// CRANE lazy GBNF constrained decoding (`grammar_lazy: true` on `<tool_call>`), ideal for
    /// 350M–3B SLMs or servers whose Jinja tool templates drop/mangle schemas.
    CompactTscgGbnf,
}

impl LocalToolProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Native => "native",
            Self::CompactNative => "compact_native",
            Self::CompactTscgGbnf => "compact_tscg_gbnf",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Some(Self::Auto),
            "native" | "baseline" | "full" => Some(Self::Native),
            "compact_native" | "compact-native" | "compact" | "local_compact" => {
                Some(Self::CompactNative)
            }
            "compact_tscg_gbnf" | "compact-tscg-gbnf" | "tscg_gbnf" | "gbnf" | "crane" => {
                Some(Self::CompactTscgGbnf)
            }
            _ => None,
        }
    }
}

/// Optional local-model constrained-decoding & sampling controls attached to `ChatRequest`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalInferenceControls {
    /// Raw GBNF grammar string (ONLY emitted on wire when `ChatRequest::tools` is empty so
    /// `ik_llama.cpp` never rejects simultaneous `tools[]` + custom `grammar`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grammar: Option<String>,
    /// Enables CRANE-style lazy grammar activation (`grammar_lazy: true`) so models reason
    /// freely in prose/`<think>` and clamp strictly into GBNF only upon emitting a trigger.
    #[serde(default)]
    pub grammar_lazy: bool,
    /// Trigger words that engage `grammar_lazy` (e.g. `<tool_call>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grammar_triggers: Vec<GrammarTrigger>,
    /// Optional explicit `tool_choice` override (`"required"`, `"auto"`, `"none"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice_override: Option<String>,
    /// When `true`, omits `"temperature"` from the request JSON so the local `llama-server`'s
    /// model-calibrated CLI defaults (`--temp 1.0 --top-p 0.95` on Bonsai-9B, `--temp 0.1` on LFM3)
    /// are preserved verbatim.
    #[serde(default)]
    pub omit_temperature: bool,
    /// Optional explicit local sampling parameters (`top_p`, `top_k`, `min_p`, `repeat_penalty`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling: Option<LocalSamplingOverrides>,
    /// Optional Jinja `chat_template_kwargs` object (e.g. `{"enable_thinking": false}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_template_kwargs: Option<serde_json::Value>,
    /// Optional `parallel_tool_calls` toggle (`Some(false)` keeps small SLMs focused on 1 tool/step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Optional `ik_llama.cpp` native reasoning token budget (`thinking_budget_tokens`) capping
    /// verbose `<think>` monologues on CPU-bound local SLMs (`Some(0)` disables thinking cleanly).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_budget_tokens: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub session_id: String,
    pub model: String,
    pub fallbacks: Vec<String>,
    pub system_prompt: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolSpec>,
    /// Keeps the frozen `tools[]` prefix intact for KV-cache reuse while instructing the
    /// provider (`tool_choice: "none"`) not to emit tool calls during final synthesis.
    #[serde(default)]
    pub disable_tool_calls: bool,
    pub temperature: f32,
    pub max_tokens: u32,
    #[serde(default = "default_req_true")]
    pub enable_streaming: bool,
    pub enable_prompt_caching: bool,
    pub sticky_session_routing: bool,
    pub provider_sort: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffort>,
    /// Deterministic LMCache-style prefix anchor key for sticky KV-cache routing on
    /// OpenAI / vLLM / SGLang + LMCache backends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_key: Option<String>,
    /// Optional JSON Schema for provider-native constrained decoding (`response_format` /
    /// `text.format` / Ollama/vLLM grammar) when emitting final structured output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<serde_json::Value>,
    /// Internal 1-shot fallback flag set by the HTTP client when an upstream rejects `strict: true`
    /// or `response_format` with HTTP 400/422.
    #[serde(default)]
    pub disable_strict_schemas: bool,
    /// When true, prevents the HTTP client from silently stripping multimodal image attachments on
    /// HTTP 400/422 so failover routing prefers vision-capable fallback models before text-only ones.
    #[serde(default)]
    pub preserve_vision_payload: bool,
    /// RFC 2104 HMAC-SHA256 tenant/session KV-cache isolation salt (`cache_salt`, CVE-2025-46570)
    /// for vLLM / SGLang / LMCache backends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_salt: Option<String>,
    /// When true (session untrusted-tainted or quarantined), signals LMCache `lmcache.skip_save`
    /// so poisoned content is never persisted into shared KV cache storage.
    #[serde(default)]
    pub skip_kv_cache_save: bool,
    /// Optional provider prompt-cache TTL / retention hint (`"5m"`, `"1h"`, `"24h"`, `"in_memory"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_cache_ttl: Option<String>,
    /// Native `llama-server` / `ik_llama.cpp` KV slot affinity (`id_slot`, `0..n_slots`) keeping
    /// each session pinned to a stable server KV slot without thrashing sibling streams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llama_slot_id: Option<i32>,
    /// Native `llama-server` prefix pin count (`n_keep`) preserving Tier-1+Tier-2 system/tool
    /// tokens across server-side context shifts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llama_n_keep: Option<u32>,
    /// Optional local-model grammar, sampling, and template controls.
    #[serde(default)]
    pub local_controls: LocalInferenceControls,
}

fn default_req_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LlmDelta {
    Thinking(String),
    Text(String),
    ToolCallComplete(ToolCall),
    /// Provider-native reasoning state item (e.g. OpenAI Responses `reasoning` item with
    /// `encrypted_content`) captured for stateless multi-turn replay.
    ReasoningItem(serde_json::Value),
    Usage(UsageStats),
    Done { finish_reason: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundMessage {
    pub id: String,
    pub channel: String,
    pub peer_id: String,
    pub username: Option<String>,
    pub chat_id: String,
    pub thread_id: Option<String>,
    pub session_id: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundMessage {
    pub channel: String,
    pub chat_id: String,
    pub thread_id: Option<String>,
    pub text: String,
    pub approval: Option<ApprovalRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
    AlwaysAllowed,
    Expired,
    Consumed,
}

impl ApprovalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::AlwaysAllowed => "always_allowed",
            Self::Expired => "expired",
            Self::Consumed => "consumed",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s {
            "approved" => Self::Approved,
            "denied" => Self::Denied,
            "always_allowed" => Self::AlwaysAllowed,
            "expired" => Self::Expired,
            "consumed" => Self::Consumed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approve,
    Deny,
    AlwaysAllow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalConsumeOutcome {
    Consumed,
    AlreadyConsumed,
    SessionMismatch {
        expected_session: String,
        live_session: String,
    },
    Expired {
        ttl_secs: i64,
    },
    ArgumentMismatch {
        expected_hash: String,
        live_hash: String,
    },
    ToolMismatch {
        expected_tool: String,
        live_tool: String,
    },
    NotApproved(ApprovalStatus),
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub id: String,
    pub session_id: String,
    pub call_id: String,
    pub tool_name: String,
    pub args_preview: String,
    #[serde(default)]
    pub args_hash: String,
    pub risk: RiskLevel,
    pub status: ApprovalStatus,
    pub resolved_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerRole {
    Owner,
    Trusted,
    ReadOnly,
}

impl PeerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Trusted => "trusted",
            Self::ReadOnly => "readonly",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s {
            "owner" => Self::Owner,
            "trusted" => Self::Trusted,
            _ => Self::ReadOnly,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayPeer {
    pub channel: String,
    pub peer_id: String,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub role: PeerRole,
    pub paired_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingCode {
    pub code: String,
    pub channel: String,
    pub role: PeerRole,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
}

/// Typed memory taxonomy (Claude Code + Hermes synthesis) with declarative temporal decay half-lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    User,
    Feedback,
    Project,
    Reference,
    #[default]
    Fact,
    Lesson,
    Case,
    SuppressionTombstone,
}

impl MemoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Feedback => "feedback",
            Self::Project => "project",
            Self::Reference => "reference",
            Self::Fact => "fact",
            Self::Lesson => "lesson",
            Self::Case => "case",
            Self::SuppressionTombstone => crate::MEMORY_KIND_SUPPRESSION_TOMBSTONE,
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "user" | "profile" | "preference" | "preferences" => Self::User,
            "feedback" | "rule" | "correction" => Self::Feedback,
            "project" | "architecture" | "decision" | "entity" | "entities" => Self::Project,
            "reference" | "pointer" | "link" => Self::Reference,
            "lesson" | "episode" | "bug" | "pattern" | "patterns" => Self::Lesson,
            "case" | "cases" | "troubleshooting" | "runbook" => Self::Case,
            "suppression_tombstone" | "tombstone" | "erasure" => Self::SuppressionTombstone,
            "event" | "events" | "milestone" => Self::Fact,
            _ => Self::Fact,
        }
    }

    /// Declarative Ebbinghaus decay half-life in days (user preferences, feedback & verified cases decay slowest).
    pub fn half_life_days(self) -> f64 {
        match self {
            Self::SuppressionTombstone => 3650.0,
            Self::User | Self::Feedback => 120.0,
            Self::Case => 90.0,
            Self::Reference => 60.0,
            Self::Lesson => 45.0,
            Self::Project | Self::Fact => 30.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct MemoryKindMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub half_life_days: u32,
}

/// Declarative single-source-of-truth memory taxonomy shared by Tools, Dream, CLI, API & WebUI.
pub const MEMORY_KINDS: &[MemoryKindMeta] = &[
    MemoryKindMeta {
        id: "project",
        label: "Project",
        description: "Architecture decisions, workspace invariants, and design constraints",
        half_life_days: 30,
    },
    MemoryKindMeta {
        id: "fact",
        label: "Fact",
        description: "Verified technical facts, environment quirks, and build/test notes",
        half_life_days: 30,
    },
    MemoryKindMeta {
        id: "user",
        label: "User",
        description: "Developer preferences, workflow habits, and communication style",
        half_life_days: 120,
    },
    MemoryKindMeta {
        id: "feedback",
        label: "Feedback",
        description: "Explicit corrections, banned patterns, and quality rules",
        half_life_days: 120,
    },
    MemoryKindMeta {
        id: "lesson",
        label: "Lesson",
        description: "Bug root causes, post-mortems, and debugging takeaways",
        half_life_days: 45,
    },
    MemoryKindMeta {
        id: "case",
        label: "Case",
        description: "Reusable troubleshooting episodes (Symptom -> Root Cause -> Verified Fix)",
        half_life_days: 90,
    },
    MemoryKindMeta {
        id: "reference",
        label: "Reference",
        description: "External links, endpoints, dashboards, and service pointers",
        half_life_days: 60,
    },
];

/// OpenViking-inspired 6-category typed memory taxonomy governing write-time dedup & merge semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCategory {
    Profile,
    Preference,
    #[default]
    Entity,
    Event,
    Case,
    Pattern,
}

impl MemoryCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Preference => "preference",
            Self::Entity => "entity",
            Self::Event => "event",
            Self::Case => "case",
            Self::Pattern => "pattern",
        }
    }

    pub fn from_kind_or_category(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "profile" | "identity" => Self::Profile,
            "preference" | "preferences" | "user" | "feedback" | "rule" | "correction" => {
                Self::Preference
            }
            "event" | "events" | "milestone" => Self::Event,
            "case" | "cases" | "troubleshooting" | "runbook" => Self::Case,
            "pattern" | "patterns" | "lesson" | "heuristic" => Self::Pattern,
            _ => Self::Entity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryMergeStrategy {
    SingletonReconcile,
    TopicSupersede,
    AttributeMerge,
    AppendImmutable,
    CaseMerge,
    PatternConsolidate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryDedupVerdict {
    #[default]
    Create,
    Merge,
    Skip,
    Supersede,
}

impl MemoryDedupVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Merge => "merge",
            Self::Skip => "skip",
            Self::Supersede => "supersede",
        }
    }
}

fn default_memory_belief() -> f64 {
    crate::MEMORY_DEFAULT_BELIEF
}

fn default_memory_uncertainty() -> f64 {
    crate::MEMORY_DEFAULT_UNCERTAINTY
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: String,
    pub scope: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_scope: Option<String>,
    pub title: String,
    pub content: String,
    pub salience: f64,
    #[serde(default)]
    pub access_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_accessed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub content_simhash: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_event_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_key: Option<String>,
    #[serde(default = "default_memory_belief")]
    pub belief: f64,
    #[serde(default = "default_memory_uncertainty")]
    pub uncertainty: f64,
    #[serde(default)]
    pub needs_reverification: bool,
    #[serde(default)]
    pub immutable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forget_after: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forgotten_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forget_reason: Option<String>,
    /// Epistemic source trust label persisted in SQLite `memory_entries.source_trust`
    /// (`human_spec`, `verified_test`, `verified_tool`, `internal_workspace`, `agent_inferred`, `unverified`).
    #[serde(default = "default_memory_source_trust")]
    pub source_trust: String,
}

fn default_memory_source_trust() -> String {
    "agent_inferred".to_string()
}

/// Cryptographic Proof-of-Execution Memory (`PoEM`) receipt binding verified tool/test passes
/// to tamper-evident HMAC-SHA256 digests so forged-reasoning claims cannot fabricate `VerifiedTest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub id: String,
    pub session_id: String,
    pub tool_name: String,
    pub command_summary: String,
    pub command_sha256: String,
    pub output_sha256: String,
    pub exit_code: i32,
    pub mac_hex: String,
    pub created_at: DateTime<Utc>,
}

/// Curated verified FAQ record (`QAnything`-inspired) served verbatim in microseconds with
/// strict numeric-token conflict protection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaqEntry {
    pub id: String,
    pub scope: String,
    pub question: String,
    #[serde(default)]
    pub variants: Vec<String>,
    pub answer: String,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub hit_count: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaqMatchHit {
    pub entry: FaqEntry,
    pub score: f64,
    pub direct_hit: bool,
}

/// Disjoint two-zone `Supermemory` context profile item (`Static` cached vs `Dynamic` rolling).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileItem {
    pub memory_id: String,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub score: f64,
    pub immutable: bool,
}

/// Strictly disjoint `Static` (durable KV-cached) vs `Dynamic` (48h decaying active focus) profile.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StaticDynamicProfile {
    pub scope: String,
    pub static_items: Vec<ProfileItem>,
    pub dynamic_items: Vec<ProfileItem>,
    pub rendered_static: String,
    pub rendered_dynamic: String,
}

/// Deterministic zero-LLM follow-up coreference rewrite result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryRewriteResult {
    pub original_query: String,
    pub rewritten_query: String,
    pub was_rewritten: bool,
    #[serde(default)]
    pub resolved_references: Vec<String>,
}

/// `MemR3` In-Domain Cousin-Entity Abstention assessment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbstentionAssessment {
    pub should_abstain: bool,
    pub entity_coverage: f64,
    #[serde(default)]
    pub missing_entities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Lean MCP tool-surface profile (`core` = 12 tools, `dev` = 24 tools, `full` = all tools).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolProfile {
    #[default]
    Core,
    Dev,
    Full,
}

impl McpToolProfile {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "core" | "lean" | "minimal" => Some(Self::Core),
            "dev" | "developer" => Some(Self::Dev),
            "full" | "all" => Some(Self::Full),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Dev => "dev",
            Self::Full => "full",
        }
    }

    pub fn includes_tool(self, tool_name: &str) -> bool {
        match self {
            Self::Full => true,
            Self::Core => crate::MCP_CORE_TOOLS.contains(&tool_name),
            Self::Dev => {
                crate::MCP_CORE_TOOLS.contains(&tool_name)
                    || crate::MCP_DEV_EXTRA_TOOLS.contains(&tool_name)
            }
        }
    }
}

/// Scored recall hit from Zenko's pure-Rust RRF hybrid memory search with live path staleness flags.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredMemoryHit {
    pub entry: MemoryEntry,
    pub score: f64,
    #[serde(default)]
    pub stale_paths: Vec<String>,
}

/// Outcome of `upsert_memory_dedup` indicating the category-governed dedup verdict.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryUpsertResult {
    pub entry: MemoryEntry,
    pub merged: bool,
    pub similarity: f64,
    #[serde(default)]
    pub verdict: MemoryDedupVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_id: Option<String>,
}

/// Summary of a zero-LLM Stage-0 memory hygiene sweep.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryHygieneReport {
    pub duplicates_merged: usize,
    pub entries_archived: usize,
    pub stale_flagged: usize,
}

/// Versioned snapshot stored under `~/.zenko/memories/.history/` for 1-click rollback.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDocSnapshot {
    pub id: String,
    pub doc_name: String,
    pub reason: String,
    pub bytes: u64,
    pub created_at: DateTime<Utc>,
}

/// Filter parameters for cross-session FTS5 `session_search`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionSearchFilter {
    pub query: String,
    #[serde(default)]
    pub since: Option<DateTime<Utc>>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub workspace_dir: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub exclude_session_id: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Cross-session FTS5 search hit grouped with session context and matched BM25 snippet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSearchHit {
    pub session_id: String,
    pub session_title: String,
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<String>,
    pub event_id: String,
    pub role: String,
    pub snippet: String,
    pub rank: f64,
    pub created_at: DateTime<Utc>,
}

/// Surrounding turn returned by Hermes-style `session_search(around_event_id)` lineage expansion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionContextTurn {
    pub event_id: String,
    pub role: String,
    pub kind: String,
    pub text: String,
    pub is_anchor: bool,
    pub created_at: DateTime<Utc>,
}

/// Window of ±N turns centered on a matched `session_search` event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionContextWindow {
    pub session_id: String,
    pub session_title: String,
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<String>,
    pub anchor_event_id: String,
    pub events: Vec<SessionContextTurn>,
}

/// Cached Stage-1 rollout digest per session (Codex `codex-rs` pattern).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRolloutSummary {
    pub session_id: String,
    pub scope: String,
    pub digest: String,
    pub session_updated_at: String,
    pub created_at: DateTime<Utc>,
}

/// Persisted audit record for every autonomous or triggered Dream consolidation run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamRunRecord {
    pub id: String,
    pub trigger: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub sessions_scanned: usize,
    pub memories_added: usize,
    pub memories_merged: usize,
    pub memories_archived: usize,
    pub docs_patched: usize,
    #[serde(default)]
    pub skills_proposed: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
}

/// Live Dream subsystem status for CLI, API, and WebUI Memory view.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DreamStatus {
    pub enabled: bool,
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark_ts: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_ts: Option<String>,
    pub pending_sessions: usize,
    pub recent_runs: Vec<DreamRunRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CronKind {
    Cron,
    Heartbeat,
    /// Hermes-inspired zero-LLM scheduled script running directly from `~/zenko_hub/scripts/`.
    Script,
    /// Executes a declarative multi-stage DAG workflow (`zenko://workflows/<slug>`) on schedule.
    Workflow,
}

impl CronKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cron => "cron",
            Self::Heartbeat => "heartbeat",
            Self::Script => "script",
            Self::Workflow => "workflow",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "heartbeat" => Self::Heartbeat,
            "script" | "no_agent" => Self::Script,
            "workflow" | "dag" => Self::Workflow,
            _ => Self::Cron,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronJob {
    pub id: String,
    pub name: String,
    pub cron_expr: String,
    pub kind: CronKind,
    pub prompt: String,
    /// Relative script filename/subpath inside `~/zenko_hub/scripts/` when `kind == CronKind::Script`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_path: Option<String>,
    /// Declarative workflow slug under `zenko://workflows/<slug>` when `kind == CronKind::Workflow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_slug: Option<String>,
    pub target_channel: String,
    pub target_chat_id: Option<String>,
    pub target_thread_id: Option<String>,
    pub enabled: bool,
    pub next_run_at: Option<DateTime<Utc>>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
}

/// Unified typed category for every asynchronous task managed by ZenkoTasks.
/// Each category stores its streaming logs cleanly under `~/.zenko/tasks/<kind>/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    #[default]
    Shell,
    Build,
    Dev,
    Debug,
    Script,
    Cron,
    Browser,
    Subagent,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct TaskKindMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub subdir: &'static str,
    pub description: &'static str,
}

pub const TASK_KINDS: &[TaskKindMeta] = &[
    TaskKindMeta {
        id: "shell",
        label: "Shell",
        subdir: "shell",
        description: "Ad-hoc shell commands and one-off CLI operations",
    },
    TaskKindMeta {
        id: "build",
        label: "Build",
        subdir: "build",
        description: "Compilations, bundlers, linters, and test suites",
    },
    TaskKindMeta {
        id: "dev",
        label: "Dev",
        subdir: "dev",
        description: "Long-running dev servers, hot reloaders, and file watchers",
    },
    TaskKindMeta {
        id: "debug",
        label: "Debug",
        subdir: "debug",
        description: "Debuggers, profilers, traces, and diagnostics",
    },
    TaskKindMeta {
        id: "script",
        label: "Script",
        subdir: "script",
        description: "Reusable scripts executed from ~/zenko_hub/scripts/",
    },
    TaskKindMeta {
        id: "cron",
        label: "Cron",
        subdir: "cron",
        description: "24/7 scheduled cron jobs and zero-token script runs",
    },
    TaskKindMeta {
        id: "browser",
        label: "Browser",
        subdir: "browser",
        description: "Headless & CDP browser automation sessions",
    },
    TaskKindMeta {
        id: "subagent",
        label: "Subagent",
        subdir: "subagent",
        description: "Asynchronous child agents and isolated worktree workers",
    },
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct HubCategoryMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub subdir: &'static str,
    pub description: &'static str,
}

pub const HUB_CATEGORIES: &[HubCategoryMeta] = &[
    HubCategoryMeta {
        id: "projects",
        label: "Projects",
        subdir: crate::constants::HUB_SUBDIR_PROJECTS,
        description: "Standalone apps & repositories scaffolded by Zenko",
    },
    HubCategoryMeta {
        id: "scripts",
        label: "Scripts",
        subdir: crate::constants::HUB_SUBDIR_SCRIPTS,
        description: "Reusable automation & zero-token No-Agent cron scripts",
    },
    HubCategoryMeta {
        id: "media",
        label: "Media",
        subdir: crate::constants::HUB_SUBDIR_MEDIA,
        description: "Generated images, videos, and audio assets",
    },
    HubCategoryMeta {
        id: "artifacts",
        label: "Artifacts",
        subdir: crate::constants::HUB_SUBDIR_ARTIFACTS,
        description: "Reports, exports, and spilled large command outputs",
    },
    HubCategoryMeta {
        id: "zcraft",
        label: "ZCraft",
        subdir: crate::constants::HUB_SUBDIR_ZCRAFT,
        description: "Generated PDFs, Word docs, Excel workbooks, PowerPoint decks & exports",
    },
    HubCategoryMeta {
        id: "zstudio",
        label: "ZStudio",
        subdir: crate::constants::HUB_SUBDIR_ZSTUDIO,
        description: "Generated SVGs, images, diagrams, motion graphics & videos",
    },
    HubCategoryMeta {
        id: "zdata",
        label: "ZData",
        subdir: crate::constants::HUB_SUBDIR_ZDATA,
        description: "Cleaned datasets, SQL query exports, redacted tables & data reports",
    },
];

/// Declarative token-prefix rules for deterministic, zero-regex `TaskKind` inference.
const TASK_KIND_PREFIX_RULES: &[(&[&str], TaskKind)] = &[
    (&["cargo", "build"], TaskKind::Build),
    (&["cargo", "check"], TaskKind::Build),
    (&["cargo", "test"], TaskKind::Build),
    (&["cargo", "clippy"], TaskKind::Build),
    (&["cargo", "watch"], TaskKind::Dev),
    (&["cargo", "run"], TaskKind::Dev),
    (&["npm", "run", "build"], TaskKind::Build),
    (&["npm", "run", "test"], TaskKind::Build),
    (&["npm", "test"], TaskKind::Build),
    (&["npm", "run", "dev"], TaskKind::Dev),
    (&["vite"], TaskKind::Dev),
    (&["next", "dev"], TaskKind::Dev),
    (&["next", "build"], TaskKind::Build),
    (&["pytest"], TaskKind::Build),
    (&["make"], TaskKind::Build),
    (&["cmake"], TaskKind::Build),
    (&["go", "build"], TaskKind::Build),
    (&["go", "test"], TaskKind::Build),
    (&["uvicorn"], TaskKind::Dev),
    (&["gdb"], TaskKind::Debug),
    (&["lldb"], TaskKind::Debug),
    (&["strace"], TaskKind::Debug),
    (&["perf"], TaskKind::Debug),
    (&["playwright"], TaskKind::Browser),
    (&["chromium"], TaskKind::Browser),
];

impl TaskKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Build => "build",
            Self::Dev => "dev",
            Self::Debug => "debug",
            Self::Script => "script",
            Self::Cron => "cron",
            Self::Browser => "browser",
            Self::Subagent => "subagent",
        }
    }

    pub fn subdir(self) -> &'static str {
        self.as_str()
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "build" | "compile" | "test" => Self::Build,
            "dev" | "server" | "watch" => Self::Dev,
            "debug" | "trace" | "profile" => Self::Debug,
            "script" | "scripts" => Self::Script,
            "cron" | "schedule" | "heartbeat" => Self::Cron,
            "browser" | "web" | "cdp" => Self::Browser,
            "subagent" | "agent" | "worker" => Self::Subagent,
            _ => Self::Shell,
        }
    }

    pub fn parse_filter(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        match trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
            true => None,
            false => Some(Self::from_str_loose(trimmed)),
        }
    }

    /// Deterministically infers `TaskKind` from leading command tokens without regex.
    pub fn infer_from_command(cmd: &str) -> Self {
        let lower = cmd.to_ascii_lowercase();
        let tokens: Vec<&str> = lower.split_whitespace().take(4).collect();
        if tokens.is_empty() {
            return Self::Shell;
        }
        let hub_script_prefix = format!("{}{}/", crate::constants::HUB_PATH_PREFIX, crate::constants::HUB_SUBDIR_SCRIPTS);
        let hub_script_segment = format!("/{}/", crate::constants::HUB_SUBDIR_SCRIPTS);
        if tokens
            .iter()
            .any(|t| t.contains(&hub_script_prefix) || (t.contains("zenko_hub") && t.contains(&hub_script_segment)))
        {
            return Self::Script;
        }
        for (prefix, kind) in TASK_KIND_PREFIX_RULES {
            if tokens.len() >= prefix.len()
                && tokens[..prefix.len()]
                    .iter()
                    .zip(*prefix)
                    .all(|(a, b)| *a == *b)
            {
                return *kind;
            }
        }
        Self::Shell
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubEntry {
    pub category: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_at: DateTime<Utc>,
}

/// Typed resource lock identity used by the 3-state parallel tool wave scheduler.
/// Prevents string-prefix drift across tools while guaranteeing collision-free keying.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum ResourceLockKey {
    File(String),
    Job(String),
    Agent(String),
    Task(String),
    Git,
    Mcp(String),
    Skill(String),
    Goal(String),
    Workflow(String),
    Browser,
    Desktop,
    ResearchVault,
}

/// Three-state declarative resource-lock concurrency algebra:
/// - `Shared`: read-only operations; run concurrently with adjacent `Shared` calls.
/// - `Keyed(key)`: scoped mutation (e.g. canonical file path or job ID); calls with distinct keys
///   run concurrently while calls sharing the same key serialize deterministically.
/// - `Global`: cross-cutting mutation / shell / HITL approval barrier; runs strictly sequentially.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ToolConcurrency {
    Shared,
    Keyed(ResourceLockKey),
    #[default]
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QueuedPromptStatus {
    #[default]
    Queued,
    Dispatched,
    Cancelled,
}

impl QueuedPromptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Dispatched => "dispatched",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dispatched" => Self::Dispatched,
            "cancelled" => Self::Cancelled,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedPrompt {
    pub id: String,
    pub session_id: String,
    pub text: String,
    pub status: QueuedPromptStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SendMode {
    Auto,
    Steer,
    #[default]
    Queue,
    Interrupt,
}

impl SendMode {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "steer" => Self::Steer,
            "interrupt" | "cancel" | "replace" => Self::Interrupt,
            _ => Self::Queue,
        }
    }
}

/// Pure deterministic runtime state snapshot driving `SendMode::Auto` routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionDispatchState {
    pub is_running: bool,
    pub active_jobs: usize,
    pub active_subagents: usize,
    pub is_monitoring_tool_active: bool,
}

/// Deterministic outcome of resolving how an incoming user message should be dispatched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoDispatchDecision {
    StartTurn,
    Steer,
    Queue,
}

/// Pure algebraic resolver (zero `if/else` chains):
/// - Idle session -> `StartTurn`
/// - Running + managing/monitoring background jobs or subagents -> `Steer`
/// - Running focused foreground work -> `Queue`
pub fn resolve_auto_send_mode(state: SessionDispatchState) -> AutoDispatchDecision {
    match (
        state.is_running,
        state.active_jobs > 0 || state.active_subagents > 0 || state.is_monitoring_tool_active,
    ) {
        (false, _) => AutoDispatchDecision::StartTurn,
        (true, true) => AutoDispatchDecision::Steer,
        (true, false) => AutoDispatchDecision::Queue,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalStreamKind {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundJobStatus {
    Running,
    Completed,
    Failed,
    Stopped,
    Interrupted,
}

impl BackgroundJobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "running" => Self::Running,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            _ => Self::Interrupted,
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Running)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundJobRecord {
    pub id: String,
    pub session_id: String,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub command: String,
    pub workspace_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub status: BackgroundJobStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub log_path: String,
    pub bytes_written: u64,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobReadChunk {
    pub job: BackgroundJobRecord,
    pub offset: u64,
    pub next_offset: u64,
    pub total_bytes: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonTelemetry {
    pub pid: u32,
    pub uptime_secs: u64,
    pub rss_bytes: u64,
    pub db_size_bytes: u64,
    pub active_sessions: usize,
    #[serde(default)]
    pub active_jobs: usize,
    pub pending_approvals: usize,
    pub daily_cost_usd: f64,
    pub total_cost_usd: f64,
    pub cache_hit_pct: f64,
    pub telegram_connected: bool,
    pub telegram_bot_username: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DailyActivityPoint {
    pub date: String,
    pub events: u64,
    pub turns: u64,
    pub tool_calls: u64,
    pub tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolUsageStat {
    pub name: String,
    pub calls: u64,
    pub errors: u64,
    pub avg_duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelUsageStat {
    pub provider: String,
    pub model: String,
    pub calls: u64,
    pub tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StorageSlice {
    pub id: String,
    pub label: String,
    pub path: String,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DashboardCounts {
    pub sessions: u64,
    pub messages: u64,
    pub tool_calls: u64,
    pub memories: u64,
    pub skills_enabled: u64,
    pub skills_total: u64,
    pub cron_jobs: u64,
    pub goal_loops: u64,
    pub background_jobs: u64,
    pub subagents: u64,
    pub checkpoints: u64,
    pub mcp_servers: u64,
    pub paired_peers: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardAnalytics {
    pub telemetry: DaemonTelemetry,
    pub vault: crate::vault::VaultStats,
    pub counts: DashboardCounts,
    pub total_storage_bytes: u64,
    pub storage: Vec<StorageSlice>,
    pub daily_activity: Vec<DailyActivityPoint>,
    pub top_tools: Vec<ToolUsageStat>,
    pub top_models: Vec<ModelUsageStat>,
    pub channels: std::collections::BTreeMap<String, u64>,
    pub streak_days: u32,
    pub active_days: u32,
    pub total_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: String,
    #[serde(default = "default_log_category")]
    pub category: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
}

fn default_log_category() -> String {
    "system".to_string()
}

impl LogEntry {
    pub fn with_session(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    pub fn with_turn(mut self, turn_id: impl Into<String>) -> Self {
        self.turn_id = Some(turn_id.into());
        self
    }

    pub fn with_call(mut self, call_id: impl Into<String>) -> Self {
        self.call_id = Some(call_id.into());
        self
    }

    pub fn with_payload(mut self, payload: serde_json::Value) -> Self {
        self.payload = Some(payload);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LogFilter {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

impl LogFilter {
    /// Deterministic predicate matching a live `LogEntry` against this filter.
    pub fn matches(&self, entry: &LogEntry) -> bool {
        let cat_ok = self
            .category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .is_none_or(|c| entry.category.eq_ignore_ascii_case(c));

        let chan_ok = self
            .channel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .is_none_or(|c| entry.target.eq_ignore_ascii_case(c));

        let level_ok = self
            .level
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .is_none_or(|lvl| entry.level.eq_ignore_ascii_case(lvl));

        let sess_ok = self
            .session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none_or(|sid| entry.session_id.as_deref() == Some(sid));

        let search_ok = self
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none_or(|needle| {
                let n = needle.to_ascii_lowercase();
                entry.message.to_ascii_lowercase().contains(&n)
                    || entry.target.to_ascii_lowercase().contains(&n)
                    || entry
                        .payload
                        .as_ref()
                        .is_some_and(|p| p.to_string().to_ascii_lowercase().contains(&n))
            });

        cat_ok && chan_ok && level_ok && sess_ok && search_ok
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTier {
    Instant,
    #[default]
    Standard,
    Orchestrated,
}

impl ExecutionTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Standard => "standard",
            Self::Orchestrated => "orchestrated",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "instant" | "fast" => Self::Instant,
            "orchestrated" | "deep" | "plan" => Self::Orchestrated,
            _ => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModelRoutingRole {
    Fast,
    #[default]
    Lead,
    Plan,
    Advisor,
}

pub const MODEL_ROUTING_ROLES: &[&str] = &["fast", "lead", "plan", "advisor"];

impl ModelRoutingRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Lead => "lead",
            Self::Plan => "plan",
            Self::Advisor => "advisor",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fast" | "quick" => Some(Self::Fast),
            "lead" | "default" | "standard" => Some(Self::Lead),
            "plan" | "architect" => Some(Self::Plan),
            "advisor" | "deep" | "critic" => Some(Self::Advisor),
            _ => None,
        }
    }
}

/// LLM-sovereign execution posture declared dynamically via `orchestrate_control` (zero `/commands`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TurnPosture {
    Direct,
    Research,
    Brainstorm,
    Plan,
    #[default]
    Implement,
    Verify,
    Review,
}

pub const TURN_POSTURES: &[&str] = &[
    "direct",
    "research",
    "brainstorm",
    "plan",
    "implement",
    "verify",
    "review",
];

impl TurnPosture {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Research => "research",
            Self::Brainstorm => "brainstorm",
            Self::Plan => "plan",
            Self::Implement => "implement",
            Self::Verify => "verify",
            Self::Review => "review",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "direct" => Some(Self::Direct),
            "research" | "explore" | "investigate" => Some(Self::Research),
            "brainstorm" | "ideate" | "design" => Some(Self::Brainstorm),
            "plan" => Some(Self::Plan),
            "implement" | "execute" | "build" => Some(Self::Implement),
            "verify" | "test" => Some(Self::Verify),
            "review" | "critique" | "audit" => Some(Self::Review),
            _ => None,
        }
    }
}

/// Live orchestration directive emitted by the LLM via `orchestrate_control`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OrchestrateControlRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posture: Option<TurnPosture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cognitive_tier: Option<ModelRoutingRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concise_mode: Option<ConciseMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimalism_mode: Option<CodeMinimalismMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zmode: Option<ZMode>,
    #[serde(default)]
    pub refresh_recon: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recon_query: Option<String>,
    #[serde(default)]
    pub compact_context: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_focus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

/// Structured acknowledgement returned by `orchestrate_control` to the LLM.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OrchestrateControlReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posture: Option<TurnPosture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cognitive_tier: Option<ModelRoutingRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concise_mode: Option<ConciseMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimalism_mode: Option<CodeMinimalismMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zmode: Option<ZMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recon_summary: Option<String>,
    #[serde(default)]
    pub compact_scheduled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(default)]
    pub model_locked_by_override: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OrchestratorPhase {
    #[default]
    Recon,
    Plan,
    Execute,
    Verify,
    Done,
}

impl OrchestratorPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recon => "recon",
            Self::Plan => "plan",
            Self::Execute => "execute",
            Self::Verify => "verify",
            Self::Done => "done",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IntentKind {
    Direct,
    Research,
    Advisory,
    #[default]
    Implement,
}

impl IntentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Research => "research",
            Self::Advisory => "advisory",
            Self::Implement => "implement",
        }
    }

    /// Returns true when the user explicitly asked for read-only analysis, investigation,
    /// or architectural comparison rather than workspace mutations.
    pub fn is_read_only(self) -> bool {
        matches!(self, Self::Research | Self::Advisory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DeliberationDepth {
    #[default]
    Standard,
    Deliberate,
}

impl DeliberationDepth {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Deliberate => "deliberate",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriageReport {
    pub tier: ExecutionTier,
    #[serde(default)]
    pub intent: IntentKind,
    #[serde(default)]
    pub deliberation: DeliberationDepth,
    pub complexity_score: i32,
    pub ambiguity_score: i32,
    #[serde(default)]
    pub risk_score: i32,
    pub matched_signals: Vec<String>,
    pub recommended_model_role: ModelRoutingRole,
    #[serde(default)]
    pub recommended_effort: ReasoningEffort,
    pub needs_recon: bool,
    pub needs_brainstorm: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReconSummary {
    pub workspace_entries: Vec<String>,
    pub repo_markers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_brief: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okf_summary: Option<String>,
    #[serde(default)]
    pub okf_hits: Vec<String>,
    pub memory_hits: Vec<String>,
    #[serde(default)]
    pub session_hits: Vec<String>,
    #[serde(default)]
    pub brain_hits: Vec<String>,
    #[serde(default)]
    pub context_hits: Vec<String>,
    #[serde(default)]
    pub context_trajectory: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_manifest: Option<String>,
    pub active_tasks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub git_dirty_files: Vec<String>,
    #[serde(default)]
    pub mentioned_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_plan_summary: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainstormOption {
    pub id: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub pros: Vec<String>,
    #[serde(default)]
    pub cons: Vec<String>,
    #[serde(default = "default_medium_tag")]
    pub blast_radius: String,
    #[serde(default = "default_high_tag")]
    pub reversibility: String,
    #[serde(default = "default_option_score")]
    pub safety_score: u8,
    #[serde(default = "default_option_score")]
    pub testability_score: u8,
    #[serde(default)]
    pub touched_files: Vec<String>,
    #[serde(default)]
    pub rollback_steps: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub recommended: bool,
}

fn default_medium_tag() -> String {
    "medium".to_string()
}

fn default_high_tag() -> String {
    "high".to_string()
}

fn default_option_score() -> u8 {
    crate::constants::ORCH_DEFAULT_OPTION_SCORE
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlanStepStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
    Blocked,
}

impl PlanStepStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Blocked => "blocked",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "in_progress" | "active" | "running" => Self::InProgress,
            "completed" | "done" | "finished" => Self::Completed,
            "blocked" | "stuck" => Self::Blocked,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub status: PlanStepStatus,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub id: String,
    pub goal: String,
    #[serde(default)]
    pub steps: Vec<PlanStep>,
    #[serde(default)]
    pub rubric_warnings: Vec<String>,
    pub updated_at: DateTime<Utc>,
}

/// Lifecycle stage for iterative, multi-round LLM-sovereign brainstorming (`exploring` -> `refined` -> `committed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrainstormStage {
    Exploring,
    Refined,
    #[default]
    Committed,
}

pub const BRAINSTORM_STAGES: &[&str] = &["exploring", "refined", "committed"];

impl BrainstormStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exploring => "exploring",
            Self::Refined => "refined",
            Self::Committed => "committed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "exploring" | "draft" | "open" => Some(Self::Exploring),
            "refined" | "converging" | "revised" => Some(Self::Refined),
            "committed" | "final" | "decided" => Some(Self::Committed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainstormSpec {
    pub id: String,
    #[serde(default)]
    pub stage: BrainstormStage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_spec_id: Option<String>,
    pub problem: String,
    #[serde(default)]
    pub invariants: Vec<String>,
    #[serde(default)]
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub blind_spots: Vec<String>,
    #[serde(default)]
    pub decision_criteria: Vec<String>,
    #[serde(default)]
    pub options: Vec<BrainstormOption>,
    #[serde(default)]
    pub selected_option_id: String,
    #[serde(default)]
    pub selection_rationale: String,
    #[serde(default)]
    pub critique: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub pre_mortem: Vec<String>,
    #[serde(default)]
    pub verification_plan: Vec<String>,
    #[serde(default)]
    pub rubric_warnings: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AskUserKind {
    #[default]
    OptionList,
    QuestionFlow,
    Recommendation,
    DataInput,
    Feedback,
}

impl AskUserKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OptionList => "option_list",
            Self::QuestionFlow => "question_flow",
            Self::Recommendation => "recommendation",
            Self::DataInput => "data_input",
            Self::Feedback => "feedback",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "option_list" | "options" | "pick_one" | "pick_many" | "choice" => {
                Some(Self::OptionList)
            }
            "question_flow" | "flow" | "wizard" | "multi_step" => Some(Self::QuestionFlow),
            "recommendation" | "recommend" | "recommendation_card" | "proposal" => {
                Some(Self::Recommendation)
            }
            "data_input" | "input" | "form" | "ask_text" | "text" => Some(Self::DataInput),
            "feedback" | "feedback_dialog" | "review" | "confirm" => Some(Self::Feedback),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AskUserSelectionMode {
    #[default]
    Single,
    Multi,
}

impl AskUserSelectionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Multi => "multi",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "single" | "one" | "radio" => Some(Self::Single),
            "multi" | "multiple" | "many" | "checkbox" => Some(Self::Multi),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserField {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub multiline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserStep {
    pub id: String,
    #[serde(alias = "title")]
    pub question: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub selection_mode: AskUserSelectionMode,
    #[serde(default)]
    pub options: Vec<ClarificationOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_selections: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_selections: Option<usize>,
    #[serde(default)]
    pub allow_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserRecommendation {
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default, alias = "badge")]
    pub confidence: String,
    #[serde(default)]
    pub pros: Vec<String>,
    #[serde(default)]
    pub cons: Vec<String>,
    #[serde(default)]
    pub accept_label: String,
    #[serde(default, alias = "reject_label")]
    pub alternatives_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserRequestSpec {
    #[serde(default)]
    pub kind: AskUserKind,
    #[serde(default)]
    pub title: String,
    pub question: String,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub selection_mode: AskUserSelectionMode,
    #[serde(default)]
    pub options: Vec<ClarificationOption>,
    #[serde(default)]
    pub steps: Vec<AskUserStep>,
    #[serde(default)]
    pub fields: Vec<AskUserField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<AskUserRecommendation>,
    #[serde(default)]
    pub allow_custom: bool,
    #[serde(default = "default_true_bool")]
    pub allow_auto_default: bool,
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AskUserResolution {
    #[serde(default)]
    pub selected_option_id: String,
    #[serde(default)]
    pub selected_option_ids: Vec<String>,
    #[serde(default)]
    pub step_answers: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub field_values: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarificationOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClarificationStatus {
    #[default]
    Pending,
    Answered,
    AutoResolved,
    Cancelled,
}

impl ClarificationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Answered => "answered",
            Self::AutoResolved => "auto_resolved",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarificationRecord {
    pub id: String,
    pub session_id: String,
    #[serde(default)]
    pub kind: AskUserKind,
    #[serde(default)]
    pub title: String,
    pub question: String,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub selection_mode: AskUserSelectionMode,
    #[serde(default)]
    pub options: Vec<ClarificationOption>,
    #[serde(default)]
    pub steps: Vec<AskUserStep>,
    #[serde(default)]
    pub fields: Vec<AskUserField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<AskUserRecommendation>,
    #[serde(default)]
    pub allow_custom: bool,
    #[serde(default = "default_true_bool")]
    pub allow_auto_default: bool,
    pub recommended_option_id: String,
    pub status: ClarificationStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_option_id: Option<String>,
    #[serde(default)]
    pub selected_option_ids: Vec<String>,
    #[serde(default)]
    pub step_answers: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub field_values: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarificationAnswer {
    pub selected_option_id: String,
    #[serde(default)]
    pub selected_option_ids: Vec<String>,
    #[serde(default)]
    pub step_answers: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub field_values: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
    pub resolved_by: String,
    pub auto_resolved: bool,
    #[serde(default)]
    pub needs_user_input: bool,
}

// ─── Phase 5: Async Subagents, Git Worktree Isolation & Inter-Agent Mailbox ────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubagentWorkspaceMode {
    #[default]
    Inherit,
    Worktree,
}

impl SubagentWorkspaceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inherit => "inherit",
            Self::Worktree => "worktree",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "worktree" | "isolated" | "git_worktree" => Self::Worktree,
            _ => Self::Inherit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    #[default]
    Running,
    Completed,
    Failed,
    Killed,
    /// Marked on daemon startup when a prior process exited ungracefully mid-subagent.
    Interrupted,
}

impl SubagentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Killed => "killed",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "completed" | "done" => Self::Completed,
            "failed" | "error" => Self::Failed,
            "killed" | "cancelled" | "stopped" => Self::Killed,
            "interrupted" => Self::Interrupted,
            _ => Self::Running,
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Running)
    }
}

/// Typed live delivery disposition returned by `send_message` (zero raw magic strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentDeliveryAction {
    Steered,
    Interrupted,
    Resumed,
    Queued,
}

impl AgentDeliveryAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Steered => "steered",
            Self::Interrupted => "interrupted",
            Self::Resumed => "resumed",
            Self::Queued => "queued",
        }
    }
}

/// Typed action enum for the `agent_worktree` tool (single declarative source of truth).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeAction {
    Diff,
    Merge,
    Discard,
    Prune,
}

pub const WORKTREE_ACTIONS: &[&str] = &["diff", "merge", "discard", "prune"];

impl WorktreeAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "diff" => Some(Self::Diff),
            "merge" => Some(Self::Merge),
            "discard" => Some(Self::Discard),
            "prune" => Some(Self::Prune),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSpawnRequest {
    pub parent_session_id: String,
    pub role: String,
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default)]
    pub run_in_background: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_mode: Option<SubagentWorkspaceMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    /// Optional bounded fork of the parent session's active branch (gated by `subagents.allow_fork_context`).
    #[serde(default)]
    pub fork_context: bool,
    /// When using `worktree` isolation, capture uncommitted parent edits via non-invasive `git stash create`.
    #[serde(default)]
    pub include_uncommitted: bool,
    /// Optional per-subagent wall-clock timeout ceiling in seconds (clamped to `[subagents].max_duration_secs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_duration_secs: Option<u64>,
    /// Optional per-subagent USD spend ceiling (clamped to `[subagents].max_cost_usd`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    /// Optional LLM-authored specialist instructions/persona (used with `role: "custom"` or to specialize any role).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_directive: Option<String>,
    /// Optional declarative cognitive tier (`fast` | `lead` | `plan` | `advisor`) routed dynamically to configured slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cognitive_tier: Option<ModelRoutingRole>,
    /// Optional explicit read-only clamp (strictly enforced alongside parent's monotonic permission ceiling).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// Optional narrowed allowlist of tool names for surgical subagent focus (intersected with role policy).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_subset: Vec<String>,
    /// Optional monotonic argument-level path & domain resource scope intersected with parent scope.
    #[serde(default, skip_serializing_if = "crate::ResourceScope::is_unrestricted")]
    pub resource_scope: crate::ResourceScope,
}

/// Persisted per-tool Beta-Bernoulli health snapshot stored in SQLite across daemon restarts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolHealthRecord {
    pub tool_name: String,
    pub alpha: f64,
    pub beta: f64,
    pub consecutive_failures: u32,
    pub total_calls: u64,
    pub updated_at: DateTime<Utc>,
}

/// Persisted verified OOV-IDF org-jargon alias row stored in SQLite across daemon restarts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolJargonAliasRecord {
    pub stem: String,
    pub tool_name: String,
    pub pos: u32,
    pub neg: u32,
    pub updated_at: DateTime<Utc>,
}

/// Persisted directed tool co-invocation transition edge (`from_tool -> to_tool`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolTransitionRecord {
    pub from_tool: String,
    pub to_tool: String,
    pub count: u64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentRecord {
    pub id: String,
    pub parent_session_id: String,
    pub role: String,
    pub depth: u8,
    pub goal: String,
    pub status: SubagentStatus,
    pub workspace_mode: SubagentWorkspaceMode,
    pub workspace_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_base_commit: Option<String>,
    #[serde(default)]
    pub worktree_dirty_baseline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_output: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    #[serde(default)]
    pub changed_files: Vec<String>,
    pub tokens_used: u64,
    pub cost_usd: f64,
    /// Hierarchical subtree totals (self + all recursive descendants).
    #[serde(default)]
    pub tree_tokens: u64,
    #[serde(default)]
    pub tree_cost_usd: f64,
    #[serde(default)]
    pub descendant_count: usize,
    #[serde(default)]
    pub resume_count: u32,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
}

fn default_agent_resume_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AgentMessageOptions {
    /// When true (default), messaging a completed/failed/killed child resumes its exact session & worktree.
    #[serde(default = "default_agent_resume_true")]
    pub resume: bool,
    /// When true and the target subagent is actively running, interrupts its current step and restarts with the new guidance.
    #[serde(default)]
    pub interrupt: bool,
}

impl Default for AgentMessageOptions {
    fn default() -> Self {
        Self {
            resume: true,
            interrupt: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMailMessage {
    pub id: String,
    pub from_session_id: String,
    pub to_session_id: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Live runtime delivery disposition (`steered` | `interrupted` | `resumed` | `queued`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_action: Option<AgentDeliveryAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorktreeDiffReport {
    pub agent_id: String,
    pub branch: String,
    pub worktree_path: String,
    pub repo_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    #[serde(default)]
    pub dirty_baseline: bool,
    pub has_changes: bool,
    pub changed_files: Vec<String>,
    pub diff_stat: String,
    pub patch_preview: String,
    #[serde(default)]
    pub merged: bool,
    #[serde(default)]
    pub cleaned_up: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorktreePruneReport {
    pub removed_dirs: Vec<String>,
    pub removed_count: usize,
}

// ─── Phase 6: Durable SQLite Task DAG, Read-Only Plan Mode & Workspace Checkpoints ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SessionTaskStatus {
    #[default]
    Pending,
    InProgress,
    Blocked,
    Done,
    Failed,
}

impl SessionTaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "in_progress" | "active" | "running" | "started" => Self::InProgress,
            "blocked" => Self::Blocked,
            "done" | "completed" | "complete" => Self::Done,
            "failed" | "error" => Self::Failed,
            _ => Self::Pending,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }

    pub fn to_plan_status(self) -> PlanStepStatus {
        match self {
            Self::Pending => PlanStepStatus::Pending,
            Self::InProgress => PlanStepStatus::InProgress,
            Self::Done => PlanStepStatus::Completed,
            Self::Blocked | Self::Failed => PlanStepStatus::Blocked,
        }
    }

    pub fn from_plan_status(s: PlanStepStatus) -> Self {
        match s {
            PlanStepStatus::Pending => Self::Pending,
            PlanStepStatus::InProgress => Self::InProgress,
            PlanStepStatus::Completed => Self::Done,
            PlanStepStatus::Blocked => Self::Blocked,
        }
    }
}

pub const SESSION_TASK_STATUSES: &[&str] = &[
    "pending",
    "in_progress",
    "blocked",
    "done",
    "failed",
];

pub fn new_session_task_id() -> String {
    format!("{}{}", crate::constants::SESSION_TASK_ID_PREFIX, new_random_suffix(8))
}

/// Declarative action set for the `session_task` tool (zero magic strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionTaskAction {
    Create,
    Update,
    Batch,
    Claim,
    List,
    Ready,
    Delete,
    Clear,
}

pub const SESSION_TASK_ACTIONS: &[&str] = &[
    "create",
    "update",
    "batch",
    "claim",
    "list",
    "ready",
    "delete",
    "clear",
];

impl SessionTaskAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "create" | "add" => Some(Self::Create),
            "update" | "edit" | "set" => Some(Self::Update),
            "batch" | "sync" | "bulk" | "upsert" => Some(Self::Batch),
            "claim" | "take" => Some(Self::Claim),
            "list" | "all" => Some(Self::List),
            "ready" | "next" => Some(Self::Ready),
            "delete" | "remove" => Some(Self::Delete),
            "clear" | "reset" => Some(Self::Clear),
            _ => None,
        }
    }
}

/// Durable SQLite-backed Task DAG node surviving compaction, restarts, and parallel subagent claims.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTask {
    pub id: String,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_event_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_label: Option<String>,
    #[serde(default)]
    pub status: SessionTaskStatus,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_cmd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_evidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub priority: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Partial update patch for `session_task(action="update")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionTaskPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub active_label: Option<Option<String>>,
    pub status: Option<SessionTaskStatus>,
    pub depends_on: Option<Vec<String>>,
    pub add_depends_on: Vec<String>,
    pub owner_agent: Option<Option<String>>,
    pub verification_cmd: Option<Option<String>>,
    pub verification_evidence: Option<Option<String>>,
    pub notes: Option<Option<String>>,
    pub priority: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointBackend {
    #[default]
    ShadowGit,
    ContentBlobs,
}

impl CheckpointBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ShadowGit => "shadow_git",
            Self::ContentBlobs => "content_blobs",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "content_blobs" | "blobs" => Self::ContentBlobs,
            _ => Self::ShadowGit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RewindMode {
    #[default]
    CodeAndConversation,
    CodeOnly,
    ConversationOnly,
}

pub const REWIND_MODES: &[&str] = &["code_and_conversation", "code_only", "conversation_only"];

impl RewindMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CodeAndConversation => "code_and_conversation",
            Self::CodeOnly => "code_only",
            Self::ConversationOnly => "conversation_only",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "code" | "code_only" | "files" => Self::CodeOnly,
            "conversation" | "conversation_only" | "chat" => Self::ConversationOnly,
            _ => Self::CodeAndConversation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceCheckpoint {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    pub workspace_dir: String,
    pub backend: CheckpointBackend,
    pub pre_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_ref: Option<String>,
    pub trigger_tool: String,
    pub label: String,
    #[serde(default)]
    pub changed_files: Vec<String>,
    #[serde(default)]
    pub is_safety_backup: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckpointDiffReport {
    pub checkpoint_id: String,
    pub session_id: String,
    pub workspace_dir: String,
    pub changed_files: Vec<String>,
    pub manual_edit_conflicts: Vec<String>,
    pub diff_stat: String,
    pub patch_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewindRequest {
    pub checkpoint_id: String,
    #[serde(default)]
    pub mode: RewindMode,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub overwrite_manual_edits: bool,
    #[serde(default)]
    pub summarize_abandoned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewindReport {
    pub checkpoint_id: String,
    pub session_id: String,
    pub mode: RewindMode,
    #[serde(default)]
    pub restored_files: Vec<String>,
    #[serde(default)]
    pub deleted_files: Vec<String>,
    #[serde(default)]
    pub preserved_manual_edits: Vec<String>,
    #[serde(default)]
    pub skipped_symlinks: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_checkpoint_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_head_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewind_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckpointPruneReport {
    pub removed_checkpoints: usize,
    pub reclaimed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AgentEvent {
    SessionUpdated {
        session_id: String,
        status: SessionStatus,
        title: Option<String>,
    },
    UserMessageAccepted {
        session_id: String,
        event_id: String,
        text: String,
    },
    ThinkingDelta {
        session_id: String,
        turn_id: String,
        text: String,
    },
    TextDelta {
        session_id: String,
        turn_id: String,
        text: String,
    },
    ToolCallStarted {
        session_id: String,
        call_id: String,
        tool_name: String,
        args_preview: String,
        risk: RiskLevel,
    },
    ToolApprovalRequested {
        approval: ApprovalRecord,
    },
    ToolApprovalResolved {
        approval_id: String,
        session_id: String,
        decision: ApprovalDecision,
        resolved_by: String,
    },
    ToolCallFinished {
        session_id: String,
        call_id: String,
        tool_name: String,
        is_error: bool,
        duration_ms: u64,
        diff: Option<String>,
        output_preview: String,
    },
    TurnCompleted {
        session_id: String,
        turn_id: String,
        event_id: String,
        usage: UsageStats,
    },
    TurnError {
        session_id: String,
        message: String,
    },
    GatewayPaired {
        peer: GatewayPeer,
    },
    JobUpdated {
        job: BackgroundJobRecord,
    },
    JobOutputDelta {
        job_id: String,
        session_id: String,
        stream: TerminalStreamKind,
        chunk: String,
        bytes_written: u64,
    },
    SteeringAccepted {
        session_id: String,
        preview: String,
    },
    QueueUpdated {
        session_id: String,
        queued_count: usize,
    },
    OrchestratorUpdated {
        session_id: String,
        stage: String,
        tier: ExecutionTier,
        detail: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
    BrainstormRecorded {
        session_id: String,
        spec: BrainstormSpec,
    },
    PlanUpdated {
        session_id: String,
        plan: ExecutionPlan,
    },
    ClarificationRequested {
        clarification: ClarificationRecord,
    },
    ClarificationResolved {
        clarification_id: String,
        session_id: String,
        selected_option_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custom_answer: Option<String>,
        resolved_by: String,
    },
    SubagentSpawned {
        agent: SubagentRecord,
    },
    SubagentCompleted {
        agent: SubagentRecord,
    },
    SubagentMessage {
        message: AgentMailMessage,
    },
    SessionTasksUpdated {
        session_id: String,
        tasks: Vec<SessionTask>,
    },
    CheckpointCreated {
        checkpoint: WorkspaceCheckpoint,
    },
    SessionRewound {
        report: RewindReport,
    },
    PlanApproved {
        session_id: String,
        new_mode: PermissionMode,
        task_count: usize,
    },
    McpServersUpdated {
        servers: Vec<McpServerStatus>,
    },
    SkillUpdated {
        slug: String,
        action: String,
        status: String,
    },
    WorkflowUpdated {
        slug: String,
        action: String,
        status: String,
    },
    GoalLoopUpdated {
        goal: GoalLoopRecord,
    },
    Telemetry(DaemonTelemetry),
    Log(LogEntry),
}

// ─── Phase 7: Deep Engineering Tools (`glob_find`, `git_tool`, `lsp_tool`), `web_search` & MCP Client ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlobSort {
    #[default]
    Mtime,
    Path,
}

impl GlobSort {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "path" | "name" | "alpha" => Self::Path,
            _ => Self::Mtime,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlobFileType {
    #[default]
    File,
    Dir,
    Any,
}

impl GlobFileType {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dir" | "directory" | "dirs" => Self::Dir,
            "any" | "all" => Self::Any,
            _ => Self::File,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitAction {
    Status,
    Diff,
    Log,
    Blame,
    Show,
    Tag,
    Branch,
    Stage,
    Unstage,
    Commit,
}

pub const GIT_ACTIONS: &[&str] = &[
    "status", "diff", "log", "blame", "show", "tag", "branch", "stage", "unstage", "commit",
];

impl GitAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "diff" => Some(Self::Diff),
            "log" => Some(Self::Log),
            "blame" => Some(Self::Blame),
            "show" => Some(Self::Show),
            "tag" | "tags" => Some(Self::Tag),
            "branch" | "branches" => Some(Self::Branch),
            "stage" | "add" => Some(Self::Stage),
            "unstage" | "reset_staged" => Some(Self::Unstage),
            "commit" => Some(Self::Commit),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Diff => "diff",
            Self::Log => "log",
            Self::Blame => "blame",
            Self::Show => "show",
            Self::Tag => "tag",
            Self::Branch => "branch",
            Self::Stage => "stage",
            Self::Unstage => "unstage",
            Self::Commit => "commit",
        }
    }
}

/// Extracts the normalized `git_tool` action argument from canonical `action` or common LLM
/// aliases (`command`, `op`) using the centralized `GIT_TOOL_ACTION_KEYS` table.
pub fn extract_git_action_arg(args: &serde_json::Value) -> Option<&str> {
    crate::constants::GIT_TOOL_ACTION_KEYS
        .iter()
        .find_map(|key| {
            args.get(*key)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
}

/// Evaluates whether a `git_tool` invocation mutates git state (shared across Policy, Plan Mode,
/// Checkpoint capture, and ToolConcurrency — zero duplicated `if/else` checks).
pub fn is_git_tool_args_mutating(args: &serde_json::Value) -> bool {
    let action = extract_git_action_arg(args).and_then(GitAction::parse);
    match action {
        Some(GitAction::Stage | GitAction::Unstage | GitAction::Commit) => true,
        Some(GitAction::Branch) => {
            let sub = args
                .get("branch_action")
                .or_else(|| args.get("mode"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("list")
                .trim()
                .to_ascii_lowercase();
            let has_name = args
                .get("name")
                .and_then(serde_json::Value::as_str)
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            matches!(sub.as_str(), "create" | "checkout" | "switch" | "delete") || has_name && sub != "list"
        }
        Some(
            GitAction::Status
            | GitAction::Diff
            | GitAction::Log
            | GitAction::Blame
            | GitAction::Show
            | GitAction::Tag,
        ) => false,
        None => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LspAction {
    Status,
    Diagnostics,
    Definition,
    TypeDefinition,
    Implementation,
    References,
    Hover,
    DocumentSymbols,
    WorkspaceSymbols,
    IncomingCalls,
    OutgoingCalls,
    Rename,
}

pub const LSP_ACTIONS: &[&str] = &[
    "status",
    "diagnostics",
    "definition",
    "type_definition",
    "implementation",
    "references",
    "hover",
    "document_symbols",
    "workspace_symbols",
    "incoming_calls",
    "outgoing_calls",
    "rename",
];

impl LspAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "diagnostics" | "diag" | "errors" => Some(Self::Diagnostics),
            "definition" | "goto_definition" | "gotodefinition" => Some(Self::Definition),
            "type_definition" | "typedefinition" | "goto_type_definition" => {
                Some(Self::TypeDefinition)
            }
            "implementation" | "implementations" | "goto_implementation" => {
                Some(Self::Implementation)
            }
            "references" | "find_references" | "findreferences" => Some(Self::References),
            "hover" | "type" => Some(Self::Hover),
            "document_symbols" | "documentsymbol" | "symbols" | "outline" => {
                Some(Self::DocumentSymbols)
            }
            "workspace_symbols" | "workspacesymbol" => Some(Self::WorkspaceSymbols),
            "incoming_calls" | "incomingcalls" => Some(Self::IncomingCalls),
            "outgoing_calls" | "outgoingcalls" => Some(Self::OutgoingCalls),
            "rename" | "rename_symbol" | "renamesymbol" => Some(Self::Rename),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Diagnostics => "diagnostics",
            Self::Definition => "definition",
            Self::TypeDefinition => "type_definition",
            Self::Implementation => "implementation",
            Self::References => "references",
            Self::Hover => "hover",
            Self::DocumentSymbols => "document_symbols",
            Self::WorkspaceSymbols => "workspace_symbols",
            Self::IncomingCalls => "incoming_calls",
            Self::OutgoingCalls => "outgoing_calls",
            Self::Rename => "rename",
        }
    }
}

/// Evaluates whether an `lsp_tool` invocation mutates workspace files (shared across ExecPolicy,
/// Plan Mode, Checkpoint capture, ExecutionGuard, and ToolConcurrency — zero duplicated checks).
pub fn is_lsp_tool_args_mutating(args: &serde_json::Value) -> bool {
    let action = args
        .get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(LspAction::parse);
    match action {
        Some(LspAction::Rename) => !args
            .get("dry_run")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        _ => false,
    }
}

/// Declarative per-hunk edit operation for `hash_edit` (Oh My Pi Hashline pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HashEditOp {
    #[default]
    Replace,
    InsertAfter,
    InsertBefore,
    Delete,
}

impl HashEditOp {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "replace" => Some(Self::Replace),
            "insert_after" | "insertafter" | "after" => Some(Self::InsertAfter),
            "insert_before" | "insertbefore" | "before" => Some(Self::InsertBefore),
            "delete" | "remove" => Some(Self::Delete),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Replace => "replace",
            Self::InsertAfter => "insert_after",
            Self::InsertBefore => "insert_before",
            Self::Delete => "delete",
        }
    }
}

/// Declarative file-level action for atomic multi-file `apply_patch` transactions (Codex pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PatchFileAction {
    #[default]
    Update,
    Create,
    Delete,
    Move,
}

impl PatchFileAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "update" | "edit" | "modify" => Some(Self::Update),
            "create" | "add" => Some(Self::Create),
            "delete" | "remove" => Some(Self::Delete),
            "move" | "rename" => Some(Self::Move),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Create => "create",
            Self::Delete => "delete",
            Self::Move => "move",
        }
    }
}

/// Declarative output format for `web_fetch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WebFetchFormat {
    #[default]
    Markdown,
    Text,
    Raw,
}

impl WebFetchFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "markdown" | "md" => Some(Self::Markdown),
            "text" | "plain" => Some(Self::Text),
            "raw" | "json" | "html" | "xml" => Some(Self::Raw),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Text => "text",
            Self::Raw => "raw",
        }
    }
}

/// Session-scoped file-freshness check outcome (Claude Code stale-read guard pattern).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileFreshnessCheck {
    /// On-disk SHA-256 matches the last recorded session read/write snapshot.
    Fresh,
    /// Target file exists on disk and has not been read or written in this session.
    UnreadExisting,
    /// Target file was previously read/written in this session, but changed externally on disk.
    ExternallyModified {
        recorded_sha256: String,
        current_sha256: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspServerRuntimeStatus {
    pub server_id: String,
    pub language_id: String,
    pub workspace_root: String,
    pub running: bool,
    pub open_documents: usize,
    pub cached_diagnostics_files: usize,
    pub last_used_at: DateTime<Utc>,
}

/// Declarative `zsearch` category routing selector (SearXNG-inspired, zero hardcoded switches).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ZSearchCategory {
    #[default]
    Auto,
    General,
    It,
    Science,
    News,
    Finance,
    Videos,
}

impl ZSearchCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::General => "general",
            Self::It => "it",
            Self::Science => "science",
            Self::News => "news",
            Self::Finance => "finance",
            Self::Videos => "videos",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "general" | "web" => Some(Self::General),
            "it" | "code" | "tech" | "dev" | "docs" => Some(Self::It),
            "science" | "academic" | "papers" | "research" => Some(Self::Science),
            "news" | "current" => Some(Self::News),
            "finance" | "stocks" | "market" | "markets" => Some(Self::Finance),
            "videos" | "video" | "youtube" => Some(Self::Videos),
            _ => None,
        }
    }
}

impl std::fmt::Display for ZSearchCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchResultItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub score: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub engines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

impl WebSearchResultItem {
    pub fn basic(
        title: impl Into<String>,
        url: impl Into<String>,
        snippet: impl Into<String>,
        source: Option<String>,
    ) -> Self {
        let engines = source.iter().cloned().collect();
        Self {
            title: title.into(),
            url: url.into(),
            snippet: snippet.into(),
            source,
            score: 0.0,
            engines,
            published: None,
            excerpt: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchResponse {
    pub provider: String,
    pub query: String,
    pub results: Vec<WebSearchResultItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attempted_providers: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fused_engines: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub cache_hit: bool,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub pages_read: usize,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub infoboxes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub unique_domains: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed_engines: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub thin_evidence: bool,
}

/// Portable cached research page + chunks for `zsearch_recall` bundle export/import (`searchxyz`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebResearchBundlePage {
    pub url: String,
    pub canonical_url: String,
    pub title: String,
    pub category: String,
    pub chunks: Vec<WebResearchChunkInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebResearchChunkInput {
    pub heading_path: String,
    pub chunk_index: usize,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebResearchHit {
    pub url: String,
    pub title: String,
    pub category: String,
    pub heading_path: String,
    pub chunk_index: usize,
    pub content: String,
    pub score: f64,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebResearchCacheStats {
    pub cached_queries: u64,
    pub cached_pages: u64,
    pub cached_chunks: u64,
    pub expired_queries: u64,
    pub expired_pages: u64,
}

/// Crawlee-inspired adaptive crawl execution strategy (`adaptive`, `http`, or `browser`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CrawlRenderMode {
    #[default]
    Adaptive,
    Http,
    Browser,
}

impl CrawlRenderMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adaptive => "adaptive",
            Self::Http => "http",
            Self::Browser => "browser",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "adaptive" | "auto" => Some(Self::Adaptive),
            "http" | "static" | "fast" => Some(Self::Http),
            "browser" | "js" | "render" => Some(Self::Browser),
            _ => None,
        }
    }
}

/// Output format for web extraction & `zcrawl` (`markdown`, `structured`, or `both`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WebExtractFormat {
    #[default]
    Markdown,
    Structured,
    Both,
}

impl WebExtractFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Structured => "structured",
            Self::Both => "both",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "markdown" | "md" | "text" => Some(Self::Markdown),
            "structured" | "json" | "schema" => Some(Self::Structured),
            "both" | "all" => Some(Self::Both),
            _ => None,
        }
    }
}

/// Learned per-domain rendering profile cached in SQLite (`AdaptivePlaywrightCrawler` pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DomainRenderHint {
    #[default]
    Unknown,
    StaticHttp,
    RequiresBrowser,
}

impl DomainRenderHint {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::StaticHttp => "static_http",
            Self::RequiresBrowser => "requires_browser",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "static_http" | "static" | "http" => Self::StaticHttp,
            "requires_browser" | "browser" | "js" => Self::RequiresBrowser,
            _ => Self::Unknown,
        }
    }
}

/// Crawl frontier traversal strategy (`best_first`, `bfs`, or `dfs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CrawlStrategy {
    #[default]
    BestFirst,
    Bfs,
    Dfs,
}

impl CrawlStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BestFirst => "best_first",
            Self::Bfs => "bfs",
            Self::Dfs => "dfs",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "best_first" | "bestfirst" | "priority" | "smart" => Some(Self::BestFirst),
            "bfs" | "breadth" | "breadth_first" => Some(Self::Bfs),
            "dfs" | "depth" | "depth_first" => Some(Self::Dfs),
            _ => None,
        }
    }
}

/// Field extraction type for zero-LLM declarative CSS schema extraction (`JsonCssExtractionStrategy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CssExtractFieldKind {
    #[default]
    Text,
    Attribute,
    List,
    AttrList,
    Nested,
}

impl CssExtractFieldKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "attribute" | "attr" => Self::Attribute,
            "list" | "texts" => Self::List,
            "attr_list" | "attributes" => Self::AttrList,
            "nested" | "nested_list" | "object" => Self::Nested,
            _ => Self::Text,
        }
    }
}

/// Single declarative CSS extraction field inside `CssExtractSchema`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CssExtractField {
    pub name: String,
    #[serde(default)]
    pub selector: String,
    #[serde(default, alias = "type")]
    pub kind: CssExtractFieldKind,
    #[serde(default)]
    pub attribute: Option<String>,
    #[serde(default)]
    pub fields: Vec<CssExtractField>,
}

/// Declarative zero-LLM CSS extraction schema (`base_selector` + typed `fields`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CssExtractSchema {
    #[serde(default)]
    pub name: String,
    #[serde(alias = "baseSelector")]
    pub base_selector: String,
    #[serde(default)]
    pub fields: Vec<CssExtractField>,
    #[serde(default)]
    pub adaptive_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDomainProfile {
    pub domain: String,
    pub render_hint: DomainRenderHint,
    pub static_ok_count: u64,
    pub js_needed_count: u64,
    pub rate_limit_count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtractedHtmlTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
}

/// Crawl4AI-style quality-scored media item (`image` / `video`) extracted from HTML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtractedMediaItem {
    pub kind: String,
    pub src: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default)]
    pub score: f32,
}

/// Declarative export format for `zcrawl(export_name=..., export_format=...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrawlExportFormat {
    #[default]
    Json,
    Jsonl,
    Csv,
}

impl CrawlExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Csv => "csv",
        }
    }

    pub fn extension(self) -> &'static str {
        self.as_str()
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "json" => Some(Self::Json),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "csv" => Some(Self::Csv),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StructuredPageData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub open_graph: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub twitter_card: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feeds: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub json_ld: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<ExtractedHtmlTable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<ExtractedMediaItem>,
}


/// MCP ToolAnnotations parsed from `tools/list` (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpToolAnnotations {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only_hint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destructive_hint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotent_hint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_world_hint: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpDiscoveredTool {
    pub server_name: String,
    pub remote_name: String,
    pub full_name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    #[serde(default)]
    pub annotations: McpToolAnnotations,
    #[serde(default)]
    pub contract: ToolPreconditionContract,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerStatus {
    pub name: String,
    pub transport: String,
    pub enabled: bool,
    pub connected: bool,
    pub tool_count: usize,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub catalog_dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<DateTime<Utc>>,
}

// ─── Phase 8: Procedural Skills, 24/7 Bounded Goal Loops, Event Triggers & Trajectory Export ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillStatus {
    #[default]
    Active,
    Draft,
}

impl SkillStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draft => "draft",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "draft" | "pending" => Self::Draft,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillAuthor {
    #[default]
    User,
    Agent,
    Dream,
    Builtin,
}

impl SkillAuthor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Dream => "dream",
            Self::Builtin => "builtin",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "agent" => Self::Agent,
            "dream" => Self::Dream,
            "builtin" | "system" => Self::Builtin,
            _ => Self::User,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillSource {
    Builtin,
    #[default]
    Global,
    Workspace,
}

impl SkillSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Global => "global",
            Self::Workspace => "workspace",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "builtin" => Self::Builtin,
            "workspace" | "project" | "repo" => Self::Workspace,
            _ => Self::Global,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceSkillPolicy {
    /// Load workspace skills with secret + prompt-injection scrubbing on read.
    #[default]
    Sanitized,
    /// Stage workspace skills as unapproved `draft` (`enabled: false`) until reviewed.
    Draft,
    /// Ignore workspace `.zenko/skills` and `.agents/skills` folders completely.
    Disabled,
}

impl WorkspaceSkillPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sanitized => "sanitized",
            Self::Draft => "draft",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "draft" | "require_approval" => Self::Draft,
            "disabled" | "off" | "deny" => Self::Disabled,
            _ => Self::Sanitized,
        }
    }
}

/// Persisted structured Skill CRUD operation attached to an assistant turn (`NOTE_KIND_SKILL_CRUD`)
/// so the WebUI can render an interactive turn-end Skills badge/popover (Approve, Toggle, Diff, Rollback, Delete).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillCrudRecord {
    pub slug: String,
    pub name: String,
    pub action: String,
    pub status: String,
    pub enabled: bool,
    pub author: String,
    pub source: SkillSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subfile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub token_estimate: usize,
    #[serde(default)]
    pub lint_warnings: Vec<String>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillHealthStatus {
    #[default]
    Healthy,
    LowAdoption,
    HighFriction,
    Regressed,
    Unused,
}

impl SkillHealthStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::LowAdoption => "low_adoption",
            Self::HighFriction => "high_friction",
            Self::Regressed => "regressed",
            Self::Unused => "unused",
        }
    }
}

/// Zero-LLM per-skill closed-loop usage and effectiveness telemetry persisted in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTelemetryRecord {
    pub slug: String,
    pub recommended_count: u64,
    pub loaded_count: u64,
    pub turns_succeeded: u64,
    pub turns_with_retries: u64,
    pub total_tool_errors: u64,
    pub adoption_rate: f64,
    pub friction_rate: f64,
    pub health: SkillHealthStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_friction_rate: Option<f64>,
    #[serde(default)]
    pub post_patch_loads: u64,
    #[serde(default)]
    pub post_patch_retries: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patched_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_recommended_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_loaded_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub total_tokens_loaded: u64,
    #[serde(default)]
    pub baseline_unloaded_turns: u64,
    #[serde(default)]
    pub baseline_unloaded_succeeded: u64,
    #[serde(default)]
    pub baseline_unloaded_retries: u64,
    #[serde(default)]
    pub baseline_unloaded_tokens: u64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillLintSeverity {
    Warning,
    Error,
}

impl SkillLintSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillLintCode {
    MissingTriggers,
    GenericTrigger,
    TriggerCollision,
    UnknownAllowedTool,
    TokenBloat,
    DescriptionTooShort,
    DescriptionTooLong,
    InjectionMarkup,
    SemanticOverlap,
    IntraRedundancy,
}

impl SkillLintCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingTriggers => "missing_triggers",
            Self::GenericTrigger => "generic_trigger",
            Self::TriggerCollision => "trigger_collision",
            Self::UnknownAllowedTool => "unknown_allowed_tool",
            Self::TokenBloat => "token_bloat",
            Self::DescriptionTooShort => "description_too_short",
            Self::DescriptionTooLong => "description_too_long",
            Self::InjectionMarkup => "injection_markup",
            Self::SemanticOverlap => "semantic_overlap",
            Self::IntraRedundancy => "intra_redundancy",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLintFinding {
    pub slug: String,
    pub severity: SkillLintSeverity,
    pub code: SkillLintCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillPatchProposalStatus {
    #[default]
    Pending,
    Applied,
    Dismissed,
}

impl SkillPatchProposalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Applied => "applied",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "applied" | "approved" => Self::Applied,
            "dismissed" | "rejected" => Self::Dismissed,
            _ => Self::Pending,
        }
    }
}

/// Reviewable draft patch against an existing skill proposed by Dream consolidation or an agent.
/// Never mutates the active skill until explicitly applied by the operator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPatchProposal {
    pub id: String,
    pub slug: String,
    pub reason: String,
    pub old_text: String,
    pub new_text: String,
    pub diff_preview: String,
    pub author: SkillAuthor,
    pub status: SkillPatchProposalStatus,
    #[serde(default)]
    pub source_session_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_snapshot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_json: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Aggregated skill health report returned by WebUI `/api/skills/health`, IPC, `skill_eval`, and `skill_manage(action="lint")`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillHealthReport {
    pub telemetry: Vec<SkillTelemetryRecord>,
    pub lint: Vec<SkillLintFinding>,
    pub patch_proposals: Vec<SkillPatchProposal>,
    #[serde(default)]
    pub lift_summaries: Vec<SkillLiftSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<SkillOverlapReport>,
    #[serde(default)]
    pub quality_reports: Vec<SkillQualityReport>,
    #[serde(default)]
    pub conflict_reports: Vec<SkillConflictReport>,
    #[serde(default)]
    pub rejected_edits: Vec<SkillRejectedEditRecord>,
    #[serde(default)]
    pub trigger_replays: Vec<SkillTriggerReplayReport>,
    #[serde(default)]
    pub security_reports: Vec<SkillSecurityReport>,
}

// ─── Unified `zenko://` Context FS, L0/L1/L2 Tiers, Hierarchical Retrieval & Relations ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextTier {
    L0,
    #[default]
    L1,
    L2,
}

impl ContextTier {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "l0" | "abstract" => Some(Self::L0),
            "l1" | "overview" => Some(Self::L1),
            "l2" | "full" | "detail" | "lines" => Some(Self::L2),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::L0 => "l0",
            Self::L1 => "l1",
            Self::L2 => "l2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextRoot {
    Memories,
    Resources,
    Skills,
    Workflows,
    Brain,
    Wiki,
    Research,
    Knowledge,
    Sessions,
    Host,
}

impl ContextRoot {
    pub const ALL: &'static [Self] = &[
        Self::Memories,
        Self::Resources,
        Self::Skills,
        Self::Workflows,
        Self::Brain,
        Self::Wiki,
        Self::Research,
        Self::Knowledge,
        Self::Sessions,
        Self::Host,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "memories" | "memory" => Some(Self::Memories),
            "resources" | "resource" | "docs" => Some(Self::Resources),
            "skills" | "skill" => Some(Self::Skills),
            "workflows" | "workflow" => Some(Self::Workflows),
            "brain" | "project_brain" => Some(Self::Brain),
            "wiki" | "hub_wiki" => Some(Self::Wiki),
            "research" | "research_vault" => Some(Self::Research),
            "knowledge" | "okf" => Some(Self::Knowledge),
            "sessions" | "session" => Some(Self::Sessions),
            "host" | "system" | "machine" => Some(Self::Host),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Memories => "memories",
            Self::Resources => "resources",
            Self::Skills => "skills",
            Self::Workflows => "workflows",
            Self::Brain => "brain",
            Self::Wiki => "wiki",
            Self::Research => "research",
            Self::Knowledge => "knowledge",
            Self::Sessions => "sessions",
            Self::Host => "host",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Memories => "Persistent user/project memories, typed categories (profile/preference/entity/event/case/pattern) & curated docs",
            Self::Resources => "Mounted external repositories, documentation trees, and local structured documents indexed with bottom-up L0/L1 summaries",
            Self::Skills => "Procedural skills (builtin, global, workspace) and Level-2 reference subfiles",
            Self::Workflows => "Declarative executable multi-stage DAG workflows (deterministic checks, fan-out, bounded agent loops & verify gates)",
            Self::Brain => "Git-tracked repository Project Brain architecture decisions, truth & timeline",
            Self::Wiki => "Personal compounding Hub Wiki pages and raw ingested sources",
            Self::Research => "Persistent Research Vault dossiers, verified claims & tracked URL diffs",
            Self::Knowledge => "Repository Open Knowledge Format (OKF) concepts and trust tiers",
            Self::Sessions => "Recent session rollout digests, committed archives & friction recovery signals",
            Self::Host => "Machine-local system specs, discovered GUI/CLI apps, verified directory bookmarks & learned app-task patterns",
        }
    }

    pub fn uri_prefix(self) -> String {
        format!("{}{}/", crate::constants::CONTEXT_URI_SCHEME, self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextRetrieveMode {
    #[default]
    Quick,
    Deep,
}

impl ContextRetrieveMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deep" | "thinking" | "recursive" => Self::Deep,
            _ => Self::Quick,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Deep => "deep",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContextRelationKind {
    DerivedFrom,
    Implements,
    Cites,
    Supersedes,
    Contradicts,
    AppliesTo,
    Extends,
    Derives,
    #[default]
    RelatedTo,
}

impl ContextRelationKind {
    pub fn parse_strict(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "derived_from" | "from" | "source" => Some(Self::DerivedFrom),
            "implements" | "enforces" => Some(Self::Implements),
            "cites" | "references" => Some(Self::Cites),
            "supersedes" | "replaces" => Some(Self::Supersedes),
            "contradicts" | "conflicts" => Some(Self::Contradicts),
            "applies_to" | "scopes" | "targets" => Some(Self::AppliesTo),
            "extends" | "memory_extends" | "enriches" => Some(Self::Extends),
            "derives" | "infers" | "synthesizes" => Some(Self::Derives),
            "related_to" | "related" => Some(Self::RelatedTo),
            _ => None,
        }
    }

    pub fn parse(raw: &str) -> Self {
        Self::parse_strict(raw).unwrap_or(Self::RelatedTo)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DerivedFrom => "derived_from",
            Self::Implements => "implements",
            Self::Cites => "cites",
            Self::Supersedes => "supersedes",
            Self::Contradicts => "contradicts",
            Self::AppliesTo => "applies_to",
            Self::Extends => "extends",
            Self::Derives => "derives",
            Self::RelatedTo => "related_to",
        }
    }

    pub fn default_weight(self) -> f64 {
        match self {
            Self::Implements | Self::Supersedes => 1.0,
            Self::DerivedFrom | Self::AppliesTo | Self::Extends => 0.9,
            Self::Cites | Self::Contradicts | Self::Derives => 0.85,
            Self::RelatedTo => 0.75,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextRelation {
    pub id: String,
    pub from_uri: String,
    pub to_uri: String,
    pub kind: ContextRelationKind,
    pub reason: String,
    pub weight: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextChildEntry {
    pub uri: String,
    pub title: String,
    pub is_dir: bool,
    pub summary_l0: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextNodeView {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub title: String,
    pub root: Option<ContextRoot>,
    pub is_dir: bool,
    pub tier: ContextTier,
    pub summary_l0: String,
    pub body: String,
    #[serde(default)]
    pub children: Vec<ContextChildEntry>,
    #[serde(default)]
    pub relations: Vec<ContextRelation>,
    pub token_estimate: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextAlias {
    pub alias_uri: String,
    pub canonical_uri: String,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextManifestEntry {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub root: ContextRoot,
    pub title: String,
    pub summary_l0: String,
    pub est_tokens: usize,
    pub relation_degree: usize,
    pub density_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextManifest {
    pub scope_uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    pub max_tokens: usize,
    pub used_tokens: usize,
    pub total_candidates: usize,
    pub included_count: usize,
    pub omitted_count: usize,
    pub entries: Vec<ContextManifestEntry>,
    pub rendered: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetrievalTrajectoryStep {
    pub scope_uri: String,
    pub local_score: f64,
    pub propagated_score: f64,
    pub expanded: bool,
    pub children_scored: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetrievedContextHit {
    pub uri: String,
    pub title: String,
    pub root: ContextRoot,
    pub local_score: f64,
    pub parent_score: f64,
    pub relation_boost: f64,
    pub final_score: f64,
    pub tier: ContextTier,
    pub snippet: String,
    pub matched_via: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflict_warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypedQueryKind {
    Resource,
    Memory,
    Skill,
    Architecture,
    Session,
    Host,
}

impl TypedQueryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Resource => "resource",
            Self::Memory => "memory",
            Self::Skill => "skill",
            Self::Architecture => "architecture",
            Self::Session => "session",
            Self::Host => "host",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedRetrievalQuery {
    pub kind: TypedQueryKind,
    pub query: String,
    pub target_roots: Vec<ContextRoot>,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextTierCacheEntry {
    pub uri: String,
    pub parent_uri: String,
    pub root: String,
    pub title: String,
    pub is_dir: bool,
    pub content_sha256: String,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub child_count: usize,
    pub dirty: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountedResourceRecord {
    pub slug: String,
    pub title: String,
    pub source_path: String,
    pub kind: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub mounted_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionArchiveRecord {
    pub id: String,
    pub session_id: String,
    pub archive_index: u32,
    pub event_count: usize,
    pub l0_abstract: String,
    pub l1_overview: String,
    pub body: String,
    #[serde(default)]
    pub extracted_memory_ids: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionCommitReport {
    pub session_id: String,
    pub archive_uri: String,
    pub archive_index: u32,
    pub events_archived: usize,
    pub memories_created: usize,
    pub memories_merged: usize,
    pub memories_superseded: usize,
    pub l0_abstract: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchicalRetrievalResult {
    pub query: String,
    pub scope_uri: String,
    pub mode: ContextRetrieveMode,
    pub alpha: f64,
    pub hits: Vec<RetrievedContextHit>,
    pub trajectory: Vec<RetrievalTrajectoryStep>,
    pub pruned_scopes: Vec<String>,
    #[serde(default)]
    pub typed_queries: Vec<TypedRetrievalQuery>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryConsolidationCluster {
    pub keep_id: String,
    pub keep_title: String,
    pub kind: String,
    pub scope: String,
    pub merged_ids: Vec<String>,
    pub lines_added: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryConsolidationReport {
    pub scope: String,
    pub dry_run: bool,
    pub scanned: usize,
    pub clusters_found: usize,
    pub entries_merged: usize,
    pub entries_archived: usize,
    pub clusters: Vec<MemoryConsolidationCluster>,
}

/// Versioned backup stored under `~/.zenko/skills/.history/` for instant rollback.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillVersionSnapshot {
    pub id: String,
    pub slug: String,
    pub reason: String,
    pub bytes: u64,
    pub created_at: DateTime<Utc>,
}

/// Skill execution context mode (Claude Code `context: fork` frontmatter contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillContextMode {
    #[default]
    Inline,
    Fork,
}

impl SkillContextMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Fork => "fork",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fork" | "isolated" | "subagent" => Self::Fork,
            _ => Self::Inline,
        }
    }
}

/// Structured partial metadata patch for `skill_manage(action="update_metadata")` and `PATCH /api/skills/{slug}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillMetadataPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggers: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_triggers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_triggers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_allowed_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_allowed_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_mode: Option<SkillContextMode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillManageAction {
    List,
    Create,
    Patch,
    UpdateMetadata,
    WriteSubfile,
    PatchSubfile,
    RemoveSubfile,
    Toggle,
    Approve,
    History,
    Rollback,
    Delete,
    Lint,
    Quality,
    Export,
}

impl SkillManageAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "list" | "ls" => Some(Self::List),
            "create" | "save" | "upsert" => Some(Self::Create),
            "patch" | "edit" => Some(Self::Patch),
            "update_metadata" | "set_metadata" | "metadata" => Some(Self::UpdateMetadata),
            "write_subfile" | "write_file" => Some(Self::WriteSubfile),
            "patch_subfile" | "edit_subfile" | "patch_file" => Some(Self::PatchSubfile),
            "remove_subfile" | "remove_file" => Some(Self::RemoveSubfile),
            "toggle" | "enable" | "disable" => Some(Self::Toggle),
            "approve" => Some(Self::Approve),
            "history" | "versions" => Some(Self::History),
            "rollback" | "restore" => Some(Self::Rollback),
            "delete" | "remove" => Some(Self::Delete),
            "lint" | "audit" | "validate" | "health" => Some(Self::Lint),
            "quality" | "score" => Some(Self::Quality),
            "export" | "package" => Some(Self::Export),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Create => "create",
            Self::Patch => "patch",
            Self::UpdateMetadata => "update_metadata",
            Self::WriteSubfile => "write_subfile",
            Self::PatchSubfile => "patch_subfile",
            Self::RemoveSubfile => "remove_subfile",
            Self::Toggle => "toggle",
            Self::Approve => "approve",
            Self::History => "history",
            Self::Rollback => "rollback",
            Self::Delete => "delete",
            Self::Lint => "lint",
            Self::Quality => "quality",
            Self::Export => "export",
        }
    }

    pub fn is_mutating(self) -> bool {
        !matches!(
            self,
            Self::List | Self::History | Self::Lint | Self::Quality | Self::Export
        )
    }
}

pub fn is_skill_manage_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(SkillManageAction::parse)
        .map(SkillManageAction::is_mutating)
        .unwrap_or(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillCompileAction {
    Compile,
    Sync,
    Split,
    CheckConflicts,
}

impl SkillCompileAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "compile" | "build" | "ingest" => Some(Self::Compile),
            "sync" | "refresh" | "check_sync" => Some(Self::Sync),
            "split" | "factor" => Some(Self::Split),
            "check_conflicts" | "conflicts" | "drift" => Some(Self::CheckConflicts),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compile => "compile",
            Self::Sync => "sync",
            Self::Split => "split",
            Self::CheckConflicts => "check_conflicts",
        }
    }

    pub fn is_mutating(self) -> bool {
        !matches!(self, Self::CheckConflicts)
    }
}

pub fn is_skill_compile_args_mutating(args: &serde_json::Value) -> bool {
    let dry_run = args
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if dry_run {
        return false;
    }
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(SkillCompileAction::parse)
        .map(SkillCompileAction::is_mutating)
        .unwrap_or(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillEvalAction {
    Run,
    Compare,
    Health,
    SleepCycle,
    RollbackRegressed,
}

impl SkillEvalAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "run" | "eval" | "test" => Some(Self::Run),
            "compare" | "ab" | "evalkit" => Some(Self::Compare),
            "health" | "status" | "diagnostics" => Some(Self::Health),
            "sleep_cycle" | "sleep" | "optimize" | "dream" => Some(Self::SleepCycle),
            "rollback_regressed" | "auto_rollback" => Some(Self::RollbackRegressed),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Compare => "compare",
            Self::Health => "health",
            Self::SleepCycle => "sleep_cycle",
            Self::RollbackRegressed => "rollback_regressed",
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(self, Self::SleepCycle | Self::RollbackRegressed)
    }
}

pub fn is_skill_eval_args_mutating(args: &serde_json::Value) -> bool {
    let dry_run = args
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if dry_run {
        return false;
    }
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(SkillEvalAction::parse)
        .map(SkillEvalAction::is_mutating)
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GoalLoopStatus {
    #[default]
    Active,
    Paused,
    Succeeded,
    Failed,
    BudgetExhausted,
    Stalled,
}

impl GoalLoopStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::BudgetExhausted => "budget_exhausted",
            Self::Stalled => "stalled",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "paused" => Self::Paused,
            "succeeded" | "done" | "completed" => Self::Succeeded,
            "failed" | "error" => Self::Failed,
            "budget_exhausted" | "budget" => Self::BudgetExhausted,
            "stalled" => Self::Stalled,
            _ => Self::Active,
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::BudgetExhausted | Self::Stalled
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalLoopAction {
    List,
    Create,
    Status,
    Pause,
    Resume,
    RunNow,
    Delete,
}

impl GoalLoopAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "list" | "ls" => Some(Self::List),
            "create" | "add" | "start" => Some(Self::Create),
            "status" | "get" | "show" => Some(Self::Status),
            "pause" | "stop" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            "run_now" | "run" | "trigger" => Some(Self::RunNow),
            "delete" | "remove" => Some(Self::Delete),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Create => "create",
            Self::Status => "status",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::RunNow => "run_now",
            Self::Delete => "delete",
        }
    }

    pub fn is_mutating(self) -> bool {
        !matches!(self, Self::List | Self::Status)
    }
}

pub fn is_goal_loop_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(GoalLoopAction::parse)
        .map(GoalLoopAction::is_mutating)
        .unwrap_or(true)
}

pub fn new_goal_loop_id() -> String {
    format!("{}{}", crate::constants::GOAL_LOOP_ID_PREFIX, new_random_suffix(10))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalLoopRecord {
    pub id: String,
    pub name: String,
    pub session_id: String,
    pub workspace_dir: String,
    pub goal_text: String,
    /// Deterministic argv verification command executed without `/bin/sh` interpolation.
    pub verify_cmd: Vec<String>,
    pub interval_secs: u64,
    pub max_iterations: usize,
    pub max_budget_usd: f64,
    pub max_consecutive_stalls: usize,
    pub checkpoint_each_iter: bool,
    pub auto_rewind_on_stall: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub notify_channel: String,
    pub status: GoalLoopStatus,
    pub iterations_done: usize,
    pub consecutive_stalls: usize,
    pub cost_spent_usd: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_verify_exit: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_verify_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_verify_output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalLoopRun {
    pub id: String,
    pub goal_id: String,
    pub iteration: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_id: Option<String>,
    pub verify_exit_code: i32,
    pub verify_output_excerpt: String,
    pub verify_hash: String,
    pub tokens_used: u64,
    pub cost_usd: f64,
    pub duration_ms: u64,
    pub outcome: String,
    pub reward: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalLoopCreateRequest {
    pub name: String,
    pub goal_text: String,
    pub verify_cmd: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    /// Optional calling session ID so agent-created goal loops inherit the caller's active model override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_session_id: Option<String>,
    #[serde(default)]
    pub interval_secs: Option<u64>,
    #[serde(default)]
    pub max_iterations: Option<usize>,
    #[serde(default)]
    pub max_budget_usd: Option<f64>,
    #[serde(default)]
    pub max_consecutive_stalls: Option<usize>,
    #[serde(default)]
    pub checkpoint_each_iter: Option<bool>,
    #[serde(default)]
    pub auto_rewind_on_stall: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_channel: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoalLoopPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_cmd: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<GoalLoopStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_stalls: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerStatusEntry {
    pub id: String,
    pub kind: String,
    pub enabled: bool,
    pub target: String,
    pub fires_last_hour: usize,
    pub max_per_hour: usize,
    pub cooldown_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_fired_at: Option<DateTime<Utc>>,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct TriggerRateSnapshot {
    pub fires_last_hour: usize,
    pub last_fired_at: Option<DateTime<Utc>>,
}

/// Bounded sliding-window rate limiter & per-trigger cooldown tracker shared across
/// declarative webhook routing rules and workspace file-change watchers.
#[derive(Default)]
pub struct TriggerRateLimiter {
    buckets: std::sync::Mutex<
        std::collections::HashMap<String, std::collections::VecDeque<DateTime<Utc>>>,
    >,
}

impl TriggerRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check_and_record(
        &self,
        key: &str,
        cooldown_secs: u64,
        max_per_hour: usize,
    ) -> std::result::Result<(), String> {
        let now = Utc::now();
        let hour_cutoff = now - chrono::Duration::hours(1);
        let Ok(mut map) = self.buckets.lock() else {
            return Err("trigger rate limiter lock poisoned".into());
        };
        // Bound bucket table memory: evict expired entries and enforce max bucket cap.
        if map.len() >= crate::constants::DEFAULT_RATE_LIMITER_MAX_ENTRIES {
            map.retain(|_, q| {
                while q.front().is_some_and(|t| *t < hour_cutoff) {
                    q.pop_front();
                }
                !q.is_empty()
            });
            if map.len() >= crate::constants::DEFAULT_RATE_LIMITER_MAX_ENTRIES
                && !map.contains_key(key)
                && let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, q)| q.back().copied())
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest_key);
                }
        }
        let queue = map.entry(key.to_string()).or_default();
        while queue.front().is_some_and(|t| *t < hour_cutoff) {
            queue.pop_front();
        }
        if cooldown_secs > 0
            && let Some(last) = queue.back() {
                let elapsed = (now - *last).num_seconds().max(0) as u64;
                if elapsed < cooldown_secs {
                    return Err(format!(
                        "cooldown active ({}s remaining)",
                        cooldown_secs - elapsed
                    ));
                }
            }
        let cap = max_per_hour.max(1);
        if queue.len() >= cap {
            return Err(format!("hourly rate limit reached ({cap}/hr)"));
        }
        queue.push_back(now);
        Ok(())
    }

    pub fn snapshot(&self, key: &str) -> TriggerRateSnapshot {
        let now = Utc::now();
        let hour_cutoff = now - chrono::Duration::hours(1);
        let Ok(mut map) = self.buckets.lock() else {
            return TriggerRateSnapshot {
                fires_last_hour: 0,
                last_fired_at: None,
            };
        };
        let Some(queue) = map.get_mut(key) else {
            return TriggerRateSnapshot {
                fires_last_hour: 0,
                last_fired_at: None,
            };
        };
        while queue.front().is_some_and(|t| *t < hour_cutoff) {
            queue.pop_front();
        }
        TriggerRateSnapshot {
            fires_last_hour: queue.len(),
            last_fired_at: queue.back().copied(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Jsonl,
    ShareGpt,
    Markdown,
}

impl ExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jsonl => "jsonl",
            Self::ShareGpt => "sharegpt",
            Self::Markdown => "markdown",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Jsonl | Self::ShareGpt => "application/x-ndjson; charset=utf-8",
            Self::Markdown => "text/markdown; charset=utf-8",
        }
    }

    pub fn file_ext(self) -> &'static str {
        match self {
            Self::Jsonl | Self::ShareGpt => "jsonl",
            Self::Markdown => "md",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "sharegpt" | "share_gpt" | "sft" => Self::ShareGpt,
            "md" | "markdown" => Self::Markdown,
            _ => Self::Jsonl,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportOptions {
    #[serde(default)]
    pub format: ExportFormat,
    #[serde(default)]
    pub include_thinking: bool,
    #[serde(default)]
    pub anonymize_paths: bool,
    #[serde(default)]
    pub all_branches: bool,
    #[serde(default)]
    pub verified_only: bool,
    #[serde(default)]
    pub min_turns: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportReport {
    pub format: String,
    pub sessions_exported: usize,
    pub events_exported: usize,
    pub bytes: usize,
    pub content: String,
}

/// Lifecycle state of an experience-learned repository micro-skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MicroSkillStatus {
    #[default]
    Candidate,
    Active,
    Retired,
}

impl MicroSkillStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Candidate => "candidate",
            Self::Active => "active",
            Self::Retired => "retired",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Self::Active,
            "retired" => Self::Retired,
            _ => Self::Candidate,
        }
    }
}

/// Corroborated 1-line repository/environment fact learned across sessions (zero-LLM default).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMicroSkill {
    pub id: String,
    pub repo_scope: String,
    pub signature: String,
    pub fact: String,
    pub failed_cmd: String,
    pub fixed_cmd: String,
    pub corroborations: u32,
    pub session_ids: Vec<String>,
    pub need_hits: u32,
    pub exposures: u32,
    pub contradictions: u32,
    pub status: MicroSkillStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Per-repository tool utilization & soft-pruning state (demotes unused non-core tools to deferred).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoToolUsage {
    pub repo_scope: String,
    pub tool_name: String,
    pub call_count: u64,
    pub prompts_since_used: u32,
    pub sessions_observed: u32,
    pub estimated_schema_tokens: u32,
    pub pruned_to_deferred: bool,
    pub manually_pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

/// Categorized token savings vs. optimizer overhead event recorded in `economy_ledger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomyLedgerKind {
    ReadLess,
    OutputDedup,
    PrefixChunkRef,
    Shunt,
    ToolPrune,
    MicroSkill,
    LoopGuard,
    CcrRecovery,
    RawBypass,
    OverheadDream,
    OverheadJudge,
}

impl EconomyLedgerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadLess => "read_less",
            Self::OutputDedup => "output_dedup",
            Self::PrefixChunkRef => "prefix_chunk_ref",
            Self::Shunt => "shunt",
            Self::ToolPrune => "tool_prune",
            Self::MicroSkill => "micro_skill",
            Self::LoopGuard => "loop_guard",
            Self::CcrRecovery => "ccr_recovery",
            Self::RawBypass => "raw_bypass",
            Self::OverheadDream => "overhead_dream",
            Self::OverheadJudge => "overhead_judge",
        }
    }

    pub fn from_str_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "read_less" => Some(Self::ReadLess),
            "output_dedup" => Some(Self::OutputDedup),
            "prefix_chunk_ref" => Some(Self::PrefixChunkRef),
            "shunt" => Some(Self::Shunt),
            "tool_prune" => Some(Self::ToolPrune),
            "micro_skill" => Some(Self::MicroSkill),
            "loop_guard" => Some(Self::LoopGuard),
            "ccr_recovery" => Some(Self::CcrRecovery),
            "raw_bypass" => Some(Self::RawBypass),
            "overhead_dream" => Some(Self::OverheadDream),
            "overhead_judge" => Some(Self::OverheadJudge),
            _ => None,
        }
    }
}

/// Declarative enforcement posture for Zenko's tier-aware Shunt large-read guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShuntMode {
    Off,
    Advise,
    #[default]
    Redirect,
}

impl ShuntMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Advise => "advise",
            Self::Redirect => "redirect",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" | "none" => Some(Self::Off),
            "advise" | "soft" | "warn" => Some(Self::Advise),
            "redirect" | "hard" | "gate" => Some(Self::Redirect),
            _ => None,
        }
    }

    pub fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Typed action recorded in Shunt tool metadata (`redirect` vs `advise`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShuntActionKind {
    Redirect,
    Advise,
}

impl ShuntActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Redirect => "redirect",
            Self::Advise => "advise",
        }
    }
}

/// Typed source category for Shunt interceptions (`read_file` vs `shell_read`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShuntSourceKind {
    ReadFile,
    ShellRead,
}

impl ShuntSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::ShellRead => "shell_read",
        }
    }
}

/// Declarative file-dump behavior class for shell file-reading binaries in `SHUNT_SHELL_BIN_SPECS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShuntShellBinBehavior {
    FullDump,
    HeadSlice,
    TailSlice,
}

/// Per-command-family token savings breakdown (`cargo`, `git`, `tsc`, `lint`, `test`, `pkg`, `docker`, `custom`, `mcp`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommandSavingsStat {
    pub command_family: String,
    pub calls: u64,
    pub tokens_saved: u64,
    #[serde(default)]
    pub raw_bypasses: u64,
}

/// Uncompressed high-volume command family discovered across recent SQLite session history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissedSavingsOpportunity {
    pub command_prefix: String,
    pub calls: u64,
    pub total_bytes: u64,
    pub estimated_missed_tokens: u64,
    pub suggested_filter_toml: String,
}

/// Single failed inline `[[tests.<name>]]` case from a declarative `filters.toml` verification run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFilterTestFailure {
    pub filter_name: String,
    pub test_name: String,
    pub expected: String,
    pub actual: String,
}

/// Verification summary for `~/.zenko/filters.toml` or `<workspace>/.zenko/filters.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomFilterVerifyReport {
    pub file_path: String,
    pub exists: bool,
    pub valid: bool,
    pub rule_count: usize,
    pub tests_passed: usize,
    pub tests_failed: usize,
    #[serde(default)]
    pub errors: Vec<String>,
    #[serde(default)]
    pub test_failures: Vec<CustomFilterTestFailure>,
}

/// SHA-256 trust status for project-local `<workspace>/.zenko/filters.toml` + user-global rule count.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomFilterTrustStatus {
    pub project_file_path: String,
    pub project_file_exists: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_sha256: Option<String>,
    pub trusted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted_sha256: Option<String>,
    pub rule_count: usize,
    pub user_rule_count: usize,
}

/// Aggregated per-repository net Token Economy ROI summary (gross savings minus overhead).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EconomyLedgerSummary {
    pub repo_scope: String,
    pub read_less_tokens_saved: u64,
    #[serde(default)]
    pub output_dedup_tokens_saved: u64,
    #[serde(default)]
    pub output_dedup_hits: u64,
    #[serde(default)]
    pub prefix_chunk_ref_hits: u64,
    #[serde(default)]
    pub prefix_chunk_ref_tokens_saved: u64,
    #[serde(default)]
    pub shunt_hits: u64,
    #[serde(default)]
    pub shunt_tokens_saved: u64,
    #[serde(default)]
    pub ccr_recoveries: u64,
    #[serde(default)]
    pub raw_bypasses: u64,
    pub tool_prune_tokens_saved: u64,
    pub micro_skill_injections: u64,
    pub loop_guard_interventions: u64,
    pub overhead_tokens: u64,
    pub net_tokens_saved: i64,
    pub estimated_usd_saved: f64,
    pub p90_turn_calls: usize,
    pub envelope_calls: usize,
    pub baseline_samples: usize,
    pub active_micro_skills: usize,
    pub candidate_micro_skills: usize,
    pub retired_micro_skills: usize,
    pub pruned_tools_count: usize,
    pub completed_tasks: u64,
}

/// Full Token Economy report returned by `GET /api/economy` and the deferred `token_economy` tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenEconomyReport {
    pub repo_scope: String,
    pub config: crate::config::EconomyConfig,
    pub summary: EconomyLedgerSummary,
    #[serde(default)]
    pub code_metrics: RepoCodeMetrics,
    #[serde(default)]
    pub by_command: Vec<CommandSavingsStat>,
    #[serde(default)]
    pub filter_status: CustomFilterTrustStatus,
    pub micro_skills: Vec<RepoMicroSkill>,
    pub tool_usage: Vec<RepoToolUsage>,
    pub pruned_tools: Vec<String>,
    pub prune_candidates: Vec<String>,
}

/// Declarative Code Minimalism intensity profile (inspired by DietrichGebert/ponytail; zero /commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CodeMinimalismMode {
    Off,
    #[default]
    Lite,
    Full,
    Ultra,
}

impl CodeMinimalismMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Lite => "lite",
            Self::Full => "full",
            Self::Ultra => "ultra",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "disabled" => Some(Self::Off),
            "lite" | "light" => Some(Self::Lite),
            "full" | "default" | "standard" => Some(Self::Full),
            "ultra" | "strict" | "max" => Some(Self::Ultra),
            _ => None,
        }
    }

    pub fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }
}

/// Unified declarative Zenko context & efficiency gear (`lite`, `balanced` [default], `high`, `ultra`).
/// Coordinates Concise Prose, Code Minimalism, 3-tier Read-Less/Dedup/Scrub thresholds,
/// Microcompaction/Compaction budgets, and Token Economy guardrails from one single registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ZMode {
    Lite,
    #[default]
    Balanced,
    High,
    Ultra,
}

impl ZMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lite => "lite",
            Self::Balanced => "balanced",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "lite" | "light" => Some(Self::Lite),
            "balanced" | "default" | "standard" => Some(Self::Balanced),
            "high" | "full" | "aggressive" => Some(Self::High),
            "ultra" | "max" | "strict" => Some(Self::Ultra),
            _ => None,
        }
    }
}

/// Declarative action enum for the deferred read-only `code_minimalism` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeMinimalismAction {
    AuditDiff,
    AuditRepo,
    DebtScan,
    Gain,
}

impl CodeMinimalismAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "audit_diff" | "diff" | "review" => Some(Self::AuditDiff),
            "audit_repo" | "audit" | "repo" => Some(Self::AuditRepo),
            "debt_scan" | "debt" | "shortcuts" => Some(Self::DebtScan),
            "gain" | "metrics" | "scoreboard" => Some(Self::Gain),
            _ => None,
        }
    }
}

/// Real per-repository code churn, bloat-hint, and shortcut-debt metrics persisted in SQLite.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepoCodeMetrics {
    pub repo_scope: String,
    pub lines_added: u64,
    pub lines_deleted: u64,
    pub net_loc_delta: i64,
    pub turns_with_edits: u64,
    pub new_files_created: u64,
    pub bloat_hints_issued: u64,
    pub debt_markers_last_seen: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

/// Ranked large-file entry returned by `code_minimalism(action="audit_repo")`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFileFinding {
    pub path: String,
    pub lines: usize,
}

/// Ranked long-function entry returned by `code_minimalism(action="audit_repo")`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LongFunctionFinding {
    pub path: String,
    pub line: usize,
    pub span_lines: usize,
    pub signature: String,
}

/// Cross-file duplicate helper symbol candidate returned by `audit_repo` and `audit_diff`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateSymbolFinding {
    pub symbol: String,
    pub locations: Vec<String>,
}

/// Thin wrapper type candidate (possible speculative abstraction) returned by `audit_repo`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThinWrapperFinding {
    pub path: String,
    pub line: usize,
    pub span_lines: usize,
    pub kind: String,
    pub name: String,
}

/// Oversized single-hunk addition detected inside a git diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OversizedHunkFinding {
    pub path: String,
    pub start_line: usize,
    pub added_lines: usize,
}

/// Single comment-scoped shortcut/debt marker found by `debt_scan`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebtItem {
    pub path: String,
    pub line: usize,
    pub marker: String,
    pub text: String,
}

/// Structured output of `code_minimalism(action="debt_scan")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DebtScanReport {
    pub files_scanned: usize,
    pub total_found: usize,
    pub truncated: bool,
    pub items: Vec<DebtItem>,
}

/// Nearby nested repo-rule / DOX file whose governed subtree had structural edits without doc updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoxDriftFinding {
    pub doc_path: String,
    pub changed_files: Vec<String>,
    pub new_files_count: usize,
}

/// Repo-native `project_brain` page category (`mindmuxai/brain.md` open standard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainPageCategory {
    #[default]
    Decision,
    Project,
    Concept,
    Person,
    Organization,
    Reference,
}

impl BrainPageCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Concept => "concept",
            Self::Decision => "decision",
            Self::Person => "person",
            Self::Organization => "organization",
            Self::Reference => "reference",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "project" => Some(Self::Project),
            "concept" => Some(Self::Concept),
            "decision" => Some(Self::Decision),
            "person" => Some(Self::Person),
            "organization" | "org" => Some(Self::Organization),
            "reference" | "ref" => Some(Self::Reference),
            _ => None,
        }
    }
}

/// Lifecycle state of a repo-native `project_brain` page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainPageStatus {
    #[default]
    Active,
    Draft,
    Archived,
}

impl BrainPageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draft => "draft",
            Self::Archived => "archived",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "draft" => Some(Self::Draft),
            "archived" | "archive" => Some(Self::Archived),
            _ => None,
        }
    }
}

/// Append-only timeline event kind recording how project truth evolved or was reversed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainTimelineKind {
    #[default]
    Decision,
    Evidence,
    Update,
    Reversal,
    Archived,
}

impl BrainTimelineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Evidence => "evidence",
            Self::Update => "update",
            Self::Reversal => "reversal",
            Self::Archived => "archived",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "decision" => Some(Self::Decision),
            "evidence" => Some(Self::Evidence),
            "update" => Some(Self::Update),
            "reversal" | "reversed" => Some(Self::Reversal),
            "archived" | "archive" => Some(Self::Archived),
            _ => None,
        }
    }
}

/// Fixed blueprint root slots inside `brain/` (`mindmuxai/brain.md` open standard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainRootSlot {
    Background,
    Architecture,
    Flow,
    Mindmap,
    Stack,
    Roadmap,
}

impl BrainRootSlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Architecture => "architecture",
            Self::Flow => "flow",
            Self::Mindmap => "mindmap",
            Self::Stack => "stack",
            Self::Roadmap => "roadmap",
        }
    }

    pub fn filename(self) -> &'static str {
        match self {
            Self::Background => "background.md",
            Self::Architecture => "architecture.md",
            Self::Flow => "flow.md",
            Self::Mindmap => "mindmap.md",
            Self::Stack => "stack.md",
            Self::Roadmap => "roadmap.md",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase();
        let trimmed = norm.strip_suffix(".md").unwrap_or(&norm);
        match trimmed {
            "background" => Some(Self::Background),
            "architecture" | "arch" => Some(Self::Architecture),
            "flow" | "flows" => Some(Self::Flow),
            "mindmap" => Some(Self::Mindmap),
            "stack" => Some(Self::Stack),
            "roadmap" => Some(Self::Roadmap),
            _ => None,
        }
    }
}

/// Declarative action enum for the deferred `project_brain` tool (pure `match`, zero string ladders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainScope {
    #[default]
    Workspace,
    Hub,
}

impl BrainScope {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "workspace" | "repo" | "project" => Some(Self::Workspace),
            "hub" | "personal" | "wiki" | "global" => Some(Self::Hub),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Hub => "hub",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainAction {
    Init,
    ListPages,
    ReadPage,
    CreatePage,
    UpdateTruth,
    AppendTimeline,
    ArchivePage,
    ReadRoot,
    UpdateRoot,
    Search,
    Impact,
    IngestRaw,
    Lint,
    ForestSearch,
}

impl BrainAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "init" | "setup" => Some(Self::Init),
            "list_pages" | "list" | "status" | "overview" | "summary" => Some(Self::ListPages),
            "read_page" | "read" | "get" => Some(Self::ReadPage),
            "create_page" | "create" => Some(Self::CreatePage),
            "update_truth" | "update" => Some(Self::UpdateTruth),
            "append_timeline" | "timeline" => Some(Self::AppendTimeline),
            "archive_page" | "archive" => Some(Self::ArchivePage),
            "read_root" => Some(Self::ReadRoot),
            "update_root" => Some(Self::UpdateRoot),
            "search" | "query" => Some(Self::Search),
            "impact" | "graph" | "links" => Some(Self::Impact),
            "ingest_raw" | "ingest" | "raw" => Some(Self::IngestRaw),
            "lint" | "audit" | "health" => Some(Self::Lint),
            "forest_search" | "forest" | "pageindex" => Some(Self::ForestSearch),
            _ => None,
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(
            self,
            Self::Init
                | Self::CreatePage
                | Self::UpdateTruth
                | Self::AppendTimeline
                | Self::ArchivePage
                | Self::UpdateRoot
                | Self::IngestRaw
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainLintIssueKind {
    OrphanPage,
    BrokenLink,
    MissingSourceFile,
    StalePage,
    UncompiledRaw,
    SuggestedConcept,
}

impl BrainLintIssueKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OrphanPage => "orphan_page",
            Self::BrokenLink => "broken_link",
            Self::MissingSourceFile => "missing_source_file",
            Self::StalePage => "stale_page",
            Self::UncompiledRaw => "uncompiled_raw",
            Self::SuggestedConcept => "suggested_concept",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainLintIssue {
    pub kind: BrainLintIssueKind,
    pub target: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrainLintReport {
    pub scope: BrainScope,
    pub total_pages: usize,
    pub active_pages: usize,
    pub raw_sources_count: usize,
    pub uncompiled_raw_sources: Vec<String>,
    pub orphan_pages: Vec<String>,
    pub broken_links: Vec<String>,
    pub missing_source_files: Vec<String>,
    pub stale_pages: Vec<String>,
    pub suggested_concepts: Vec<String>,
    pub issues: Vec<BrainLintIssue>,
}

/// Explicit instruction precedence hierarchy separating conflict resolution ("what wins")
/// from context relevance scoring ("what gets retrieved"). Lower numeric rank wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstructionPrecedence {
    PlatformSafety = 1,
    ActiveTaskState = 2,
    ProjectRules = 3,
    CompiledTruth = 4,
    ScopedMemory = 5,
    RuntimeSignals = 6,
    UserDefaultsAndPersona = 7,
}

impl InstructionPrecedence {
    pub fn rank(self) -> u8 {
        self as u8
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlatformSafety => "platform_safety",
            Self::ActiveTaskState => "active_task_state",
            Self::ProjectRules => "project_rules",
            Self::CompiledTruth => "compiled_truth",
            Self::ScopedMemory => "scoped_memory",
            Self::RuntimeSignals => "runtime_signals",
            Self::UserDefaultsAndPersona => "user_defaults_and_persona",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextSourceKind {
    ProjectBrain,
    HubWiki,
    OkfCatalog,
    ResearchVault,
    ProjectMemory,
    GlobalMemory,
    Skill,
}

impl ContextSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProjectBrain => "project_brain",
            Self::HubWiki => "hub_wiki",
            Self::OkfCatalog => "okf_catalog",
            Self::ResearchVault => "research_vault",
            Self::ProjectMemory => "project_memory",
            Self::GlobalMemory => "global_memory",
            Self::Skill => "skill",
        }
    }

    pub fn precedence(self) -> InstructionPrecedence {
        match self {
            Self::ProjectBrain | Self::HubWiki | Self::OkfCatalog | Self::ResearchVault => {
                InstructionPrecedence::CompiledTruth
            }
            Self::ProjectMemory | Self::GlobalMemory => InstructionPrecedence::ScopedMemory,
            Self::Skill => InstructionPrecedence::RuntimeSignals,
        }
    }
}

/// Multi-factor scored context candidate returned by the unified Context Retrieval Engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedContextItem {
    pub source: ContextSourceKind,
    pub precedence: InstructionPrecedence,
    pub id: String,
    pub title: String,
    pub summary: String,
    pub load_hint: String,
    pub score: f64,
    pub relevance: f64,
    pub scope_match: f64,
    pub authority: f64,
    pub freshness: f64,
    pub confidence: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContextRetrievalReport {
    pub query: String,
    pub workspace_scope: String,
    pub total_candidates: usize,
    pub items: Vec<RankedContextItem>,
}

/// Returns `true` when `project_brain` arguments request a mutating repository write
/// (used by `PermissionMode::Plan` policy and workspace mutation watermark).
pub fn is_brain_tool_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(BrainAction::parse)
        .is_none_or(BrainAction::is_mutating)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainTimelineEntry {
    pub time: String,
    pub kind: BrainTimelineKind,
    pub summary: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub affects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainPage {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub title: String,
    pub category: BrainPageCategory,
    pub status: BrainPageStatus,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created: String,
    pub updated: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    pub compiled_truth: String,
    #[serde(default)]
    pub timeline: Vec<BrainTimelineEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainPageSummary {
    pub id: String,
    pub title: String,
    pub category: BrainPageCategory,
    pub status: BrainPageStatus,
    #[serde(default)]
    pub tags: Vec<String>,
    pub updated: String,
    pub timeline_count: usize,
    pub has_reversals: bool,
    pub truth_preview: String,
    #[serde(default)]
    pub freshness: OkfFreshnessState,
    #[serde(default)]
    pub trust_tier: OkfTrustTier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainSearchHit {
    pub summary: BrainPageSummary,
    pub score: f64,
    pub affects: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainImpactGraph {
    pub page_id: String,
    pub direct_affects: Vec<String>,
    pub transitive_affects: Vec<String>,
    pub referenced_by: Vec<String>,
}

/// Structured output of `code_minimalism(action="audit_diff")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiffAuditReport {
    pub files_changed: Vec<String>,
    pub new_files: Vec<String>,
    pub lines_added: u64,
    pub lines_deleted: u64,
    pub net_loc_delta: i64,
    #[serde(default)]
    pub added_comment_lines: u64,
    #[serde(default)]
    pub added_code_lines: u64,
    pub manifest_changes: Vec<String>,
    pub oversized_hunks: Vec<OversizedHunkFinding>,
    pub duplicate_symbols: Vec<DuplicateSymbolFinding>,
    #[serde(default)]
    pub dox_drift: Vec<DoxDriftFinding>,
    pub findings: Vec<String>,
}

/// Potentially unused runtime dependency declared in a project manifest (`Cargo.toml` / `package.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DormantDependencyFinding {
    pub manifest: String,
    pub package: String,
}

/// Behavioral trait / interface / abstract class with <= 1 concrete implementation in the workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SingleImplAbstractionFinding {
    pub path: String,
    pub line: usize,
    pub kind: String,
    pub name: String,
    pub impl_count: usize,
}

/// Source file exhibiting heavy comment/docstring prose bloat or long narrative comment blocks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentBloatFinding {
    pub path: String,
    pub comment_lines: usize,
    pub code_lines: usize,
    pub comment_ratio_pct: usize,
    pub longest_block_lines: usize,
    pub longest_block_line: usize,
}

/// Structured output of `code_minimalism(action="audit_repo")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RepoAuditReport {
    pub files_scanned: usize,
    pub total_lines: usize,
    pub large_files: Vec<LargeFileFinding>,
    pub long_functions: Vec<LongFunctionFinding>,
    pub duplicate_symbols: Vec<DuplicateSymbolFinding>,
    pub thin_wrappers: Vec<ThinWrapperFinding>,
    #[serde(default)]
    pub single_impl_abstractions: Vec<SingleImplAbstractionFinding>,
    #[serde(default)]
    pub comment_bloat: Vec<CommentBloatFinding>,
    #[serde(default)]
    pub dormant_dependencies: Vec<DormantDependencyFinding>,
    pub debt_count: usize,
}

/// Structured output of `code_minimalism(action="gain")`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimalismGainReport {
    pub repo_scope: String,
    pub mode: CodeMinimalismMode,
    pub metrics: RepoCodeMetrics,
    pub economy_summary: EconomyLedgerSummary,
    pub deletion_ratio_pct: f64,
}

/// Declarative action enum for the deferred `token_economy` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomyAction {
    Status,
    MicroSkills,
    AddMicroSkill,
    RetireMicroSkill,
    PruneReport,
    ApplyPrune,
    RestoreTool,
    Reaudit,
    Ledger,
    Discover,
    VerifyFilters,
}

impl EconomyAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" | "overview" => Some(Self::Status),
            "micro_skills" | "microskills" | "list_skills" => Some(Self::MicroSkills),
            "add_micro_skill" | "add_skill" => Some(Self::AddMicroSkill),
            "retire_micro_skill" | "retire_skill" | "retire" => Some(Self::RetireMicroSkill),
            "prune_report" | "toolprune" | "tools" => Some(Self::PruneReport),
            "apply_prune" | "prune" => Some(Self::ApplyPrune),
            "restore_tool" | "restore" => Some(Self::RestoreTool),
            "reaudit" | "reset_prune" => Some(Self::Reaudit),
            "ledger" | "roi" | "savings" | "gain" => Some(Self::Ledger),
            "discover" | "missed" | "opportunities" => Some(Self::Discover),
            "verify_filters" | "filters" => Some(Self::VerifyFilters),
            _ => None,
        }
    }

    pub fn is_mutating(self) -> bool {
        !matches!(
            self,
            Self::Status
                | Self::MicroSkills
                | Self::PruneReport
                | Self::Ledger
                | Self::Discover
                | Self::VerifyFilters
        )
    }
}

pub fn is_economy_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(EconomyAction::parse)
        .map(EconomyAction::is_mutating)
        .unwrap_or(true)
}

/// Declarative action enum for the unified deferred `code_refactor` tool
/// (combining pure-Rust `ast-grep` structural search/rewrite, `sd`/`ripide` multi-file
/// code-only replace & import-aware file move, `tokei` FSM stats, and `difftastic` structural diff).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeRefactorAction {
    StructSearch,
    StructRewrite,
    Replace,
    MoveImports,
    Stats,
    StructDiff,
    GotoDef,
    FindRefs,
}

impl CodeRefactorAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "struct_search" | "ast_search" | "pattern_search" => Some(Self::StructSearch),
            "struct_rewrite" | "ast_rewrite" | "rewrite" => Some(Self::StructRewrite),
            "replace" | "find_replace" | "rename" => Some(Self::Replace),
            "move_imports" | "move_file" | "move" => Some(Self::MoveImports),
            "stats" | "loc" | "languages" => Some(Self::Stats),
            "struct_diff" | "semantic_diff" | "diff" => Some(Self::StructDiff),
            "goto_def" | "definition" | "goto_definition" | "def" => Some(Self::GotoDef),
            "find_refs" | "references" | "find_references" | "refs" => Some(Self::FindRefs),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::StructSearch => "struct_search",
            Self::StructRewrite => "struct_rewrite",
            Self::Replace => "replace",
            Self::MoveImports => "move_imports",
            Self::Stats => "stats",
            Self::StructDiff => "struct_diff",
            Self::GotoDef => "goto_def",
            Self::FindRefs => "find_refs",
        }
    }

    pub fn can_mutate(self) -> bool {
        matches!(self, Self::StructRewrite | Self::Replace | Self::MoveImports)
    }
}

/// Returns `true` iff a `code_refactor` invocation mutates workspace files on disk.
/// Any read-only action (`struct_search`, `stats`, `struct_diff`) OR any mutating action
/// invoked with `dry_run: true` returns `false` (permitted in Plan Mode and read-only subagents).
pub fn is_code_refactor_args_mutating(args: &serde_json::Value) -> bool {
    let Some(action) = args
        .get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(CodeRefactorAction::parse)
    else {
        return true;
    };
    let dry_run = args
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    action.can_mutate() && !dry_run
}

// ── TurboQuant, OKF (Open Knowledge Format) & Chained Prefix-Cache Types ────

/// Bit-width mode for Zenko's data-oblivious TurboQuant scalar quantizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TurboQuantBits {
    Bits2,
    #[default]
    Bits4,
}

impl TurboQuantBits {
    pub fn bits_per_coord(self) -> u8 {
        match self {
            Self::Bits2 => 2,
            Self::Bits4 => 4,
        }
    }

    pub fn from_u8(bits: u8) -> Option<Self> {
        match bits {
            2 => Some(Self::Bits2),
            4 => Some(Self::Bits4),
            _ => None,
        }
    }

    pub fn coords_per_byte(self) -> usize {
        match self {
            Self::Bits2 => 4,
            Self::Bits4 => 2,
        }
    }
}

/// Lifecycle status of an Open Knowledge Format (OKF) concept document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OkfDocStatus {
    #[default]
    Active,
    Draft,
    Deprecated,
    Superseded,
}

impl OkfDocStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draft => "draft",
            Self::Deprecated => "deprecated",
            Self::Superseded => "superseded",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" | "published" | "verified" => Some(Self::Active),
            "draft" | "wip" => Some(Self::Draft),
            "deprecated" | "retired" | "archived" => Some(Self::Deprecated),
            "superseded" | "replaced" => Some(Self::Superseded),
            _ => None,
        }
    }
}

/// Calendar freshness evaluated from OKF `stale_after` vs current time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OkfFreshnessState {
    Fresh,
    ExpiringSoon,
    Stale,
    #[default]
    Unspecified,
}

impl OkfFreshnessState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::ExpiringSoon => "expiring_soon",
            Self::Stale => "stale",
            Self::Unspecified => "unspecified",
        }
    }

    pub fn rank_weight(self) -> f64 {
        match self {
            Self::Fresh => crate::OKF_FRESHNESS_WEIGHT_FRESH,
            Self::ExpiringSoon => crate::OKF_FRESHNESS_WEIGHT_EXPIRING,
            Self::Stale => crate::OKF_FRESHNESS_WEIGHT_STALE,
            Self::Unspecified => crate::OKF_FRESHNESS_WEIGHT_UNSPECIFIED,
        }
    }
}

/// Provenance & verification trust tier for an OKF concept or Project Brain page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OkfTrustTier {
    Verified,
    #[default]
    Unverified,
    SourceDrifted,
    Deprecated,
}

impl OkfTrustTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Unverified => "unverified",
            Self::SourceDrifted => "source_drifted",
            Self::Deprecated => "deprecated",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Unverified => "UNVERIFIED",
            Self::SourceDrifted => "DRIFTED",
            Self::Deprecated => "DEPRECATED",
        }
    }

    pub fn rank_weight(self) -> f64 {
        match self {
            Self::Verified => crate::OKF_TRUST_WEIGHT_VERIFIED,
            Self::Unverified => crate::OKF_TRUST_WEIGHT_UNVERIFIED,
            Self::SourceDrifted => crate::OKF_TRUST_WEIGHT_DRIFTED,
            Self::Deprecated => crate::OKF_TRUST_WEIGHT_DEPRECATED,
        }
    }
}

/// Declarative action enum for the deferred `knowledge_catalog` OKF tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OkfAction {
    List,
    Search,
    Read,
    Graph,
    AuditFreshness,
    Upsert,
}

impl OkfAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list" | "ls" => Some(Self::List),
            "search" | "query" => Some(Self::Search),
            "read" | "get" | "show" => Some(Self::Read),
            "graph" | "links" | "neighbors" => Some(Self::Graph),
            "audit_freshness" | "audit" | "freshness" => Some(Self::AuditFreshness),
            "upsert" | "write" | "create" | "update" => Some(Self::Upsert),
            _ => None,
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(self, Self::Upsert)
    }
}

/// Returns `true` when `knowledge_catalog` arguments request a mutating repository write.
pub fn is_okf_tool_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(OkfAction::parse)
        .is_none_or(OkfAction::is_mutating)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OkfConcept {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub rel_path: String,
    pub doc_type: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub status: OkfDocStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub outbound_links: Vec<String>,
    #[serde(default)]
    pub missing_sources: Vec<String>,
    #[serde(default)]
    pub drifted_sources: Vec<String>,
    pub freshness: OkfFreshnessState,
    pub trust_tier: OkfTrustTier,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OkfConceptSummary {
    pub id: String,
    pub rel_path: String,
    pub doc_type: String,
    pub title: String,
    pub status: OkfDocStatus,
    pub freshness: OkfFreshnessState,
    pub trust_tier: OkfTrustTier,
    pub link_count: usize,
    pub source_count: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OkfSearchHit {
    pub summary: OkfConceptSummary,
    pub score: f64,
    pub vector_cosine: f32,
    pub outbound_links: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OkfGraphNeighborhood {
    pub concept_id: String,
    pub direct_outbound: Vec<String>,
    pub transitive_outbound: Vec<String>,
    pub backlinks: Vec<String>,
    pub broken_links: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OkfAuditIssueKind {
    Stale,
    ExpiringSoon,
    MissingSource,
    SourceDrifted,
    BrokenLink,
    Unverified,
}

impl OkfAuditIssueKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stale => "stale",
            Self::ExpiringSoon => "expiring_soon",
            Self::MissingSource => "missing_source",
            Self::SourceDrifted => "source_drifted",
            Self::BrokenLink => "broken_link",
            Self::Unverified => "unverified",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OkfAuditIssue {
    pub concept_id: String,
    pub rel_path: String,
    pub kind: OkfAuditIssueKind,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OkfFreshnessAuditReport {
    pub total_concepts: usize,
    pub verified_count: usize,
    pub stale_count: usize,
    pub drifted_count: usize,
    pub broken_links_count: usize,
    pub issues: Vec<OkfAuditIssue>,
}

/// Semantic chunk category in Zenko's LMCache-inspired parent-chained prompt hash tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptChunkKind {
    SystemBase,
    ToolCatalog,
    HistoryMessage,
}

impl PromptChunkKind {
    pub fn tag_byte(self) -> u8 {
        match self {
            Self::SystemBase => 0x01,
            Self::ToolCatalog => 0x02,
            Self::HistoryMessage => 0x03,
        }
    }
}

/// Root cause of any prefix-cache divergence between consecutive turns in a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PrefixDriftReason {
    #[default]
    FirstTurn,
    FullHit,
    SystemMutated,
    ToolCatalogChanged,
    HistoryCompacted,
    HistoryDiverged,
}

impl PrefixDriftReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FirstTurn => "first_turn",
            Self::FullHit => "full_hit",
            Self::SystemMutated => "system_mutated",
            Self::ToolCatalogChanged => "tool_catalog_changed",
            Self::HistoryCompacted => "history_compacted",
            Self::HistoryDiverged => "history_diverged",
        }
    }
}

/// Deterministic prefix-cache reuse & drift evaluation for an outbound `ChatRequest`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PrefixCacheEvaluation {
    pub prompt_cache_key: String,
    pub total_chunks: usize,
    pub matched_chunks: usize,
    pub reusable_tokens: usize,
    pub busted_tokens: usize,
    pub hit_ratio_pct: u8,
    pub drift_reason: PrefixDriftReason,
}

// ── ZPowers Native Plan-First Orchestration & Session Workspace Types ─────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZPowersMode {
    Off,
    Advisory,
    #[default]
    Guided,
    Strict,
}

impl ZPowersMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Advisory => "advisory",
            Self::Guided => "guided",
            Self::Strict => "strict",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" => Some(Self::Off),
            "advisory" | "soft" => Some(Self::Advisory),
            "guided" | "default" => Some(Self::Guided),
            "strict" | "hard" => Some(Self::Strict),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZPowersPhase {
    #[default]
    Idle,
    Recon,
    Spec,
    Plan,
    Execute,
    Debug,
    Verify,
    Review,
    Done,
}

impl ZPowersPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Recon => "recon",
            Self::Spec => "spec",
            Self::Plan => "plan",
            Self::Execute => "execute",
            Self::Debug => "debug",
            Self::Verify => "verify",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "idle" => Some(Self::Idle),
            "recon" => Some(Self::Recon),
            "spec" => Some(Self::Spec),
            "plan" => Some(Self::Plan),
            "execute" => Some(Self::Execute),
            "debug" => Some(Self::Debug),
            "verify" => Some(Self::Verify),
            "review" => Some(Self::Review),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZPowersReviewStage {
    Spec,
    Quality,
}

impl ZPowersReviewStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Spec => "spec",
            Self::Quality => "quality",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "spec" | "spec_compliance" => Some(Self::Spec),
            "quality" | "code_quality" => Some(Self::Quality),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZPowersReviewVerdict {
    Approved,
    ChangesRequested,
    Blocked,
}

impl ZPowersReviewVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
            Self::Blocked => "blocked",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "approved" | "approve" | "pass" => Some(Self::Approved),
            "changes_requested" | "changes" | "revise" => Some(Self::ChangesRequested),
            "blocked" | "fail" | "reject" => Some(Self::Blocked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZPowersAction {
    Status,
    WriteSpec,
    WritePlan,
    LogDebug,
    RecordReview,
    RunReview,
    WriteWalkthrough,
    FastTrack,
    Promote,
    Handoff,
}

impl ZPowersAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "write_spec" => Some(Self::WriteSpec),
            "write_plan" => Some(Self::WritePlan),
            "log_debug" => Some(Self::LogDebug),
            "record_review" => Some(Self::RecordReview),
            "run_review" => Some(Self::RunReview),
            "write_walkthrough" => Some(Self::WriteWalkthrough),
            "fast_track" => Some(Self::FastTrack),
            "promote" => Some(Self::Promote),
            "handoff" | "export_handoff" => Some(Self::Handoff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersReviewReceipt {
    pub number: usize,
    pub stage: ZPowersReviewStage,
    pub verdict: ZPowersReviewVerdict,
    pub summary: String,
    pub file: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersVerificationReceipt {
    pub command: String,
    pub passed: bool,
    pub summary: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersDebugEntry {
    pub strike: usize,
    pub hypothesis: String,
    pub evidence: String,
    pub outcome: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersState {
    #[serde(default = "default_zpowers_schema_version")]
    pub schema_version: u8,
    pub session_id: String,
    #[serde(default)]
    pub phase: ZPowersPhase,
    #[serde(default)]
    pub mode: ZPowersMode,
    #[serde(default)]
    pub spec_recorded: bool,
    #[serde(default)]
    pub plan_recorded: bool,
    #[serde(default)]
    pub fast_track_reason: Option<String>,
    #[serde(default)]
    pub debug_strikes: usize,
    #[serde(default)]
    pub debug_entries: Vec<ZPowersDebugEntry>,
    #[serde(default)]
    pub mutated_files: Vec<String>,
    #[serde(default)]
    pub last_verification: Option<ZPowersVerificationReceipt>,
    #[serde(default)]
    pub reviews: Vec<ZPowersReviewReceipt>,
    #[serde(default)]
    pub walkthrough_recorded: bool,
    pub updated_at: DateTime<Utc>,
}

fn default_zpowers_schema_version() -> u8 {
    crate::constants::ZPOWERS_STATE_SCHEMA_VERSION
}

impl ZPowersState {
    pub fn new(session_id: impl Into<String>, mode: ZPowersMode) -> Self {
        Self {
            schema_version: crate::constants::ZPOWERS_STATE_SCHEMA_VERSION,
            session_id: session_id.into(),
            phase: ZPowersPhase::Idle,
            mode,
            spec_recorded: false,
            plan_recorded: false,
            fast_track_reason: None,
            debug_strikes: 0,
            debug_entries: Vec::new(),
            mutated_files: Vec::new(),
            last_verification: None,
            reviews: Vec::new(),
            walkthrough_recorded: false,
            updated_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersWorkspaceManifest {
    pub session_id: String,
    pub title: String,
    #[serde(default)]
    pub parent_session_id: Option<String>,
    pub workspace_dir: String,
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub phase: ZPowersPhase,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersArtifactDoc {
    pub name: String,
    pub rel_path: String,
    pub bytes: u64,
    pub updated_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersSessionView {
    pub session_id: String,
    pub workspace_rel_dir: String,
    pub materialized: bool,
    pub state: ZPowersState,
    pub docs: Vec<ZPowersArtifactDoc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZPowersActionRequest {
    pub action: ZPowersAction,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub hypothesis: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub stage: Option<ZPowersReviewStage>,
    #[serde(default)]
    pub verdict: Option<ZPowersReviewVerdict>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub findings: Vec<String>,
    #[serde(default)]
    pub files_changed: Vec<String>,
    #[serde(default)]
    pub verification: Vec<String>,
    #[serde(default)]
    pub next_steps: Vec<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub doc_name: Option<String>,
    #[serde(default)]
    pub dest_path: Option<String>,
    #[serde(default)]
    pub include_content: bool,
}

// ── Internal Research Vault Domain Types & Pure Deterministic Scoring ────────

/// Declarative volatility class controlling continuous exponential freshness decay (`exp(-ln2 * age / H)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResearchVolatility {
    Realtime,
    FastMoving,
    #[default]
    Evolving,
    Evergreen,
}

impl ResearchVolatility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Realtime => "realtime",
            Self::FastMoving => "fast_moving",
            Self::Evolving => "evolving",
            Self::Evergreen => "evergreen",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "realtime" | "live" | "breaking" | "minute" | "hourly" => Some(Self::Realtime),
            "fast_moving" | "fast" | "active" | "weekly" | "release" => Some(Self::FastMoving),
            "evolving" | "medium" | "standard" | "monthly" => Some(Self::Evolving),
            "evergreen" | "stable" | "archival" | "spec" | "paper" => Some(Self::Evergreen),
            _ => None,
        }
    }

    pub fn half_life_hours(self) -> f64 {
        match self {
            Self::Realtime => crate::RESEARCH_VAULT_HALF_LIFE_REALTIME_HOURS,
            Self::FastMoving => crate::RESEARCH_VAULT_HALF_LIFE_FAST_MOVING_HOURS,
            Self::Evolving => crate::RESEARCH_VAULT_HALF_LIFE_EVOLVING_HOURS,
            Self::Evergreen => crate::RESEARCH_VAULT_HALF_LIFE_EVERGREEN_HOURS,
        }
    }
}

/// Declarative source provenance tier mapped to base authority weights (zero hardcoded `if/else` chains).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResearchSourceTier {
    OfficialDocs,
    SourceRepo,
    PaperSpec,
    ReleaseNotes,
    TechBlog,
    News,
    Community,
    #[default]
    General,
}

impl ResearchSourceTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OfficialDocs => "official_docs",
            Self::SourceRepo => "source_repo",
            Self::PaperSpec => "paper_spec",
            Self::ReleaseNotes => "release_notes",
            Self::TechBlog => "tech_blog",
            Self::News => "news",
            Self::Community => "community",
            Self::General => "general",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "official_docs" | "docs" | "documentation" => Some(Self::OfficialDocs),
            "source_repo" | "repo" | "repository" | "github" => Some(Self::SourceRepo),
            "paper_spec" | "paper" | "spec" | "rfc" | "academic" => Some(Self::PaperSpec),
            "release_notes" | "changelog" | "releases" => Some(Self::ReleaseNotes),
            "tech_blog" | "blog" | "engineering" => Some(Self::TechBlog),
            "news" | "press" => Some(Self::News),
            "community" | "forum" | "discussion" => Some(Self::Community),
            "general" | "web" => Some(Self::General),
            _ => None,
        }
    }

    pub fn base_authority(self) -> f64 {
        match self {
            Self::OfficialDocs => 0.96,
            Self::SourceRepo => 0.93,
            Self::PaperSpec => 0.94,
            Self::ReleaseNotes => 0.90,
            Self::TechBlog => 0.76,
            Self::News => 0.70,
            Self::Community => 0.62,
            Self::General => 0.50,
        }
    }

    pub fn default_volatility(self) -> ResearchVolatility {
        match self {
            Self::News => ResearchVolatility::Realtime,
            Self::SourceRepo | Self::ReleaseNotes => ResearchVolatility::FastMoving,
            Self::OfficialDocs | Self::TechBlog | Self::Community | Self::General => {
                ResearchVolatility::Evolving
            }
            Self::PaperSpec => ResearchVolatility::Evergreen,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResearchFreshnessState {
    #[default]
    Fresh,
    Aging,
    Stale,
}

impl ResearchFreshnessState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Aging => "aging",
            Self::Stale => "stale",
        }
    }
}

/// Pure exponential freshness decay `exp(-ln(2) * age_hours / half_life_hours)` + deterministic tiering.
pub fn compute_research_freshness(
    last_verified_at: DateTime<Utc>,
    now: DateTime<Utc>,
    volatility: ResearchVolatility,
) -> (f64, ResearchFreshnessState) {
    let age_secs = (now - last_verified_at).num_seconds().max(0) as f64;
    let age_hours = age_secs / 3600.0;
    let half_life = volatility.half_life_hours().max(0.25);
    let score = (-(std::f64::consts::LN_2) * age_hours / half_life)
        .exp()
        .clamp(0.0, 1.0);
    let state = match (
        score >= crate::RESEARCH_VAULT_FRESH_MIN_SCORE,
        score >= crate::RESEARCH_VAULT_AGING_MIN_SCORE,
    ) {
        (true, _) => ResearchFreshnessState::Fresh,
        (false, true) => ResearchFreshnessState::Aging,
        (false, false) => ResearchFreshnessState::Stale,
    };
    (score, state)
}

/// Pure zero-regex structural content density algorithm in `[RESEARCH_VAULT_DENSITY_MIN, 1.0]`.
/// Measures observed information richness directly from extracted chunks (character volume,
/// heading diversity, and structured technical/data lines such as code fences, tables, and bullets)
/// with zero hardcoded domain lists.
pub fn compute_structural_content_density(chunks: &[WebResearchChunkInput]) -> f64 {
    if chunks.is_empty() {
        return crate::RESEARCH_VAULT_DEFAULT_TEXT_DENSITY;
    }
    let mut total_chars = 0usize;
    let mut headings = std::collections::BTreeSet::<&str>::new();
    let mut signal_lines = 0usize;

    for ch in chunks {
        total_chars = total_chars.saturating_add(ch.content.len());
        let h = ch.heading_path.trim();
        if !h.is_empty() {
            headings.insert(h);
        }
        for line in ch.content.lines() {
            let t = line.trim();
            let is_structured = t.starts_with("```")
                || t.starts_with("| ")
                || t.starts_with("- ")
                || t.starts_with("* ")
                || t.starts_with("# ")
                || t.starts_with("## ")
                || (t.len() > 2
                    && t.as_bytes()[0].is_ascii_digit()
                    && matches!(t.as_bytes().get(1), Some(b'.' | b')')));
            if is_structured {
                signal_lines = signal_lines.saturating_add(1);
            }
        }
    }

    let char_score = ((total_chars as f64) / crate::RESEARCH_VAULT_DENSITY_CHAR_NORM).clamp(0.0, 1.0);
    let heading_score = ((headings.len() as f64) / crate::RESEARCH_VAULT_DENSITY_HEADING_NORM).clamp(0.0, 1.0);
    let signal_score = ((signal_lines as f64) / crate::RESEARCH_VAULT_DENSITY_SIGNAL_NORM).clamp(0.0, 1.0);

    ((crate::RESEARCH_VAULT_DENSITY_WEIGHT_CHARS * char_score)
        + (crate::RESEARCH_VAULT_DENSITY_WEIGHT_HEADINGS * heading_score)
        + (crate::RESEARCH_VAULT_DENSITY_WEIGHT_SIGNALS * signal_score))
        .clamp(crate::RESEARCH_VAULT_DENSITY_MIN, 1.0)
}

/// Pure Laplace/Beta-Binomial posterior domain reputation learned dynamically from SQLite
/// historical telemetry (citations, pinned URLs, fetches, and failures) — zero hardcoded site lists.
pub fn compute_bayesian_domain_reputation(
    citations: i64,
    fetches: i64,
    fails: i64,
    pinned_count: i64,
) -> f64 {
    let pos = crate::RESEARCH_VAULT_BAYES_PRIOR_ALPHA
        + (citations.max(0) as f64)
        + (crate::RESEARCH_VAULT_BAYES_PIN_WEIGHT * pinned_count.max(0) as f64);
    let neg = crate::RESEARCH_VAULT_BAYES_PRIOR_BETA
        + (fetches.max(0) as f64)
        + (crate::RESEARCH_VAULT_BAYES_FAIL_WEIGHT * fails.max(0) as f64);
    (pos / (pos + neg).max(0.001)).clamp(0.0, 1.0)
}

/// Resolves an optional user-configured domain suffix override from `zenko.toml` (zero hardcoded domains).
pub fn resolve_domain_tier_override(
    domain: &str,
    overrides: &std::collections::BTreeMap<String, ResearchSourceTier>,
) -> Option<ResearchSourceTier> {
    let dom = domain.trim().to_ascii_lowercase();
    if dom.is_empty() || overrides.is_empty() {
        return None;
    }
    overrides
        .iter()
        .find(|(suffix, _)| {
            let s = suffix.trim().to_ascii_lowercase();
            !s.is_empty()
                && (dom == s
                    || (dom.len() > s.len()
                        && dom.ends_with(&s)
                        && dom.as_bytes()[dom.len() - s.len() - 1] == b'.'))
        })
        .map(|(_, &tier)| tier)
}

/// Pure arithmetic composite source value score in `[0.0, 1.0]` combining learned Bayesian
/// domain reputation, explicit/user-override tier authority, multi-engine consensus,
/// structural content density, citation lift, and failure decay.
#[allow(clippy::too_many_arguments)]
pub fn compute_research_source_value(
    tier: ResearchSourceTier,
    domain_reputation: f64,
    engine_consensus: usize,
    text_density: f64,
    citation_count: i64,
    fail_count: i64,
    fetch_count: i64,
    pinned: bool,
) -> f64 {
    let rep_term = domain_reputation.clamp(0.0, 1.0);
    let consensus_term = ((engine_consensus.max(1) as f64) / 3.0).clamp(0.0, 1.0);
    let density_term = text_density.clamp(0.0, 1.0);
    let cite_term = (((1.0 + citation_count.max(0) as f64).ln()) / 3.0).clamp(0.0, 1.0);
    let fail_ratio =
        (fail_count.max(0) as f64) / ((fetch_count.max(0) + fail_count.max(0) + 1) as f64);
    let raw = (crate::RESEARCH_VAULT_VALUE_WEIGHT_REPUTATION * rep_term)
        + (crate::RESEARCH_VAULT_VALUE_WEIGHT_TIER * tier.base_authority())
        + (crate::RESEARCH_VAULT_VALUE_WEIGHT_CONSENSUS * consensus_term)
        + (crate::RESEARCH_VAULT_VALUE_WEIGHT_DENSITY * density_term)
        + (crate::RESEARCH_VAULT_VALUE_WEIGHT_CITATIONS * cite_term)
        - (crate::RESEARCH_VAULT_VALUE_PENALTY_FAIL * fail_ratio);
    let pin_bonus = match pinned {
        true => crate::RESEARCH_VAULT_PIN_FLOOR_BONUS,
        false => 0.0,
    };
    (raw + pin_bonus).clamp(0.0, 1.0)
}

/// Blends normalized hybrid RRF rank score with declarative value and continuous freshness.
pub fn compute_research_recall_score(rrf_norm: f64, value_score: f64, freshness: f64) -> f64 {
    ((crate::RESEARCH_VAULT_SCORE_WEIGHT_RRF * rrf_norm.clamp(0.0, 1.0))
        + (crate::RESEARCH_VAULT_SCORE_WEIGHT_VALUE * value_score.clamp(0.0, 1.0))
        + (crate::RESEARCH_VAULT_SCORE_WEIGHT_FRESHNESS * freshness.clamp(0.0, 1.0)))
    .clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResearchClaimStatus {
    #[default]
    Active,
    Superseded,
    Disputed,
}

impl ResearchClaimStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Superseded => "superseded",
            Self::Disputed => "disputed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" | "current" | "verified" => Some(Self::Active),
            "superseded" | "outdated" | "replaced" => Some(Self::Superseded),
            "disputed" | "uncertain" | "conflicting" => Some(Self::Disputed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchClaim {
    #[serde(default)]
    pub id: String,
    pub statement: String,
    #[serde(default)]
    pub source_urls: Vec<String>,
    #[serde(default = "default_claim_confidence")]
    pub confidence: f64,
    #[serde(default = "Utc::now")]
    pub verified_at: DateTime<Utc>,
    #[serde(default)]
    pub status: ResearchClaimStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
}

fn default_claim_confidence() -> f64 {
    crate::RESEARCH_VAULT_DEFAULT_CLAIM_CONFIDENCE
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ResearchSourceRole {
    #[default]
    Primary,
    Benchmark,
    Changelog,
    Reference,
}

impl ResearchSourceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Benchmark => "benchmark",
            Self::Changelog => "changelog",
            Self::Reference => "reference",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "primary" | "main" | "official" => Some(Self::Primary),
            "benchmark" | "eval" | "metrics" => Some(Self::Benchmark),
            "changelog" | "releases" | "updates" => Some(Self::Changelog),
            "reference" | "secondary" | "supporting" => Some(Self::Reference),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchSourceInput {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub source_tier: Option<ResearchSourceTier>,
    #[serde(default)]
    pub role: ResearchSourceRole,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    #[serde(default)]
    pub content_sha256: Option<String>,
    #[serde(default)]
    pub http_status: Option<u16>,
    #[serde(default)]
    pub engine_consensus: Option<usize>,
    #[serde(default)]
    pub text_density: Option<f64>,
    #[serde(default)]
    pub chunks: Vec<WebResearchChunkInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchSourceRecord {
    pub canonical_url: String,
    pub raw_url: String,
    pub domain: String,
    pub title: String,
    pub source_tier: ResearchSourceTier,
    pub value_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    pub fetch_count: i64,
    pub fail_count: i64,
    pub citation_count: i64,
    pub pinned: bool,
    pub first_seen_at: DateTime<Utc>,
    pub last_verified_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_changed_at: Option<DateTime<Utc>>,
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<ResearchSourceRole>,
    pub freshness_score: f64,
    pub freshness_state: ResearchFreshnessState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchTopicRecord {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub category: String,
    pub volatility: ResearchVolatility,
    pub summary: String,
    #[serde(default)]
    pub claims: Vec<ResearchClaim>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub pinned: bool,
    pub value_score: f64,
    pub access_count: i64,
    pub revision_count: i64,
    pub last_verified_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub archived: bool,
    pub freshness_score: f64,
    pub freshness_state: ResearchFreshnessState,
    pub source_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchRevisionRecord {
    pub id: String,
    pub topic_id: String,
    pub revision_num: i64,
    pub trigger: String,
    pub delta_summary: String,
    #[serde(default)]
    pub added_urls: Vec<String>,
    #[serde(default)]
    pub changed_urls: Vec<String>,
    #[serde(default)]
    pub superseded_claims: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchTopicDetail {
    pub topic: ResearchTopicRecord,
    pub sources: Vec<ResearchSourceRecord>,
    pub revisions: Vec<ResearchRevisionRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dossier_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchTopicUpsertInput {
    #[serde(default)]
    pub slug: Option<String>,
    pub title: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub volatility: Option<ResearchVolatility>,
    pub summary: String,
    #[serde(default)]
    pub claims: Vec<ResearchClaim>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sources: Vec<ResearchSourceInput>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub trigger: Option<String>,
    #[serde(default)]
    pub delta_summary: Option<String>,
    #[serde(default)]
    pub supersede_claim_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchVaultHit {
    pub topic_id: String,
    pub slug: String,
    pub title: String,
    pub category: String,
    pub volatility: ResearchVolatility,
    pub freshness_score: f64,
    pub freshness_state: ResearchFreshnessState,
    pub last_verified_at: DateTime<Utc>,
    pub summary: String,
    pub matched_excerpt: String,
    #[serde(default)]
    pub matched_urls: Vec<String>,
    pub score: f64,
    pub rrf_score: f64,
    pub value_score: f64,
    pub pinned: bool,
    pub claims_count: usize,
    pub sources_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResearchVaultStats {
    pub topics_active: u64,
    pub topics_archived: u64,
    pub topics_pinned: u64,
    pub topics_fresh: u64,
    pub topics_aging: u64,
    pub topics_stale: u64,
    pub sources_active: u64,
    pub sources_pinned: u64,
    pub sources_dead: u64,
    pub chunks_total: u64,
    pub vectors_total: u64,
    pub revisions_total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchRefreshStatus {
    NotModified,
    UnchangedHash,
    Updated,
    Failed,
}

impl ResearchRefreshStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotModified => "not_modified",
            Self::UnchangedHash => "unchanged_hash",
            Self::Updated => "updated",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchRefreshSourceOutcome {
    pub canonical_url: String,
    pub title: String,
    pub status: ResearchRefreshStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    pub changed_chunks: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_excerpt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchRefreshReport {
    pub topic_slug: String,
    pub refreshed_at: DateTime<Utc>,
    pub checked_sources: usize,
    pub not_modified: usize,
    pub unchanged_hash: usize,
    pub updated_sources: usize,
    pub failed_sources: usize,
    pub outcomes: Vec<ResearchRefreshSourceOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchVaultBundle {
    pub schema_version: u32,
    pub exported_at: DateTime<Utc>,
    pub topics: Vec<ResearchTopicDetail>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchVaultAction {
    Recall,
    Get,
    List,
    Stats,
    Upsert,
    Update,
    AddSource,
    Pin,
    Refresh,
    Merge,
    Archive,
    DeleteTopic,
    DeleteSource,
    PruneStale,
    Export,
    Import,
    Diff,
    Watch,
}

impl ResearchVaultAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "recall" | "search" | "query" => Some(Self::Recall),
            "get" | "read" | "inspect" | "show" => Some(Self::Get),
            "list" | "ls" | "browse" => Some(Self::List),
            "stats" | "status" => Some(Self::Stats),
            "upsert" | "save" | "create" => Some(Self::Upsert),
            "update" | "patch" | "edit" => Some(Self::Update),
            "add_source" | "save_url" | "stage_url" => Some(Self::AddSource),
            "pin" | "unpin" => Some(Self::Pin),
            "refresh" | "verify" | "reverify" => Some(Self::Refresh),
            "merge" | "dedup" => Some(Self::Merge),
            "archive" | "unarchive" => Some(Self::Archive),
            "delete_topic" | "delete" | "remove" => Some(Self::DeleteTopic),
            "delete_source" | "remove_source" => Some(Self::DeleteSource),
            "prune_stale" | "prune" | "cleanup" => Some(Self::PruneStale),
            "export" => Some(Self::Export),
            "import" => Some(Self::Import),
            "diff" | "page_diff" | "changes" => Some(Self::Diff),
            "watch" | "watches" | "monitor" => Some(Self::Watch),
            _ => None,
        }
    }
}

/// Closed-loop outcome utility telemetry for any unified `zenko://` context URI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextOutcomeRecord {
    pub uri: String,
    pub recalls: u64,
    pub turns_succeeded: u64,
    pub turns_with_friction: u64,
    pub total_tool_errors: u64,
    pub utility_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_recalled_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

/// Deterministic recovery strategy escalation for Zenko's Adaptive Loop Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryStrategy {
    #[default]
    DirectFix,
    WidenContext,
    DecomposeAndVerify,
}

impl RecoveryStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DirectFix => "direct_fix",
            Self::WidenContext => "widen_context",
            Self::DecomposeAndVerify => "decompose_and_verify",
        }
    }

    pub fn guidance(self) -> &'static str {
        match self {
            Self::DirectFix => "Address the exact diagnostic error directly and re-run the failing check.",
            Self::WidenContext => "Same error signature repeated. Stop repeating the same patch; inspect surrounding definitions/callers (`read_file` / `lsp_tool`) or linked `zenko://` context before editing again.",
            Self::DecomposeAndVerify => "Repeated failures on this target. Decompose into one minimal isolated edit, verify with a focused check, or consider rewinding to the last clean checkpoint.",
        }
    }
}

/// Typed stage kind inside a declarative Zenko DAG Workflow (`zenko://workflows/<slug>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStageKind {
    /// Runs a safe argv-only command directly (zero LLM tokens).
    #[default]
    Deterministic,
    /// Executes a bounded LLM loop scoped to this stage's prompt, optional skill & allowed tools.
    AgentLoop,
    /// Executes independent argv-only commands concurrently and merges bounded outputs (zero LLM tokens).
    ParallelFanOut,
    /// Runs a deterministic argv check; on failure, feeds ASI back into `on_fail_stage` up to `max_retries`.
    VerifyGate,
}

impl WorkflowStageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deterministic => "deterministic",
            Self::AgentLoop => "agent_loop",
            Self::ParallelFanOut => "parallel_fan_out",
            Self::VerifyGate => "verify_gate",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deterministic" | "command" | "cmd" => Some(Self::Deterministic),
            "agent_loop" | "agent" | "llm" => Some(Self::AgentLoop),
            "parallel_fan_out" | "fan_out" | "parallel" => Some(Self::ParallelFanOut),
            "verify_gate" | "verify" | "gate" => Some(Self::VerifyGate),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStatus {
    #[default]
    Active,
    Draft,
    Archived,
}

impl WorkflowStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Draft => "draft",
            Self::Archived => "archived",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "draft" | "proposed" => Self::Draft,
            "archived" | "retired" => Self::Archived,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowSource {
    #[default]
    Builtin,
    Global,
    Workspace,
}

impl WorkflowSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Global => "global",
            Self::Workspace => "workspace",
        }
    }
}

/// Pure deterministic, zero-regex POSIX quote-aware argv tokenizer for workflow commands.
pub fn split_argv_deterministic(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        match (in_single, in_double, ch) {
            (true, _, '\'') => in_single = false,
            (true, _, c) => {
                cur.push(c);
                has_token = true;
            }
            (false, true, '"') => in_double = false,
            (false, true, '\\') => escaped = true,
            (false, true, c) => {
                cur.push(c);
                has_token = true;
            }
            (false, false, '\'') => {
                in_single = true;
                has_token = true;
            }
            (false, false, '"') => {
                in_double = true;
                has_token = true;
            }
            (false, false, '\\') => escaped = true,
            (false, false, c) if c.is_ascii_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            (false, false, c) => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

/// Normalizes a workflow argv vector: if a caller supplied a single whitespace-delimited command
/// string (`["echo wf_ok"]`) whose value is not a literal existing path, tokenizes it cleanly into
/// argv tokens (`["echo", "wf_ok"]`) so ExecPolicy and `Command::new` both see the real executable.
pub fn normalize_workflow_command_argv(raw: Vec<String>) -> Vec<String> {
    if raw.len() == 1 {
        let trimmed = raw[0].trim();
        if trimmed.chars().any(|c| c.is_ascii_whitespace())
            && !std::path::Path::new(trimmed).exists()
        {
            return split_argv_deterministic(trimmed);
        }
    }
    raw.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn deserialize_command_argv<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StrOrSeq {
        One(String),
        Many(Vec<String>),
    }
    let val = Option::<StrOrSeq>::deserialize(deserializer)?;
    Ok(match val {
        None => Vec::new(),
        Some(StrOrSeq::One(s)) => split_argv_deterministic(s.trim()),
        Some(StrOrSeq::Many(v)) => normalize_workflow_command_argv(v),
    })
}

fn deserialize_parallel_commands_argv<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum CmdItem {
        One(String),
        Many(Vec<String>),
    }
    let items = Option::<Vec<CmdItem>>::deserialize(deserializer)?.unwrap_or_default();
    Ok(items
        .into_iter()
        .map(|item| match item {
            CmdItem::One(s) => split_argv_deterministic(s.trim()),
            CmdItem::Many(v) => normalize_workflow_command_argv(v),
        })
        .filter(|argv| !argv.is_empty())
        .collect())
}

/// One typed node inside a declarative Zenko Workflow DAG.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStage {
    #[serde(alias = "step_id")]
    pub id: String,
    #[serde(default, alias = "name")]
    pub title: String,
    #[serde(default)]
    pub kind: WorkflowStageKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_command_argv"
    )]
    pub command: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_parallel_commands_argv"
    )]
    pub parallel_commands: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_slug: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<u32>,
    /// Optional cognitive model tier (`fast` | `lead` | `plan` | `advisor`) routed dynamically to configured slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_tier: Option<ModelRoutingRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fail_stage: Option<String>,
    #[serde(default)]
    pub max_retries: u32,
}

/// Declarative, reusable, git-portable multi-stage DAG Workflow (`zenko://workflows/<slug>`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowSpec {
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub status: WorkflowStatus,
    #[serde(default)]
    pub source: WorkflowSource,
    #[serde(default)]
    pub author: SkillAuthor,
    /// Capture a Shadow-Git / ContentBlobs workspace checkpoint before executing mutating `agent_loop` stages.
    #[serde(default)]
    pub auto_checkpoint: bool,
    /// Automatically restore the captured checkpoint if a workflow terminates with `Failed`.
    #[serde(default)]
    pub rollback_on_failure: bool,
    pub stages: Vec<WorkflowStage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowRunStatus {
    #[default]
    Succeeded,
    Failed,
    Cancelled,
}

impl WorkflowRunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "failed" | "error" => Self::Failed,
            "cancelled" | "canceled" => Self::Cancelled,
            _ => Self::Succeeded,
        }
    }
}

/// Execution telemetry for a single stage inside a `WorkflowRunRecord`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStageOutcome {
    pub stage_id: String,
    pub kind: WorkflowStageKind,
    pub succeeded: bool,
    pub attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub output_excerpt: String,
}

/// Persisted execution record for one declarative workflow run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRunRecord {
    pub id: String,
    pub workflow_slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub workspace_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_override: Option<String>,
    pub status: WorkflowRunStatus,
    pub total_retries: u32,
    pub duration_ms: u64,
    pub stage_outcomes: Vec<WorkflowStageOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumed_from_run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Aggregated closed-loop telemetry per workflow slug.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkflowTelemetry {
    pub slug: String,
    pub total_runs: u64,
    pub passed_runs: u64,
    pub failed_runs: u64,
    pub total_retries: u64,
    pub avg_duration_ms: u64,
    pub pass_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub recommended_count: u64,
    #[serde(default)]
    pub adopted_count: u64,
    #[serde(default)]
    pub adoption_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_recommended_at: Option<DateTime<Utc>>,
}

/// Persisted cross-session recurring trajectory observed by Zenko's zero-LLM AWM Workflow Miner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowTrajectoryRecord {
    pub signature: String,
    pub repo_scope: String,
    pub label: String,
    pub verify_argv: Vec<String>,
    pub tool_subset: Vec<String>,
    pub sample_sessions: Vec<String>,
    pub occurrences: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted_slug: Option<String>,
    pub last_seen_at: DateTime<Utc>,
}

/// Version snapshot metadata stored under `workflows/.history/` before mutating a workflow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowVersionSnapshot {
    pub id: String,
    pub slug: String,
    pub reason: String,
    pub bytes: u64,
    pub created_at: DateTime<Utc>,
}

/// Surgical partial patch payload for `workflow_tool(action="patch")` and `PATCH /api/workflows/{slug}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkflowPatchSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggers: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_triggers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_triggers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<WorkflowStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_checkpoint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_on_failure: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upsert_stages: Vec<WorkflowStage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_stage_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowAction {
    List,
    Get,
    Create,
    Patch,
    Approve,
    Archive,
    Delete,
    Run,
    History,
    Snapshots,
    Rollback,
    Validate,
}

impl WorkflowAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list" | "ls" => Some(Self::List),
            "get" | "show" | "inspect" | "view" => Some(Self::Get),
            "create" | "save" | "upsert" => Some(Self::Create),
            "patch" | "edit" | "update" => Some(Self::Patch),
            "approve" | "activate" => Some(Self::Approve),
            "archive" | "disable" | "pause" => Some(Self::Archive),
            "delete" | "remove" => Some(Self::Delete),
            "run" | "execute" | "trigger" => Some(Self::Run),
            "history" | "runs" => Some(Self::History),
            "snapshots" | "versions" => Some(Self::Snapshots),
            "rollback" | "restore" => Some(Self::Rollback),
            "validate" | "check" => Some(Self::Validate),
            _ => None,
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(
            self,
            Self::Create
                | Self::Patch
                | Self::Approve
                | Self::Archive
                | Self::Delete
                | Self::Rollback
                | Self::Run
        )
    }
}

/// Returns `true` when `workflow_tool` arguments request a mutating or execution action.
pub fn is_workflow_tool_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(WorkflowAction::parse)
        .map(WorkflowAction::is_mutating)
        .unwrap_or(true)
}

/// Single turn empirical telemetry sample fed into Zenko's Universal Model Booster ledger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelTurnObservation {
    pub provider_kind: String,
    pub model_id: String,
    pub task_kind: String,
    pub passed: bool,
    pub tool_calls: u64,
    pub tool_errors: u64,
    pub json_coercions: u64,
    pub adaptive_retries: u64,
    pub escalations: u64,
}

/// Aggregated empirical reliability metrics per `(provider_kind, model_id, task_kind)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelReliabilityRecord {
    pub provider_kind: String,
    pub model_id: String,
    pub task_kind: String,
    pub turns_total: u64,
    pub turns_passed: u64,
    pub tool_calls: u64,
    pub tool_errors: u64,
    pub json_coercions: u64,
    pub adaptive_retries: u64,
    pub escalations: u64,
    pub pass_rate: f64,
    pub tool_error_rate: f64,
    pub coercion_rate: f64,
    pub reliability_score: f64,
    pub high_friction: bool,
    pub updated_at: DateTime<Utc>,
}

/// One replayed `Case` / `Feedback` retrieval benchmark result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalCaseReplayItem {
    pub case_id: String,
    pub title: String,
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_rank: Option<usize>,
    pub recall_at_k: bool,
    pub reciprocal_rank: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_hit_uri: Option<String>,
    pub elapsed_ms: u64,
}

/// Skill health regression or high-friction entry surfaced by the offline eval harness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalSkillRegressionItem {
    pub slug: String,
    pub health: SkillHealthStatus,
    pub friction_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_friction_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<f64>,
    pub loaded_count: u64,
}

/// Per-workflow pass-rate trend comparing earlier vs recent recorded executions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalWorkflowDeltaItem {
    pub slug: String,
    pub total_runs: u64,
    pub pass_rate: f64,
    pub recent_pass_rate: f64,
    pub delta: f64,
    pub avg_duration_ms: u64,
    pub total_retries: u64,
}

/// Comprehensive zero-LLM deterministic Self-Improvement Benchmark & Regression Scorecard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfImprovementEvalReport {
    pub generated_at: DateTime<Utc>,
    pub workspace_dir: String,
    pub elapsed_ms: u64,
    pub grade: String,
    pub composite_score: f64,
    pub retrieval_top_k: usize,
    pub cases_evaluated: usize,
    pub retrieval_recall_at_k: f64,
    pub retrieval_mrr: f64,
    pub tracked_outcome_uris: usize,
    pub avg_context_utility: f64,
    pub low_utility_uris: usize,
    pub skills_evaluated: usize,
    pub regressed_skills: Vec<EvalSkillRegressionItem>,
    pub workflows_evaluated: usize,
    pub workflow_overall_pass_rate: f64,
    pub workflow_pass_rate_delta: f64,
    pub workflow_deltas: Vec<EvalWorkflowDeltaItem>,
    pub models_tracked: usize,
    pub high_friction_models: usize,
    pub avg_model_reliability: f64,
    pub case_replays: Vec<EvalCaseReplayItem>,
    pub recommendations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_overlap: Option<SkillOverlapReport>,
    #[serde(default)]
    pub skill_lift_summaries: Vec<SkillLiftSummary>,
    #[serde(default)]
    pub trigger_replay_reports: Vec<SkillTriggerReplayReport>,
}

/// Level-2 subfile (`references/...`, `scripts/...`, `evals.json`, `sources.json`) preserved in Capability Packs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPackSubfile {
    pub path: String,
    pub content: String,
}

/// Portable, secret-scrubbed procedural skill inside a `.zenko-pack.json` bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPackSkill {
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub name: String,
    pub description: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subfiles: Vec<CapabilityPackSubfile>,
}

/// Portable, secret-scrubbed OKF concept inside a `.zenko-pack.json` bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPackOkfConcept {
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<String>,
    pub doc_type: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub status: OkfDocStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    pub body: String,
}

/// Portable cross-store `zenko://` context graph edge bundled inside a Capability Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPackRelation {
    pub from_uri: String,
    pub to_uri: String,
    pub kind: ContextRelationKind,
    #[serde(default)]
    pub reason: String,
    #[serde(default = "default_pack_rel_weight")]
    pub weight: f64,
}

fn default_pack_rel_weight() -> f64 {
    1.0
}

/// Versioned, secret-scrubbed Cross-Workspace Portable Capability Pack (`.zenko-pack.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPack {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub exported_at: DateTime<Utc>,
    pub zenko_version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workflows: Vec<WorkflowSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<CapabilityPackSkill>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub okf_concepts: Vec<CapabilityPackOkfConcept>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research_bundle: Option<ResearchVaultBundle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<CapabilityPackRelation>,
}

/// Optional filters controlling which items are included when exporting a Capability Pack.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapabilityPackExportRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub workflow_slugs: Vec<String>,
    #[serde(default)]
    pub skill_slugs: Vec<String>,
    #[serde(default)]
    pub okf_slugs: Vec<String>,
    #[serde(default)]
    pub research_slugs: Vec<String>,
    #[serde(default)]
    pub include_builtins: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPackRejectedItem {
    pub kind: String,
    pub slug: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapabilityPackImportReport {
    pub pack_name: String,
    pub imported_workflows: usize,
    pub imported_skills: usize,
    pub imported_okf: usize,
    pub imported_research_topics: usize,
    pub imported_relations: usize,
    pub staged_as_draft: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<CapabilityPackRejectedItem>,
}

// ── Host Environment Registry (`zenko://host/`), Semantic Directory Bookmarks & App-Task Patterns ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostAppCategory {
    Music,
    ImageViewer,
    Video,
    Browser,
    Editor,
    Terminal,
    FileManager,
    Document,
    Communication,
    Graphics,
    Utility,
    #[default]
    Other,
}

impl HostAppCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::ImageViewer => "image_viewer",
            Self::Video => "video",
            Self::Browser => "browser",
            Self::Editor => "editor",
            Self::Terminal => "terminal",
            Self::FileManager => "file_manager",
            Self::Document => "document",
            Self::Communication => "communication",
            Self::Graphics => "graphics",
            Self::Utility => "utility",
            Self::Other => "other",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "music" | "audio" | "player" | "music_player" => Self::Music,
            "image_viewer" | "image" | "images" | "photo" | "photos" | "viewer" => Self::ImageViewer,
            "video" | "videos" | "movie" | "media" => Self::Video,
            "browser" | "web" | "web_browser" => Self::Browser,
            "editor" | "ide" | "code" | "text_editor" => Self::Editor,
            "terminal" | "shell" | "console" => Self::Terminal,
            "file_manager" | "files" | "explorer" => Self::FileManager,
            "document" | "documents" | "pdf" | "office" => Self::Document,
            "communication" | "chat" | "mail" | "email" => Self::Communication,
            "graphics" | "design" | "paint" => Self::Graphics,
            "utility" | "system" | "tools" => Self::Utility,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostDirTrustTier {
    ReadOnly,
    #[default]
    ReadWrite,
    AskBeforeWrite,
}

impl HostDirTrustTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::ReadWrite => "read_write",
            Self::AskBeforeWrite => "ask_before_write",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "read_only" | "readonly" | "ro" => Self::ReadOnly,
            "ask_before_write" | "ask" | "prompt" => Self::AskBeforeWrite,
            _ => Self::ReadWrite,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostDirSource {
    #[default]
    Xdg,
    User,
    Learned,
    Workspace,
}

impl HostDirSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xdg => "xdg",
            Self::User => "user",
            Self::Learned => "learned",
            Self::Workspace => "workspace",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "user" | "manual" | "pinned" => Self::User,
            "learned" | "auto" => Self::Learned,
            "workspace" | "repo" => Self::Workspace,
            _ => Self::Xdg,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostToolchain {
    pub name: String,
    pub category: String,
    pub path: String,
}

/// Deterministic machine-local fingerprint stored in SQLite (`host_profile`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostProfile {
    pub os: String,
    pub distro: String,
    pub kernel: String,
    pub arch: String,
    pub desktop_env: String,
    pub display_server: String,
    pub audio_stack: String,
    pub shell: String,
    pub package_manager: String,
    pub cpu_cores: u32,
    pub total_ram_mb: u64,
    pub gpu_summary: String,
    pub clipboard_tool: String,
    pub media_controller: String,
    #[serde(default)]
    pub toolchains: Vec<HostToolchain>,
    pub probed_at: DateTime<Utc>,
}

impl Default for HostProfile {
    fn default() -> Self {
        Self {
            os: std::env::consts::OS.to_string(),
            distro: String::new(),
            kernel: String::new(),
            arch: std::env::consts::ARCH.to_string(),
            desktop_env: String::new(),
            display_server: String::new(),
            audio_stack: String::new(),
            shell: String::new(),
            package_manager: String::new(),
            cpu_cores: 0,
            total_ram_mb: 0,
            gpu_summary: String::new(),
            clipboard_tool: String::new(),
            media_controller: String::new(),
            toolchains: Vec::new(),
            probed_at: Utc::now(),
        }
    }
}

/// Discovered or user-pinned desktop/CLI application on this host (`zenko://host/apps/<id>`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostApp {
    pub id: String,
    pub name: String,
    pub category: HostAppCategory,
    #[serde(default)]
    pub exec_argv: Vec<String>,
    #[serde(default)]
    pub mime_types: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub companion_clis: Vec<String>,
    pub is_gui: bool,
    pub is_default: bool,
    pub pinned: bool,
    pub source: String,
    pub use_count: u64,
    pub verified: bool,
    pub verified_at: DateTime<Utc>,
}

/// Semantic user/system directory bookmark (`zenko://host/dirs/<alias>`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostDirBookmark {
    pub alias: String,
    pub path: String,
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub trust_tier: HostDirTrustTier,
    pub source: HostDirSource,
    #[serde(default)]
    pub description: String,
    pub use_count: u64,
    pub exists: bool,
    pub verified_at: DateTime<Utc>,
}

/// Learned or user-defined mapping from a recurring app/folder user intent to a verified launch template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostAppPattern {
    pub intent_key: String,
    pub label: String,
    pub target_kind: String,
    pub app_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir_alias: Option<String>,
    #[serde(default)]
    pub command_template: Vec<String>,
    #[serde(default)]
    pub notes: String,
    pub detach_gui: bool,
    pub success_count: u64,
    pub fail_count: u64,
    pub last_used_at: DateTime<Utc>,
}

/// Combined view returned by `host.snapshot` / `GET /api/host` / `zenko host`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSnapshot {
    pub profile: Option<HostProfile>,
    pub apps: Vec<HostApp>,
    pub dirs: Vec<HostDirBookmark>,
    pub patterns: Vec<HostAppPattern>,
    pub total_apps: usize,
    pub total_dirs: usize,
    pub total_patterns: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostDesktopOpenRequest {
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub intent: Option<String>,
    #[serde(default)]
    pub dir_alias: Option<String>,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default = "default_detach_true")]
    pub detach: bool,
}

fn default_detach_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostDesktopOpenOutcome {
    pub launched: bool,
    pub resolved_app: String,
    pub resolved_argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub detached: bool,
    pub pattern_recorded: bool,
    pub message: String,
}

// ─── Zenko Shield — Harness Security & Hygiene Audit Types ────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

impl AuditSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Info => "info",
        }
    }

    pub fn penalty(self) -> u8 {
        match self {
            Self::Critical => crate::constants::AUDIT_PENALTY_CRITICAL,
            Self::High => crate::constants::AUDIT_PENALTY_HIGH,
            Self::Medium => crate::constants::AUDIT_PENALTY_MEDIUM,
            Self::Low => crate::constants::AUDIT_PENALTY_LOW,
            Self::Info => 0,
        }
    }

    /// Numeric severity rank (`4` = Critical .. `0` = Info) for `--fail-on` threshold comparisons.
    pub fn rank(self) -> u8 {
        match self {
            Self::Critical => 4,
            Self::High => 3,
            Self::Medium => 2,
            Self::Low => 1,
            Self::Info => 0,
        }
    }

    pub fn parse_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "critical" | "crit" => Some(Self::Critical),
            "high" => Some(Self::High),
            "medium" | "med" | "warn" => Some(Self::Medium),
            "low" => Some(Self::Low),
            "info" => Some(Self::Info),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditCategory {
    Policy,
    Secrets,
    Network,
    Mcp,
    Hooks,
    Skills,
    Prompts,
    Workspace,
}

impl AuditCategory {
    pub const ALL: &'static [Self] = &[
        Self::Policy,
        Self::Secrets,
        Self::Network,
        Self::Mcp,
        Self::Hooks,
        Self::Skills,
        Self::Prompts,
        Self::Workspace,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Policy => "policy",
            Self::Secrets => "secrets",
            Self::Network => "network",
            Self::Mcp => "mcp",
            Self::Hooks => "hooks",
            Self::Skills => "skills",
            Self::Prompts => "prompts",
            Self::Workspace => "workspace",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Policy => "ExecPolicy & Sandbox",
            Self::Secrets => "Vault & Secrets",
            Self::Network => "Network & Auth",
            Self::Mcp => "MCP Servers",
            Self::Hooks => "Lifecycle Hooks",
            Self::Skills => "Skills Integrity",
            Self::Prompts => "Prompt Docs",
            Self::Workspace => "Workspace Hygiene",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditFinding {
    pub id: String,
    pub category: AuditCategory,
    pub severity: AuditSeverity,
    pub title: String,
    pub detail: String,
    pub location: String,
    pub remediation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditCategoryScore {
    pub category: AuditCategory,
    pub label: String,
    pub score: u8,
    pub checks_run: usize,
    pub findings_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highest_severity: Option<AuditSeverity>,
}

/// Complete deterministic zero-LLM Zenko Shield security & harness-health scorecard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessAuditReport {
    pub generated_at: DateTime<Utc>,
    pub workspace_dir: String,
    pub config_path: String,
    pub elapsed_ms: u64,
    pub score: u8,
    pub grade: String,
    pub checks_run: usize,
    pub critical_count: usize,
    pub high_count: usize,
    pub medium_count: usize,
    pub low_count: usize,
    pub info_count: usize,
    pub categories: Vec<AuditCategoryScore>,
    pub findings: Vec<AuditFinding>,
    pub passed_checks: Vec<String>,
}

/// Declarative output serialization formats supported by `zenko audit` and `/api/audit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutputFormat {
    #[default]
    Text,
    Json,
    Sarif,
}

impl AuditOutputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => crate::constants::AUDIT_FORMAT_TEXT,
            Self::Json => crate::constants::AUDIT_FORMAT_JSON,
            Self::Sarif => crate::constants::AUDIT_FORMAT_SARIF,
        }
    }

    pub fn parse_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "text" | "plain" | "pretty" => Some(Self::Text),
            "json" => Some(Self::Json),
            "sarif" | "sarif2" | "sarif2.1" | "sarif-2.1.0" => Some(Self::Sarif),
            _ => None,
        }
    }
}

// ─── Hook Profiles & Native Rust Quality-Gate Hooks ───────────────────────────

/// Runtime strictness profile governing built-in quality-gate hooks and custom lifecycle hooks.
/// Overridable at runtime via `ZENKO_HOOK_PROFILE=minimal|standard|strict` without editing config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HookProfile {
    /// Only critical safety guards (e.g. secret-leak pre-write guard) + minimal custom hooks.
    Minimal,
    /// Balanced default: secret guard + zero-subprocess post-edit & stop diff hygiene checks.
    #[default]
    Standard,
    /// Full engineering rigor: all Standard checks + debounced post-edit stack checks (`cargo check`/`tsc`/`go vet`/`ruff`).
    Strict,
}

impl HookProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Standard => "standard",
            Self::Strict => "strict",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Minimal => 0,
            Self::Standard => 1,
            Self::Strict => 2,
        }
    }

    pub fn allows(self, min_profile: Self) -> bool {
        self.rank() >= min_profile.rank()
    }

    pub fn parse_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "minimal" | "min" | "low" => Some(Self::Minimal),
            "standard" | "std" | "default" | "balanced" => Some(Self::Standard),
            "strict" | "high" | "max" | "full" => Some(Self::Strict),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinHookRuntimeStatus {
    pub id: String,
    pub event: String,
    pub min_profile: HookProfile,
    pub blocking: bool,
    pub active: bool,
    pub disabled: bool,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookProfileStatus {
    pub configured_profile: HookProfile,
    pub effective_profile: HookProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_profile_override: Option<HookProfile>,
    pub disabled_hooks: Vec<String>,
    pub env_disabled_hooks: Vec<String>,
    pub builtin_hooks: Vec<BuiltinHookRuntimeStatus>,
    pub custom_hooks_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HookProfileUpdateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<HookProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_hooks: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_hook: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_hook: Option<String>,
}

// ─── Instinct Evolution (Micro-Skills -> Confidence Decay -> Draft Skill) ─────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredInstinct {
    pub id: String,
    pub fact: String,
    pub domain: String,
    pub confidence: f64,
    pub age_days: i64,
    pub corroborations: u32,
    pub contradictions: u32,
    pub eligible_for_evolution: bool,
    pub decayed_for_retirement: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvolvedInstinctCluster {
    pub domain: String,
    pub proposed_slug: String,
    pub avg_confidence: f64,
    pub member_ids: Vec<String>,
    pub member_facts: Vec<String>,
    pub triggers: Vec<String>,
    pub drafted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstinctEvolutionReport {
    pub repo_scope: String,
    pub dry_run: bool,
    pub instincts_evaluated: usize,
    pub high_confidence_count: usize,
    pub retired_by_decay: usize,
    pub drafts_created: usize,
    pub clusters: Vec<EvolvedInstinctCluster>,
    pub scored_instincts: Vec<ScoredInstinct>,
}

// ─── Stack-Aware Curated Starter Capability Packs ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarterPackSummary {
    pub id: String,
    pub name: String,
    pub stack_tag: String,
    pub tagline: String,
    pub description: String,
    pub recommended: bool,
    #[serde(default)]
    pub auto_active: bool,
    #[serde(default)]
    pub matched_markers: Vec<String>,
    #[serde(default)]
    pub skill_slugs: Vec<String>,
    #[serde(default)]
    pub workflow_slugs: Vec<String>,
    pub already_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarterPackRecommendationReport {
    pub workspace_dir: String,
    #[serde(default)]
    pub detected_stacks: Vec<String>,
    pub packs: Vec<StarterPackSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StarterPackInstallRequest {
    pub pack_id: String,
    #[serde(default)]
    pub skills_only: bool,
    #[serde(default)]
    pub workflows_only: bool,
    #[serde(default)]
    pub workspace_scope: bool,
    #[serde(default)]
    pub activate: bool,
}

// ─── Autonomous Compound Skill Security & MCP Tool-Poisoning Guard ────────────

/// Deterministic security gate verdict returned for compound skills and MCP tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityVerdict {
    Safe,
    Caution,
    Block,
}

impl SecurityVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Caution => "caution",
            Self::Block => "block",
        }
    }

    pub fn is_blocked(self) -> bool {
        matches!(self, Self::Block)
    }
}

/// Declarative vulnerability categories for compound skill static/taint/LP analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSecurityCategory {
    UnicodeStealth,
    TaintExfiltration,
    ObfuscationStealth,
    AntiRefusalOverride,
    MemoryPoisoning,
    LeastPrivilege,
    TriggerAbuse,
    SecretExposure,
    ResourceBound,
}

impl SkillSecurityCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnicodeStealth => "unicode_stealth",
            Self::TaintExfiltration => "taint_exfiltration",
            Self::ObfuscationStealth => "obfuscation_stealth",
            Self::AntiRefusalOverride => "anti_refusal_override",
            Self::MemoryPoisoning => "memory_poisoning",
            Self::LeastPrivilege => "least_privilege",
            Self::TriggerAbuse => "trigger_abuse",
            Self::SecretExposure => "secret_exposure",
            Self::ResourceBound => "resource_bound",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSecurityFinding {
    pub rule_id: String,
    pub category: SkillSecurityCategory,
    pub severity: AuditSeverity,
    pub location: String,
    pub title: String,
    pub detail: String,
    pub remediation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSecurityReport {
    pub slug: String,
    pub score: u8,
    pub verdict: SecurityVerdict,
    pub scanned_files: usize,
    pub findings: Vec<SkillSecurityFinding>,
}

/// MCP tool-poisoning & schema integrity risk taxonomy (`TP1`–`TP4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpPoisonKind {
    HiddenInstruction,
    UnicodeDeception,
    ParamSchemaInjection,
    SchemaRugPull,
}

impl McpPoisonKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HiddenInstruction => "tp1_hidden_instruction",
            Self::UnicodeDeception => "tp2_unicode_deception",
            Self::ParamSchemaInjection => "tp3_param_schema_injection",
            Self::SchemaRugPull => "tp4_schema_rug_pull",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolSecurityFinding {
    pub code: String,
    pub kind: McpPoisonKind,
    pub severity: AuditSeverity,
    pub server: String,
    pub tool: String,
    pub field_path: String,
    pub detail: String,
}

/// Persisted canonical SHA-256 fingerprint & quarantine state for an external MCP tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolPinRecord {
    pub server_name: String,
    pub tool_name: String,
    pub schema_sha256: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    #[serde(default)]
    pub quarantined: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarantine_reason: Option<String>,
}

// ─── Tier-2 Semantic Overlap & Intra-Skill Redundancy Reports ─────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillOverlapRecommendation {
    Distinct,
    ReviewOverlap,
    MergeIntoExisting,
}

impl SkillOverlapRecommendation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Distinct => "distinct",
            Self::ReviewOverlap => "review_overlap",
            Self::MergeIntoExisting => "merge_into_existing",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillCatalogOverlapPair {
    pub slug_a: String,
    pub slug_b: String,
    pub similarity: f64,
    pub cosine_score: f64,
    pub shingle_score: f64,
    pub simhash_distance: u32,
    #[serde(default)]
    pub shared_terms: Vec<String>,
    pub recommendation: SkillOverlapRecommendation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillIntraRedundancyHit {
    pub slug: String,
    pub section_a: String,
    pub section_b: String,
    pub similarity: f64,
    #[serde(default)]
    pub shared_terms: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillOverlapReport {
    pub skills_analyzed: usize,
    #[serde(default)]
    pub catalog_overlaps: Vec<SkillCatalogOverlapPair>,
    #[serde(default)]
    pub intra_redundancies: Vec<SkillIntraRedundancyHit>,
    pub estimated_redundant_tokens: usize,
}

// ─── Tier-3 Autonomous 5-Dimension Observational Skill Lift & Trigger Replay ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillLiftVerdict {
    PositiveLift,
    Neutral,
    NegativeLift,
    InsufficientData,
}

impl SkillLiftVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PositiveLift => "positive_lift",
            Self::Neutral => "neutral",
            Self::NegativeLift => "negative_lift",
            Self::InsufficientData => "insufficient_data",
        }
    }
}

/// Rolling observational baseline for turns executed without loading skills inside a scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLiftBaselineRecord {
    pub scope: String,
    pub turns_total: u64,
    pub turns_succeeded: u64,
    pub turns_with_retries: u64,
    pub total_tokens: u64,
    pub updated_at: DateTime<Utc>,
}

/// 5-dimension skill quality scorecard (0-100 each) inspired by NVIDIA SkillEvaluator.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SkillFiveDimensionScore {
    pub correctness: u8,
    pub discoverability: u8,
    pub effectiveness: u8,
    pub efficiency: u8,
    pub security: u8,
    pub overall: u8,
}

/// Baseline-vs-treatment observational Skill Lift summary with closed-loop Turn-0 delta.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillLiftSummary {
    pub slug: String,
    pub verdict: SkillLiftVerdict,
    pub treatment_turns: u64,
    pub baseline_turns: u64,
    pub treatment_success_rate: f64,
    pub baseline_success_rate: f64,
    pub delta_success_rate: f64,
    pub delta_friction_rate: f64,
    pub delta_token_efficiency: f64,
    pub composite_lift: f64,
    pub dimensions: SkillFiveDimensionScore,
    pub turn0_score_delta: i32,
}

fn default_eval_min_precision() -> f64 {
    crate::SKILL_EVAL_DEFAULT_MIN_PRECISION
}

fn default_eval_min_recall() -> f64 {
    crate::SKILL_EVAL_DEFAULT_MIN_RECALL
}

/// Optional declarative `evals.json` Level-2 subfile contract for deterministic trigger replay
/// and SkillOpt executable task verification (`tasks`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEvalContract {
    #[serde(default)]
    pub positive_prompts: Vec<String>,
    #[serde(default)]
    pub negative_prompts: Vec<String>,
    #[serde(default = "default_eval_min_precision")]
    pub min_precision: f64,
    #[serde(default = "default_eval_min_recall")]
    pub min_recall: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<SkillEvalTaskSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTriggerReplayReport {
    pub slug: String,
    pub passed: bool,
    pub true_positives: usize,
    pub false_positives: usize,
    pub false_negatives: usize,
    pub true_negatives: usize,
    pub precision: f64,
    pub recall: f64,
    pub f1: f64,
    #[serde(default)]
    pub missed_positive_prompts: Vec<String>,
    #[serde(default)]
    pub false_triggered_negative_prompts: Vec<String>,
}

// ─── SkillOpt Validated Self-Evolution & Multi-Source Skill Compiler Types ────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillEvalSplit {
    #[default]
    Train,
    ValidSelect,
    ValidUnseen,
}

impl SkillEvalSplit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Train => "train",
            Self::ValidSelect => "valid_select",
            Self::ValidUnseen => "valid_unseen",
        }
    }

    pub fn from_str_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "valid_select" | "select" | "val" => Self::ValidSelect,
            "valid_unseen" | "unseen" | "test" | "holdout" => Self::ValidUnseen,
            _ => Self::Train,
        }
    }
}

fn default_eval_task_weight() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEvalTaskSpec {
    pub id: String,
    pub prompt: String,
    /// Optional safe argv verification command (zero shell expansion; audited via ExecPolicy).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verify_cmd: Vec<String>,
    /// Required substrings that must appear in the skill/output to pass deterministic checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected_substrings: Vec<String>,
    /// Forbidden substrings (anti-patterns/deprecated APIs) that must NOT appear.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbidden_substrings: Vec<String>,
    /// Optional soft-rubric guidance for LLM/hybrid evaluation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rubric: Option<String>,
    #[serde(default = "default_eval_task_weight")]
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEvalTaskRecord {
    pub id: String,
    pub slug: String,
    pub scope: String,
    pub split: SkillEvalSplit,
    pub spec: SkillEvalTaskSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_session_id: Option<String>,
    pub baseline_pass_rate: f64,
    pub runs: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Bounded atomic SkillOpt text-space edit operator (textual learning-rate discipline).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SkillEditOp {
    AddRule {
        section: String,
        rule: String,
    },
    ReplaceRule {
        anchor: String,
        new_rule: String,
    },
    DeleteRule {
        anchor: String,
        #[serde(default)]
        reason: String,
    },
    TuneTriggers {
        #[serde(default)]
        add: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    SplitToReference {
        section: String,
        ref_path: String,
    },
    MergeSkills {
        source_slugs: Vec<String>,
        target_slug: String,
    },
    RetireSkill {
        slug: String,
        reason: String,
    },
}

impl SkillEditOp {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::AddRule { .. } => "add_rule",
            Self::ReplaceRule { .. } => "replace_rule",
            Self::DeleteRule { .. } => "delete_rule",
            Self::TuneTriggers { .. } => "tune_triggers",
            Self::SplitToReference { .. } => "split_to_reference",
            Self::MergeSkills { .. } => "merge_skills",
            Self::RetireSkill { .. } => "retire_skill",
        }
    }
}

/// Persisted record in SQLite `skill_opt_rejected_edits` preventing Dream/SkillOpt from looping
/// on previously rejected or regressed skill rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRejectedEditRecord {
    pub id: String,
    pub slug: String,
    pub op_kind: String,
    pub op_summary: String,
    pub old_text: String,
    pub new_text: String,
    pub reason: String,
    pub baseline_score: f64,
    pub candidate_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p_value: Option<f64>,
    pub epoch: u64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalPairOutcome {
    pub task_id: String,
    pub split: SkillEvalSplit,
    pub baseline_hard: bool,
    pub candidate_hard: bool,
    pub baseline_soft: f64,
    pub candidate_soft: f64,
    pub baseline_score: f64,
    pub candidate_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalKitComparison {
    pub pairs_evaluated: usize,
    pub baseline_mean: f64,
    pub candidate_mean: f64,
    pub mean_delta: f64,
    pub b_only_wins: usize,
    pub a_only_wins: usize,
    pub mcnemar_p_value: f64,
    pub bootstrap_ci_low: f64,
    pub bootstrap_ci_high: f64,
    pub regressions: usize,
    pub gate_passed: bool,
    pub gate_reason: String,
    #[serde(default)]
    pub outcomes: Vec<EvalPairOutcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillConflictKind {
    GhostApi,
    SignatureDrift,
    MissingInDocs,
}

impl SkillConflictKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GhostApi => "ghost_api",
            Self::SignatureDrift => "signature_drift",
            Self::MissingInDocs => "missing_in_docs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillConflictSeverity {
    Low,
    Medium,
    High,
}

impl SkillConflictSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillConflictItem {
    pub kind: SkillConflictKind,
    pub severity: SkillConflictSeverity,
    pub symbol: String,
    pub doc_location: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_location: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillConflictReport {
    pub slug: String,
    pub workspace_symbols_scanned: usize,
    pub doc_symbols_checked: usize,
    pub high_count: usize,
    pub medium_count: usize,
    pub low_count: usize,
    #[serde(default)]
    pub items: Vec<SkillConflictItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillQualityDimension {
    pub id: String,
    pub label: String,
    pub score: u8,
    pub max_score: u8,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillQualityReport {
    pub slug: String,
    pub total_score: u8,
    pub passed: bool,
    pub min_threshold: u8,
    pub grade: String,
    #[serde(default)]
    pub dimensions: Vec<SkillQualityDimension>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillSourceKind {
    DocsUrl,
    GithubRepo,
    LocalCodebase,
    LocalDocument,
}

impl SkillSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DocsUrl => "docs_url",
            Self::GithubRepo => "github_repo",
            Self::LocalCodebase => "local_codebase",
            Self::LocalDocument => "local_document",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "docs_url" | "docs" | "url" | "web" => Some(Self::DocsUrl),
            "github_repo" | "github" | "repo" => Some(Self::GithubRepo),
            "local_codebase" | "codebase" | "dir" | "workspace" => Some(Self::LocalCodebase),
            "local_document" | "document" | "doc" | "file" | "pdf" | "openapi" => {
                Some(Self::LocalDocument)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSourceEntry {
    pub kind: SkillSourceKind,
    pub locator: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_head: Option<String>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSourceManifest {
    pub schema_version: u32,
    pub slug: String,
    #[serde(default)]
    pub sources: Vec<SkillSourceEntry>,
    pub last_compiled_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillExportFormat {
    #[default]
    ZenkoPack,
    AgentSkillsDir,
    MarkdownDossier,
}

impl SkillExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZenkoPack => "zenko_pack",
            Self::AgentSkillsDir => "agent_skills_dir",
            Self::MarkdownDossier => "markdown_dossier",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "zenko_pack" | "pack" | "json" => Some(Self::ZenkoPack),
            "agent_skills_dir" | "agent_skills" | "dir" | "claude" | "cursor" | "codex" => {
                Some(Self::AgentSkillsDir)
            }
            "markdown_dossier" | "markdown" | "md" => Some(Self::MarkdownDossier),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSplitPlan {
    pub slug: String,
    pub original_tokens: usize,
    pub hub_tokens: usize,
    pub hub_content: String,
    #[serde(default)]
    pub references: Vec<(String, String)>,
    pub was_split: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillOptSleepSummary {
    pub sessions_harvested: usize,
    pub tasks_mined: usize,
    pub regressed_rolled_back: Vec<String>,
    pub stale_skills: Vec<String>,
    pub conflicted_skills: Vec<String>,
    pub oversized_skills: Vec<String>,
    pub rejected_buffer_count: usize,
    pub proposals_staged: usize,
    pub detail: String,
}

// ─── Native Multi-Language Architecture Graph & Diagnosis Types ──────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchMapAction {
    Analyze,
    DiffImpact,
    SyncBrain,
    Validate,
    Render,
    RepoMap,
}

impl ArchMapAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "analyze" | "diagnose" | "graph" | "inspect" => Some(Self::Analyze),
            "diff_impact" | "impact" | "blast_radius" | "diff" => Some(Self::DiffImpact),
            "sync_brain" | "sync" | "update_brain" => Some(Self::SyncBrain),
            "validate" | "check" | "lint" => Some(Self::Validate),
            "render" | "diagram" | "visualize" | "export" => Some(Self::Render),
            "repo_map" | "repomap" | "symbols" => Some(Self::RepoMap),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Analyze => "analyze",
            Self::DiffImpact => "diff_impact",
            Self::SyncBrain => "sync_brain",
            Self::Validate => "validate",
            Self::Render => "render",
            Self::RepoMap => "repo_map",
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(self, Self::SyncBrain | Self::Render)
    }
}

/// Per-tool / per-file token consumer inside an active session's live context window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenAttributionEntry {
    pub label: String,
    pub tool_name: String,
    pub target: String,
    pub calls: usize,
    pub tokens: usize,
    pub share_pct: f64,
}

/// Granular token attribution & budget forecast returned by `context_inspect(action="attribution"|"forecast")`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContextAttributionForecast {
    pub session_id: String,
    pub total_tokens: usize,
    pub context_window: u64,
    pub stage_a_budget_tokens: usize,
    pub stage_b_budget_tokens: usize,
    pub avg_tokens_per_exchange: usize,
    pub projected_tokens_after_horizon: usize,
    pub estimated_turns_until_stage_a: usize,
    pub estimated_turns_until_stage_b: usize,
    pub ssa_page_faults: u64,
    pub ssa_external_refreshes: u64,
    pub hoisted_volatile_tokens: u64,
    pub quarantined_outputs: u64,
    pub confidentiality_tier: String,
    #[serde(default)]
    pub dtaci_safety_ratio: f64,
    #[serde(default)]
    pub bocpd_changepoint_prob: f64,
    #[serde(default)]
    pub bocpd_regime_shifted: bool,
    pub top_consumers: Vec<TokenAttributionEntry>,
}

pub fn is_arch_map_args_mutating(args: &serde_json::Value) -> bool {
    let dry_run = args
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if dry_run {
        return false;
    }
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(ArchMapAction::parse)
        .map(ArchMapAction::is_mutating)
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZCraftAction {
    ListTemplates,
    Inspect,
    ToMarkdown,
    Dump,
    Batch,
    DigestArchive,
    CreatePdf,
    CreateDocx,
    EditDocx,
    RedlineDocx,
    ReviewDocx,
    MailMerge,
    FillTemplate,
    CreateXlsx,
    EditXlsx,
    ReadRange,
    TransformXlsx,
    PivotXlsx,
    StreamXlsx,
    FormulaCheck,
    CreatePptx,
    EditPptx,
    OrganizePptx,
    Convert,
    MergePdf,
    SplitPdf,
    OrganizePdf,
    CompressPdf,
    RedactPdf,
    ImagesToPdf,
    StampPdf,
    SanitizePdf,
    WatermarkPdf,
    SearchPdf,
    ListAnnotations,
    AnnotatePdf,
    ProtectPdf,
    UnlockPdf,
    AddFormFields,
    ListBookmarks,
    SetBookmarks,
    SetPageLabels,
    ListForms,
    FillForm,
    Preview,
    Verify,
    Diff,
    VisualDiff,
}

impl ZCraftAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list_templates" | "templates" | "presets" | "recommend_template" => {
                Some(Self::ListTemplates)
            }
            "inspect" | "info" | "open" | "read" => Some(Self::Inspect),
            "to_markdown" | "markitdown" | "ingest" | "markdown" | "extract_md" => {
                Some(Self::ToMarkdown)
            }
            "dump" | "blueprint" | "export_spec" | "dump_spec" => Some(Self::Dump),
            "batch" | "transaction" | "atomic_batch" | "multi_edit" => Some(Self::Batch),
            "digest_archive" | "archive" | "unzip_inspect" | "zip" => Some(Self::DigestArchive),
            "create_pdf" | "pdf" | "build_pdf" => Some(Self::CreatePdf),
            "create_docx" | "docx" | "build_docx" => Some(Self::CreateDocx),
            "edit_docx" | "patch_docx" | "replace_text" => Some(Self::EditDocx),
            "redline_docx" | "redline" | "track_changes" => Some(Self::RedlineDocx),
            "review_docx" | "accept_changes" | "reject_changes" | "finalize_docx" => {
                Some(Self::ReviewDocx)
            }
            "mail_merge" | "bulk_merge" => Some(Self::MailMerge),
            "fill_template" | "template" => Some(Self::FillTemplate),
            "create_xlsx" | "xlsx" | "build_xlsx" | "create_sheet" | "spreadsheet" => {
                Some(Self::CreateXlsx)
            }
            "edit_xlsx" | "patch_xlsx" | "update_cells" => Some(Self::EditXlsx),
            "read_range" | "slice_xlsx" | "xlsx_range" => Some(Self::ReadRange),
            "transform_xlsx" | "filter_xlsx" | "sort_xlsx" | "deduplicate_xlsx" => {
                Some(Self::TransformXlsx)
            }
            "pivot_xlsx" | "pivot" | "groupby_xlsx" => Some(Self::PivotXlsx),
            "stream_xlsx" | "stream_rows" | "scan_xlsx" => Some(Self::StreamXlsx),
            "formula_check" | "check_formulas" | "audit_formulas" | "recalc" => {
                Some(Self::FormulaCheck)
            }
            "create_pptx" | "pptx" | "build_pptx" | "slides" | "deck" => Some(Self::CreatePptx),
            "edit_pptx" | "patch_pptx" | "edit_slides" => Some(Self::EditPptx),
            "organize_pptx" | "reorder_slides" | "duplicate_slides" | "delete_slides" => {
                Some(Self::OrganizePptx)
            }
            "convert" | "export" => Some(Self::Convert),
            "merge_pdf" | "merge" => Some(Self::MergePdf),
            "split_pdf" | "split" | "extract_pages" => Some(Self::SplitPdf),
            "organize_pdf" | "rotate_pdf" | "reorder_pdf" | "delete_pages" => {
                Some(Self::OrganizePdf)
            }
            "compress_pdf" | "optimize_pdf" => Some(Self::CompressPdf),
            "redact_pdf" | "redact" => Some(Self::RedactPdf),
            "images_to_pdf" | "img_to_pdf" | "pack_images" => Some(Self::ImagesToPdf),
            "stamp_pdf" | "stamp" | "bates_stamp" | "page_numbers_pdf" => Some(Self::StampPdf),
            "sanitize_pdf" | "scrub_metadata" | "strip_metadata" => Some(Self::SanitizePdf),
            "watermark_pdf" | "watermark" => Some(Self::WatermarkPdf),
            "search_pdf" | "find_in_pdf" => Some(Self::SearchPdf),
            "list_annotations" | "annotations" | "comments_pdf" => Some(Self::ListAnnotations),
            "annotate_pdf" | "highlight_pdf" | "comment_pdf" => Some(Self::AnnotatePdf),
            "protect_pdf" | "encrypt_pdf" | "lock_pdf" => Some(Self::ProtectPdf),
            "unlock_pdf" | "decrypt_pdf" => Some(Self::UnlockPdf),
            "add_form_fields" | "author_forms" | "create_form" => Some(Self::AddFormFields),
            "list_bookmarks" | "bookmarks" | "outlines" => Some(Self::ListBookmarks),
            "set_bookmarks" | "edit_bookmarks" | "set_outlines" => Some(Self::SetBookmarks),
            "set_page_labels" | "page_labels" => Some(Self::SetPageLabels),
            "list_forms" | "forms" | "list_pdf_fields" => Some(Self::ListForms),
            "fill_form" | "fill_pdf_form" => Some(Self::FillForm),
            "preview" | "render" | "screenshot" | "rasterize" => Some(Self::Preview),
            "verify" | "validate" | "check" | "pdf_a" | "qa" | "qa_gate" => Some(Self::Verify),
            "diff" | "compare" => Some(Self::Diff),
            "visual_diff" | "pixel_diff" | "visual_compare" => Some(Self::VisualDiff),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ListTemplates => "list_templates",
            Self::Inspect => "inspect",
            Self::ToMarkdown => "to_markdown",
            Self::Dump => "dump",
            Self::Batch => "batch",
            Self::DigestArchive => "digest_archive",
            Self::CreatePdf => "create_pdf",
            Self::CreateDocx => "create_docx",
            Self::EditDocx => "edit_docx",
            Self::RedlineDocx => "redline_docx",
            Self::ReviewDocx => "review_docx",
            Self::MailMerge => "mail_merge",
            Self::FillTemplate => "fill_template",
            Self::CreateXlsx => "create_xlsx",
            Self::EditXlsx => "edit_xlsx",
            Self::ReadRange => "read_range",
            Self::TransformXlsx => "transform_xlsx",
            Self::PivotXlsx => "pivot_xlsx",
            Self::StreamXlsx => "stream_xlsx",
            Self::FormulaCheck => "formula_check",
            Self::CreatePptx => "create_pptx",
            Self::EditPptx => "edit_pptx",
            Self::OrganizePptx => "organize_pptx",
            Self::Convert => "convert",
            Self::MergePdf => "merge_pdf",
            Self::SplitPdf => "split_pdf",
            Self::OrganizePdf => "organize_pdf",
            Self::CompressPdf => "compress_pdf",
            Self::RedactPdf => "redact_pdf",
            Self::ImagesToPdf => "images_to_pdf",
            Self::StampPdf => "stamp_pdf",
            Self::SanitizePdf => "sanitize_pdf",
            Self::WatermarkPdf => "watermark_pdf",
            Self::SearchPdf => "search_pdf",
            Self::ListAnnotations => "list_annotations",
            Self::AnnotatePdf => "annotate_pdf",
            Self::ProtectPdf => "protect_pdf",
            Self::UnlockPdf => "unlock_pdf",
            Self::AddFormFields => "add_form_fields",
            Self::ListBookmarks => "list_bookmarks",
            Self::SetBookmarks => "set_bookmarks",
            Self::SetPageLabels => "set_page_labels",
            Self::ListForms => "list_forms",
            Self::FillForm => "fill_form",
            Self::Preview => "preview",
            Self::Verify => "verify",
            Self::Diff => "diff",
            Self::VisualDiff => "visual_diff",
        }
    }

    pub fn is_mutating(self) -> bool {
        match self {
            Self::ListTemplates
            | Self::Inspect
            | Self::ToMarkdown
            | Self::Dump
            | Self::DigestArchive
            | Self::ReadRange
            | Self::StreamXlsx
            | Self::FormulaCheck
            | Self::SearchPdf
            | Self::ListAnnotations
            | Self::ListBookmarks
            | Self::ListForms
            | Self::Preview
            | Self::Verify
            | Self::Diff
            | Self::VisualDiff => false,
            Self::Batch
            | Self::CreatePdf
            | Self::CreateDocx
            | Self::EditDocx
            | Self::RedlineDocx
            | Self::ReviewDocx
            | Self::MailMerge
            | Self::FillTemplate
            | Self::CreateXlsx
            | Self::EditXlsx
            | Self::TransformXlsx
            | Self::PivotXlsx
            | Self::CreatePptx
            | Self::EditPptx
            | Self::OrganizePptx
            | Self::Convert
            | Self::MergePdf
            | Self::SplitPdf
            | Self::OrganizePdf
            | Self::CompressPdf
            | Self::RedactPdf
            | Self::ImagesToPdf
            | Self::StampPdf
            | Self::SanitizePdf
            | Self::WatermarkPdf
            | Self::AnnotatePdf
            | Self::ProtectPdf
            | Self::UnlockPdf
            | Self::AddFormFields
            | Self::SetBookmarks
            | Self::SetPageLabels
            | Self::FillForm => true,
        }
    }
}

pub fn is_zcraft_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(ZCraftAction::parse)
        .map(ZCraftAction::is_mutating)
        .unwrap_or(true)
}

pub const ZSTUDIO_ACTIONS: &[&str] = &[
    "list_templates",
    "list_presets",
    "list_recipes",
    "create_image",
    "create_3d",
    "create_material",
    "bake_mesh",
    "texture_3d",
    "edit_image",
    "patch_project",
    "create_svg",
    "create_diagram",
    "render_template",
    "render_recipe",
    "render_html",
    "create_animation",
    "render_storyboard",
    "snapshot_frames",
    "compare_renders",
    "create_video",
    "edit_video",
    "deck_to_video",
    "website_to_video",
    "brand_kit",
    "synthesize_voice",
    "analyze_audio",
    "mix_audio",
    "probe_media",
    "analyze_reference",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZStudioAction {
    ListTemplates,
    ListPresets,
    ListRecipes,
    CreateImage,
    Create3d,
    CreateMaterial,
    BakeMesh,
    Texture3d,
    EditImage,
    PatchProject,
    CreateSvg,
    CreateDiagram,
    RenderTemplate,
    RenderRecipe,
    RenderHtml,
    CreateAnimation,
    RenderStoryboard,
    SnapshotFrames,
    CompareRenders,
    CreateVideo,
    EditVideo,
    DeckToVideo,
    WebsiteToVideo,
    BrandKit,
    SynthesizeVoice,
    AnalyzeAudio,
    MixAudio,
    ProbeMedia,
    AnalyzeReference,
}

impl ZStudioAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list_templates" | "templates" => Some(Self::ListTemplates),
            "list_presets" | "presets" => Some(Self::ListPresets),
            "list_recipes" | "recipes" => Some(Self::ListRecipes),
            "create_image" | "image" | "png" | "webp" | "render" => Some(Self::CreateImage),
            "create_3d" | "render_3d" | "3d" | "model_3d" | "cad" | "sculta" | "export_3d" => {
                Some(Self::Create3d)
            }
            "create_material" | "material" | "pbr_material" | "texture_gen" | "photo_to_pbr"
            | "material_graph" => Some(Self::CreateMaterial),
            "bake_mesh" | "bake_maps" | "mesh_bake" | "bake_3d" => Some(Self::BakeMesh),
            "texture_3d" | "paint_3d" | "smart_material" | "texture_mesh" | "texture_stack" => {
                Some(Self::Texture3d)
            }
            "edit_image" | "photo_edit" | "filter_image" | "grade_image" | "retouch" => {
                Some(Self::EditImage)
            }
            "patch_project" | "project" | "studio_project" | "edit_project" | "undo_project"
            | "redo_project" => Some(Self::PatchProject),
            "create_svg" | "svg" => Some(Self::CreateSvg),
            "create_diagram" | "diagram" | "flowchart" | "architecture" | "sequence" | "erd"
            | "mindmap" => Some(Self::CreateDiagram),
            "render_template" | "template" | "card" => Some(Self::RenderTemplate),
            "render_recipe" | "recipe" => Some(Self::RenderRecipe),
            "render_html" | "html" | "html_to_image" | "html_to_video" | "html_to_svg" => {
                Some(Self::RenderHtml)
            }
            "create_animation" | "animate" | "animation" | "gif" | "apng" | "motion" => {
                Some(Self::CreateAnimation)
            }
            "render_storyboard" | "storyboard" | "contact_sheet" | "qa_motion" => {
                Some(Self::RenderStoryboard)
            }
            "snapshot_frames" | "snapshot" | "snapshots" => Some(Self::SnapshotFrames),
            "compare_renders" | "compare" | "visual_diff" => Some(Self::CompareRenders),
            "create_video" | "video" | "mp4" | "webm" => Some(Self::CreateVideo),
            "edit_video" | "video_edit" | "nle" | "trim_video" | "stitch_video"
            | "grade_video" | "export_otio" => Some(Self::EditVideo),
            "deck_to_video" | "pptx_to_video" | "slides_to_video" | "pdf_to_video"
            | "md_to_video" => Some(Self::DeckToVideo),
            "website_to_video" | "url_to_video" | "capture_to_video" => Some(Self::WebsiteToVideo),
            "brand_kit" | "brand" | "brand_kits" => Some(Self::BrandKit),
            "synthesize_voice" | "voiceover" | "tts" | "speak_wav" | "generate_voice" => {
                Some(Self::SynthesizeVoice)
            }
            "analyze_audio" | "audio_analyze" | "beats" => Some(Self::AnalyzeAudio),
            "mix_audio" | "audio_mix" | "master_audio" | "sync_audio" | "audio_dsp" => {
                Some(Self::MixAudio)
            }
            "probe_media" | "media_probe" | "inspect_media" | "detect_cuts" | "scene_cuts" => {
                Some(Self::ProbeMedia)
            }
            "analyze_reference" | "reference_pacing" | "extract_pacing" => {
                Some(Self::AnalyzeReference)
            }
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ListTemplates => "list_templates",
            Self::ListPresets => "list_presets",
            Self::ListRecipes => "list_recipes",
            Self::CreateImage => "create_image",
            Self::Create3d => "create_3d",
            Self::CreateMaterial => "create_material",
            Self::BakeMesh => "bake_mesh",
            Self::Texture3d => "texture_3d",
            Self::EditImage => "edit_image",
            Self::PatchProject => "patch_project",
            Self::CreateSvg => "create_svg",
            Self::CreateDiagram => "create_diagram",
            Self::RenderTemplate => "render_template",
            Self::RenderRecipe => "render_recipe",
            Self::RenderHtml => "render_html",
            Self::CreateAnimation => "create_animation",
            Self::RenderStoryboard => "render_storyboard",
            Self::SnapshotFrames => "snapshot_frames",
            Self::CompareRenders => "compare_renders",
            Self::CreateVideo => "create_video",
            Self::EditVideo => "edit_video",
            Self::DeckToVideo => "deck_to_video",
            Self::WebsiteToVideo => "website_to_video",
            Self::BrandKit => "brand_kit",
            Self::SynthesizeVoice => "synthesize_voice",
            Self::AnalyzeAudio => "analyze_audio",
            Self::MixAudio => "mix_audio",
            Self::ProbeMedia => "probe_media",
            Self::AnalyzeReference => "analyze_reference",
        }
    }

    pub const fn is_mutating(self) -> bool {
        match self {
            Self::ListTemplates
            | Self::ListPresets
            | Self::ListRecipes
            | Self::AnalyzeAudio
            | Self::ProbeMedia
            | Self::AnalyzeReference => false,
            Self::CreateImage
            | Self::Create3d
            | Self::CreateMaterial
            | Self::BakeMesh
            | Self::Texture3d
            | Self::EditImage
            | Self::PatchProject
            | Self::CreateSvg
            | Self::CreateDiagram
            | Self::RenderTemplate
            | Self::RenderRecipe
            | Self::RenderHtml
            | Self::CreateAnimation
            | Self::RenderStoryboard
            | Self::SnapshotFrames
            | Self::CompareRenders
            | Self::CreateVideo
            | Self::EditVideo
            | Self::DeckToVideo
            | Self::WebsiteToVideo
            | Self::BrandKit
            | Self::SynthesizeVoice
            | Self::MixAudio => true,
        }
    }
}

pub fn is_zstudio_args_mutating(args: &serde_json::Value) -> bool {
    let Some(action) = args
        .get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(ZStudioAction::parse)
    else {
        return true;
    };
    if matches!(action, ZStudioAction::PatchProject)
        && let Some(op) = args.get("op").and_then(serde_json::Value::as_str)
        && matches!(op.trim().to_ascii_lowercase().as_str(), "list" | "inspect")
    {
        return false;
    }
    if matches!(action, ZStudioAction::CreateMaterial)
        && let Some(op) = args.get("op").and_then(serde_json::Value::as_str)
        && matches!(
            op.trim().to_ascii_lowercase().as_str(),
            "list" | "list_presets" | "presets"
        )
    {
        return false;
    }
    action.is_mutating()
}

pub const ZDATA_ACTIONS: &[&str] = &[
    "profile",
    "preview",
    "query_sql",
    "transform",
    "scan_pii",
    "redact_pii",
    "diff_datasets",
    "convert",
    "list_tables",
    "correlate",
    "detect_anomalies",
    "regress",
    "ab_test",
    "forecast",
    "cluster",
    "cohort_funnel",
    "visualize",
    "build_report",
    "plan_joins",
    "check_answerable",
    "certify_metric",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZDataAction {
    Profile,
    Preview,
    QuerySql,
    Transform,
    ScanPii,
    RedactPii,
    DiffDatasets,
    Convert,
    ListTables,
    Correlate,
    DetectAnomalies,
    Regress,
    AbTest,
    Forecast,
    Cluster,
    CohortFunnel,
    Visualize,
    BuildReport,
    PlanJoins,
    CheckAnswerable,
    CertifyMetric,
}

impl ZDataAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "profile" | "analyze" | "summary" | "describe" | "audit" | "stats_summary" => {
                Some(Self::Profile)
            }
            "preview" | "head" | "sample" | "inspect" | "schema" | "peek" => Some(Self::Preview),
            "query_sql" | "sql" | "query" | "join" | "aggregate" => Some(Self::QuerySql),
            "transform" | "clean" | "etl" | "pipeline" | "filter" | "pivot" | "dedup"
            | "derive" => Some(Self::Transform),
            "scan_pii" | "pii" | "detect_pii" | "privacy_scan" => Some(Self::ScanPii),
            "redact_pii" | "anonymize" | "mask_pii" | "scrub_pii" | "clean_pii" => {
                Some(Self::RedactPii)
            }
            "diff_datasets" | "diff" | "compare" | "compare_datasets" => Some(Self::DiffDatasets),
            "convert" | "export" | "save" | "to_xlsx" | "to_csv" | "to_json" | "to_sqlite"
            | "to_markdown" => Some(Self::Convert),
            "list_tables" | "tables" | "sheets" | "list_sheets" => Some(Self::ListTables),
            "correlate" | "correlation" | "corr" | "pearson" | "spearman" => Some(Self::Correlate),
            "detect_anomalies" | "anomalies" | "outliers" | "anomaly" | "detect_outliers"
            | "mad" | "iqr" => Some(Self::DetectAnomalies),
            "regress" | "regression" | "ols" | "linear_regression" | "predict" => {
                Some(Self::Regress)
            }
            "ab_test" | "hypothesis_test" | "ttest" | "t_test" | "z_test" | "mann_whitney"
            | "experiment" => Some(Self::AbTest),
            "forecast" | "time_series" | "holt_winters" | "ets" | "predict_series" => {
                Some(Self::Forecast)
            }
            "cluster" | "kmeans" | "k_means" | "segment" | "segments" => Some(Self::Cluster),
            "cohort_funnel" | "cohort" | "funnel" | "retention" | "conversion_funnel" => {
                Some(Self::CohortFunnel)
            }
            "visualize" | "plot" | "chart" | "graph" | "dashboard" | "kpi_dashboard" => {
                Some(Self::Visualize)
            }
            "build_report" | "report" | "bi_report" | "executive_report" | "data_report" => {
                Some(Self::BuildReport)
            }
            "plan_joins" | "join_plan" | "steiner_join" | "plan_sql_joins" => Some(Self::PlanJoins),
            "check_answerable" | "answerable" | "schema_gate" | "validate_question" => {
                Some(Self::CheckAnswerable)
            }
            "certify_metric" | "register_metric" | "semantic_metric" | "define_metric" => {
                Some(Self::CertifyMetric)
            }
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Preview => "preview",
            Self::QuerySql => "query_sql",
            Self::Transform => "transform",
            Self::ScanPii => "scan_pii",
            Self::RedactPii => "redact_pii",
            Self::DiffDatasets => "diff_datasets",
            Self::Convert => "convert",
            Self::ListTables => "list_tables",
            Self::Correlate => "correlate",
            Self::DetectAnomalies => "detect_anomalies",
            Self::Regress => "regress",
            Self::AbTest => "ab_test",
            Self::Forecast => "forecast",
            Self::Cluster => "cluster",
            Self::CohortFunnel => "cohort_funnel",
            Self::Visualize => "visualize",
            Self::BuildReport => "build_report",
            Self::PlanJoins => "plan_joins",
            Self::CheckAnswerable => "check_answerable",
            Self::CertifyMetric => "certify_metric",
        }
    }

    pub const fn is_mutating(self) -> bool {
        match self {
            Self::Profile
            | Self::Preview
            | Self::ScanPii
            | Self::DiffDatasets
            | Self::ListTables
            | Self::Correlate
            | Self::DetectAnomalies
            | Self::Regress
            | Self::AbTest
            | Self::CohortFunnel
            | Self::PlanJoins
            | Self::CheckAnswerable => false,
            Self::QuerySql
            | Self::Transform
            | Self::RedactPii
            | Self::Convert
            | Self::Forecast
            | Self::Cluster
            | Self::Visualize
            | Self::BuildReport
            | Self::CertifyMetric => true,
        }
    }
}

pub fn is_zdata_args_mutating(args: &serde_json::Value) -> bool {
    let Some(action) = args
        .get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(ZDataAction::parse)
    else {
        return true;
    };
    let has_output = args
        .get("output")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    let save_flag = args.get("save").and_then(serde_json::Value::as_bool) == Some(true);
    let dry_run = args.get("dry_run").and_then(serde_json::Value::as_bool) == Some(true);
    match action {
        ZDataAction::Profile
        | ZDataAction::Preview
        | ZDataAction::ScanPii
        | ZDataAction::DiffDatasets
        | ZDataAction::ListTables
        | ZDataAction::Correlate
        | ZDataAction::DetectAnomalies
        | ZDataAction::Regress
        | ZDataAction::AbTest
        | ZDataAction::CohortFunnel
        | ZDataAction::PlanJoins
        | ZDataAction::CheckAnswerable => false,
        ZDataAction::QuerySql | ZDataAction::Forecast => has_output && !dry_run,
        ZDataAction::Transform | ZDataAction::Cluster => (has_output || save_flag) && !dry_run,
        ZDataAction::RedactPii
        | ZDataAction::Convert
        | ZDataAction::Visualize
        | ZDataAction::BuildReport
        | ZDataAction::CertifyMetric => !dry_run,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchLanguage {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
}

impl ArchLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::TypeScript => "typescript",
            Self::JavaScript => "javascript",
            Self::Python => "python",
            Self::Go => "go",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchIssueSeverity {
    Info,
    Warning,
    Critical,
}

impl ArchIssueSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchIssueKind {
    CircularDependency,
    GodModule,
    HighInstabilityCore,
    OrphanModule,
    BoundaryDrift,
}

impl ArchIssueKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CircularDependency => "circular_dependency",
            Self::GodModule => "god_module",
            Self::HighInstabilityCore => "high_instability_core",
            Self::OrphanModule => "orphan_module",
            Self::BoundaryDrift => "boundary_drift",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchModuleNode {
    pub id: String,
    pub path: String,
    pub subsystem: String,
    pub language: ArchLanguage,
    pub loc: usize,
    pub exports_count: usize,
    pub evidence_line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDependencyEdge {
    pub from: String,
    pub to: String,
    pub import_spec: String,
    pub evidence_file: String,
    pub evidence_line: usize,
    pub cross_subsystem: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchCycleGroup {
    pub nodes: Vec<String>,
    pub edge_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchCouplingMetric {
    pub node_id: String,
    pub subsystem: String,
    pub fan_in: usize,
    pub fan_out: usize,
    pub instability: f64,
    pub is_hub: bool,
    pub is_god_module: bool,
    pub is_orphan: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchSubsystemSummary {
    pub name: String,
    pub primary_language: String,
    pub file_count: usize,
    pub total_loc: usize,
    pub internal_edges: usize,
    pub inbound_edges: usize,
    pub outbound_edges: usize,
    pub instability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDiagnosisIssue {
    pub kind: ArchIssueKind,
    pub severity: ArchIssueSeverity,
    pub subject: String,
    pub detail: String,
    #[serde(default)]
    pub evidence_files: Vec<String>,
}

/// Cooper–Harvey–Kennedy Dominator choke-point node dominating downstream architecture reachability.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDominatorChokePoint {
    pub node_id: String,
    pub subsystem: String,
    pub dominated_count: usize,
    #[serde(default)]
    pub sample_dominated: Vec<String>,
}

/// Tarjan undirected cut-edge (bridge) whose removal disconnects architecture components.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchSpofBridge {
    pub from: String,
    pub to: String,
    pub cross_subsystem: bool,
}

/// Minimal feedback edge recommended to sever a Tarjan SCC dependency cycle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchCycleBreakerEdge {
    pub from: String,
    pub to: String,
    pub cycle_size: usize,
    pub cross_subsystem: bool,
    pub reason: String,
}

/// Cross-artifact blast radius linking code diffs into Project Brain pages, OKF concepts & Skills.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArchCrossArtifactImpact {
    #[serde(default)]
    pub brain_pages: Vec<String>,
    #[serde(default)]
    pub okf_concepts: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDiagnosisReport {
    pub workspace_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    pub files_scanned: usize,
    pub languages: std::collections::BTreeMap<String, usize>,
    pub subsystems: Vec<ArchSubsystemSummary>,
    pub nodes: Vec<ArchModuleNode>,
    pub edges: Vec<ArchDependencyEdge>,
    pub cycles: Vec<ArchCycleGroup>,
    pub subsystem_cycles: Vec<ArchCycleGroup>,
    pub metrics: Vec<ArchCouplingMetric>,
    pub issues: Vec<ArchDiagnosisIssue>,
    pub health_score: u8,
    #[serde(default)]
    pub dominators: Vec<ArchDominatorChokePoint>,
    #[serde(default)]
    pub spof_nodes: Vec<String>,
    #[serde(default)]
    pub spof_bridges: Vec<ArchSpofBridge>,
    #[serde(default)]
    pub cycle_breakers: Vec<ArchCycleBreakerEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDiffImpactReport {
    pub base_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    pub changed_files: Vec<String>,
    pub changed_nodes: Vec<String>,
    pub affected_subsystems: Vec<String>,
    pub direct_dependents: Vec<String>,
    pub transitive_blast_radius: Vec<String>,
    pub blast_radius_pct: f64,
    pub touching_cycles: Vec<ArchCycleGroup>,
    pub risk_level: String,
    #[serde(default)]
    pub cross_artifact_impact: ArchCrossArtifactImpact,
}

// ─── Archify Typed DiagramIr, 4-Gate Validator & HTML/SVG Renderer Types ────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DiagramKind {
    #[default]
    Architecture,
    Workflow,
    Sequence,
    DataFlow,
    Lifecycle,
    Erd,
    Class,
    Tree,
    Timeline,
    Waterfall,
}

impl DiagramKind {
    pub const ALL: &'static [Self] = &[
        Self::Architecture,
        Self::Workflow,
        Self::Sequence,
        Self::DataFlow,
        Self::Lifecycle,
        Self::Erd,
        Self::Class,
        Self::Tree,
        Self::Timeline,
        Self::Waterfall,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "architecture" | "arch" | "system" | "c4" => Some(Self::Architecture),
            "workflow" | "flowchart" | "flow" | "pipeline" => Some(Self::Workflow),
            "sequence" | "seq" | "interaction" => Some(Self::Sequence),
            "data_flow" | "dataflow" | "dfd" => Some(Self::DataFlow),
            "lifecycle" | "state" | "state_machine" | "fsm" => Some(Self::Lifecycle),
            "erd" | "schema" | "database" | "entity_relationship" => Some(Self::Erd),
            "class" | "types" | "traits" | "uml" => Some(Self::Class),
            "tree" | "hierarchy" | "org" | "taxonomy" => Some(Self::Tree),
            "timeline" | "roadmap" | "milestones" => Some(Self::Timeline),
            "waterfall" | "trace" | "flame" | "gantt" => Some(Self::Waterfall),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Architecture => "architecture",
            Self::Workflow => "workflow",
            Self::Sequence => "sequence",
            Self::DataFlow => "data_flow",
            Self::Lifecycle => "lifecycle",
            Self::Erd => "erd",
            Self::Class => "class",
            Self::Tree => "tree",
            Self::Timeline => "timeline",
            Self::Waterfall => "waterfall",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Architecture => "System Architecture",
            Self::Workflow => "Workflow & Pipeline",
            Self::Sequence => "Sequence Diagram",
            Self::DataFlow => "Data Flow",
            Self::Lifecycle => "State Lifecycle",
            Self::Erd => "Entity-Relationship (ERD)",
            Self::Class => "Class & Trait Structure",
            Self::Tree => "Hierarchy Tree",
            Self::Timeline => "Timeline & Milestones",
            Self::Waterfall => "Execution Waterfall",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DiagramLayoutDirection {
    #[default]
    TopDown,
    LeftRight,
}

impl DiagramLayoutDirection {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top_down" | "td" | "tb" | "vertical" => Some(Self::TopDown),
            "left_right" | "lr" | "horizontal" => Some(Self::LeftRight),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopDown => "top_down",
            Self::LeftRight => "left_right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DiagramNodeKind {
    #[default]
    Module,
    Service,
    Database,
    Queue,
    Actor,
    External,
    Decision,
    Milestone,
    Table,
    Class,
}

impl DiagramNodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Service => "service",
            Self::Database => "database",
            Self::Queue => "queue",
            Self::Actor => "actor",
            Self::External => "external",
            Self::Decision => "decision",
            Self::Milestone => "milestone",
            Self::Table => "table",
            Self::Class => "class",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DiagramEdgeKind {
    #[default]
    Dependency,
    DataFlow,
    Control,
    Async,
    SequenceCall,
    SequenceReturn,
    Relation,
}

impl DiagramEdgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dependency => "dependency",
            Self::DataFlow => "data_flow",
            Self::Control => "control",
            Self::Async => "async",
            Self::SequenceCall => "sequence_call",
            Self::SequenceReturn => "sequence_return",
            Self::Relation => "relation",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramEvidenceRef {
    pub file: String,
    #[serde(default = "default_evidence_line")]
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
}

fn default_evidence_line() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramGroup {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub accent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramNode {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub kind: DiagramNodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics_badge: Option<String>,
    #[serde(default)]
    pub highlight: bool,
    #[serde(default)]
    pub evidence: Vec<DiagramEvidenceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramEdge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub kind: DiagramEdgeKind,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub is_cycle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<DiagramEvidenceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramStoryStep {
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub active_nodes: Vec<String>,
    #[serde(default)]
    pub active_edges: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramIr {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub kind: DiagramKind,
    #[serde(default)]
    pub direction: DiagramLayoutDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_score: Option<u8>,
    #[serde(default)]
    pub groups: Vec<DiagramGroup>,
    pub nodes: Vec<DiagramNode>,
    #[serde(default)]
    pub edges: Vec<DiagramEdge>,
    #[serde(default)]
    pub story: Vec<DiagramStoryStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramGate {
    SchemaIntegrity,
    GeometricLayout,
    EvidenceGrounding,
    VisualQuality,
}

impl DiagramGate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SchemaIntegrity => "schema_integrity",
            Self::GeometricLayout => "geometric_layout",
            Self::EvidenceGrounding => "evidence_grounding",
            Self::VisualQuality => "visual_quality",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramValidationIssue {
    pub gate: DiagramGate,
    pub severity: ArchIssueSeverity,
    pub code: String,
    pub subject: String,
    pub detail: String,
    pub repair_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramValidationReport {
    pub passed: bool,
    pub gate_schema_ok: bool,
    pub gate_geometry_ok: bool,
    pub gate_evidence_ok: bool,
    pub gate_quality_ok: bool,
    pub node_count: usize,
    pub edge_count: usize,
    pub overlap_count: usize,
    pub edge_through_node_count: usize,
    pub crossing_count: usize,
    pub verified_evidence_count: usize,
    pub missing_evidence_count: usize,
    #[serde(default)]
    pub issues: Vec<DiagramValidationIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagramRenderResult {
    pub artifact_path: String,
    pub hub_uri: String,
    pub title: String,
    pub kind: DiagramKind,
    pub width: f64,
    pub height: f64,
    pub bytes_written: usize,
    pub dry_run: bool,
    pub validation: DiagramValidationReport,
    pub mermaid_summary: String,
}

// ─── Unified Knowledge Graph (MegaMemory + Graphify + Obsidian) Types ────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeGraphAction {
    Overview,
    Query,
    Explain,
    Neighbors,
    ShortestPath,
    GodNodes,
    Communities,
    Surprising,
    Report,
    UpsertConcept,
    UpdateConcept,
    DeleteConcept,
    MergeConcepts,
    Link,
    UpdateLink,
    Unlink,
    Datalog,
    Motif,
}

impl KnowledgeGraphAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "overview" | "summary" | "status" => Some(Self::Overview),
            "query" | "understand" | "search" => Some(Self::Query),
            "explain" | "inspect" | "get" => Some(Self::Explain),
            "neighbors" | "adjacent" | "local" => Some(Self::Neighbors),
            "shortest_path" | "path" | "trace" => Some(Self::ShortestPath),
            "god_nodes" | "hubs" | "central" => Some(Self::GodNodes),
            "communities" | "clusters" => Some(Self::Communities),
            "surprising" | "bridges" => Some(Self::Surprising),
            "report" | "graph_report" => Some(Self::Report),
            "upsert_concept" | "create_concept" | "concept" => Some(Self::UpsertConcept),
            "update_concept" | "edit_concept" | "patch_concept" => Some(Self::UpdateConcept),
            "delete_concept" | "remove_concept" => Some(Self::DeleteConcept),
            "merge_concepts" | "merge_concept" => Some(Self::MergeConcepts),
            "link" | "connect" => Some(Self::Link),
            "update_link" | "edit_link" | "patch_link" => Some(Self::UpdateLink),
            "unlink" | "disconnect" => Some(Self::Unlink),
            "datalog" | "rules" | "reason" => Some(Self::Datalog),
            "motif" | "pattern" | "subgraph" => Some(Self::Motif),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Query => "query",
            Self::Explain => "explain",
            Self::Neighbors => "neighbors",
            Self::ShortestPath => "shortest_path",
            Self::GodNodes => "god_nodes",
            Self::Communities => "communities",
            Self::Surprising => "surprising",
            Self::Report => "report",
            Self::UpsertConcept => "upsert_concept",
            Self::UpdateConcept => "update_concept",
            Self::DeleteConcept => "delete_concept",
            Self::MergeConcepts => "merge_concepts",
            Self::Link => "link",
            Self::UpdateLink => "update_link",
            Self::Unlink => "unlink",
            Self::Datalog => "datalog",
            Self::Motif => "motif",
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(
            self,
            Self::UpsertConcept
                | Self::UpdateConcept
                | Self::DeleteConcept
                | Self::MergeConcepts
                | Self::Link
                | Self::UpdateLink
                | Self::Unlink
        )
    }
}

pub fn is_knowledge_graph_args_mutating(args: &serde_json::Value) -> bool {
    args.get("action")
        .and_then(serde_json::Value::as_str)
        .and_then(KnowledgeGraphAction::parse)
        .map(KnowledgeGraphAction::is_mutating)
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeNodeDomain {
    Skill,
    Memory,
    Concept,
    Brain,
    Wiki,
    Workflow,
    Research,
    Knowledge,
    Resource,
    Session,
    Host,
    CodeSubsystem,
}

impl KnowledgeNodeDomain {
    pub const ALL: &'static [Self] = &[
        Self::Skill,
        Self::Memory,
        Self::Concept,
        Self::Brain,
        Self::Wiki,
        Self::Workflow,
        Self::Research,
        Self::Knowledge,
        Self::Resource,
        Self::Session,
        Self::Host,
        Self::CodeSubsystem,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Memory => "memory",
            Self::Concept => "concept",
            Self::Brain => "brain",
            Self::Wiki => "wiki",
            Self::Workflow => "workflow",
            Self::Research => "research",
            Self::Knowledge => "knowledge",
            Self::Resource => "resource",
            Self::Session => "session",
            Self::Host => "host",
            Self::CodeSubsystem => "code_subsystem",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "skill" | "skills" => Some(Self::Skill),
            "memory" | "memories" => Some(Self::Memory),
            "concept" | "concepts" => Some(Self::Concept),
            "brain" | "adr" => Some(Self::Brain),
            "wiki" => Some(Self::Wiki),
            "workflow" | "workflows" => Some(Self::Workflow),
            "research" | "dossier" => Some(Self::Research),
            "knowledge" | "okf" => Some(Self::Knowledge),
            "resource" | "resources" => Some(Self::Resource),
            "session" | "sessions" => Some(Self::Session),
            "host" => Some(Self::Host),
            "code" | "code_subsystem" | "subsystem" => Some(Self::CodeSubsystem),
            _ => None,
        }
    }
}

/// Epistemic provenance & confidence tag for every Knowledge Graph edge (inspired by Graphify).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GraphEdgeConfidence {
    #[default]
    Extracted,
    Inferred,
    Ambiguous,
}

impl GraphEdgeConfidence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Extracted => "extracted",
            Self::Inferred => "inferred",
            Self::Ambiguous => "ambiguous",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphNode {
    pub id: String,
    pub label: String,
    pub domain: KnowledgeNodeDomain,
    pub subtype: String,
    pub shape: String,
    pub summary_l0: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_exists: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub community_id: usize,
    pub degree: usize,
    pub in_degree: usize,
    pub out_degree: usize,
    pub centrality: f64,
    pub utility_score: f64,
    pub is_god_node: bool,
    pub is_orphan: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub confidence: GraphEdgeConfidence,
    pub weight: f64,
    pub reason: String,
    pub is_surprising: bool,
    pub persisted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphCommunity {
    pub id: usize,
    pub label: String,
    pub node_count: usize,
    pub internal_edges: usize,
    pub cohesion: f64,
    pub dominant_domain: String,
    #[serde(default)]
    pub top_nodes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphSurprisingBridge {
    pub from: String,
    pub to: String,
    pub from_label: String,
    pub to_label: String,
    pub from_domain: String,
    pub to_domain: String,
    pub from_community: usize,
    pub to_community: usize,
    pub kind: String,
    pub confidence: GraphEdgeConfidence,
    pub reason: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphDomainCount {
    pub id: String,
    pub label: String,
    pub shape: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphSnapshot {
    pub generated_at: DateTime<Utc>,
    pub node_count: usize,
    pub edge_count: usize,
    pub community_count: usize,
    pub orphan_count: usize,
    pub extracted_edges: usize,
    pub inferred_edges: usize,
    pub ambiguous_edges: usize,
    pub domains: Vec<KnowledgeGraphDomainCount>,
    pub nodes: Vec<KnowledgeGraphNode>,
    pub edges: Vec<KnowledgeGraphEdge>,
    pub communities: Vec<KnowledgeGraphCommunity>,
    pub god_nodes: Vec<String>,
    pub surprising_bridges: Vec<KnowledgeGraphSurprisingBridge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphPathResult {
    pub from: String,
    pub to: String,
    pub found: bool,
    pub hops: usize,
    #[serde(default)]
    pub node_ids: Vec<String>,
    #[serde(default)]
    pub edges: Vec<KnowledgeGraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphExplainResult {
    pub node: KnowledgeGraphNode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community: Option<KnowledgeGraphCommunity>,
    pub body_l1: String,
    #[serde(default)]
    pub inbound: Vec<KnowledgeGraphEdge>,
    #[serde(default)]
    pub outbound: Vec<KnowledgeGraphEdge>,
    #[serde(default)]
    pub neighbors: Vec<KnowledgeGraphNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphQueryResult {
    pub query: String,
    pub total_matches: usize,
    pub matches: Vec<KnowledgeGraphNode>,
    pub related_edges: Vec<KnowledgeGraphEdge>,
}

/// Turn-bounded saturating context pin lease (`PinWithLease`) preventing Stage-A/Stage-B
/// eviction of critical files or invariants while automatically expiring after `ttl_turns`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextPinLease {
    pub target: String,
    #[serde(default)]
    pub reason: String,
    pub refcount: u32,
    pub created_turn: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_turn: Option<u64>,
}

/// Per-session registry managing saturating `ContextPinLease` refcounts & deterministic TTL expiry.
#[derive(Debug, Clone, Default)]
pub struct ContextPinRegistry {
    leases: std::collections::BTreeMap<String, ContextPinLease>,
}

impl ContextPinRegistry {
    fn normalize_target(raw: &str) -> String {
        raw.trim().trim_start_matches("./").to_string()
    }

    pub fn pin(
        &mut self,
        target: &str,
        reason: &str,
        current_turn: u64,
        ttl_turns: Option<u64>,
    ) -> Option<ContextPinLease> {
        let key = Self::normalize_target(target);
        if key.is_empty() {
            return None;
        }
        let expiry = ttl_turns.map(|ttl| {
            let clamped = ttl.clamp(1, crate::PIN_LEASE_MAX_TTL_TURNS);
            current_turn.saturating_add(clamped)
        });
        if let Some(existing) = self.leases.get_mut(&key) {
            existing.refcount = existing.refcount.saturating_add(1);
            if !reason.trim().is_empty() {
                existing.reason = reason.trim().to_string();
            }
            existing.expires_at_turn = match (existing.expires_at_turn, expiry) {
                (None, _) | (_, None) => None,
                (Some(a), Some(b)) => Some(a.max(b)),
            };
            return Some(existing.clone());
        }
        if self.leases.len() >= crate::PIN_LEASE_MAX_PER_SESSION {
            // Evict the oldest-created pin deterministically when bounded cap is reached.
            if let Some(oldest_key) = self
                .leases
                .iter()
                .min_by_key(|(_, l)| l.created_turn)
                .map(|(k, _)| k.clone())
            {
                self.leases.remove(&oldest_key);
            }
        }
        let lease = ContextPinLease {
            target: key.clone(),
            reason: reason.trim().to_string(),
            refcount: 1,
            created_turn: current_turn,
            expires_at_turn: expiry,
        };
        self.leases.insert(key, lease.clone());
        Some(lease)
    }

    pub fn unpin(&mut self, target: &str) -> bool {
        let key = Self::normalize_target(target);
        let Some(existing) = self.leases.get_mut(&key) else {
            return false;
        };
        existing.refcount = existing.refcount.saturating_sub(1);
        if existing.refcount == 0 {
            self.leases.remove(&key);
        }
        true
    }

    pub fn expire_leases(&mut self, current_turn: u64) -> usize {
        let before = self.leases.len();
        self.leases
            .retain(|_, lease| lease.expires_at_turn.is_none_or(|exp| current_turn < exp));
        before.saturating_sub(self.leases.len())
    }

    pub fn active_pins(&self) -> Vec<ContextPinLease> {
        self.leases.values().cloned().collect()
    }

    pub fn protected_targets(&self) -> std::collections::BTreeSet<String> {
        self.leases.keys().cloned().collect()
    }
}

/// Deterministic cross-session / subagent handoff packet (`context_inspect(action="handoff")`),
/// available universally regardless of `zpowers` mode.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UniversalHandoffPacket {
    pub session_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_head_id: Option<String>,
    pub active_goal: String,
    #[serde(default)]
    pub files_read: Vec<String>,
    #[serde(default)]
    pub files_modified: Vec<String>,
    #[serde(default)]
    pub active_pins: Vec<ContextPinLease>,
    #[serde(default)]
    pub verified_fix_lessons: Vec<String>,
    #[serde(default)]
    pub unresolved_errors: Vec<String>,
    #[serde(default)]
    pub pending_tasks: Vec<String>,
    #[serde(default)]
    pub session_var_keys: Vec<String>,
    pub markdown: String,
}

/// Computes a deterministic RFC 2104 HMAC-SHA256 KV-cache isolation salt (`cache_salt`)
/// mitigating CVE-2025-46570 cross-session / cross-tenant KV prefix timing leaks.
pub fn compute_kv_cache_salt(signing_key: &[u8], session_id: &str, model_id: &str) -> String {
    let payload = format!("zenko-kv-salt-v1|{session_id}|{model_id}");
    let mac = crate::security::hmac_sha256_bytes(signing_key, payload.as_bytes());
    let full = hex::encode(mac);
    full.get(..32).unwrap_or(&full).to_string()
}

/// Deterministic FNV-1a session-to-KV-slot assignment (`id_slot` in `0..slot_count`) for
/// `llama-server` / `ik_llama.cpp`, eliminating KV slot thrashing across concurrent sessions.
pub fn compute_deterministic_llama_slot(session_id: &str, slot_count: usize) -> i32 {
    let slots = slot_count.clamp(
        crate::LLAMA_CPP_SLOTS_DEFAULT_COUNT,
        crate::LLAMA_CPP_SLOTS_MAX_COUNT,
    );
    if slots <= 1 {
        return 0;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in session_id.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h % (slots as u64)) as i32
}

/// Computes bounded `llama-server` `n_keep` prefix pin count from estimated Tier-1+Tier-2 prefix
/// tokens and active `n_ctx` so server context shifting never evicts the frozen system prefix.
pub fn compute_llama_n_keep(prefix_tokens: usize, context_window: usize) -> Option<u32> {
    if context_window == 0 || prefix_tokens == 0 {
        return None;
    }
    let max_keep = ((context_window as f64) * crate::LLAMA_CPP_N_KEEP_MAX_RATIO) as u32;
    if max_keep < crate::LLAMA_CPP_N_KEEP_MIN_TOKENS {
        return None;
    }
    let raw = u32::try_from(prefix_tokens).unwrap_or(max_keep);
    Some(raw.clamp(crate::LLAMA_CPP_N_KEEP_MIN_TOKENS, max_keep))
}

/// Per-layer scrub tally inside a signed multi-layer `ErasureReceipt`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErasureLayerSummary {
    pub layer: String,
    pub matched: usize,
    pub scrubbed: usize,
}

/// Cryptographically signed multi-layer semantic erasure receipt (`ErasureCoordinator`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErasureReceipt {
    pub receipt_id: String,
    pub query: String,
    pub reason: String,
    pub dry_run: bool,
    pub layers: Vec<ErasureLayerSummary>,
    pub total_matched: usize,
    pub total_scrubbed: usize,
    pub tombstone_created: bool,
    pub zero_residue_verified: bool,
    pub hmac_sha256: String,
    pub timestamp: DateTime<Utc>,
}

/// Edge type for Zenko's zero-embedding Union-Find `GlossaryGraph`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlossaryLinkKind {
    SynonymOf,
    Defines,
    RelatedTo,
}

impl GlossaryLinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SynonymOf => "synonym_of",
            Self::Defines => "defines",
            Self::RelatedTo => "related_to",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "synonym" | "synonym_of" | "alias" | "aka" => Self::SynonymOf,
            "defines" | "definition" | "means" => Self::Defines,
            _ => Self::RelatedTo,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryLink {
    pub source: String,
    pub target: String,
    pub kind: GlossaryLinkKind,
}

/// Analytical verdict for pre-spawn subagent cost-benefit evaluation (`EvaluateSubagentSplit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentSplitVerdict {
    Approve,
    InlinePreferred,
}

impl SubagentSplitVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::InlinePreferred => "inline_preferred",
        }
    }
}

/// Analytical pre-spawn ROI report comparing cold child bootstrap cost against parent context pressure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSplitEvaluation {
    pub verdict: SubagentSplitVerdict,
    pub parent_fill_ratio: f64,
    pub cold_bootstrap_tokens: usize,
    pub estimated_child_work_tokens: usize,
    pub inline_marginal_cost_tokens: f64,
    pub split_total_cost_tokens: f64,
    pub net_token_savings: f64,
    pub reason: String,
}

/// Returns `$PATH` directories augmented with existing standard user binary directories
/// (`~/.local/bin`, `~/.cargo/bin`, `~/bin`) so GUI `.desktop` sessions discover user-installed
/// apps and companion CLIs (e.g. `zuno-mcp`) consistently.
pub fn augmented_user_path_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|raw| std::env::split_paths(&raw).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        for sub in crate::STANDARD_USER_BIN_SUBDIRS {
            let cand = home.join(sub);
            if cand.is_dir() && !dirs.iter().any(|existing| existing == &cand) {
                dirs.push(cand);
            }
        }
    }
    dirs
}

/// Joins `augmented_user_path_dirs()` back into a platform-native `PATH` value.
pub fn augmented_user_path_env() -> Option<std::ffi::OsString> {
    let dirs = augmented_user_path_dirs();
    if dirs.is_empty() {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

#[cfg(test)]
mod workflow_stage_argv_tests {
    use super::*;

    #[test]
    fn workflow_stage_deserializes_string_and_single_element_commands_and_name_alias() {
        assert_eq!(
            split_argv_deterministic("echo 'hello world' \"foo bar\""),
            vec!["echo", "hello world", "foo bar"]
        );
        let from_str: WorkflowStage = serde_json::from_value(serde_json::json!({
            "id": "s1",
            "name": "Echo check",
            "kind": "deterministic",
            "command": "echo wf_367_ok"
        }))
        .expect("deserialize string command + name alias");
        assert_eq!(from_str.title, "Echo check");
        assert_eq!(from_str.command, vec!["echo", "wf_367_ok"]);

        let from_single_elem: WorkflowStage = serde_json::from_value(serde_json::json!({
            "id": "s2",
            "title": "Verify gate",
            "kind": "verify_gate",
            "command": ["echo wf_367_ok"]
        }))
        .expect("deserialize single-element whitespace command");
        assert_eq!(from_single_elem.command, vec!["echo", "wf_367_ok"]);
    }
}
