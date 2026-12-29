use crate::WebState;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive};
use axum::response::{IntoResponse, Response, Sse};
use chrono::Utc;
use croner::Cron;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use zeroize::Zeroizing;
use axum::body::Bytes;
use zenko_core::{
    AgentMessageOptions, ApprovalDecision, BROWSER_ENGINE_OPTIONS, BROWSER_LAUNCH_MODE_OPTIONS,
    BrowserThemeFromUi, CHAT_UI_STYLE_PRESETS, CHECKPOINT_LIST_DEFAULT_LIMIT,
    CODE_MINIMALISM_REGISTRY,
    CONCISE_MODE_REGISTRY,
    CodeMinimalismMode, ConciseMode, CronJob, CronKind, DEFAULT_PAIRING_TTL_MINS,
    DEFAULT_SSE_KEEPALIVE_SECS, DashboardAnalytics, EXECUTION_POLICY_OPTIONS, ExportFormat,
    ExportOptions, GOAL_LOOP_LIST_DEFAULT_LIMIT, GOAL_LOOP_RUNS_DEFAULT_LIMIT,
    GoalLoopCreateRequest, GoalLoopPatch, HUB_CATEGORIES, JOB_DEFAULT_LIST_LIMIT,
    JOB_DEFAULT_READ_BYTES, JOB_DEFAULT_WAIT_SECS, JOB_MAX_WAIT_SECS, JobSupervisor,
    LOG_CATEGORIES, LSP_SERVER_REGISTRY, LlmProvider, LogFilter, MEMORY_KINDS, MEMORY_SCOPE_GLOBAL,
    McpServerConfig, OrchestratorBridge, PROVIDER_REGISTRY, PeerRole, PermissionMode, RewindMode,
    RewindRequest, SESSION_CONTEXT_DEFAULT_WINDOW, SETTINGS_STUDIO_SCHEMA, GLOBAL_THEME_SCHEMA, STUDIO_SCHEMA,
    SUBAGENT_LIST_DEFAULT_LIMIT, SUBAGENT_ROLE_REGISTRY, SecretVault, SendMode,
    SessionSearchFilter, SessionTask, SessionTaskPatch, SessionTaskStatus, StorageSlice,
    SubagentSpawnRequest, SubagentWorkspaceMode, TASK_KINDS, THINKING_LEVEL_REGISTRY, TaskKind,
    UiCustomization, UiProfile, VAULT_KEY_BRAVE_SEARCH, VAULT_KEY_CARTESIA_VOICE,
    VAULT_KEY_DEEPGRAM_VOICE, VAULT_KEY_ELEVENLABS_VOICE, VAULT_KEY_GEMINI_VOICE,
    VAULT_KEY_GROQ_VOICE, VAULT_KEY_OPENAI, VAULT_KEY_OPENROUTER, VAULT_KEY_SARVAM_VOICE,
    VAULT_KEY_TAVILY_SEARCH, VAULT_KEY_TELEGRAM, VAULT_KEY_VOICE_CUSTOM, VAULT_KEY_WEBHOOK_SECRET,
    VAULT_KEY_WEBUI_ADMIN,
    WATCHER_MIN_POLL_INTERVAL_SECS, WEB_SEARCH_PROVIDER_REGISTRY, WEBHOOK_DEFAULT_COOLDOWN_SECS,
    WEBHOOK_DEFAULT_MAX_PER_HOUR, WEBHOOK_SIGNATURE_HEADER, WebhookRuleConfig,
    WorkspaceWatcherConfig, ZMODE_REGISTRY, ZMode, ZSEARCH_CATEGORY_REGISTRY,
    ZSEARCH_ENGINE_REGISTRY, find_provider, find_zmode, new_id, new_session_task_id,
};
use zenko_gateways::{
    has_webhook_rules_for_source, match_webhook_rule, render_webhook_prompt, verify_bot_token,
    verify_hmac_sha256,
};
use zenko_memory::{parse_since_window, project_scope_for_workspace, resolve_git_root};
use zenko_providers::UnifiedLlmProvider;
use zenko_runtime::TurnOptions;


mod agents;
mod attachments;
mod auth;
mod economy;
mod knowledge_graph;
mod local_runtimes;
mod mcp_lsp;
mod mcp_server;
mod memory_skills_automation;
mod oauth;
mod openai_webhooks;
mod research_vault;
mod sessions;
mod setup_gateways;
mod suggest;
mod tasks_checkpoints;
mod ui_models;
mod voice;
mod voice_live;
mod widgets;
mod zcraft;
mod zstudio;

pub use agents::*;
pub use attachments::*;
pub use auth::*;
pub use economy::*;
pub use knowledge_graph::*;
pub use local_runtimes::*;
pub use mcp_lsp::*;
pub use mcp_server::*;
pub use memory_skills_automation::*;
pub use oauth::*;
pub use openai_webhooks::*;
pub use research_vault::*;
pub use sessions::*;
pub use setup_gateways::*;
pub use suggest::*;
pub use tasks_checkpoints::*;
pub use ui_models::*;
pub use voice::*;
pub use voice_live::*;
pub use widgets::*;
pub use zcraft::*;
pub use zstudio::*;
