use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use croner::Cron;
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    CAUSAL_TRACE_MAX_DEPTH, CONCISE_MODES, CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS,
    CONTEXT_RELATION_MAX_PER_URI, CONTEXT_RESOURCE_MAX_FILES, CONTEXT_RETRIEVE_DEFAULT_LIMIT,
    CONTEXT_URI_SCHEME, ConciseMode, ContextRelationKind, ContextRetrieveMode, ContextTier,
    CronJob, CronKind, MEMORY_BRANCHES_FILE, MEMORY_DEFAULT_SEARCH_LIMIT, MEMORY_KINDS,
    MEMORY_SCOPE_GLOBAL, MEMORY_TOOL_ACTIONS, MemoryDedupVerdict, MemoryKind,
    PROJECT_MEMORY_DOC_NAME, Result, RiskLevel, SESSION_CONTEXT_DEFAULT_WINDOW,
    SESSION_CONTEXT_MAX_WINDOW, SESSION_SEARCH_DEFAULT_LIMIT, SESSION_SEARCH_MAX_LIMIT,
    SecretVault, SessionSearchFilter, SkillsConfig, TOOL_CRON, TOOL_MEMORY, TOOL_SESSION_SEARCH,
    Tool, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSpec, ZenkoError, new_id,
};
use zenko_memory::{
    BranchMemoryRecord, BranchMergeAction, MemoryBranchRegistry, MergeStrategy, SnapshotManager,
    SourceTrust, SqliteStore, StateTrajectoryStep, assess_cousin_entity_abstention,
    audit_claim_faithfulness, build_context_manifest, build_state_dataflow_graph,
    build_static_dynamic_profile, commit_session_window, extract_step_state_keys,
    get_or_refresh_mental_model, hierarchical_retrieve, mount_resource_tree, parse_since_window,
    project_scope_for_workspace, resolve_context_uri, resolve_git_root, rewrite_followup_query,
    sanitize_resource_slug, trace_failure_root_cause,
};

fn parse_bitemporal_timestamp(raw: &str, end_of_day: bool) -> Result<DateTime<Utc>> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc));
    }
    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let naive = match end_of_day {
            true => date.and_hms_opt(23, 59, 59),
            false => date.and_hms_opt(0, 0, 0),
        }
        .ok_or_else(|| ZenkoError::Tool(format!("invalid calendar date `{trimmed}`")))?;
        return Ok(Utc.from_utc_datetime(&naive));
    }
    Err(ZenkoError::Tool(format!(
        "invalid timestamp `{trimmed}` (expected RFC3339 or YYYY-MM-DD)"
    )))
}

pub struct MemoryTool {
    store: SqliteStore,
    snapshots: Arc<SnapshotManager>,
    vault: Option<Arc<SecretVault>>,
    skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
}

impl MemoryTool {
    pub fn new(store: SqliteStore, snapshots: Arc<SnapshotManager>) -> Self {
        Self {
            store,
            snapshots,
            vault: None,
            skills_cfg: None,
        }
    }

    pub fn new_with_vault(
        store: SqliteStore,
        snapshots: Arc<SnapshotManager>,
        vault: Arc<SecretVault>,
    ) -> Self {
        Self {
            store,
            snapshots,
            vault: Some(vault),
            skills_cfg: None,
        }
    }

    pub fn with_skills_cfg(mut self, skills_cfg: Arc<RwLock<SkillsConfig>>) -> Self {
        self.skills_cfg = Some(skills_cfg);
        self
    }

    fn skills_config_snapshot(&self) -> SkillsConfig {
        self.skills_cfg
            .as_ref()
            .and_then(|lock| lock.read().ok().map(|g| g.clone()))
            .unwrap_or_default()
    }

    fn known_secrets(&self) -> Vec<String> {
        self.vault
            .as_ref()
            .map(|v| v.all_values())
            .unwrap_or_default()
    }

    fn scoped_snapshots(&self, ctx: &ToolContext) -> SnapshotManager {
        let _ = &self.snapshots;
        SnapshotManager::new(&ctx.data_dir, &ctx.workspace_dir).with_hub_dir(&ctx.hub_dir)
    }
}

fn resolve_target_doc(action: &str, args: &Value) -> Result<&'static str> {
    let raw = match action {
        "append_user" => "USER.md",
        "append_memory" => "MEMORY.md",
        _ => args
            .get("doc")
            .and_then(Value::as_str)
            .unwrap_or("MEMORY.md"),
    };
    match raw.trim() {
        "USER.md" | "user" | "USER" => Ok("USER.md"),
        "MEMORY.md" | "memory" | "MEMORY" => Ok("MEMORY.md"),
        PROJECT_MEMORY_DOC_NAME | "project_memory" | "PROJECT_MEMORY" | "project" => {
            Ok(PROJECT_MEMORY_DOC_NAME)
        }
        "ZENKO.md" | "zenko" | "ZENKO" => Ok("ZENKO.md"),
        other => Err(ZenkoError::Tool(format!(
            "unsupported memory doc `{other}` (expected USER.md, MEMORY.md, PROJECT_MEMORY.md, or ZENKO.md)"
        ))),
    }
}

#[async_trait]
impl Tool for MemoryTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Memory
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("action").and_then(Value::as_str) {
            Some(
                "search" | "list" | "list_entries" | "read_snapshot" | "history" | "get_var"
                | "list_vars" | "browse" | "manifest" | "outcomes" | "retrieve" | "relations"
                | "mental_model" | "audit_faithfulness" | "faq_match" | "faq_list" | "profile"
                | "rewrite_query" | "branch_list" | "branch_diff" | "trace_causality",
            ) => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn spec(&self) -> ToolSpec {
        let kinds: Vec<&str> = MEMORY_KINDS.iter().map(|k| k.id).collect();
        let categories: Vec<&str> = zenko_core::MEMORY_CATEGORY_POLICY_TABLE
            .iter()
            .map(|p| p.category.as_str())
            .collect();
        let mut props = match json!({
            "action": {
                "type": "string",
                "enum": MEMORY_TOOL_ACTIONS
            },
            "id": { "type": "string", "description": "Memory entry ID (for update_entry / delete_entry)" },
            "uri": { "type": "string", "description": "Unified `zenko://...` (or `zenko://id/<stable_id>`) context URI (for `browse`, `manifest`, or `relations`, default `zenko://`)" },
            "tier": { "type": "string", "enum": ["l0", "l1", "l2"], "description": "Progressive tier for `browse` (`l0` abstract, `l1` overview default, `l2` full)" },
            "max_tokens": { "type": "integer", "description": format!("Token budget for `manifest` packing (default {CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS})") },
            "from_uri": { "type": "string", "description": "Source `zenko://...` URI (for `link` / `unlink`)" },
            "to_uri": { "type": "string", "description": "Target `zenko://...` URI (for `link` / `unlink`)" },
            "relation_kind": { "type": "string", "enum": ["derived_from", "implements", "cites", "supersedes", "contradicts", "applies_to", "extends", "derives", "related_to"], "description": "Typed cross-store relation kind (for `link` / `unlink`)" },
            "reason": { "type": "string", "description": "Concise explanation of why the relation edge exists (for `link`)" },
            "weight": { "type": "number", "description": "Optional relation boost weight 0.1..2.0 (for `link`)" },
            "retrieve_mode": { "type": "string", "enum": ["quick", "deep"], "description": "Retrieval depth for `retrieve` (`quick` fast L0 scan or `deep` L1 + 1-hop graph discovery)" },
            "key": { "type": "string", "description": "Session scratchpad variable name (for set_var / get_var / delete_var)" },
            "value": { "type": "string", "description": "Session scratchpad payload surviving Stage-B compaction (for set_var)" },
            "summary": { "type": "string", "description": "Optional 1-line description shown in post-compaction `<session_vars>` index (for set_var)" },
            "query": { "type": "string", "description": "Search query (for `search` / `retrieve` / `mental_model`) or optional focus topic (for `manifest`)" },
            "scope": { "type": "string", "description": "For `search`/`consolidate`/`mental_model`: project | global | all; for `retrieve`/`manifest`: optional `zenko://...` scope URI (default `zenko://`)" },
            "kind": { "type": "string", "enum": kinds },
            "category": { "type": "string", "enum": categories, "description": "Optional OpenViking typed memory lifecycle category (`event` immutable, `preference`/`profile` topic-supersede, `entity`/`case`/`pattern` additive merge)" },
            "title": { "type": "string" },
            "content": { "type": "string" },
            "salience": { "type": "number", "description": "Importance weight 0.1..3.0 (default 1.0)" }
        }) {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        if let Value::Object(extra) = json!({
            "claim_key": { "type": "string", "description": "Optional structured claim key (`subject::predicate::scope`) enabling guarded AGM bi-temporal belief revision & StateMem staleness cascade on `add_entry`" },
            "source_trust": { "type": "string", "enum": ["unverified", "agent_inferred", "internal_workspace", "human_spec", "verified_tool", "verified_test"], "description": "Optional epistemic authority level for structured `claim_key` writes on `add_entry`" },
            "poem_receipt_id": { "type": "string", "description": "Optional cryptographic PoEM `poem_...` execution receipt ID proving exit-0 verification when requesting `source_trust: \"verified_test\"`" },
            "valid_from": { "type": "string", "description": "Optional RFC3339 timestamp or `YYYY-MM-DD` when a structured claim became true (for `add_entry`)" },
            "as_of": { "type": "string", "description": "Optional RFC3339 timestamp or `YYYY-MM-DD` for bi-temporal point-in-time recall on `search`" },
            "min_score": { "type": "number", "description": "Optional hard post-rerank relevance threshold floor on `search`" },
            "show_forgotten": { "type": "boolean", "description": "When true on `search`, includes soft-forgotten memories" },
            "immutable": { "type": "boolean", "description": "Lock/unlock flag for `set_immutable`" },
            "forget_after": { "type": "string", "description": "Optional RFC3339 or `YYYY-MM-DD` scheduled expiry for `soft_forget`" },
            "source_ids": { "type": "array", "items": { "type": "string" }, "description": "Source memory IDs for provenance-discounted `derive`" },
            "question": { "type": "string", "description": "Canonical FAQ question (for `faq_upsert`)" },
            "variants": { "type": "array", "items": { "type": "string" }, "description": "Alternative phrasings (for `faq_upsert`)" },
            "answer": { "type": "string", "description": "Canonical verified FAQ answer (for `faq_upsert`)" },
            "verified": { "type": "boolean", "description": "Marks an FAQ eligible for direct-hit short-circuiting (default true)" },
            "recent_turns": { "type": "array", "items": { "type": "string" }, "description": "Recent conversation turns for zero-LLM `rewrite_query`" },
            "doc": { "type": "string", "enum": ["USER.md", "MEMORY.md", "PROJECT_MEMORY.md", "ZENKO.md"] },
            "mode": { "type": "string", "enum": CONCISE_MODES, "description": "English compression intensity for `compress_doc` (`lite`, `full` default, or `ultra`)" },
            "dry_run": { "type": "boolean", "description": "When true on `compress_doc` or `consolidate`, previews changes without mutating storage" },
            "old_text": { "type": "string", "description": "Exact unique substring to replace (for patch_doc)" },
            "new_text": { "type": "string", "description": "Replacement text (for patch_doc)" },
            "snapshot_id": { "type": "string", "description": "History snapshot ID (for rollback_doc)" },
            "path": { "type": "string", "description": "Readable local file or directory path to index under `zenko://resources/<slug>` (for `mount_resource`)" },
            "slug": { "type": "string", "description": "Resource mount slug (for `mount_resource` / `unmount_resource`)" },
            "notes": { "type": "array", "items": { "type": "string" }, "description": "Optional explicit durable takeaways to extract during `session_commit`" },
            "evidence": { "type": "array", "items": { "type": "string" }, "description": "Optional raw evidence snippets to verify `content` against during `audit_faithfulness`" },
            "force_refresh": { "type": "boolean", "description": "When true on `mental_model`, bypasses the standing O(1) cache and resynthesizes" },
            "limit": { "type": "integer", "description": "Max entries to return (default 10; for `mount_resource`: max files to index)" },
            "branch": { "type": "string", "description": "Named Git-style CoW memory branch (for `branch_fork`, `branch_diff`, `branch_merge`, `branch_cherry_pick`, `branch_delete`, or staging an isolated `add_entry`)" },
            "description": { "type": "string", "description": "Human-readable purpose for `branch_fork`" },
            "strategy": { "type": "string", "enum": ["agm_trust", "strict_conflict", "ours", "theirs"], "description": "Conflict-resolution strategy for 3-way `branch_merge` (default `agm_trust`)" },
            "selectors": { "type": "array", "items": { "type": "string" }, "description": "Slot keys, titles, claim_keys, or IDs to import in `branch_cherry_pick`" },
            "steps": { "type": "array", "items": { "type": "object" }, "description": "Optional explicit `AMA-Bench` trajectory steps `{step_idx, action, observation, state_reads, state_writes, succeeded, timestamp}` for `trace_causality` (defaults to current session events)" },
            "failed_step": { "type": "integer", "description": "Optional failed step index to diagnose backward in `trace_causality` (defaults to last failed step)" },
            "run_id": { "type": "string", "description": "Optional run label for `trace_causality`" },
            "max_depth": { "type": "integer", "description": format!("Maximum causal backward BFS depth for `trace_causality` (default {CAUSAL_TRACE_MAX_DEPTH})") }
        }) {
            props.extend(extra);
        }
        ToolSpec {
            name: TOOL_MEMORY.into(),
            description: "Manage long-term persistent memory (`search`, `add_entry`, `update_entry`, `delete_entry`, `consolidate`), standing `mental_model` briefs & `audit_faithfulness` critic, progressive `zenko://` context `manifest`/`retrieve`/`browse`, typed `relations`/`link`, external `mount_resource`, session scratchpad vars (`set_var`/`get_var`), and doc compression.".into(),
            parameters: json!({
                "type": "object",
                "properties": Value::Object(props),
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action`".into()))?;
        let action = match raw_action.trim() {
            "list" | "list_entries" => "search",
            "add" | "save" | "remember" | "store" | "create" => "add_entry",
            "update" | "edit" | "modify" => "update_entry",
            "delete" | "remove" | "forget" => "delete_entry",
            other => other,
        };
        let proj_scope = project_scope_for_workspace(&ctx.workspace_dir);

        match action {
            "search" => {
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(MEMORY_DEFAULT_SEARCH_LIMIT as u64)
                    .clamp(1, 30) as usize;
                let (scope_opt, include_global) = match args
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("current")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "global" => (None, false),
                    "project" => (Some(proj_scope.as_str()), false),
                    "all" => (None, true),
                    _ => (Some(proj_scope.as_str()), true),
                };
                let as_of_dt = match args.get("as_of").and_then(Value::as_str).map(str::trim) {
                    Some(raw) if !raw.is_empty() => Some(parse_bitemporal_timestamp(raw, true)?),
                    _ => None,
                };
                let min_score = args
                    .get("min_score")
                    .and_then(Value::as_f64)
                    .unwrap_or(zenko_core::MEMORY_DEFAULT_SCORE_THRESHOLD);
                let show_forgotten = args
                    .get("show_forgotten")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                // Direct-hit verified FAQ check (`QAnything`, <50µs, numeric-conflict-safe)
                let faq_hits = match (as_of_dt.is_none(), !query.trim().is_empty()) {
                    (true, true) => self.store.match_faq(query, scope_opt, 2).unwrap_or_default(),
                    _ => Vec::new(),
                };
                let direct_faq = faq_hits.iter().find(|f| f.direct_hit).cloned();
                let hits = match as_of_dt {
                    Some(ts) => self.store.search_memory_as_of(
                        query,
                        ts,
                        scope_opt,
                        include_global,
                        limit,
                    )?,
                    None => self.store.search_memory_hybrid_opts(
                        query,
                        scope_opt,
                        include_global,
                        Some(&ctx.workspace_dir),
                        limit,
                        min_score,
                        show_forgotten,
                    )?,
                };
                let abstention = assess_cousin_entity_abstention(query, &hits);
                if hits.is_empty() && direct_faq.is_none() {
                    return Ok(ToolOutput {
                        content: "No matching memory entries found.".into(),
                        is_error: false,
                        diff: None,
                        metadata: Some(json!({ "hits": [], "abstention": abstention })),
                    });
                }
                let mut parts: Vec<String> = Vec::new();
                if let Some(ref faq) = direct_faq {
                    parts.push(format!(
                        "[Verified FAQ Direct Hit | score={:.2}] Q: {}\nA: {}",
                        faq.score, faq.entry.question, faq.entry.answer
                    ));
                }
                if abstention.should_abstain
                    && let Some(ref reason) = abstention.reason
                {
                    parts.push(format!("[{reason}]"));
                }
                let text = hits
                    .iter()
                    .map(|h| {
                        let m = &h.entry;
                        let stale_note = match h.stale_paths.is_empty() {
                            true => String::new(),
                            false => format!(
                                " [stale-path: {} missing — verify before trusting]",
                                h.stale_paths.join(", ")
                            ),
                        };
                        let reverif_note = match m.needs_reverification {
                            true => " [needs_reverification: upstream dependency changed]",
                            false => "",
                        };
                        let imm_note = match m.immutable {
                            true => " [immutable]",
                            false => "",
                        };
                        let valid_note = match (as_of_dt.is_some(), m.valid_from, m.valid_until) {
                            (true, Some(vf), Some(vu)) => format!(
                                " [valid: {}..{}]",
                                vf.format("%Y-%m-%d"),
                                vu.format("%Y-%m-%d")
                            ),
                            (true, Some(vf), None) => {
                                format!(" [valid: {}..present]", vf.format("%Y-%m-%d"))
                            }
                            _ => String::new(),
                        };
                        let cite = m
                            .source_session_id
                            .as_deref()
                            .map(|s| format!(" (session={})", zenko_core::truncate_utf8_prefix(s, 12)))
                            .unwrap_or_default();
                        format!(
                            "- [id={}] [{}][{}]{} {}: {}{}{}{}{}",
                            m.id, m.scope, m.kind, imm_note, m.title, m.content, cite, valid_note, reverif_note, stale_note
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if !text.is_empty() {
                    parts.push(text);
                }
                Ok(ToolOutput {
                    content: parts.join("\n\n"),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "hits": hits,
                        "direct_faq": direct_faq,
                        "abstention": abstention
                    })),
                })
            }
            "add_entry" => {
                let title = args.get("title").and_then(Value::as_str).unwrap_or("Note");
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `content`".into()))?;
                let kind_raw = args
                    .get("category")
                    .or_else(|| args.get("kind"))
                    .and_then(Value::as_str)
                    .unwrap_or("project");
                let kind = MemoryKind::from_str_loose(kind_raw);
                let policy_kind = zenko_core::MemoryCategory::from_kind_or_category(kind_raw).as_str();
                let scope = match args.get("scope").and_then(Value::as_str).map(str::trim) {
                    Some("global") => MEMORY_SCOPE_GLOBAL.to_string(),
                    Some("project") => proj_scope,
                    Some(custom) if !custom.is_empty() => custom.to_string(),
                    _ => match kind {
                        MemoryKind::User | MemoryKind::Feedback => MEMORY_SCOPE_GLOBAL.to_string(),
                        _ => proj_scope,
                    },
                };
                if let Some(branch_name) = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let salience = args
                        .get("salience")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0)
                        .clamp(0.1, 3.0);
                    let trust = args
                        .get("source_trust")
                        .and_then(Value::as_str)
                        .map(SourceTrust::parse)
                        .unwrap_or(SourceTrust::AgentInferred);
                    let opinion = trust.default_opinion();
                    let claim_key = args
                        .get("claim_key")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    let rec = BranchMemoryRecord {
                        id: new_id(),
                        scope: scope.clone(),
                        kind: policy_kind.to_string(),
                        category: Some(policy_kind.to_string()),
                        title: title.to_string(),
                        content: content.to_string(),
                        salience,
                        claim_key,
                        belief: opinion.belief,
                        uncertainty: opinion.uncertainty,
                        immutable: args
                            .get("immutable")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        archived: false,
                        trust,
                        updated_at: Utc::now(),
                    };
                    let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                    let mut reg = MemoryBranchRegistry::load_or_default(&b_path);
                    let slot = rec.slot_key();
                    reg.upsert_on_branch(branch_name, rec.clone())?;
                    reg.save_atomic(&b_path)?;
                    return Ok(ToolOutput {
                        content: format!(
                            "Staged memory `{title}` [{slot}] on isolated branch `{branch_name}` (live SQLite untouched)."
                        ),
                        is_error: false,
                        diff: None,
                        metadata: serde_json::to_value(&rec).ok(),
                    });
                }
                let salience = args.get("salience").and_then(Value::as_f64).unwrap_or(1.0);
                let secrets = self.known_secrets();

                if let Some(claim_key) = args
                    .get("claim_key")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let source_trust = args
                        .get("source_trust")
                        .and_then(Value::as_str)
                        .map(SourceTrust::parse)
                        .unwrap_or(SourceTrust::AgentInferred);
                    let valid_from = match args
                        .get("valid_from")
                        .and_then(Value::as_str)
                        .map(str::trim)
                    {
                        Some(raw) if !raw.is_empty() => {
                            Some(parse_bitemporal_timestamp(raw, false)?)
                        }
                        _ => None,
                    };
                    let poem_receipt_id = args
                        .get("poem_receipt_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let (entry, decision, cascaded, receipt_verified) =
                        self.store.upsert_structured_claim_with_receipt(
                            &scope,
                            policy_kind,
                            claim_key,
                            title,
                            content,
                            salience,
                            source_trust,
                            poem_receipt_id,
                            valid_from,
                            Some(&ctx.session_id),
                            &secrets,
                        )?;
                    let poem_note = match (source_trust == SourceTrust::VerifiedTest, receipt_verified) {
                        (true, false) => " [PoEM: unbacked verified_test downgraded to agent_inferred]",
                        (true, true) => " [PoEM: receipt verified]",
                        _ => "",
                    };
                    let mem_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", entry.id);
                    let _ = self.store.ensure_stable_id_for_uri(&mem_uri);
                    if !ctx.session_id.trim().is_empty()
                        && self.store.get_session(&ctx.session_id).ok().flatten().is_some()
                    {
                        let _ = self.store.upsert_context_relation(
                            &mem_uri,
                            &format!("{CONTEXT_URI_SCHEME}sessions/{}", ctx.session_id),
                            ContextRelationKind::DerivedFrom,
                            "Recorded structured claim during active session",
                            None,
                        );
                    }
                    return Ok(ToolOutput {
                        content: format!(
                            "Structured claim {} ({}, belief={:.2}, uncertainty={:.2}, cascaded_stale={}){}: {}.",
                            entry.id,
                            decision.as_str(),
                            entry.belief,
                            entry.uncertainty,
                            cascaded,
                            poem_note,
                            entry.title
                        ),
                        is_error: false,
                        diff: None,
                        metadata: Some(json!({
                            "entry": entry,
                            "decision": decision.as_str(),
                            "cascaded_stale": cascaded,
                            "poem_receipt_verified": receipt_verified,
                        })),
                    });
                }

                let res = self.store.upsert_memory_dedup_with_secrets(
                    &scope,
                    policy_kind,
                    title,
                    content,
                    salience,
                    Some(&ctx.session_id),
                    None,
                    true,
                    &secrets,
                )?;
                let mem_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", res.entry.id);
                let _ = self.store.ensure_stable_id_for_uri(&mem_uri);
                if !ctx.session_id.trim().is_empty()
                    && self.store.get_session(&ctx.session_id).ok().flatten().is_some()
                {
                    let _ = self.store.upsert_context_relation(
                        &mem_uri,
                        &format!("{CONTEXT_URI_SCHEME}sessions/{}", ctx.session_id),
                        ContextRelationKind::DerivedFrom,
                        "Recorded during active session",
                        None,
                    );
                }
                let cat_label = res
                    .entry
                    .category
                    .as_deref()
                    .unwrap_or(&res.entry.kind);
                let verb = match res.verdict {
                    MemoryDedupVerdict::Merge => format!(
                        "Merged with existing entry {} (category={}, similarity={:.0}%, scope={})",
                        res.entry.id,
                        cat_label,
                        res.similarity * 100.0,
                        res.entry.scope
                    ),
                    MemoryDedupVerdict::Skip => format!(
                        "Skipped near-exact duplicate of entry {} (category={}, similarity={:.0}%, scope={})",
                        res.entry.id,
                        cat_label,
                        res.similarity * 100.0,
                        res.entry.scope
                    ),
                    MemoryDedupVerdict::Supersede => format!(
                        "Superseded prior entry {} with {} (category={}, scope={})",
                        res.superseded_id.as_deref().unwrap_or("previous"),
                        res.entry.id,
                        cat_label,
                        res.entry.scope
                    ),
                    MemoryDedupVerdict::Create => format!(
                        "Saved memory entry {} (scope={}, kind={}, category={})",
                        res.entry.id,
                        res.entry.scope,
                        res.entry.kind,
                        cat_label
                    ),
                };
                Ok(ToolOutput {
                    content: format!("{verb}: {}.", res.entry.title),
                    is_error: false,
                    diff: None,
                    metadata: Some(serde_json::to_value(&res).unwrap_or(Value::Null)),
                })
            }
            "update_entry" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `id`".into()))?;
                let scope_opt = args.get("scope").and_then(Value::as_str).map(|s| match s.trim() {
                    "project" => proj_scope.as_str(),
                    other => other,
                });
                let secrets = self.known_secrets();
                let updated = self.store.update_memory_with_secrets(
                    id,
                    args.get("title").and_then(Value::as_str),
                    args.get("content").and_then(Value::as_str),
                    args.get("kind").and_then(Value::as_str),
                    args.get("salience").and_then(Value::as_f64),
                    scope_opt,
                    &secrets,
                )?;
                match updated {
                    Some(entry) => Ok(ToolOutput {
                        content: format!("Updated memory entry {} ({}).", entry.id, entry.title),
                        is_error: false,
                        diff: None,
                        metadata: Some(serde_json::to_value(&entry).unwrap_or(Value::Null)),
                    }),
                    None => Ok(ToolOutput::err(format!("Memory entry `{id}` not found."))),
                }
            }
            "delete_entry" => {
                // Single-ID delete (backward compatible) OR Cascade Semantic Forget by `query`/`topic`
                // with suppression tombstone + SHA-256 erasure receipt.
                if let Some(id) = args.get("id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    let deleted = self.store.delete_memory(id)?;
                    return Ok(match deleted {
                        true => ToolOutput::ok(format!("Deleted memory entry `{id}`.")),
                        false => ToolOutput::err(format!("Memory entry `{id}` not found.")),
                    });
                }
                let query = args
                    .get("query")
                    .or_else(|| args.get("topic"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool(
                            "missing `id` (single delete) or `query` (cascade semantic forget)".into(),
                        )
                    })?;
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(20)
                    .clamp(1, 50) as usize;
                let hits = self.store.search_memory_hybrid(
                    query,
                    Some(proj_scope.as_str()),
                    true,
                    Some(&ctx.workspace_dir),
                    limit,
                )?;
                let mut matched_ids: Vec<String> = Vec::new();
                let mut matched_titles: Vec<String> = Vec::new();
                for h in &hits {
                    if h.entry.kind == zenko_core::MEMORY_KIND_SUPPRESSION_TOMBSTONE {
                        continue;
                    }
                    matched_ids.push(h.entry.id.clone());
                    matched_titles.push(format!("`{}` ({})", h.entry.id, h.entry.title));
                }
                if dry_run {
                    return Ok(ToolOutput {
                        content: format!(
                            "Cascade forget dry-run for `{query}`: would erase {} memory entry(s) and record a suppression tombstone.\nMatches: {}",
                            matched_ids.len(),
                            match matched_titles.is_empty() {
                                true => "none".to_string(),
                                false => matched_titles.join(", "),
                            }
                        ),
                        is_error: false,
                        diff: None,
                        metadata: Some(json!({
                            "dry_run": true,
                            "query": query,
                            "matched_ids": matched_ids,
                        })),
                    });
                }

                let mut deleted_count = 0usize;
                for mid in &matched_ids {
                    if self.store.delete_memory(mid).unwrap_or(false) {
                        deleted_count += 1;
                    }
                }
                // Also scrub matching session scratchpad vars containing the forgotten topic.
                let lower_q = query.to_ascii_lowercase();
                let mut scrubbed_vars = 0usize;
                if let Ok(vars) = self.store.list_session_vars(&ctx.session_id) {
                    for v in vars {
                        if v.key.to_ascii_lowercase().contains(&lower_q)
                            || v.value.to_ascii_lowercase().contains(&lower_q)
                        {
                            let _ = self.store.delete_session_var(&ctx.session_id, &v.key);
                            scrubbed_vars += 1;
                        }
                    }
                }
                // Record a lightweight suppression tombstone so future Dream/consolidation runs
                // do not re-extract the forgotten topic.
                use sha2::Digest as _;
                let mut receipt_hasher = sha2::Sha256::new();
                receipt_hasher.update(query.as_bytes());
                for mid in &matched_ids {
                    receipt_hasher.update(b"|");
                    receipt_hasher.update(mid.as_bytes());
                }
                let receipt_hex = hex::encode(receipt_hasher.finalize());
                let receipt_short = receipt_hex.get(..16).unwrap_or(&receipt_hex);
                let secrets = self.known_secrets();
                let _ = self.store.upsert_memory_dedup_with_secrets(
                    &proj_scope,
                    zenko_core::MEMORY_KIND_SUPPRESSION_TOMBSTONE,
                    &format!("Suppressed forgotten topic ({receipt_short})"),
                    &format!(
                        "User/agent explicitly {}{query}` (deleted {deleted_count} entries, {scrubbed_vars} session vars; receipt `{receipt_short}`). Do not re-extract or re-persist this topic during Dream consolidation.",
                        zenko_core::TOMBSTONE_TOPIC_PREFIX
                    ),
                    0.1,
                    Some(&ctx.session_id),
                    None,
                    true,
                    &secrets,
                );
                Ok(ToolOutput {
                    content: format!(
                        "Cascade semantic forget complete for `{query}`: deleted {deleted_count} memory entry(s), scrubbed {scrubbed_vars} session var(s), recorded suppression tombstone (receipt `{receipt_short}`)."
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "action": "cascade_forget",
                        "query": query,
                        "deleted_entries": deleted_count,
                        "scrubbed_session_vars": scrubbed_vars,
                        "erasure_receipt": receipt_hex,
                    })),
                })
            }
            "patch_doc" => {
                let doc = resolve_target_doc(action, &args)?;
                let old_text = args
                    .get("old_text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `old_text`".into()))?;
                let new_text = args
                    .get("new_text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `new_text`".into()))?;
                let secrets = self.known_secrets();
                let mgr = self.scoped_snapshots(ctx);
                let (diff, snap) =
                    mgr.patch_doc_with_secrets(doc, old_text, new_text, "patch", &secrets)?;
                let snap_note = snap
                    .as_ref()
                    .map(|s| format!(" (rollback snapshot: `{}`)", s.id))
                    .unwrap_or_default();
                Ok(ToolOutput {
                    content: format!("Patched {doc}{snap_note}."),
                    is_error: false,
                    diff: Some(diff),
                    metadata: Some(json!({ "doc": doc, "snapshot": snap })),
                })
            }
            "append_doc" | "append_user" | "append_memory" => {
                let doc = resolve_target_doc(action, &args)?;
                let content = args
                    .get("content")
                    .or_else(|| args.get("text"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `content`".into()))?;
                let secrets = self.known_secrets();
                let mgr = self.scoped_snapshots(ctx);
                let (diff, snap, added) =
                    mgr.append_doc_guarded_with_secrets(doc, content, "append", &secrets)?;
                match added {
                    true => {
                        let snap_note = snap
                            .as_ref()
                            .map(|s| format!(" (rollback snapshot: `{}`)", s.id))
                            .unwrap_or_default();
                        Ok(ToolOutput {
                            content: format!("Updated {doc}{snap_note}."),
                            is_error: false,
                            diff: Some(diff),
                            metadata: Some(json!({ "doc": doc, "snapshot": snap })),
                        })
                    }
                    false => Ok(ToolOutput::ok(format!(
                        "Skipped duplicate note already present in {doc}."
                    ))),
                }
            }
            "compress_doc" => {
                let doc = resolve_target_doc(action, &args)?;
                let mode = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(ConciseMode::parse)
                    .unwrap_or(ConciseMode::Full);
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let report = self.scoped_snapshots(ctx).compress_doc(doc, mode, dry_run)?;
                let backup = report
                    .backup_snapshot_id
                    .as_deref()
                    .map(|id| format!(" · rollback snapshot `{id}`"))
                    .unwrap_or_default();
                let verb = match report.dry_run {
                    true => "Dry-run compressed",
                    false => "Compressed",
                };
                Ok(ToolOutput {
                    content: format!(
                        "{verb} {} [mode={}]: {} -> {} bytes (-{:.1}%, ~{} tok saved; {} headings & {} code blocks preserved verbatim){backup}\nPreview:\n{}",
                        report.doc_name,
                        report.mode.as_str(),
                        report.original_bytes,
                        report.compressed_bytes,
                        report.savings_pct,
                        report.tokens_saved,
                        report.headings_preserved,
                        report.code_blocks_preserved,
                        report.preview,
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "read_snapshot" => {
                let snap = self.scoped_snapshots(ctx).load_snapshot()?;
                Ok(ToolOutput::ok(format!(
                    "=== USER.md ===\n{}\n\n=== MEMORY.md ===\n{}\n\n=== PROJECT_MEMORY.md ===\n{}",
                    snap.user_md, snap.memory_md, snap.project_memory_md
                )))
            }
            "history" => {
                let doc_filter = args.get("doc").and_then(Value::as_str);
                let items = self.scoped_snapshots(ctx).list_doc_history(doc_filter)?;
                if items.is_empty() {
                    return Ok(ToolOutput::ok("No doc rollback snapshots recorded yet."));
                }
                let text = items
                    .iter()
                    .map(|s| {
                        format!(
                            "- `{}` · {} ({}) · {}B · {}",
                            s.id,
                            s.doc_name,
                            s.reason,
                            s.bytes,
                            s.created_at.format("%Y-%m-%d %H:%M:%S UTC")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: text,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "snapshots": items })),
                })
            }
            "rollback_doc" => {
                let sid = args
                    .get("snapshot_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `snapshot_id`".into()))?;
                let (doc_name, diff) = self.scoped_snapshots(ctx).rollback_doc(sid)?;
                Ok(ToolOutput::ok_with_diff(
                    format!("Rolled back {doc_name} to snapshot `{sid}`."),
                    diff,
                ))
            }
            "set_var" => {
                let key = args
                    .get("key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`set_var` requires `key`".into()))?;
                let value = args
                    .get("value")
                    .or_else(|| args.get("content"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`set_var` requires `value`".into()))?;
                let summary = args.get("summary").and_then(Value::as_str);
                let secrets = self.known_secrets();
                let entry = self.store.upsert_session_var_with_secrets(
                    &ctx.session_id,
                    key,
                    value,
                    summary,
                    &secrets,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Stored session var `{}` ({}B) — survives compaction; retrieve anytime via `memory_tool(action=\"get_var\", key=\"{}\")`.",
                        entry.key, entry.byte_len, entry.key
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "var": entry })),
                })
            }
            "get_var" => {
                let key = args
                    .get("key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`get_var` requires `key`".into()))?;
                match self.store.get_session_var(&ctx.session_id, key)? {
                    Some(entry) => Ok(ToolOutput {
                        content: format!(
                            "Session var `{}` ({}B):\n{}",
                            entry.key, entry.byte_len, entry.value
                        ),
                        is_error: false,
                        diff: None,
                        metadata: Some(json!({ "var": entry })),
                    }),
                    None => Ok(ToolOutput::ok(format!(
                        "Session var `{key}` not found in this session."
                    ))),
                }
            }
            "list_vars" => {
                let vars = self.store.list_session_vars(&ctx.session_id)?;
                if vars.is_empty() {
                    return Ok(ToolOutput::ok("No session scratchpad variables stored."));
                }
                let lines = vars
                    .iter()
                    .map(|v| format!("- `{}` ({}B): {}", v.key, v.byte_len, v.summary))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: format!("Session vars ({}):\n{lines}", vars.len()),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "vars": vars })),
                })
            }
            "delete_var" => {
                let key = args
                    .get("key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`delete_var` requires `key`".into()))?;
                let deleted = self.store.delete_session_var(&ctx.session_id, key)?;
                Ok(ToolOutput::ok(match deleted {
                    true => format!("Deleted session var `{key}`."),
                    false => format!("Session var `{key}` not found."),
                }))
            }
            "manifest" => {
                let scope_uri = args
                    .get("scope")
                    .or_else(|| args.get("uri"))
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let focus = args
                    .get("query")
                    .or_else(|| args.get("focus"))
                    .and_then(Value::as_str);
                let max_tokens = args
                    .get("max_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS as u64)
                    as usize;
                let mgr = self.scoped_snapshots(ctx);
                let cfg = self.skills_config_snapshot();
                let manifest = build_context_manifest(
                    &self.store,
                    &mgr,
                    &cfg,
                    scope_uri,
                    focus,
                    max_tokens,
                )?;
                Ok(ToolOutput {
                    content: manifest.rendered.clone(),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&manifest).ok(),
                })
            }
            "outcomes" => {
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(zenko_core::CONTEXT_OUTCOME_DEFAULT_LIMIT as u64)
                    as usize;
                let outcomes = self.store.list_context_outcomes(limit)?;
                let mut out = format!("Recorded context outcomes ({}):\n", outcomes.len());
                for o in &outcomes {
                    out.push_str(&format!(
                        "- `{}` utility={:.2}x (recalls={}, succeeded={}, friction={}, errors={})\n",
                        o.uri,
                        o.utility_score,
                        o.recalls,
                        o.turns_succeeded,
                        o.turns_with_friction,
                        o.total_tool_errors
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "outcomes": outcomes })),
                })
            }
            "browse" => {
                let uri = args
                    .get("uri")
                    .or_else(|| args.get("scope"))
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let tier = args
                    .get("tier")
                    .and_then(Value::as_str)
                    .and_then(ContextTier::parse)
                    .unwrap_or(ContextTier::L1);
                let mgr = self.scoped_snapshots(ctx);
                let cfg = self.skills_config_snapshot();
                let node = resolve_context_uri(&self.store, &mgr, &cfg, uri, tier)?;
                Ok(ToolOutput {
                    content: format!(
                        "URI: {}\nTier: {} (~{} tok)\n\n{}",
                        node.uri,
                        node.tier.as_str(),
                        node.token_estimate,
                        node.body
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&node).ok(),
                })
            }
            "retrieve" => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`retrieve` requires `query`".into()))?;
                let scope_uri = args
                    .get("scope")
                    .or_else(|| args.get("uri"))
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let mode = args
                    .get("retrieve_mode")
                    .or_else(|| args.get("mode"))
                    .and_then(Value::as_str)
                    .map(ContextRetrieveMode::parse)
                    .unwrap_or(ContextRetrieveMode::Quick);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_RETRIEVE_DEFAULT_LIMIT as u64) as usize;
                let mgr = self.scoped_snapshots(ctx);
                let cfg = self.skills_config_snapshot();
                let res =
                    hierarchical_retrieve(&self.store, &mgr, &cfg, query, scope_uri, mode, limit)?;
                let mut out = format!(
                    "Hierarchical retrieval (`{}` | mode={} | alpha={:.2} | {}ms) — {} hit(s):\n",
                    res.scope_uri,
                    res.mode.as_str(),
                    res.alpha,
                    res.elapsed_ms,
                    res.hits.len()
                );
                match res.hits.is_empty() {
                    true => out.push_str("(no matching context hits)\n"),
                    false => {
                        for h in &res.hits {
                            let boost_note = match h.relation_boost > 0.0 {
                                true => format!(" +rel:{:.2}", h.relation_boost),
                                false => String::new(),
                            };
                            out.push_str(&format!(
                                "- `{}` ({:.2}{boost_note}, via {}) [{}]: {}\n",
                                h.uri, h.final_score, h.matched_via, h.tier.as_str(), h.snippet
                            ));
                        }
                    }
                }
                if !res.typed_queries.is_empty() {
                    let tqs: Vec<String> = res
                        .typed_queries
                        .iter()
                        .map(|q| format!("{}({:.2})", q.kind.as_str(), q.weight))
                        .collect();
                    out.push_str(&format!("\nTypedQueries: {}\n", tqs.join(", ")));
                }
                if !res.trajectory.is_empty() {
                    let steps: Vec<String> = res
                        .trajectory
                        .iter()
                        .map(|t| {
                            format!(
                                "{}({:.2},{} items)",
                                t.scope_uri, t.propagated_score, t.children_scored
                            )
                        })
                        .collect();
                    out.push_str(&format!("\nTrajectory: {}\n", steps.join(" -> ")));
                }
                if !res.pruned_scopes.is_empty() {
                    out.push_str(&format!("Pruned: {}\n", res.pruned_scopes.join(", ")));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&res).ok(),
                })
            }
            "relations" => {
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_RELATION_MAX_PER_URI as u64) as usize;
                let rels = match args.get("uri").and_then(Value::as_str).map(str::trim) {
                    Some(u) if !u.is_empty() => self.store.list_context_relations_for_uri(u, limit)?,
                    _ => self.store.list_recent_context_relations(limit)?,
                };
                if rels.is_empty() {
                    return Ok(ToolOutput::ok("No cross-store context relations found."));
                }
                let lines = rels
                    .iter()
                    .map(|r| {
                        format!(
                            "- `{}` --[{} w={:.2}]--> `{}`{}",
                            r.from_uri,
                            r.kind.as_str(),
                            r.weight,
                            r.to_uri,
                            match r.reason.is_empty() {
                                true => String::new(),
                                false => format!(" ({})", r.reason),
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: format!("Context relations ({}):\n{lines}", rels.len()),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "relations": rels })),
                })
            }
            "link" => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`link` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`link` requires `to_uri`".into()))?;
                let kind = args
                    .get("relation_kind")
                    .or_else(|| args.get("kind"))
                    .and_then(Value::as_str)
                    .map(ContextRelationKind::parse)
                    .unwrap_or(ContextRelationKind::RelatedTo);
                let reason = args.get("reason").and_then(Value::as_str).unwrap_or("");
                let weight = args.get("weight").and_then(Value::as_f64);
                let rel = self
                    .store
                    .upsert_context_relation(from_uri, to_uri, kind, reason, weight)?;
                Ok(ToolOutput {
                    content: format!(
                        "Linked `{}` --[{} w={:.2}]--> `{}`.",
                        rel.from_uri,
                        rel.kind.as_str(),
                        rel.weight,
                        rel.to_uri
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&rel).ok(),
                })
            }
            "unlink" => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`unlink` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`unlink` requires `to_uri`".into()))?;
                let kind = args
                    .get("relation_kind")
                    .or_else(|| args.get("kind"))
                    .and_then(Value::as_str)
                    .map(ContextRelationKind::parse);
                let removed = self.store.delete_context_relation(from_uri, to_uri, kind)?;
                Ok(ToolOutput::ok(match removed {
                    true => format!("Removed context relation `{from_uri}` -> `{to_uri}`."),
                    false => format!("No matching context relation `{from_uri}` -> `{to_uri}`."),
                }))
            }
            "consolidate" => {
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (scope_opt, include_global) = match args
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("current")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "global" => (None, false),
                    "project" => (Some(proj_scope.as_str()), false),
                    "all" => (None, true),
                    _ => (Some(proj_scope.as_str()), true),
                };
                let report =
                    self.store
                        .consolidate_memories_in_place(scope_opt, include_global, dry_run)?;
                let verb = match report.dry_run {
                    true => "Dry-run consolidated",
                    false => "Consolidated",
                };
                let summary = format!(
                    "{verb} memories [scope={}]: scanned {}, {} cluster(s), {} merged, {} archived.",
                    report.scope,
                    report.scanned,
                    report.clusters_found,
                    report.entries_merged,
                    report.entries_archived
                );
                Ok(ToolOutput {
                    content: summary,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "mount_resource" => {
                let raw_path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`mount_resource` requires `path`".into()))?;
                let resolved = crate::jail::resolve_readable_path_for_session(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &ctx.data_dir,
                    &ctx.session_id,
                    raw_path,
                    true,
                )?;
                let derived_slug = resolved
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("resource")
                    .to_string();
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&derived_slug);
                let clean_slug = sanitize_resource_slug(slug)?;
                let title = args.get("title").and_then(Value::as_str);
                let max_files = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_RESOURCE_MAX_FILES as u64) as usize;
                let secrets = self.known_secrets();
                let mounted = mount_resource_tree(
                    &self.store,
                    &clean_slug,
                    title,
                    &resolved,
                    max_files,
                    &secrets,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Mounted `{}` at `{}resources/{}` ({} files, {} bytes).\nL0: {}",
                        mounted.title,
                        CONTEXT_URI_SCHEME,
                        mounted.slug,
                        mounted.file_count,
                        mounted.total_bytes,
                        mounted.l0_abstract
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&mounted).ok(),
                })
            }
            "unmount_resource" => {
                let slug = args
                    .get("slug")
                    .or_else(|| args.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`unmount_resource` requires `slug`".into()))?;
                let removed = self.store.remove_mounted_resource(slug)?;
                Ok(ToolOutput::ok(match removed {
                    true => format!(
                        "Unmounted resource `{}resources/{}` and cleared its cached L0/L1 tree.",
                        CONTEXT_URI_SCHEME,
                        slug.trim().to_ascii_lowercase()
                    ),
                    false => format!("Mounted resource `{slug}` not found."),
                }))
            }
            "session_commit" => {
                let target_session = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&ctx.session_id);
                let scope = match args.get("scope").and_then(Value::as_str).map(str::trim) {
                    Some("global") => MEMORY_SCOPE_GLOBAL.to_string(),
                    Some("project") => proj_scope,
                    Some(custom) if !custom.is_empty() => custom.to_string(),
                    _ => proj_scope,
                };
                let notes: Vec<String> = args
                    .get("notes")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let secrets = self.known_secrets();
                let report = commit_session_window(
                    &self.store,
                    target_session,
                    &scope,
                    &notes,
                    &secrets,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Committed session archive `{}` ({} events archived; memories: {} created, {} merged, {} superseded).\nL0: {}",
                        report.archive_uri,
                        report.events_archived,
                        report.memories_created,
                        report.memories_merged,
                        report.memories_superseded,
                        report.l0_abstract
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "mental_model" => {
                let topic = args
                    .get("query")
                    .or_else(|| args.get("title"))
                    .or_else(|| args.get("key"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`mental_model` requires `query` (or `title`/`key`)".into())
                    })?;
                let force_refresh = args
                    .get("force_refresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (scope_opt, include_global) = match args
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("current")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "global" => (None, false),
                    "project" => (Some(proj_scope.as_str()), false),
                    "all" => (None, true),
                    _ => (Some(proj_scope.as_str()), true),
                };
                let model = get_or_refresh_mental_model(
                    &self.store,
                    scope_opt,
                    include_global,
                    Some(&ctx.workspace_dir),
                    topic,
                    force_refresh,
                )?;
                let mode_tag = match model.cache_hit {
                    true => "O(1) cached",
                    false => "freshly synthesized",
                };
                Ok(ToolOutput {
                    content: format!(
                        "{} [{} | {} sources | faithfulness={:.0}%]\n\n{}",
                        model.title,
                        mode_tag,
                        model.source_uris.len(),
                        model.faithfulness_score * 100.0,
                        model.summary
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&model).ok(),
                })
            }
            "audit_faithfulness" => {
                let candidate = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`audit_faithfulness` requires `content`".into())
                    })?;
                let explicit_ev: Vec<String> = args
                    .get("evidence")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let owned_evidence: Vec<String> = match explicit_ev.is_empty() {
                    false => explicit_ev,
                    true => {
                        let q = args
                            .get("query")
                            .and_then(Value::as_str)
                            .unwrap_or(candidate);
                        self.store
                            .search_memory_hybrid(
                                q,
                                Some(proj_scope.as_str()),
                                true,
                                Some(&ctx.workspace_dir),
                                12,
                            )?
                            .into_iter()
                            .map(|h| format!("{} {}", h.entry.title, h.entry.content))
                            .collect()
                    }
                };
                let ev_refs: Vec<&str> = owned_evidence.iter().map(String::as_str).collect();
                let report = audit_claim_faithfulness(candidate, &ev_refs);
                let status = match report.passed {
                    true => "PASS",
                    false => "FAIL",
                };
                let mut text = format!(
                    "Faithfulness Critic: {status} ({}/{} claims supported, score={:.0}%)",
                    report.supported_claims,
                    report.total_claims,
                    report.overall_score * 100.0
                );
                if !report.numeric_mismatches.is_empty() {
                    text.push_str(&format!(
                        "\nUngrounded numbers/versions: {}",
                        report.numeric_mismatches.join(", ")
                    ));
                }
                if !report.unsupported_claims.is_empty() {
                    text.push_str("\nUnsupported claims:\n- ");
                    text.push_str(&report.unsupported_claims.join("\n- "));
                }
                Ok(ToolOutput {
                    content: text,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "extend" => {
                let target_id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`extend` requires target memory `id`".into()))?;
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`extend` requires `content`".into()))?;
                let title = args.get("title").and_then(Value::as_str);
                let salience = args.get("salience").and_then(Value::as_f64).unwrap_or(1.0);
                let secrets = self.known_secrets();
                let entry =
                    self.store
                        .extend_memory(target_id, title, content, salience, &secrets)?;
                Ok(ToolOutput {
                    content: format!(
                        "Extended memory `{target_id}` non-destructively via `{}` ({}).",
                        entry.id, entry.title
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&entry).ok(),
                })
            }
            "derive" => {
                let source_ids: Vec<String> = args
                    .get("source_ids")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if source_ids.is_empty() {
                    return Err(ZenkoError::Tool("`derive` requires non-empty `source_ids`".into()));
                }
                let title = args.get("title").and_then(Value::as_str).unwrap_or("Derived Insight");
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`derive` requires `content`".into()))?;
                let scope = match args.get("scope").and_then(Value::as_str).map(str::trim) {
                    Some("global") => MEMORY_SCOPE_GLOBAL.to_string(),
                    Some("project") => proj_scope,
                    Some(custom) if !custom.is_empty() => custom.to_string(),
                    _ => String::new(),
                };
                let salience = args.get("salience").and_then(Value::as_f64).unwrap_or(0.95);
                let secrets = self.known_secrets();
                let entry = self.store.derive_memory(
                    &source_ids,
                    &scope,
                    title,
                    content,
                    salience,
                    &secrets,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Derived memory `{}` from {} source(s) (discounted belief={:.2}): {}.",
                        entry.id,
                        source_ids.len(),
                        entry.belief,
                        entry.title
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&entry).ok(),
                })
            }
            "soft_forget" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`soft_forget` requires `id`".into()))?;
                let reason = args.get("reason").and_then(Value::as_str);
                let forget_after = match args
                    .get("forget_after")
                    .and_then(Value::as_str)
                    .map(str::trim)
                {
                    Some(raw) if !raw.is_empty() => Some(parse_bitemporal_timestamp(raw, true)?),
                    _ => None,
                };
                let ok = self.store.soft_forget_memory(id, reason, forget_after)?;
                Ok(ToolOutput::ok(match ok {
                    true => format!("Soft-forgot memory `{id}` (auditable & reversible via `unforget`)."),
                    false => format!("Memory `{id}` not found."),
                }))
            }
            "unforget" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`unforget` requires `id`".into()))?;
                let ok = self.store.unforget_memory(id)?;
                Ok(ToolOutput::ok(match ok {
                    true => format!("Restored soft-forgotten memory `{id}`."),
                    false => format!("Memory `{id}` not found."),
                }))
            }
            "set_immutable" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`set_immutable` requires `id`".into()))?;
                let lock = args
                    .get("immutable")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let ok = self.store.set_memory_immutable(id, lock)?;
                Ok(ToolOutput::ok(match (ok, lock) {
                    (true, true) => format!("Locked memory `{id}` as `immutable`."),
                    (true, false) => format!("Unlocked `immutable` flag on memory `{id}`."),
                    (false, _) => format!("Memory `{id}` not found."),
                }))
            }
            "faq_upsert" => {
                let question = args
                    .get("question")
                    .or_else(|| args.get("title"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`faq_upsert` requires `question`".into()))?;
                let answer = args
                    .get("answer")
                    .or_else(|| args.get("content"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`faq_upsert` requires `answer`".into()))?;
                let variants: Vec<String> = args
                    .get("variants")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let verified = args.get("verified").and_then(Value::as_bool).unwrap_or(true);
                let scope = match args.get("scope").and_then(Value::as_str).map(str::trim) {
                    Some("global") => MEMORY_SCOPE_GLOBAL.to_string(),
                    Some(custom) if !custom.is_empty() && custom != "project" => custom.to_string(),
                    _ => proj_scope,
                };
                let secrets = self.known_secrets();
                let faq =
                    self.store
                        .upsert_faq(&scope, question, &variants, answer, verified, &secrets)?;
                Ok(ToolOutput {
                    content: format!(
                        "Saved FAQ `{}` [scope={}, verified={}]: {}",
                        faq.id, faq.scope, faq.verified, faq.question
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&faq).ok(),
                })
            }
            "faq_match" => {
                let query = args
                    .get("query")
                    .or_else(|| args.get("question"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
                let hits = self.store.match_faq(query, Some(proj_scope.as_str()), limit)?;
                if hits.is_empty() {
                    return Ok(ToolOutput::ok("No matching verified FAQs found."));
                }
                let lines = hits
                    .iter()
                    .map(|h| {
                        let tag = match h.direct_hit {
                            true => "DIRECT HIT",
                            false => "candidate",
                        };
                        format!(
                            "- [{tag} | score={:.2} | id={}] Q: {}\n  A: {}",
                            h.score, h.entry.id, h.entry.question, h.entry.answer
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: lines,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "hits": hits })),
                })
            }
            "faq_list" => {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(30) as usize;
                let faqs = self.store.list_faqs(Some(proj_scope.as_str()), limit)?;
                if faqs.is_empty() {
                    return Ok(ToolOutput::ok("No FAQs stored in this scope."));
                }
                let lines = faqs
                    .iter()
                    .map(|f| {
                        format!(
                            "- [id={} | hits={} | verified={}] {} -> {}",
                            f.id,
                            f.hit_count,
                            f.verified,
                            f.question,
                            zenko_core::compact_preview(&f.answer, 120)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: lines,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "faqs": faqs })),
                })
            }
            "faq_delete" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`faq_delete` requires `id`".into()))?;
                let ok = self.store.delete_faq(id)?;
                Ok(ToolOutput::ok(match ok {
                    true => format!("Deleted FAQ `{id}`."),
                    false => format!("FAQ `{id}` not found."),
                }))
            }
            "profile" => {
                let raw_scope = args
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("project")
                    .trim()
                    .to_ascii_lowercase();
                let scope_opt = match raw_scope.as_str() {
                    "global" | "all" => None,
                    "project" | "current" => Some(proj_scope.as_str()),
                    custom => Some(custom),
                };
                let prof = build_static_dynamic_profile(&self.store, scope_opt)?;
                let mut rendered = String::new();
                if !prof.rendered_static.is_empty() {
                    rendered.push_str(&prof.rendered_static);
                }
                if !prof.rendered_dynamic.is_empty() {
                    if !rendered.is_empty() {
                        rendered.push('\n');
                    }
                    rendered.push_str(&prof.rendered_dynamic);
                }
                if rendered.is_empty() {
                    rendered = "Static/Dynamic profile is empty for this scope.".into();
                }
                Ok(ToolOutput {
                    content: rendered,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&prof).ok(),
                })
            }
            "rewrite_query" => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`rewrite_query` requires `query`".into()))?;
                let turns: Vec<String> = args
                    .get("recent_turns")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let res = rewrite_followup_query(query, &turns, &[]);
                Ok(ToolOutput {
                    content: match res.was_rewritten {
                        true => format!(
                            "Rewritten query: `{}` (resolved: {})",
                            res.rewritten_query,
                            res.resolved_references.join(", ")
                        ),
                        false => format!("Query is already self-contained: `{}`", res.rewritten_query),
                    },
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&res).ok(),
                })
            }
            "branch_fork" => {
                let branch = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`branch_fork` requires `branch`".into()))?;
                let desc = args
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("Experimental memory branch");
                let live = self
                    .store
                    .list_memories_scoped(Some(&proj_scope), true, false, 500)?;
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let mut reg = MemoryBranchRegistry::load_or_default(&b_path);
                let info = reg.fork_branch(branch, &proj_scope, desc, &live)?;
                reg.save_atomic(&b_path)?;
                Ok(ToolOutput {
                    content: format!(
                        "Forked CoW memory branch `{}` ({} snapshotted record(s)) from `main`.",
                        info.name, info.record_count
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&info).ok(),
                })
            }
            "branch_list" => {
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let reg = MemoryBranchRegistry::load_or_default(&b_path);
                let branches = reg.list_branches();
                let text = match branches.is_empty() {
                    true => "No memory branches exist (active: `main`).".into(),
                    false => {
                        let mut lines = vec![format!("Memory Branches ({}):", branches.len())];
                        for b in &branches {
                            lines.push(format!(
                                "- `{}` ({} records, scope=`{}`): {}",
                                b.name, b.record_count, b.scope, b.description
                            ));
                        }
                        lines.join("\n")
                    }
                };
                Ok(ToolOutput {
                    content: text,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&branches).ok(),
                })
            }
            "branch_diff" => {
                let branch = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`branch_diff` requires `branch`".into()))?;
                let live = self
                    .store
                    .list_memories_scoped(Some(&proj_scope), true, false, 500)?;
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let reg = MemoryBranchRegistry::load_or_default(&b_path);
                let diff = reg.diff_against_live(branch, &live)?;
                Ok(ToolOutput {
                    content: diff.rendered.clone(),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&diff).ok(),
                })
            }
            "branch_merge" => {
                let branch = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`branch_merge` requires `branch`".into()))?;
                let strategy = args
                    .get("strategy")
                    .and_then(Value::as_str)
                    .map(MergeStrategy::parse)
                    .unwrap_or(MergeStrategy::AgmTrust);
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let live = self
                    .store
                    .list_memories_scoped(Some(&proj_scope), true, false, 500)?;
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let reg = MemoryBranchRegistry::load_or_default(&b_path);
                let report = reg.plan_merge_3way(branch, &live, strategy)?;
                if !dry_run {
                    let secrets = self.known_secrets();
                    for act in &report.actions {
                        match act {
                            BranchMergeAction::AddRecord { record } => {
                                let _ = self.store.upsert_memory_dedup_with_secrets(
                                    &record.scope,
                                    &record.kind,
                                    &record.title,
                                    &record.content,
                                    record.salience,
                                    Some(&ctx.session_id),
                                    None,
                                    false,
                                    &secrets,
                                );
                            }
                            BranchMergeAction::UpdateRecord {
                                target_id, record, ..
                            } => {
                                let _ = self.store.update_memory_with_secrets(
                                    target_id,
                                    Some(&record.title),
                                    Some(&record.content),
                                    Some(&record.kind),
                                    Some(record.salience),
                                    Some(&record.scope),
                                    &secrets,
                                );
                            }
                            BranchMergeAction::QuarantineDisputed { .. }
                            | BranchMergeAction::ProtectedImmutable { .. } => {}
                        }
                    }
                }
                let prefix = match dry_run {
                    true => "[dry-run] ",
                    false => "",
                };
                Ok(ToolOutput {
                    content: format!("{prefix}{}", report.rendered),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "branch_cherry_pick" => {
                let branch = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`branch_cherry_pick` requires `branch`".into())
                    })?;
                let selectors: Vec<String> = args
                    .get("selectors")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if selectors.is_empty() {
                    return Err(ZenkoError::Tool(
                        "`branch_cherry_pick` requires non-empty `selectors`".into(),
                    ));
                }
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let live = self
                    .store
                    .list_memories_scoped(Some(&proj_scope), true, false, 500)?;
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let reg = MemoryBranchRegistry::load_or_default(&b_path);
                let report = reg.plan_cherry_pick(branch, &selectors, &live)?;
                if !dry_run {
                    let secrets = self.known_secrets();
                    for record in &report.picked {
                        let _ = self.store.upsert_memory_dedup_with_secrets(
                            &record.scope,
                            &record.kind,
                            &record.title,
                            &record.content,
                            record.salience,
                            Some(&ctx.session_id),
                            None,
                            false,
                            &secrets,
                        );
                    }
                }
                Ok(ToolOutput {
                    content: report.rendered.clone(),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            "branch_delete" => {
                let branch = args
                    .get("branch")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`branch_delete` requires `branch`".into()))?;
                let b_path = ctx.data_dir.join(MEMORY_BRANCHES_FILE);
                let mut reg = MemoryBranchRegistry::load_or_default(&b_path);
                let deleted = reg.delete_branch(branch);
                if deleted {
                    reg.save_atomic(&b_path)?;
                }
                Ok(ToolOutput::ok(match deleted {
                    true => format!("Deleted memory branch `{branch}`."),
                    false => format!("Memory branch `{branch}` not found."),
                }))
            }
            "trace_causality" => {
                let run_id = args
                    .get("run_id")
                    .and_then(Value::as_str)
                    .unwrap_or(&ctx.session_id)
                    .to_string();
                let max_depth = args
                    .get("max_depth")
                    .and_then(Value::as_u64)
                    .unwrap_or(CAUSAL_TRACE_MAX_DEPTH as u64)
                    .clamp(1, CAUSAL_TRACE_MAX_DEPTH as u64) as usize;

                let steps: Vec<StateTrajectoryStep> = match args.get("steps") {
                    Some(val) => serde_json::from_value(val.clone()).map_err(|e| {
                        ZenkoError::Tool(format!("invalid `steps` trajectory payload: {e}"))
                    })?,
                    None => {
                        let events = self.store.get_active_branch(&ctx.session_id)?;
                        events
                            .iter()
                            .enumerate()
                            .map(|(idx, ev)| {
                                let txt = ev.content_json.to_string();
                                let keys = extract_step_state_keys(&txt);
                                let low = txt.to_ascii_lowercase();
                                let is_write = low.contains("write_file")
                                    || low.contains("hash_edit")
                                    || low.contains("apply_patch")
                                    || low.contains("updated")
                                    || low.contains("patched");
                                let is_err = ev
                                    .content_json
                                    .get("is_error")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false)
                                    || low.contains("error:")
                                    || low.contains("failed");
                                StateTrajectoryStep {
                                    step_idx: idx + 1,
                                    action: format!("{:?}", ev.kind),
                                    observation: txt.chars().take(240).collect(),
                                    state_reads: keys.clone(),
                                    state_writes: match is_write {
                                        true => keys,
                                        false => Vec::new(),
                                    },
                                    succeeded: !is_err,
                                    timestamp: ev.created_at.timestamp().max(0) as u64,
                                }
                            })
                            .collect()
                    }
                };

                let graph = build_state_dataflow_graph(&run_id, &steps);
                let failed_step = args
                    .get("failed_step")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .or_else(|| {
                        graph
                            .steps
                            .iter()
                            .rev()
                            .find(|s| !s.succeeded)
                            .map(|s| s.step_idx)
                    })
                    .or_else(|| graph.steps.last().map(|s| s.step_idx))
                    .unwrap_or(0);
                let report = trace_failure_root_cause(&graph, failed_step, max_depth);
                Ok(ToolOutput {
                    content: report.rendered.clone(),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            other => Ok(ToolOutput::err(format!(
                "Unknown memory action `{other}`. Valid actions: {}.",
                MEMORY_TOOL_ACTIONS.join(", ")
            ))),
        }
    }
}

/// Cross-session SQLite FTS5 BM25 recall tool (Hermes + Oh My Pi synthesis, zero LLM tokens).
pub struct SessionSearchTool {
    store: SqliteStore,
}

impl SessionSearchTool {
    pub fn new(store: SqliteStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for SessionSearchTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Memory
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_SESSION_SEARCH.into(),
            description: "Search across past Zenko conversation transcripts, tool results, brainstorms, plans, and compaction checkpoints using SQLite FTS5 BM25 (zero LLM tokens), or expand ±N surrounding turns around a matched `around_event_id`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Keywords or symbols to recall from past sessions" },
                    "around_event_id": { "type": "string", "description": "Optional event_id from a prior hit to expand ±window surrounding turns" },
                    "window": { "type": "integer", "description": "Turns before/after `around_event_id` (default 3, max 8)" },
                    "since": { "type": "string", "description": "Optional time window: e.g. '24h', '7d', '30d', or '2026-11-01'" },
                    "channel": { "type": "string", "enum": zenko_core::SESSION_SEARCH_CHANNELS, "description": "Optional channel filter" },
                    "workspace": { "type": "string", "enum": ["current", "all"], "description": "Scope to current git repo/workspace (default) or search all workspaces" },
                    "session_id": { "type": "string", "description": "Optional specific session ID to search inside" },
                    "role": { "type": "string", "enum": ["user", "assistant", "tool", "system"], "description": "Optional role filter" },
                    "limit": { "type": "integer", "description": "Max hits to return (default 8, max 25)" }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        // Hermes-style lineage context expansion around a specific matched event_id
        if let Some(anchor_id) = args
            .get("around_event_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let window = (args
                .get("window")
                .and_then(Value::as_u64)
                .unwrap_or(SESSION_CONTEXT_DEFAULT_WINDOW as u64) as usize)
                .clamp(1, SESSION_CONTEXT_MAX_WINDOW);
            let Some(win) = self.store.get_session_event_context(anchor_id, window)? else {
                return Ok(ToolOutput::ok(format!(
                    "No session event found for `around_event_id={anchor_id}`."
                )));
            };
            let lines = win
                .events
                .iter()
                .map(|t| {
                    let marker = match t.is_anchor {
                        true => ">>",
                        false => "  ",
                    };
                    format!(
                        "{marker} [{}][{}] ({}) {}",
                        t.role,
                        t.kind,
                        t.created_at.format("%Y-%m-%d %H:%M"),
                        t.text.replace('\n', " ")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(ToolOutput {
                content: format!(
                    "Context window for session `{}` ({}) around `{}`:\n{}",
                    win.session_id, win.session_title, win.anchor_event_id, lines
                ),
                is_error: false,
                diff: None,
                metadata: Some(json!({ "context": win })),
            });
        }

        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZenkoError::Tool("provide either `query` or `around_event_id`".into())
            })?;
        let since = args
            .get("since")
            .and_then(Value::as_str)
            .and_then(parse_since_window);
        let channel = args
            .get("channel")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let explicit_sid = args
            .get("session_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let role = args
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(SESSION_SEARCH_DEFAULT_LIMIT as u64)
            .clamp(1, SESSION_SEARCH_MAX_LIMIT as u64) as usize;
        let workspace_dir = match args
            .get("workspace")
            .and_then(Value::as_str)
            .unwrap_or("current")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "all" => None,
            _ => Some(resolve_git_root(&ctx.workspace_dir).display().to_string()),
        };

        let filter = SessionSearchFilter {
            query: query.to_string(),
            since,
            channel,
            workspace_dir,
            session_id: explicit_sid.clone(),
            exclude_session_id: match explicit_sid.is_some() {
                true => None,
                false => Some(ctx.session_id.clone()),
            },
            role,
            limit: Some(limit),
        };
        let hits = self.store.search_sessions_fts(&filter)?;
        if hits.is_empty() {
            return Ok(ToolOutput::ok(format!(
                "No past session events matched `{query}`."
            )));
        }
        let body = hits
            .iter()
            .map(|h| {
                format!(
                    "- event=`{}` session=`{}` ({}) [{}][{}] {} · {}",
                    h.event_id,
                    h.session_id,
                    h.session_title,
                    h.channel,
                    h.role,
                    h.created_at.format("%Y-%m-%d %H:%M"),
                    h.snippet.replace('\n', " ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        Ok(ToolOutput {
            content: format!("Matched {} past session event(s):\n{body}", hits.len()),
            is_error: false,
            diff: None,
            metadata: Some(json!({ "hits": hits })),
        })
    }
}

pub struct CronTool {
    store: SqliteStore,
    cron_notify: Arc<Notify>,
}

impl CronTool {
    pub fn new(store: SqliteStore, cron_notify: Arc<Notify>) -> Self {
        Self { store, cron_notify }
    }
}

#[async_trait]
impl Tool for CronTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Automation
    }

    fn is_available(&self, ctx: &zenko_core::ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("action").and_then(Value::as_str) {
            Some("list") => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_CRON.into(),
            description: "Full CRUD for 24/7 recurring cron jobs, heartbeats, and zero-token No-Agent script jobs (scripts run from `~/zenko_hub/scripts/`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "update", "toggle", "delete"] },
                    "id": { "type": "string", "description": "Cron job ID (for update, toggle, delete)" },
                    "name": { "type": "string" },
                    "cron_expr": { "type": "string", "description": "Standard 5-field cron expression e.g. '0 8 * * *'" },
                    "kind": { "type": "string", "enum": ["cron", "heartbeat", "script", "workflow"], "description": "`script` runs a file in ~/zenko_hub/scripts/ (0 tokens); `workflow` triggers `zenko://workflows/<workflow_slug>`" },
                    "prompt": { "type": "string", "description": "Task prompt (for cron/heartbeat), goal override (for workflow), or description (for script)" },
                    "script_path": { "type": "string", "description": "Script filename/subpath inside ~/zenko_hub/scripts/ (required when kind=script)" },
                    "workflow_slug": { "type": "string", "description": "Workflow slug under `zenko://workflows/` (required when kind=workflow)" },
                    "enabled": { "type": "boolean", "description": "Enable/pause toggle for update or toggle" },
                    "target_channel": { "type": "string", "enum": zenko_core::CRON_TARGET_CHANNELS, "description": "Delivery channel" }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        _ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action`".into()))?;

        match action {
            "list" => {
                let jobs = self.store.list_cron_jobs()?;
                if jobs.is_empty() {
                    return Ok(ToolOutput::ok("No scheduled jobs."));
                }
                let lines = jobs
                    .into_iter()
                    .map(|j| {
                        let script_tag = j
                            .script_path
                            .as_deref()
                            .map(|s| format!(" script=`{s}`"))
                            .unwrap_or_default();
                        format!(
                            "- [{}] {} ({}) expr=`{}`{} channel={} enabled={}",
                            j.id,
                            j.name,
                            j.kind.as_str(),
                            j.cron_expr,
                            script_tag,
                            j.target_channel,
                            j.enabled
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput::ok(lines))
            }
            "create" => {
                let name = args.get("name").and_then(Value::as_str).unwrap_or("Scheduled Task");
                let cron_expr = args
                    .get("cron_expr")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `cron_expr`".into()))?;
                let kind = CronKind::from_str_loose(
                    args.get("kind").and_then(Value::as_str).unwrap_or("cron"),
                );
                let script_path = args
                    .get("script_path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let workflow_slug = args
                    .get("workflow_slug")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let prompt = args
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if kind == CronKind::Script && script_path.is_none() {
                    return Ok(ToolOutput::err(
                        "kind=`script` requires `script_path` pointing to a script inside ~/zenko_hub/scripts/",
                    ));
                }
                if kind == CronKind::Workflow && workflow_slug.is_none() {
                    return Ok(ToolOutput::err(
                        "kind=`workflow` requires `workflow_slug` pointing to a `zenko://workflows/<slug>`",
                    ));
                }
                if matches!(kind, CronKind::Cron | CronKind::Heartbeat) && prompt.trim().is_empty() {
                    return Ok(ToolOutput::err("missing `prompt`"));
                }
                let target_channel = args
                    .get("target_channel")
                    .and_then(Value::as_str)
                    .unwrap_or("webui");

                let parsed = Cron::new(cron_expr)
                    .parse()
                    .map_err(|e| ZenkoError::Tool(format!("invalid cron expression: {e}")))?;
                let next = parsed.find_next_occurrence(&Utc::now(), false).ok();

                let job = CronJob {
                    id: new_id(),
                    name: name.to_string(),
                    cron_expr: cron_expr.to_string(),
                    kind,
                    prompt,
                    script_path,
                    workflow_slug,
                    target_channel: target_channel.to_string(),
                    target_chat_id: None,
                    target_thread_id: None,
                    enabled: args.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                    next_run_at: next,
                    last_run_at: None,
                    last_status: None,
                };
                self.store.upsert_cron_job(&job)?;
                self.cron_notify.notify_one();
                Ok(ToolOutput::ok(format!(
                    "Scheduled {} job '{}' (id={}) next run: {:?}",
                    job.kind.as_str(),
                    job.name,
                    job.id,
                    job.next_run_at
                )))
            }
            "update" | "toggle" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `id`".into()))?;
                let Some(mut job) = self.store.get_cron_job(id)? else {
                    return Ok(ToolOutput::err(format!("Cron job `{id}` not found.")));
                };
                if let Some(n) = args.get("name").and_then(Value::as_str)
                    && !n.trim().is_empty() {
                        job.name = n.trim().to_string();
                    }
                if let Some(expr) = args.get("cron_expr").and_then(Value::as_str) {
                    let parsed = Cron::new(expr)
                        .parse()
                        .map_err(|e| ZenkoError::Tool(format!("invalid cron expression: {e}")))?;
                    job.cron_expr = expr.to_string();
                    job.next_run_at = parsed.find_next_occurrence(&Utc::now(), false).ok();
                }
                if let Some(k) = args.get("kind").and_then(Value::as_str) {
                    job.kind = CronKind::from_str_loose(k);
                }
                if let Some(p) = args.get("prompt").and_then(Value::as_str) {
                    job.prompt = p.to_string();
                }
                if let Some(sp) = args.get("script_path").and_then(Value::as_str) {
                    let trimmed = sp.trim();
                    job.script_path = match trimmed.is_empty() {
                        true => None,
                        false => Some(trimmed.to_string()),
                    };
                }
                if let Some(wf) = args.get("workflow_slug").and_then(Value::as_str) {
                    let trimmed = wf.trim();
                    job.workflow_slug = match trimmed.is_empty() {
                        true => None,
                        false => Some(trimmed.to_string()),
                    };
                }
                job.enabled = match (args.get("enabled").and_then(Value::as_bool), action) {
                    (Some(en), _) => en,
                    (None, "toggle") => !job.enabled,
                    (None, _) => job.enabled,
                };
                self.store.upsert_cron_job(&job)?;
                self.cron_notify.notify_one();
                Ok(ToolOutput::ok(format!(
                    "Updated cron job `{}` ({}) enabled={}.",
                    job.id, job.name, job.enabled
                )))
            }
            "delete" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `id`".into()))?;
                let removed = self.store.delete_cron_job(id)?;
                if removed {
                    self.cron_notify.notify_one();
                }
                Ok(ToolOutput::ok(match removed {
                    true => format!("Deleted job {id}."),
                    false => format!("Job {id} not found."),
                }))
            }
            other => Ok(ToolOutput::err(format!("Unknown cron action: {other}"))),
        }
    }
}

#[cfg(test)]
mod wave6_tests {
    use super::*;

    #[tokio::test]
    async fn memory_tool_cow_branch_lifecycle_and_ama_causality_e2e() {
        let dir = std::env::temp_dir().join(format!("zenko_mem_w6_{}", new_id()));
        let data = dir.join("data");
        let hub = dir.join("hub");
        std::fs::create_dir_all(&data).expect("mkdir data");
        std::fs::create_dir_all(&hub).expect("mkdir hub");

        let store = SqliteStore::open(&data.join("zenko.db")).expect("sqlite");
        let snaps = Arc::new(SnapshotManager::new(&data, &dir).with_hub_dir(&hub));
        let tool = MemoryTool::new(store.clone(), snaps);
        let ctx = ToolContext {
            session_id: "sess-w6".into(),
            workspace_dir: dir.clone(),
            data_dir: data.clone(),
            hub_dir: hub.clone(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 30,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        };
        let cancel = CancellationToken::new();

        // 1. Seed live memory & fork CoW branch
        let seed = tool
            .execute(
                &ctx,
                json!({
                    "action": "add_entry",
                    "title": "SQLite Mode",
                    "content": "WAL mode enabled",
                    "scope": "project"
                }),
                cancel.clone(),
            )
            .await
            .expect("seed");
        assert!(!seed.is_error, "{}", seed.content);

        let fork = tool
            .execute(
                &ctx,
                json!({ "action": "branch_fork", "branch": "exp/canary", "description": "Canary test" }),
                cancel.clone(),
            )
            .await
            .expect("fork");
        assert!(!fork.is_error && fork.content.contains("exp/canary"));

        // 2. Stage isolated edit on `exp/canary` (must not mutate live SQLite yet)
        let staged = tool
            .execute(
                &ctx,
                json!({
                    "action": "add_entry",
                    "branch": "exp/canary",
                    "title": "Cache Size",
                    "content": "16 MiB bounded",
                    "scope": "project"
                }),
                cancel.clone(),
            )
            .await
            .expect("stage");
        assert!(!staged.is_error && staged.content.contains("isolated branch"));

        let diff = tool
            .execute(
                &ctx,
                json!({ "action": "branch_diff", "branch": "exp/canary" }),
                cancel.clone(),
            )
            .await
            .expect("diff");
        assert!(!diff.is_error && diff.content.contains("Added: 1"));

        // 3. Merge `exp/canary` into live SQLite via 3-way AGM merge & delete branch
        let merged = tool
            .execute(
                &ctx,
                json!({ "action": "branch_merge", "branch": "exp/canary", "strategy": "agm_trust" }),
                cancel.clone(),
            )
            .await
            .expect("merge");
        assert!(!merged.is_error && merged.content.contains("Added: 1") && merged.content.contains("PASS"));

        let del = tool
            .execute(
                &ctx,
                json!({ "action": "branch_delete", "branch": "exp/canary" }),
                cancel.clone(),
            )
            .await
            .expect("delete");
        assert!(!del.is_error && del.content.contains("Deleted memory branch"));

        // 4. AMA-Bench zero-lexical-overlap causal root-cause trace
        let trace = tool
            .execute(
                &ctx,
                json!({
                    "action": "trace_causality",
                    "run_id": "tls-e2e",
                    "steps": [
                        {
                            "step_idx": 1,
                            "action": "edit_tls_config",
                            "observation": "Restricted cipher list",
                            "state_reads": [],
                            "state_writes": ["envoy_cipher_suite"],
                            "succeeded": true,
                            "timestamp": 10
                        },
                        {
                            "step_idx": 2,
                            "action": "run_smoke_probe",
                            "observation": "handshake alert 70",
                            "state_reads": ["envoy_cipher_suite"],
                            "state_writes": [],
                            "succeeded": false,
                            "timestamp": 50
                        }
                    ]
                }),
                cancel,
            )
            .await
            .expect("trace");
        assert!(!trace.is_error, "{}", trace.content);
        assert!(trace.content.contains("edit_tls_config"));
        assert!(trace.content.contains("envoy_cipher_suite"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
