//! Autonomous Event-Driven 2-Stage "Dream" Memory Consolidation Engine.
//!
//! Synthesizes:
//! - Codex (`codex-rs`) transactional time-bounded SQLite leases & watermarks (zero stale lockfiles)
//! - Claude Code 4-phase REM consolidation (signal gathering, ISO date normalization, contradiction resolution)
//! - Prime Agent diff-auditable pre-edit snapshots (`~/.zenko/memories/.history/`)
//!
//! Runs automatically via `tokio::sync::Notify` (zero busy-polling, zero `/dream` command required),
//! works dynamically across all models (`dream_model -> compaction_model -> fast_model -> lead_model`),
//! and executes Stage-0 zero-token hygiene even when offline.

use crate::runtime::AgentRuntime;
use chrono::{DateTime, Duration, Utc};
use futures_util::StreamExt;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use zenko_core::{
    AgentEvent, CONTEXT_RELATION_PRUNE_MIN_WEIGHT, ChatMessage, ChatRequest, ConciseMode,
    DREAM_AUTO_COMPRESS_DOCS, DREAM_AUTO_COMPRESS_MIN_SAVED_BYTES,
    DREAM_AUTO_COMPRESS_THRESHOLD_DEN, DREAM_AUTO_COMPRESS_THRESHOLD_NUM, DREAM_KV_LAST_RUN_KEY,
    DREAM_KV_WATERMARK_KEY, DREAM_LEASE_SECS, DREAM_MAX_ORIENTATION_MEMORIES,
    DREAM_MAX_OUTPUT_TOKENS, DREAM_MAX_PROPOSED_SKILL_PATCHES, DREAM_MAX_PROPOSED_SKILLS,
    DREAM_MAX_PROPOSED_WORKFLOWS, DREAM_MAX_SESSIONS_PER_RUN, DREAM_MAX_SKILL_HEALTH_ROWS,
    DREAM_MAX_TRANSCRIPT_CHARS, DREAM_MAX_UNDERPERFORMING_SKILL_EXCERPTS, DREAM_MIN_SESSION_EVENTS,
    DREAM_UNDERPERFORMING_SKILL_EXCERPT_CHARS, DreamRunRecord, DreamStatus, EventKind, EventRole,
    ExecutionTier, LlmDelta, LlmProvider, LogChannel, LogDirection, LogStatusTone,
    MEMORY_SCOPE_GLOBAL, MEMORY_STOPWORDS, MemoryKind, NOTE_KIND_BRAINSTORM_SPEC,
    NOTE_KIND_CLARIFICATION_DECISION,
    NOTE_KIND_EXECUTION_PLAN, NOTE_KIND_FRICTION_SIGNAL, ORCH_STAGE_DREAM, PROJECT_MEMORY_DOC_NAME,
    RESEARCH_VAULT_DREAM_MAX_PINNED_REFRESH, RESEARCH_VAULT_DREAM_MAX_TOPICS_PER_RUN,
    RESEARCH_VAULT_LIST_MAX_LIMIT, ResearchClaim, ResearchClaimStatus, ResearchSourceInput,
    ResearchSourceRole, ResearchTopicUpsertInput, ResearchVolatility, Result, Session,
    SessionEvent, SessionRolloutSummary, SkillAuthor, SkillHealthStatus, SkillLintSeverity,
    SkillStatus, TOMBSTONE_TOPIC_PREFIX, UsageStats, WorkflowSource, WorkflowSpec, WorkflowStage,
    WorkflowStageKind,
    WorkflowStatus, compact_preview, format_hono_entry, new_id, scrub_secrets,
};
use zenko_memory::{
    SnapshotManager, estimate_tokens, find_missing_workspace_paths, project_scope_for_workspace,
};

#[derive(Debug, Deserialize)]
struct DreamExtractionPayload {
    #[serde(default)]
    memories: Vec<ExtractedMemory>,
    #[serde(default)]
    archive_ids: Vec<String>,
    #[serde(default)]
    doc_patches: Vec<ExtractedDocPatch>,
    #[serde(default)]
    proposed_skills: Vec<ProposedSkill>,
    #[serde(default)]
    proposed_skill_patches: Vec<ProposedSkillPatch>,
    #[serde(default)]
    proposed_workflows: Vec<ProposedWorkflow>,
    #[serde(default)]
    proposed_workflow_patches: Vec<ProposedWorkflowPatch>,
    #[serde(default)]
    research_topics: Vec<ExtractedResearchTopic>,
}

#[derive(Debug, Deserialize)]
struct ProposedWorkflowPatch {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    add_triggers: Vec<String>,
    #[serde(default)]
    remove_triggers: Vec<String>,
    #[serde(default)]
    auto_checkpoint: Option<bool>,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Deserialize)]
struct ProposedWorkflow {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    triggers: Vec<String>,
    #[serde(default)]
    stages: Vec<WorkflowStage>,
}

#[derive(Debug, Deserialize)]
struct ProposedSkillPatch {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    old_text: String,
    #[serde(default)]
    new_text: String,
    #[serde(default)]
    learned_note: Option<String>,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Deserialize)]
struct ExtractedResearchTopic {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    volatility: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    claims: Vec<String>,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    delta_summary: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProposedSkill {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    triggers: Vec<String>,
    #[serde(default)]
    allowed_tools: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ExtractedMemory {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default = "default_salience")]
    salience: f64,
    #[serde(default)]
    supersedes_query: Option<String>,
    #[serde(default)]
    source_session_id: Option<String>,
}

fn default_salience() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
struct ExtractedDocPatch {
    #[serde(default)]
    doc: String,
    #[serde(default, alias = "op")]
    action: String,
    #[serde(default)]
    old_text: Option<String>,
    #[serde(default)]
    new_text: String,
    #[serde(default)]
    source_session_id: Option<String>,
}

/// Returns live Dream consolidation telemetry and pending session count.
pub fn dream_status(runtime: &AgentRuntime) -> DreamStatus {
    let cfg = runtime.config();
    let watermark_ts = runtime.store.get_kv(DREAM_KV_WATERMARK_KEY).ok().flatten();
    let last_run_ts = runtime.store.get_kv(DREAM_KV_LAST_RUN_KEY).ok().flatten();
    let pending_sessions = runtime
        .store
        .list_sessions_for_dream(watermark_ts.as_deref(), DREAM_MIN_SESSION_EVENTS, 50)
        .map(|v| v.len())
        .unwrap_or(0);
    let recent_runs = runtime.store.list_dream_runs(10).unwrap_or_default();

    DreamStatus {
        enabled: cfg.memory.dream_enabled,
        running: runtime.store.is_dream_lease_active(),
        watermark_ts,
        last_run_ts,
        pending_sessions,
        recent_runs,
    }
}

/// Event-driven zero-polling daemon background loop woken when sessions finish meaningful work.
pub async fn run_dream_worker(runtime: Arc<AgentRuntime>, cancel: CancellationToken) {
    info!("autonomous dream memory consolidation worker started (zero-polling)");
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = runtime.dream_notify.notified() => {}
        }

        // Brief settle window to coalesce burst turn completions before checking gates
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
        }

        if let Err(e) = run_dream_cycle(&runtime, "auto", false, cancel.clone()).await {
            warn!(error = %e, "autonomous dream consolidation cycle failed");
        }
    }
}

/// Executes a full 2-stage Dream consolidation pass (Stage-0 zero-token hygiene + Stage-1 LLM
/// extraction + Stage-2 contradiction archival, scoped dedup upsert & reversible doc patching).
pub async fn run_dream_cycle(
    runtime: &Arc<AgentRuntime>,
    trigger: &str,
    force: bool,
    cancel: CancellationToken,
) -> Result<DreamRunRecord> {
    let cfg = runtime.config();
    let now = Utc::now();

    if !force {
        if !cfg.memory.dream_enabled {
            return Ok(skipped_record(trigger, "dream consolidation disabled in config"));
        }
        if runtime.active_sessions_count() > 0 {
            return Ok(skipped_record(trigger, "deferred while active session turn is running"));
        }
        if let Ok(Some(last_raw)) = runtime.store.get_kv(DREAM_KV_LAST_RUN_KEY)
            && let Ok(last_dt) = DateTime::parse_from_rfc3339(&last_raw) {
                let min_gap = Duration::hours(cfg.memory.dream_cooldown_hours.max(1) as i64);
                if now - last_dt.with_timezone(&Utc) < min_gap {
                    return Ok(skipped_record(trigger, "cooldown window active"));
                }
            }
        if cfg.general.daily_spend_limit_usd > 0.0 {
            let today = runtime.store.daily_cost_usd().unwrap_or(0.0);
            if today >= cfg.general.daily_spend_limit_usd * 0.90 {
                return Ok(skipped_record(trigger, "daily spend budget headroom low"));
            }
        }
    }

    let watermark = runtime.store.get_kv(DREAM_KV_WATERMARK_KEY).ok().flatten();
    let candidate_sessions = runtime.store.list_sessions_for_dream(
        watermark.as_deref(),
        DREAM_MIN_SESSION_EVENTS,
        DREAM_MAX_SESSIONS_PER_RUN,
    )?;

    if !force && candidate_sessions.len() < cfg.memory.dream_min_sessions.max(1) {
        return Ok(skipped_record(
            trigger,
            &format!(
                "waiting for {} eligible sessions (currently {})",
                cfg.memory.dream_min_sessions.max(1),
                candidate_sessions.len()
            ),
        ));
    }

    let owner_token = format!("dream_{}", new_id());
    if !runtime
        .store
        .try_claim_dream_lease(&owner_token, DREAM_LEASE_SECS)?
    {
        return Ok(skipped_record(trigger, "another dream worker holds active SQLite lease"));
    }

    let mut rec = DreamRunRecord {
        id: new_id(),
        trigger: trigger.to_string(),
        status: "running".into(),
        model: None,
        sessions_scanned: candidate_sessions.len(),
        memories_added: 0,
        memories_merged: 0,
        memories_archived: 0,
        docs_patched: 0,
        skills_proposed: 0,
        diff_preview: None,
        detail: None,
        started_at: now,
        finished_at: None,
    };
    let _ = runtime.store.insert_dream_run(&rec);

    let outcome = execute_dream_stages(runtime, &cfg, &candidate_sessions, &mut rec, cancel).await;
    let _ = runtime.store.release_dream_lease(&owner_token);

    rec.finished_at = Some(Utc::now());
    match outcome {
        Ok(processed_watermark) => {
            if rec.status == "running" {
                rec.status = "completed".into();
            }
            // Advance cooldown & watermark STRICTLY when Stage-1/2 completed cleanly
            // (zero silent cooldown burn or data loss on transient LLM blips!).
            if rec.status == "completed" {
                let _ = runtime
                    .store
                    .set_kv(DREAM_KV_LAST_RUN_KEY, &Utc::now().to_rfc3339());
                if let Some(latest_ts) = processed_watermark {
                    let _ = runtime.store.set_kv(DREAM_KV_WATERMARK_KEY, &latest_ts);
                }
            }
            let _ = runtime.store.finish_dream_run(&rec);

            let detail = format!(
                "scanned={} added={} merged={} archived={} docs_patched={} skills_proposed={}",
                rec.sessions_scanned,
                rec.memories_added,
                rec.memories_merged,
                rec.memories_archived,
                rec.docs_patched,
                rec.skills_proposed
            );
            if rec.memories_added
                + rec.memories_merged
                + rec.memories_archived
                + rec.docs_patched
                + rec.skills_proposed
                > 0
            {
                runtime.broadcast_memory_delta(format!(
                    "Background Dream consolidation updated persistent memory ({detail})."
                ));
            }
            let log_entry = format_hono_entry(
                LogDirection::Work,
                LogChannel::System,
                &format!("dream ({trigger}) · {detail}"),
                Some((&rec.status, LogStatusTone::Ok)),
                rec.model.as_deref(),
            );
            runtime.logs.push(log_entry);
            runtime.emit(AgentEvent::OrchestratorUpdated {
                session_id: "global".into(),
                stage: ORCH_STAGE_DREAM.into(),
                tier: ExecutionTier::Standard,
                detail,
                model: rec.model.clone(),
            });
            Ok(rec)
        }
        Err(err) => {
            rec.status = "failed".into();
            rec.detail = Some(err.to_string());
            let _ = runtime.store.finish_dream_run(&rec);
            Err(err)
        }
    }
}

/// Zero-token Stage-0/post-patch memory doc hygiene: automatically compresses any persistent
/// memory document (`USER.md`, `MEMORY.md`, `PROJECT_MEMORY.md`) once it reaches 65% of its token
/// budget, writing an atomic `.history/` rollback backup first and validating headings/code/paths.
pub(crate) fn auto_compress_bloated_memory_docs(
    mgr: &SnapshotManager,
    configured_mode: ConciseMode,
) -> (usize, usize) {
    let effective_mode = match configured_mode {
        ConciseMode::Off => ConciseMode::Lite,
        other => other,
    };
    let mut docs_compressed = 0usize;
    let mut total_bytes_saved = 0usize;
    for &(doc_name, max_tokens) in DREAM_AUTO_COMPRESS_DOCS {
        let Ok(current) = mgr.read_doc(doc_name) else {
            continue;
        };
        if current.trim().is_empty() {
            continue;
        }
        let est_tokens = estimate_tokens(&current);
        if est_tokens.saturating_mul(DREAM_AUTO_COMPRESS_THRESHOLD_DEN)
            < max_tokens.saturating_mul(DREAM_AUTO_COMPRESS_THRESHOLD_NUM)
        {
            continue;
        }
        let Ok(preview) = mgr.compress_doc(doc_name, effective_mode, true) else {
            continue;
        };
        if preview.bytes_saved < DREAM_AUTO_COMPRESS_MIN_SAVED_BYTES {
            continue;
        }
        // Anti-Over-Consolidation gate: never apply automatic compression if it erodes
        // normative/pitfall tokens below the retention floor.
        if let Ok(compressed_outcome) =
            zenko_memory::compress_markdown_doc(&current, effective_mode)
            && !zenko_memory::evaluate_consolidation_guard(
                &[current.as_str()],
                &compressed_outcome.compressed,
            )
            .allowed
        {
            continue;
        }
        if let Ok(applied) = mgr.compress_doc(doc_name, effective_mode, false)
            && applied.bytes_saved >= DREAM_AUTO_COMPRESS_MIN_SAVED_BYTES
        {
            docs_compressed = docs_compressed.saturating_add(1);
            total_bytes_saved = total_bytes_saved.saturating_add(applied.bytes_saved);
        }
    }
    (docs_compressed, total_bytes_saved)
}

async fn execute_dream_stages(
    runtime: &Arc<AgentRuntime>,
    cfg: &zenko_core::ZenkoConfig,
    sessions: &[Session],
    rec: &mut DreamRunRecord,
    cancel: CancellationToken,
) -> Result<Option<String>> {
    // Stage 0: Zero-token deterministic hygiene (always runs even offline)
    let ws = cfg.resolved_workspace_dir();
    let hub = cfg.resolved_hub_dir();
    let hygiene = runtime.store.run_memory_hygiene(Some(&ws))?;
    rec.memories_merged += hygiene.duplicates_merged;
    rec.memories_archived += hygiene.entries_archived;
    let stage0_proj_scope = project_scope_for_workspace(&ws);
    if let Ok(cons) = runtime
        .store
        .consolidate_memories_in_place(Some(&stage0_proj_scope), true, false)
    {
        rec.memories_merged += cons.entries_merged;
        rec.memories_archived += cons.entries_archived;
        if cons.entries_merged > 0 || cons.entries_archived > 0 {
            let _ = zenko_memory::invalidate_mental_models_for_scope(
                &runtime.store,
                &stage0_proj_scope,
            );
            let _ = zenko_memory::invalidate_mental_models_for_scope(
                &runtime.store,
                MEMORY_SCOPE_GLOBAL,
            );
        }
    }

    let stage0_mgr = SnapshotManager::new(cfg.resolved_data_dir(), &ws).with_hub_dir(&hub);
    let (stage0_compressed, stage0_bytes_saved) = match cfg.memory.dream_auto_patch_docs {
        true => auto_compress_bloated_memory_docs(&stage0_mgr, cfg.context.concise_mode),
        false => (0, 0),
    };
    rec.docs_patched += stage0_compressed;

    // Deterministic Karpathy Wiki lint across active Project Brain & Personal Hub Wiki (zero tokens)
    let mut stage0_wiki_lint_lines: Vec<String> = Vec::new();
    let ws_wiki_issues = match zenko_memory::brain::has_project_brain(&ws) {
        true => {
            let rep = zenko_memory::brain::lint_brain(&ws, &hub, zenko_core::BrainScope::Workspace);
            for issue in rep.issues.iter().take(4) {
                stage0_wiki_lint_lines.push(format!(
                    "- [workspace/{:?}] `{}`: {}",
                    issue.kind,
                    issue.target,
                    compact_preview(&issue.detail, 120)
                ));
            }
            rep.issues.len()
        }
        false => 0,
    };
    let hub_wiki_issues = match zenko_memory::brain::has_hub_wiki(&hub) {
        true => {
            let rep = zenko_memory::brain::lint_brain(&ws, &hub, zenko_core::BrainScope::Hub);
            for issue in rep.issues.iter().take(4) {
                stage0_wiki_lint_lines.push(format!(
                    "- [hub/{:?}] `{}`: {}",
                    issue.kind,
                    issue.target,
                    compact_preview(&issue.detail, 120)
                ));
            }
            rep.issues.len()
        }
        false => 0,
    };
    let wiki_lint_issues = ws_wiki_issues + hub_wiki_issues;

    // Stage-0 Research Vault hygiene: prune dead unpinned sources + conditionally refresh aging pinned topics.
    let mut rv_pruned_sources = 0u64;
    let mut rv_refreshed_pinned = 0usize;
    if cfg.research_vault.enabled && cfg.research_vault.dream_consolidation {
        if let Ok((pruned, _)) = runtime.store.prune_stale_research(None) {
            rv_pruned_sources = pruned;
        }
        if cfg.research_vault.dream_refresh_pinned && !cancel.is_cancelled() {
            let pinned_aging = runtime
                .store
                .list_pinned_aging_research_topics(RESEARCH_VAULT_DREAM_MAX_PINNED_REFRESH)
                .unwrap_or_default();
            let secrets_snap = runtime.vault.all_values();
            for detail in pinned_aging {
                if cancel.is_cancelled() {
                    break;
                }
                if zenko_tools::research_vault_tool::refresh_research_topic_sources(
                    &runtime.http,
                    &runtime.store,
                    &hub,
                    &detail.topic.slug,
                    "dream_refresh",
                    &secrets_snap,
                    cancel.clone(),
                )
                .await
                .is_ok()
                {
                    rv_refreshed_pinned += 1;
                }
            }
        }
        if let Ok(all_rv) = runtime.store.list_research_topics(
            false,
            false,
            None,
            None,
            RESEARCH_VAULT_LIST_MAX_LIMIT,
        ) {
            let _ = zenko_memory::research_dossier::rebuild_research_index(&hub, &all_rv);
        }
    }

    let pruned_edges = runtime
        .store
        .prune_decayed_context_relations(CONTEXT_RELATION_PRUNE_MIN_WEIGHT)
        .unwrap_or(0);

    // Stage-0 SkillOpt-Sleep consolidation: harvest/mine eval tasks, auto-rollback regressed
    // patched skills into the rejected-edit buffer, and audit freshness & code-vs-docs drift.
    let known_secrets_s0 = runtime.vault.all_values();
    let sleep_s0 = crate::skill_opt::run_skillopt_sleep_stage0(
        &runtime.store,
        &stage0_mgr,
        &cfg.skills,
        &ws,
        &known_secrets_s0,
        false,
    )
    .ok();
    if let Some(ref s0) = sleep_s0 {
        for slug in &s0.regressed_rolled_back {
            runtime.notify_skill_updated(slug, "auto_rollback", "active");
        }
    }

    // Stage-0 Instinct Evolution: decay stale micro-skills & cluster corroborated ones (>=3) into Draft skills (zero LLM)
    let mut evolved_drafts = 0usize;
    let mut instincts_retired = 0usize;
    if cfg.economy.enabled && cfg.economy.auto_micro_skills && cfg.skills.dream_propose_skills {
        let repo_root = zenko_memory::resolve_git_root(&ws);
        let scope = project_scope_for_workspace(&repo_root);
        if let Ok(ev_rep) = crate::economy::run_instinct_evolution(
            &runtime.store,
            &stage0_mgr,
            &cfg.skills,
            &scope,
            &known_secrets_s0,
            false,
            Utc::now(),
        ) {
            evolved_drafts = ev_rep.drafts_created;
            instincts_retired = ev_rep.retired_by_decay;
            rec.skills_proposed += evolved_drafts;
            for cl in ev_rep.clusters.iter().filter(|c| c.drafted) {
                runtime.notify_skill_updated(&cl.proposed_slug, "evolved", "draft");
            }
        }
    }

    if sessions.is_empty() {
        rec.status = "hygiene_only".into();
        let sleep_note = sleep_s0
            .as_ref()
            .map(|s| {
                format!(
                    ", sleep_tasks_mined={}, rolled_back={}, stale_skills={}, drifted_skills={}",
                    s.tasks_mined,
                    s.regressed_rolled_back.len(),
                    s.stale_skills.len(),
                    s.conflicted_skills.len()
                )
            })
            .unwrap_or_default();
        rec.detail = Some(format!(
            "Stage-0 hygiene complete (dedup={}, archived={}, stale_paths={}, docs_compressed={}, bytes_saved={}, wiki_lint_issues={}, research_pruned={}, research_refreshed={}, edges_pruned={}, instincts_retired={}, evolved_drafts={}{sleep_note})",
            hygiene.duplicates_merged,
            hygiene.entries_archived,
            hygiene.stale_flagged,
            stage0_compressed,
            stage0_bytes_saved,
            wiki_lint_issues,
            rv_pruned_sources,
            rv_refreshed_pinned,
            pruned_edges,
            instincts_retired,
            evolved_drafts,
        ));
        return Ok(None);
    }

    // Resolve dynamic model chain: dream_model -> compaction_model -> fast_model -> lead_model
    let dream_model = [
        cfg.provider.dream_model.as_str(),
        cfg.provider.compaction_model.as_str(),
        cfg.provider.fast_model.as_str(),
        cfg.provider.lead_model.as_str(),
    ]
    .into_iter()
    .map(str::trim)
    .find(|m| !m.is_empty())
    .map(String::from);

    let Some(model) = dream_model else {
        rec.status = "hygiene_only".into();
        rec.detail = Some("No model configured; completed Stage-0 deterministic hygiene".into());
        return Ok(None);
    };
    rec.model = Some(model.clone());

    let known_secrets = runtime.vault.all_values();

    // Stage 1: Build compact, secret-scrubbed multi-session transcript bundle with Codex rollout cache
    let mut session_scope_map: HashMap<String, String> = HashMap::with_capacity(sessions.len());
    let mut session_ws_map: HashMap<String, PathBuf> = HashMap::with_capacity(sessions.len());
    let mut processed_latest_ts: Option<DateTime<Utc>> = None;
    let mut processed_count = 0usize;
    let mut transcript = String::with_capacity(4096);
    for sess in sessions {
        let sess_ws = sess
            .workspace_dir
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| ws.clone());
        let proj_scope = project_scope_for_workspace(&sess_ws);
        let sess_updated_iso = sess.updated_at.to_rfc3339();
        let digest = match runtime
            .store
            .get_rollout_summary(&sess.id, &sess_updated_iso)
            .ok()
            .flatten()
        {
            Some(cached) => cached.digest,
            None => {
                let events = runtime.store.get_active_branch(&sess.id).unwrap_or_default();
                let built = build_session_digest(sess, &events, &proj_scope, &known_secrets);
                let _ = runtime.store.upsert_rollout_summary(&SessionRolloutSummary {
                    session_id: sess.id.clone(),
                    scope: proj_scope.clone(),
                    digest: built.clone(),
                    session_updated_at: sess_updated_iso,
                    created_at: Utc::now(),
                });
                built
            }
        };
        if processed_count > 0 && transcript.len() + digest.len() + 32 > DREAM_MAX_TRANSCRIPT_CHARS
        {
            break;
        }
        session_scope_map.insert(sess.id.clone(), proj_scope);
        session_ws_map.insert(sess.id.clone(), sess_ws);
        processed_count += 1;
        processed_latest_ts = Some(match processed_latest_ts {
            Some(prev) => prev.max(sess.updated_at),
            None => sess.updated_at,
        });
        transcript.push_str(&digest);
        transcript.push('\n');
    }
    rec.sessions_scanned = processed_count;

    // Phase-1 Orientation (Claude Code AutoDream + Codex Stage-2): show existing scoped memories
    // with IDs and live `[stale-path]` warnings so Dream can prune/resolve contradictions accurately.
    let default_proj_scope = project_scope_for_workspace(&ws);
    let orientation_entries = runtime
        .store
        .list_memories_scoped(Some(&default_proj_scope), true, false, DREAM_MAX_ORIENTATION_MEMORIES)
        .unwrap_or_default();
    let orientation_block = orientation_entries
        .iter()
        .map(|m| {
            let stale = find_missing_workspace_paths(&ws, &m.content);
            let stale_tag = match stale.is_empty() {
                true => String::new(),
                false => format!(" [stale-path: {}]", stale.join(", ")),
            };
            format!(
                "- [id={}] [{}][{}] (sal={:.1}) {}: {}{}",
                m.id,
                m.scope,
                m.kind,
                m.salience,
                compact_preview(&m.title, 60),
                compact_preview(&m.content, 140),
                stale_tag
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let snapshot = runtime
        .snapshots
        .load_snapshot_with_skill_options(cfg.context.auto_repo_rules, &cfg.skills)?;
    let existing_skill_slugs: Vec<String> = snapshot
        .skills
        .iter()
        .map(|s| format!("`{}` ({})", s.slug, s.name))
        .collect();
    let skill_telemetry = runtime.store.list_skill_telemetry().unwrap_or_default();
    let lift_base = runtime
        .store
        .get_skill_lift_baseline(&default_proj_scope)
        .ok()
        .flatten();
    let lift_map: HashMap<String, zenko_core::SkillLiftSummary> =
        crate::skill_lift::compute_skill_lift_summaries(
            &skill_telemetry,
            &snapshot.skills,
            lift_base.as_ref(),
        )
        .into_iter()
        .map(|s| (s.slug.to_ascii_lowercase(), s))
        .collect();
    let failed_trigger_evals: HashMap<String, zenko_core::SkillTriggerReplayReport> =
        crate::skill_lift::evaluate_all_skill_trigger_contracts(&snapshot.skills)
            .into_iter()
            .filter(|r| !r.passed)
            .map(|r| (r.slug.to_ascii_lowercase(), r))
            .collect();
    let skill_lint = zenko_memory::lint_all_skills(&snapshot.skills, None);
    let mut lint_counts: HashMap<String, usize> = HashMap::new();
    for f in &skill_lint {
        *lint_counts.entry(f.slug.to_ascii_lowercase()).or_insert(0) += 1;
    }
    let skill_health_lines: Vec<String> = skill_telemetry
        .iter()
        .take(DREAM_MAX_SKILL_HEALTH_ROWS)
        .map(|t| {
            let key = t.slug.to_ascii_lowercase();
            let lw = lint_counts.get(&key).copied().unwrap_or(0);
            let reg_note = match t.health == SkillHealthStatus::Regressed {
                true => {
                    let post_rate = match t.post_patch_loads > 0 {
                        true => (t.post_patch_retries as f64) / (t.post_patch_loads as f64) * 100.0,
                        false => 0.0,
                    };
                    format!(
                        ", REGRESSED_AFTER_PATCH(baseline={:.0}% -> post_patch={:.0}% over {} loads; prefer corrective/revert patch)",
                        t.baseline_friction_rate.unwrap_or(0.0) * 100.0,
                        post_rate,
                        t.post_patch_loads
                    )
                }
                false => String::new(),
            };
            let lift_note = lift_map
                .get(&key)
                .map(|l| {
                    format!(
                        ", lift={}({:+.0}%, 5D={}/100)",
                        l.verdict.as_str(),
                        l.composite_lift * 100.0,
                        l.dimensions.overall
                    )
                })
                .unwrap_or_default();
            let eval_note = failed_trigger_evals
                .get(&key)
                .map(|e| {
                    format!(
                        ", EVALS_FAILED(P={:.0}% R={:.0}%)",
                        e.precision * 100.0,
                        e.recall * 100.0
                    )
                })
                .unwrap_or_default();
            format!(
                "- `{}` [health={}]: loaded={}, recommended={} (adoption={:.0}%), retries={} (friction={:.0}%), errors={}, lint_warnings={}{lift_note}{eval_note}{reg_note}",
                t.slug,
                t.health.as_str(),
                t.loaded_count,
                t.recommended_count,
                t.adoption_rate * 100.0,
                t.turns_with_retries,
                t.friction_rate * 100.0,
                t.total_tool_errors,
                lw
            )
        })
        .collect();
    let underperforming_excerpts: Vec<String> = skill_telemetry
        .iter()
        .filter(|t| {
            let key = t.slug.to_ascii_lowercase();
            let neg_lift = lift_map
                .get(&key)
                .is_some_and(|l| l.verdict == zenko_core::SkillLiftVerdict::NegativeLift);
            let bad_eval = failed_trigger_evals.contains_key(&key);
            neg_lift
                || bad_eval
                || matches!(
                    t.health,
                    SkillHealthStatus::Regressed
                        | SkillHealthStatus::HighFriction
                        | SkillHealthStatus::LowAdoption
                )
        })
        .take(DREAM_MAX_UNDERPERFORMING_SKILL_EXCERPTS)
        .filter_map(|t| {
            snapshot
                .skills
                .iter()
                .find(|s| s.slug.eq_ignore_ascii_case(&t.slug))
                .map(|sk| {
                    format!(
                        "### Skill `{}` ({})\n{}",
                        sk.slug,
                        t.health.as_str(),
                        compact_preview(&sk.content, DREAM_UNDERPERFORMING_SKILL_EXCERPT_CHARS)
                    )
                })
        })
        .collect();
    let (_, existing_research_lines) =
        zenko_memory::research_dossier::build_research_vault_index_lines(&runtime.store);
    let existing_workflow_lines: Vec<String> = runtime
        .list_workflows(Some(&ws))
        .unwrap_or_default()
        .into_iter()
        .map(|(wf, tel)| {
            let adopt_note = match tel.recommended_count > 0 {
                true => format!(
                    "|adopted={}/{} ({:.0}%)",
                    tel.adopted_count,
                    tel.recommended_count,
                    tel.adoption_rate * 100.0
                ),
                false => String::new(),
            };
            format!(
                "- `{}` [{}|{} stages|runs={}, pass={:.0}%{adopt_note}]: {}",
                wf.slug,
                wf.status.as_str(),
                wf.stages.len(),
                tel.total_runs,
                tel.pass_rate * 100.0,
                compact_preview(&wf.description, 100)
            )
        })
        .collect();
    let workflow_trajectory_lines: Vec<String> = runtime
        .store
        .list_workflow_trajectories(Some(&default_proj_scope), zenko_core::DREAM_MAX_TRAJECTORIES_PROMPT)
        .unwrap_or_default()
        .into_iter()
        .map(|tr| {
            format!(
                "- `{}` ({}x across {} sess, tools=[{}], verify=`{}`{})",
                tr.label,
                tr.occurrences,
                tr.sample_sessions.len(),
                tr.tool_subset.join(","),
                compact_preview(&tr.verify_argv.join(" "), 64),
                tr.promoted_slug
                    .as_deref()
                    .map(|s| format!(", promoted=`{s}`"))
                    .unwrap_or_default()
            )
        })
        .collect();
    let micro_skill_lines: Vec<String> = runtime
        .store
        .list_repo_micro_skills(&default_proj_scope, false)
        .unwrap_or_default()
        .into_iter()
        .take(zenko_core::DREAM_MAX_MICRO_SKILLS_PROMPT)
        .map(|ms| {
            let (conf, _) = crate::economy::evolve::compute_micro_skill_confidence(&ms, Utc::now());
            format!(
                "- [{}|conf={:.2}|corr={}x] {} (`{}` -> `{}`)",
                ms.status.as_str(),
                conf,
                ms.corroborations,
                compact_preview(&ms.fact, 96),
                compact_preview(&ms.failed_cmd, 40),
                compact_preview(&ms.fixed_cmd, 40)
            )
        })
        .collect();
    let host_pattern_lines: Vec<String> = runtime
        .store
        .host_snapshot(zenko_core::DREAM_MAX_HOST_PATTERNS_PROMPT)
        .ok()
        .map(|snap| {
            snap.patterns
                .into_iter()
                .take(zenko_core::DREAM_MAX_HOST_PATTERNS_PROMPT)
                .map(|p| {
                    format!(
                        "- `{}` (app=`{}`, {} ok): {} | notes={}",
                        p.intent_key,
                        p.app_id,
                        p.success_count,
                        compact_preview(&p.command_template.join(" "), 60),
                        compact_preview(&p.notes, 80)
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let outcome_lines: Vec<String> = runtime
        .store
        .list_context_outcomes(12)
        .unwrap_or_default()
        .into_iter()
        .map(|o| {
            format!(
                "- `{}` utility={:.2}x (recalls={}, succeeded={}, friction={})",
                o.uri, o.utility_score, o.recalls, o.turns_succeeded, o.turns_with_friction
            )
        })
        .collect();
    let rejected_edits_block = crate::skill_opt::format_rejected_edits_prompt_block(
        &runtime.store,
        zenko_core::SKILL_OPT_REJECTED_BUFFER_LIMIT.min(12),
    );
    let contrastive_block = crate::skill_opt::build_contrastive_episodes_block(
        &runtime.store,
        &ws,
        zenko_core::SKILL_OPT_CONTRASTIVE_MAX_PAIRS,
    );
    let opt_prefs = cfg.skills.opt.preferences.trim();
    let patch_budget = cfg
        .skills
        .opt
        .edit_budget
        .clamp(1, DREAM_MAX_PROPOSED_SKILL_PATCHES.max(zenko_core::SKILL_OPT_MAX_EDIT_BUDGET));
    let today_iso = Utc::now().format("%Y-%m-%d").to_string();
    let sys_prompt = format!(
        "You are Zenko's autonomous 4-target self-improvement & SkillOpt consolidation engine (today={today_iso}).\n\
         Orient against `<existing_memories>`, `<existing_skills>`, `<skill_health_telemetry>`, `<underperforming_skill_excerpts>`, `<rejected_edits_buffer>`, `<contrastive_episodes>`, `<existing_workflows>`, `<context_outcomes_summary>`, `<existing_research_topics>`, `<current_user_md>`, `<current_memory_md>`, and `<current_project_memory_md>`, then analyze `<recent_sessions>`.\n\
         Extract ONLY durable, non-obvious, high-signal facts worth remembering across future sessions:\n\
         - `user`: stable developer habits, communication style, toolchain preferences (scope=`global`).\n\
         - `feedback`: explicit user corrections, banned patterns, testing standards (scope=`global` or `project`).\n\
         - `project`: architectural decisions, subtle invariants, bug root causes (scope=`project`).\n\
         - `case`: reusable troubleshooting cases formatted as `Symptom -> Root Cause -> Verified Fix` (scope=`project`).\n\
         - `reference`: external URLs, dashboards, deployment pointers.\n\
         STRICT RULES:\n\
         1. Never repeat facts already captured accurately in `<existing_memories>` or obvious repo layouts.\n\
         2. Never include secrets, tokens, or relative dates like 'yesterday' — convert dates to absolute ISO `{today_iso}`.\n\
         3. For contradicted or dead `[stale-path]` entries visible in `<existing_memories>`, list their exact IDs in `archive_ids` (and/or populate `supersedes_query`).\n\
         4. Only propose `doc_patches` for high-value curated updates: global habits -> `USER.md`, cross-repo notes -> `MEMORY.md`, repo-specific architecture -> `PROJECT_MEMORY.md`.\n\
         5. Only populate `proposed_skills` (max {DREAM_MAX_PROPOSED_SKILLS}) when a session resolved a genuinely reusable multi-step debugging/engineering recipe not already in `<existing_skills>` (saved safely as `draft` for human review).\n\
         6. Only populate `proposed_skill_patches` (bounded learning-rate cap: max {patch_budget}) when `<skill_health_telemetry>` shows a `regressed`, `high_friction`, or `low_adoption` skill in `<underperforming_skill_excerpts>`; NEVER re-propose edits similar to `<rejected_edits_buffer>`; ground fixes in `<contrastive_episodes>`; `old_text` MUST be an exact verbatim substring of that skill (evaluated by held-out SkillOpt gate before staging).\n\
         7. Only populate `proposed_workflows` (max {DREAM_MAX_PROPOSED_WORKFLOWS}) when recent sessions or `<workflow_trajectories>` demonstrated a repeatable multi-stage DAG pipeline not already in `<existing_workflows>` (saved safely as `draft`), or `proposed_workflow_patches` (max {}) when an existing workflow has low adoption or missing triggers.\n\
         8. Populate `research_topics` (max {RESEARCH_VAULT_DREAM_MAX_TOPICS_PER_RUN}) ONLY when recent sessions researched external topics/tools/repos/papers via web tools and gathered verified URLs & high-value findings that should be created or updated in the persistent Research Vault (ONLY cite URLs literally observed in `<recent_sessions>`).\n\
         {}Return STRICT JSON ONLY (no prose outside JSON):\n\
         {{\"memories\":[{{\"kind\":\"project\",\"scope\":\"project\",\"title\":\"...\",\"content\":\"...\",\"salience\":1.2,\"supersedes_query\":null,\"source_session_id\":\"...\"}}],\"archive_ids\":[],\"doc_patches\":[{{\"doc\":\"PROJECT_MEMORY.md\",\"action\":\"append\",\"old_text\":null,\"new_text\":\"...\"}}],\"proposed_skills\":[{{\"slug\":\"my-skill\",\"name\":\"My Skill\",\"description\":\"When to use this recipe\",\"content\":\"1. Step one...\",\"triggers\":[\"keyword\"],\"allowed_tools\":[\"read_file\"]}}],\"proposed_skill_patches\":[{{\"slug\":\"existing-skill\",\"old_text\":\"exact line\",\"new_text\":\"improved line\",\"learned_note\":null,\"reason\":\"Why this fixes observed friction\"}}],\"proposed_workflows\":[{{\"slug\":\"repo-test-gate\",\"name\":\"Repo Test Gate\",\"description\":\"When to run this DAG\",\"triggers\":[\"keyword\"],\"stages\":[{{\"id\":\"fix\",\"title\":\"Fix\",\"kind\":\"agent_loop\",\"prompt\":\"...\",\"allowed_tools\":[\"read_file\",\"hash_edit\"]}},{{\"id\":\"verify\",\"title\":\"Verify\",\"kind\":\"verify_gate\",\"depends_on\":[\"fix\"],\"command\":[\"cargo\",\"test\"],\"on_fail_stage\":\"fix\",\"max_retries\":2}}]}}],\"proposed_workflow_patches\":[{{\"slug\":\"existing-wf\",\"description\":null,\"add_triggers\":[\"better trigger\"],\"remove_triggers\":[],\"auto_checkpoint\":null,\"reason\":\"Improve adoption\"}}],\"research_topics\":[{{\"slug\":\"hermes-agent\",\"title\":\"Hermes Agent\",\"category\":\"ai\",\"volatility\":\"fast_moving\",\"summary\":\"...\",\"claims\":[\"...\"],\"urls\":[\"https://...\"],\"tags\":[\"agents\"],\"delta_summary\":\"...\"}}]}}",
        zenko_core::DREAM_MAX_PROPOSED_WORKFLOW_PATCHES,
        match opt_prefs.is_empty() {
            true => String::new(),
            false => format!("9. User SkillOpt house rules: {opt_prefs}\n"),
        }
    );

    let user_prompt = format!(
        "<existing_memories>\n{}\n</existing_memories>\n\n\
         <existing_skills>\n{}\n</existing_skills>\n\n\
         <skill_health_telemetry>\n{}\n</skill_health_telemetry>\n\n\
         <underperforming_skill_excerpts>\n{}\n</underperforming_skill_excerpts>\n\n\
         <rejected_edits_buffer>\n{}\n</rejected_edits_buffer>\n\n\
         <contrastive_episodes>\n{}\n</contrastive_episodes>\n\n\
         <existing_workflows>\n{}\n</existing_workflows>\n\n\
         <workflow_trajectories>\n{}\n</workflow_trajectories>\n\n\
         <repo_micro_skills>\n{}\n</repo_micro_skills>\n\n\
         <host_app_patterns>\n{}\n</host_app_patterns>\n\n\
         <context_outcomes_summary>\n{}\n</context_outcomes_summary>\n\n\
         <stage0_wiki_lint_findings>\n{}\n</stage0_wiki_lint_findings>\n\n\
         <existing_research_topics>\n{}\n</existing_research_topics>\n\n\
         <current_user_md>\n{}\n</current_user_md>\n\n\
         <current_memory_md>\n{}\n</current_memory_md>\n\n\
         <current_project_memory_md>\n{}\n</current_project_memory_md>\n\n\
         <recent_sessions>\n{}\n</recent_sessions>",
        match orientation_block.is_empty() {
            true => "(none)",
            false => orientation_block.as_str(),
        },
        match existing_skill_slugs.is_empty() {
            true => "(none)".to_string(),
            false => existing_skill_slugs.join(", "),
        },
        match skill_health_lines.is_empty() {
            true => "(none)".to_string(),
            false => skill_health_lines.join("\n"),
        },
        match underperforming_excerpts.is_empty() {
            true => "(none)".to_string(),
            false => underperforming_excerpts.join("\n\n"),
        },
        rejected_edits_block,
        contrastive_block,
        match existing_workflow_lines.is_empty() {
            true => "(none)".to_string(),
            false => existing_workflow_lines.join("\n"),
        },
        match workflow_trajectory_lines.is_empty() {
            true => "(none)".to_string(),
            false => workflow_trajectory_lines.join("\n"),
        },
        match micro_skill_lines.is_empty() {
            true => "(none)".to_string(),
            false => micro_skill_lines.join("\n"),
        },
        match host_pattern_lines.is_empty() {
            true => "(none)".to_string(),
            false => host_pattern_lines.join("\n"),
        },
        match outcome_lines.is_empty() {
            true => "(none)".to_string(),
            false => outcome_lines.join("\n"),
        },
        match stage0_wiki_lint_lines.is_empty() {
            true => "(clean)".to_string(),
            false => stage0_wiki_lint_lines.join("\n"),
        },
        match existing_research_lines.is_empty() {
            true => "(none)".to_string(),
            false => existing_research_lines.join("\n"),
        },
        compact_preview(&snapshot.user_md, 1_500),
        compact_preview(&snapshot.memory_md, 2_000),
        compact_preview(&snapshot.project_memory_md, 2_000),
        transcript
    );

    let req = ChatRequest {
        session_id: format!("dream_{}", rec.id),
        model: model.clone(),
        fallbacks: Vec::new(),
        system_prompt: sys_prompt,
        messages: vec![ChatMessage {
            role: EventRole::User,
            content: user_prompt,
            reasoning_content: None,
            reasoning_items: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
            images: Vec::new(),
        }],
        tools: Vec::new(),
        disable_tool_calls: false,
        temperature: 0.1,
        max_tokens: DREAM_MAX_OUTPUT_TOKENS,
        enable_streaming: cfg.provider.enable_streaming,
        enable_prompt_caching: false,
        sticky_session_routing: false,
        provider_sort: cfg.provider.provider_sort.clone(),
        reasoning_effort: None,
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

    let llm_out = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        let mut stream = runtime.provider.stream_chat(req, cancel.clone()).await?;
        let mut text = String::new();
        let mut usage = UsageStats::default();
        while let Some(item) = stream.next().await {
            match item? {
                LlmDelta::Text(t) => text.push_str(&t),
                LlmDelta::Usage(u) => usage = u,
                LlmDelta::Thinking(_)
                | LlmDelta::ReasoningItem(_)
                | LlmDelta::ToolCallComplete(_)
                | LlmDelta::Done { .. } => {}
            }
        }
        Ok::<(String, UsageStats), zenko_core::ZenkoError>((text, usage))
    })
    .await;

    let (raw_text, usage) = match llm_out {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => {
            rec.status = "hygiene_only".into();
            rec.detail = Some(format!("Dream LLM skipped ({e}); Stage-0 hygiene persisted"));
            return Ok(None);
        }
        Err(_) => {
            rec.status = "hygiene_only".into();
            rec.detail = Some("Dream LLM timed out; Stage-0 hygiene persisted".into());
            return Ok(None);
        }
    };

    if usage.prompt_tokens > 0 || usage.completion_tokens > 0 || usage.cost_usd > 0.0 {
        let overhead_toks = usage.prompt_tokens.saturating_add(usage.completion_tokens) as i64;
        if overhead_toks > 0 && cfg.economy.enabled {
            let _ = runtime.store.record_economy_ledger_event(
                &default_proj_scope,
                zenko_core::EconomyLedgerKind::OverheadDream,
                overhead_toks,
                -usage.cost_usd.abs(),
                &format!("Dream cycle ({model})"),
            );
        }
        let _ = runtime
            .store
            .record_usage("dream", &cfg.provider.kind, &model, &usage);
    }

    let Some(parsed) = parse_dream_json(&raw_text) else {
        rec.status = "hygiene_only".into();
        rec.detail = Some("Dream model emitted non-JSON output; Stage-0 hygiene persisted".into());
        return Ok(None);
    };

    // Stage 2: Load active suppression tombstones so explicitly forgotten topics are never
    // resurrected into SQLite memories, MEMORY.md/USER.md/PROJECT_MEMORY.md, or proposed skills.
    let active_tombstones = runtime
        .store
        .list_suppression_tombstones(200)
        .unwrap_or_default();
    let tombstone_ids: std::collections::HashSet<&str> = active_tombstones
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    let suppressed_topics: Vec<String> = active_tombstones
        .iter()
        .filter_map(|t| extract_tombstone_topic(&t.content))
        .collect();

    // Deterministic ID archival + contradiction resolution + scoped upsert + doc patching
    let mut invalidated_scopes: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    for obsolete_id in parsed.archive_ids.into_iter().take(16) {
        let trimmed = obsolete_id.trim();
        if trimmed.is_empty() || tombstone_ids.contains(trimmed) {
            continue;
        }
        // Kernel Authority Lock: Dream background passes cannot archive immutable or
        // human-spec / user-rule memories via blind `archive_ids`.
        if let Ok(Some(existing)) = runtime.store.get_memory(trimmed)
            && !zenko_memory::can_supersede_memory(
                zenko_memory::SourceTrust::AgentInferred.as_str(),
                MemoryKind::Project.as_str(),
                &existing.source_trust,
                existing.kind.as_str(),
                existing.immutable,
            )
        {
            continue;
        }
        if runtime.store.archive_memory(trimmed).unwrap_or(false) {
            rec.memories_archived += 1;
            let old_uri = format!("{}memories/{trimmed}", zenko_core::CONTEXT_URI_SCHEME);
            let _ = runtime.store.mark_tier_uri_and_ancestors_dirty(&old_uri);
            let _ = runtime.store.propagate_supersession_staleness(&old_uri, 2);
            invalidated_scopes.insert(default_proj_scope.clone());
            invalidated_scopes.insert(MEMORY_SCOPE_GLOBAL.to_string());
        }
    }

    for mem in parsed.memories.into_iter().take(16) {
        if mem.title.trim().is_empty() || mem.content.trim().is_empty() {
            continue;
        }
        if text_matches_suppressed_topics(
            &format!("{} {}", mem.title, mem.content),
            &suppressed_topics,
        ) {
            continue;
        }
        // MIND Anti-Poisoning Guard: drop any Dream-extracted memory carrying stealth Unicode,
        // Base64 smuggling, or compositional hijack directives before persistence.
        if !zenko_core::screen_text_with_mind(&mem.title).allowed
            || !zenko_core::screen_text_with_mind(&mem.content).allowed
        {
            continue;
        }
        // Hard-Literal Provenance Guard (MemKernel P3): reject Dream-extracted memories containing
        // ungrounded ports, versions, error codes, or file paths absent from session transcripts
        // and orientation memories (with ±5-year calendar anchor tolerance).
        let candidate_full = format!("{} {}", mem.title, mem.content);
        if !zenko_memory::verify_hard_literal_provenance(
            &candidate_full,
            &[
                transcript.as_str(),
                orientation_block.as_str(),
                today_iso.as_str(),
            ],
        )
        .allowed
        {
            continue;
        }

        let kind = MemoryKind::from_str_loose(&mem.kind);
        let scope = match mem.scope.trim().to_ascii_lowercase().as_str() {
            "global" => MEMORY_SCOPE_GLOBAL.to_string(),
            "project" => mem
                .source_session_id
                .as_deref()
                .and_then(|sid| session_scope_map.get(sid))
                .cloned()
                .unwrap_or_else(|| default_proj_scope.clone()),
            _ => match kind {
                MemoryKind::User => MEMORY_SCOPE_GLOBAL.to_string(),
                _ => default_proj_scope.clone(),
            },
        };

        // Contradiction resolution: archive superseded older facts in the same scope and capture
        // their IDs so explicit `Supersedes` edges and staleness propagation link new -> old.
        let mut superseded_old_ids: Vec<String> = Vec::new();
        if let Some(sup_q) = mem
            .supersedes_query
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let scope_arg = match scope == MEMORY_SCOPE_GLOBAL {
                true => None,
                false => Some(scope.as_str()),
            };
            let include_global = scope == MEMORY_SCOPE_GLOBAL;
            if let Ok(mut old_hits) =
                runtime
                    .store
                    .search_memory_hybrid(sup_q, scope_arg, include_global, None, 2)
            {
                // Chronological Freshness Guard: never archive newer entries if the proposed fact
                // reverts to literals exclusive to an older sibling.
                old_hits.sort_by(|a, b| a.entry.created_at.cmp(&b.entry.created_at));
                let freshness_ok = match old_hits.len() {
                    0 | 1 => true,
                    _ => {
                        let newest = &old_hits[old_hits.len() - 1].entry;
                        let older_texts: Vec<String> = old_hits[..old_hits.len() - 1]
                            .iter()
                            .map(|h| format!("{} {}", h.entry.title, h.entry.content))
                            .collect();
                        let older_refs: Vec<&str> =
                            older_texts.iter().map(String::as_str).collect();
                        let newest_text = format!("{} {}", newest.title, newest.content);
                        zenko_memory::check_chronological_supersede_freshness(
                            &older_refs,
                            &newest_text,
                            &candidate_full,
                        )
                    }
                };
                if freshness_ok {
                    for old in old_hits {
                        if old.entry.scope == scope
                            && zenko_memory::can_supersede_memory(
                                zenko_memory::SourceTrust::AgentInferred.as_str(),
                                kind.as_str(),
                                &old.entry.source_trust,
                                old.entry.kind.as_str(),
                                old.entry.immutable,
                            )
                            && runtime.store.archive_memory(&old.entry.id).unwrap_or(false)
                        {
                            rec.memories_archived += 1;
                            superseded_old_ids.push(old.entry.id);
                        }
                    }
                }
            }
        }

        if let Ok(up) = runtime.store.upsert_memory_dedup_with_secrets(
            &scope,
            kind.as_str(),
            &mem.title,
            &mem.content,
            mem.salience,
            mem.source_session_id.as_deref(),
            None,
            cfg.memory.dedup_enabled,
            &known_secrets,
        ) {
            let new_uri = format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, up.entry.id);
            let _ = runtime.store.mark_tier_uri_and_ancestors_dirty(&new_uri);
            if let Some(sid) = mem
                .source_session_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = runtime.store.upsert_context_relation(
                    &new_uri,
                    &format!("{}sessions/{sid}", zenko_core::CONTEXT_URI_SCHEME),
                    zenko_core::ContextRelationKind::DerivedFrom,
                    "Dream consolidated memory from session",
                    None,
                );
            }
            for old_id in &superseded_old_ids {
                if old_id == &up.entry.id {
                    continue;
                }
                let old_uri = format!("{}memories/{old_id}", zenko_core::CONTEXT_URI_SCHEME);
                let _ = runtime.store.upsert_context_relation(
                    &new_uri,
                    &old_uri,
                    zenko_core::ContextRelationKind::Supersedes,
                    "Dream consolidation superseded older memory",
                    Some(1.0),
                );
                let _ = runtime.store.mark_tier_uri_and_ancestors_dirty(&old_uri);
                let _ = runtime.store.propagate_supersession_staleness(&old_uri, 2);
                invalidated_scopes.insert(scope.clone());
            }
            match up.merged {
                true => {
                    rec.memories_merged += 1;
                    invalidated_scopes.insert(scope.clone());
                }
                false => rec.memories_added += 1,
            }
        }
    }
    for scope in invalidated_scopes {
        let _ = zenko_memory::invalidate_mental_models_for_scope(&runtime.store, &scope);
    }

    if cfg.memory.dream_auto_patch_docs {
        let mut diffs = Vec::new();
        for patch in parsed.doc_patches.into_iter().take(4) {
            let doc_name = match patch.doc.trim() {
                "USER.md" => "USER.md",
                "MEMORY.md" => "MEMORY.md",
                PROJECT_MEMORY_DOC_NAME => PROJECT_MEMORY_DOC_NAME,
                _ => continue,
            };
            if patch.new_text.trim().is_empty()
                || text_matches_suppressed_topics(&patch.new_text, &suppressed_topics)
                || !zenko_core::screen_text_with_mind(&patch.new_text).allowed
            {
                continue;
            }
            let target_ws = patch
                .source_session_id
                .as_deref()
                .and_then(|sid| session_ws_map.get(sid))
                .unwrap_or(&ws);
            let doc_mgr = SnapshotManager::new(cfg.resolved_data_dir(), target_ws)
                .with_hub_dir(cfg.resolved_hub_dir());
            let res = match patch.action.trim().to_ascii_lowercase().as_str() {
                "patch" => match patch.old_text.as_deref().filter(|s| !s.trim().is_empty()) {
                    Some(old) => {
                        if !zenko_memory::evaluate_consolidation_guard(&[old], &patch.new_text)
                            .allowed
                        {
                            continue;
                        }
                        doc_mgr
                            .patch_doc_with_secrets(
                                doc_name,
                                old,
                                &patch.new_text,
                                "dream",
                                &known_secrets,
                            )
                            .map(|(d, _)| (d, true))
                    }
                    None => continue,
                },
                _ => doc_mgr
                    .append_doc_guarded_with_secrets(doc_name, &patch.new_text, "dream", &known_secrets)
                    .map(|(d, _, added)| (d, added)),
            };
            if let Ok((diff, changed)) = res
                && changed {
                    rec.docs_patched += 1;
                    if !diff.is_empty() {
                        diffs.push(diff);
                    }
                }
        }
        if !diffs.is_empty() {
            rec.diff_preview = Some(compact_preview(&diffs.join("\n"), 2_000));
        }
        // Re-check doc compression right after Stage-1 doc patches in case new bullets pushed a doc over threshold.
        let (post_compressed, _) =
            auto_compress_bloated_memory_docs(&stage0_mgr, cfg.context.concise_mode);
        rec.docs_patched += post_compressed;
    }

    if cfg.skills.dream_propose_skills {
        let existing_slugs: std::collections::HashSet<String> = snapshot
            .skills
            .iter()
            .map(|s| s.slug.to_ascii_lowercase())
            .collect();
        for prop in parsed
            .proposed_skills
            .into_iter()
            .take(DREAM_MAX_PROPOSED_SKILLS)
        {
            let slug = prop.slug.trim();
            if slug.is_empty()
                || prop.content.trim().is_empty()
                || existing_slugs.contains(&slug.to_ascii_lowercase())
                || text_matches_suppressed_topics(
                    &format!("{} {} {}", prop.name, prop.description, prop.content),
                    &suppressed_topics,
                )
            {
                continue;
            }
            let (status, enabled) = match cfg.skills.require_approval {
                true => (SkillStatus::Draft, false),
                false => (SkillStatus::Active, true),
            };
            if let Ok((saved, _)) = runtime.snapshots.create_skill_structured(
                slug,
                match prop.name.trim().is_empty() {
                    true => None,
                    false => Some(prop.name.trim()),
                },
                prop.description.trim(),
                prop.content.trim(),
                enabled,
                status,
                SkillAuthor::Dream,
                &prop.triggers,
                &prop.allowed_tools,
                "dream_propose",
                &known_secrets,
                cfg.skills.max_history_snapshots,
            ) {
                let lint_errs = zenko_memory::lint_skill(&saved, &snapshot.skills, None)
                    .into_iter()
                    .any(|f| f.severity == SkillLintSeverity::Error);
                if lint_errs {
                    let _ = runtime.snapshots.delete_skill(&saved.slug);
                    continue;
                }
                rec.skills_proposed += 1;
                if let Some(first_sess) = sessions.first() {
                    let _ = runtime.store.upsert_context_relation(
                        &format!("{}skills/{}", zenko_core::CONTEXT_URI_SCHEME, saved.slug),
                        &format!("{}sessions/{}", zenko_core::CONTEXT_URI_SCHEME, first_sess.id),
                        zenko_core::ContextRelationKind::DerivedFrom,
                        "Dream extracted reusable skill draft from session",
                        None,
                    );
                }
                runtime.notify_skill_updated(&saved.slug, "proposed", saved.status.as_str());
            }
        }

        // Stage SkillOpt-gated reviewable patch proposals against existing skills (bounded by
        // `edit_budget`, checked through security/lint/quality/trigger/`evalkit`, logging rejected
        // edits into `skill_opt_rejected_edits`; never auto-applied until operator approval).
        let scanned_session_ids: Vec<String> = sessions
            .iter()
            .take(processed_count)
            .map(|s| s.id.clone())
            .collect();
        let known_tool_set: std::collections::BTreeSet<String> = runtime
            .tools
            .specs()
            .into_iter()
            .map(|s| s.name)
            .collect();
        let dream_cancel = CancellationToken::new();
        for pp in parsed.proposed_skill_patches.into_iter().take(patch_budget) {
            let slug = pp.slug.trim();
            if slug.is_empty() || pp.old_text.trim().is_empty() || pp.new_text.trim().is_empty() {
                continue;
            }
            let reason_str = match pp.reason.trim().is_empty() {
                true => "Dream friction-driven skill refinement",
                false => pp.reason.trim(),
            };
            let (eff_old, eff_new) = match (
                pp.old_text.trim().is_empty(),
                pp.learned_note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            ) {
                (true, Some(note)) => {
                    let Some(existing_doc) = snapshot
                        .skills
                        .iter()
                        .find(|s| s.slug.eq_ignore_ascii_case(slug))
                    else {
                        continue;
                    };
                    let lines: Vec<String> = note
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(String::from)
                        .collect();
                    let updated =
                        zenko_memory::upsert_protected_learned_block(&existing_doc.content, &lines);
                    if updated == existing_doc.content {
                        continue;
                    }
                    (existing_doc.content.clone(), updated)
                }
                _ => (pp.old_text.clone(), pp.new_text.clone()),
            };
            let Ok(evidence) = crate::skill_opt::validate_and_gate_proposed_patch(
                &runtime.store,
                &runtime.snapshots,
                &cfg.skills,
                &cfg.policy,
                &known_secrets,
                Some(&known_tool_set),
                &ws,
                slug,
                &eff_old,
                &eff_new,
                reason_str,
                &dream_cancel,
            )
            .await
            else {
                continue;
            };
            let evidence_json = serde_json::to_string(&evidence).ok();
            if let Ok(diff_preview) = runtime.snapshots.preview_skill_patch(
                slug,
                &eff_old,
                &eff_new,
                &known_secrets,
            ) && let Ok(staged) = runtime.store.upsert_skill_patch_proposal_with_evidence(
                slug,
                reason_str,
                &eff_old,
                &eff_new,
                &diff_preview,
                SkillAuthor::Dream,
                &scanned_session_ids,
                evidence_json.as_deref(),
            ) {
                rec.skills_proposed += 1;
                if let Some(first_sess) = sessions.first() {
                    let _ = runtime.store.upsert_context_relation(
                        &format!("{}skills/{}", zenko_core::CONTEXT_URI_SCHEME, staged.slug),
                        &format!("{}sessions/{}", zenko_core::CONTEXT_URI_SCHEME, first_sess.id),
                        zenko_core::ContextRelationKind::DerivedFrom,
                        "Dream SkillOpt-validated skill patch proposal from session",
                        None,
                    );
                }
                runtime.notify_skill_updated(&staged.slug, "patch_proposed", "pending");
            }
        }
    }

    // Target 3 (Declarative Workflows): validate DAG + ExecPolicy safety on commands and save
    // strictly as `Draft` for operator approval.
    let mut workflows_proposed = 0usize;
    for pw in parsed
        .proposed_workflows
        .into_iter()
        .take(DREAM_MAX_PROPOSED_WORKFLOWS)
    {
        if pw.slug.trim().is_empty() || pw.stages.is_empty() {
            continue;
        }
        let commands_safe = pw.stages.iter().all(|st| match st.kind {
            WorkflowStageKind::Deterministic | WorkflowStageKind::VerifyGate => {
                crate::policy::evaluate_verify_command_safety(&cfg.policy, &st.command).is_ok()
            }
            WorkflowStageKind::ParallelFanOut => st
                .parallel_commands
                .iter()
                .all(|argv| crate::policy::evaluate_verify_command_safety(&cfg.policy, argv).is_ok()),
            WorkflowStageKind::AgentLoop => true,
        });
        if !commands_safe {
            continue;
        }
        let has_agent_stage = pw
            .stages
            .iter()
            .any(|s| s.kind == WorkflowStageKind::AgentLoop);
        let candidate = WorkflowSpec {
            slug: pw.slug,
            stable_id: None,
            name: match pw.name.trim().is_empty() {
                true => "Dream Proposed Workflow".into(),
                false => pw.name,
            },
            description: match pw.description.trim().is_empty() {
                true => "Proposed by Dream consolidation from recent sessions".into(),
                false => pw.description,
            },
            triggers: pw.triggers,
            status: WorkflowStatus::Draft,
            source: WorkflowSource::Global,
            author: SkillAuthor::Dream,
            auto_checkpoint: has_agent_stage,
            rollback_on_failure: false,
            stages: pw.stages,
            updated_at: None,
        };
        if let Ok(clean_slug) = zenko_memory::sanitize_workflow_slug(&candidate.slug)
            && runtime
                .get_workflow(Some(&ws), &clean_slug)
                .ok()
                .flatten()
                .is_none()
            && let Ok(saved) = runtime.save_workflow(Some(&ws), candidate, false)
        {
            workflows_proposed += 1;
            if let Some(first_sess) = sessions.first() {
                let _ = runtime.store.upsert_context_relation(
                    &format!("{}workflows/{}", zenko_core::CONTEXT_URI_SCHEME, saved.slug),
                    &format!("{}sessions/{}", zenko_core::CONTEXT_URI_SCHEME, first_sess.id),
                    zenko_core::ContextRelationKind::DerivedFrom,
                    "Dream proposed declarative DAG workflow draft from session",
                    None,
                );
            }
        }
    }

    // Target 3b (Declarative Workflow Refinements): apply metadata/trigger patches via
    // `patch_workflow` (enforces DAG + ExecPolicy + `.history/` rollback snapshot automatically).
    for wp in parsed
        .proposed_workflow_patches
        .into_iter()
        .take(zenko_core::DREAM_MAX_PROPOSED_WORKFLOW_PATCHES)
    {
        let slug = wp.slug.trim();
        if slug.is_empty() {
            continue;
        }
        let has_delta = wp.description.as_deref().is_some_and(|d| !d.trim().is_empty())
            || !wp.add_triggers.is_empty()
            || !wp.remove_triggers.is_empty()
            || wp.auto_checkpoint.is_some();
        if !has_delta {
            continue;
        }
        let patch = zenko_core::WorkflowPatchSpec {
            description: wp.description,
            add_triggers: wp.add_triggers,
            remove_triggers: wp.remove_triggers,
            auto_checkpoint: wp.auto_checkpoint,
            ..zenko_core::WorkflowPatchSpec::default()
        };
        if let Ok((patched, _snap)) = runtime.patch_workflow(Some(&ws), slug, patch) {
            workflows_proposed += 1;
            if let Some(first_sess) = sessions.first() {
                let reason = match wp.reason.trim().is_empty() {
                    true => "Dream refined workflow metadata/triggers",
                    false => wp.reason.trim(),
                };
                let _ = runtime.store.upsert_context_relation(
                    &format!("{}workflows/{}", zenko_core::CONTEXT_URI_SCHEME, patched.slug),
                    &format!("{}sessions/{}", zenko_core::CONTEXT_URI_SCHEME, first_sess.id),
                    zenko_core::ContextRelationKind::DerivedFrom,
                    reason,
                    None,
                );
            }
        }
    }

    let mut research_consolidated = 0usize;
    if cfg.research_vault.enabled && cfg.research_vault.dream_consolidation {
        for rt_item in parsed
            .research_topics
            .into_iter()
            .take(RESEARCH_VAULT_DREAM_MAX_TOPICS_PER_RUN)
        {
            if rt_item.title.trim().is_empty() || rt_item.summary.trim().is_empty() {
                continue;
            }
            let sources: Vec<ResearchSourceInput> = rt_item
                .urls
                .into_iter()
                .filter(|u| {
                    let t = u.trim();
                    t.starts_with("http://") || t.starts_with("https://")
                })
                .map(|u| ResearchSourceInput {
                    url: u,
                    title: None,
                    source_tier: None,
                    role: ResearchSourceRole::Primary,
                    pinned: false,
                    etag: None,
                    last_modified: None,
                    content_sha256: None,
                    http_status: None,
                    engine_consensus: None,
                    text_density: None,
                    chunks: Vec::new(),
                })
                .collect();
            let claims: Vec<ResearchClaim> = rt_item
                .claims
                .into_iter()
                .filter(|c| !c.trim().is_empty())
                .map(|stmt| ResearchClaim {
                    id: String::new(),
                    statement: stmt,
                    source_urls: sources.iter().take(2).map(|s| s.url.clone()).collect(),
                    confidence: zenko_core::RESEARCH_VAULT_DREAM_CLAIM_CONFIDENCE,
                    verified_at: Utc::now(),
                    status: ResearchClaimStatus::Active,
                    superseded_by: None,
                })
                .collect();
            if let Ok(detail) = runtime.store.upsert_research_topic(
                &ResearchTopicUpsertInput {
                    slug: (!rt_item.slug.trim().is_empty()).then_some(rt_item.slug),
                    title: rt_item.title,
                    category: (!rt_item.category.trim().is_empty()).then_some(rt_item.category),
                    volatility: ResearchVolatility::parse(&rt_item.volatility),
                    summary: rt_item.summary,
                    claims,
                    tags: rt_item.tags,
                    sources,
                    pinned: None,
                    trigger: Some("dream".into()),
                    delta_summary: rt_item.delta_summary,
                    supersede_claim_ids: Vec::new(),
                },
                &known_secrets,
            ) {
                let _ = zenko_memory::research_dossier::sync_topic_dossier(
                    &hub,
                    &detail,
                    &known_secrets,
                );
                if let Some(first_sess) = sessions.first() {
                    let _ = runtime.store.upsert_context_relation(
                        &format!(
                            "{}research/{}",
                            zenko_core::CONTEXT_URI_SCHEME,
                            detail.topic.slug
                        ),
                        &format!("{}sessions/{}", zenko_core::CONTEXT_URI_SCHEME, first_sess.id),
                        zenko_core::ContextRelationKind::DerivedFrom,
                        "Dream synthesized research dossier from session",
                        None,
                    );
                }
                research_consolidated += 1;
            }
        }
        if research_consolidated > 0
            && let Ok(all_rv) = runtime.store.list_research_topics(
                false,
                false,
                None,
                None,
                RESEARCH_VAULT_LIST_MAX_LIMIT,
            )
        {
            let _ = zenko_memory::research_dossier::rebuild_research_index(&hub, &all_rv);
        }
    }

    rec.detail = Some(format!(
        "Consolidated {} session(s): +{} added, {} merged, {} archived, {} doc patch(es), {} skill draft(s), {} workflow draft(s), {} research dossier(s), {} pinned refreshed, {} stale edge(s) pruned",
        rec.sessions_scanned,
        rec.memories_added,
        rec.memories_merged,
        rec.memories_archived,
        rec.docs_patched,
        rec.skills_proposed,
        workflows_proposed,
        research_consolidated,
        rv_refreshed_pinned,
        pruned_edges
    ));
    Ok(processed_latest_ts.map(|dt| dt.to_rfc3339()))
}

fn build_session_digest(
    sess: &Session,
    events: &[SessionEvent],
    proj_scope: &str,
    known_secrets: &[String],
) -> String {
    let mut out = format!(
        "### Session `{}` (title=\"{}\", channel={}, scope={}, updated={})\n",
        sess.id,
        compact_preview(&sess.title, 60),
        sess.channel,
        proj_scope,
        sess.updated_at.format("%Y-%m-%d")
    );
    // Prefer compacted checkpoints + user turns + brainstorm/plan notes + final assistant answers
    for ev in events.iter().rev().take(24).rev() {
        let line = match (ev.role, ev.kind) {
            (EventRole::System, EventKind::CompactionCheckpoint) => ev
                .content_json
                .get("summary")
                .and_then(|v| v.as_str())
                .map(|s| format!("- [CHECKPOINT] {}", compact_preview(s, 480))),
            (EventRole::System, EventKind::SystemNote) => {
                match ev.content_json.get("note_kind").and_then(|v| v.as_str()) {
                    Some(NOTE_KIND_BRAINSTORM_SPEC) => Some(format!(
                        "- [BRAINSTORM] {} -> {}",
                        compact_preview(
                            ev.content_json["spec"]["problem"].as_str().unwrap_or(""),
                            120
                        ),
                        ev.content_json["spec"]["selected_option_id"]
                            .as_str()
                            .unwrap_or("")
                    )),
                    Some(NOTE_KIND_EXECUTION_PLAN) => Some(format!(
                        "- [PLAN] {}",
                        compact_preview(
                            ev.content_json["plan"]["goal"].as_str().unwrap_or(""),
                            140
                        )
                    )),
                    Some(NOTE_KIND_CLARIFICATION_DECISION) => Some(format!(
                        "- [DECISION] {} -> {}",
                        compact_preview(
                            ev.content_json["decision"]["question"].as_str().unwrap_or(""),
                            120
                        ),
                        ev.content_json["decision"]["selected_option_id"]
                            .as_str()
                            .unwrap_or("")
                    )),
                    Some(NOTE_KIND_FRICTION_SIGNAL) => {
                        let errs = ev.content_json["tool_errors"].as_u64().unwrap_or(0);
                        let calls = ev.content_json["tool_calls"].as_u64().unwrap_or(0);
                        let failed: Vec<&str> = ev.content_json["failed_tools"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                            .unwrap_or_default();
                        let skills: Vec<&str> = ev.content_json["loaded_skills"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                            .unwrap_or_default();
                        Some(format!(
                            "- [FRICTION] recovered after {errs} errors/{calls} calls (failed=[{}], loaded_skills=[{}])",
                            failed.join(","),
                            skills.join(",")
                        ))
                    }
                    _ => None,
                }
            }
            (EventRole::User, _) => ev
                .content_json
                .get("text")
                .and_then(|v| v.as_str())
                .map(|s| format!("- [USER] {}", compact_preview(s, 260))),
            (EventRole::Assistant, EventKind::Message) => ev
                .content_json
                .get("text")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| format!("- [ASSISTANT] {}", compact_preview(s, 280))),
            _ => None,
        };
        if let Some(l) = line {
            out.push_str(&scrub_secrets(&l, known_secrets));
            out.push('\n');
            if out.len() > 2_600 {
                break;
            }
        }
    }
    out
}

/// Deterministically extracts the backtick-quoted erased topic from a `suppression_tombstone`
/// entry without regexes.
pub fn extract_tombstone_topic(content: &str) -> Option<String> {
    let (_, rest) = content.split_once(TOMBSTONE_TOPIC_PREFIX)?;
    let (topic, _) = rest.split_once('`')?;
    let trimmed = topic.trim();
    match trimmed.is_empty() {
        true => None,
        false => Some(trimmed.to_string()),
    }
}

fn normalized_content_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .filter_map(|raw| {
            let tok = raw.trim_matches(|c: char| c == '_' || c == '-').to_ascii_lowercase();
            match tok.len() >= 3 && !MEMORY_STOPWORDS.contains(&tok.as_str()) {
                true => Some(tok),
                false => None,
            }
        })
        .collect()
}

/// Returns `true` when candidate Dream memory/doc/skill text overlaps an active erasure
/// suppression tombstone (exact case-insensitive substring OR `>= 60%` content-token overlap).
pub fn text_matches_suppressed_topics(text: &str, suppressed_topics: &[String]) -> bool {
    if suppressed_topics.is_empty() || text.trim().is_empty() {
        return false;
    }
    let lower_text = text.to_ascii_lowercase();
    let text_tokens: std::collections::HashSet<String> =
        normalized_content_tokens(&lower_text).into_iter().collect();
    for topic in suppressed_topics {
        let lower_topic = topic.trim().to_ascii_lowercase();
        if lower_topic.is_empty() {
            continue;
        }
        if lower_text.contains(&lower_topic) {
            return true;
        }
        let topic_tokens = normalized_content_tokens(&lower_topic);
        if topic_tokens.len() >= 2 {
            let hits = topic_tokens
                .iter()
                .filter(|t| text_tokens.contains(t.as_str()))
                .count();
            if hits * 5 >= topic_tokens.len() * 3 {
                return true;
            }
        }
    }
    false
}

/// Deterministic zero-regex JSON object extractor supporting raw JSON or fenced ```json blocks.
fn parse_dream_json(raw: &str) -> Option<DreamExtractionPayload> {
    let trimmed = raw.trim();
    if let Ok(p) = serde_json::from_str::<DreamExtractionPayload>(trimmed) {
        return Some(p);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<DreamExtractionPayload>(&trimmed[start..=end]).ok()
}

fn skipped_record(trigger: &str, reason: &str) -> DreamRunRecord {
    let now = Utc::now();
    DreamRunRecord {
        id: new_id(),
        trigger: trigger.to_string(),
        status: "skipped".into(),
        model: None,
        sessions_scanned: 0,
        memories_added: 0,
        memories_merged: 0,
        memories_archived: 0,
        docs_patched: 0,
        skills_proposed: 0,
        diff_preview: None,
        detail: Some(reason.to_string()),
        started_at: now,
        finished_at: Some(now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_and_raw_dream_extraction_json_without_regex() {
        let fenced = "Here is the consolidation:\n```json\n{\"memories\":[{\"kind\":\"feedback\",\"scope\":\"global\",\"title\":\"No Mocks\",\"content\":\"Use real SQLite DBs in integration tests (2026-11-21)\",\"salience\":1.4,\"supersedes_query\":\"mock database\"}],\"doc_patches\":[{\"doc\":\"MEMORY.md\",\"action\":\"append\",\"new_text\":\"Prefer real SQLite tests\"}]}\n```\n";
        let parsed = parse_dream_json(fenced).expect("must parse fenced json");
        assert_eq!(parsed.memories.len(), 1);
        assert_eq!(parsed.memories[0].kind, "feedback");
        assert_eq!(
            parsed.memories[0].supersedes_query.as_deref(),
            Some("mock database")
        );
        assert_eq!(parsed.doc_patches.len(), 1);
        assert_eq!(parsed.doc_patches[0].doc, "MEMORY.md");
    }

    #[test]
    fn dream_auto_compresses_bloated_memory_doc_and_preserves_short_doc() {
        let dir = std::env::temp_dir().join(format!("zenko_dream_cmp_{}", zenko_core::new_id()));
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).expect("ws");
        let mgr = SnapshotManager::new(dir.join("data"), &ws);
        mgr.ensure_defaults().expect("defaults");

        // Short default docs stay untouched.
        let (count0, saved0) = auto_compress_bloated_memory_docs(&mgr, ConciseMode::Full);
        assert_eq!(count0, 0);
        assert_eq!(saved0, 0);

        // Bloated MEMORY.md (>= 65% of 1200-token cap) auto-compresses with a rollback snapshot!
        let mut bloated = String::from("# Long-Term Memory\n\n");
        for i in 0..36 {
            bloated.push_str(&format!(
                "- It is important to note that you should please make sure to run `cargo test --workspace` in order to verify rule {i} at `./crates/zenko-core/src/config.rs` prior to committing.\n"
            ));
        }
        bloated.push_str("\n```rust\nfn keep_verbatim() { let _ = \"please note that\"; }\n```\n");
        mgr.write_doc("MEMORY.md", &bloated).expect("write bloated");

        let (count1, saved1) = auto_compress_bloated_memory_docs(&mgr, ConciseMode::Full);
        assert_eq!(count1, 1);
        assert!(saved1 >= DREAM_AUTO_COMPRESS_MIN_SAVED_BYTES, "saved={saved1}");
        let compressed = mgr.read_doc("MEMORY.md").expect("read compressed");
        assert!(compressed.contains("# Long-Term Memory"));
        assert!(compressed.contains("`cargo test --workspace`"));
        assert!(compressed.contains("./crates/zenko-core/src/config.rs"));
        assert!(compressed.contains("let _ = \"please note that\";"));
        assert!(!mgr.list_doc_history(Some("MEMORY.md")).expect("hist").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn suppression_tombstone_blocks_dream_resurrection_and_survives_hygiene() {
        let content = format!(
            "User/agent explicitly {}legacy stripe webhook secret` (deleted 2 entries, 1 session vars; receipt `abc123`). Do not re-extract.",
            TOMBSTONE_TOPIC_PREFIX
        );
        let extracted = extract_tombstone_topic(&content).expect("topic extracted");
        assert_eq!(extracted, "legacy stripe webhook secret");

        let suppressed = vec![extracted];
        // Direct phrase match
        assert!(text_matches_suppressed_topics(
            "Remember the legacy stripe webhook secret in staging",
            &suppressed
        ));
        // Paraphrased >=60% content-token overlap match
        assert!(text_matches_suppressed_topics(
            "Stripe webhook legacy rotation notes for prod",
            &suppressed
        ));
        // Unrelated topic passes cleanly
        assert!(!text_matches_suppressed_topics(
            "SQLite WAL busy timeout configured to 5000ms",
            &suppressed
        ));

        // Verify SQLite persists tombstone kind verbatim, hides it from normal search,
        // and protects it from Stage-0 memory hygiene archival.
        let dir = std::env::temp_dir().join(format!("zenko_tombstone_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let store = zenko_memory::SqliteStore::open(&dir.join("test.db")).expect("db");
        let up = store
            .upsert_memory_dedup(
                "project:demo",
                zenko_core::MEMORY_KIND_SUPPRESSION_TOMBSTONE,
                "Suppressed forgotten topic (abc123)",
                &content,
                0.1,
                None,
                None,
                true,
            )
            .expect("upsert tombstone");
        assert_eq!(up.entry.kind, zenko_core::MEMORY_KIND_SUPPRESSION_TOMBSTONE);

        let tombs = store.list_suppression_tombstones(50).expect("list tombs");
        assert_eq!(tombs.len(), 1);
        assert_eq!(
            extract_tombstone_topic(&tombs[0].content).as_deref(),
            Some("legacy stripe webhook secret")
        );

        let normal_hits = store
            .search_memory_hybrid("stripe webhook", Some("project:demo"), true, None, 10)
            .expect("search");
        assert!(
            normal_hits.is_empty(),
            "tombstones must never pollute normal search hits"
        );

        let hygiene = store.run_memory_hygiene(None).expect("hygiene");
        assert_eq!(hygiene.entries_archived, 0);
        assert_eq!(
            store.list_suppression_tombstones(50).expect("after hygiene").len(),
            1
        );

        // Phase 5: DreamExtractionPayload parses `proposed_workflow_patches` and `learned_note`
        let p5_json = r#"{"memories":[],"archive_ids":[],"doc_patches":[],"proposed_skills":[],"proposed_skill_patches":[{"slug":"rust-guide","old_text":"","new_text":"","learned_note":"- Always check WAL mode","reason":"recurring sqlite tip"}],"proposed_workflows":[],"proposed_workflow_patches":[{"slug":"rust-verify","description":"Updated desc","add_triggers":["run verify"],"remove_triggers":[],"auto_checkpoint":true,"reason":"improve adoption"}],"research_topics":[]}"#;
        let parsed: DreamExtractionPayload =
            serde_json::from_str(p5_json).expect("parse p5 dream json");
        assert_eq!(parsed.proposed_skill_patches[0].learned_note.as_deref(), Some("- Always check WAL mode"));
        assert_eq!(parsed.proposed_workflow_patches.len(), 1);
        assert_eq!(parsed.proposed_workflow_patches[0].slug, "rust-verify");
        assert_eq!(parsed.proposed_workflow_patches[0].add_triggers, vec!["run verify"]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
