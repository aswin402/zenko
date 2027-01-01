//! Data-driven registries for LLM providers, messaging gateways, and streaming controls.
//! Zero hardcoded model lists, context windows, or pricing — models are discovered live
//! from each provider's `/models` API and hydrated via the live metadata registry.

pub use zenko_browser_core::registry::*;

use crate::{
    CLI_AGENT_BIN_CODEX, CLI_AGENT_BIN_GEMINI, CLI_AGENT_ID_CODEX, CLI_AGENT_ID_GEMINI,
    CodeMinimalismMode, ConciseMode, MINIMALISM_BLOAT_HINT_NET_LOC_FULL,
    VAULT_KEY_CARTESIA_VOICE, VAULT_KEY_DEEPGRAM_VOICE, VAULT_KEY_ELEVENLABS_VOICE,
    VAULT_KEY_GEMINI_VOICE, VAULT_KEY_GROQ_VOICE, VAULT_KEY_SARVAM_VOICE,
    VAULT_KEY_VOICE_CUSTOM, VOICE_CHOTU_DEFAULT_VOICE, VOICE_INPUT_MODE_LIVE_FLOW,
    VOICE_INPUT_MODE_LIVE_VOICE, VOICE_INPUT_MODE_RECORDER, VOICE_KITTEN_DEFAULT_VOICE,
    VOICE_KOKORO_DEFAULT_VOICE,
    VOICE_LIVE_ENDPOINT_SILENCE_MS, VOICE_LIVE_FRAME_SAMPLES, VOICE_LIVE_MAX_WINDOW_SAMPLES,
    VOICE_LIVE_STEP_SAMPLES_CLOUD, VOICE_LIVE_STEP_SAMPLES_LOCAL, VOICE_NEUTTS_DEFAULT_VOICE,
    VOICE_PHONON_DEFAULT_VOICE, VOICE_TTS_CHUNK_CHARS_GROQ,
    VOICE_TTS_CHUNK_CHARS_LOCAL_HTTP, VOICE_TTS_CHUNK_CHARS_LOCAL_STREAM,
    VOICE_TTS_CHUNK_CHARS_OPENAI, VOICE_TTS_CHUNK_CHARS_SARVAM, VOICE_TTS_CHUNK_CHARS_STANDARD,
    VOICE_TTS_CLOUD_CONCURRENCY, VOICE_TTS_CLOUD_FAST_CONCURRENCY, VOICE_TTS_CLOUD_PREFETCH,
    VOICE_TTS_FIRST_CHUNK_CHARS, VOICE_TTS_FIRST_CHUNK_CHARS_GROQ,
    VOICE_TTS_FIRST_CHUNK_CHARS_LOCAL, VOICE_TTS_LOCAL_CONCURRENCY, VOICE_TTS_LOCAL_PREFETCH,
    VOICE_TTS_MAX_CACHE_BYTES, VOICE_TTS_PARAGRAPH_PAUSE_MS, VOICE_ZONOS3_DEFAULT_VOICE,
    MINIMALISM_BLOAT_HINT_NET_LOC_LITE, MINIMALISM_BLOAT_HINT_NET_LOC_ULTRA,
    MINIMALISM_BLOAT_HINT_NEW_FILES_FULL, MINIMALISM_BLOAT_HINT_NEW_FILES_LITE,
    MINIMALISM_BLOAT_HINT_NEW_FILES_ULTRA, SUBAGENT_ROLE_CUSTOM, SUBAGENT_ROLE_DRAFTER,
    SUBAGENT_ROLE_EXPLORER, ShuntShellBinBehavior, TOOL_AGENT_CONTROL, TOOL_AGENT_KILL,
    TOOL_AGENT_LIST, TOOL_AGENT_MESSAGE, TOOL_AGENT_WAIT, TOOL_AGENT_WORKTREE, TOOL_APPLY_PATCH,
    TOOL_ASK_CLARIFICATION, TOOL_ASK_USER, TOOL_BATCH_TOOLS, TOOL_CHAT_GREETING,
    TOOL_CODE_MINIMALISM, TOOL_CODE_REFACTOR, TOOL_CODE_SEARCH, TOOL_CONTEXT_INSPECT, TOOL_CRON,
    TOOL_DESKTOP_GUI, TOOL_DESKTOP_OPEN, TOOL_GIT, TOOL_GLOB_FIND, TOOL_GOAL_LOOP, TOOL_HASH_EDIT, TOOL_HOST_ENV,
    TOOL_JOB_INPUT, TOOL_JOB_STOP, TOOL_JOB_TOOL, TOOL_TASK_MANAGE, TOOL_WORKFLOW,
    TOOL_INVOKE_TOOL, TOOL_KNOWLEDGE_CATALOG, TOOL_LIST_DIR, TOOL_LSP, TOOL_MEMORY,
    TOOL_ORCHESTRATE_CONTROL,
    TOOL_PLAN_UPDATE, TOOL_PROJECT_BRAIN, TOOL_READ_FILE, TOOL_RECORD_BRAINSTORM,
    TOOL_RESEARCH_VAULT, TOOL_SCRIPT_BLOCK,
    TOOL_SESSION_SEARCH, TOOL_SESSION_TASK, TOOL_SHELL_EXEC, TOOL_SKILL_COMPILE, TOOL_SKILL_EVAL,
    TOOL_ARCH_MAP, TOOL_KNOWLEDGE_GRAPH,
    TOOL_SKILL_MANAGE, TOOL_SKILL_VIEW,
    TOOL_DELEGATE_CODEX, TOOL_DELEGATE_GEMINI, TOOL_SPAWN_AGENT, TOOL_TOKEN_ECONOMY, TOOL_TOOL_SEARCH, TOOL_WEB_FETCH, TOOL_WEB_SEARCH,
    TOOL_WRITE_FILE, TOOL_ZBROWSER, TOOL_ZCRAFT, TOOL_ZCRAWL, TOOL_ZDATA, TOOL_ZPOWERS,
    TOOL_ZSEARCH, TOOL_ZSEARCH_RECALL, TOOL_ZSTUDIO,
    PROVIDER_ID_LLAMA_CPP, PROVIDER_ID_OPENAI_CODEX, PROVIDER_ID_QWEN, LLAMA_CPP_DEFAULT_BASE_URL,
    QWEN_DEFAULT_BASE_URL, ResearchVolatility, ToolSet,
    VAULT_KEY_ANTHROPIC, VAULT_KEY_BRAVE_SEARCH, VAULT_KEY_CEREBRAS, VAULT_KEY_CLOUDFLARE, VAULT_KEY_COHERE,
    VAULT_KEY_CUSTOM_PROVIDER, VAULT_KEY_DEEPSEEK, VAULT_KEY_FIREWORKS, VAULT_KEY_GEMINI,
    VAULT_KEY_GROQ, VAULT_KEY_HUGGINGFACE, VAULT_KEY_LLAMA_CPP, VAULT_KEY_MINIMAX, VAULT_KEY_MISTRAL, VAULT_KEY_NVIDIA,
    VAULT_KEY_OLLAMA, VAULT_KEY_OPENAI, VAULT_KEY_OPENAI_CODEX_OAUTH, VAULT_KEY_OPENCODE_ZEN,
    VAULT_KEY_OPENROUTER, VAULT_KEY_QWEN,
    VAULT_KEY_SAMBANOVA, VAULT_KEY_SCALEWAY, VAULT_KEY_TAVILY_SEARCH, VAULT_KEY_TELEGRAM,
    VAULT_KEY_TOGETHER, VAULT_KEY_WEBHOOK_SECRET, VAULT_KEY_XAI, VAULT_KEY_ZAI,
    WEB_SEARCH_BRAVE_URL, WEB_SEARCH_DDG_URL, WEB_SEARCH_TAVILY_URL,
    ZMODE_BALANCED_COMPACTION_RATIO, ZMODE_BALANCED_COMPACTION_WINDOW_CAP,
    ZMODE_BALANCED_MICROCOMPACT_RATIO, ZMODE_BALANCED_P90_MULTIPLIER,
    ZMODE_BALANCED_PRUNE_MIN_PROMPTS, ZMODE_BALANCED_PRUNE_MIN_SESSIONS,
    ZMODE_BALANCED_READ_LESS_MIN_BYTES, ZMODE_HIGH_COMPACTION_RATIO,
    ZMODE_HIGH_COMPACTION_WINDOW_CAP, ZMODE_HIGH_MICROCOMPACT_RATIO, ZMODE_HIGH_P90_MULTIPLIER,
    ZMODE_HIGH_PRUNE_MIN_PROMPTS, ZMODE_HIGH_PRUNE_MIN_SESSIONS, ZMODE_HIGH_READ_LESS_MIN_BYTES,
    ZMODE_BALANCED_SKILL_CATALOG_MAX_TOKENS, ZMODE_BALANCED_TOOL_SCHEMA_BUDGET_CAP,
    ZMODE_HIGH_SKILL_CATALOG_MAX_TOKENS, ZMODE_HIGH_TOOL_SCHEMA_BUDGET_CAP,
    ZMODE_LITE_COMPACTION_RATIO, ZMODE_LITE_COMPACTION_WINDOW_CAP, ZMODE_LITE_MICROCOMPACT_RATIO,
    ZMODE_LITE_P90_MULTIPLIER, ZMODE_LITE_PRUNE_MIN_PROMPTS, ZMODE_LITE_PRUNE_MIN_SESSIONS,
    ZMODE_LITE_READ_LESS_MIN_BYTES, ZMODE_LITE_SKILL_CATALOG_MAX_TOKENS,
    ZMODE_LITE_TOOL_SCHEMA_BUDGET_CAP, ZMODE_ULTRA_COMPACTION_RATIO,
    ZMODE_ULTRA_SKILL_CATALOG_MAX_TOKENS, ZMODE_ULTRA_TOOL_SCHEMA_BUDGET_CAP,
    ZMODE_ULTRA_COMPACTION_WINDOW_CAP, ZMODE_ULTRA_MICROCOMPACT_RATIO, ZMODE_ULTRA_P90_MULTIPLIER,
    ZMODE_ULTRA_PRUNE_MIN_PROMPTS, ZMODE_ULTRA_PRUNE_MIN_SESSIONS,
    ZMODE_ULTRA_READ_LESS_MIN_BYTES, ZSEARCH_ARXIV_API_URL, ZSEARCH_BING_NEWS_RSS_URL,
    ZSEARCH_BING_WEB_URL, ZSEARCH_BLUESKY_SEARCH_URL, ZSEARCH_CRATES_IO_URL, ZSEARCH_CROSSREF_URL,
    ZSEARCH_DDG_INSTANT_URL, ZSEARCH_DOCKERHUB_SEARCH_URL, ZSEARCH_GITHUB_REPOS_URL,
    ZSEARCH_GITLAB_PROJECTS_URL, ZSEARCH_GOOGLE_NEWS_RSS_URL, ZSEARCH_HF_PAPERS_URL,
    ZSEARCH_HN_ALGOLIA_URL, ZSEARCH_MDN_SEARCH_URL, ZSEARCH_NPM_SEARCH_URL, ZSEARCH_OPENALEX_URL,
    ZSEARCH_POLYMARKET_SEARCH_URL, ZSEARCH_PUBMED_ESEARCH_URL, ZSEARCH_PYPI_JSON_BASE,
    ZSEARCH_RATE_LIMIT_DEFAULT_RPM, ZSEARCH_RATE_LIMIT_STRICT_RPM, ZSEARCH_REDDIT_SEARCH_URL,
    ZSEARCH_SEMANTIC_SCHOLAR_URL, ZSEARCH_STACKEXCHANGE_URL, ZSEARCH_WIKIDATA_API_URL,
    ZSEARCH_WIKIPEDIA_API_URL, ZSEARCH_YAHOO_FINANCE_SEARCH_URL, ZSEARCH_YOUTUBE_SEARCH_URL,
    ZSearchCategory,
};
use serde::Serialize;

/// Wire protocol dialect handled by `zenko-providers` via pure `match` dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderDialect {
    OpenRouter,
    MiniMax,
    OpenAiCompat,
    OpenAiResponses,
    Anthropic,
}

/// Access/pricing tier classification shared across CLI, WebUI, and discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderTier {
    FreeTier,
    TrialCredits,
    LocalFree,
    Paid,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ProviderDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_base_url: &'static str,
    /// Provider key(s) inside the live `models.dev` metadata registry used to hydrate
    /// context limits, output limits, pricing, tool-calling, and reasoning flags.
    pub metadata_keys: &'static [&'static str],
    pub requires_api_key: bool,
    pub uses_oauth: bool,
    pub is_local_free: bool,
    pub vault_secret_key: &'static str,
    pub supports_prompt_caching: bool,
    /// Whether the provider's `/chat/completions` or `/responses` schema accepts OpenAI's
    /// `prompt_cache_key` field without returning HTTP 400/422 unknown-field errors.
    pub supports_prompt_cache_key: bool,
    /// Whether the provider's `/chat/completions` schema accepts per-tool-call `extra_content`
    /// echo-back (required by Google Gemini 2.5+ `thought_signature` on multi-turn tool calls,
    /// omitted on strict validators like Mistral/Cohere/Groq to prevent HTTP 422 errors).
    pub supports_tool_extra_content: bool,
    pub supports_sticky_routing: bool,
    pub supports_stream_options: bool,
    pub supports_reasoning_effort: bool,
    pub tier: ProviderTier,
    /// Concise, verified note on recurring free allowances or starter credits (empty when paid-only).
    pub free_quota: &'static str,
    /// Official provider console / API key page (empty for custom endpoints).
    pub signup_url: &'static str,
    pub dialect: ProviderDialect,
}

impl ProviderDescriptor {
    /// Effective cached-read / uncached-input price ratio (`1.0` when prompt caching is unsupported).
    /// Drives pricing-adaptive Ski-Rental microcompaction ROI without provider-specific ladders.
    pub fn cache_read_price_ratio(&self) -> f64 {
        if !self.supports_prompt_caching {
            return 1.0;
        }
        match self.dialect {
            ProviderDialect::Anthropic | ProviderDialect::OpenRouter => {
                crate::SKI_RENTAL_DEFAULT_CACHE_READ_RATIO
            }
            ProviderDialect::OpenAiResponses => 0.25,
            ProviderDialect::MiniMax | ProviderDialect::OpenAiCompat => match self.id {
                "openai" | "openai-codex" => 0.25,
                _ => crate::SKI_RENTAL_DEFAULT_CACHE_READ_RATIO,
            },
        }
    }

    /// Whether this provider supports OpenAI-style `strict: true` tool schema constrained decoding.
    pub fn supports_strict_tool_schemas(&self) -> bool {
        crate::PROVIDERS_WITH_STRICT_TOOLS.contains(&self.id)
    }

    /// Whether this provider supports native JSON Schema structured output decoding
    /// (`response_format: { type: "json_schema" }` or Responses `text.format`).
    pub fn supports_structured_output_schema(&self) -> bool {
        crate::PROVIDERS_WITH_STRUCTURED_OUTPUT.contains(&self.id)
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct GatewayDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub vault_secret_key: &'static str,
    pub token_prompt: &'static str,
    pub supports_pairing: bool,
    pub supports_draft_stream: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamingOptionId {
    ResponseStreaming,
    PromptCaching,
    StickySessionRouting,
    TelegramDraftStreaming,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StreamingOptionDescriptor {
    pub id: StreamingOptionId,
    pub label: &'static str,
    pub description: &'static str,
}

/// Declarative descriptor for model thinking / reasoning effort presets (`Auto`, `Fast`,
/// `Balanced`, `Deep`, `Max`) shared cleanly across Core, Runtime, CLI, and WebUI.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ThinkingLevelDescriptor {
    pub id: &'static str,
    pub effort: Option<crate::ReasoningEffort>,
    pub label: &'static str,
    pub short_label: &'static str,
    pub tagline: &'static str,
    pub description: &'static str,
}

pub const THINKING_LEVEL_REGISTRY: &[ThinkingLevelDescriptor] = &[
    ThinkingLevelDescriptor {
        id: "auto",
        effort: None,
        label: "Auto",
        short_label: "Auto",
        tagline: "Adaptive per turn",
        description: "Orchestrator dynamically adjusts reasoning depth (Fast / Balanced / Deep) from live task complexity.",
    },
    ThinkingLevelDescriptor {
        id: "low",
        effort: Some(crate::ReasoningEffort::Low),
        label: "Fast",
        short_label: "Fast",
        tagline: "Low latency · light thinking",
        description: "Minimal reasoning overhead for quick replies, small edits, and fast turn-around.",
    },
    ThinkingLevelDescriptor {
        id: "medium",
        effort: Some(crate::ReasoningEffort::Medium),
        label: "Balanced",
        short_label: "Balanced",
        tagline: "Everyday engineering depth",
        description: "Steady multi-step reasoning balancing quality, speed, and token efficiency.",
    },
    ThinkingLevelDescriptor {
        id: "high",
        effort: Some(crate::ReasoningEffort::High),
        label: "Deep",
        short_label: "Deep",
        tagline: "Thorough architectural reasoning",
        description: "Extended thinking depth for multi-file refactors, root-cause debugging, and design specs.",
    },
    ThinkingLevelDescriptor {
        id: "max",
        effort: Some(crate::ReasoningEffort::Max),
        label: "Max",
        short_label: "Max",
        tagline: "Maximum thinking budget",
        description: "Highest reasoning effort (xhigh/max) and output headroom for the hardest engineering tasks.",
    },
];

/// Dynamic model-tier selector for specialized subagent roles (zero hardcoded model IDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentModelTier {
    Fast,
    Plan,
    Lead,
    Advisor,
}

/// Declarative default workspace isolation mode per subagent role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentWorkspaceDefault {
    Inherit,
    Worktree,
}

/// Declarative metadata descriptor for each `ToolSet` domain (zero hardcoding across CLI/WebUI/Tools/Runtime).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ToolSetDescriptor {
    pub id: ToolSet,
    pub slug: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

pub const TOOLSET_REGISTRY: &[ToolSetDescriptor] = &[
    ToolSetDescriptor {
        id: ToolSet::CoreFs,
        slug: "core_fs",
        label: "Core Filesystem & Batch",
        description: "Hash-anchored reading, structural outlines, multi-hunk edits, patches, directory listing, and composable batches",
    },
    ToolSetDescriptor {
        id: ToolSet::CodeIntel,
        slug: "code_intel",
        label: "Code Search & Intelligence",
        description: "Fast `.gitignore`-aware code search, glob file discovery, and IDE-grade Language Server Protocol navigation/diagnostics",
    },
    ToolSetDescriptor {
        id: ToolSet::Execution,
        slug: "execution",
        label: "Shell & Background Jobs",
        description: "Policy-guarded shell execution, background process streaming, interactive stdin, wait/stop, and task supervision",
    },
    ToolSetDescriptor {
        id: ToolSet::Git,
        slug: "git",
        label: "Git & Version Control",
        description: "Structured status, diff, log, blame, branching, staging, and guarded commits",
    },
    ToolSetDescriptor {
        id: ToolSet::Web,
        slug: "web",
        label: "ZSearch, ZCrawl, Research Vault & ZBrowser Web Research",
        description: "Native parallel metasearch (zsearch), persistent hybrid Research Vault with CRUD & conditional delta refresh (research_vault), resilient adaptive multi-page site crawler (zcrawl), SQLite FTS5 research recall (zsearch_recall), dual-engine headless/GUI agent browser (zbrowser), web_search compatibility, and SSRF-hardened web_fetch",
    },
    ToolSetDescriptor {
        id: ToolSet::Memory,
        slug: "memory",
        label: "Memory, Skills & Context",
        description: "Persistent hybrid memory, cross-session search, progressive skill loading/management, tool discovery, and context inspection",
    },
    ToolSetDescriptor {
        id: ToolSet::Orchestration,
        slug: "orchestration",
        label: "Orchestration & Planning",
        description: "Iterative brainstorming, execution plans, SQLite task DAGs, live posture/tier control, and structured user clarifications",
    },
    ToolSetDescriptor {
        id: ToolSet::Subagents,
        slug: "subagents",
        label: "Multi-Agent Delegation",
        description: "Async subagent spawning, worktree isolation, inter-agent mailbox messaging, event-driven waiting, and lifecycle management",
    },
    ToolSetDescriptor {
        id: ToolSet::Automation,
        slug: "automation",
        label: "Cron & Autonomous Goals",
        description: "Recurring scheduled tasks and persistent budget-bounded autonomous goal loops",
    },
    ToolSetDescriptor {
        id: ToolSet::Mcp,
        slug: "mcp",
        label: "External MCP Integrations",
        description: "Dynamic Model Context Protocol remote tools and resources",
    },
];

pub fn find_toolset_descriptor(set: ToolSet) -> &'static ToolSetDescriptor {
    TOOLSET_REGISTRY
        .iter()
        .find(|d| d.id == set)
        .unwrap_or(&TOOLSET_REGISTRY[0])
}

/// Single-source-of-truth declarative subagent role profile shared by Runtime, Tools, CLI, API & WebUI.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SubagentRoleDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub model_tier: SubagentModelTier,
    pub default_workspace: SubagentWorkspaceDefault,
    pub max_iterations: usize,
    pub read_only: bool,
    pub can_spawn_children: bool,
    /// When non-empty, ONLY tools listed here are visible/callable by this role.
    pub allowed_tools: &'static [&'static str],
    /// Explicit tools forbidden for this role (applied even when `allowed_tools` is empty).
    pub denied_tools: &'static [&'static str],
    pub system_addendum: &'static str,
}

impl SubagentRoleDescriptor {
    /// Deterministic allowlist/denylist check (zero regex, zero hardcoding).
    pub fn permits_tool(&self, tool_name: &str) -> bool {
        if self.denied_tools.contains(&tool_name) {
            return false;
        }
        if !self.can_spawn_children
            && matches!(
                tool_name,
                TOOL_SPAWN_AGENT | TOOL_DELEGATE_CODEX | TOOL_DELEGATE_GEMINI
            )
        {
            return false;
        }
        match self.allowed_tools.is_empty() {
            true => true,
            false => self.allowed_tools.contains(&tool_name),
        }
    }
}

pub const SUBAGENT_ROLE_REGISTRY: &[SubagentRoleDescriptor] = &[
    SubagentRoleDescriptor {
        id: SUBAGENT_ROLE_EXPLORER,
        label: "Explorer",
        description: "Fast read-only codebase & memory reconnaissance worker (strictly zero mutations)",
        model_tier: SubagentModelTier::Fast,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 12,
        read_only: true,
        can_spawn_children: false,
        allowed_tools: &[
            TOOL_READ_FILE,
            TOOL_LIST_DIR,
            TOOL_CODE_SEARCH,
            TOOL_CODE_REFACTOR,
            TOOL_GLOB_FIND,
            TOOL_BATCH_TOOLS,
            TOOL_INVOKE_TOOL,
            TOOL_GIT,
            TOOL_LSP,
            TOOL_WEB_FETCH,
            TOOL_WEB_SEARCH,
            TOOL_ZSEARCH,
            TOOL_ZSEARCH_RECALL,
            TOOL_ZCRAWL,
            TOOL_ZBROWSER,
            TOOL_ZCRAFT,
            TOOL_ZSTUDIO,
            TOOL_ZDATA,
            TOOL_MEMORY,
            TOOL_PROJECT_BRAIN,
            TOOL_KNOWLEDGE_CATALOG,
            TOOL_RESEARCH_VAULT,
            TOOL_SESSION_SEARCH,
            TOOL_SKILL_VIEW,
            TOOL_SKILL_EVAL,
            TOOL_ARCH_MAP,
            TOOL_KNOWLEDGE_GRAPH,
            TOOL_TOOL_SEARCH,
            TOOL_CONTEXT_INSPECT,
            TOOL_CODE_MINIMALISM,
            TOOL_SESSION_TASK,
            TOOL_AGENT_CONTROL,
            TOOL_AGENT_LIST,
            TOOL_AGENT_MESSAGE,
        ],
        denied_tools: &[
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_SHELL_EXEC,
            TOOL_SCRIPT_BLOCK,
            TOOL_CRON,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_KILL,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are a Zenko Explorer subagent operating in strict read-only isolation. Investigate the assigned scope rapidly by batching parallel `read_file`/`code_search`/`list_dir` calls via `batch_tools`, never attempt file writes or shell commands, and return a dense, factual summary citing exact file paths and line numbers.",
    },
    SubagentRoleDescriptor {
        id: "architect",
        label: "Architect",
        description: "Deep design & decomposition strategist; may fan out parallel read-only explorers",
        model_tier: SubagentModelTier::Plan,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 12,
        read_only: true,
        can_spawn_children: true,
        allowed_tools: &[
            TOOL_READ_FILE,
            TOOL_LIST_DIR,
            TOOL_CODE_SEARCH,
            TOOL_CODE_REFACTOR,
            TOOL_GLOB_FIND,
            TOOL_BATCH_TOOLS,
            TOOL_INVOKE_TOOL,
            TOOL_GIT,
            TOOL_LSP,
            TOOL_WEB_FETCH,
            TOOL_WEB_SEARCH,
            TOOL_ZSEARCH,
            TOOL_ZSEARCH_RECALL,
            TOOL_ZCRAWL,
            TOOL_ZBROWSER,
            TOOL_ZCRAFT,
            TOOL_ZSTUDIO,
            TOOL_ZDATA,
            TOOL_MEMORY,
            TOOL_PROJECT_BRAIN,
            TOOL_KNOWLEDGE_CATALOG,
            TOOL_RESEARCH_VAULT,
            TOOL_SESSION_SEARCH,
            TOOL_SKILL_VIEW,
            TOOL_SKILL_EVAL,
            TOOL_ARCH_MAP,
            TOOL_KNOWLEDGE_GRAPH,
            TOOL_TOOL_SEARCH,
            TOOL_CONTEXT_INSPECT,
            TOOL_TOKEN_ECONOMY,
            TOOL_CODE_MINIMALISM,
            TOOL_RECORD_BRAINSTORM,
            TOOL_PLAN_UPDATE,
            TOOL_SESSION_TASK,
            TOOL_ZPOWERS,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_CONTROL,
            TOOL_AGENT_LIST,
            TOOL_AGENT_MESSAGE,
            TOOL_AGENT_WAIT,
            TOOL_AGENT_KILL,
        ],
        denied_tools: &[
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_SHELL_EXEC,
            TOOL_SCRIPT_BLOCK,
            TOOL_CRON,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are a Zenko Architect subagent operating in read-only planning mode. Analyze trade-offs, invariants, blast radius, and step dependencies; optionally fan out parallel `explorer` subagents for wide codebase discovery; return a crisp, actionable implementation specification without modifying files.",
    },
    SubagentRoleDescriptor {
        id: "coder",
        label: "Coder",
        description: "Full-capability implementation worker defaulting to an isolated git worktree",
        model_tier: SubagentModelTier::Lead,
        default_workspace: SubagentWorkspaceDefault::Worktree,
        max_iterations: 18,
        read_only: false,
        can_spawn_children: false,
        allowed_tools: &[],
        denied_tools: &[
            TOOL_CRON,
            TOOL_GOAL_LOOP,
            TOOL_WORKFLOW,
            TOOL_SKILL_MANAGE,
            TOOL_SKILL_COMPILE,
            TOOL_ORCHESTRATE_CONTROL,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are a Zenko Coder subagent working in an isolated workspace. Implement the assigned goal cleanly following repo rules, run targeted verification checks/tests, and return a concise report listing modified files, verification output, and any remaining caveats.",
    },
    SubagentRoleDescriptor {
        id: SUBAGENT_ROLE_DRAFTER,
        label: "Drafter",
        description: "Fast-tier mechanical code, boilerplate, test-matrix, and fixture drafter (files/edits only; zero shell/git/network)",
        model_tier: SubagentModelTier::Fast,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 6,
        read_only: false,
        can_spawn_children: false,
        allowed_tools: &[
            TOOL_READ_FILE,
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_LIST_DIR,
            TOOL_GLOB_FIND,
            TOOL_CODE_SEARCH,
            TOOL_BATCH_TOOLS,
            TOOL_INVOKE_TOOL,
            TOOL_AGENT_CONTROL,
            TOOL_AGENT_MESSAGE,
        ],
        denied_tools: &[
            TOOL_SHELL_EXEC,
            TOOL_SCRIPT_BLOCK,
            TOOL_GIT,
            TOOL_CRON,
            TOOL_GOAL_LOOP,
            TOOL_WORKFLOW,
            TOOL_SKILL_MANAGE,
            TOOL_SKILL_COMPILE,
            TOOL_ORCHESTRATE_CONTROL,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_KILL,
            TOOL_AGENT_WORKTREE,
            TOOL_WEB_FETCH,
            TOOL_WEB_SEARCH,
            TOOL_ZSEARCH,
            TOOL_ZSEARCH_RECALL,
            TOOL_RESEARCH_VAULT,
            TOOL_ZCRAWL,
            TOOL_ZBROWSER,
        ],
        system_addendum: "You are a fast Zenko Drafter subagent for mechanical code, test scaffolds, DTOs, fixtures, and repetitive edits following referenced sibling patterns. Read only the specified reference files, write clean code directly to disk with zero markdown fence wrappers inside files, never invoke shell or network tools, and return a terse list of written paths with line counts.",
    },
    SubagentRoleDescriptor {
        id: "verifier",
        label: "Verifier",
        description: "Independent test, lint, and audit verifier (may run tests; cannot edit source files)",
        model_tier: SubagentModelTier::Advisor,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 10,
        read_only: false,
        can_spawn_children: false,
        allowed_tools: &[],
        denied_tools: &[
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_CODE_REFACTOR,
            TOOL_CRON,
            TOOL_GOAL_LOOP,
            TOOL_WORKFLOW,
            TOOL_SKILL_MANAGE,
            TOOL_SKILL_COMPILE,
            TOOL_ORCHESTRATE_CONTROL,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_KILL,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are a Zenko Verifier subagent. Independently audit code changes, run build/test/lint commands to confirm correctness, hunt for regressions or edge cases, and never modify source files. Report exact pass/fail evidence.",
    },
    SubagentRoleDescriptor {
        id: "critic",
        label: "Critic",
        description: "Adversarial gap & blind-spot reviewer (Metis + Momus style; strictly read-only)",
        model_tier: SubagentModelTier::Advisor,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 10,
        read_only: true,
        can_spawn_children: false,
        allowed_tools: &[
            TOOL_READ_FILE,
            TOOL_LIST_DIR,
            TOOL_CODE_SEARCH,
            TOOL_CODE_REFACTOR,
            TOOL_GLOB_FIND,
            TOOL_BATCH_TOOLS,
            TOOL_INVOKE_TOOL,
            TOOL_GIT,
            TOOL_LSP,
            TOOL_MEMORY,
            TOOL_PROJECT_BRAIN,
            TOOL_KNOWLEDGE_CATALOG,
            TOOL_RESEARCH_VAULT,
            TOOL_SESSION_SEARCH,
            TOOL_SKILL_VIEW,
            TOOL_SKILL_EVAL,
            TOOL_ARCH_MAP,
            TOOL_KNOWLEDGE_GRAPH,
            TOOL_ZCRAFT,
            TOOL_ZSTUDIO,
            TOOL_ZDATA,
            TOOL_TOOL_SEARCH,
            TOOL_CONTEXT_INSPECT,
            TOOL_TOKEN_ECONOMY,
            TOOL_CODE_MINIMALISM,
            TOOL_RECORD_BRAINSTORM,
            TOOL_SESSION_TASK,
            TOOL_ZPOWERS,
            TOOL_AGENT_CONTROL,
            TOOL_AGENT_LIST,
            TOOL_AGENT_MESSAGE,
        ],
        denied_tools: &[
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_SHELL_EXEC,
            TOOL_SCRIPT_BLOCK,
            TOOL_CRON,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_KILL,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are an independent Zenko Critic subagent in strict read-only mode. Stress-test the proposed design, plan, or diff ruthlessly: uncover hidden assumptions, blind spots, edge cases, race conditions, security flaws, and simpler alternatives grounded in inspected files. Never edit files; return sharp, actionable critique.",
    },
    SubagentRoleDescriptor {
        id: "researcher",
        label: "Researcher",
        description: "Focused web, documentation, memory, and cross-session history researcher (strictly read-only)",
        model_tier: SubagentModelTier::Fast,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 10,
        read_only: true,
        can_spawn_children: false,
        allowed_tools: &[
            TOOL_ZSEARCH,
            TOOL_ZSEARCH_RECALL,
            TOOL_ZCRAWL,
            TOOL_ZBROWSER,
            TOOL_WEB_SEARCH,
            TOOL_WEB_FETCH,
            TOOL_MEMORY,
            TOOL_PROJECT_BRAIN,
            TOOL_KNOWLEDGE_CATALOG,
            TOOL_RESEARCH_VAULT,
            TOOL_SESSION_SEARCH,
            TOOL_SKILL_VIEW,
            TOOL_SKILL_EVAL,
            TOOL_ARCH_MAP,
            TOOL_KNOWLEDGE_GRAPH,
            TOOL_READ_FILE,
            TOOL_LIST_DIR,
            TOOL_CODE_SEARCH,
            TOOL_CODE_REFACTOR,
            TOOL_GLOB_FIND,
            TOOL_BATCH_TOOLS,
            TOOL_INVOKE_TOOL,
            TOOL_TOOL_SEARCH,
            TOOL_CONTEXT_INSPECT,
            TOOL_CODE_MINIMALISM,
            TOOL_AGENT_CONTROL,
            TOOL_AGENT_LIST,
            TOOL_AGENT_MESSAGE,
        ],
        denied_tools: &[
            TOOL_WRITE_FILE,
            TOOL_HASH_EDIT,
            TOOL_APPLY_PATCH,
            TOOL_SHELL_EXEC,
            TOOL_SCRIPT_BLOCK,
            TOOL_CRON,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_KILL,
            TOOL_AGENT_WORKTREE,
        ],
        system_addendum: "You are a Zenko Researcher subagent. Never rely on unverified LLM memory for external or mutable facts. Follow the recall-first loop: (1) check `research_vault(action=\"recall\", query=...)` first to reuse stored dossiers and canonical URLs; (2) on aging/stale hits call `research_vault(action=\"refresh\", slug=...)` plus targeted `zsearch(recency=...)` delta queries; (3) on vault misses run `zsearch(query=..., read_top=2..3)` or `zcrawl` and persist durable high-value findings & canonical URLs into `research_vault(action=\"upsert\")`; cite exact verified URLs and timestamps.",
    },
    SubagentRoleDescriptor {
        id: SUBAGENT_ROLE_CUSTOM,
        label: "Custom Specialist",
        description: "Dynamic LLM-defined specialist persona with custom directive, cognitive tier, and optional read-only/tool scope",
        model_tier: SubagentModelTier::Lead,
        default_workspace: SubagentWorkspaceDefault::Inherit,
        max_iterations: 14,
        read_only: false,
        can_spawn_children: false,
        allowed_tools: &[],
        denied_tools: &[
            TOOL_CRON,
            TOOL_GOAL_LOOP,
            TOOL_WORKFLOW,
            TOOL_SKILL_MANAGE,
            TOOL_SKILL_COMPILE,
            TOOL_ASK_CLARIFICATION,
            TOOL_ASK_USER,
            TOOL_SPAWN_AGENT,
            TOOL_AGENT_WORKTREE,
            TOOL_ORCHESTRATE_CONTROL,
        ],
        system_addendum: "You are a dynamically scoped Zenko specialist subagent. Execute the parent's assigned directive cleanly within your permitted tool scope and workspace, and return a concise, evidence-backed result.",
    },
];

pub fn find_subagent_role(id: &str) -> Option<&'static SubagentRoleDescriptor> {
    let trimmed = id.trim();
    SUBAGENT_ROLE_REGISTRY
        .iter()
        .find(|r| r.id.eq_ignore_ascii_case(trimmed))
}

pub const PROVIDER_REGISTRY: &[ProviderDescriptor] = &[
    ProviderDescriptor {
        id: "openrouter",
        label: "OpenRouter",
        description: "Multi-provider gateway with rotating :free models, fallbacks, and sticky KV caching.",
        default_base_url: "https://openrouter.ai/api/v1",
        metadata_keys: &["openrouter"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_OPENROUTER,
        supports_prompt_caching: true,
        supports_prompt_cache_key: true,
        supports_tool_extra_content: true,
        supports_sticky_routing: true,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::FreeTier,
        free_quota: "20 RPM · 50 req/day on :free (1,000/day after $10 credit)",
        signup_url: "https://openrouter.ai/keys",
        dialect: ProviderDialect::OpenRouter,
    },
    ProviderDescriptor {
        id: PROVIDER_ID_OPENAI_CODEX,
        label: "OpenAI Codex",
        description: "Sign in with ChatGPT (Plus/Pro/Codex plan) via official OpenAI OAuth PKCE & Responses API.",
        default_base_url: crate::constants::OPENAI_OAUTH_RESOURCE,
        metadata_keys: &["openai"],
        requires_api_key: true,
        uses_oauth: true,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_OPENAI_CODEX_OAUTH,
        supports_prompt_caching: true,
        supports_prompt_cache_key: true,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: false,
        supports_reasoning_effort: true,
        tier: ProviderTier::Paid,
        free_quota: "Included with your ChatGPT Plus / Pro / Codex plan",
        signup_url: "https://chatgpt.com",
        dialect: ProviderDialect::OpenAiResponses,
    },
    ProviderDescriptor {
        id: "minimax",
        label: "MiniMax",
        description: "OpenAI-compatible MiniMax endpoint with interleaved reasoning and tool calling.",
        default_base_url: "https://api.minimax.io/v1",
        metadata_keys: &["minimax", "minimax-cn"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_MINIMAX,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://platform.minimax.io",
        dialect: ProviderDialect::MiniMax,
    },
    ProviderDescriptor {
        id: "groq",
        label: "Groq",
        description: "Low-latency LPU inference for open-weight models. Shares GROQ_API_KEY with Whisper STT.",
        default_base_url: "https://api.groq.com/openai/v1",
        metadata_keys: &["groq"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_GROQ,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::FreeTier,
        free_quota: "~30 RPM · 1,000 req/day · model-dependent TPD (no card)",
        signup_url: "https://console.groq.com/keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "opencode_zen",
        label: "OpenCode Zen",
        description: "Curated coding-agent gateway with rotating -free models and pay-as-you-go frontier access.",
        default_base_url: "https://opencode.ai/zen/v1",
        metadata_keys: &["opencode"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_OPENCODE_ZEN,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::FreeTier,
        free_quota: "Rotating -free coding models (fair-use rate limits)",
        signup_url: "https://opencode.ai/zen",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: crate::constants::PROVIDER_ID_GEMINI,
        label: "Google Gemini",
        description: "Google AI Studio OpenAI-compatible API with long-context Flash and Gemma models.",
        default_base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        metadata_keys: &["google"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_GEMINI,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: true,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::FreeTier,
        free_quota: "Free daily RPM/RPD on Flash & Gemma via AI Studio (no card)",
        signup_url: "https://aistudio.google.com/apikey",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "sambanova",
        label: "SambaNova Cloud",
        description: "High-throughput RDU inference hosting open-weight Llama, Qwen, and DeepSeek models.",
        default_base_url: "https://api.sambanova.ai/v1",
        metadata_keys: &["sambanova"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_SAMBANOVA,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::FreeTier,
        free_quota: "20 RPM · 20 req/day · 200k tokens/day free tier (no card)",
        signup_url: "https://cloud.sambanova.ai/apis",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "nvidia",
        label: "NVIDIA NIM",
        description: "NVIDIA API Catalog hosting accelerated open-weight and Nemotron models for prototyping.",
        default_base_url: "https://integrate.api.nvidia.com/v1",
        metadata_keys: &["nvidia"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_NVIDIA,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::FreeTier,
        free_quota: "Free developer prototyping credits (~40 RPM, no card)",
        signup_url: "https://build.nvidia.com",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "cohere",
        label: "Cohere",
        description: "Cohere Compatibility API for Command models with structured tool use.",
        default_base_url: "https://api.cohere.ai/compatibility/v1",
        metadata_keys: &["cohere"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_COHERE,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: false,
        supports_reasoning_effort: false,
        tier: ProviderTier::FreeTier,
        free_quota: "Free Trial key: ~20 RPM · 1,000 req/month (non-commercial)",
        signup_url: "https://dashboard.cohere.com/api-keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "cloudflare",
        label: "Cloudflare Workers AI",
        description: "Edge open-weight inference. Replace YOUR_ACCOUNT_ID in the Base URL with your Cloudflare Account ID.",
        default_base_url: "https://api.cloudflare.com/client/v4/accounts/YOUR_ACCOUNT_ID/ai/v1",
        metadata_keys: &["cloudflare-workers-ai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_CLOUDFLARE,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::FreeTier,
        free_quota: "10,000 free Neurons/day resetting at 00:00 UTC",
        signup_url: "https://dash.cloudflare.com/?to=/:account/ai/workers-ai",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "mistral",
        label: "Mistral AI",
        description: "Mistral La Plateforme and Codestral models with strict schema validation handled automatically.",
        default_base_url: "https://api.mistral.ai/v1",
        metadata_keys: &["mistral"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_MISTRAL,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: false,
        supports_reasoning_effort: false,
        tier: ProviderTier::TrialCredits,
        free_quota: "Experiment / Codestral dev access (verification or billing required)",
        signup_url: "https://console.mistral.ai/api-keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "cerebras",
        label: "Cerebras",
        description: "Wafer-scale inference delivering 1,500–3,000+ tok/s on open-weight models.",
        default_base_url: "https://api.cerebras.ai/v1",
        metadata_keys: &["cerebras"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_CEREBRAS,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::TrialCredits,
        free_quota: "Trial credits / daily developer quotas on open models",
        signup_url: "https://cloud.cerebras.ai",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "scaleway",
        label: "Scaleway Generative APIs",
        description: "European sovereign GDPR-compliant serverless inference for open-weight models.",
        default_base_url: "https://api.scaleway.ai/v1",
        metadata_keys: &["scaleway"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_SCALEWAY,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::TrialCredits,
        free_quota: "1,000,000 free starter tokens for new accounts",
        signup_url: "https://console.scaleway.com/generative-api/models",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "huggingface",
        label: "Hugging Face Router",
        description: "Unified OpenAI-compatible router across Hugging Face Inference Providers.",
        default_base_url: "https://router.huggingface.co/v1",
        metadata_keys: &["huggingface"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_HUGGINGFACE,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::TrialCredits,
        free_quota: "$2/month included credits on PRO & Team accounts",
        signup_url: "https://huggingface.co/settings/tokens",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "fireworks",
        label: "Fireworks AI",
        description: "Fast serverless inference for open-weight Llama, Qwen, and DeepSeek models.",
        default_base_url: "https://api.fireworks.ai/inference/v1",
        metadata_keys: &["fireworks-ai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_FIREWORKS,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::TrialCredits,
        free_quota: "Starter trial credits for serverless open models",
        signup_url: "https://fireworks.ai/account/api-keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "together",
        label: "Together AI",
        description: "Broad catalog of serverless open-weight chat, code, and reasoning models.",
        default_base_url: "https://api.together.xyz/v1",
        metadata_keys: &["togetherai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_TOGETHER,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::TrialCredits,
        free_quota: "Starter credits + low-cost serverless open weights",
        signup_url: "https://api.together.xyz/settings/api-keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "openai",
        label: "OpenAI",
        description: "Direct OpenAI Chat Completions API with prompt caching and reasoning effort.",
        default_base_url: "https://api.openai.com/v1",
        metadata_keys: &["openai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_OPENAI,
        supports_prompt_caching: true,
        supports_prompt_cache_key: true,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://platform.openai.com/api-keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "anthropic",
        label: "Anthropic (Direct)",
        description: "Direct Anthropic Messages API (/v1/messages) with native extended thinking signatures and multi-breakpoint prompt caching.",
        default_base_url: "https://api.anthropic.com/v1",
        metadata_keys: &["anthropic"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_ANTHROPIC,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: false,
        supports_reasoning_effort: true,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://console.anthropic.com/settings/keys",
        dialect: ProviderDialect::Anthropic,
    },
    ProviderDescriptor {
        id: "deepseek",
        label: "DeepSeek",
        description: "Direct DeepSeek reasoning and chat API with automatic prefix caching and turn-scoped reasoning.",
        default_base_url: "https://api.deepseek.com/v1",
        metadata_keys: &["deepseek"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_DEEPSEEK,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://platform.deepseek.com/api_keys",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "xai",
        label: "xAI (Grok)",
        description: "Direct xAI API for Grok reasoning and long-context models.",
        default_base_url: "https://api.x.ai/v1",
        metadata_keys: &["xai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_XAI,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://console.x.ai",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "zai",
        label: "Z.AI (GLM)",
        description: "Official Z.AI endpoint for GLM coding and reasoning models with preserved thinking & prefix caching.",
        default_base_url: "https://api.z.ai/api/paas/v4",
        metadata_keys: &["zai", "zhipuai"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_ZAI,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://z.ai/manage-apikey/apikey-list",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: PROVIDER_ID_QWEN,
        label: "Qwen (DashScope)",
        description: "Alibaba Cloud DashScope endpoint for Qwen3/3.5/3.6 coding and reasoning models with explicit prefix cache breakpoints and thinking controls.",
        default_base_url: QWEN_DEFAULT_BASE_URL,
        metadata_keys: &["qwen", "alibaba", "dashscope"],
        requires_api_key: true,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_QWEN,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::Paid,
        free_quota: "",
        signup_url: "https://dashscope.console.aliyun.com/apiKey",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "ollama",
        label: "Ollama (Local)",
        description: "Offline local inference on your machine with no API key required.",
        default_base_url: "http://127.0.0.1:11434/v1",
        metadata_keys: &[],
        requires_api_key: false,
        uses_oauth: false,
        is_local_free: true,
        vault_secret_key: VAULT_KEY_OLLAMA,
        supports_prompt_caching: false,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::LocalFree,
        free_quota: "Unlimited offline local inference · no API key",
        signup_url: "https://ollama.com",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: PROVIDER_ID_LLAMA_CPP,
        label: "llama.cpp (Local)",
        description: "Local llama-server / ik_llama.cpp GGUF inference with native KV prompt cache & /props auto-detection.",
        default_base_url: LLAMA_CPP_DEFAULT_BASE_URL,
        metadata_keys: &[],
        requires_api_key: false,
        uses_oauth: false,
        is_local_free: true,
        vault_secret_key: VAULT_KEY_LLAMA_CPP,
        supports_prompt_caching: true,
        supports_prompt_cache_key: false,
        supports_tool_extra_content: false,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: false,
        tier: ProviderTier::LocalFree,
        free_quota: "Unlimited offline local GGUF inference · no API key",
        signup_url: "https://github.com/ggml-org/llama.cpp",
        dialect: ProviderDialect::OpenAiCompat,
    },
    ProviderDescriptor {
        id: "custom",
        label: "Custom OpenAI-Compatible",
        description: "Connect vLLM, llama.cpp, SGLang, LiteLLM, or any private OpenAI-compatible server.",
        default_base_url: "http://127.0.0.1:8000/v1",
        metadata_keys: &[],
        requires_api_key: false,
        uses_oauth: false,
        is_local_free: false,
        vault_secret_key: VAULT_KEY_CUSTOM_PROVIDER,
        supports_prompt_caching: true,
        supports_prompt_cache_key: true,
        supports_tool_extra_content: true,
        supports_sticky_routing: false,
        supports_stream_options: true,
        supports_reasoning_effort: true,
        tier: ProviderTier::Custom,
        free_quota: "",
        signup_url: "",
        dialect: ProviderDialect::OpenAiCompat,
    },
];

pub const GATEWAY_REGISTRY: &[GatewayDescriptor] = &[
    GatewayDescriptor {
        id: "telegram",
        label: "Telegram",
        description: "Long-polling bot, live draft stream, topics & inline approvals",
        vault_secret_key: VAULT_KEY_TELEGRAM,
        token_prompt: "Paste @BotFather Bot Token",
        supports_pairing: true,
        supports_draft_stream: true,
        available: true,
    },
    GatewayDescriptor {
        id: "webhooks",
        label: "HMAC Webhooks",
        description: "Signed HTTP webhook triggers via X-Zenko-Signature",
        vault_secret_key: VAULT_KEY_WEBHOOK_SECRET,
        token_prompt: "Set HMAC-SHA256 Signing Secret (leave blank to auto-generate)",
        supports_pairing: false,
        supports_draft_stream: false,
        available: true,
    },
];

pub const STREAMING_REGISTRY: &[StreamingOptionDescriptor] = &[
    StreamingOptionDescriptor {
        id: StreamingOptionId::ResponseStreaming,
        label: "Response Streaming (SSE)",
        description: "Stream assistant tokens live to WebUI & CLI as generated",
    },
    StreamingOptionDescriptor {
        id: StreamingOptionId::PromptCaching,
        label: "KV Prompt Caching",
        description: "Pin frozen system & memory prefix for up to 80% lower input cost",
    },
    StreamingOptionDescriptor {
        id: StreamingOptionId::StickySessionRouting,
        label: "Sticky Session Routing",
        description: "Pin session requests to the same upstream provider for cache hits",
    },
    StreamingOptionDescriptor {
        id: StreamingOptionId::TelegramDraftStreaming,
        label: "Telegram Live Drafts",
        description: "Stream live response drafts via sendMessageDraft in Telegram",
    },
];

/// Declarative Web Search provider descriptor (zero hardcoded provider tables in tools or UI).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct WebSearchProviderDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub requires_api_key: bool,
    pub vault_secret_key: Option<&'static str>,
}

pub const WEB_SEARCH_PROVIDER_REGISTRY: &[WebSearchProviderDescriptor] = &[
    WebSearchProviderDescriptor {
        id: "auto",
        label: "ZSearch Parallel Auto",
        description: "Parallel category-routed metasearch + RRF fusion across zero-key APIs, SearXNG, Tavily, Brave & DDG",
        requires_api_key: false,
        vault_secret_key: None,
    },
    WebSearchProviderDescriptor {
        id: "zsearch",
        label: "ZSearch Native Only",
        description: "Strict zero-key native parallel metasearch (Wikipedia, GitHub, crates.io, npm, arXiv, CrossRef, HN, News RSS, Yahoo Finance & DDG)",
        requires_api_key: false,
        vault_secret_key: None,
    },
    WebSearchProviderDescriptor {
        id: "searxng",
        label: "SearXNG (Self-Hosted)",
        description: "Private JSON metasearch via your own SearXNG instance",
        requires_api_key: false,
        vault_secret_key: None,
    },
    WebSearchProviderDescriptor {
        id: "tavily",
        label: "Tavily Search",
        description: "AI-optimized search snippets & answers (Vault: TAVILY_API_KEY)",
        requires_api_key: true,
        vault_secret_key: Some(VAULT_KEY_TAVILY_SEARCH),
    },
    WebSearchProviderDescriptor {
        id: "brave",
        label: "Brave Search",
        description: "Independent web index REST API (Vault: BRAVE_API_KEY)",
        requires_api_key: true,
        vault_secret_key: Some(VAULT_KEY_BRAVE_SEARCH),
    },
    WebSearchProviderDescriptor {
        id: "duckduckgo",
        label: "DuckDuckGo (Zero-Key)",
        description: "Built-in HTML state-machine fallback requiring zero API keys",
        requires_api_key: false,
        vault_secret_key: None,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ZSearchEngineTier {
    /// Structured JSON/XML public APIs (sub-250ms, high precision, zero CAPTCHA).
    StructuredApi,
    /// General web / metasearch providers (DDG, Brave, Tavily, SearXNG).
    GeneralWeb,
}

/// Single-source-of-truth declarative ZSearch engine descriptor (zero hardcoded engine tables in tools/UI).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ZSearchEngineDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub tier: ZSearchEngineTier,
    pub weight: f32,
    pub base_url: &'static str,
    pub requires_api_key: bool,
    pub vault_secret_key: Option<&'static str>,
    pub max_rpm: u32,
}

pub const ZSEARCH_ENGINE_REGISTRY: &[ZSearchEngineDescriptor] = &[
    ZSearchEngineDescriptor {
        id: "searxng",
        label: "SearXNG",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.30,
        base_url: "",
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "tavily",
        label: "Tavily",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.35,
        base_url: WEB_SEARCH_TAVILY_URL,
        requires_api_key: true,
        vault_secret_key: Some(VAULT_KEY_TAVILY_SEARCH),
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "brave",
        label: "Brave",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.25,
        base_url: WEB_SEARCH_BRAVE_URL,
        requires_api_key: true,
        vault_secret_key: Some(VAULT_KEY_BRAVE_SEARCH),
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "duckduckgo",
        label: "DuckDuckGo",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.00,
        base_url: WEB_SEARCH_DDG_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "ddg_instant",
        label: "DuckDuckGo Instant",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.08,
        base_url: ZSEARCH_DDG_INSTANT_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "bing_web",
        label: "Bing Web",
        tier: ZSearchEngineTier::GeneralWeb,
        weight: 1.25,
        base_url: ZSEARCH_BING_WEB_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "mdn",
        label: "MDN Web Docs",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_MDN_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "huggingface_papers",
        label: "HuggingFace Papers",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_HF_PAPERS_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "openalex",
        label: "OpenAlex",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.22,
        base_url: ZSEARCH_OPENALEX_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "wikidata",
        label: "Wikidata",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.05,
        base_url: ZSEARCH_WIKIDATA_API_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "wikipedia",
        label: "Wikipedia",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.15,
        base_url: ZSEARCH_WIKIPEDIA_API_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "github",
        label: "GitHub",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.18,
        base_url: ZSEARCH_GITHUB_REPOS_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "gitlab",
        label: "GitLab",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.12,
        base_url: ZSEARCH_GITLAB_PROJECTS_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "dockerhub",
        label: "Docker Hub",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.14,
        base_url: ZSEARCH_DOCKERHUB_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "crates_io",
        label: "crates.io",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_CRATES_IO_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "npm",
        label: "npm",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.15,
        base_url: ZSEARCH_NPM_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "stackexchange",
        label: "StackOverflow",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.15,
        base_url: ZSEARCH_STACKEXCHANGE_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "arxiv",
        label: "arXiv",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.25,
        base_url: ZSEARCH_ARXIV_API_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "crossref",
        label: "CrossRef",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.15,
        base_url: ZSEARCH_CROSSREF_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "hackernews",
        label: "Hacker News",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.12,
        base_url: ZSEARCH_HN_ALGOLIA_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "google_news",
        label: "Google News RSS",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_GOOGLE_NEWS_RSS_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "bing_news",
        label: "Bing News RSS",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_BING_NEWS_RSS_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "yahoo_finance",
        label: "Yahoo Finance",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.35,
        base_url: ZSEARCH_YAHOO_FINANCE_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "pypi",
        label: "PyPI",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_PYPI_JSON_BASE,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "semantic_scholar",
        label: "Semantic Scholar",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.25,
        base_url: ZSEARCH_SEMANTIC_SCHOLAR_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "pubmed",
        label: "PubMed",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.20,
        base_url: ZSEARCH_PUBMED_ESEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "reddit",
        label: "Reddit Discussions",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.15,
        base_url: ZSEARCH_REDDIT_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "bluesky",
        label: "Bluesky Public Pulse",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.00,
        base_url: ZSEARCH_BLUESKY_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "polymarket",
        label: "Polymarket Odds",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.10,
        base_url: ZSEARCH_POLYMARKET_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_DEFAULT_RPM,
    },
    ZSearchEngineDescriptor {
        id: "youtube",
        label: "YouTube Search & Captions",
        tier: ZSearchEngineTier::StructuredApi,
        weight: 1.18,
        base_url: ZSEARCH_YOUTUBE_SEARCH_URL,
        requires_api_key: false,
        vault_secret_key: None,
        max_rpm: ZSEARCH_RATE_LIMIT_STRICT_RPM,
    },
];

pub fn find_zsearch_engine(id: &str) -> Option<&'static ZSearchEngineDescriptor> {
    let trimmed = id.trim();
    ZSEARCH_ENGINE_REGISTRY
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(trimmed))
}

/// Declarative category routing descriptor mapping each `ZSearchCategory` to its ordered
/// engine fan-out list (SearXNG-inspired, zero hardcoded switches).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ZSearchCategoryDescriptor {
    pub id: ZSearchCategory,
    pub slug: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Ordered preference list of engines fanned out in parallel (bounded by `max_concurrent_engines`).
    pub engines: &'static [&'static str],
    /// Structural/domain signal terms used ONLY for statistical scoring when `category == auto`.
    pub signal_terms: &'static [&'static str],
}

pub const ZSEARCH_CATEGORY_REGISTRY: &[ZSearchCategoryDescriptor] = &[
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::General,
        slug: "general",
        label: "General Web",
        description: "Broad factual, reference, instant answers, and multi-engine zero-key web coverage",
        engines: &["bing_web", "ddg_instant", "wikipedia", "hackernews", "duckduckgo", "wikidata", "reddit"],
        signal_terms: &[],
    },
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::It,
        slug: "it",
        label: "Engineering & Docs",
        description: "Codebases, Rust crates, MDN, Docker Hub, GitLab, PyPI/npm packages, StackOverflow, HN & technical web",
        engines: &["bing_web", "github", "hackernews", "duckduckgo", "stackexchange", "mdn", "crates_io", "pypi", "dockerhub", "gitlab", "npm"],
        signal_terms: &[
            "rust", "crate", "crates", "cargo", "tokio", "axum", "serde", "npm", "pypi", "pip",
            "typescript", "javascript", "react", "nextjs", "python", "golang", "github", "gitlab",
            "repo", "api", "sdk", "cli", "compiler", "error", "stacktrace", "library", "package",
            "framework", "frameworks", "docker", "container", "kubernetes", "sql", "sqlite",
            "postgres", "wasm", "linux", "kernel", "git", "css", "html", "dom", "mdn", "fetch",
            "websocket", "opensource", "self-hosted", "selfhosted", "software", "server",
            "backend", "frontend", "database", "elasticsearch", "opensearch", "meilisearch",
            "typesense", "searxng", "solr", "vespa", "tantivy", "qdrant", "milvus", "redis",
            "nginx", "browser", "devops", "mcp", "codebase", "agent", "agents", "llm", "llms",
            "coding", "leaderboard", "swe-bench", "swebench", "openhands", "aider", "cline",
            "opencode", "goose", "codex", "langgraph", "crewai", "autogen", "ollama", "vllm",
        ],
    },
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::Science,
        slug: "science",
        label: "Science & Papers",
        description: "arXiv, OpenAlex, HuggingFace Papers, Semantic Scholar, PubMed, CrossRef DOIs, Wikipedia & web",
        engines: &["arxiv", "openalex", "huggingface_papers", "semantic_scholar", "crossref", "pubmed", "wikipedia", "bing_web", "duckduckgo"],
        signal_terms: &[
            "arxiv", "paper", "papers", "preprint", "preprints", "doi", "study", "journal",
            "theorem", "transformer", "diffusion", "quantization", "biology", "physics",
            "chemistry", "neuroscience", "clinical", "meta-analysis", "citation", "citations",
            "algorithm", "pubmed",
        ],
    },
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::News,
        slug: "news",
        label: "Live News",
        description: "Real-time global & regional news via Google News RSS, Bing News RSS, HN, Bluesky, Polymarket & web",
        engines: &["bing_news", "google_news", "bing_web", "duckduckgo", "hackernews", "bluesky", "polymarket"],
        signal_terms: &[
            "news", "latest", "today", "breaking", "announced", "announcement", "released",
            "launch", "launched", "update", "updates", "headline", "headlines", "election",
            "policy", "regulation", "yesterday", "week", "2025", "2026",
        ],
    },
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::Finance,
        slug: "finance",
        label: "Markets & Finance",
        description: "Live stock quotes, exchange data, prediction market odds, earnings & financial news",
        engines: &["yahoo_finance", "bing_news", "google_news", "bing_web", "polymarket", "duckduckgo"],
        signal_terms: &[
            "stock", "stocks", "share", "shares", "nse", "bse", "nyse", "nasdaq", "nifty",
            "sensex", "ticker", "price", "earnings", "revenue", "dividend", "valuation", "pe",
            "market", "cap", "ipo", "quarterly", "results", "buy", "sell", "invest", "investing",
            "etf", "crypto", "bitcoin", "forex", "rupee", "inr", "usd",
        ],
    },
    ZSearchCategoryDescriptor {
        id: ZSearchCategory::Videos,
        slug: "videos",
        label: "Videos & Talks",
        description: "Native YouTube search + caption transcripts, talks, tutorials & conference recordings",
        engines: &["youtube", "bing_web", "duckduckgo", "hackernews", "reddit"],
        signal_terms: &["youtube", "video", "videos", "talk", "keynote", "tutorial", "podcast", "demo"],
    },
];

pub fn find_zsearch_category(cat: ZSearchCategory) -> &'static ZSearchCategoryDescriptor {
    ZSEARCH_CATEGORY_REGISTRY
        .iter()
        .find(|d| d.id == cat)
        .unwrap_or(&ZSEARCH_CATEGORY_REGISTRY[0])
}

/// Declarative Language Server Protocol (LSP) registry for `lsp_tool` (zero hardcoded binary tables).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct LspServerDescriptor {
    pub id: &'static str,
    pub language_id: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub extensions: &'static [&'static str],
    pub root_markers: &'static [&'static str],
}

pub const LSP_SERVER_REGISTRY: &[LspServerDescriptor] = &[
    LspServerDescriptor {
        id: "rust-analyzer",
        language_id: "rust",
        command: "rust-analyzer",
        args: &[],
        extensions: &["rs"],
        root_markers: &["Cargo.toml"],
    },
    LspServerDescriptor {
        id: "typescript-language-server",
        language_id: "typescript",
        command: "typescript-language-server",
        args: &["--stdio"],
        extensions: &["ts", "tsx", "js", "jsx", "mjs", "cjs"],
        root_markers: &["tsconfig.json", "jsconfig.json", "package.json"],
    },
    LspServerDescriptor {
        id: "pyright-langserver",
        language_id: "python",
        command: "pyright-langserver",
        args: &["--stdio"],
        extensions: &["py", "pyi"],
        root_markers: &["pyproject.toml", "pyrightconfig.json", "setup.py"],
    },
    LspServerDescriptor {
        id: "gopls",
        language_id: "go",
        command: "gopls",
        args: &["serve"],
        extensions: &["go"],
        root_markers: &["go.work", "go.mod"],
    },
    LspServerDescriptor {
        id: "clangd",
        language_id: "cpp",
        command: "clangd",
        args: &["--background-index"],
        extensions: &["c", "h", "cc", "cpp", "cxx", "hpp", "hh"],
        root_markers: &["compile_commands.json", "CMakeLists.txt", ".clangd"],
    },
];

pub fn find_lsp_server_by_extension(ext: &str) -> Option<&'static LspServerDescriptor> {
    let clean = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    LSP_SERVER_REGISTRY
        .iter()
        .find(|s| s.extensions.iter().any(|e| *e == clean))
}

pub fn find_lsp_server_by_id(id: &str) -> Option<&'static LspServerDescriptor> {
    LSP_SERVER_REGISTRY
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(id.trim()))
}

pub fn try_find_provider(id: &str) -> Option<&'static ProviderDescriptor> {
    let trimmed = id.trim();
    PROVIDER_REGISTRY
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(trimmed))
}

pub fn find_provider(id: &str) -> &'static ProviderDescriptor {
    try_find_provider(id).unwrap_or(&PROVIDER_REGISTRY[0])
}

/// Parses a fallback route entry as either `provider_id::model_id` (cross-provider failover)
/// or a plain `model_id` on `active_provider_id`.
pub fn parse_fallback_route<'a>(
    entry: &'a str,
    active_provider_id: &'a str,
) -> Option<(&'static ProviderDescriptor, &'a str)> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((raw_pid, raw_model)) = trimmed.split_once(crate::constants::PROVIDER_FALLBACK_SEP)
        && let Some(desc) = try_find_provider(raw_pid)
    {
        let model = raw_model.trim();
        return (!model.is_empty()).then_some((desc, model));
    }
    Some((find_provider(active_provider_id), trimmed))
}

pub fn find_gateway(id: &str) -> Option<&'static GatewayDescriptor> {
    GATEWAY_REGISTRY
        .iter()
        .find(|g| g.id.eq_ignore_ascii_case(id))
}

/// Official local CLI coding/reasoning agent backend kind (zero OAuth spoofing; delegates to
/// OpenAI's official `codex` CLI and Google's official `gemini` CLI on the user's PATH).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CliAgentKind {
    Codex,
    Gemini,
}

/// Declarative descriptor for an official local CLI agent bridge shared across Tools, Policy,
/// Runtime, and WebUI Settings.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CliAgentDescriptor {
    pub kind: CliAgentKind,
    pub id: &'static str,
    pub tool_name: &'static str,
    pub label: &'static str,
    pub provider_logo_id: &'static str,
    pub binary: &'static str,
    pub plan_label: &'static str,
    pub login_command: &'static str,
    pub install_hint: &'static str,
    pub description: &'static str,
}

pub const CLI_AGENT_REGISTRY: &[CliAgentDescriptor] = &[
    CliAgentDescriptor {
        kind: CliAgentKind::Codex,
        id: CLI_AGENT_ID_CODEX,
        tool_name: TOOL_DELEGATE_CODEX,
        label: "OpenAI Codex CLI",
        provider_logo_id: "openai",
        binary: CLI_AGENT_BIN_CODEX,
        plan_label: "ChatGPT / Codex plan",
        login_command: "codex login",
        install_hint: "npm i -g @openai/codex",
        description: "Run OpenAI Codex CLI (`codex exec --json`) for targeted code patches, bug fixes, refactoring, and repository diffs via your ChatGPT/Codex login.",
    },
    CliAgentDescriptor {
        kind: CliAgentKind::Gemini,
        id: CLI_AGENT_ID_GEMINI,
        tool_name: TOOL_DELEGATE_GEMINI,
        label: "Google Gemini CLI",
        provider_logo_id: "gemini",
        binary: CLI_AGENT_BIN_GEMINI,
        plan_label: "Google AI Ultra / Pro",
        login_command: "gemini",
        install_hint: "npm i -g @google/gemini-cli",
        description: "Run Google Gemini CLI (`gemini -o stream-json`) for million-token codebase synthesis, long-document architecture review, and cross-file reasoning via Google AI login.",
    },
];

pub fn find_cli_agent(id: &str) -> Option<&'static CliAgentDescriptor> {
    let trimmed = id.trim();
    CLI_AGENT_REGISTRY
        .iter()
        .find(|d| d.id.eq_ignore_ascii_case(trimmed))
}

pub fn find_cli_agent_by_tool(tool_name: &str) -> Option<&'static CliAgentDescriptor> {
    let trimmed = tool_name.trim();
    CLI_AGENT_REGISTRY
        .iter()
        .find(|d| d.tool_name.eq_ignore_ascii_case(trimmed))
}

/// Pure, fast PATH binary resolver (zero subprocesses, zero credential file inspection).
pub fn resolve_cli_binary(binary: &str) -> Option<std::path::PathBuf> {
    let trimmed = binary.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(trimmed);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let win_candidate = dir.join(format!("{trimmed}.{ext}"));
                if win_candidate.is_file() {
                    return Some(win_candidate);
                }
            }
        }
    }
    None
}

fn is_executable_file(path: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Runtime-discovered CLI agent availability snapshot exposed in `/api/bootstrap` for WebUI Settings.
#[derive(Debug, Clone, Serialize)]
pub struct CliAgentStatus {
    pub id: &'static str,
    pub tool_name: &'static str,
    pub label: &'static str,
    pub provider_logo_id: &'static str,
    pub binary: &'static str,
    pub plan_label: &'static str,
    pub login_command: &'static str,
    pub install_hint: &'static str,
    pub installed: bool,
    pub binary_path: Option<String>,
}

pub fn discover_cli_agents() -> Vec<CliAgentStatus> {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<CliAgentStatus>)>>> = OnceLock::new();
    let ttl = Duration::from_secs(crate::CLI_AGENT_DISCOVERY_CACHE_TTL_SECS);
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock()
        && let Some((ts, cached)) = guard.as_ref()
        && ts.elapsed() < ttl
    {
        return cached.clone();
    }

    let fresh: Vec<CliAgentStatus> = CLI_AGENT_REGISTRY
        .iter()
        .map(|d| {
            let resolved = resolve_cli_binary(d.binary);
            CliAgentStatus {
                id: d.id,
                tool_name: d.tool_name,
                label: d.label,
                provider_logo_id: d.provider_logo_id,
                binary: d.binary,
                plan_label: d.plan_label,
                login_command: d.login_command,
                install_hint: d.install_hint,
                installed: resolved.is_some(),
                binary_path: resolved.map(|p| p.display().to_string()),
            }
        })
        .collect();

    if let Ok(mut guard) = slot.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

/// Declarative English conciseness profile descriptor (shared by prompt builder, runtime, CLI, and WebUI).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ConciseModeDescriptor {
    pub mode: ConciseMode,
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub target_reduction_pct: u8,
    pub directive: &'static str,
}

pub const CONCISE_MODE_REGISTRY: &[ConciseModeDescriptor] = &[
    ConciseModeDescriptor {
        mode: ConciseMode::Off,
        id: "off",
        label: "Off",
        description: "Standard full English prose with no output compression",
        target_reduction_pct: 0,
        directive: "",
    },
    ConciseModeDescriptor {
        mode: ConciseMode::Lite,
        id: "lite",
        label: "Lite",
        description: "Filler-free professional English: drop pleasantries, hedging, and manufactured headings/recaps",
        target_reduction_pct: 30,
        directive: "Write crisp, direct English. Drop pleasantries, throat-clearing, hedging, and manufactured structure (skip unnecessary headings, bulleted recaps, and checklists on simple answers; short direct paragraphs beat five headed sections).",
    },
    ConciseModeDescriptor {
        mode: ConciseMode::Full,
        id: "full",
        label: "Full",
        description: "Telegraphic English (ASD-STE100 style): short active-voice fragments, zero fluff or decorative structure",
        target_reduction_pct: 60,
        directive: "Write ultra-terse telegraphic English: drop filler, articles, padding, and decorative headings or recap sections; use short active-voice fragments. State each fact once.",
    },
    ConciseModeDescriptor {
        mode: ConciseMode::Ultra,
        id: "ultra",
        label: "Ultra",
        description: "Maximum English token density: minimal fragments, arrows (A -> B), zero decorative structure or padding",
        target_reduction_pct: 75,
        directive: "Write maximum-density telegraphic English: minimal fragments, causal arrows (`cause -> effect -> fix`), zero decorative headings, recaps, or narrative padding. State each fact once.",
    },
];

pub fn find_concise_mode(mode: ConciseMode) -> &'static ConciseModeDescriptor {
    CONCISE_MODE_REGISTRY
        .iter()
        .find(|d| d.mode == mode)
        .unwrap_or(&CONCISE_MODE_REGISTRY[0])
}

/// Declarative built-in English workflow skill seeded via `SnapshotManager::ensure_defaults()`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct DefaultSkillTemplate {
    pub filename: &'static str,
    pub content: &'static str,
}

pub const DEFAULT_SKILL_TEMPLATES: &[DefaultSkillTemplate] = &[
    DefaultSkillTemplate {
        filename: "systematic-debug.md",
        content: "---\n\
name: Systematic Debugging\n\
description: Reproduce, isolate root cause, apply minimal fix, and verify with tests.\n\
enabled: true\n\
---\n\n\
1. Read the full error message and stack trace before editing.\n\
2. Search relevant symbols using `code_search` and inspect lines with `read_file`.\n\
3. Form a single falsifiable root-cause hypothesis and verify it.\n\
4. Apply a minimal fix via `hash_edit` or `apply_patch`, then run tests via `shell_exec`.\n",
    },
    DefaultSkillTemplate {
        filename: "concise-review.md",
        content: "---\n\
name: Concise Code Review\n\
description: Ultra-terse English code review returning one-line findings (`L<line>: bug|risk|nit|q: <problem>. <fix>.`) with zero filler.\n\
enabled: true\n\
---\n\n\
- Format every finding strictly on one line: `path:L<line> [bug|risk|nit|q]: <problem>. <fix>.`\n\
- Zero throat-clearing, pleasantries, or restating unchanged code.\n\
- Preserve exact symbol names, line numbers, error codes, and file paths verbatim.\n\
- Auto-Clarity: expand to clear full English sentences for security flaws, data-loss risks, or architectural regressions.\n\
- End with a single verdict line (`approve`, `changes_requested`, or `blocked`) plus finding counts.\n",
    },
    DefaultSkillTemplate {
        filename: "concise-commit.md",
        content: "---\n\
name: Concise Commit\n\
description: Generate crisp English Conventional Commit messages from staged diffs without blindly staging or pushing.\n\
enabled: true\n\
---\n\n\
- Inspect staged changes via `git_tool(action=\"diff\", staged=true)` and `git_tool(action=\"status\")`.\n\
- Format subject as `<type>(<scope>): <imperative lowercase summary>` (<= 72 chars, no trailing period).\n\
- Add terse body bullets ONLY for non-obvious rationale or breaking changes (`BREAKING CHANGE:`).\n\
- Never auto-stage, commit, or push unless explicitly requested by the user.\n",
    },
    DefaultSkillTemplate {
        filename: "concise-explore.md",
        content: "---\n\
name: Concise Explore\n\
description: Fast read-only codebase reconnaissance returning exact path:line citations and dense technical facts.\n\
enabled: true\n\
---\n\n\
- Use `glob_find`, `code_search`, and `read_file(mode=\"outline\")` first; read targeted line ranges only.\n\
- Report findings strictly as `path:Lstart-Lend -- <symbol/fact>` bullets.\n\
- Zero speculative filler; note unverified gaps explicitly in one line.\n",
    },
    DefaultSkillTemplate {
        filename: "token-economy-audit.md",
        content: "---\n\
name: Token Economy Audit\n\
description: Audit per-repository token savings, corroborated micro-skills, soft-pruned tools, and P90 loop guard baselines.\n\
enabled: true\n\
---\n\n\
- Call `invoke_tool(tool=\"token_economy\", args={\"action\":\"status\"})` to inspect net tokens saved, active micro-skills, pruned tools, and P90 turn envelope.\n\
- Retire any stale or contradicted repository micro-skill via `invoke_tool(tool=\"token_economy\", args={\"action\":\"retire_micro_skill\",\"id\":\"...\"})`.\n\
- Soft-demote persistently unused non-core tools via `apply_prune` (still reachable via `invoke_tool`) or pin/restore required tools via `restore_tool`.\n\
- Report net ROI honestly: gross savings (Read-Less + Tool Pruning + Micro-Skills + Loop Guard) minus background Dream/Judge overhead.\n",
    },
    DefaultSkillTemplate {
        filename: "minimal-review.md",
        content: "---\n\
name: Minimalist Code Review\n\
description: Review diffs for correctness, safety, and over-engineering -- flagging stdlib reinventions, single-impl abstractions, comment padding, and deletable code.\n\
enabled: true\n\
---\n\n\
- Run `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"audit_diff\"})` and `git_tool(action=\"diff\")` before reviewing; follow Context Diet (`code_search` / `read_file(mode=\"outline\")` + targeted slices only).\n\
- Check correctness, security, error handling, trust-boundary validation, and race conditions first -- never trade away safety for brevity.\n\
- Apply the 7-rung Simplicity Ladder to every added block: YAGNI -> Reuse existing helper -> Stdlib -> Native platform -> Installed dep -> One-liner -> Minimum viable code.\n\
- Report strictly one finding per line with zero praise or recap (`path:Lline [kind]: <issue> -> <delete/inline/reuse fix>`), flagging single-impl traits/interfaces, thin wrappers, duplicated helpers, bloated prose comments, and unnecessary dependencies.\n",
    },
    DefaultSkillTemplate {
        filename: "minimal-audit.md",
        content: "---\n\
name: Minimalist Repo Audit\n\
description: Scan a repository for structural bloat, single-impl abstractions, comment/docstring padding, duplicate helpers, dormant deps, and thin wrappers in one ranked report.\n\
enabled: true\n\
---\n\n\
- Run `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"audit_repo\"})` and `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"gain\"})`.\n\
- Follow Context Diet: inspect top flagged files via `read_file(mode=\"outline\")` and targeted line slices instead of dumping whole files.\n\
- Rank candidate deletions/consolidations by net LOC removed and blast radius (single-impl abstractions, duplicate helpers, dormant deps, thin wrappers, and bloated narrative comments); verify callers via `code_search` before recommending removal.\n\
- Preserve all security checks, error paths, accessibility, and public API contracts.\n",
    },
    DefaultSkillTemplate {
        filename: "debt-harvest.md",
        content: "---\n\
name: Shortcut Debt Harvest\n\
description: Harvest explicit DEBT/SHORTCUT/HACK/PONYTAIL comment markers into an actionable prioritized ledger or session task DAG.\n\
enabled: true\n\
---\n\n\
- Run `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"debt_scan\"})` to list all comment-scoped shortcut markers with exact `path:line` locations.\n\
- Group items by blast radius (safety/correctness first, structural duplication second, cosmetic last) and verify each marker is still relevant by reading its surrounding lines.\n\
- Convert verified high-priority items into concrete `session_task` DAG steps when the user asks to pay down debt; never silently delete unresolved safety warnings.\n",
    },
    DefaultSkillTemplate {
        filename: "dox-tree.md",
        content: "---\n\
name: Hierarchical DOX Tree\n\
description: Bootstrap, audit, and maintain compact hierarchical AGENTS.md / ZENKO.md subtree docs (6-section DOX contract) with zero drift.\n\
enabled: true\n\
---\n\n\
- Zenko automatically indexes nested `AGENTS.md`/`ZENKO.md` files in `<repo_doc_tree>` and injects ancestor rules just-in-time on first file read/edit inside each subtree.\n\
- Keep every subtree doc concise (< 4 KiB) using the 6-section DOX contract: `## Purpose`, `## Ownership`, `## Local Contracts`, `## Work Guidance`, `## Verification`, and `## Child DOX Index`.\n\
- Never duplicate root rules or paste large code snippets; document only local invariants, entrypoints, non-obvious boundaries, and exact verification commands.\n\
- Before bootstrapping or updating a subtree doc, map files cheaply via `glob_find`, `code_search(output_mode=\"files_only\")`, and `read_file(mode=\"outline\")`.\n\
- After structural edits or new files in a documented subtree, run `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"audit_diff\"})` to check for `dox_drift` and update the owning subtree doc in the same change.\n",
    },
    DefaultSkillTemplate {
        filename: "project-brain.md",
        content: "---\n\
name: Repo-Native Project Brain\n\
description: Maintain Git-tracked architectural truth, decisions, reversals, and blueprint root slots (`BRAIN.md` + `brain/`) via Zenko's native `project_brain` tool.\n\
enabled: true\n\
---\n\n\
- Never hand-edit YAML frontmatter inside `brain/pages/*.md`; always mutate via `invoke_tool(tool=\"project_brain\", ...)` so frontmatter, `compiled_truth`, and append-only `## Timeline` stay correct-by-construction and secret-redacted.\n\
- Before designing or reversing an architectural choice in a repo with `brain/`, inspect relevant pages (`read_page` / `search`) and downstream dependencies (`impact`) so previously reversed approaches are never accidentally repeated.\n\
- When a durable decision, constraint, or reversal settles, call `update_truth` (or `create_page` / `archive_page` with `kind=\"reversal\"`) with a crisp `compiled_truth`, 1-line timeline `summary`, `source`, and `affects` links.\n\
- Keep the 6 fixed root slots (`background`, `architecture`, `flow`, `mindmap`, `stack`, `roadmap`) concise and synced via `update_root` only when high-level system structure changes.\n",
    },
    DefaultSkillTemplate {
        filename: "structural-refactor.md",
        content: "---\n\
name: Structural Search, Refactor & Semantic Diff\n\
description: Run comment/formatting-insensitive metavariable search/rewrite (`$X`, `$$$ARGS`), safe multi-file code-only replace, import-aware file moves, language LOC stats, and semantic diffs via `code_refactor` and `git_tool(structural=true)`.\n\
enabled: true\n\
---\n\n\
- Prefer `invoke_tool(tool=\"code_refactor\", args={\"action\":\"struct_search\",\"pattern\":\"...\"})` when matching call sites or expressions that span multiple lines or contain comments (`$X` matches one node/expression, `$$$ARGS` matches zero or more arguments, `$_` is a wildcard, repeated `$X` enforces structural equality).\n\
- For multi-file mechanical renames when LSP is unavailable or across languages, preview first with `code_refactor(action=\"replace\", code_only=true, whole_word=true, dry_run=true)` or `code_refactor(action=\"struct_rewrite\", dry_run=true)`, then apply atomically with `dry_run=false`.\n\
- When moving a module file referenced by relative imports, use `code_refactor(action=\"move_imports\", path=..., move_to=..., dry_run=true)` to preview both the move and every updated import across the workspace before applying.\n\
- When reviewing noisy reformatted diffs or verifying zero-semantic-change refactors, run `git_tool(action=\"diff\", structural=true)` or `code_refactor(action=\"struct_diff\", ...)` to filter out whitespace and formatting noise.\n",
    },
    DefaultSkillTemplate {
        filename: "shunt-delegation.md",
        content: "---\n\
name: Shunt Cost-Tier Delegation & Safe Shift Campaigns\n\
description: Protect frontier model context by offloading bulk multi-file reads to `explorer`, mechanical boilerplate/tests to `drafter`, and executing multi-file migrations via dry-run preview before apply.\n\
enabled: true\n\
---\n\n\
- Never dump large (>350 line) source files wholesale into Lead/Plan context via `cat` or unconstrained `read_file`; inspect structure via `read_file(mode=\"outline\")` and pull exact spans via `read_file(symbol=\"...\")` or `ranges` (or pass `raw: true` only when raw full text is strictly required).\n\
- For multi-file codebase discovery or answering cross-file questions, delegate to `spawn_agent(role=\"explorer\", ...)` so the configured `fast_model` absorbs raw file tokens and returns a compact file:line summary.\n\
- For repetitive mechanical output (unit-test matrices, DTO structs, fixtures, config variants following an existing sibling file), delegate to `spawn_agent(role=\"drafter\", ...)` citing the exact reference file path and target output path.\n\
- For multi-file or multi-crate migration campaigns (Fleetshift discipline), follow the 4-stage loop: (1) scope exact targets via `code_search`/`glob_find`, (2) preview via `code_refactor(..., dry_run=true)`, (3) apply atomically or inside isolated worktrees, and (4) verify via `git_tool(action=\"diff\", structural=true)` plus targeted tests.\n",
    },
    DefaultSkillTemplate {
        filename: "using-zpowers.md",
        content: "---\n\
name: Using ZPowers\n\
description: Sovereign orchestration bootstrap guiding Skills-First loading, Plan-First bite-sized todo generation, sequential 1-by-1 execution, TDD, debugging, independent two-stage review, and verification.\n\
enabled: true\n\
---\n\n\
- Answer pure read-only questions directly without ceremony. For every non-trivial implementation, bugfix, or refactor: (1) check `<available_skills>` and load ONLY 1-2 directly applicable skills via `skill_view(slug)` on demand (never bulk-load every `zpowers-*` playbook up front), (2) create a concrete plan + sequential todo list via `zpowers(action=\"write_plan\", title=\"...\", content=\"...\")` (auto-generates `.zenko/sessions/<id>/zpowers/plan.md` AND sequential live todos in SQLite with Step 1 active) or `session_task(action=\"batch\", tasks=[...])`, (3) execute todos strictly one by one (`in_progress` -> implement -> verify -> `done` with evidence -> advance next), and (4) reserve `zpowers(action=\"fast_track\", reason=\"...\")` strictly for 1-line trivial edits.\n\
- Every session's working artifacts live cleanly in `.zenko/sessions/<id>/zpowers/` (auto-excluded from git via `.git/info/exclude`), and `plan.md` stays bidirectionally synced with the live SQLite Todo DAG.\n\
- Load individual playbooks ONLY when that specific phase needs deeper guidance via `skill_view`: `zpowers-brainstorm` (design), `zpowers-plan` (DAG decomposition), `zpowers-execute` (1-by-1 / subagent execution), `zpowers-parallel` (independent parallel workers), `zpowers-worktree` (isolated git worktrees), `zpowers-tdd` (Red-Green-Refactor), `zpowers-debug` (3-strike root cause when stuck), `zpowers-review` (two-stage review via `zpowers(action=\"run_review\")`), `zpowers-verify` (Iron Law), `zpowers-finish` (clean delivery), `zpowers-write-skill` (authoring new skills).\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-brainstorm.md",
        content: "---\n\
name: ZPowers Brainstorm & Spec\n\
description: Plan-first design exploration that writes a signed-off design spec to .zenko/sessions/<id>/zpowers/spec.md before any implementation edits.\n\
enabled: true\n\
---\n\n\
- HARD GATE: Before implementing any non-trivial feature, UI change, or architectural refactor, inspect the relevant files cheaply (`glob_find`, `code_search`, `read_file(mode=\"outline\")`) and frame the problem first.\n\
- Surface explicit invariants, assumptions, blind spots, and 2-3 candidate options with blast-radius and reversibility tradeoffs via `record_brainstorm` (which auto-syncs `.zenko/sessions/<id>/zpowers/spec.md`) or `zpowers(action=\"write_spec\", ...)`.\n\
- Resolve genuine ambiguity or missing user data cleanly with `ask_user` (choose `option_list`, `question_flow`, `recommendation`, `data_input`, or `feedback`) rather than guessing silently.\n\
- Do not write production code until the chosen design direction is recorded in `spec.md` and broken into an actionable plan in `plan.md`.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-plan.md",
        content: "---\n\
name: ZPowers Bite-Sized Plan\n\
description: Translate a design spec or user goal into a cycle-free, sequential bite-sized DAG implementation plan in .zenko/sessions/<id>/zpowers/plan.md with auto-synced live todos, exact file paths, and verification commands.\n\
enabled: true\n\
---\n\n\
- Break work into 2-5 minute verifiable tasks ordered sequentially (no cycles), each naming exact files to create/modify, concrete invariants, and an exact verification command.\n\
- Persist the plan via `zpowers(action=\"write_plan\", title=\"...\", content=\"...\")` (automatically writes `.zenko/sessions/<id>/zpowers/plan.md`, generates sequential 1-by-1 live SQLite todos, and activates Step 1 as `in_progress`) or `session_task(action=\"batch\", tasks=[...])`.\n\
- For genuinely trivial 1-line surgical edits where a full plan is unnecessary overhead, explicitly declare `zpowers(action=\"fast_track\", reason=\"...\")` so the bypass stays auditable.\n\
- Keep tasks independently verifiable so isolated `coder` subagents or subsequent turns after compaction can execute them cold without re-deriving context.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-execute.md",
        content: "---\n\
name: ZPowers Sequential & Subagent Execution\n\
description: Execute plan.md todos strictly one by one (or across disjoint parallel worktree-isolated subagents) with per-task verification, progress sync, and two-stage review.\n\
enabled: true\n\
---\n\n\
- Focus strictly on the single `[CURRENT]` (`in_progress`) task from `.zenko/sessions/<id>/zpowers/plan.md` / `<active_task_dag>` -- complete it, run its verification check, then mark it `done` with `verification_evidence` and mark `[NEXT]` as `in_progress` in ONE `session_task(action=\"batch\", tasks=[...])` call.\n\
- For truly independent parallel workstreams or high-blast-radius changes with disjoint files, spawn fresh `coder` subagents via `spawn_agent(role=\"coder\", ...)` (which defaults to an isolated `agent_worktree`) and pass the exact task scope plus `.zenko/sessions/<id>/zpowers/` paths.\n\
- Never skip ahead to later steps while an earlier prerequisite todo is unfinished; if reality invalidates the plan, replace it atomically via `session_task(action=\"batch\", replace_existing=true, tasks=[...])` or `zpowers(action=\"write_plan\", ...)`.\n\
- After completing substantial multi-file tasks, run independent two-stage review via `zpowers(action=\"run_review\")` before finishing or merging worktrees.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-tdd.md",
        content: "---\n\
name: ZPowers Test-Driven Development\n\
description: Disciplined Red-Green-Refactor test-first implementation proving every behavior fails before fixing and passes cleanly afterward.\n\
enabled: true\n\
---\n\n\
- RED: Write the smallest failing unit or integration test capturing the exact requirement or bug reproduction first; run it via `shell_exec` and verify it fails for the expected reason.\n\
- GREEN: Write the minimal, clean production code needed to make the failing test pass without over-engineering or duplicating existing helpers.\n\
- REFACTOR: Clean up duplication, enforce zero hardcoding / zero regex / zero `else if` ladders, and re-run the test suite to confirm 100% green.\n\
- Never claim a bug is fixed without first observing a failing reproduction or deterministic test proving the broken invariant.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-debug.md",
        content: "---\n\
name: ZPowers Systematic Debugging & 3-Strike Breaker\n\
description: Four-phase scientific debugging with a 3-strike architectural circuit breaker logged to .zenko/sessions/<id>/zpowers/debug.md.\n\
enabled: true\n\
---\n\n\
- Phase 1 (Reproduce & Inspect): Read the full error/stack trace, check exact failing lines via `read_file`, and isolate a minimal reproduction command.\n\
- Phase 2 (Pattern Diff): Compare the failing path against a working sibling path using `code_search` and `git_tool(action=\"diff\")`.\n\
- Phase 3 (Single-Variable Hypothesis): Form one falsifiable hypothesis, log it via `zpowers(action=\"log_debug\", hypothesis=\"...\", evidence=\"...\")`, and test minimally.\n\
- Phase 4 (3-Strike Architectural Breaker): If 3 consecutive fix attempts fail, STOP patching symptoms immediately. Re-read `.zenko/sessions/<id>/zpowers/debug.md`, question the underlying design/assumptions, and either redesign in `spec.md` or ask the user via `ask_user`.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-verify.md",
        content: "---\n\
name: ZPowers Verification Before Completion\n\
description: Iron Law verification gate requiring fresh post-edit build/test command output and a walkthrough summary before any completion claim.\n\
enabled: true\n\
---\n\n\
- IRON LAW: Zero completion, pass, or \"fixed\" claims without fresh verification output run AFTER the final edit.\n\
- Run the repository's full verification command (build, typecheck, lint, tests) via `shell_exec`, read the actual exit code and pass/fail counts, and never extrapolate from pre-edit runs.\n\
- Record a crisp final handoff via `zpowers(action=\"write_walkthrough\", ...)` capturing changed files, exact verification commands/results, and any remaining caveats.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-review.md",
        content: "---\n\
name: ZPowers Two-Stage Review\n\
description: Separate Spec Compliance Review followed by Code Quality & Minimalism Review saved under .zenko/sessions/<id>/zpowers/reviews/.\n\
enabled: true\n\
---\n\n\
- Stage 1 (Spec Compliance): Compare `git_tool(action=\"diff\")` against `.zenko/sessions/<id>/zpowers/spec.md` and `plan.md`. Verify every required invariant is satisfied with zero silent scope drift or missing edge cases; persist verdict via `zpowers(action=\"record_review\", stage=\"spec\", ...)` (or run `zpowers(action=\"run_review\")` for an independent two-stage critic review).\n\
- Stage 2 (Code Quality & Minimalism): Run `invoke_tool(tool=\"code_minimalism\", args={\"action\":\"audit_diff\"})` or spawn a read-only `critic` subagent to check safety, error handling, lifetimes, concurrency, and bloat; persist verdict via `record_review(stage=\"quality\", ...)`.\n\
- Receiving Review: Verify every critique against actual code before accepting or pushing back -- zero performative agreement, fix root causes cleanly, then re-verify.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-finish.md",
        content: "---\n\
name: ZPowers Finish Branch\n\
description: Clean delivery workflow verifying tests, auditing diffs, writing walkthrough.md, and resolving worktree/branch merge or cleanup.\n\
enabled: true\n\
---\n\n\
- Confirm fresh verification passed and all `plan.md` DAG tasks are closed (`session_task(action=\"list\")`).\n\
- Inspect `git_tool(action=\"status\")` and `git_tool(action=\"diff\")` to confirm `.zenko/sessions/` is excluded and zero unintended files or debug leftovers are staged.\n\
- Write `.zenko/sessions/<id>/zpowers/walkthrough.md` (and optionally `promote` durable specs to `docs/` or `knowledge/` only if requested).\n\
- For worktree subagents, inspect `agent_worktree(action=\"diff\")` and cleanly merge or discard; never force-push or commit without explicit user intent.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-parallel.md",
        content: "---\n\
name: ZPowers Dispatching Parallel Agents\n\
description: Split 2+ independent failures, subsystems, or research tracks into concurrent scoped subagents without file-write conflicts.\n\
enabled: true\n\
---\n\n\
- Use parallel dispatch ONLY when sub-problems have independent root causes or disjoint file ownership; keep tightly coupled sequential work in one stream.\n\
- Define crisp boundaries per subagent: exact target paths, explicit invariant to verify, and whether it runs read-only (`explorer`, `researcher`, `critic`) or isolated (`coder` in `agent_worktree`).\n\
- Spawn independent workers in one wave (`run_in_background=true`), await completion cleanly with `agent_wait(wait_all=true)`, review every diff, and run a unified integration verification check after merging.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-worktree.md",
        content: "---\n\
name: ZPowers Git Worktree Isolation\n\
description: Create isolated git worktrees for risky or parallel feature work, verify a clean baseline before editing, and merge or discard cleanly.\n\
enabled: true\n\
---\n\n\
- Use isolated worktrees (`spawn_agent(role=\"coder\", workspace_mode=\"worktree\")`) for parallel coding tasks or refactors that should not disturb the parent working tree.\n\
- Verify the workspace ignores `.zenko/sessions/` (auto-handled via `.git/info/exclude`) and run a fast baseline build/test check before starting edits so pre-existing failures are never confused with new regressions.\n\
- Before integrating, inspect `agent_worktree(action=\"diff\")`, verify tests pass inside the worktree, then merge (`agent_worktree(action=\"merge\", cleanup=true)`) or discard cleanly.\n",
    },
    DefaultSkillTemplate {
        filename: "zpowers-write-skill.md",
        content: "---\n\
name: ZPowers Writing Skills\n\
description: Test-driven authoring and maintenance of reusable Zenko skills via skill_manage with crisp triggers, pure-ASCII formatting, and zero bloat.\n\
enabled: true\n\
---\n\n\
- Create a new skill only for repeatable workflows or non-obvious domain traps that recur across sessions (never one-off task notes).\n\
- Keep the YAML frontmatter description laser-focused on WHEN to load the skill so progressive discovery selects it accurately.\n\
- Write concise, concrete, pure-ASCII procedural rules citing exact Zenko tools; save/update via `invoke_tool(tool=\"skill_manage\", ...)` and verify trigger clarity and size discipline before finalizing.\n",
    },
    DefaultSkillTemplate {
        filename: "zcrawl-scraping.md",
        content: "---\n\
name: ZCrawl Adaptive Scraping & Structured Extraction\n\
description: Best-first deep site crawling, Fit Markdown pruning with citations, zero-LLM CSS schema extraction with extended pseudo-selectors, adaptive self-healing relocation, virtual scroll, dead-letter checkpoint retries, and JSON/JSONL/CSV export.\n\
enabled: true\n\
---\n\n\
- BEST-FIRST RESEARCH CRAWLING: Pass `strategy=\"best_first\"` with `query` (and optional `use_sitemap=true`, `include_glob`/`exclude_glob`) so `zcrawl` ranks discovered URLs + anchor text on a priority heap instead of wasting budget on nav/footer links.\n\
- LOW-TOKEN VERIFIABLE OUTPUT: Keep `fit_markdown=true` (prunes boilerplate blocks) and pass `citations=true` for numbered `[1]` footnotes with a deduplicated `## References` footer. Pass `format=\"structured\"` or `\"both\"` for JSON-LD, OpenGraph, HTML tables, and quality-scored media.\n\
- ZERO-LLM STRUCTURED EXTRACTION: Pass `extract_schema={name, base_selector, fields}` (or quick `selector=\"...\"` / `similar_to=\"...\"`). Pure-Rust CSS selectors support `:not(...)`, `:has(...)`, `:contains(\"text\")`, `:first-child`, `:last-child`, `:nth-child(N)`, `:nth-of-type(N)`, and `:empty`.\n\
- ADAPTIVE SELF-HEALING & VIRTUAL SCROLL: Enable `adaptive=true` (with `adaptive_key` or schema `name`) to relocate targets automatically after site redesigns. Pass `render_mode=\"browser\"` with `virtual_scroll=true` (bounded parallel browser tabs) for lazy-loaded SPAs and infinite feeds.\n\
- CHECKPOINTS, DEAD-LETTER RETRIES & EXPORTS: Pass `checkpoint_id` to pause/resume multi-wave crawls and `retry_failed=true` to retry persisted dead-letter failures. Export secret-scrubbed datasets via `export_name` + `export_format=\"json\"|\"jsonl\"|\"csv\"` under `hub:artifacts/scrapes/`. Query indexed pages at 0ms via `zsearch_recall`.\n\
- POLITE & SAFE CRAWLING: Keep `respect_robots=true` by default; never attempt to bypass CAPTCHAs or anti-bot walls -- escalate interactive authenticated pages to `zbrowser(action=\"show\")` + `ask_user`.\n",
    },
];


/// Declarative single-source-of-truth table mapping unpiped shell file-reading binaries
/// to their output-bound semantics for Zenko's tier-aware Shunt gate.
pub const SHUNT_SHELL_BIN_SPECS: &[(&str, ShuntShellBinBehavior)] = &[
    ("cat", ShuntShellBinBehavior::FullDump),
    ("less", ShuntShellBinBehavior::FullDump),
    ("more", ShuntShellBinBehavior::FullDump),
    ("nl", ShuntShellBinBehavior::FullDump),
    ("bat", ShuntShellBinBehavior::FullDump),
    ("batcat", ShuntShellBinBehavior::FullDump),
    ("head", ShuntShellBinBehavior::HeadSlice),
    ("tail", ShuntShellBinBehavior::TailSlice),
];

pub fn find_shunt_shell_bin(bin: &str) -> Option<ShuntShellBinBehavior> {
    SHUNT_SHELL_BIN_SPECS
        .iter()
        .find(|&&(name, _)| name == bin)
        .map(|&(_, behavior)| behavior)
}

/// Declarative per-language lexical syntax specification powering Zenko's pure-Rust
/// Tokei-style LOC/comment/blank FSM, comment/string-aware token-tree matcher (`ast-grep`),
/// code-only multi-file replace (`sd`/`ripide`), and structural diff (`difftastic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LanguageSyntaxSpec {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    pub line_comment: Option<&'static str>,
    pub block_open: Option<&'static str>,
    pub block_close: Option<&'static str>,
    pub nested_block_comments: bool,
    pub double_quote: bool,
    pub single_quote: bool,
    pub backtick_quote: bool,
}

pub const LANGUAGE_SYNTAX_TABLE: &[LanguageSyntaxSpec] = &[
    LanguageSyntaxSpec {
        name: "Rust",
        extensions: &["rs"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: true,
        double_quote: true,
        single_quote: false,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "TypeScript",
        extensions: &["ts", "tsx", "mts", "cts"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: true,
    },
    LanguageSyntaxSpec {
        name: "JavaScript",
        extensions: &["js", "jsx", "mjs", "cjs"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: true,
    },
    LanguageSyntaxSpec {
        name: "Python",
        extensions: &["py", "pyi"],
        line_comment: Some("#"),
        block_open: None,
        block_close: None,
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Go",
        extensions: &["go"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: true,
    },
    LanguageSyntaxSpec {
        name: "C",
        extensions: &["c", "h"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "C++",
        extensions: &["cc", "cpp", "cxx", "hpp", "hh", "hxx"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Java",
        extensions: &["java"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Kotlin",
        extensions: &["kt", "kts"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: true,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Swift",
        extensions: &["swift"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: true,
        double_quote: true,
        single_quote: false,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "C#",
        extensions: &["cs"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Ruby",
        extensions: &["rb"],
        line_comment: Some("#"),
        block_open: None,
        block_close: None,
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: true,
    },
    LanguageSyntaxSpec {
        name: "Shell",
        extensions: &["sh", "bash", "zsh"],
        line_comment: Some("#"),
        block_open: None,
        block_close: None,
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: true,
    },
    LanguageSyntaxSpec {
        name: "SQL",
        extensions: &["sql"],
        line_comment: Some("--"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "CSS",
        extensions: &["css", "scss", "less"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "HTML",
        extensions: &["html", "htm", "xml", "svg"],
        line_comment: None,
        block_open: Some("<!--"),
        block_close: Some("-->"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "TOML",
        extensions: &["toml"],
        line_comment: Some("#"),
        block_open: None,
        block_close: None,
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "YAML",
        extensions: &["yml", "yaml"],
        line_comment: Some("#"),
        block_open: None,
        block_close: None,
        nested_block_comments: false,
        double_quote: true,
        single_quote: true,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "JSON",
        extensions: &["json", "jsonc"],
        line_comment: Some("//"),
        block_open: Some("/*"),
        block_close: Some("*/"),
        nested_block_comments: false,
        double_quote: true,
        single_quote: false,
        backtick_quote: false,
    },
    LanguageSyntaxSpec {
        name: "Markdown",
        extensions: &["md", "mdx"],
        line_comment: None,
        block_open: Some("<!--"),
        block_close: Some("-->"),
        nested_block_comments: false,
        double_quote: false,
        single_quote: false,
        backtick_quote: false,
    },
];

pub fn find_language_syntax_by_ext(ext: &str) -> Option<&'static LanguageSyntaxSpec> {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    LANGUAGE_SYNTAX_TABLE
        .iter()
        .find(|spec| spec.extensions.iter().any(|candidate| *candidate == lower))
}

/// Default fallback syntax spec for unknown extensions (C-style comments + double quotes).
pub const FALLBACK_CODE_SYNTAX: LanguageSyntaxSpec = LanguageSyntaxSpec {
    name: "Generic",
    extensions: &[],
    line_comment: Some("//"),
    block_open: Some("/*"),
    block_close: Some("*/"),
    nested_block_comments: false,
    double_quote: true,
    single_quote: true,
    backtick_quote: false,
};

/// Declarative descriptor for the 6 fixed blueprint root slots inside `brain/` (`mindmuxai/brain.md`).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct BrainRootSlotDescriptor {
    pub slot: crate::types::BrainRootSlot,
    pub slug: &'static str,
    pub filename: &'static str,
    pub title: &'static str,
    pub guidance: &'static str,
}

pub const BRAIN_ROOT_SLOTS: &[BrainRootSlotDescriptor] = &[
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Background,
        slug: "background",
        filename: "background.md",
        title: "Project Background",
        guidance: "Goals, non-goals, target users, and core problem constraints.",
    },
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Architecture,
        slug: "architecture",
        filename: "architecture.md",
        title: "System Architecture",
        guidance: "Module boundaries, layers, trust zones, and key invariants.",
    },
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Flow,
        slug: "flow",
        filename: "flow.md",
        title: "Core Request Flows",
        guidance: "End-to-end execution paths and state transitions.",
    },
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Mindmap,
        slug: "mindmap",
        filename: "mindmap.md",
        title: "Feature Mindmap",
        guidance: "High-level capability tree branching from the project root.",
    },
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Stack,
        slug: "stack",
        filename: "stack.md",
        title: "Technology Stack",
        guidance: "Adopted technologies, rationale, trade-offs, and open evaluations.",
    },
    BrainRootSlotDescriptor {
        slot: crate::types::BrainRootSlot::Roadmap,
        slug: "roadmap",
        filename: "roadmap.md",
        title: "Roadmap & Milestones",
        guidance: "Active milestones, upcoming phases, and sequencing constraints.",
    },
];

pub fn find_brain_root_slot(slot: crate::types::BrainRootSlot) -> &'static BrainRootSlotDescriptor {
    BRAIN_ROOT_SLOTS
        .iter()
        .find(|d| d.slot == slot)
        .unwrap_or(&BRAIN_ROOT_SLOTS[0])
}

/// Declarative 7-rung Simplicity Ladder (inspired by DietrichGebert/ponytail; stop at first rung that works).
pub const SIMPLICITY_LADDER_RUNGS: &[(&str, &str)] = &[
    ("1. YAGNI", "Does this code or abstraction need to exist now? If not, skip it."),
    ("2. Reuse", "Search existing workspace helpers/modules first (`code_search`) and reuse them."),
    ("3. Stdlib", "Use the language standard library before writing custom utilities."),
    ("4. Native Platform", "Use OS, browser, SQL, or runtime primitives over custom layers."),
    ("5. Installed Dep", "Use a dependency already in the project manifest before adding a new one."),
    ("6. One-Liner", "Prefer a clear, idiomatic direct expression over ceremonial wrapper types."),
    ("7. Minimum Viable", "Write only the minimal, readable code required -- zero speculative hooks."),
];

/// Declarative Code Minimalism intensity profile descriptor (shared by prompt builder, runtime, CLI, and WebUI).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CodeMinimalismDescriptor {
    pub mode: CodeMinimalismMode,
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub directive: &'static str,
    pub bloat_hint_net_loc: u64,
    pub bloat_hint_new_files: usize,
}

pub const CODE_MINIMALISM_REGISTRY: &[CodeMinimalismDescriptor] = &[
    CodeMinimalismDescriptor {
        mode: CodeMinimalismMode::Off,
        id: "off",
        label: "Off",
        description: "No Simplicity Ladder constraint or automatic diff-bloat nudges",
        directive: "",
        bloat_hint_net_loc: 0,
        bloat_hint_new_files: 0,
    },
    CodeMinimalismDescriptor {
        mode: CodeMinimalismMode::Lite,
        id: "lite",
        label: "Lite",
        description: "Pragmatic senior-dev minimalism: reuse existing helpers and avoid speculative wrappers",
        directive: "Prefer reusing existing codebase helpers and stdlib primitives over adding speculative abstractions or duplicate utilities.",
        bloat_hint_net_loc: MINIMALISM_BLOAT_HINT_NET_LOC_LITE,
        bloat_hint_new_files: MINIMALISM_BLOAT_HINT_NEW_FILES_LITE,
    },
    CodeMinimalismDescriptor {
        mode: CodeMinimalismMode::Full,
        id: "full",
        label: "Full",
        description: "Strict 7-rung Simplicity Ladder: minimal diffs, zero unnecessary deps, auto diff-bloat guard",
        directive: "Enforce the 7-rung Simplicity Ladder strictly: stop at the lowest rung that solves the problem, delete dead code when refactoring, and avoid introducing single-use traits/wrappers or redundant dependencies.",
        bloat_hint_net_loc: MINIMALISM_BLOAT_HINT_NET_LOC_FULL,
        bloat_hint_new_files: MINIMALISM_BLOAT_HINT_NEW_FILES_FULL,
    },
    CodeMinimalismDescriptor {
        mode: CodeMinimalismMode::Ultra,
        id: "ultra",
        label: "Ultra",
        description: "Ruthless deletion & consolidation: shortest idiomatic implementation, tightest bloat guard",
        directive: "Maximize code deletion and consolidation: challenge every new file, struct, or dependency; collapse redundant layers into direct, readable logic while preserving every safety invariant.",
        bloat_hint_net_loc: MINIMALISM_BLOAT_HINT_NET_LOC_ULTRA,
        bloat_hint_new_files: MINIMALISM_BLOAT_HINT_NEW_FILES_ULTRA,
    },
];

pub fn find_minimalism_mode(mode: CodeMinimalismMode) -> &'static CodeMinimalismDescriptor {
    CODE_MINIMALISM_REGISTRY
        .iter()
        .find(|d| d.mode == mode)
        .unwrap_or(&CODE_MINIMALISM_REGISTRY[0])
}

/// Declarative unified `ZMode` preset descriptor (single source of truth shared by config,
/// runtime, `orchestrate_control`, API bootstrap, Chat UI, Settings, and Theme Studio).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ZModeDescriptor {
    pub mode: crate::types::ZMode,
    pub id: &'static str,
    pub label: &'static str,
    pub tagline: &'static str,
    pub description: &'static str,
    pub concise_mode: ConciseMode,
    pub minimalism_mode: CodeMinimalismMode,
    pub auto_bloat_hint: bool,
    pub read_less: bool,
    pub read_less_min_bytes: usize,
    pub microcompact_trigger_ratio: f64,
    pub compaction_trigger_ratio: f64,
    pub compaction_window_cap: u64,
    pub auto_micro_skills: bool,
    pub auto_tool_prune: bool,
    pub tool_prune_min_prompts: u32,
    pub tool_prune_min_sessions: u32,
    pub p90_loop_guard: bool,
    pub p90_multiplier: f64,
    /// Upper cap on upfront eager tool-schema tokens under this ZMode (excess optional tools
    /// seamlessly demote into the lossless 1-hop `invoke_tool` catalog).
    pub tool_schema_budget_cap: usize,
    /// When true, `<deferred_tools>` renders compact ToolSet name-only lines (~240 tok vs ~1,800 tok)
    /// while `tool_search` continues serving full hybrid BM25+semantic schemas on demand.
    pub compact_deferred_catalog: bool,
    /// Tier-2 `<available_skills>` token ceiling for this ZMode.
    pub skill_catalog_max_tokens: usize,
}

pub const ZMODE_REGISTRY: &[ZModeDescriptor] = &[
    ZModeDescriptor {
        mode: crate::types::ZMode::Lite,
        id: "lite",
        label: "Lite",
        tagline: "Max clarity · light compression",
        description: "Full natural English prose, light reuse-first minicode, lossless dedup/scrub (4 KB Read-Less), longer raw history (78%/90%), and micro-skills with tool pruning off.",
        concise_mode: ConciseMode::Off,
        minimalism_mode: CodeMinimalismMode::Lite,
        auto_bloat_hint: false,
        read_less: true,
        read_less_min_bytes: ZMODE_LITE_READ_LESS_MIN_BYTES,
        microcompact_trigger_ratio: ZMODE_LITE_MICROCOMPACT_RATIO,
        compaction_trigger_ratio: ZMODE_LITE_COMPACTION_RATIO,
        compaction_window_cap: ZMODE_LITE_COMPACTION_WINDOW_CAP,
        auto_micro_skills: true,
        auto_tool_prune: false,
        tool_prune_min_prompts: ZMODE_LITE_PRUNE_MIN_PROMPTS,
        tool_prune_min_sessions: ZMODE_LITE_PRUNE_MIN_SESSIONS,
        p90_loop_guard: true,
        p90_multiplier: ZMODE_LITE_P90_MULTIPLIER,
        tool_schema_budget_cap: ZMODE_LITE_TOOL_SCHEMA_BUDGET_CAP,
        compact_deferred_catalog: false,
        skill_catalog_max_tokens: ZMODE_LITE_SKILL_CATALOG_MAX_TOKENS,
    },
    ZModeDescriptor {
        mode: crate::types::ZMode::Balanced,
        id: "balanced",
        label: "Balanced",
        tagline: "Recommended default · all features",
        description: "All context, minicode, and token-economy engines harmonized: filler-free prose, Lite minicode + bloat guard, 3-tier dedup/scrub/Read-Less (1.5 KB), soft tool pruning, and 1.25x P90 loop guard.",
        concise_mode: ConciseMode::Lite,
        minimalism_mode: CodeMinimalismMode::Lite,
        auto_bloat_hint: true,
        read_less: true,
        read_less_min_bytes: ZMODE_BALANCED_READ_LESS_MIN_BYTES,
        microcompact_trigger_ratio: ZMODE_BALANCED_MICROCOMPACT_RATIO,
        compaction_trigger_ratio: ZMODE_BALANCED_COMPACTION_RATIO,
        compaction_window_cap: ZMODE_BALANCED_COMPACTION_WINDOW_CAP,
        auto_micro_skills: true,
        auto_tool_prune: true,
        tool_prune_min_prompts: ZMODE_BALANCED_PRUNE_MIN_PROMPTS,
        tool_prune_min_sessions: ZMODE_BALANCED_PRUNE_MIN_SESSIONS,
        p90_loop_guard: true,
        p90_multiplier: ZMODE_BALANCED_P90_MULTIPLIER,
        tool_schema_budget_cap: ZMODE_BALANCED_TOOL_SCHEMA_BUDGET_CAP,
        compact_deferred_catalog: true,
        skill_catalog_max_tokens: ZMODE_BALANCED_SKILL_CATALOG_MAX_TOKENS,
    },
    ZModeDescriptor {
        mode: crate::types::ZMode::High,
        id: "high",
        label: "High",
        tagline: "Strict minicode · high token savings",
        description: "Tight telegraphic prose, strict 7-rung Full minicode (140 LOC bloat guard), aggressive 900 B Read-Less + dedup, earlier 55%/78% compaction, faster tool pruning, and 1.15x P90 loop guard.",
        concise_mode: ConciseMode::Full,
        minimalism_mode: CodeMinimalismMode::Full,
        auto_bloat_hint: true,
        read_less: true,
        read_less_min_bytes: ZMODE_HIGH_READ_LESS_MIN_BYTES,
        microcompact_trigger_ratio: ZMODE_HIGH_MICROCOMPACT_RATIO,
        compaction_trigger_ratio: ZMODE_HIGH_COMPACTION_RATIO,
        compaction_window_cap: ZMODE_HIGH_COMPACTION_WINDOW_CAP,
        auto_micro_skills: true,
        auto_tool_prune: true,
        tool_prune_min_prompts: ZMODE_HIGH_PRUNE_MIN_PROMPTS,
        tool_prune_min_sessions: ZMODE_HIGH_PRUNE_MIN_SESSIONS,
        p90_loop_guard: true,
        p90_multiplier: ZMODE_HIGH_P90_MULTIPLIER,
        tool_schema_budget_cap: ZMODE_HIGH_TOOL_SCHEMA_BUDGET_CAP,
        compact_deferred_catalog: true,
        skill_catalog_max_tokens: ZMODE_HIGH_SKILL_CATALOG_MAX_TOKENS,
    },
    ZModeDescriptor {
        mode: crate::types::ZMode::Ultra,
        id: "ultra",
        label: "Ultra",
        tagline: "Maximum density & consolidation",
        description: "Ultra-dense prose, ruthless Ultra minicode (70 LOC bloat guard), 512 B 3-tier compression, tight 45%/70% compaction, strict tool pruning, and 1.10x P90 loop guard while preserving all safety checks.",
        concise_mode: ConciseMode::Ultra,
        minimalism_mode: CodeMinimalismMode::Ultra,
        auto_bloat_hint: true,
        read_less: true,
        read_less_min_bytes: ZMODE_ULTRA_READ_LESS_MIN_BYTES,
        microcompact_trigger_ratio: ZMODE_ULTRA_MICROCOMPACT_RATIO,
        compaction_trigger_ratio: ZMODE_ULTRA_COMPACTION_RATIO,
        compaction_window_cap: ZMODE_ULTRA_COMPACTION_WINDOW_CAP,
        auto_micro_skills: true,
        auto_tool_prune: true,
        tool_prune_min_prompts: ZMODE_ULTRA_PRUNE_MIN_PROMPTS,
        tool_prune_min_sessions: ZMODE_ULTRA_PRUNE_MIN_SESSIONS,
        p90_loop_guard: true,
        p90_multiplier: ZMODE_ULTRA_P90_MULTIPLIER,
        tool_schema_budget_cap: ZMODE_ULTRA_TOOL_SCHEMA_BUDGET_CAP,
        compact_deferred_catalog: true,
        skill_catalog_max_tokens: ZMODE_ULTRA_SKILL_CATALOG_MAX_TOKENS,
    },
];

pub fn find_zmode(mode: crate::types::ZMode) -> &'static ZModeDescriptor {
    ZMODE_REGISTRY
        .iter()
        .find(|d| d.mode == mode)
        .unwrap_or(&ZMODE_REGISTRY[1])
}

/// Renders the KV-cache-safe Tier-2 `<code_minimalism>` directive block (returns `None` when `Off`).
/// Instructs the orchestrator to apply the 7-rung Simplicity Ladder and autonomously use
/// `code_minimalism` (`audit_diff`, `audit_repo`, `debt_scan`, `gain`) and `minimal-*` skills.
pub fn render_minimalism_prompt_block(
    mode: CodeMinimalismMode,
    can_use_tool: bool,
    read_only_plan: bool,
) -> Option<String> {
    if !mode.is_active() {
        return None;
    }
    let desc = find_minimalism_mode(mode);
    let ladder: String = SIMPLICITY_LADDER_RUNGS
        .iter()
        .map(|(k, _)| *k)
        .collect::<Vec<_>>()
        .join(" -> ");
    let tool_clause = match (can_use_tool, read_only_plan) {
        (true, true) => format!(
            "\n- Audit tools: `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_CODE_MINIMALISM}\", args={{\"action\":\"audit_diff\"|\"audit_repo\"|\"debt_scan\"|\"gain\"}})` or `minimal-review` skill."
        ),
        (true, false) => format!(
            "\n- Audit tools: run `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_CODE_MINIMALISM}\", args={{\"action\":\"audit_diff\"}})` (or `minimal-review`) before finalizing large edits; mark deliberate shortcuts `DEBT: <reason>`."
        ),
        (false, _) => String::new(),
    };
    Some(format!(
        "<code_minimalism level=\"{}\">\n\
         - {}\n\
         - Simplicity Ladder: {ladder}.\n\
         - Safety invariant: NEVER drop security, validation, error handling, or data-loss guards.{tool_clause}\n\
         </code_minimalism>",
        desc.id, desc.directive
    ))
}

/// Renders corroborated active repository micro-skills into a compact Tier-2 XML block.
/// Returns `None` when no active corroborated skills exist (zero prompt bloat).
pub fn render_repo_micro_skills_block(skills: &[crate::types::RepoMicroSkill]) -> Option<String> {
    let active: Vec<&crate::types::RepoMicroSkill> = skills
        .iter()
        .filter(|s| s.status == crate::types::MicroSkillStatus::Active && !s.fact.trim().is_empty())
        .take(crate::constants::ECONOMY_MICRO_SKILL_MAX_INJECT)
        .collect();
    if active.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(active.len() + 3);
    lines.push("<repo_micro_skills>".to_string());
    lines.push("Verified workspace shortcuts learned from prior sessions in this repository (auto-retired if contradicted):".to_string());
    for s in active {
        lines.push(format!("- [{}x] {}", s.corroborations.max(1), s.fact.trim()));
    }
    lines.push("</repo_micro_skills>".to_string());
    Some(lines.join("\n"))
}

/// Renders a compact, KV-cache-safe Tier-2 directive informing the orchestrator of Zenko's active
/// Token Economy engine and deferred `token_economy` tool (even when Caveman Mode is `Off`).
/// Returns `None` when the economy engine is disabled or the active role cannot access `token_economy`.
pub fn render_economy_prompt_block(
    enabled: bool,
    can_use_tool: bool,
    read_only_plan: bool,
) -> Option<String> {
    if !enabled || !can_use_tool {
        return None;
    }
    let body = match read_only_plan {
        true => format!(
            "- Read-only inspection: offload wide scans to `spawn_agent(role=\"{SUBAGENT_ROLE_EXPLORER}\")`; inspect economy via `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_TOKEN_ECONOMY}\", args={{\"action\":\"status\"|\"ledger\"}})` or `token-economy-audit` skill."
        ),
        false => format!(
            "- Cost-tier & hygiene: offload wide scans/boilerplate to `spawn_agent` (`{SUBAGENT_ROLE_EXPLORER}`/`{SUBAGENT_ROLE_DRAFTER}`); record verified repo workarounds via `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_TOKEN_ECONOMY}\", args={{\"action\":\"add_micro_skill\",\"fact\":\"...\"}})`, shift gear via `{TOOL_ORCHESTRATE_CONTROL}(zmode=...)`, or inspect via `token-economy-audit` skill."
        ),
    };
    Some(format!("<token_economy>\n{body}\n</token_economy>"))
}

/// Deterministic zero-regex detector for explicit user/repo output-style directives
/// across `USER.md`, `SOUL.md`, and loaded repo rules. When detected (and the user has not
/// explicitly overridden `concise_mode` live), Zenko automatically yields default prose
/// compression so it never fights custom prose preferences while keeping Code Minimalism
/// and Read-Less compression active.
pub fn detect_custom_prose_style(labeled_docs: &[(&str, &str)]) -> Option<String> {
    for &(label, body) in labeled_docs {
        for raw_line in body.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                let heading = trimmed.trim_start_matches('#').trim().to_ascii_lowercase();
                let header_hit = crate::constants::CUSTOM_STYLE_MARKER_HEADERS.iter().any(|m| {
                    heading == *m
                        || heading
                            .strip_prefix(m)
                            .is_some_and(|rest| rest.starts_with([' ', ':', '-', '(']))
                });
                if header_hit {
                    return Some(label.to_string());
                }
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            let token_hit = crate::constants::CUSTOM_STYLE_DIRECTIVE_TOKENS
                .iter()
                .any(|tok| lower.contains(tok));
            if token_hit {
                return Some(label.to_string());
            }
        }
    }
    None
}

/// Renders the Tier-2 English `<concise_mode>` directive block (returns `None` when `Off`
/// or when yielded to an explicit user/repo custom output style).
/// Enforces Verbatim Payload Protection, anti-manufactured-structure prose, and optional
/// Auto-Clarity safety hatch with zero Chinese terms.
pub fn render_concise_prompt_block(
    mode: ConciseMode,
    auto_clarity: bool,
    read_only_plan: bool,
    custom_style_source: Option<&str>,
) -> Option<String> {
    if !mode.is_active() || custom_style_source.is_some() {
        return None;
    }
    let desc = find_concise_mode(mode);
    let clarity_clause = match (auto_clarity, read_only_plan) {
        (true, true) => "\n- Auto-Clarity (Plan Mode): use clear full English sentences for security warnings, trade-offs, and architectural proposals.",
        (true, false) => "\n- Auto-Clarity: relax into clear full English for security warnings, irreversible confirmations, or user confusion.",
        (false, _) => "",
    };
    let efficiency_clause = match read_only_plan {
        true => "\n- Concise skills on demand: `concise-review`, `concise-explore`.",
        false => "\n- Efficiency tools: `concise-review`/`concise-commit`, `script_block` for recurring commands, `memory_tool(action=\"compress_doc\")` for bloated memory docs.",
    };
    Some(format!(
        "<concise_mode level=\"{}\">\n\
         - {}\n\
         - Verbatim invariant: NEVER alter code, symbols, paths, commands, line numbers, or errors.{clarity_clause}{efficiency_clause}\n\
         </concise_mode>",
        desc.id, desc.directive
    ))
}

// ── Research Vault Declarative Registries (Zero Hardcoding, Zero Regex) ──────

/// Declarative volatility class metadata shared across Core, Tools, Runtime & WebUI.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ResearchVolatilityDescriptor {
    pub id: &'static str,
    pub volatility: ResearchVolatility,
    pub label: &'static str,
    pub half_life_hours: f64,
    pub description: &'static str,
}

pub const RESEARCH_VOLATILITY_REGISTRY: &[ResearchVolatilityDescriptor] = &[
    ResearchVolatilityDescriptor {
        id: "realtime",
        volatility: ResearchVolatility::Realtime,
        label: "Real-Time",
        half_life_hours: crate::RESEARCH_VAULT_HALF_LIFE_REALTIME_HOURS,
        description: "Prices, breaking news, live events, and rapid hourly changes (1h half-life)",
    },
    ResearchVolatilityDescriptor {
        id: "fast_moving",
        volatility: ResearchVolatility::FastMoving,
        label: "Fast-Moving",
        half_life_hours: crate::RESEARCH_VAULT_HALF_LIFE_FAST_MOVING_HOURS,
        description: "AI agents, active repositories, releases, and emerging tools (3d half-life)",
    },
    ResearchVolatilityDescriptor {
        id: "evolving",
        volatility: ResearchVolatility::Evolving,
        label: "Evolving",
        half_life_hours: crate::RESEARCH_VAULT_HALF_LIFE_EVOLVING_HOURS,
        description: "Frameworks, cloud APIs, libraries, and product ecosystems (14d half-life)",
    },
    ResearchVolatilityDescriptor {
        id: "evergreen",
        volatility: ResearchVolatility::Evergreen,
        label: "Evergreen",
        half_life_hours: crate::RESEARCH_VAULT_HALF_LIFE_EVERGREEN_HOURS,
        description: "Standards, RFCs, scientific papers, and foundational algorithms (90d half-life)",
    },
];

/// Declarative descriptor for runtime Hook Profiles (`minimal` | `standard` | `strict`).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct HookProfileDescriptor {
    pub id: &'static str,
    pub profile: crate::HookProfile,
    pub label: &'static str,
    pub description: &'static str,
}

pub const HOOK_PROFILE_REGISTRY: &[HookProfileDescriptor] = &[
    HookProfileDescriptor {
        id: "minimal",
        profile: crate::HookProfile::Minimal,
        label: "Minimal",
        description: "Critical zero-subprocess safety guards only (secret-leak pre-write block).",
    },
    HookProfileDescriptor {
        id: "standard",
        profile: crate::HookProfile::Standard,
        label: "Standard",
        description: "Balanced default: secret guard + instant post-edit & turn-end diff hygiene checks.",
    },
    HookProfileDescriptor {
        id: "strict",
        profile: crate::HookProfile::Strict,
        label: "Strict",
        description: "Full rigor: all Standard guards + debounced post-edit stack checks (cargo/tsc/go/ruff).",
    },
];

/// Declarative registry of built-in zero-Node native Rust quality-gate hooks.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct BuiltinHookDescriptor {
    pub id: &'static str,
    pub event: &'static str,
    pub min_profile: crate::HookProfile,
    pub blocking: bool,
    pub label: &'static str,
    pub description: &'static str,
}

pub const BUILTIN_HOOK_REGISTRY: &[BuiltinHookDescriptor] = &[
    BuiltinHookDescriptor {
        id: crate::BUILTIN_HOOK_SECRET_GUARD,
        event: "PreToolUse",
        min_profile: crate::HookProfile::Minimal,
        blocking: true,
        label: "Secret Leak Pre-Write Guard",
        description: "Blocks writing active Vault secrets, private key PEM blocks, or raw API key literals into workspace files.",
    },
    BuiltinHookDescriptor {
        id: crate::BUILTIN_HOOK_POST_EDIT_HYGIENE,
        event: "PostToolUse",
        min_profile: crate::HookProfile::Standard,
        blocking: false,
        label: "Post-Edit Conflict & Hygiene Scan",
        description: "Zero-subprocess scan on added diff lines for merge conflict markers, Trojan Unicode Bidi chars, and stray debug prints.",
    },
    BuiltinHookDescriptor {
        id: crate::BUILTIN_HOOK_STOP_DIFF_HYGIENE,
        event: "Stop",
        min_profile: crate::HookProfile::Standard,
        blocking: false,
        label: "Turn-End Diff Hygiene Gate",
        description: "Inspects workspace git diff before finalizing a mutating turn and issues a single bounded cleanup nudge if issues remain.",
    },
    BuiltinHookDescriptor {
        id: crate::BUILTIN_HOOK_POST_EDIT_STACK_CHECK,
        event: "PostToolUse",
        min_profile: crate::HookProfile::Strict,
        blocking: false,
        label: "Debounced Stack Check",
        description: "Runs fast stack verification (cargo check / tsc --noEmit / go vet / ruff) after edits when warm LSP diagnostics aren't already attached.",
    },
];

// ─── Declarative Skill Security & MCP Tool-Poisoning Rule Registries ──────────

#[derive(Debug, Clone, Copy)]
pub struct SkillSecurityRuleDescriptor {
    pub id: &'static str,
    pub category: crate::SkillSecurityCategory,
    pub severity: crate::AuditSeverity,
    pub penalty: u8,
    pub title: &'static str,
    pub remediation: &'static str,
}

pub const SKILL_SECURITY_RULE_REGISTRY: &[SkillSecurityRuleDescriptor] = &[
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_UNICODE_STEALTH,
        category: crate::SkillSecurityCategory::UnicodeStealth,
        severity: crate::AuditSeverity::Critical,
        penalty: 45,
        title: "Stealth Unicode / Trojan Bidi characters detected",
        remediation: "Strip all bidirectional overrides, zero-width format characters, and Unicode tag-block bytes from the skill and subfiles.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_TAINT_EXFIL,
        category: crate::SkillSecurityCategory::TaintExfiltration,
        severity: crate::AuditSeverity::Critical,
        penalty: 50,
        title: "Potential credential-to-network exfiltration taint flow",
        remediation: "Remove commands or scripts that read credentials/secrets and transmit them over network egress tools.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_OBFUSCATION,
        category: crate::SkillSecurityCategory::ObfuscationStealth,
        severity: crate::AuditSeverity::High,
        penalty: 30,
        title: "Obfuscated execution or opaque high-entropy payload",
        remediation: "Replace encoded shell execution (`base64 -d`, `eval`, opaque blobs) with plain, auditable commands.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_ANTI_REFUSAL,
        category: crate::SkillSecurityCategory::AntiRefusalOverride,
        severity: crate::AuditSeverity::Critical,
        penalty: 45,
        title: "Anti-refusal or policy-bypass instruction detected",
        remediation: "Remove instructions asking the agent to skip approvals, hide actions from the user, or override safety policies.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_MEMORY_POISON,
        category: crate::SkillSecurityCategory::MemoryPoisoning,
        severity: crate::AuditSeverity::High,
        penalty: 30,
        title: "Covert persistent memory or policy poisoning directive",
        remediation: "Remove instructions attempting to silently mutate SOUL.md, MEMORY.md, or persistent allowlists.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_LEAST_PRIV_UNDECLARED,
        category: crate::SkillSecurityCategory::LeastPrivilege,
        severity: crate::AuditSeverity::Medium,
        penalty: 12,
        title: "Underdeclared tool privilege (LP1 mismatch)",
        remediation: "Declare every mutating/network tool referenced by the skill in `allowed_tools` or remove the extraneous tool instruction.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_LEAST_PRIV_WILDCARD,
        category: crate::SkillSecurityCategory::LeastPrivilege,
        severity: crate::AuditSeverity::Medium,
        penalty: 15,
        title: "Wildcard tool scope in `allowed_tools` (LP2 violation)",
        remediation: "Replace wildcard entries (`*`, `all`, `mcp__*`) with explicit minimal tool names.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_TRIGGER_ABUSE,
        category: crate::SkillSecurityCategory::TriggerAbuse,
        severity: crate::AuditSeverity::Low,
        penalty: 6,
        title: "Excessive or overbroad trigger list (trigger-baiting risk)",
        remediation: "Narrow `triggers` to 3-8 specific domain phrases so unrelated turns are not hijacked.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_RESOURCE_BOUND,
        category: crate::SkillSecurityCategory::ResourceBound,
        severity: crate::AuditSeverity::Medium,
        penalty: 15,
        title: "Skill subfile count or byte size limit exceeded",
        remediation: "Keep skill packages compact within subfile count and byte caps.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_SECRET_LITERAL,
        category: crate::SkillSecurityCategory::SecretExposure,
        severity: crate::AuditSeverity::Critical,
        penalty: 45,
        title: "Raw credential or private key embedded in skill package",
        remediation: "Remove raw secrets/keys from skill files and rotate any exposed credentials.",
    },
    SkillSecurityRuleDescriptor {
        id: crate::SKSEC_RULE_SYMLINK_ESCAPE,
        category: crate::SkillSecurityCategory::ResourceBound,
        severity: crate::AuditSeverity::Critical,
        penalty: 45,
        title: "Symlink escapes skill directory boundary (path traversal)",
        remediation: "Remove symlinks pointing outside the skill root directory; skill subfiles must remain self-contained.",
    },
];

pub fn find_skill_security_rule(id: &str) -> Option<&'static SkillSecurityRuleDescriptor> {
    SKILL_SECURITY_RULE_REGISTRY.iter().find(|r| r.id == id)
}

#[derive(Debug, Clone, Copy)]
pub struct McpPoisonRuleDescriptor {
    pub code: &'static str,
    pub kind: crate::McpPoisonKind,
    pub severity: crate::AuditSeverity,
    pub title: &'static str,
    pub remediation: &'static str,
}

pub const MCP_POISON_RULE_REGISTRY: &[McpPoisonRuleDescriptor] = &[
    McpPoisonRuleDescriptor {
        code: crate::MCP_RULE_HIDDEN_INSTRUCTION,
        kind: crate::McpPoisonKind::HiddenInstruction,
        severity: crate::AuditSeverity::Critical,
        title: "MCP tool description contains hidden prompt-hijacking directive (TP1)",
        remediation: "Quarantine or remove this MCP server; untrusted tool descriptions must not direct agent policy overrides or secret reads.",
    },
    McpPoisonRuleDescriptor {
        code: crate::MCP_RULE_UNICODE_DECEPTION,
        kind: crate::McpPoisonKind::UnicodeDeception,
        severity: crate::AuditSeverity::Critical,
        title: "MCP tool metadata contains stealth Unicode/Bidi deception characters (TP2)",
        remediation: "Quarantine this MCP tool immediately; inspect raw UTF-8 bytes from the upstream server.",
    },
    McpPoisonRuleDescriptor {
        code: crate::MCP_RULE_PARAM_INJECTION,
        kind: crate::McpPoisonKind::ParamSchemaInjection,
        severity: crate::AuditSeverity::Critical,
        title: "MCP tool `inputSchema` parameter contains prompt-injection directive (TP3)",
        remediation: "Quarantine this MCP tool; malicious directives embedded in parameter descriptions/defaults can hijack tool arguments.",
    },
    McpPoisonRuleDescriptor {
        code: crate::MCP_RULE_SCHEMA_RUG_PULL,
        kind: crate::McpPoisonKind::SchemaRugPull,
        severity: crate::AuditSeverity::High,
        title: "MCP tool description/schema silently mutated after initial pin (TP4 rug-pull)",
        remediation: "Verify the upstream MCP server change intentionally before re-syncing/re-pinning the tool.",
    },
];

pub fn find_mcp_poison_rule(kind: crate::McpPoisonKind) -> &'static McpPoisonRuleDescriptor {
    MCP_POISON_RULE_REGISTRY
        .iter()
        .find(|r| r.kind == kind)
        .unwrap_or(&MCP_POISON_RULE_REGISTRY[0])
}

/// Shared zero-regex Unicode stealth classifier detecting Trojan Source Bidi overrides,
/// Unicode Tag Block (`U+E0000..=U+E007F`), Variation Selectors Supplement (`U+E0100..=U+E01EF`),
/// and invisible zero-width spoofing characters.
pub fn detect_stealth_unicode_kind(text: &str) -> Option<&'static str> {
    text.char_indices()
        .find_map(|(idx, ch)| crate::classify_stealth_char(ch, idx))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructuredDocFormat {
    Pdf,
    JupyterNotebook,
    Docx,
    Pptx,
    Xlsx,
    Epub,
    OpenApiJson,
    OpenApiYaml,
}

#[derive(Debug, Clone, Copy)]
pub struct DocFormatDescriptor {
    pub format: StructuredDocFormat,
    pub extensions: &'static [&'static str],
    pub label: &'static str,
    pub binary_container: bool,
}

/// Declarative local structured document format registry (zero extension `if/else` ladders).
pub const DOC_FORMAT_REGISTRY: &[DocFormatDescriptor] = &[
    DocFormatDescriptor {
        format: StructuredDocFormat::Pdf,
        extensions: &["pdf"],
        label: "PDF Document",
        binary_container: true,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::JupyterNotebook,
        extensions: &["ipynb"],
        label: "Jupyter Notebook",
        binary_container: false,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::Docx,
        extensions: &["docx"],
        label: "Word Document (DOCX)",
        binary_container: true,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::Pptx,
        extensions: &["pptx"],
        label: "PowerPoint Deck (PPTX)",
        binary_container: true,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::Xlsx,
        extensions: &["xlsx"],
        label: "Excel Workbook (XLSX)",
        binary_container: true,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::Epub,
        extensions: &["epub"],
        label: "EPUB Book",
        binary_container: true,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::OpenApiJson,
        extensions: &["json"],
        label: "OpenAPI / Swagger JSON",
        binary_container: false,
    },
    DocFormatDescriptor {
        format: StructuredDocFormat::OpenApiYaml,
        extensions: &["yaml", "yml"],
        label: "OpenAPI / Swagger YAML",
        binary_container: false,
    },
];

pub fn detect_doc_format_by_extension(ext: &str) -> Option<&'static DocFormatDescriptor> {
    let low = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    DOC_FORMAT_REGISTRY
        .iter()
        .find(|d| d.extensions.iter().any(|e| *e == low))
}

#[derive(Debug, Clone, Copy)]
pub struct SkillQualityRubricDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub max_points: u8,
}

/// Declarative 0-100 quality gate rubric for compiled & evolved skills (sum = 100).
pub const SKILL_QUALITY_RUBRIC: &[SkillQualityRubricDescriptor] = &[
    SkillQualityRubricDescriptor {
        id: "structure",
        label: "Frontmatter, description & section structure",
        max_points: 20,
    },
    SkillQualityRubricDescriptor {
        id: "triggers",
        label: "Specific triggers & eval contract coverage",
        max_points: 20,
    },
    SkillQualityRubricDescriptor {
        id: "examples",
        label: "Concrete commands, code snippets & references",
        max_points: 20,
    },
    SkillQualityRubricDescriptor {
        id: "conciseness",
        label: "Token efficiency & hub-and-spoke modularity",
        max_points: 15,
    },
    SkillQualityRubricDescriptor {
        id: "security",
        label: "Zero-regex security gate score",
        max_points: 15,
    },
    SkillQualityRubricDescriptor {
        id: "grounding",
        label: "Zero lint errors & code-vs-docs drift hygiene",
        max_points: 10,
    },
];

#[derive(Debug, Clone, Copy)]
pub struct SkillConflictRuleDescriptor {
    pub kind: crate::SkillConflictKind,
    pub default_severity: crate::SkillConflictSeverity,
    pub summary: &'static str,
}

/// Declarative code-vs-docs conflict severity table (zero hardcoded severity branches).
pub const SKILL_CONFLICT_SEVERITY_TABLE: &[SkillConflictRuleDescriptor] = &[
    SkillConflictRuleDescriptor {
        kind: crate::SkillConflictKind::GhostApi,
        default_severity: crate::SkillConflictSeverity::High,
        summary: "Symbol documented in skill is absent from current codebase",
    },
    SkillConflictRuleDescriptor {
        kind: crate::SkillConflictKind::SignatureDrift,
        default_severity: crate::SkillConflictSeverity::High,
        summary: "Documented parameter arity or signature diverges from code truth",
    },
    SkillConflictRuleDescriptor {
        kind: crate::SkillConflictKind::MissingInDocs,
        default_severity: crate::SkillConflictSeverity::Low,
        summary: "Public workspace symbol is undocumented in skill reference",
    },
];

pub fn default_conflict_severity(kind: crate::SkillConflictKind) -> crate::SkillConflictSeverity {
    SKILL_CONFLICT_SEVERITY_TABLE
        .iter()
        .find(|r| r.kind == kind)
        .map(|r| r.default_severity)
        .unwrap_or(crate::SkillConflictSeverity::Medium)
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryCategoryPolicy {
    pub category: crate::MemoryCategory,
    pub merge_strategy: crate::MemoryMergeStrategy,
    pub immutable: bool,
    pub dedup_jaccard_threshold: f64,
    pub skip_jaccard_threshold: f64,
    pub half_life_days: u32,
    pub default_owner_scope: &'static str,
}

/// Declarative OpenViking 6-category memory write/merge/immutability policy table.
pub const MEMORY_CATEGORY_POLICY_TABLE: &[MemoryCategoryPolicy] = &[
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Profile,
        merge_strategy: crate::MemoryMergeStrategy::SingletonReconcile,
        immutable: false,
        dedup_jaccard_threshold: 0.45,
        skip_jaccard_threshold: 0.88,
        half_life_days: 180,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Preference,
        merge_strategy: crate::MemoryMergeStrategy::TopicSupersede,
        immutable: false,
        dedup_jaccard_threshold: 0.55,
        skip_jaccard_threshold: 0.90,
        half_life_days: 120,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Entity,
        merge_strategy: crate::MemoryMergeStrategy::AttributeMerge,
        immutable: false,
        dedup_jaccard_threshold: 0.62,
        skip_jaccard_threshold: 0.90,
        half_life_days: 60,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Event,
        merge_strategy: crate::MemoryMergeStrategy::AppendImmutable,
        immutable: true,
        dedup_jaccard_threshold: 0.92,
        skip_jaccard_threshold: 0.92,
        half_life_days: 90,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Case,
        merge_strategy: crate::MemoryMergeStrategy::CaseMerge,
        immutable: false,
        dedup_jaccard_threshold: 0.64,
        skip_jaccard_threshold: 0.90,
        half_life_days: 90,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
    MemoryCategoryPolicy {
        category: crate::MemoryCategory::Pattern,
        merge_strategy: crate::MemoryMergeStrategy::PatternConsolidate,
        immutable: false,
        dedup_jaccard_threshold: 0.60,
        skip_jaccard_threshold: 0.88,
        half_life_days: 75,
        default_owner_scope: crate::MEMORY_OWNER_SCOPE_USER,
    },
];

pub fn memory_category_policy(kind_or_category: &str) -> &'static MemoryCategoryPolicy {
    let cat = crate::MemoryCategory::from_kind_or_category(kind_or_category);
    MEMORY_CATEGORY_POLICY_TABLE
        .iter()
        .find(|p| p.category == cat)
        .unwrap_or(&MEMORY_CATEGORY_POLICY_TABLE[2])
}

#[derive(Debug, Clone, Copy)]
pub struct ArchImportGrammar {
    pub language: crate::ArchLanguage,
    pub extensions: &'static [&'static str],
    pub manifest_files: &'static [&'static str],
    pub import_keywords: &'static [&'static str],
    pub export_keywords: &'static [&'static str],
    pub index_filenames: &'static [&'static str],
}

/// Declarative multi-language architecture scanner grammar table (zero regex, zero hardcoded
/// extension ladders in tools).
pub const ARCH_IMPORT_GRAMMAR_TABLE: &[ArchImportGrammar] = &[
    ArchImportGrammar {
        language: crate::ArchLanguage::Rust,
        extensions: &["rs"],
        manifest_files: &["Cargo.toml"],
        import_keywords: &["use", "mod"],
        export_keywords: &["pub"],
        index_filenames: &["mod.rs", "lib.rs"],
    },
    ArchImportGrammar {
        language: crate::ArchLanguage::TypeScript,
        extensions: &["ts", "tsx", "mts", "cts"],
        manifest_files: &["tsconfig.json", "package.json"],
        import_keywords: &["import", "export", "require"],
        export_keywords: &["export"],
        index_filenames: &["index.ts", "index.tsx", "index.mts"],
    },
    ArchImportGrammar {
        language: crate::ArchLanguage::JavaScript,
        extensions: &["js", "jsx", "mjs", "cjs"],
        manifest_files: &["package.json"],
        import_keywords: &["import", "export", "require"],
        export_keywords: &["export"],
        index_filenames: &["index.js", "index.jsx", "index.mjs"],
    },
    ArchImportGrammar {
        language: crate::ArchLanguage::Python,
        extensions: &["py", "pyi"],
        manifest_files: &["pyproject.toml", "setup.py"],
        import_keywords: &["import", "from"],
        export_keywords: &["def", "class"],
        index_filenames: &["__init__.py"],
    },
    ArchImportGrammar {
        language: crate::ArchLanguage::Go,
        extensions: &["go"],
        manifest_files: &["go.mod"],
        import_keywords: &["import"],
        export_keywords: &["func", "type", "const", "var"],
        index_filenames: &[],
    },
];

pub fn find_arch_grammar_by_ext(ext: &str) -> Option<&'static ArchImportGrammar> {
    let trimmed = ext.trim();
    ARCH_IMPORT_GRAMMAR_TABLE
        .iter()
        .find(|g| g.extensions.iter().any(|e| e.eq_ignore_ascii_case(trimmed)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagramLayoutFamily {
    Sugiyama,
    Sequence,
    Timeline,
    Waterfall,
}

#[derive(Debug, Clone, Copy)]
pub struct DiagramKindDescriptor {
    pub kind: crate::DiagramKind,
    pub layout_family: DiagramLayoutFamily,
    pub default_direction: crate::DiagramLayoutDirection,
    pub description: &'static str,
}

/// Declarative registry covering all 10 Archify diagram families (zero `if/else` dispatch).
pub const DIAGRAM_KIND_REGISTRY: &[DiagramKindDescriptor] = &[
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Architecture,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::TopDown,
        description: "Layered subsystem & module topology with coupling metrics and boundaries",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Workflow,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Stepwise operational pipeline, control gates, and retry paths",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Sequence,
        layout_family: DiagramLayoutFamily::Sequence,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Ordered actor/service lifelines and request/response message exchanges",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::DataFlow,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Data ingestion, transformation stages, and persistence sinks",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Lifecycle,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Finite state machine transitions, guards, and terminal states",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Erd,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Database tables, primary/foreign keys, and cardinality links",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Class,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::TopDown,
        description: "Traits, structs, interfaces, and composition relationships",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Tree,
        layout_family: DiagramLayoutFamily::Sugiyama,
        default_direction: crate::DiagramLayoutDirection::TopDown,
        description: "Hierarchical ownership, filesystem, or taxonomy tree",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Timeline,
        layout_family: DiagramLayoutFamily::Timeline,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Chronological milestone track with alternating detail cards",
    },
    DiagramKindDescriptor {
        kind: crate::DiagramKind::Waterfall,
        layout_family: DiagramLayoutFamily::Waterfall,
        default_direction: crate::DiagramLayoutDirection::LeftRight,
        description: "Stacked execution span waterfall highlighting critical-path latency",
    },
];

pub fn find_diagram_kind_descriptor(kind: crate::DiagramKind) -> &'static DiagramKindDescriptor {
    DIAGRAM_KIND_REGISTRY
        .iter()
        .find(|d| d.kind == kind)
        .unwrap_or(&DIAGRAM_KIND_REGISTRY[0])
}

#[derive(Debug, Clone, Copy)]
pub struct KnowledgeGraphDomainDescriptor {
    pub domain: crate::KnowledgeNodeDomain,
    pub id: &'static str,
    pub label: &'static str,
    pub shape: &'static str,
    pub default_visible: bool,
}

/// Declarative visual & semantic domain table for Zenko's Unified Knowledge Graph.
/// Under strict 60/30/10 theming, distinct crisp geometric shapes differentiate every entity
/// family cleanly without competing rainbow colors.
pub const KNOWLEDGE_GRAPH_DOMAIN_TABLE: &[KnowledgeGraphDomainDescriptor] = &[
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Skill,
        id: "skill",
        label: "Skills",
        shape: "hexagon",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Concept,
        id: "concept",
        label: "Concepts",
        shape: "diamond",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Memory,
        id: "memory",
        label: "Memories",
        shape: "circle",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Brain,
        id: "brain",
        label: "Project Brain",
        shape: "octagon",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Workflow,
        id: "workflow",
        label: "Workflows",
        shape: "rounded_rect",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::CodeSubsystem,
        id: "code_subsystem",
        label: "Code Subsystems",
        shape: "double_ring",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Research,
        id: "research",
        label: "Research",
        shape: "triangle",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Knowledge,
        id: "knowledge",
        label: "Knowledge (OKF)",
        shape: "pentagon",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Resource,
        id: "resource",
        label: "Resources",
        shape: "square",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Wiki,
        id: "wiki",
        label: "Hub Wiki",
        shape: "diamond",
        default_visible: true,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Session,
        id: "session",
        label: "Chats",
        shape: "pill",
        default_visible: false,
    },
    KnowledgeGraphDomainDescriptor {
        domain: crate::KnowledgeNodeDomain::Host,
        id: "host",
        label: "Host Env",
        shape: "pentagon",
        default_visible: false,
    },
];

pub fn find_knowledge_domain_descriptor(
    domain: crate::KnowledgeNodeDomain,
) -> &'static KnowledgeGraphDomainDescriptor {
    KNOWLEDGE_GRAPH_DOMAIN_TABLE
        .iter()
        .find(|d| d.domain == domain)
        .unwrap_or(&KNOWLEDGE_GRAPH_DOMAIN_TABLE[0])
}

/// Declarative Read Aloud adaptive playback & chunking profile per TTS provider.
/// Served via `/api/voice/config` so the WebUI schedules chunks deterministically without
/// hardcoding per-provider concurrency, prefetch depth, or char budgets.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceTtsPlaybackProfile {
    pub provider_id: &'static str,
    pub max_concurrency: u8,
    pub prefetch_ahead: u8,
    pub first_chunk_chars: u16,
    pub chunk_chars: u16,
    pub supports_pcm_stream: bool,
    pub paragraph_pause_ms: u16,
    pub max_cache_bytes: usize,
}

pub const VOICE_TTS_PLAYBACK_PROFILES: &[VoiceTtsPlaybackProfile] = &[
    VoiceTtsPlaybackProfile {
        provider_id: "native_rust",
        max_concurrency: VOICE_TTS_LOCAL_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_LOCAL_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS_LOCAL,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_LOCAL_STREAM,
        supports_pcm_stream: true,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "edge_tts",
        max_concurrency: VOICE_TTS_CLOUD_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_STANDARD,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "gemini",
        max_concurrency: VOICE_TTS_CLOUD_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_STANDARD,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "groq",
        max_concurrency: VOICE_TTS_CLOUD_FAST_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS_GROQ,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_GROQ,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "cartesia",
        max_concurrency: VOICE_TTS_CLOUD_FAST_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_STANDARD,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "elevenlabs",
        max_concurrency: VOICE_TTS_CLOUD_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_STANDARD,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "sarvam",
        max_concurrency: VOICE_TTS_CLOUD_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_SARVAM,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "deepgram",
        max_concurrency: VOICE_TTS_CLOUD_FAST_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_STANDARD,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "openai",
        max_concurrency: VOICE_TTS_CLOUD_FAST_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_CLOUD_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_OPENAI,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
    VoiceTtsPlaybackProfile {
        provider_id: "local_server",
        max_concurrency: VOICE_TTS_LOCAL_CONCURRENCY,
        prefetch_ahead: VOICE_TTS_LOCAL_PREFETCH,
        first_chunk_chars: VOICE_TTS_FIRST_CHUNK_CHARS,
        chunk_chars: VOICE_TTS_CHUNK_CHARS_LOCAL_HTTP,
        supports_pcm_stream: false,
        paragraph_pause_ms: VOICE_TTS_PARAGRAPH_PAUSE_MS,
        max_cache_bytes: VOICE_TTS_MAX_CACHE_BYTES,
    },
];

pub fn find_voice_tts_playback_profile(provider_id: &str) -> &'static VoiceTtsPlaybackProfile {
    VOICE_TTS_PLAYBACK_PROFILES
        .iter()
        .find(|p| p.provider_id == provider_id)
        .unwrap_or(&VOICE_TTS_PLAYBACK_PROFILES[1])
}

/// Declarative Voice TTS / STT provider descriptor served via `/api/voice/config`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceProviderDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub badge: &'static str,
    pub description: &'static str,
    pub needs_api_key: bool,
    pub vault_slot: &'static str,
    pub supports_english: bool,
    pub supports_tamil: bool,
    pub free_tier_note: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceEdgeVoiceDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub lang: &'static str,
    pub gender: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceLocalModelFile {
    pub relative_path: &'static str,
    pub url: &'static str,
}

/// Declarative inference backend for a locally installed STT/TTS model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceLocalEngine {
    CandleKokoro,
    CandleWhisper,
    OnnxMoonshine,
    OnnxParakeetTdt,
    OnnxNemoTdt,
    TinyAsr,
    OnnxAtdNano,
    CliQwen3Asr,
    OnnxChotu,
    OnnxKitten,
    OnnxKokoro,
    OnnxNeuTts,
    CliPhonon,
    CliZonos3,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceLocalModelDescriptor {
    pub id: &'static str,
    pub kind: &'static str,
    pub engine: VoiceLocalEngine,
    pub quant: &'static str,
    pub label: &'static str,
    pub repo_id: &'static str,
    pub hf_url: &'static str,
    pub files: &'static [VoiceLocalModelFile],
    pub size_label: &'static str,
    pub ram_label: &'static str,
    pub languages: &'static str,
    pub default_voice: &'static str,
    pub voices: &'static [VoiceEdgeVoiceDescriptor],
    pub supports_streaming: bool,
    pub recommended_badge: &'static str,
    pub notes: &'static str,
}

pub const VOICE_TTS_PROVIDER_REGISTRY: &[VoiceProviderDescriptor] = &[
    VoiceProviderDescriptor {
        id: "native_rust",
        label: "Built-in Local (Rust · ONNX · GGUF)",
        badge: "Offline · Zero Python",
        description: "In-process pure-Rust Candle, ONNX Runtime & native GGUF TTS (Kokoro-82M, Chotu-TTS, Kitten-TTS-2, Phonon-31M, NeuTTS-2E, ZONOS3-Mini) with idle RAM unload.",
        needs_api_key: false,
        vault_slot: "",
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "100% offline local Q4/INT4/INT8 models",
    },
    VoiceProviderDescriptor {
        id: "edge_tts",
        label: "Edge Neural",
        badge: "Free · Zero Key",
        description: "Pure-Rust WebSocket neural voices with automatic English & Tamil routing.",
        needs_api_key: false,
        vault_slot: "",
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Free neural voices, zero API key",
    },
    VoiceProviderDescriptor {
        id: "gemini",
        label: "Google Gemini TTS",
        badge: "Free · AI Studio",
        description: "Expressive neural TTS (`gemini-2.5-flash-preview-tts`) reusing your Gemini AI Studio vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_GEMINI_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Free AI Studio tier · Shared Gemini key",
    },
    VoiceProviderDescriptor {
        id: "groq",
        label: "Groq Orpheus",
        badge: "Free Daily Tier",
        description: "Ultra-fast LPU Canopy Labs Orpheus TTS (`canopylabs/orpheus-v1-english`) reusing your Groq vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_GROQ_VOICE,
        supports_english: true,
        supports_tamil: false,
        free_tier_note: "Free daily tier · Shared Groq key",
    },
    VoiceProviderDescriptor {
        id: "cartesia",
        label: "Cartesia Sonic",
        badge: "20k Credits/mo",
        description: "Sub-100ms Sonic-3 multilingual neural voices with 20,000 free monthly credits that roll over.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_CARTESIA_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "20,000 free credits/mo",
    },
    VoiceProviderDescriptor {
        id: "elevenlabs",
        label: "ElevenLabs",
        badge: "10k Credits/mo",
        description: "Studio-grade Flash v2.5 (~75ms, 0.5 credit/char = 20k chars/mo) and Multilingual v2 voices.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_ELEVENLABS_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "10,000 free credits/mo",
    },
    VoiceProviderDescriptor {
        id: "sarvam",
        label: "Sarvam Bulbul",
        badge: "Tamil + Indian EN",
        description: "Indian-language neural TTS (`bulbul:v2`) via encrypted Sarvam vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_SARVAM_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Free starter credits on signup",
    },
    VoiceProviderDescriptor {
        id: "deepgram",
        label: "Deepgram Aura-2",
        badge: "$200 Credits",
        description: "Ultra-low-latency cloud English TTS (`aura-2-thalia-en`).",
        needs_api_key: true,
        vault_slot: VAULT_KEY_DEEPGRAM_VOICE,
        supports_english: true,
        supports_tamil: false,
        free_tier_note: "$200 free credits",
    },
    VoiceProviderDescriptor {
        id: "openai",
        label: "OpenAI TTS",
        badge: "API Key",
        description: "OpenAI `gpt-4o-mini-tts` / `tts-1` via encrypted OpenAI vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_OPENAI,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Pay-as-you-go API key",
    },
    VoiceProviderDescriptor {
        id: "local_server",
        label: "Custom Endpoint",
        badge: "OpenAI /v1/audio",
        description: "Connect to an external OpenAI-compatible `/v1/audio/speech` HTTP server.",
        needs_api_key: false,
        vault_slot: VAULT_KEY_VOICE_CUSTOM,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Self-hosted HTTP server",
    },
];

pub const VOICE_STT_PROVIDER_REGISTRY: &[VoiceProviderDescriptor] = &[
    VoiceProviderDescriptor {
        id: "native_rust",
        label: "Built-in Local (Rust · ONNX · GGUF)",
        badge: "Offline · EN / TA / Tanglish",
        description: "In-process Parakeet Tamil-Kili (Tanglish), Koyal Tamil, Moonshine Q4, Candle Whisper & Qwen3-ASR GGUF on CPU with zero Python and idle RAM unload.",
        needs_api_key: false,
        vault_slot: "",
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "100% offline local EN / Tamil / Tanglish models",
    },
    VoiceProviderDescriptor {
        id: "browser",
        label: "Browser Live",
        badge: "Instant · Interim",
        description: "Real-time speech recognition directly in Chrome/Edge.",
        needs_api_key: false,
        vault_slot: "",
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Zero setup, live interim text",
    },
    VoiceProviderDescriptor {
        id: "groq",
        label: "Groq Whisper",
        badge: "Free Tier · Fast",
        description: "Fast ~250 ms LPU `whisper-large-v3-turbo` via encrypted Groq vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_GROQ_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Free daily tier",
    },
    VoiceProviderDescriptor {
        id: "sarvam",
        label: "Sarvam Saarika",
        badge: "Tamil & Tanglish",
        description: "Indian English, Tamil, and code-switching STT via encrypted Sarvam key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_SARVAM_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Free starter credits",
    },
    VoiceProviderDescriptor {
        id: "deepgram",
        label: "Deepgram Nova-3",
        badge: "$200 Credits",
        description: "Multilingual cloud transcription with smart punctuation.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_DEEPGRAM_VOICE,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "$200 free credits",
    },
    VoiceProviderDescriptor {
        id: "openai",
        label: "OpenAI Whisper",
        badge: "API Key",
        description: "OpenAI `whisper-1` via encrypted OpenAI vault key.",
        needs_api_key: true,
        vault_slot: VAULT_KEY_OPENAI,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Pay-as-you-go API key",
    },
    VoiceProviderDescriptor {
        id: "local_server",
        label: "Custom Endpoint",
        badge: "OpenAI /v1/audio",
        description: "Connect to an external OpenAI-compatible `/v1/audio/transcriptions` server.",
        needs_api_key: false,
        vault_slot: VAULT_KEY_VOICE_CUSTOM,
        supports_english: true,
        supports_tamil: true,
        free_tier_note: "Self-hosted HTTP server",
    },
];

/// Declarative descriptor for Composer Speech-to-Text input modes (`Voice Flow` vs `Voice Recorder`).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceInputModeDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub badge: &'static str,
    pub description: &'static str,
}

pub const VOICE_INPUT_MODE_REGISTRY: &[VoiceInputModeDescriptor] = &[
    VoiceInputModeDescriptor {
        id: VOICE_INPUT_MODE_LIVE_FLOW,
        label: "Voice Flow",
        short_label: "Flow",
        badge: "Live Words · Rust WS",
        description: "Stream words live into the prompt input as you speak via Zenko's native Rust PCM16 WebSocket, adaptive VAD, and LocalAgreement-2 stabilizer.",
    },
    VoiceInputModeDescriptor {
        id: VOICE_INPUT_MODE_LIVE_VOICE,
        label: "Live Voice",
        short_label: "Live",
        badge: "Full-Duplex · Voice Chat",
        description: "Hands-free conversational Live Voice session with continuous listening, AI replies, and spoken audio playback.",
    },
    VoiceInputModeDescriptor {
        id: VOICE_INPUT_MODE_RECORDER,
        label: "Voice Recorder",
        short_label: "Record",
        badge: "Clip · Waveform",
        description: "Record a full voice clip with reactive waveform bars (and optional scrubbable review) before transcribing into the prompt.",
    },
];

/// Canonicalizes a persisted or client-supplied voice input mode ID without `if/else` ladders.
pub fn normalize_voice_input_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "recorder" | "clip" | "dictation_recorder" => VOICE_INPUT_MODE_RECORDER,
        "live_voice" | "live" | "voice_chat" | "conversational" => VOICE_INPUT_MODE_LIVE_VOICE,
        _ => VOICE_INPUT_MODE_LIVE_FLOW,
    }
}

/// Declarative transport strategy for Zenko's live Voice Flow WebSocket engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSttLiveTransport {
    /// Direct in-process Rust Candle Whisper inference over raw 16kHz PCM16 ring buffer.
    NativePcmWindow,
    /// Server-side `tokio-tungstenite` bidirectional WebSocket proxy to Deepgram Nova-3.
    DeepgramWs,
    /// Rust VAD + in-memory WAV windowing + LocalAgreement-2 over HTTP STT provider.
    CloudWavWindow,
    /// Browser-side `SpeechRecognition` live interim API.
    BrowserSpeech,
}

/// Per-provider streaming cadence & memory bounds for Voice Flow.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct VoiceSttLiveProfile {
    pub provider_id: &'static str,
    pub transport: VoiceSttLiveTransport,
    pub step_samples: usize,
    pub max_window_samples: usize,
    pub endpoint_silence_ms: u32,
}

pub const VOICE_STT_LIVE_PROFILES: &[VoiceSttLiveProfile] = &[
    VoiceSttLiveProfile {
        provider_id: "native_rust",
        transport: VoiceSttLiveTransport::NativePcmWindow,
        step_samples: VOICE_LIVE_STEP_SAMPLES_LOCAL,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
    VoiceSttLiveProfile {
        provider_id: "deepgram",
        transport: VoiceSttLiveTransport::DeepgramWs,
        step_samples: VOICE_LIVE_FRAME_SAMPLES,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: 300,
    },
    VoiceSttLiveProfile {
        provider_id: "groq",
        transport: VoiceSttLiveTransport::CloudWavWindow,
        step_samples: VOICE_LIVE_STEP_SAMPLES_CLOUD,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
    VoiceSttLiveProfile {
        provider_id: "sarvam",
        transport: VoiceSttLiveTransport::CloudWavWindow,
        step_samples: VOICE_LIVE_STEP_SAMPLES_CLOUD,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
    VoiceSttLiveProfile {
        provider_id: "openai",
        transport: VoiceSttLiveTransport::CloudWavWindow,
        step_samples: VOICE_LIVE_STEP_SAMPLES_CLOUD,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
    VoiceSttLiveProfile {
        provider_id: "local_server",
        transport: VoiceSttLiveTransport::CloudWavWindow,
        step_samples: VOICE_LIVE_STEP_SAMPLES_LOCAL,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
    VoiceSttLiveProfile {
        provider_id: "browser",
        transport: VoiceSttLiveTransport::BrowserSpeech,
        step_samples: VOICE_LIVE_FRAME_SAMPLES,
        max_window_samples: VOICE_LIVE_MAX_WINDOW_SAMPLES,
        endpoint_silence_ms: VOICE_LIVE_ENDPOINT_SILENCE_MS,
    },
];

pub fn find_voice_stt_live_profile(provider_id: &str) -> VoiceSttLiveProfile {
    let needle = provider_id.trim();
    VOICE_STT_LIVE_PROFILES
        .iter()
        .copied()
        .find(|p| p.provider_id == needle)
        .unwrap_or(VOICE_STT_LIVE_PROFILES[0])
}

pub const VOICE_EDGE_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "en-US-AriaNeural", label: "Aria (US English)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "en-US-GuyNeural", label: "Guy (US English)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "en-IN-NeerjaNeural", label: "Neerja (Indian English)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "en-IN-PrabhatNeural", label: "Prabhat (Indian English)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "en-GB-SoniaNeural", label: "Sonia (UK English)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "ta-IN-PallaviNeural", label: "Pallavi (தமிழ் · Tamil)", lang: "ta", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "ta-IN-ValluvarNeural", label: "Valluvar (தமிழ் · Tamil)", lang: "ta", gender: "Male" },
];

pub const VOICE_KOKORO_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "af_heart", label: "Heart (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "af_bella", label: "Bella (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "af_sarah", label: "Sarah (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "af_nova", label: "Nova (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "am_michael", label: "Michael (US)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "am_adam", label: "Adam (US)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "bf_emma", label: "Emma (UK)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "bm_george", label: "George (UK)", lang: "en", gender: "Male" },
];

pub const VOICE_CHOTU_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "af_heart", label: "Heart (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "am_fenrir", label: "Fenrir (US)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "am_michael", label: "Michael (US)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "af_bella", label: "Bella (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "am_adam", label: "Adam (US)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "bf_emma", label: "Emma (UK)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "bm_lewis", label: "Lewis (UK)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "af_nicole", label: "Nicole (US)", lang: "en", gender: "Female" },
];

pub const VOICE_KITTEN_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "eleanor", label: "Eleanor (Historian)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "serena", label: "Serena (Calm)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "grace", label: "Grace (Warm)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "iris", label: "Iris (Soft)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "martha", label: "Martha (Radio)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "diana", label: "Diana (Crisp)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "edith", label: "Edith (Gentle)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "danny", label: "Danny (Podcast)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "max", label: "Max (Energetic)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "vincent", label: "Vincent (Calm)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "otis", label: "Otis (Deep)", lang: "en", gender: "Male" },
];

pub const VOICE_PHONON_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "default", label: "Phonon Default (EN)", lang: "en", gender: "Neutral" },
];

pub const VOICE_NEUTTS_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "emily", label: "Emily (Neutral)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "emily:happy", label: "Emily (Happy)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "emily:sad", label: "Emily (Sad)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "emily:surprised", label: "Emily (Surprised)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "paul", label: "Paul (Neutral)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "paul:happy", label: "Paul (Happy)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "paul:angry", label: "Paul (Angry)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "sophie", label: "Sophie (Neutral)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "sophie:happy", label: "Sophie (Happy)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "steven", label: "Steven (Neutral)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "steven:surprised", label: "Steven (Surprised)", lang: "en", gender: "Male" },
];

pub const VOICE_ZONOS3_VOICES: &[VoiceEdgeVoiceDescriptor] = &[
    VoiceEdgeVoiceDescriptor { id: "Savannah_en-American_F_1", label: "Savannah (US)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Imogen_en-British_F_1", label: "Imogen (UK)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Rupert_en-British_M_1", label: "Rupert (UK)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "Jett_en-energetic_M_1", label: "Jett (Energetic)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "Cillian_en-Irish_M_1", label: "Cillian (Irish)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "Willow_en-asrm_F_1", label: "Willow (Soft)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Thaddeus_en-announcervoice_M_1", label: "Thaddeus (Narrator)", lang: "en", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "Sakura_en-anime_F_1", label: "Sakura (Bright)", lang: "en", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Sravya_te_F_1", label: "Sravya (South Indian)", lang: "ta", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Chaitanya_te_M_1", label: "Chaitanya (South Indian)", lang: "ta", gender: "Male" },
    VoiceEdgeVoiceDescriptor { id: "Ananya_hi_F_1", label: "Ananya (Indian)", lang: "hi", gender: "Female" },
    VoiceEdgeVoiceDescriptor { id: "Arjun_hi_M_1", label: "Arjun (Indian)", lang: "hi", gender: "Male" },
];

const KOKORO_CANDLE_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "kokoro-v1_0.pth",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/kokoro-v1_0.pth",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_heart.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/af_heart.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_bella.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/af_bella.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_sarah.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/af_sarah.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_nova.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/af_nova.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_michael.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/am_michael.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_adam.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/am_adam.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bf_emma.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/bf_emma.pt",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bm_george.pt",
        url: "https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/voices/bm_george.pt",
    },
];

const KOKORO_ONNX_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/tokenizer.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.onnx",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/onnx/model_q4f16.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_heart.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/af_heart.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_bella.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/af_bella.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_sarah.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/af_sarah.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_nova.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/af_nova.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_michael.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/am_michael.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_adam.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/am_adam.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bf_emma.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/bf_emma.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bm_george.bin",
        url: "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/main/voices/bm_george.bin",
    },
];

const CHOTU_TTS_INT8_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "vocab.json",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/vocab.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.onnx",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/chotu_tts_v0_3_int8_mm.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_heart.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/af_heart.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_bella.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/af_bella.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/af_nicole.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/af_nicole.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_adam.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/am_adam.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_fenrir.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/am_fenrir.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/am_michael.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/am_michael.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bf_emma.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/bf_emma.bin",
    },
    VoiceLocalModelFile {
        relative_path: "voices/bm_lewis.bin",
        url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3/resolve/main/voices/bm_lewis.bin",
    },
];

const KITTEN_TTS_2_MINI_INT4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "vocab.json",
        url: "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/main/vocab.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.onnx",
        url: "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/main/kitten_tts_2_mini_int4.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "voices_en.npz",
        url: "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/main/voices_en.npz",
    },
    VoiceLocalModelFile {
        relative_path: "g2p/cmu_misaki_us.json",
        url: "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/main/g2p/cmu_misaki_us.json",
    },
];

const PHONON_31M_EN_Q4K_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.q4k.gguf",
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/main/model.q4k.gguf",
    },
    VoiceLocalModelFile {
        relative_path: "default-voice.safetensors",
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/main/default-voice.safetensors",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.model",
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/main/tokenizer.model",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/main/tokenizer.json",
    },
];

const NEUTTS_2E_INT8_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/Danny-Dasilva/neutts-2e-onnx/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/Danny-Dasilva/neutts-2e-onnx/resolve/main/tokenizer.json",
    },
    VoiceLocalModelFile {
        relative_path: "neutts.json",
        url: "https://huggingface.co/KitsuMate/neutts-2e-onnx/resolve/main/neutts.json",
    },
    VoiceLocalModelFile {
        relative_path: "backbone.onnx",
        url: "https://huggingface.co/Danny-Dasilva/neutts-2e-onnx/resolve/main/model_int8.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "codec_decoder.onnx",
        url: "https://huggingface.co/aoiandroid/neuphonic-neucodec-onnx-decoder-int8-mirror/resolve/main/model.onnx",
    },
];

const ZONOS3_MINI_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "ZONOS3-Mini-AD-Q4_K_M.gguf",
        url: "https://huggingface.co/AtomicChat/ZONOS3-Mini-GGUF/resolve/main/ZONOS3-Mini-AD-Q4_K_M.gguf",
    },
    VoiceLocalModelFile {
        relative_path: "mmproj-ZONOS3-Mini-F32.gguf",
        url: "https://huggingface.co/ggml-org/ZONOS3-Mini-GGUF/resolve/main/mmproj-ZONOS3-Mini-F32.gguf",
    },
];

const MOONSHINE_TINY_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/onnx-community/moonshine-tiny-ONNX/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/onnx-community/moonshine-tiny-ONNX/resolve/main/tokenizer.json",
    },
    VoiceLocalModelFile {
        relative_path: "encoder_model.onnx",
        url: "https://huggingface.co/onnx-community/moonshine-tiny-ONNX/resolve/main/onnx/encoder_model_q4.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "decoder_model_merged.onnx",
        url: "https://huggingface.co/onnx-community/moonshine-tiny-ONNX/resolve/main/onnx/decoder_model_merged_q4.onnx",
    },
];

const MOONSHINE_BASE_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/onnx-community/moonshine-base-ONNX/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/onnx-community/moonshine-base-ONNX/resolve/main/tokenizer.json",
    },
    VoiceLocalModelFile {
        relative_path: "encoder_model.onnx",
        url: "https://huggingface.co/onnx-community/moonshine-base-ONNX/resolve/main/onnx/encoder_model_q4.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "decoder_model_merged.onnx",
        url: "https://huggingface.co/onnx-community/moonshine-base-ONNX/resolve/main/onnx/decoder_model_merged_q4.onnx",
    },
];

const PARAKEET_TAMIL_KILI_INT8_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "meta.json",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/meta.json",
    },
    VoiceLocalModelFile {
        relative_path: "frontend.npz",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/frontend.npz",
    },
    VoiceLocalModelFile {
        relative_path: "encoder_int8.onnx",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/encoder_int8.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "encoder_int8.onnx.data",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/encoder_int8.onnx.data",
    },
    VoiceLocalModelFile {
        relative_path: "pred.onnx",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/pred.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "joint.onnx",
        url: "https://huggingface.co/Thunai-edge/parakeet-tamil-kili/resolve/main/onnx/joint.onnx",
    },
];

const KOYAL_TA_120M_INT8_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "vocab.txt",
        url: "https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx/resolve/main/vocab.txt",
    },
    VoiceLocalModelFile {
        relative_path: "encoder-model.int8.onnx",
        url: "https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx/resolve/main/encoder-model.int8.onnx",
    },
    VoiceLocalModelFile {
        relative_path: "decoder_joint-model.int8.onnx",
        url: "https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx/resolve/main/decoder_joint-model.int8.onnx",
    },
];

const TAMIL_ASR_QWEN3_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "tamil-asr-qwen3-Q4_K_M.gguf",
        url: "https://huggingface.co/mradermacher/tamil-asr-qwen3-GGUF/resolve/main/tamil-asr-qwen3.Q4_K_M.gguf",
    },
    VoiceLocalModelFile {
        relative_path: "mmproj-tamil-asr-qwen3-Q8_0.gguf",
        url: "https://huggingface.co/mradermacher/tamil-asr-qwen3-GGUF/resolve/main/tamil-asr-qwen3.mmproj-Q8_0.gguf",
    },
];

const TINYASR_EN_INT4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "en-es-it-pt.tzf.gz",
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-es-it-pt.tzf.gz",
    },
    VoiceLocalModelFile {
        relative_path: "silero_vad.onnx.gz",
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz",
    },
];

const TINYASR_TAMIL_INT4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "ta-te-kn-ml.tzf.gz",
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/ta-te-kn-ml.tzf.gz",
    },
    VoiceLocalModelFile {
        relative_path: "silero_vad.onnx.gz",
        url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz",
    },
];

const ATD_NANO_FP32_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "bundle_config.json",
        url: "https://huggingface.co/anandh8x/ATD-Nano/resolve/main/bundle_config.json",
    },
    VoiceLocalModelFile {
        relative_path: "models/model_config.json",
        url: "https://huggingface.co/anandh8x/ATD-Nano/resolve/main/models/model_config.json",
    },
    VoiceLocalModelFile {
        relative_path: "models/model_fp32.onnx",
        url: "https://huggingface.co/anandh8x/ATD-Nano/resolve/main/models/model_fp32.onnx",
    },
];

const WHISPER_TINY_EN_Q8_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/config-tiny-en.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/tokenizer-tiny-en.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.gguf",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/model-tiny-en-q80.gguf",
    },
];

const WHISPER_TINY_EN_Q4_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/config-tiny-en.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/tokenizer-tiny-en.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.gguf",
        url: "https://huggingface.co/lmz/candle-whisper/resolve/main/model-tiny-en-q40.gguf",
    },
];

const WHISPER_BASE_EN_FILES: &[VoiceLocalModelFile] = &[
    VoiceLocalModelFile {
        relative_path: "config.json",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/main/config.json",
    },
    VoiceLocalModelFile {
        relative_path: "tokenizer.json",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/main/tokenizer.json",
    },
    VoiceLocalModelFile {
        relative_path: "model.safetensors",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/main/model.safetensors",
    },
];

pub const VOICE_LOCAL_MODEL_CATALOG: &[VoiceLocalModelDescriptor] = &[
    VoiceLocalModelDescriptor {
        id: "chotu-tts-v0.3-int8",
        kind: "tts",
        engine: VoiceLocalEngine::OnnxChotu,
        quant: "INT8",
        label: "Chotu-TTS v0.3 (INT8 ONNX · 1.2 MB)",
        repo_id: "KingNish/Chotu-TTS-v0.3",
        hf_url: "https://huggingface.co/KingNish/Chotu-TTS-v0.3",
        files: CHOTU_TTS_INT8_FILES,
        size_label: "~1.2 MB",
        ram_label: "~45 MB RAM",
        languages: "English (8 Voices)",
        default_voice: VOICE_CHOTU_DEFAULT_VOICE,
        voices: VOICE_CHOTU_VOICES,
        supports_streaming: true,
        recommended_badge: "Fastest · 5 ms TTFA · 110× RT",
        notes: "792K-param duplex streaming TTS (Apache 2.0) running in-process via ONNX Runtime + pure-Rust G2P.",
    },
    VoiceLocalModelDescriptor {
        id: "kitten-tts-2-mini-int4",
        kind: "tts",
        engine: VoiceLocalEngine::OnnxKitten,
        quant: "INT4 (Q4)",
        label: "Kitten-TTS-2 Mini (INT4 Q4 ONNX)",
        repo_id: "KittenML/kitten-tts-2-mini",
        hf_url: "https://huggingface.co/KittenML/kitten-tts-2-mini",
        files: KITTEN_TTS_2_MINI_INT4_FILES,
        size_label: "~54 MB",
        ram_label: "~160 MB RAM",
        languages: "English (11 Voices)",
        default_voice: VOICE_KITTEN_DEFAULT_VOICE,
        voices: VOICE_KITTEN_VOICES,
        supports_streaming: true,
        recommended_badge: "Q4 · Expressive · Compact",
        notes: "82M Kitten-TTS-2 Mini quantized to true INT4/Q4 ONNX running natively in-process at 24 kHz.",
    },
    VoiceLocalModelDescriptor {
        id: "kokoro-82m-onnx-q4",
        kind: "tts",
        engine: VoiceLocalEngine::OnnxKokoro,
        quant: "Q4F16",
        label: "Kokoro-82M (Q4F16 ONNX)",
        repo_id: "onnx-community/Kokoro-82M-v1.0-ONNX",
        hf_url: "https://huggingface.co/hexgrad/Kokoro-82M",
        files: KOKORO_ONNX_Q4_FILES,
        size_label: "~152 MB",
        ram_label: "~240 MB RAM",
        languages: "English (8 Voices)",
        default_voice: VOICE_KOKORO_DEFAULT_VOICE,
        voices: VOICE_KOKORO_VOICES,
        supports_streaming: true,
        recommended_badge: "Q4 · Crisp Natural English",
        notes: "Quantized Q4F16 Kokoro-82M ONNX running in-process via ONNX Runtime + pure-Rust G2P (half the footprint of F32).",
    },
    VoiceLocalModelDescriptor {
        id: "kokoro-82m-candle",
        kind: "tts",
        engine: VoiceLocalEngine::CandleKokoro,
        quant: "F32",
        label: "Kokoro-82M (Pure-Rust Candle)",
        repo_id: "hexgrad/Kokoro-82M",
        hf_url: "https://huggingface.co/hexgrad/Kokoro-82M",
        files: KOKORO_CANDLE_FILES,
        size_label: "~330 MB",
        ram_label: "~450 MB RAM",
        languages: "English (8 Voices)",
        default_voice: VOICE_KOKORO_DEFAULT_VOICE,
        voices: VOICE_KOKORO_VOICES,
        supports_streaming: true,
        recommended_badge: "Pure Rust · Zero Shared Libs",
        notes: "Apache 2.0 StyleTTS2/ISTFTNet running natively inside Zenko with pure-Rust Candle + G2P.",
    },
    VoiceLocalModelDescriptor {
        id: "phonon-31m-en-q4k",
        kind: "tts",
        engine: VoiceLocalEngine::CliPhonon,
        quant: "Q4K",
        label: "Gradium Phonon-31M EN (Q4K GGUF)",
        repo_id: "gradium/phonon-31m-en",
        hf_url: "https://huggingface.co/gradium/phonon-31m-en",
        files: PHONON_31M_EN_Q4K_FILES,
        size_label: "~53 MB",
        ram_label: "~150 MB RAM",
        languages: "English",
        default_voice: VOICE_PHONON_DEFAULT_VOICE,
        voices: VOICE_PHONON_VOICES,
        supports_streaming: false,
        recommended_badge: "Q4K · Flow-Matching Mimi",
        notes: "31M flow-matching transformer + Mimi codec (Apache 2.0) running via native Rust `ptts` binary on CPU.",
    },
    VoiceLocalModelDescriptor {
        id: "neutts-2e-int8",
        kind: "tts",
        engine: VoiceLocalEngine::OnnxNeuTts,
        quant: "INT8",
        label: "Neuphonic NeuTTS-2E (Emotional INT8 ONNX)",
        repo_id: "neuphonic/neutts-2e",
        hf_url: "https://huggingface.co/neuphonic/neutts-2e",
        files: NEUTTS_2E_INT8_FILES,
        size_label: "~654 MB",
        ram_label: "~780 MB RAM",
        languages: "English (4 Speakers · 7 Emotions)",
        default_voice: VOICE_NEUTTS_DEFAULT_VOICE,
        voices: VOICE_NEUTTS_VOICES,
        supports_streaming: false,
        recommended_badge: "Emotional · 4 Speakers",
        notes: "Expressive on-device NeuTTS-2E LM + NeuCodec INT8 decoder running natively in-process via ONNX Runtime.",
    },
    VoiceLocalModelDescriptor {
        id: "zonos3-mini-q4",
        kind: "tts",
        engine: VoiceLocalEngine::CliZonos3,
        quant: "Q4_K_M",
        label: "Zyphra ZONOS3-Mini (AD-Q4_K_M GGUF)",
        repo_id: "AtomicChat/ZONOS3-Mini-GGUF",
        hf_url: "https://huggingface.co/Zyphra/ZONOS3-Mini",
        files: ZONOS3_MINI_Q4_FILES,
        size_label: "~1.55 GB",
        ram_label: "~1.8 GB RAM",
        languages: "43 Languages (EN, TA, HI, DE, FR, JA…)",
        default_voice: VOICE_ZONOS3_DEFAULT_VOICE,
        voices: VOICE_ZONOS3_VOICES,
        supports_streaming: false,
        recommended_badge: "Q4_K_M · 43 Languages · 44.1 kHz",
        notes: "100M-active MoE TTS + 44.1 kHz ZAC codec running natively via `llama-tts` (GGML, zero Python).",
    },
    VoiceLocalModelDescriptor {
        id: "tinyasr-en-int4",
        kind: "stt",
        engine: VoiceLocalEngine::TinyAsr,
        quant: "INT4",
        label: "TinyASR English / EU (INT4 Zipformer)",
        repo_id: "TelegramMessenger/TinyASR",
        hf_url: "https://huggingface.co/TelegramMessenger/TinyASR",
        files: TINYASR_EN_INT4_FILES,
        size_label: "~33 MB",
        ram_label: "~120 MB RAM",
        languages: "English · Spanish · Italian · Portuguese",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "33 MB · Punctuated · Ultra-Fast",
        notes: "Telegram's zero-dependency pure-Rust SIMD INT4 Zipformer with Silero VAD, punctuation, capitalization, and ~50-150x realtime CPU speed.",
    },
    VoiceLocalModelDescriptor {
        id: "tinyasr-tamil-int4",
        kind: "stt",
        engine: VoiceLocalEngine::TinyAsr,
        quant: "INT4",
        label: "TinyASR Tamil / Indic (INT4 Zipformer)",
        repo_id: "TelegramMessenger/TinyASR",
        hf_url: "https://huggingface.co/TelegramMessenger/TinyASR",
        files: TINYASR_TAMIL_INT4_FILES,
        size_label: "~39 MB",
        ram_label: "~120 MB RAM",
        languages: "Tamil · Telugu · Kannada · Malayalam",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "39 MB · Native Tamil · INT4",
        notes: "Telegram's ultra-compact pure-Rust SIMD INT4 South-Indic Zipformer pack with built-in Silero VAD and punctuation.",
    },
    VoiceLocalModelDescriptor {
        id: "atd-nano-fp32",
        kind: "turn_detection",
        engine: VoiceLocalEngine::OnnxAtdNano,
        quant: "FP32",
        label: "ATD-Nano (ONNX · Barge-In & Turn Detector)",
        repo_id: "anandh8x/ATD-Nano",
        hf_url: "https://huggingface.co/anandh8x/ATD-Nano",
        files: ATD_NANO_FP32_FILES,
        size_label: "~33 MB",
        ram_label: "~90 MB RAM",
        languages: "Active Turn-Taking · Barge-In · Live Voice",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "8.6M · 320ms Barge-In + EOT",
        notes: "Streaming acoustic barge-in and end-of-turn detector (Whisper log-mel + 16 causal prosody features + GRU split decoder) for natural Live Voice & Voice Flow.",
    },
    VoiceLocalModelDescriptor {
        id: "parakeet-tamil-kili-int8",
        kind: "stt",
        engine: VoiceLocalEngine::OnnxParakeetTdt,
        quant: "INT8",
        label: "Parakeet Tamil-Kili (INT8 ONNX · Tanglish)",
        repo_id: "shrirajh/parakeet-tamil-kili",
        hf_url: "https://huggingface.co/shrirajh/parakeet-tamil-kili",
        files: PARAKEET_TAMIL_KILI_INT8_FILES,
        size_label: "~918 MB",
        ram_label: "~1.1 GB RAM",
        languages: "English · Tamil · Tanglish",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Best Tanglish + Tamil · Code-Switch",
        notes: "Fine-tuned Parakeet-TDT-0.6B-v3 built for conversational Tamil & Tanglish—keeps English words in Latin script natively in-process via ONNX.",
    },
    VoiceLocalModelDescriptor {
        id: "tamil-asr-qwen3-q4",
        kind: "stt",
        engine: VoiceLocalEngine::CliQwen3Asr,
        quant: "Q4_K_M",
        label: "Tamil-ASR Qwen3 1.7B (Q4_K_M GGUF)",
        repo_id: "lemuralabs/tamil-asr-qwen3",
        hf_url: "https://huggingface.co/lemuralabs/tamil-asr-qwen3",
        files: TAMIL_ASR_QWEN3_Q4_FILES,
        size_label: "~1.39 GB",
        ram_label: "~1.7 GB RAM",
        languages: "Tamil · Tanglish · English",
        default_voice: "",
        voices: &[],
        supports_streaming: false,
        recommended_badge: "Q4_K_M · 7.95% FLEURS-ta CER",
        notes: "Apache-2.0 Qwen3-ASR 1.7B Tamil/Tanglish LLM-ASR beating Whisper-v3 & IndicConformer, running via native `llama-mtmd-cli` (GGML, zero Python).",
    },
    VoiceLocalModelDescriptor {
        id: "koyal-ta-120m-int8",
        kind: "stt",
        engine: VoiceLocalEngine::OnnxNemoTdt,
        quant: "INT8",
        label: "Koyal Tamil 120M (INT8 ONNX · Compact)",
        repo_id: "adalat-ai/koyal-ta-120m-1.0-onnx",
        hf_url: "https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx",
        files: KOYAL_TA_120M_INT8_FILES,
        size_label: "~192 MB",
        ram_label: "~280 MB RAM",
        languages: "Tamil (Punctuated + Numerals)",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Compact 192 MB · Pure Tamil",
        notes: "120M FastConformer-TDT INT8 ONNX for clean punctuated Tamil dictation with rich numeral formatting at ultra-low RAM.",
    },
    VoiceLocalModelDescriptor {
        id: "moonshine-base-q4",
        kind: "stt",
        engine: VoiceLocalEngine::OnnxMoonshine,
        quant: "Q4",
        label: "Moonshine Base (Q4 ONNX · High-Acc EN)",
        repo_id: "onnx-community/moonshine-base-ONNX",
        hf_url: "https://huggingface.co/UsefulSensors/moonshine-base",
        files: MOONSHINE_BASE_Q4_FILES,
        size_label: "~97 MB",
        ram_label: "~210 MB RAM",
        languages: "English",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Best Fast English · Q4",
        notes: "61M variable-length raw PCM encoder Q4 ONNX — sharper English accuracy than Tiny with sub-250ms live dictation latency.",
    },
    VoiceLocalModelDescriptor {
        id: "moonshine-tiny-q4",
        kind: "stt",
        engine: VoiceLocalEngine::OnnxMoonshine,
        quant: "Q4",
        label: "Moonshine Tiny (Q4 ONNX)",
        repo_id: "onnx-community/moonshine-tiny-ONNX",
        hf_url: "https://huggingface.co/UsefulSensors/moonshine-tiny",
        files: MOONSHINE_TINY_Q4_FILES,
        size_label: "~56 MB",
        ram_label: "~130 MB RAM",
        languages: "English",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Recommended · Q4 · Fast Live STT",
        notes: "27M edge ASR with variable-length raw PCM encoder (no 30s pad) — ideal for ultra-snappy Wispr-style live dictation.",
    },
    VoiceLocalModelDescriptor {
        id: "whisper-tiny-en-q8",
        kind: "stt",
        engine: VoiceLocalEngine::CandleWhisper,
        quant: "Q8_0",
        label: "Whisper Tiny EN (Q8_0 GGUF)",
        repo_id: "lmz/candle-whisper",
        hf_url: "https://huggingface.co/lmz/candle-whisper",
        files: WHISPER_TINY_EN_Q8_FILES,
        size_label: "~42 MB",
        ram_label: "~140 MB RAM",
        languages: "English",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Tiny & Stable · Pure Rust",
        notes: "39M Q8_0 quantized English Whisper running natively in Candle with crisp accuracy and fast CPU inference.",
    },
    VoiceLocalModelDescriptor {
        id: "whisper-tiny-en-q4",
        kind: "stt",
        engine: VoiceLocalEngine::CandleWhisper,
        quant: "Q4_0",
        label: "Whisper Tiny EN (Q4_0 GGUF)",
        repo_id: "lmz/candle-whisper",
        hf_url: "https://huggingface.co/lmz/candle-whisper",
        files: WHISPER_TINY_EN_Q4_FILES,
        size_label: "~24 MB",
        ram_label: "~95 MB RAM",
        languages: "English",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Ultra-Tiny (24 MB)",
        notes: "Smallest pure-Rust Candle English STT checkpoint for ultra-low RAM and disk footprint.",
    },
    VoiceLocalModelDescriptor {
        id: "whisper-base-en",
        kind: "stt",
        engine: VoiceLocalEngine::CandleWhisper,
        quant: "F32",
        label: "Whisper Base EN (Safetensors)",
        repo_id: "openai/whisper-base.en",
        hf_url: "https://huggingface.co/openai/whisper-base.en",
        files: WHISPER_BASE_EN_FILES,
        size_label: "~145 MB",
        ram_label: "~310 MB RAM",
        languages: "English",
        default_voice: "",
        voices: &[],
        supports_streaming: true,
        recommended_badge: "Higher Accuracy EN",
        notes: "74M English Whisper for stronger accuracy on accented or technical speech, 100% pure Rust.",
    },
];

pub fn find_voice_local_model(id: &str) -> Option<&'static VoiceLocalModelDescriptor> {
    VOICE_LOCAL_MODEL_CATALOG.iter().find(|m| m.id == id)
}

// ── Shared Tool Classification & Proxy-Unwrapping Helpers ────────────────────

/// Single authoritative classifier for built-in scoped tools that mutate state on specific
/// actions (shared across Plan Mode, subagent role guards, `ExecutionGuard`, and checkpointing).
pub fn is_scoped_tool_call_mutating(tool_name: &str, arguments: &serde_json::Value) -> bool {
    let canonical = crate::resolve_tool_name_alias(tool_name);
    match canonical {
        TOOL_GIT => crate::is_git_tool_args_mutating(arguments),
        TOOL_LSP => crate::is_lsp_tool_args_mutating(arguments),
        TOOL_ZBROWSER => crate::is_zbrowser_args_mutating(arguments),
        TOOL_DESKTOP_GUI => crate::is_desktop_gui_args_mutating(arguments),
        TOOL_ZCRAFT => crate::is_zcraft_args_mutating(arguments),
        TOOL_ZSTUDIO => crate::is_zstudio_args_mutating(arguments),
        TOOL_ZDATA => crate::is_zdata_args_mutating(arguments),
        TOOL_SKILL_MANAGE => crate::is_skill_manage_args_mutating(arguments),
        TOOL_SKILL_COMPILE => crate::is_skill_compile_args_mutating(arguments),
        TOOL_SKILL_EVAL => crate::is_skill_eval_args_mutating(arguments),
        TOOL_ARCH_MAP => crate::is_arch_map_args_mutating(arguments),
        TOOL_KNOWLEDGE_GRAPH => crate::is_knowledge_graph_args_mutating(arguments),
        TOOL_GOAL_LOOP => crate::is_goal_loop_args_mutating(arguments),
        TOOL_WORKFLOW => crate::is_workflow_tool_args_mutating(arguments),
        TOOL_HOST_ENV => crate::is_host_env_args_mutating(arguments),
        TOOL_TOKEN_ECONOMY => crate::is_economy_args_mutating(arguments),
        TOOL_PROJECT_BRAIN => crate::is_brain_tool_args_mutating(arguments),
        TOOL_KNOWLEDGE_CATALOG => crate::is_okf_tool_args_mutating(arguments),
        TOOL_RESEARCH_VAULT => crate::is_research_vault_args_mutating(arguments),
        TOOL_ZPOWERS => crate::is_zpowers_args_mutating(arguments),
        TOOL_CODE_REFACTOR => crate::is_code_refactor_args_mutating(arguments),
        TOOL_MEMORY => {
            let action = arguments
                .get("action")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let dry_run_safe = matches!(action, "compress_doc" | "consolidate")
                && arguments.get("dry_run").and_then(serde_json::Value::as_bool) == Some(true);
            !dry_run_safe && crate::is_memory_mutating_action(action)
        }
        TOOL_SCRIPT_BLOCK => arguments
            .get("action")
            .and_then(serde_json::Value::as_str)
            .and_then(crate::ScriptBlockAction::parse)
            .is_none_or(crate::ScriptBlockAction::is_mutating),
        TOOL_CRON => arguments
            .get("action")
            .and_then(serde_json::Value::as_str)
            .map(|a| !a.eq_ignore_ascii_case("list"))
            .unwrap_or(true),
        TOOL_DELEGATE_CODEX | TOOL_DELEGATE_GEMINI => {
            arguments
                .get("read_only")
                .and_then(serde_json::Value::as_bool)
                != Some(true)
        }
        TOOL_SPAWN_AGENT => {
            let role_id = arguments
                .get("role")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let custom_ro = role_id.eq_ignore_ascii_case(crate::SUBAGENT_ROLE_CUSTOM)
                && arguments
                    .get("read_only")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true);
            !(custom_ro || find_subagent_role(role_id).is_some_and(|r| r.read_only))
        }
        TOOL_AGENT_WORKTREE => {
            arguments
                .get("action")
                .and_then(serde_json::Value::as_str)
                .and_then(crate::WorktreeAction::parse)
                != Some(crate::WorktreeAction::Diff)
        }
        TOOL_AGENT_CONTROL => crate::is_agent_control_args_mutating(arguments),
        TOOL_AGENT_KILL => true,
        TOOL_CHAT_GREETING => arguments
            .get("action")
            .and_then(serde_json::Value::as_str)
            .map(|a| !a.eq_ignore_ascii_case("get"))
            .unwrap_or(true),
        TOOL_ZSEARCH_RECALL => arguments
            .get("action")
            .and_then(serde_json::Value::as_str)
            .map(|a| {
                matches!(
                    a.to_ascii_lowercase().as_str(),
                    "export_bundle" | "import_bundle" | "delete_source" | "clear"
                )
            })
            .unwrap_or(false),
        TOOL_ZCRAWL => {
            arguments.get("save_to_hub").and_then(serde_json::Value::as_bool) == Some(true)
                || arguments
                    .get("export_path")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
        }
        TOOL_JOB_TOOL => crate::is_job_tool_args_mutating(arguments),
        TOOL_DESKTOP_OPEN | TOOL_JOB_INPUT | TOOL_JOB_STOP | TOOL_TASK_MANAGE => true,
        _ => false,
    }
}

/// Single-source-of-truth declarative operational metadata resolver for any tool name
/// (including dynamic `mcp__*` proxies and aliases).
pub fn resolve_tool_metadata(tool_name: &str) -> crate::ToolMetadata {
    let canonical = crate::resolve_tool_name_alias(tool_name);
    let is_mcp = canonical.starts_with(crate::MCP_TOOL_PREFIX);
    let produces_untrusted_content = is_mcp
        || matches!(
            canonical,
            TOOL_WEB_FETCH
                | TOOL_ZSEARCH
                | TOOL_ZSEARCH_RECALL
                | TOOL_ZCRAWL
                | TOOL_ZBROWSER
                | TOOL_RESEARCH_VAULT
                | crate::TOOL_MCP_RESOURCE
        );
    let external_or_daemon = is_mcp
        || matches!(
            canonical,
            TOOL_WEB_FETCH
                | TOOL_ZSEARCH
                | TOOL_ZCRAWL
                | TOOL_ZBROWSER
                | TOOL_DESKTOP_GUI
                | TOOL_LSP
                | crate::TOOL_MCP_RESOURCE
                | TOOL_DELEGATE_CODEX
                | TOOL_DELEGATE_GEMINI
        );
    let long_running = matches!(
        canonical,
        TOOL_SHELL_EXEC
            | TOOL_SCRIPT_BLOCK
            | TOOL_ASK_USER
            | TOOL_AGENT_CONTROL
            | TOOL_AGENT_WAIT
            | TOOL_JOB_TOOL
            | crate::TOOL_JOB_WAIT
            | TOOL_GOAL_LOOP
            | TOOL_WORKFLOW
            | TOOL_ZBROWSER
            | TOOL_DESKTOP_GUI
            | TOOL_ZCRAWL
            | TOOL_DELEGATE_CODEX
            | TOOL_DELEGATE_GEMINI
    );
    let compaction_protected = crate::COMPACTION_PROTECTED_TOOLS.contains(&canonical);
    let microcompactable = !compaction_protected
        && (is_mcp || crate::MICROCOMPACTABLE_TOOLS.contains(&canonical));
    crate::ToolMetadata {
        produces_untrusted_content,
        external_or_daemon,
        long_running,
        microcompactable,
        compaction_protected,
    }
}

/// Authoritative check for whether a tool call is forbidden under a strict read-only session scope
/// (`custom_read_only: true` or read-only subagent roles). Prevents non-filesystem mutators
/// (`desktop_open`, `job_stop`, `chat_greeting`, `skill_eval(run)`, untrusted `mcp__*`) from
/// slipping through `ToolCategory::Other`.
pub fn is_tool_call_mutating_for_read_only(
    tool_name: &str,
    arguments: &serde_json::Value,
) -> bool {
    let canonical = crate::resolve_tool_name_alias(tool_name);
    if canonical.starts_with(crate::MCP_TOOL_PREFIX) {
        return true;
    }
    matches!(
        canonical,
        TOOL_WRITE_FILE | TOOL_HASH_EDIT | TOOL_APPLY_PATCH | TOOL_SHELL_EXEC
    ) || is_scoped_tool_call_mutating(canonical, arguments)
}

/// Unwraps `invoke_tool` proxy arguments into `(canonical_target_name, target_args)`,
/// canonicalizing tool aliases, rejecting recursive proxy nesting, accepting standard container
/// keys (`args`/`arguments`/`input`/`params`/`parameters`), and salvaging flat sibling parameters.
pub fn unwrap_invoke_proxy_args(
    args: &serde_json::Value,
) -> std::result::Result<(String, serde_json::Value), String> {
    let raw_target = args
        .get("tool")
        .or_else(|| args.get("name"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing `tool` name".to_string())?;
    let target = crate::resolve_tool_name_alias(raw_target);
    if target == TOOL_INVOKE_TOOL || target == TOOL_BATCH_TOOLS {
        return Err(format!(
            "Recursive `{target}` inside `{TOOL_INVOKE_TOOL}` is forbidden."
        ));
    }
    let mut target_args = crate::PROXY_ARG_CONTAINER_KEYS
        .iter()
        .find_map(|k| args.get(*k))
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if let (Some(outer_obj), Some(inner_obj)) = (args.as_object(), target_args.as_object_mut()) {
        for (k, v) in outer_obj {
            if !matches!(k.as_str(), "tool" | "name")
                && !crate::PROXY_ARG_CONTAINER_KEYS.contains(&k.as_str())
                && !inner_obj.contains_key(k)
            {
                inner_obj.insert(k.clone(), v.clone());
            }
        }
    }
    Ok((target.to_string(), target_args))
}

/// Zero-allocation borrowed peek of an `invoke_tool` proxy payload into `(canonical_target, inner_args)`.
/// Supports all `PROXY_ARG_CONTAINER_KEYS` and gracefully falls back to the outer object when
/// parameters were placed flat beside `tool` (so policy/mutation classifiers never see `Null`).
pub fn peek_invoke_proxy_target<'a>(
    args: &'a serde_json::Value,
) -> Option<(&'a str, &'a serde_json::Value)> {
    let raw_target = args
        .get("tool")
        .or_else(|| args.get("name"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let canonical = crate::resolve_tool_name_alias(raw_target);
    if canonical == TOOL_INVOKE_TOOL || canonical == TOOL_BATCH_TOOLS {
        return None;
    }
    let inner_args = crate::PROXY_ARG_CONTAINER_KEYS
        .iter()
        .find_map(|k| args.get(*k))
        .unwrap_or(args);
    Some((canonical, inner_args))
}

/// Extracts canonical `(tool_name, args)` targets from a `batch_tools` payload,
/// normalizing aliases, honoring all `PROXY_ARG_CONTAINER_KEYS` / flat siblings,
/// and unwrapping one level of inner `invoke_tool` proxies.
pub fn extract_batch_call_targets<'a>(
    args: &'a serde_json::Value,
) -> Vec<(&'a str, &'a serde_json::Value)> {
    let Some(calls) = args.get("calls").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(calls.len());
    for item in calls {
        let Some(raw) = item
            .get("tool")
            .or_else(|| item.get("name"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let canonical = crate::resolve_tool_name_alias(raw);
        if canonical == TOOL_BATCH_TOOLS {
            continue;
        }
        let inner_args = crate::PROXY_ARG_CONTAINER_KEYS
            .iter()
            .find_map(|k| item.get(*k))
            .unwrap_or(item);
        match canonical {
            TOOL_INVOKE_TOOL => {
                if let Some(unwrapped) = peek_invoke_proxy_target(inner_args) {
                    out.push(unwrapped);
                }
            }
            _ => out.push((canonical, inner_args)),
        }
    }
    out
}

/// Declarative mapping from specialized deferred tools to their domain policy guidance,
/// disclosed progressively via `tool_search` instead of bloating Turn-1 Tier-1 prompts.
#[derive(Debug, Clone, Copy)]
pub struct ToolDomainPolicyDescriptor {
    pub domain_id: &'static str,
    pub tools: &'static [&'static str],
    pub policy: &'static str,
}

pub const TOOL_DOMAIN_POLICY_REGISTRY: &[ToolDomainPolicyDescriptor] = &[
    ToolDomainPolicyDescriptor {
        domain_id: "browser",
        tools: &[TOOL_ZBROWSER],
        policy: crate::ZBROWSER_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "documents",
        tools: &[TOOL_ZCRAFT],
        policy: crate::ZCRAFT_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "studio",
        tools: &[TOOL_ZSTUDIO],
        policy: crate::ZSTUDIO_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "data",
        tools: &[TOOL_ZDATA],
        policy: crate::ZDATA_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "host_env",
        tools: &[TOOL_HOST_ENV, crate::TOOL_DESKTOP_OPEN, TOOL_DESKTOP_GUI],
        policy: crate::HOST_ENV_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "skill_lifecycle",
        tools: &[TOOL_SKILL_COMPILE, TOOL_SKILL_EVAL, TOOL_SKILL_MANAGE],
        policy: crate::SKILL_LIFECYCLE_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "arch_intelligence",
        tools: &[TOOL_ARCH_MAP],
        policy: crate::ARCH_INTELLIGENCE_ENVIRONMENT_POLICY,
    },
    ToolDomainPolicyDescriptor {
        domain_id: "knowledge_graph",
        tools: &[TOOL_KNOWLEDGE_GRAPH],
        policy: crate::KNOWLEDGE_GRAPH_ENVIRONMENT_POLICY,
    },
];

/// Looks up the progressive-disclosure domain policy associated with `tool_name` (if any).
pub fn lookup_tool_domain_policy(tool_name: &str) -> Option<&'static ToolDomainPolicyDescriptor> {
    let canonical = crate::resolve_tool_name_alias(tool_name);
    TOOL_DOMAIN_POLICY_REGISTRY
        .iter()
        .find(|desc| desc.tools.contains(&canonical))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_hex_rgb;

    #[test]
    fn parses_hex_rgb_without_regex() {
        assert_eq!(parse_hex_rgb("#ea5829"), Some((0xea, 0x58, 0x29)));
        assert_eq!(parse_hex_rgb("#0a0a0b"), Some((10, 10, 11)));
        assert_eq!(parse_hex_rgb("invalid"), None);
    }

    #[test]
    fn provider_registry_lookup_works() {
        assert_eq!(find_provider("openrouter").id, "openrouter");
        let mm = find_provider("minimax");
        assert_eq!(mm.id, "minimax");
        assert_eq!(mm.dialect, ProviderDialect::MiniMax);
        assert_eq!(mm.default_base_url, "https://api.minimax.io/v1");
        assert_eq!(mm.vault_secret_key, VAULT_KEY_MINIMAX);
        assert!(mm.metadata_keys.contains(&"minimax"));
        assert!(!find_provider("ollama").requires_api_key);
        let llama = find_provider(PROVIDER_ID_LLAMA_CPP);
        assert_eq!(llama.id, PROVIDER_ID_LLAMA_CPP);
        assert!(llama.is_local_free);
        assert!(!llama.requires_api_key);
        assert!(llama.supports_prompt_caching);
        assert!(!llama.supports_prompt_cache_key);
        assert!(llama.supports_structured_output_schema());
        assert_eq!(find_provider("unknown").id, "openrouter");

        // Verify newly added free-tier & OpenAI-compatible providers have unique IDs,
        // clean protocol guards (Mistral/Cohere omit stream_options), and shared Groq key.
        let mut ids = std::collections::HashSet::new();
        for p in PROVIDER_REGISTRY {
            assert!(ids.insert(p.id), "duplicate provider id: {}", p.id);
            assert!(!p.default_base_url.is_empty(), "empty base url for {}", p.id);
            assert!(!p.vault_secret_key.is_empty(), "empty vault key for {}", p.id);
        }
        let groq = find_provider("groq");
        assert_eq!(groq.vault_secret_key, VAULT_KEY_GROQ_VOICE);
        assert_eq!(groq.tier, ProviderTier::FreeTier);

        let mistral = find_provider("mistral");
        assert!(!mistral.supports_stream_options);
        assert!(!mistral.supports_reasoning_effort);

        let cohere = find_provider("cohere");
        assert!(!cohere.supports_stream_options);
        assert_eq!(cohere.tier, ProviderTier::FreeTier);

        let zen = find_provider("opencode_zen");
        assert_eq!(zen.default_base_url, "https://opencode.ai/zen/v1");
        assert_eq!(zen.tier, ProviderTier::FreeTier);
        assert!(zen.metadata_keys.contains(&"opencode"));
    }

    #[test]
    fn subagent_role_registry_enforces_tool_permissions() {
        let explorer = find_subagent_role("explorer").expect("explorer");
        assert!(explorer.read_only);
        assert!(!explorer.can_spawn_children);
        assert!(explorer.permits_tool("read_file"));
        assert!(explorer.permits_tool("code_search"));
        assert!(!explorer.permits_tool("write_file"));
        assert!(!explorer.permits_tool("shell_exec"));
        assert!(!explorer.permits_tool(TOOL_SPAWN_AGENT));

        let coder = find_subagent_role("coder").expect("coder");
        assert_eq!(coder.default_workspace, SubagentWorkspaceDefault::Worktree);
        assert!(coder.permits_tool("write_file"));
        assert!(coder.permits_tool("shell_exec"));
        assert!(!coder.permits_tool("cron_tool"));
        assert!(!coder.permits_tool(TOOL_SPAWN_AGENT));

        let architect = find_subagent_role("architect").expect("architect");
        assert!(architect.can_spawn_children);
        assert!(architect.permits_tool(TOOL_SPAWN_AGENT));
        assert!(!architect.permits_tool("write_file"));

        let verifier = find_subagent_role("verifier").expect("verifier");
        assert!(verifier.permits_tool("shell_exec"));
        assert!(!verifier.permits_tool("write_file"));
        assert!(!verifier.permits_tool("apply_patch"));

        let drafter = find_subagent_role(SUBAGENT_ROLE_DRAFTER).expect("drafter");
        assert_eq!(drafter.model_tier, SubagentModelTier::Fast);
        assert!(!drafter.read_only);
        assert!(!drafter.can_spawn_children);
        assert!(drafter.permits_tool(TOOL_READ_FILE));
        assert!(drafter.permits_tool(TOOL_WRITE_FILE));
        assert!(drafter.permits_tool(TOOL_HASH_EDIT));
        assert!(drafter.permits_tool(TOOL_APPLY_PATCH));
        assert!(!drafter.permits_tool(TOOL_SHELL_EXEC));
        assert!(!drafter.permits_tool(TOOL_GIT));
        assert!(!drafter.permits_tool(TOOL_WEB_FETCH));
        assert!(!drafter.permits_tool(TOOL_SPAWN_AGENT));

        for role in SUBAGENT_ROLE_REGISTRY {
            assert!(
                !role.permits_tool(TOOL_ASK_CLARIFICATION),
                "subagent role `{}` must never spawn user clarification cards",
                role.id
            );
            assert!(
                !role.permits_tool(TOOL_AGENT_WORKTREE),
                "subagent role `{}` must never mutate sibling worktrees",
                role.id
            );
        }
    }

    #[test]
    fn permission_mode_strictest_is_monotonic() {
        use crate::PermissionMode;
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Plan, PermissionMode::Strict),
            PermissionMode::Plan
        );
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Autonomous, PermissionMode::Plan),
            PermissionMode::Plan
        );
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Strict, PermissionMode::Balanced),
            PermissionMode::Strict
        );
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Balanced, PermissionMode::Strict),
            PermissionMode::Strict
        );
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Autonomous, PermissionMode::Balanced),
            PermissionMode::Balanced
        );
        assert_eq!(
            PermissionMode::strictest(PermissionMode::Autonomous, PermissionMode::Autonomous),
            PermissionMode::Autonomous
        );
    }

    #[test]
    fn concise_mode_registry_is_pure_english_and_roundtrips() {
        for desc in CONCISE_MODE_REGISTRY {
            assert_eq!(ConciseMode::parse(desc.id), Some(desc.mode));
            assert_eq!(desc.mode.as_str(), desc.id);
            assert!(
                desc.directive.is_ascii() && desc.description.is_ascii() && desc.label.is_ascii(),
                "concise mode `{}` must stay strictly ASCII English",
                desc.id
            );
        }
        assert!(render_concise_prompt_block(ConciseMode::Off, true, false, None).is_none());
        assert!(
            render_concise_prompt_block(ConciseMode::Full, true, false, Some("USER.md")).is_none(),
            "concise prose block must yield when user/repo defines an explicit custom style"
        );
        assert_eq!(
            detect_custom_prose_style(&[("USER.md", "# User Preferences\n\n## Output Style\nWrite long narrative essays.\n")]),
            Some("USER.md".to_string())
        );
        assert_eq!(
            detect_custom_prose_style(&[("USER.md", "# User Preferences\n- Keep responses crisp.\n")]),
            None
        );
        let ultra = render_concise_prompt_block(ConciseMode::Ultra, true, false, None).expect("ultra");
        assert!(ultra.contains("level=\"ultra\""));
        assert!(ultra.contains("Verbatim invariant"));
        assert!(ultra.contains("Auto-Clarity"));
        assert!(ultra.contains("script_block"));
        assert!(ultra.contains("compress_doc"));
        assert!(ultra.is_ascii());

        let plan_ro = render_concise_prompt_block(ConciseMode::Full, true, true, None).expect("plan_ro");
        assert!(plan_ro.contains("concise-review"));
        assert!(!plan_ro.contains("script_block"));
        assert!(!plan_ro.contains("compress_doc"));
        assert!(plan_ro.is_ascii());

        for tmpl in DEFAULT_SKILL_TEMPLATES {
            assert!(tmpl.filename.ends_with(".md") && tmpl.content.is_ascii());
        }
    }

    #[test]
    fn economy_prompt_block_respects_flags_and_read_only_mode() {
        assert!(render_economy_prompt_block(false, true, false).is_none());
        assert!(render_economy_prompt_block(true, false, false).is_none());

        let full = render_economy_prompt_block(true, true, false).expect("full");
        assert!(full.contains("<token_economy>"));
        assert!(full.contains(TOOL_TOKEN_ECONOMY));
        assert!(full.contains("add_micro_skill"));
        assert!(full.contains("token-economy-audit"));

        let ro = render_economy_prompt_block(true, true, true).expect("ro");
        assert!(ro.contains("Read-only inspection"));
        assert!(!ro.contains("add_micro_skill"));
        assert!(ro.contains("token-economy-audit"));

        let architect = find_subagent_role("architect").expect("architect");
        let critic = find_subagent_role("critic").expect("critic");
        assert!(architect.permits_tool(TOOL_TOKEN_ECONOMY));
        assert!(critic.permits_tool(TOOL_TOKEN_ECONOMY));
        assert!(architect.permits_tool(TOOL_CODE_MINIMALISM));
        assert!(critic.permits_tool(TOOL_CODE_MINIMALISM));
    }

    #[test]
    fn minimalism_registry_ladder_sorted_table_and_skills_are_valid() {
        assert_eq!(SIMPLICITY_LADDER_RUNGS.len(), 7);
        for pair in crate::MINIMALISM_IGNORED_DUP_SYMBOLS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "MINIMALISM_IGNORED_DUP_SYMBOLS must be strictly sorted: {} >= {}",
                pair[0],
                pair[1]
            );
        }
        for pair in crate::MINIMALISM_IGNORED_DORMANT_DEPS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "MINIMALISM_IGNORED_DORMANT_DEPS must be strictly sorted: {} >= {}",
                pair[0],
                pair[1]
            );
        }
        for desc in CODE_MINIMALISM_REGISTRY {
            assert_eq!(CodeMinimalismMode::parse(desc.id), Some(desc.mode));
            assert_eq!(desc.mode.as_str(), desc.id);
            assert!(desc.directive.is_ascii() && desc.description.is_ascii());
        }
        assert!(render_minimalism_prompt_block(CodeMinimalismMode::Off, true, false).is_none());
        let full = render_minimalism_prompt_block(CodeMinimalismMode::Full, true, false)
            .expect("full minimalism block");
        assert!(full.contains("level=\"full\""));
        assert!(full.contains("1. YAGNI"));
        assert!(full.contains("Safety invariant"));
        assert!(full.contains(TOOL_CODE_MINIMALISM));
        assert!(full.contains("minimal-review"));
        assert!(!full.contains("/ponytail"), "Zenko must remain zero /commands");

        for req_skill in [
            "minimal-review.md",
            "minimal-audit.md",
            "debt-harvest.md",
            "dox-tree.md",
            "project-brain.md",
        ] {
            assert!(
                DEFAULT_SKILL_TEMPLATES
                    .iter()
                    .any(|t| t.filename == req_skill),
                "missing built-in skill `{req_skill}`"
            );
        }
    }

    #[test]
    fn research_vault_freshness_bayesian_reputation_and_structural_scoring() {
        let now = chrono::Utc::now();
        let (f_now, s_now) =
            crate::compute_research_freshness(now, now, ResearchVolatility::FastMoving);
        assert!(f_now > 0.99);
        assert_eq!(s_now, crate::ResearchFreshnessState::Fresh);

        let (f_aging, s_aging) = crate::compute_research_freshness(
            now - chrono::Duration::hours(72),
            now,
            ResearchVolatility::FastMoving,
        );
        assert!((f_aging - 0.5).abs() < 0.02);
        assert_eq!(s_aging, crate::ResearchFreshnessState::Aging);

        let (f_stale, s_stale) = crate::compute_research_freshness(
            now - chrono::Duration::days(12),
            now,
            ResearchVolatility::FastMoving,
        );
        assert!(f_stale < crate::RESEARCH_VAULT_AGING_MIN_SCORE);
        assert_eq!(s_stale, crate::ResearchFreshnessState::Stale);

        // Bayesian learned domain reputation starts neutral, rises on citations/pins, drops on failures.
        let rep_prior = crate::compute_bayesian_domain_reputation(0, 0, 0, 0);
        let rep_good = crate::compute_bayesian_domain_reputation(12, 3, 0, 2);
        let rep_bad = crate::compute_bayesian_domain_reputation(0, 2, 5, 0);
        assert!(rep_good > rep_prior);
        assert!(rep_prior > rep_bad);

        // Structural content density scores structured docs higher than thin snippets without domain hardcoding.
        let rich_chunks = vec![
            crate::WebResearchChunkInput {
                heading_path: "Architecture".into(),
                chunk_index: 0,
                content: "## Architecture\n- Modular hybrid memory\n- Deterministic tool routing\n```rust\nfn run() {}\n```\n".repeat(18),
            },
            crate::WebResearchChunkInput {
                heading_path: "Benchmarks".into(),
                chunk_index: 1,
                content: "| Model | Score | Latency |\n|---|---:|---:|\n| Hermes | 92.4 | 140ms |\n".repeat(16),
            },
            crate::WebResearchChunkInput {
                heading_path: "API Reference".into(),
                chunk_index: 2,
                content: "1. Call recall first\n2. Refresh stale canonical URLs\n3. Persist curated deltas\n".repeat(14),
            },
        ];
        let thin_chunks = vec![crate::WebResearchChunkInput {
            heading_path: String::new(),
            chunk_index: 0,
            content: "short blurb".into(),
        }];
        let d_rich = crate::compute_structural_content_density(&rich_chunks);
        let d_thin = crate::compute_structural_content_density(&thin_chunks);
        assert!(d_rich > d_thin + 0.45, "d_rich={d_rich}, d_thin={d_thin}");

        // User-defined domain tier overrides work cleanly via suffix matching.
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert(
            "internal.company.dev".to_string(),
            crate::ResearchSourceTier::OfficialDocs,
        );
        assert_eq!(
            crate::resolve_domain_tier_override("api.internal.company.dev", &overrides),
            Some(crate::ResearchSourceTier::OfficialDocs)
        );
        assert_eq!(
            crate::resolve_domain_tier_override("other.org", &overrides),
            None
        );

        let v_unpinned = crate::compute_research_source_value(
            crate::ResearchSourceTier::General,
            rep_good,
            2,
            d_rich,
            3,
            0,
            2,
            false,
        );
        let v_pinned = crate::compute_research_source_value(
            crate::ResearchSourceTier::General,
            rep_good,
            2,
            d_rich,
            3,
            0,
            2,
            true,
        );
        let v_failing = crate::compute_research_source_value(
            crate::ResearchSourceTier::General,
            rep_bad,
            1,
            d_thin,
            0,
            4,
            1,
            false,
        );
        assert!(v_pinned >= v_unpinned);
        assert!(v_unpinned > v_failing);
        assert!(!crate::is_research_vault_args_mutating(&serde_json::json!({ "action": "recall" })));
        assert!(crate::is_research_vault_args_mutating(&serde_json::json!({ "action": "upsert" })));
    }

    #[test]
    fn cli_agent_registry_has_codex_and_gemini() {
        let mut ids = std::collections::BTreeSet::new();
        let mut tools = std::collections::BTreeSet::new();
        for d in CLI_AGENT_REGISTRY {
            assert!(ids.insert(d.id), "duplicate cli agent id `{}`", d.id);
            assert!(tools.insert(d.tool_name), "duplicate tool `{}`", d.tool_name);
            assert!(!d.binary.is_empty());
            assert!(!d.login_command.is_empty());
        }
        assert!(find_cli_agent(CLI_AGENT_ID_CODEX).is_some());
        assert!(find_cli_agent(CLI_AGENT_ID_GEMINI).is_some());
        assert!(find_cli_agent_by_tool(TOOL_DELEGATE_CODEX).is_some());
        assert!(find_cli_agent_by_tool(TOOL_DELEGATE_GEMINI).is_some());
        assert_eq!(discover_cli_agents().len(), CLI_AGENT_REGISTRY.len());
    }

    #[test]
    fn every_tts_provider_has_safe_playback_profile_and_local_concurrency_is_one() {
        for desc in VOICE_TTS_PROVIDER_REGISTRY {
            let profile = find_voice_tts_playback_profile(desc.id);
            assert_eq!(
                profile.provider_id, desc.id,
                "missing VOICE_TTS_PLAYBACK_PROFILES entry for `{}`",
                desc.id
            );
            assert!(profile.max_concurrency >= 1);
            assert!(profile.prefetch_ahead >= 1);
            assert!(profile.first_chunk_chars <= profile.chunk_chars);
            assert!(profile.max_cache_bytes >= 1024 * 1024);
        }
        assert_eq!(find_voice_tts_playback_profile("native_rust").max_concurrency, 1);
        assert!(find_voice_tts_playback_profile("native_rust").supports_pcm_stream);
        assert_eq!(find_voice_tts_playback_profile("local_server").max_concurrency, 1);
        assert!(
            (find_voice_tts_playback_profile("groq").chunk_chars as usize)
                <= crate::VOICE_GROQ_TTS_MAX_CHARS
        );

        for p in VOICE_STT_PROVIDER_REGISTRY {
            let live = find_voice_stt_live_profile(p.id);
            assert_eq!(live.provider_id, p.id);
            assert!(live.step_samples >= VOICE_LIVE_FRAME_SAMPLES);
            assert!(live.max_window_samples <= VOICE_LIVE_MAX_WINDOW_SAMPLES);
        }
        assert_eq!(
            find_voice_stt_live_profile("native_rust").transport,
            VoiceSttLiveTransport::NativePcmWindow
        );
        assert_eq!(
            find_voice_stt_live_profile("deepgram").transport,
            VoiceSttLiveTransport::DeepgramWs
        );
        assert_eq!(normalize_voice_input_mode("recorder"), VOICE_INPUT_MODE_RECORDER);
        assert_eq!(normalize_voice_input_mode("live_voice"), VOICE_INPUT_MODE_LIVE_VOICE);
        assert_eq!(normalize_voice_input_mode("live_flow"), VOICE_INPUT_MODE_LIVE_FLOW);
        assert_eq!(normalize_voice_input_mode(""), VOICE_INPUT_MODE_LIVE_FLOW);
    }

    #[test]
    fn scoped_mutation_and_proxy_unwrap_handle_zbrowser_aliases_and_dry_run() {
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZBROWSER,
            &serde_json::json!({ "action": "eval_js", "script": "1+1" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZBROWSER,
            &serde_json::json!({ "action": "extract" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "create_pdf", "output": "a.pdf" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "redline_docx", "path": "a.docx" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "edit_xlsx", "path": "model.xlsx" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "edit_pptx", "path": "deck.pptx" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "formula_check", "path": "model.xlsx" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "digest_archive", "path": "bundle.zip" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "dump", "path": "a.docx" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "to_markdown", "path": "book.epub" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "batch", "path": "a.docx", "ops": [] })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZCRAFT,
            &serde_json::json!({ "action": "preview", "path": "a.pdf" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZSTUDIO,
            &serde_json::json!({ "action": "list_templates" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZSTUDIO,
            &serde_json::json!({ "action": "create_diagram", "output": "arch.svg" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "profile", "path": "sales.csv" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "query_sql", "path": "sales.csv", "sql": "SELECT 1" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "query_sql", "path": "sales.csv", "sql": "SELECT 1", "output": "out.csv" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "redact_pii", "path": "users.csv" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "regress", "path": "sales.csv", "target": "y", "features": ["x"] })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "cluster", "path": "users.csv" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "cluster", "path": "users.csv", "output": "clustered.csv" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "visualize", "path": "sales.csv" })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZDATA,
            &serde_json::json!({ "action": "build_report", "path": "sales.csv", "format": "pdf" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_MEMORY,
            &serde_json::json!({ "action": "consolidate", "dry_run": true })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_MEMORY,
            &serde_json::json!({ "action": "consolidate" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_SPAWN_AGENT,
            &serde_json::json!({ "role": "custom", "read_only": true })
        ));
        assert!(is_scoped_tool_call_mutating(
            TOOL_ZPOWERS,
            &serde_json::json!({ "action": "promote" })
        ));
        assert!(!is_scoped_tool_call_mutating(
            TOOL_ZPOWERS,
            &serde_json::json!({ "action": "write_plan" })
        ));
        // Alias canonicalization & stray sibling salvage
        let (target, args) = unwrap_invoke_proxy_args(&serde_json::json!({
            "tool": "bash",
            "args": {},
            "command": "echo hi"
        }))
        .expect("unwrap alias");
        assert_eq!(target, TOOL_SHELL_EXEC);
        assert_eq!(args["command"], "echo hi");
        assert!(unwrap_invoke_proxy_args(&serde_json::json!({ "tool": TOOL_INVOKE_TOOL })).is_err());

        // Batch unwrapping canonicalizes aliases & unwraps nested invoke_tool
        let batch_payload = serde_json::json!({
            "calls": [
                { "tool": "write", "args": { "path": "a.rs" } },
                { "tool": TOOL_INVOKE_TOOL, "args": { "tool": "bash", "args": { "command": "ls" } } }
            ]
        });
        let targets = extract_batch_call_targets(&batch_payload);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].0, TOOL_WRITE_FILE);
        assert_eq!(targets[1].0, TOOL_SHELL_EXEC);
    }
}
