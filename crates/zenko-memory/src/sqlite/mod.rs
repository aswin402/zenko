use crate::algorithms::{
    build_fts5_query_plan, compute_simhash64, extract_searchable_event_text,
    find_missing_workspace_paths, hamming_distance, hybrid_memory_score,
    hybrid_memory_score_with_vector, relaxed_term_overlap, sanitize_memory_text_with_secrets,
    shingle_jaccard,
};
use crate::belief::{
    BeliefRevisionDecision, Opinion, SourceTrust, canonical_claim_key,
    evaluate_structured_claim_revision,
};
use crate::model2vec::{Model2VecModel, global_model2vec};
use crate::query_intelligence::SemanticQueryCache;
use crate::temporal_anchor::{CalendarDate, append_temporal_anchor_if_needed};
use crate::turboquant::{PreparedTurboQuery, TurboQuantCodec, TurboQuantSlab, TurboQuantVector};
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use zenko_core::{
    AgentMailMessage, ApprovalConsumeOutcome, ApprovalDecision, ApprovalRecord, ApprovalStatus,
    BackgroundJobRecord,
    BackgroundJobStatus, CONTEXT_URI_SCHEME, ChatProject, CheckpointBackend, CronJob, CronKind, DREAM_KV_FTS_BACKFILLED_KEY,
    DREAM_KV_LEASE_KEY, DailyActivityPoint, DashboardCounts, DreamRunRecord,
    EXPORT_MAX_BATCH_LIMIT, EventKind, EventRole, GOAL_LOOP_LIST_DEFAULT_LIMIT,
    GOAL_LOOP_RUNS_DEFAULT_LIMIT, GatewayPeer, GoalLoopRecord, GoalLoopRun, GoalLoopStatus,
    JOB_MAX_HISTORY, LOG_SQLITE_MAX_ROWS, LOG_SQLITE_PRUNE_INTERVAL, LogEntry, LogFilter,
    MEMORY_ARCHIVE_INACTIVE_DAYS, MEMORY_ARCHIVE_MAX_SALIENCE, MEMORY_DEDUP_JACCARD_THRESHOLD,
    MEMORY_DEDUP_SIMHASH_MAX_HAMMING, MEMORY_DEFAULT_BELIEF, MEMORY_DEFAULT_UNCERTAINTY,
    MEMORY_KIND_SUPPRESSION_TOMBSTONE, MEMORY_RELAXED_MIN_OVERLAP, MEMORY_REVERIFICATION_PENALTY,
    MEMORY_SCOPE_GLOBAL, MEMORY_STALE_SALIENCE_DEMOTION, MEMORY_VECTOR_LAZY_BACKFILL_BATCH,
    MEMORY_VECTOR_LEXICAL_MODEL_TAG, MEMORY_VECTOR_MAX_SCAN, MODEL2VEC_MAXSIM_RERANK_WEIGHT,
    MemoryEntry, MemoryHygieneReport, MemoryKind, MemoryUpsertResult, ModelUsageStat, PairingCode,
    PeerRole, PermissionMode, QueuedPrompt, Result, RiskLevel, SESSION_CONTEXT_MAX_WINDOW,
    SESSION_QUEUE_MAX_ITEMS, SESSION_SEARCH_DEFAULT_LIMIT, SESSION_SEARCH_MAX_LIMIT,
    SESSION_TASK_MAX_ITEMS, SESSION_VAR_MAX_ITEMS, SESSION_VAR_MAX_KEY_CHARS,
    SESSION_VAR_MAX_VALUE_BYTES, SESSION_VAR_PREVIEW_CHARS, SQLITE_JOURNAL_SIZE_LIMIT_BYTES,
    SQLITE_VACUUM_FREELIST_MIN_BYTES, STATEMEM_MAX_CASCADE_DEPTH, SUBAGENT_LIST_DEFAULT_LIMIT,
    SUBAGENT_MAILBOX_MAX_MESSAGES, ScoredMemoryHit, Session, SessionContextTurn,
    SessionContextWindow, SessionEvent, SessionRolloutSummary, SessionSearchFilter,
    SessionSearchHit, SessionStatus, SessionTask, SessionTaskStatus, SessionVarEntry,
    SubagentRecord, SubagentStatus, SubagentWorkspaceMode, TURBOQUANT_MIN_COSINE, TaskKind,
    ToolHealthRecord, ToolJargonAliasRecord, ToolTransitionRecord, ToolUsageStat, UiCustomization,
    UiProfile, UsageStats, WorkspaceCheckpoint, ZenkoError, compact_preview, new_id,
};

#[derive(Debug, Clone, Default)]
pub struct SqliteDashboardMetrics {
    pub counts: DashboardCounts,
    pub daily_activity: Vec<DailyActivityPoint>,
    pub top_tools: Vec<ToolUsageStat>,
    pub top_models: Vec<ModelUsageStat>,
    pub channels: BTreeMap<String, u64>,
    pub streak_days: u32,
    pub active_days: u32,
    pub total_tokens: u64,
    pub total_cache_read_tokens: u64,
}

#[derive(Clone)]
pub struct SqliteStore {
    path: PathBuf,
    conn: Arc<Mutex<Connection>>,
    log_inserts: Arc<AtomicU64>,
    non_graph_db_changes: Arc<AtomicU64>,
    memory_revision: Arc<AtomicU64>,
    graph_epoch: Arc<AtomicU64>,
    query_cache: Arc<Mutex<SemanticQueryCache>>,
    vector_slab: Arc<Mutex<Option<TurboQuantSlab>>>,
}

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        if let Some(parent) = path_buf.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path_buf)
            .map_err(|e| ZenkoError::Storage(format!("failed to open sqlite: {e}")))?;

        conn.execute_batch(&format!(
            "PRAGMA journal_mode = WAL;\n\
             PRAGMA synchronous = NORMAL;\n\
             PRAGMA foreign_keys = ON;\n\
             PRAGMA busy_timeout = 5000;\n\
             PRAGMA cache_size = -2000;\n\
             PRAGMA mmap_size = 0;\n\
             PRAGMA temp_store = MEMORY;\n\
             PRAGMA journal_size_limit = {SQLITE_JOURNAL_SIZE_LIMIT_BYTES};"
        ))
        .map_err(|e| ZenkoError::Storage(format!("failed to apply pragmas: {e}")))?;

        let store = Self {
            path: path_buf,
            conn: Arc::new(Mutex::new(conn)),
            log_inserts: Arc::new(AtomicU64::new(0)),
            non_graph_db_changes: Arc::new(AtomicU64::new(0)),
            memory_revision: Arc::new(AtomicU64::new(1)),
            graph_epoch: Arc::new(AtomicU64::new(1)),
            query_cache: Arc::new(Mutex::new(SemanticQueryCache::new())),
            vector_slab: Arc::new(Mutex::new(None)),
        };
        store.migrate()?;
        store.ensure_default_ui_profile()?;
        Ok(store)
    }

    pub fn memory_revision(&self) -> u64 {
        self.memory_revision.load(Ordering::Acquire)
    }

    pub fn bump_memory_revision(&self) -> u64 {
        let next = self.memory_revision.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.graph_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut qc) = self.query_cache.lock() {
            qc.clear();
        }
        if let Ok(mut slab) = self.vector_slab.lock() {
            *slab = None;
        }
        next
    }

    /// Advances `memory_revision` and updates the cached `TurboQuantSlab` incrementally in-place
    /// (avoiding full 16K-row SQLite vector scans on every single memory write).
    pub fn bump_memory_revision_incremental_upsert(
        &self,
        id: &str,
        scope: &str,
        model_tag: &str,
        vec: &TurboQuantVector,
    ) -> u64 {
        let next = self.memory_revision.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.graph_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut qc) = self.query_cache.lock() {
            qc.clear();
        }
        if let Ok(mut guard) = self.vector_slab.lock()
            && let Some(slab) = guard.as_mut()
        {
            let ok = slab.model_tag == model_tag
                && slab.tombstone_count() < 256
                && slab.upsert_incremental(next, id.to_string(), scope.to_string(), vec);
            if !ok {
                *guard = None;
            }
        }
        next
    }

    /// Advances `memory_revision` and tombstones `id` in the cached `TurboQuantSlab` in O(1).
    pub fn bump_memory_revision_incremental_delete(&self, id: &str) -> u64 {
        let next = self.memory_revision.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.graph_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut qc) = self.query_cache.lock() {
            qc.clear();
        }
        if let Ok(mut guard) = self.vector_slab.lock()
            && let Some(slab) = guard.as_mut()
        {
            slab.tombstone(next, id);
            if slab.tombstone_count() >= 256 {
                *guard = None;
            }
        }
        next
    }

    /// Bumps the monotonic Knowledge Graph invalidation epoch (called on disk-backed skill/workflow/
    /// brain mutations or explicit relation updates).
    pub fn bump_graph_epoch(&self) -> u64 {
        self.graph_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Computes a deterministic O(1) write-epoch token combining in-process mutations, SQLite
    /// `total_changes()`, and cross-process WAL `PRAGMA data_version` so cached Knowledge Graphs
    /// invalidate automatically on every DB mutation without manual tracking bugs.
    pub fn graph_write_epoch(&self) -> u64 {
        let ep = self.graph_epoch.load(Ordering::Acquire);
        let mem = self.memory_revision.load(Ordering::Acquire);
        let (graph_changes, data_ver) = self
            .with_conn(|conn| {
                let tc = conn.total_changes();
                let non_graph = self.non_graph_db_changes.load(Ordering::Acquire);
                let dv: i64 = conn
                    .query_row("PRAGMA data_version", [], |r| r.get(0))
                    .unwrap_or(1);
                Ok((tc.saturating_sub(non_graph), dv.max(0) as u64))
            })
            .unwrap_or((0, 1));
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for v in [ep, mem, graph_changes, data_ver] {
            h ^= v;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Lightweight `<0.1ms` SQLite fingerprint scoped strictly to skill health tables
    /// (`skill_telemetry`, `skill_patch_proposals`, `skill_opt_rejected_edits`, `skill_lift_baselines`)
    /// so unrelated `memory_entries` or `logs` writes never invalidate `skill_health_cache`.
    pub fn skill_health_db_fingerprint(&self) -> u64 {
        self.with_conn(|conn| {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut mix = |v: u64| {
                h ^= v;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            };
            let queries = [
                "SELECT COUNT(*), COALESCE(SUM(activations + matches + successes + failures), 0) FROM skill_telemetry",
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status='pending' THEN 1 ELSE 0 END), 0) FROM skill_patch_proposals",
                "SELECT COUNT(*), 0 FROM skill_opt_rejected_edits",
                "SELECT COUNT(*), COALESCE(SUM(runs), 0) FROM skill_lift_baselines",
            ];
            for sql in queries {
                let (c1, c2): (i64, i64) = conn
                    .query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))
                    .unwrap_or((0, 0));
                mix(c1.max(0) as u64);
                mix(c2.max(0) as u64);
            }
            Ok(h)
        })
        .unwrap_or(0)
    }

    pub fn clear_memory_caches(&self) {
        if let Ok(mut qc) = self.query_cache.lock() {
            qc.clear();
        }
        if let Ok(mut slab) = self.vector_slab.lock() {
            *slab = None;
        }
    }

    pub(crate) fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| ZenkoError::Storage("sqlite mutex poisoned".into()))?;
        f(&guard).map_err(|e| ZenkoError::Storage(e.to_string()))
    }

    /// Executes a non-graph SQLite write (such as structured HTTP/tool logs or read-through L0/L1
    /// tier cache writes) while recording its `total_changes()` delta so `graph_write_epoch()` is
    /// not falsely invalidated by unrelated log/cache writes.
    pub(crate) fn with_non_graph_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| ZenkoError::Storage("sqlite mutex poisoned".into()))?;
        let before = guard.total_changes();
        let res = f(&guard).map_err(|e| ZenkoError::Storage(e.to_string()));
        let after = guard.total_changes();
        let delta = after.saturating_sub(before);
        if delta > 0 {
            self.non_graph_db_changes.fetch_add(delta, Ordering::AcqRel);
        }
        res
    }

    pub fn db_size_bytes(&self) -> u64 {
        std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }

    pub fn db_path(&self) -> &Path {
        &self.path
    }

    /// Truncates the WAL file back to disk and asks SQLite to release idle page-cache memory.
    pub fn compact_wal(&self) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA optimize; PRAGMA shrink_memory;",
            )
        })
    }

    /// Reclaims deleted SQLite pages via `VACUUM` only when the freelist exceeds
    /// `SQLITE_VACUUM_FREELIST_MIN_BYTES`, followed by WAL truncation & page-cache shrink.
    pub fn vacuum_if_bloated(&self) -> Result<bool> {
        let reclaimable_bytes: u64 = self.with_conn(|conn| {
            let page_size: i64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0))?;
            let freelist: i64 = conn.query_row("PRAGMA freelist_count", [], |r| r.get(0))?;
            Ok((page_size.max(0) as u64).saturating_mul(freelist.max(0) as u64))
        })?;
        if reclaimable_bytes < SQLITE_VACUUM_FREELIST_MIN_BYTES {
            let _ = self.compact_wal();
            return Ok(false);
        }
        self.with_conn(|conn| {
            conn.execute_batch(
                "VACUUM; PRAGMA wal_checkpoint(TRUNCATE); PRAGMA optimize; PRAGMA shrink_memory;",
            )
        })?;
        Ok(true)
    }

    /// Total disk footprint of SQLite DB + WAL + SHM files.
    pub fn db_total_size_bytes(&self) -> (u64, u64) {
        let base = self.path.to_string_lossy();
        let candidates = [
            self.path.clone(),
            PathBuf::from(format!("{base}-wal")),
            PathBuf::from(format!("{base}-shm")),
        ];
        let mut bytes = 0u64;
        let mut files = 0u64;
        for p in candidates {
            if let Ok(meta) = std::fs::metadata(&p) {
                bytes = bytes.saturating_add(meta.len());
                files += 1;
            }
        }
        (bytes, files)
    }

    fn migrate(&self) -> Result<()> {
        self.with_conn(|conn| {
            let current_ver: i32 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap_or(0);
            if current_ver == zenko_core::SQLITE_SCHEMA_VERSION {
                return Ok(());
            }

            conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS sessions (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    channel TEXT NOT NULL,
                    external_chat_id TEXT,
                    external_thread_id TEXT,
                    model_override TEXT,
                    permission_mode TEXT NOT NULL DEFAULT 'autonomous',
                    status TEXT NOT NULL DEFAULT 'idle',
                    head_event_id TEXT,
                    frozen_system_hash TEXT,
                    total_tokens INTEGER NOT NULL DEFAULT 0,
                    total_cost_usd REAL NOT NULL DEFAULT 0.0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_sessions_updated ON sessions(updated_at DESC);
                CREATE INDEX IF NOT EXISTS idx_sessions_channel_ext
                    ON sessions(channel, external_chat_id, external_thread_id);

                CREATE TABLE IF NOT EXISTS session_events (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    parent_id TEXT,
                    branch_index INTEGER NOT NULL DEFAULT 0,
                    role TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    content_json TEXT NOT NULL,
                    tokens_in INTEGER NOT NULL DEFAULT 0,
                    tokens_out INTEGER NOT NULL DEFAULT 0,
                    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0.0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_events_session_created
                    ON session_events(session_id, created_at ASC);
                CREATE INDEX IF NOT EXISTS idx_events_parent
                    ON session_events(session_id, parent_id);

                CREATE TABLE IF NOT EXISTS approvals (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    call_id TEXT NOT NULL,
                    tool_name TEXT NOT NULL,
                    args_preview TEXT NOT NULL,
                    risk TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'pending',
                    resolved_by TEXT,
                    created_at TEXT NOT NULL,
                    resolved_at TEXT,
                    args_hash TEXT NOT NULL DEFAULT ''
                );
                CREATE INDEX IF NOT EXISTS idx_approvals_status ON approvals(status, created_at DESC);

                CREATE TABLE IF NOT EXISTS tool_health_state (
                    tool_name TEXT PRIMARY KEY,
                    alpha REAL NOT NULL,
                    beta REAL NOT NULL,
                    consecutive_failures INTEGER NOT NULL DEFAULT 0,
                    total_calls INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS tool_jargon_aliases (
                    stem TEXT NOT NULL,
                    tool_name TEXT NOT NULL,
                    pos INTEGER NOT NULL DEFAULT 0,
                    neg INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (stem, tool_name)
                );

                CREATE TABLE IF NOT EXISTS tool_transitions (
                    from_tool TEXT NOT NULL,
                    to_tool TEXT NOT NULL,
                    count INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (from_tool, to_tool)
                );

                CREATE TABLE IF NOT EXISTS gateway_peers (
                    channel TEXT NOT NULL,
                    peer_id TEXT NOT NULL,
                    username TEXT,
                    display_name TEXT,
                    role TEXT NOT NULL DEFAULT 'owner',
                    paired_at TEXT NOT NULL,
                    PRIMARY KEY (channel, peer_id)
                );

                CREATE TABLE IF NOT EXISTS pairing_codes (
                    code TEXT PRIMARY KEY,
                    channel TEXT NOT NULL,
                    role TEXT NOT NULL DEFAULT 'owner',
                    expires_at TEXT NOT NULL,
                    used_at TEXT
                );

                CREATE TABLE IF NOT EXISTS memory_entries (
                    id TEXT PRIMARY KEY,
                    scope TEXT NOT NULL DEFAULT 'global',
                    kind TEXT NOT NULL DEFAULT 'fact',
                    title TEXT NOT NULL,
                    content TEXT NOT NULL,
                    salience REAL NOT NULL DEFAULT 1.0,
                    created_at TEXT NOT NULL
                );

                CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
                    entry_id UNINDEXED,
                    title,
                    content
                );

                CREATE TABLE IF NOT EXISTS memory_vectors (
                    entry_id TEXT PRIMARY KEY REFERENCES memory_entries(id) ON DELETE CASCADE,
                    dim INTEGER NOT NULL,
                    bits INTEGER NOT NULL,
                    vec_blob BLOB NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS cron_jobs (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    cron_expr TEXT NOT NULL,
                    kind TEXT NOT NULL DEFAULT 'cron',
                    prompt TEXT NOT NULL,
                    script_path TEXT,
                    target_channel TEXT NOT NULL DEFAULT 'webui',
                    target_chat_id TEXT,
                    target_thread_id TEXT,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    next_run_at TEXT,
                    last_run_at TEXT,
                    last_status TEXT
                );

                CREATE TABLE IF NOT EXISTS ui_profiles (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    is_active INTEGER NOT NULL DEFAULT 0,
                    config_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS usage_ledger (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    provider TEXT NOT NULL,
                    model TEXT NOT NULL,
                    prompt_tokens INTEGER NOT NULL DEFAULT 0,
                    completion_tokens INTEGER NOT NULL DEFAULT 0,
                    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0.0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_usage_created ON usage_ledger(created_at DESC);

                CREATE TABLE IF NOT EXISTS kv_state (
                    k TEXT PRIMARY KEY,
                    v TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS logs (
                    id TEXT PRIMARY KEY,
                    ts TEXT NOT NULL,
                    level TEXT NOT NULL,
                    category TEXT NOT NULL,
                    target TEXT NOT NULL,
                    session_id TEXT,
                    turn_id TEXT,
                    call_id TEXT,
                    message TEXT NOT NULL,
                    payload_json TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_logs_ts ON logs(ts DESC);
                CREATE INDEX IF NOT EXISTS idx_logs_category_ts ON logs(category, ts DESC);
                CREATE INDEX IF NOT EXISTS idx_logs_session_ts ON logs(session_id, ts DESC);
                CREATE INDEX IF NOT EXISTS idx_logs_level_ts ON logs(level, ts DESC);

                CREATE TABLE IF NOT EXISTS background_jobs (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    kind TEXT NOT NULL DEFAULT 'shell',
                    label TEXT,
                    command TEXT NOT NULL,
                    workspace_dir TEXT NOT NULL,
                    pid INTEGER,
                    status TEXT NOT NULL,
                    exit_code INTEGER,
                    log_path TEXT NOT NULL,
                    bytes_written INTEGER NOT NULL DEFAULT 0,
                    started_at TEXT NOT NULL,
                    finished_at TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_jobs_session_started
                    ON background_jobs(session_id, started_at DESC);
                CREATE INDEX IF NOT EXISTS idx_jobs_status_started
                    ON background_jobs(status, started_at DESC);

                CREATE TABLE IF NOT EXISTS session_queue (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    text TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'queued',
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_session_queue_lookup
                    ON session_queue(session_id, status, created_at ASC);

                CREATE VIRTUAL TABLE IF NOT EXISTS session_events_fts USING fts5(
                    event_id UNINDEXED,
                    session_id UNINDEXED,
                    role UNINDEXED,
                    body
                );

                CREATE TABLE IF NOT EXISTS dream_runs (
                    id TEXT PRIMARY KEY,
                    trigger TEXT NOT NULL,
                    status TEXT NOT NULL,
                    model TEXT,
                    sessions_scanned INTEGER NOT NULL DEFAULT 0,
                    memories_added INTEGER NOT NULL DEFAULT 0,
                    memories_merged INTEGER NOT NULL DEFAULT 0,
                    memories_archived INTEGER NOT NULL DEFAULT 0,
                    docs_patched INTEGER NOT NULL DEFAULT 0,
                    diff_preview TEXT,
                    detail TEXT,
                    started_at TEXT NOT NULL,
                    finished_at TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_dream_runs_started
                    ON dream_runs(started_at DESC);

                CREATE TABLE IF NOT EXISTS session_rollout_summaries (
                    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
                    scope TEXT NOT NULL,
                    digest TEXT NOT NULL,
                    session_updated_at TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS subagents (
                    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
                    parent_session_id TEXT NOT NULL,
                    role TEXT NOT NULL,
                    depth INTEGER NOT NULL DEFAULT 1,
                    goal TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'running',
                    workspace_mode TEXT NOT NULL DEFAULT 'inherit',
                    workspace_dir TEXT NOT NULL,
                    worktree_branch TEXT,
                    worktree_base_commit TEXT,
                    worktree_dirty_baseline INTEGER NOT NULL DEFAULT 0,
                    model TEXT,
                    summary TEXT,
                    output_schema_json TEXT,
                    structured_output_json TEXT,
                    diff_stat TEXT,
                    changed_files_json TEXT,
                    tokens_used INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0.0,
                    resume_count INTEGER NOT NULL DEFAULT 0,
                    started_at TEXT NOT NULL,
                    finished_at TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_subagents_parent
                    ON subagents(parent_session_id, started_at DESC);
                CREATE INDEX IF NOT EXISTS idx_subagents_status
                    ON subagents(status, started_at DESC);

                CREATE TABLE IF NOT EXISTS agent_messages (
                    id TEXT PRIMARY KEY,
                    from_session_id TEXT NOT NULL,
                    to_session_id TEXT NOT NULL,
                    body TEXT NOT NULL,
                    read_at TEXT,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_agent_messages_to
                    ON agent_messages(to_session_id, read_at, created_at ASC);

                CREATE TABLE IF NOT EXISTS session_tasks (
                    id TEXT NOT NULL,
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    branch_event_id TEXT,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    active_label TEXT,
                    status TEXT NOT NULL DEFAULT 'pending',
                    depends_on_json TEXT NOT NULL DEFAULT '[]',
                    owner_agent TEXT,
                    verification_cmd TEXT,
                    verification_evidence TEXT,
                    notes TEXT,
                    priority INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (session_id, id)
                );
                CREATE INDEX IF NOT EXISTS idx_session_tasks_lookup
                    ON session_tasks(session_id, status, priority DESC, created_at ASC);

                CREATE TABLE IF NOT EXISTS session_vars (
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    var_key TEXT NOT NULL,
                    summary TEXT NOT NULL DEFAULT '',
                    value TEXT NOT NULL,
                    byte_len INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (session_id, var_key)
                );

                CREATE TABLE IF NOT EXISTS workspace_checkpoints (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                    turn_id TEXT NOT NULL,
                    event_id TEXT,
                    workspace_dir TEXT NOT NULL,
                    backend TEXT NOT NULL DEFAULT 'shadow_git',
                    pre_ref TEXT NOT NULL,
                    post_ref TEXT,
                    trigger_tool TEXT NOT NULL,
                    label TEXT NOT NULL,
                    changed_files_json TEXT NOT NULL DEFAULT '[]',
                    is_safety_backup INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_workspace_checkpoints_session
                    ON workspace_checkpoints(session_id, created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_workspace_checkpoints_workspace
                    ON workspace_checkpoints(workspace_dir, created_at DESC);

                CREATE TABLE IF NOT EXISTS goal_loops (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    workspace_dir TEXT NOT NULL,
                    goal_text TEXT NOT NULL,
                    verify_cmd_json TEXT NOT NULL,
                    interval_secs INTEGER NOT NULL DEFAULT 0,
                    max_iterations INTEGER NOT NULL DEFAULT 10,
                    max_budget_usd REAL NOT NULL DEFAULT 2.0,
                    max_consecutive_stalls INTEGER NOT NULL DEFAULT 3,
                    checkpoint_each_iter INTEGER NOT NULL DEFAULT 1,
                    auto_rewind_on_stall INTEGER NOT NULL DEFAULT 0,
                    model TEXT,
                    notify_channel TEXT NOT NULL DEFAULT 'webui',
                    status TEXT NOT NULL DEFAULT 'active',
                    iterations_done INTEGER NOT NULL DEFAULT 0,
                    consecutive_stalls INTEGER NOT NULL DEFAULT 0,
                    cost_spent_usd REAL NOT NULL DEFAULT 0.0,
                    last_verify_exit INTEGER,
                    last_verify_hash TEXT,
                    last_verify_output TEXT,
                    next_run_at TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_goal_loops_status_next
                    ON goal_loops(status, next_run_at ASC);

                CREATE TABLE IF NOT EXISTS goal_loop_runs (
                    id TEXT PRIMARY KEY,
                    goal_id TEXT NOT NULL REFERENCES goal_loops(id) ON DELETE CASCADE,
                    iteration INTEGER NOT NULL,
                    checkpoint_id TEXT,
                    verify_exit_code INTEGER NOT NULL,
                    verify_output_excerpt TEXT NOT NULL DEFAULT '',
                    verify_hash TEXT NOT NULL DEFAULT '',
                    tokens_used INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0.0,
                    duration_ms INTEGER NOT NULL DEFAULT 0,
                    outcome TEXT NOT NULL,
                    reward REAL NOT NULL DEFAULT 0.0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_goal_loop_runs_goal
                    ON goal_loop_runs(goal_id, iteration DESC);

                CREATE TABLE IF NOT EXISTS repo_micro_skills (
                    id TEXT PRIMARY KEY,
                    repo_scope TEXT NOT NULL,
                    signature TEXT NOT NULL,
                    fact TEXT NOT NULL,
                    failed_cmd TEXT NOT NULL DEFAULT '',
                    fixed_cmd TEXT NOT NULL DEFAULT '',
                    corroborations INTEGER NOT NULL DEFAULT 1,
                    session_ids_json TEXT NOT NULL DEFAULT '[]',
                    need_hits INTEGER NOT NULL DEFAULT 0,
                    exposures INTEGER NOT NULL DEFAULT 0,
                    contradictions INTEGER NOT NULL DEFAULT 0,
                    status TEXT NOT NULL DEFAULT 'candidate',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    UNIQUE(repo_scope, signature)
                );
                CREATE INDEX IF NOT EXISTS idx_micro_skills_scope_status
                    ON repo_micro_skills(repo_scope, status, corroborations DESC);

                CREATE TABLE IF NOT EXISTS skill_telemetry (
                    slug TEXT PRIMARY KEY,
                    recommended_count INTEGER NOT NULL DEFAULT 0,
                    loaded_count INTEGER NOT NULL DEFAULT 0,
                    turns_succeeded INTEGER NOT NULL DEFAULT 0,
                    turns_with_retries INTEGER NOT NULL DEFAULT 0,
                    total_tool_errors INTEGER NOT NULL DEFAULT 0,
                    baseline_friction_rate REAL,
                    post_patch_loads INTEGER NOT NULL DEFAULT 0,
                    post_patch_retries INTEGER NOT NULL DEFAULT 0,
                    patched_at TEXT,
                    last_recommended_at TEXT,
                    last_loaded_at TEXT,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS skill_patch_proposals (
                    id TEXT PRIMARY KEY,
                    slug TEXT NOT NULL,
                    reason TEXT NOT NULL DEFAULT '',
                    old_text TEXT NOT NULL,
                    new_text TEXT NOT NULL,
                    diff_preview TEXT NOT NULL DEFAULT '',
                    author TEXT NOT NULL DEFAULT 'dream',
                    status TEXT NOT NULL DEFAULT 'pending',
                    source_session_ids_json TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_skill_patch_proposals_status
                    ON skill_patch_proposals(status, updated_at DESC);

                CREATE TABLE IF NOT EXISTS context_relations (
                    id TEXT PRIMARY KEY,
                    from_uri TEXT NOT NULL,
                    to_uri TEXT NOT NULL,
                    relation_kind TEXT NOT NULL,
                    reason TEXT NOT NULL DEFAULT '',
                    weight REAL NOT NULL DEFAULT 1.0,
                    created_at TEXT NOT NULL,
                    UNIQUE(from_uri, to_uri, relation_kind)
                );
                CREATE INDEX IF NOT EXISTS idx_context_relations_from
                    ON context_relations(from_uri, weight DESC);
                CREATE INDEX IF NOT EXISTS idx_context_relations_to
                    ON context_relations(to_uri, weight DESC);

                CREATE TABLE IF NOT EXISTS context_aliases (
                    alias_uri TEXT PRIMARY KEY,
                    canonical_uri TEXT NOT NULL,
                    reason TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_context_aliases_canonical
                    ON context_aliases(canonical_uri);

                CREATE TABLE IF NOT EXISTS context_outcomes (
                    uri TEXT PRIMARY KEY,
                    recalls INTEGER NOT NULL DEFAULT 0,
                    turns_succeeded INTEGER NOT NULL DEFAULT 0,
                    turns_with_friction INTEGER NOT NULL DEFAULT 0,
                    total_tool_errors INTEGER NOT NULL DEFAULT 0,
                    utility_score REAL NOT NULL DEFAULT 1.0,
                    last_recalled_at TEXT,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_context_outcomes_utility
                    ON context_outcomes(utility_score DESC, recalls DESC);

                CREATE TABLE IF NOT EXISTS tame_trust_ledger (
                    uri TEXT PRIMARY KEY,
                    utility_ema REAL NOT NULL DEFAULT 0.5,
                    safety_ema REAL NOT NULL DEFAULT 1.0,
                    observations INTEGER NOT NULL DEFAULT 0,
                    safety_violations INTEGER NOT NULL DEFAULT 0,
                    last_violation_reason TEXT,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_tame_trust_safety
                    ON tame_trust_ledger(safety_ema ASC, safety_violations DESC);

                CREATE TABLE IF NOT EXISTS context_coaccess_pairs (
                    uri_a TEXT NOT NULL,
                    uri_b TEXT NOT NULL,
                    count INTEGER NOT NULL DEFAULT 1,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (uri_a, uri_b)
                );
                CREATE INDEX IF NOT EXISTS idx_context_coaccess_count
                    ON context_coaccess_pairs(count DESC, updated_at DESC);

                CREATE TABLE IF NOT EXISTS mental_models (
                    domain_key TEXT PRIMARY KEY,
                    scope TEXT NOT NULL,
                    title TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    source_uris_json TEXT NOT NULL DEFAULT '[]',
                    content_sha256 TEXT NOT NULL DEFAULT '',
                    faithfulness_score REAL NOT NULL DEFAULT 1.0,
                    stale INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_mental_models_scope
                    ON mental_models(scope, stale ASC, updated_at DESC);

                CREATE TABLE IF NOT EXISTS workflow_runs (
                    id TEXT PRIMARY KEY,
                    workflow_slug TEXT NOT NULL,
                    session_id TEXT,
                    workspace_dir TEXT NOT NULL,
                    goal_override TEXT,
                    status TEXT NOT NULL,
                    total_retries INTEGER NOT NULL DEFAULT 0,
                    duration_ms INTEGER NOT NULL DEFAULT 0,
                    stage_outcomes_json TEXT NOT NULL DEFAULT '[]',
                    summary TEXT,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_workflow_runs_slug_time
                    ON workflow_runs(workflow_slug, created_at DESC);

                CREATE TABLE IF NOT EXISTS workflow_trajectories (
                    signature TEXT PRIMARY KEY,
                    repo_scope TEXT NOT NULL,
                    label TEXT NOT NULL,
                    verify_argv_json TEXT NOT NULL DEFAULT '[]',
                    tool_subset_json TEXT NOT NULL DEFAULT '[]',
                    sample_sessions_json TEXT NOT NULL DEFAULT '[]',
                    occurrences INTEGER NOT NULL DEFAULT 1,
                    promoted_slug TEXT,
                    last_seen_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_workflow_trajectories_scope
                    ON workflow_trajectories(repo_scope, occurrences DESC);

                CREATE TABLE IF NOT EXISTS workflow_adoption (
                    workflow_slug TEXT PRIMARY KEY,
                    recommended_count INTEGER NOT NULL DEFAULT 0,
                    adopted_count INTEGER NOT NULL DEFAULT 0,
                    last_recommended_at TEXT,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS repo_tool_usage (
                    repo_scope TEXT NOT NULL,
                    tool_name TEXT NOT NULL,
                    call_count INTEGER NOT NULL DEFAULT 0,
                    prompts_since_used INTEGER NOT NULL DEFAULT 0,
                    sessions_observed INTEGER NOT NULL DEFAULT 0,
                    last_session_id TEXT NOT NULL DEFAULT '',
                    estimated_schema_tokens INTEGER NOT NULL DEFAULT 0,
                    pruned_to_deferred INTEGER NOT NULL DEFAULT 0,
                    manually_pinned INTEGER NOT NULL DEFAULT 0,
                    last_used_at TEXT,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY(repo_scope, tool_name)
                );
                CREATE INDEX IF NOT EXISTS idx_tool_usage_scope_pruned
                    ON repo_tool_usage(repo_scope, pruned_to_deferred);

                CREATE TABLE IF NOT EXISTS repo_turn_baselines (
                    id TEXT PRIMARY KEY,
                    repo_scope TEXT NOT NULL,
                    tool_calls INTEGER NOT NULL,
                    iterations INTEGER NOT NULL,
                    succeeded INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_turn_baselines_scope
                    ON repo_turn_baselines(repo_scope, succeeded, created_at DESC);

                CREATE TABLE IF NOT EXISTS economy_ledger (
                    id TEXT PRIMARY KEY,
                    repo_scope TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    tokens_delta INTEGER NOT NULL DEFAULT 0,
                    cost_usd_delta REAL NOT NULL DEFAULT 0.0,
                    command_family TEXT NOT NULL DEFAULT '',
                    detail TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_economy_ledger_scope
                    ON economy_ledger(repo_scope, created_at DESC);

                CREATE TABLE IF NOT EXISTS trusted_filter_files (
                    repo_scope TEXT PRIMARY KEY,
                    file_path TEXT NOT NULL,
                    sha256_hex TEXT NOT NULL,
                    trusted_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS repo_code_metrics (
                    repo_scope TEXT PRIMARY KEY,
                    lines_added INTEGER NOT NULL DEFAULT 0,
                    lines_deleted INTEGER NOT NULL DEFAULT 0,
                    turns_with_edits INTEGER NOT NULL DEFAULT 0,
                    new_files_created INTEGER NOT NULL DEFAULT 0,
                    bloat_hints_issued INTEGER NOT NULL DEFAULT 0,
                    debt_markers_last_seen INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS web_search_cache (
                    cache_key TEXT PRIMARY KEY,
                    query TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'auto',
                    response_json TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    expires_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_web_search_cache_expires
                    ON web_search_cache(expires_at ASC);

                CREATE TABLE IF NOT EXISTS web_research_pages (
                    url TEXT PRIMARY KEY,
                    canonical_url TEXT NOT NULL,
                    title TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'general',
                    char_count INTEGER NOT NULL DEFAULT 0,
                    fetched_at TEXT NOT NULL,
                    expires_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_web_research_pages_canon
                    ON web_research_pages(canonical_url, expires_at DESC);
                CREATE INDEX IF NOT EXISTS idx_web_research_pages_fetched
                    ON web_research_pages(fetched_at DESC);

                CREATE TABLE IF NOT EXISTS web_research_chunks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL REFERENCES web_research_pages(url) ON DELETE CASCADE,
                    heading_path TEXT NOT NULL DEFAULT '',
                    chunk_index INTEGER NOT NULL,
                    content TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_web_research_chunks_url
                    ON web_research_chunks(url, chunk_index ASC);

                CREATE VIRTUAL TABLE IF NOT EXISTS web_research_fts USING fts5(
                    url UNINDEXED,
                    chunk_index UNINDEXED,
                    title,
                    heading_path,
                    content,
                    tokenize='porter unicode61'
                );

                CREATE TABLE IF NOT EXISTS web_domain_profiles (
                    domain TEXT PRIMARY KEY,
                    render_hint TEXT NOT NULL DEFAULT 'unknown',
                    static_ok_count INTEGER NOT NULL DEFAULT 0,
                    js_needed_count INTEGER NOT NULL DEFAULT 0,
                    rate_limit_count INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL,
                    expires_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS web_robots_cache (
                    origin TEXT PRIMARY KEY,
                    robots_txt TEXT NOT NULL,
                    fetched_at TEXT NOT NULL,
                    expires_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS research_topics (
                    id TEXT PRIMARY KEY,
                    slug TEXT NOT NULL UNIQUE,
                    title TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'general',
                    volatility TEXT NOT NULL DEFAULT 'fast_moving',
                    summary TEXT NOT NULL,
                    claims_json TEXT NOT NULL DEFAULT '[]',
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    pinned INTEGER NOT NULL DEFAULT 0,
                    value_score REAL NOT NULL DEFAULT 0.65,
                    access_count INTEGER NOT NULL DEFAULT 0,
                    revision_count INTEGER NOT NULL DEFAULT 1,
                    last_verified_at TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    archived INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_research_topics_active
                    ON research_topics(archived, pinned DESC, updated_at DESC);

                CREATE TABLE IF NOT EXISTS research_sources (
                    canonical_url TEXT PRIMARY KEY,
                    raw_url TEXT NOT NULL,
                    domain TEXT NOT NULL,
                    title TEXT NOT NULL,
                    source_tier TEXT NOT NULL DEFAULT 'general',
                    value_score REAL NOT NULL DEFAULT 0.55,
                    etag TEXT,
                    last_modified TEXT,
                    content_sha256 TEXT,
                    http_status INTEGER,
                    fetch_count INTEGER NOT NULL DEFAULT 1,
                    fail_count INTEGER NOT NULL DEFAULT 0,
                    citation_count INTEGER NOT NULL DEFAULT 0,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    last_verified_at TEXT NOT NULL,
                    first_seen_at TEXT NOT NULL,
                    last_changed_at TEXT,
                    archived INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_research_sources_domain
                    ON research_sources(domain, value_score DESC);
                CREATE INDEX IF NOT EXISTS idx_research_sources_active
                    ON research_sources(archived, pinned DESC, value_score DESC);

                CREATE TABLE IF NOT EXISTS research_topic_sources (
                    topic_id TEXT NOT NULL REFERENCES research_topics(id) ON DELETE CASCADE,
                    canonical_url TEXT NOT NULL REFERENCES research_sources(canonical_url) ON DELETE CASCADE,
                    role TEXT NOT NULL DEFAULT 'primary',
                    linked_at TEXT NOT NULL,
                    PRIMARY KEY (topic_id, canonical_url)
                );
                CREATE INDEX IF NOT EXISTS idx_research_ts_url
                    ON research_topic_sources(canonical_url);

                CREATE TABLE IF NOT EXISTS research_chunks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    canonical_url TEXT NOT NULL REFERENCES research_sources(canonical_url) ON DELETE CASCADE,
                    heading_path TEXT NOT NULL DEFAULT '',
                    chunk_index INTEGER NOT NULL,
                    content TEXT NOT NULL,
                    content_simhash INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_research_chunks_url
                    ON research_chunks(canonical_url, chunk_index ASC);

                CREATE VIRTUAL TABLE IF NOT EXISTS research_fts USING fts5(
                    doc_key UNINDEXED,
                    topic_id UNINDEXED,
                    source_url UNINDEXED,
                    title,
                    heading_path,
                    content,
                    tokenize='porter unicode61'
                );

                CREATE TABLE IF NOT EXISTS research_vectors (
                    doc_key TEXT PRIMARY KEY,
                    topic_id TEXT,
                    source_url TEXT,
                    dim INTEGER NOT NULL,
                    bits INTEGER NOT NULL,
                    vec_blob BLOB NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_research_vectors_source
                    ON research_vectors(source_url);

                CREATE TABLE IF NOT EXISTS research_revisions (
                    id TEXT PRIMARY KEY,
                    topic_id TEXT NOT NULL REFERENCES research_topics(id) ON DELETE CASCADE,
                    revision_num INTEGER NOT NULL,
                    trigger TEXT NOT NULL DEFAULT 'update',
                    delta_summary TEXT NOT NULL,
                    added_urls_json TEXT NOT NULL DEFAULT '[]',
                    changed_urls_json TEXT NOT NULL DEFAULT '[]',
                    superseded_claims_json TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_research_revisions_topic
                    ON research_revisions(topic_id, revision_num DESC);

                CREATE TABLE IF NOT EXISTS model_reliability (
                    provider_kind TEXT NOT NULL,
                    model_id TEXT NOT NULL,
                    task_kind TEXT NOT NULL,
                    turns_total INTEGER NOT NULL DEFAULT 0,
                    turns_passed INTEGER NOT NULL DEFAULT 0,
                    tool_calls INTEGER NOT NULL DEFAULT 0,
                    tool_errors INTEGER NOT NULL DEFAULT 0,
                    json_coercions INTEGER NOT NULL DEFAULT 0,
                    adaptive_retries INTEGER NOT NULL DEFAULT 0,
                    escalations INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (provider_kind, model_id, task_kind)
                );
                CREATE INDEX IF NOT EXISTS idx_model_reliability_updated
                    ON model_reliability(updated_at DESC);

                CREATE TABLE IF NOT EXISTS host_profile (
                    id TEXT PRIMARY KEY,
                    profile_json TEXT NOT NULL,
                    probed_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS host_apps (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'other',
                    exec_argv_json TEXT NOT NULL DEFAULT '[]',
                    mime_types_json TEXT NOT NULL DEFAULT '[]',
                    description TEXT NOT NULL DEFAULT '',
                    keywords_json TEXT NOT NULL DEFAULT '[]',
                    companion_clis_json TEXT NOT NULL DEFAULT '[]',
                    is_gui INTEGER NOT NULL DEFAULT 1,
                    is_default INTEGER NOT NULL DEFAULT 0,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    source TEXT NOT NULL DEFAULT 'xdg',
                    use_count INTEGER NOT NULL DEFAULT 0,
                    verified INTEGER NOT NULL DEFAULT 1,
                    verified_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_host_apps_rank
                    ON host_apps(pinned DESC, is_default DESC, use_count DESC, name ASC);
                CREATE INDEX IF NOT EXISTS idx_host_apps_cat
                    ON host_apps(category, pinned DESC, is_default DESC, use_count DESC);

                CREATE TABLE IF NOT EXISTS host_dirs (
                    alias TEXT PRIMARY KEY,
                    path TEXT NOT NULL,
                    category TEXT NOT NULL DEFAULT 'general',
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    trust_tier TEXT NOT NULL DEFAULT 'read_write',
                    source TEXT NOT NULL DEFAULT 'xdg',
                    description TEXT NOT NULL DEFAULT '',
                    use_count INTEGER NOT NULL DEFAULT 0,
                    verified_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_host_dirs_rank
                    ON host_dirs(use_count DESC, alias ASC);

                CREATE TABLE IF NOT EXISTS host_app_patterns (
                    intent_key TEXT PRIMARY KEY,
                    label TEXT NOT NULL,
                    target_kind TEXT NOT NULL DEFAULT 'file',
                    app_id TEXT NOT NULL,
                    dir_alias TEXT,
                    command_template_json TEXT NOT NULL DEFAULT '[]',
                    notes TEXT NOT NULL DEFAULT '',
                    detach_gui INTEGER NOT NULL DEFAULT 1,
                    success_count INTEGER NOT NULL DEFAULT 0,
                    fail_count INTEGER NOT NULL DEFAULT 0,
                    last_used_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_host_patterns_rank
                    ON host_app_patterns(success_count DESC, last_used_at DESC);

                CREATE TABLE IF NOT EXISTS mcp_tool_pins (
                    server_name TEXT NOT NULL,
                    tool_name TEXT NOT NULL,
                    schema_sha256 TEXT NOT NULL,
                    first_seen_at TEXT NOT NULL,
                    last_seen_at TEXT NOT NULL,
                    quarantined INTEGER NOT NULL DEFAULT 0,
                    quarantine_reason TEXT,
                    PRIMARY KEY (server_name, tool_name)
                );
                CREATE INDEX IF NOT EXISTS idx_mcp_tool_pins_quarantined
                    ON mcp_tool_pins(quarantined DESC, server_name ASC);

                CREATE TABLE IF NOT EXISTS skill_lift_baselines (
                    scope TEXT PRIMARY KEY,
                    turns_total INTEGER NOT NULL DEFAULT 0,
                    turns_succeeded INTEGER NOT NULL DEFAULT 0,
                    turns_with_retries INTEGER NOT NULL DEFAULT 0,
                    total_tokens INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS chat_projects (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    icon TEXT NOT NULL DEFAULT 'folder',
                    description TEXT NOT NULL DEFAULT '',
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_chat_projects_order
                    ON chat_projects(sort_order ASC, updated_at DESC);

                CREATE TABLE IF NOT EXISTS skill_opt_rejected_edits (
                    id TEXT PRIMARY KEY,
                    slug TEXT NOT NULL,
                    op_kind TEXT NOT NULL,
                    op_summary TEXT NOT NULL DEFAULT '',
                    old_text TEXT NOT NULL DEFAULT '',
                    new_text TEXT NOT NULL DEFAULT '',
                    reason TEXT NOT NULL DEFAULT '',
                    baseline_score REAL NOT NULL DEFAULT 0.0,
                    candidate_score REAL NOT NULL DEFAULT 0.0,
                    p_value REAL,
                    epoch INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_skill_opt_rejected_slug_ts
                    ON skill_opt_rejected_edits(slug, created_at DESC);

                CREATE TABLE IF NOT EXISTS skill_eval_tasks (
                    id TEXT PRIMARY KEY,
                    slug TEXT NOT NULL,
                    scope TEXT NOT NULL DEFAULT 'global',
                    split TEXT NOT NULL DEFAULT 'train',
                    spec_json TEXT NOT NULL,
                    source_session_id TEXT,
                    baseline_pass_rate REAL NOT NULL DEFAULT 0.0,
                    runs INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_skill_eval_tasks_slug_split
                    ON skill_eval_tasks(slug, split, updated_at DESC);

                CREATE TABLE IF NOT EXISTS context_tier_cache (
                    uri TEXT PRIMARY KEY,
                    parent_uri TEXT NOT NULL,
                    root TEXT NOT NULL,
                    title TEXT NOT NULL,
                    is_dir INTEGER NOT NULL DEFAULT 0,
                    content_sha256 TEXT NOT NULL DEFAULT '',
                    l0_abstract TEXT NOT NULL DEFAULT '',
                    l1_overview TEXT NOT NULL DEFAULT '',
                    child_count INTEGER NOT NULL DEFAULT 0,
                    dirty INTEGER NOT NULL DEFAULT 0,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_context_tier_parent
                    ON context_tier_cache(parent_uri, is_dir DESC, uri ASC);
                CREATE INDEX IF NOT EXISTS idx_context_tier_root_dirty
                    ON context_tier_cache(root, dirty);

                CREATE TABLE IF NOT EXISTS mounted_resources (
                    slug TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    source_path TEXT NOT NULL,
                    kind TEXT NOT NULL DEFAULT 'directory',
                    file_count INTEGER NOT NULL DEFAULT 0,
                    total_bytes INTEGER NOT NULL DEFAULT 0,
                    l0_abstract TEXT NOT NULL DEFAULT '',
                    l1_overview TEXT NOT NULL DEFAULT '',
                    mounted_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS session_archives (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    archive_index INTEGER NOT NULL,
                    event_count INTEGER NOT NULL DEFAULT 0,
                    l0_abstract TEXT NOT NULL DEFAULT '',
                    l1_overview TEXT NOT NULL DEFAULT '',
                    body TEXT NOT NULL DEFAULT '',
                    extracted_memory_ids_json TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL,
                    UNIQUE(session_id, archive_index)
                );
                CREATE INDEX IF NOT EXISTS idx_session_archives_session
                    ON session_archives(session_id, archive_index DESC);

                CREATE TABLE IF NOT EXISTS execution_receipts (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    tool_name TEXT NOT NULL,
                    command_summary TEXT NOT NULL,
                    command_sha256 TEXT NOT NULL,
                    output_sha256 TEXT NOT NULL,
                    exit_code INTEGER NOT NULL DEFAULT 0,
                    mac_hex TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_execution_receipts_session
                    ON execution_receipts(session_id, created_at DESC);

                CREATE TABLE IF NOT EXISTS memory_faqs (
                    id TEXT PRIMARY KEY,
                    scope TEXT NOT NULL,
                    question TEXT NOT NULL,
                    variants_json TEXT NOT NULL DEFAULT '[]',
                    answer TEXT NOT NULL,
                    verified INTEGER NOT NULL DEFAULT 1,
                    hit_count INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_memory_faqs_scope
                    ON memory_faqs(scope, verified DESC, hit_count DESC);
                "#,
            )?;

            // Safe idempotent column migrations for existing ~/.zenko/zenko.db databases.
            for (table, col, def) in [
                ("background_jobs", "kind", "TEXT NOT NULL DEFAULT 'shell'"),
                ("background_jobs", "label", "TEXT"),
                ("cron_jobs", "script_path", "TEXT"),
                ("cron_jobs", "workflow_slug", "TEXT"),
                ("workflow_runs", "checkpoint_id", "TEXT"),
                ("workflow_runs", "resumed_from_run_id", "TEXT"),
                ("sessions", "workspace_dir", "TEXT"),
                ("sessions", "parent_session_id", "TEXT"),
                ("sessions", "agent_role", "TEXT"),
                ("sessions", "agent_depth", "INTEGER NOT NULL DEFAULT 0"),
                ("sessions", "worktree_path", "TEXT"),
                ("sessions", "worktree_branch", "TEXT"),
                ("sessions", "project_id", "TEXT"),
                ("skill_patch_proposals", "rollback_snapshot_id", "TEXT"),
                ("skill_patch_proposals", "evidence_json", "TEXT"),
                ("memory_entries", "category", "TEXT"),
                ("memory_entries", "owner_scope", "TEXT"),
                ("sessions", "pinned", "INTEGER NOT NULL DEFAULT 0"),
                ("sessions", "locked", "INTEGER NOT NULL DEFAULT 0"),
                ("sessions", "archived", "INTEGER NOT NULL DEFAULT 0"),
                ("memory_entries", "access_count", "INTEGER NOT NULL DEFAULT 0"),
                ("memory_entries", "last_accessed_at", "TEXT"),
                ("memory_entries", "updated_at", "TEXT"),
                ("memory_entries", "content_simhash", "INTEGER NOT NULL DEFAULT 0"),
                ("memory_entries", "source_session_id", "TEXT"),
                ("memory_entries", "source_event_id", "TEXT"),
                ("memory_entries", "archived", "INTEGER NOT NULL DEFAULT 0"),
                ("subagents", "resume_count", "INTEGER NOT NULL DEFAULT 0"),
                ("subagents", "output_schema_json", "TEXT"),
                ("subagents", "worktree_base_commit", "TEXT"),
                ("subagents", "worktree_dirty_baseline", "INTEGER NOT NULL DEFAULT 0"),
                ("dream_runs", "skills_proposed", "INTEGER NOT NULL DEFAULT 0"),
                ("economy_ledger", "command_family", "TEXT NOT NULL DEFAULT ''"),
                ("skill_telemetry", "baseline_friction_rate", "REAL"),
                ("skill_telemetry", "post_patch_loads", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "post_patch_retries", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "patched_at", "TEXT"),
                ("skill_telemetry", "total_tokens_loaded", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "baseline_unloaded_turns", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "baseline_unloaded_succeeded", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "baseline_unloaded_retries", "INTEGER NOT NULL DEFAULT 0"),
                ("skill_telemetry", "baseline_unloaded_tokens", "INTEGER NOT NULL DEFAULT 0"),
                ("host_apps", "description", "TEXT NOT NULL DEFAULT ''"),
                ("host_apps", "keywords_json", "TEXT NOT NULL DEFAULT '[]'"),
                ("host_apps", "companion_clis_json", "TEXT NOT NULL DEFAULT '[]'"),
                ("host_app_patterns", "notes", "TEXT NOT NULL DEFAULT ''"),
                ("approvals", "args_hash", "TEXT NOT NULL DEFAULT ''"),
                ("memory_entries", "valid_from", "TEXT"),
                ("memory_entries", "valid_until", "TEXT"),
                ("memory_entries", "claim_key", "TEXT"),
                ("memory_entries", "source_trust", "TEXT NOT NULL DEFAULT 'agent_inferred'"),
                ("memory_entries", "belief", "REAL NOT NULL DEFAULT 0.72"),
                ("memory_entries", "uncertainty", "REAL NOT NULL DEFAULT 0.28"),
                ("memory_entries", "needs_reverification", "INTEGER NOT NULL DEFAULT 0"),
                ("memory_entries", "immutable", "INTEGER NOT NULL DEFAULT 0"),
                ("memory_entries", "forget_after", "TEXT"),
                ("memory_entries", "forgotten_at", "TEXT"),
                ("memory_entries", "forget_reason", "TEXT"),
                ("memory_vectors", "model_tag", "TEXT NOT NULL DEFAULT 'lexical_tq1'"),
            ] {
                ensure_column(conn, table, col, def)?;
            }
            // Self-heal any legacy un-slugified `zenko://host/patterns/<with spaces>` rows from v0.1.111
            let _ = conn.execute(
                "DELETE FROM context_relations WHERE from_uri LIKE 'zenko://host/patterns/% %' OR to_uri LIKE 'zenko://host/patterns/% %'",
                [],
            );
            let _ = conn.execute(
                "DELETE FROM context_outcomes WHERE uri LIKE 'zenko://host/patterns/% %'",
                [],
            );
            // Self-heal legacy Wave 4 `zenko://memories/entry/<id>` URIs -> canonical `zenko://memories/<id>`
            let _ = conn.execute_batch(
                "INSERT OR IGNORE INTO context_relations
                    (id, from_uri, to_uri, relation_kind, reason, weight, created_at)
                 SELECT id,
                        REPLACE(from_uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        REPLACE(to_uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE from_uri LIKE 'zenko://memories/entry/%'
                    OR to_uri LIKE 'zenko://memories/entry/%';
                 DELETE FROM context_relations
                 WHERE from_uri LIKE 'zenko://memories/entry/%'
                    OR to_uri LIKE 'zenko://memories/entry/%';
                 INSERT OR IGNORE INTO context_aliases (alias_uri, canonical_uri, reason, created_at)
                 SELECT REPLACE(alias_uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        REPLACE(canonical_uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        reason, created_at
                 FROM context_aliases
                 WHERE alias_uri LIKE 'zenko://memories/entry/%'
                    OR canonical_uri LIKE 'zenko://memories/entry/%';
                 DELETE FROM context_aliases
                 WHERE alias_uri LIKE 'zenko://memories/entry/%'
                    OR canonical_uri LIKE 'zenko://memories/entry/%';
                 INSERT OR IGNORE INTO context_outcomes
                    (uri, recalls, turns_succeeded, turns_with_friction, total_tool_errors, utility_score, last_recalled_at, updated_at)
                 SELECT REPLACE(uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        recalls, turns_succeeded, turns_with_friction, total_tool_errors, utility_score, last_recalled_at, updated_at
                 FROM context_outcomes
                 WHERE uri LIKE 'zenko://memories/entry/%';
                 DELETE FROM context_outcomes WHERE uri LIKE 'zenko://memories/entry/%';
                 INSERT OR IGNORE INTO context_coaccess_pairs (uri_a, uri_b, count, updated_at)
                 SELECT REPLACE(uri_a, 'zenko://memories/entry/', 'zenko://memories/'),
                        REPLACE(uri_b, 'zenko://memories/entry/', 'zenko://memories/'),
                        count, updated_at
                 FROM context_coaccess_pairs
                 WHERE uri_a LIKE 'zenko://memories/entry/%'
                    OR uri_b LIKE 'zenko://memories/entry/%';
                 DELETE FROM context_coaccess_pairs
                 WHERE uri_a LIKE 'zenko://memories/entry/%'
                    OR uri_b LIKE 'zenko://memories/entry/%';
                 INSERT OR IGNORE INTO tame_trust_ledger
                    (uri, utility_ema, safety_ema, observations, safety_violations, last_violation_reason, updated_at)
                 SELECT REPLACE(uri, 'zenko://memories/entry/', 'zenko://memories/'),
                        utility_ema, safety_ema, observations, safety_violations, last_violation_reason, updated_at
                 FROM tame_trust_ledger
                 WHERE uri LIKE 'zenko://memories/entry/%';
                 DELETE FROM tame_trust_ledger WHERE uri LIKE 'zenko://memories/entry/%';
                 DELETE FROM context_tier_cache WHERE uri LIKE 'zenko://memories/entry/%';",
            );
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_jobs_kind_started
                    ON background_jobs(kind, started_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_memory_scope_archived
                    ON memory_entries(scope, archived, created_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_memory_claim_key
                    ON memory_entries(scope, claim_key, archived);
                 CREATE INDEX IF NOT EXISTS idx_sessions_workspace
                    ON sessions(workspace_dir, updated_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_sessions_parent
                    ON sessions(parent_session_id, updated_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_sessions_org
                    ON sessions(archived, pinned DESC, project_id, updated_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_economy_ledger_cmd
                    ON economy_ledger(repo_scope, command_family);",
            )?;

            // One-time idempotent backfill of `session_events_fts` for pre-Phase-4 databases.
            let already_backfilled: Option<String> = conn
                .query_row(
                    "SELECT v FROM kv_state WHERE k = ?1",
                    params![DREAM_KV_FTS_BACKFILLED_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            if already_backfilled.is_none() {
                let mut stmt = conn.prepare(
                    "SELECT id, session_id, role, kind, content_json FROM session_events",
                )?;
                let rows: Vec<(String, String, String, String, String)> = stmt
                    .query_map([], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                    })?
                    .filter_map(std::result::Result::ok)
                    .collect();
                drop(stmt);
                for (eid, sid, role_s, kind_s, raw_json) in rows {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_json) {
                        let body = extract_searchable_event_text(
                            EventRole::from_str_loose(&role_s),
                            EventKind::from_str_loose(&kind_s),
                            &val,
                        );
                        if !body.is_empty() {
                            let _ = conn.execute(
                                "INSERT INTO session_events_fts (event_id, session_id, role, body) VALUES (?1, ?2, ?3, ?4)",
                                params![eid, sid, role_s, body],
                            );
                        }
                    }
                }
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "INSERT OR REPLACE INTO kv_state (k, v, updated_at) VALUES (?1, '1', ?2)",
                    params![DREAM_KV_FTS_BACKFILLED_KEY, now],
                )?;
            }
            conn.execute_batch(&format!(
                "PRAGMA user_version = {};",
                zenko_core::SQLITE_SCHEMA_VERSION
            ))?;
            Ok(())
        })
    }

    fn ensure_default_ui_profile(&self) -> Result<()> {
        let count: i64 = self.with_conn(|conn| {
            conn.query_row("SELECT COUNT(*) FROM ui_profiles", [], |row| row.get(0))
        })?;
        if count == 0 {
            let profile = UiProfile {
                id: "default".to_string(),
                name: "Zenko Vermilion (Default)".to_string(),
                is_active: true,
                config: UiCustomization::default(),
                updated_at: Utc::now(),
            };
            self.save_ui_profile(&profile)?;
        }
        Ok(())
    }

}

fn row_to_goal_loop(r: &rusqlite::Row<'_>) -> rusqlite::Result<GoalLoopRecord> {
    let cmd_raw: String = r.get(5)?;
    Ok(GoalLoopRecord {
        id: r.get(0)?,
        name: r.get(1)?,
        session_id: r.get(2)?,
        workspace_dir: r.get(3)?,
        goal_text: r.get(4)?,
        verify_cmd: serde_json::from_str(&cmd_raw).unwrap_or_default(),
        interval_secs: r.get::<_, i64>(6)?.max(0) as u64,
        max_iterations: r.get::<_, i64>(7)?.max(1) as usize,
        max_budget_usd: r.get(8)?,
        max_consecutive_stalls: r.get::<_, i64>(9)?.max(1) as usize,
        checkpoint_each_iter: r.get::<_, i64>(10)? != 0,
        auto_rewind_on_stall: r.get::<_, i64>(11)? != 0,
        model: r.get(12)?,
        notify_channel: r.get(13)?,
        status: GoalLoopStatus::from_str_loose(&r.get::<_, String>(14)?),
        iterations_done: r.get::<_, i64>(15)?.max(0) as usize,
        consecutive_stalls: r.get::<_, i64>(16)?.max(0) as usize,
        cost_spent_usd: r.get(17)?,
        last_verify_exit: r.get(18)?,
        last_verify_hash: r.get(19)?,
        last_verify_output: r.get(20)?,
        next_run_at: r.get::<_, Option<String>>(21)?.map(|s| parse_dt(&s)),
        created_at: parse_dt(&r.get::<_, String>(22)?),
        updated_at: parse_dt(&r.get::<_, String>(23)?),
    })
}

fn row_to_goal_loop_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<GoalLoopRun> {
    Ok(GoalLoopRun {
        id: r.get(0)?,
        goal_id: r.get(1)?,
        iteration: r.get::<_, i64>(2)?.max(0) as usize,
        checkpoint_id: r.get(3)?,
        verify_exit_code: r.get(4)?,
        verify_output_excerpt: r.get(5)?,
        verify_hash: r.get(6)?,
        tokens_used: r.get::<_, i64>(7)?.max(0) as u64,
        cost_usd: r.get(8)?,
        duration_ms: r.get::<_, i64>(9)?.max(0) as u64,
        outcome: r.get(10)?,
        reward: r.get(11)?,
        created_at: parse_dt(&r.get::<_, String>(12)?),
    })
}

fn row_to_session_task(r: &rusqlite::Row<'_>) -> rusqlite::Result<SessionTask> {
    let deps_raw: String = r.get(7)?;
    Ok(SessionTask {
        id: r.get(0)?,
        session_id: r.get(1)?,
        branch_event_id: r.get(2)?,
        title: r.get(3)?,
        description: r.get(4)?,
        active_label: r.get(5)?,
        status: SessionTaskStatus::from_str_loose(&r.get::<_, String>(6)?),
        depends_on: serde_json::from_str(&deps_raw).unwrap_or_default(),
        owner_agent: r.get(8)?,
        verification_cmd: r.get(9)?,
        verification_evidence: r.get(10)?,
        notes: r.get(11)?,
        priority: r.get(12)?,
        created_at: parse_dt(&r.get::<_, String>(13)?),
        updated_at: parse_dt(&r.get::<_, String>(14)?),
    })
}

fn row_to_checkpoint(r: &rusqlite::Row<'_>) -> rusqlite::Result<WorkspaceCheckpoint> {
    let files_raw: String = r.get(10)?;
    Ok(WorkspaceCheckpoint {
        id: r.get(0)?,
        session_id: r.get(1)?,
        turn_id: r.get(2)?,
        event_id: r.get(3)?,
        workspace_dir: r.get(4)?,
        backend: CheckpointBackend::from_str_loose(&r.get::<_, String>(5)?),
        pre_ref: r.get(6)?,
        post_ref: r.get(7)?,
        trigger_tool: r.get(8)?,
        label: r.get(9)?,
        changed_files: serde_json::from_str(&files_raw).unwrap_or_default(),
        is_safety_backup: r.get::<_, i64>(11)? != 0,
        created_at: parse_dt(&r.get::<_, String>(12)?),
    })
}

fn row_to_subagent(r: &rusqlite::Row<'_>) -> rusqlite::Result<SubagentRecord> {
    let output_schema_raw: Option<String> = r.get(13)?;
    let structured_raw: Option<String> = r.get(14)?;
    let files_raw: Option<String> = r.get(16)?;
    let tokens_used = r.get::<_, i64>(17)?.max(0) as u64;
    let cost_usd: f64 = r.get(18)?;
    Ok(SubagentRecord {
        id: r.get(0)?,
        parent_session_id: r.get(1)?,
        role: r.get(2)?,
        depth: r.get::<_, i64>(3)?.clamp(0, u8::MAX as i64) as u8,
        goal: r.get(4)?,
        status: SubagentStatus::from_str_loose(&r.get::<_, String>(5)?),
        workspace_mode: SubagentWorkspaceMode::from_str_loose(&r.get::<_, String>(6)?),
        workspace_dir: r.get(7)?,
        worktree_branch: r.get(8)?,
        worktree_base_commit: r.get(9)?,
        worktree_dirty_baseline: r.get::<_, i64>(10)? != 0,
        model: r.get(11)?,
        summary: r.get(12)?,
        output_schema: output_schema_raw.and_then(|s| serde_json::from_str(&s).ok()),
        structured_output: structured_raw.and_then(|s| serde_json::from_str(&s).ok()),
        diff_stat: r.get(15)?,
        changed_files: files_raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
        tokens_used,
        cost_usd,
        tree_tokens: tokens_used,
        tree_cost_usd: cost_usd,
        descendant_count: 0,
        resume_count: r.get::<_, i64>(19)?.max(0) as u32,
        started_at: parse_dt(&r.get::<_, String>(20)?),
        finished_at: r.get::<_, Option<String>>(21)?.map(|s| parse_dt(&s)),
    })
}

fn row_to_agent_message(r: &rusqlite::Row<'_>) -> rusqlite::Result<AgentMailMessage> {
    Ok(AgentMailMessage {
        id: r.get(0)?,
        from_session_id: r.get(1)?,
        to_session_id: r.get(2)?,
        body: r.get(3)?,
        read_at: r.get::<_, Option<String>>(4)?.map(|s| parse_dt(&s)),
        created_at: parse_dt(&r.get::<_, String>(5)?),
        delivery_action: None,
    })
}

fn row_to_queued_prompt(r: &rusqlite::Row<'_>) -> rusqlite::Result<QueuedPrompt> {
    Ok(QueuedPrompt {
        id: r.get(0)?,
        session_id: r.get(1)?,
        text: r.get(2)?,
        status: zenko_core::QueuedPromptStatus::from_str_loose(&r.get::<_, String>(3)?),
        created_at: parse_dt(&r.get::<_, String>(4)?),
    })
}

fn row_to_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<BackgroundJobRecord> {
    Ok(BackgroundJobRecord {
        id: r.get(0)?,
        session_id: r.get(1)?,
        kind: TaskKind::from_str_loose(&r.get::<_, String>(2)?),
        label: r.get(3)?,
        command: r.get(4)?,
        workspace_dir: r.get(5)?,
        pid: r.get::<_, Option<i64>>(6)?.and_then(|v| u32::try_from(v).ok()),
        status: BackgroundJobStatus::from_str_loose(&r.get::<_, String>(7)?),
        exit_code: r.get(8)?,
        log_path: r.get(9)?,
        bytes_written: r.get::<_, i64>(10)?.max(0) as u64,
        started_at: parse_dt(&r.get::<_, String>(11)?),
        finished_at: r.get::<_, Option<String>>(12)?.map(|s| parse_dt(&s)),
    })
}

fn row_to_log_entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<LogEntry> {
    let payload_raw: Option<String> = r.get(8)?;
    let payload = payload_raw.and_then(|raw| serde_json::from_str(&raw).ok());
    Ok(LogEntry {
        timestamp: parse_dt(&r.get::<_, String>(0)?),
        level: r.get(1)?,
        category: r.get(2)?,
        target: r.get(3)?,
        session_id: r.get(4)?,
        turn_id: r.get(5)?,
        call_id: r.get(6)?,
        message: r.get(7)?,
        payload,
    })
}

fn parse_dt(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn ensure_column(conn: &Connection, table: &str, col: &str, col_def: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let exists = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(std::result::Result::ok)
        .any(|name| name == col);
    if !exists {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {col_def}"), [])?;
    }
    Ok(())
}

const SESSION_SELECT_COLS_JOINED: &str =
    "s.id, s.title, s.channel, s.external_chat_id, s.external_thread_id, s.model_override,
     s.permission_mode, s.status, s.head_event_id, s.frozen_system_hash, s.workspace_dir,
     s.parent_session_id, s.agent_role, s.agent_depth, s.worktree_path, s.worktree_branch,
     s.total_tokens, s.total_cost_usd, s.created_at, s.updated_at,
     s.project_id, s.pinned, s.locked, s.archived,
     COALESCE(sa_cnt.cnt, 0)";

const SESSION_SELECT_COLS: &str =
    "s.id, s.title, s.channel, s.external_chat_id, s.external_thread_id, s.model_override,
     s.permission_mode, s.status, s.head_event_id, s.frozen_system_hash, s.workspace_dir,
     s.parent_session_id, s.agent_role, s.agent_depth, s.worktree_path, s.worktree_branch,
     s.total_tokens, s.total_cost_usd, s.created_at, s.updated_at,
     s.project_id, s.pinned, s.locked, s.archived,
     (SELECT COUNT(*) FROM subagents sa WHERE sa.parent_session_id = s.id)";

fn row_to_session(r: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: r.get(0)?,
        title: r.get(1)?,
        channel: r.get(2)?,
        external_chat_id: r.get(3)?,
        external_thread_id: r.get(4)?,
        model_override: r.get(5)?,
        permission_mode: PermissionMode::from_str_loose(&r.get::<_, String>(6)?),
        status: SessionStatus::from_str_loose(&r.get::<_, String>(7)?),
        head_event_id: r.get(8)?,
        frozen_system_hash: r.get(9)?,
        workspace_dir: r.get(10)?,
        parent_session_id: r.get(11)?,
        agent_role: r.get(12)?,
        agent_depth: r.get::<_, Option<i64>>(13)?.unwrap_or(0).clamp(0, u8::MAX as i64) as u8,
        worktree_path: r.get(14)?,
        worktree_branch: r.get(15)?,
        total_tokens: r.get::<_, i64>(16)?.max(0) as u64,
        total_cost_usd: r.get(17)?,
        created_at: parse_dt(&r.get::<_, String>(18)?),
        updated_at: parse_dt(&r.get::<_, String>(19)?),
        project_id: r.get(20)?,
        pinned: r.get::<_, Option<i64>>(21)?.unwrap_or(0) != 0,
        locked: r.get::<_, Option<i64>>(22)?.unwrap_or(0) != 0,
        archived: r.get::<_, Option<i64>>(23)?.unwrap_or(0) != 0,
        subagent_count: r.get::<_, i64>(24).unwrap_or(0).max(0) as usize,
    })
}

fn row_to_chat_project(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChatProject> {
    Ok(ChatProject {
        id: r.get(0)?,
        name: r.get(1)?,
        icon: r.get(2)?,
        description: r.get(3)?,
        sort_order: r.get(4)?,
        created_at: parse_dt(&r.get::<_, String>(5)?),
        updated_at: parse_dt(&r.get::<_, String>(6)?),
    })
}

fn row_to_event(r: &rusqlite::Row<'_>) -> rusqlite::Result<SessionEvent> {
    let raw_json: String = r.get(6)?;
    let content_json = serde_json::from_str(&raw_json).unwrap_or(serde_json::Value::Null);
    Ok(SessionEvent {
        id: r.get(0)?,
        session_id: r.get(1)?,
        parent_id: r.get(2)?,
        branch_index: r.get(3)?,
        role: EventRole::from_str_loose(&r.get::<_, String>(4)?),
        kind: EventKind::from_str_loose(&r.get::<_, String>(5)?),
        content_json,
        tokens_in: r.get::<_, i64>(7)?.max(0) as u64,
        tokens_out: r.get::<_, i64>(8)?.max(0) as u64,
        cache_read_tokens: r.get::<_, i64>(9)?.max(0) as u64,
        cost_usd: r.get(10)?,
        created_at: parse_dt(&r.get::<_, String>(11)?),
    })
}

fn row_to_approval(r: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRecord> {
    let risk_s: String = r.get(5)?;
    let risk = match risk_s.as_str() {
        "safe" => RiskLevel::Safe,
        "dangerous" => RiskLevel::Dangerous,
        _ => RiskLevel::Moderate,
    };
    Ok(ApprovalRecord {
        id: r.get(0)?,
        session_id: r.get(1)?,
        call_id: r.get(2)?,
        tool_name: r.get(3)?,
        args_preview: r.get(4)?,
        args_hash: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
        risk,
        status: ApprovalStatus::from_str_loose(&r.get::<_, String>(6)?),
        resolved_by: r.get(7)?,
        created_at: parse_dt(&r.get::<_, String>(8)?),
        resolved_at: r.get::<_, Option<String>>(9)?.map(|s| parse_dt(&s)),
    })
}

fn row_to_peer(r: &rusqlite::Row<'_>) -> rusqlite::Result<GatewayPeer> {
    Ok(GatewayPeer {
        channel: r.get(0)?,
        peer_id: r.get(1)?,
        username: r.get(2)?,
        display_name: r.get(3)?,
        role: PeerRole::from_str_loose(&r.get::<_, String>(4)?),
        paired_at: parse_dt(&r.get::<_, String>(5)?),
    })
}

pub(super) const MEMORY_SELECT_COLS: &str =
    "id, scope, kind, title, content, salience, access_count, last_accessed_at, updated_at, content_simhash, source_session_id, source_event_id, archived, created_at, category, owner_scope, valid_from, valid_until, claim_key, belief, uncertainty, needs_reverification, immutable, forget_after, forgotten_at, forget_reason, source_trust";

pub(super) const MEMORY_SELECT_COLS_M: &str =
    "m.id, m.scope, m.kind, m.title, m.content, m.salience, m.access_count, m.last_accessed_at, m.updated_at, m.content_simhash, m.source_session_id, m.source_event_id, m.archived, m.created_at, m.category, m.owner_scope, m.valid_from, m.valid_until, m.claim_key, m.belief, m.uncertainty, m.needs_reverification, m.immutable, m.forget_after, m.forgotten_at, m.forget_reason, m.source_trust";

fn row_to_memory(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryEntry> {
    Ok(MemoryEntry {
        id: r.get(0)?,
        scope: r.get(1)?,
        kind: r.get(2)?,
        category: r.get::<_, Option<String>>(14).unwrap_or(None),
        owner_scope: r.get::<_, Option<String>>(15).unwrap_or(None),
        title: r.get(3)?,
        content: r.get(4)?,
        salience: r.get(5)?,
        access_count: r.get::<_, i64>(6)?.max(0) as u64,
        last_accessed_at: r.get::<_, Option<String>>(7)?.map(|s| parse_dt(&s)),
        updated_at: r.get::<_, Option<String>>(8)?.map(|s| parse_dt(&s)),
        content_simhash: r.get::<_, i64>(9)? as u64,
        source_session_id: r.get(10)?,
        source_event_id: r.get(11)?,
        archived: r.get::<_, i64>(12)? != 0,
        created_at: parse_dt(&r.get::<_, String>(13)?),
        valid_from: r
            .get::<_, Option<String>>("valid_from")
            .ok()
            .flatten()
            .map(|s| parse_dt(&s)),
        valid_until: r
            .get::<_, Option<String>>("valid_until")
            .ok()
            .flatten()
            .map(|s| parse_dt(&s)),
        claim_key: r.get::<_, Option<String>>("claim_key").ok().flatten(),
        belief: r
            .get::<_, f64>("belief")
            .unwrap_or(MEMORY_DEFAULT_BELIEF)
            .clamp(0.0, 1.0),
        uncertainty: r
            .get::<_, f64>("uncertainty")
            .unwrap_or(MEMORY_DEFAULT_UNCERTAINTY)
            .clamp(0.0, 1.0),
        needs_reverification: r.get::<_, i64>("needs_reverification").unwrap_or(0) != 0,
        immutable: r.get::<_, i64>("immutable").unwrap_or(0) != 0,
        forget_after: r
            .get::<_, Option<String>>("forget_after")
            .ok()
            .flatten()
            .map(|s| parse_dt(&s)),
        forgotten_at: r
            .get::<_, Option<String>>("forgotten_at")
            .ok()
            .flatten()
            .map(|s| parse_dt(&s)),
        forget_reason: r.get::<_, Option<String>>("forget_reason").ok().flatten(),
        source_trust: r
            .get::<_, Option<String>>("source_trust")
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| SourceTrust::AgentInferred.as_str().to_string()),
    })
}

fn row_to_cron(r: &rusqlite::Row<'_>) -> rusqlite::Result<CronJob> {
    Ok(CronJob {
        id: r.get(0)?,
        name: r.get(1)?,
        cron_expr: r.get(2)?,
        kind: CronKind::from_str_loose(&r.get::<_, String>(3)?),
        prompt: r.get(4)?,
        script_path: r.get(5)?,
        workflow_slug: r.get(6)?,
        target_channel: r.get(7)?,
        target_chat_id: r.get(8)?,
        target_thread_id: r.get(9)?,
        enabled: r.get::<_, i64>(10)? != 0,
        next_run_at: r.get::<_, Option<String>>(11)?.map(|s| parse_dt(&s)),
        last_run_at: r.get::<_, Option<String>>(12)?.map(|s| parse_dt(&s)),
        last_status: r.get(13)?,
    })
}

fn row_to_ui_profile(r: &rusqlite::Row<'_>) -> rusqlite::Result<UiProfile> {
    let raw: String = r.get(3)?;
    let config = serde_json::from_str(&raw).unwrap_or_default();
    Ok(UiProfile {
        id: r.get(0)?,
        name: r.get(1)?,
        is_active: r.get::<_, i64>(2)? != 0,
        config,
        updated_at: parse_dt(&r.get::<_, String>(4)?),
    })
}


mod approvals_gateways;
mod context_graph;
mod cron_ui_logs;
mod economy;
mod host_env;
mod jobs_agents;
mod mcp_pins;
mod memories;
mod model_reliability;
mod research_vault;
mod sessions;
mod skills;
mod tasks_checkpoints_goals;
mod tool_intelligence;
mod wave4;
mod web_research;
mod workflows;
#[cfg(test)]
mod tests;
