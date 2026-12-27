//! Modular Context Assembly & Multi-Source Relevance Engine.
//!
//! Strictly separates two orthogonal concerns:
//! 1. **Instruction Precedence (`InstructionPrecedence`):** Determines which constraint wins when
//!    instructions conflict (`PlatformSafety > ActiveTaskState > ProjectRules > CompiledTruth >
//!    ScopedMemory > RuntimeSignals > UserDefaultsAndPersona`). Numerical relevance scores can
//!    NEVER override security, ExecPolicy, Plan Mode, or higher-precedence constraints.
//! 2. **Context Relevance (`retrieve_ranked_context`):** Multi-factor deterministic scoring across
//!    Repo Project Brain, Personal Hub Wiki, OKF Knowledge Catalog, SQLite Memories, and Progressive
//!    Skills so the agent loads strictly relevant context just-in-time while keeping Tier-1/Tier-2
//!    KV-cache prefixes 100% frozen.

use crate::compaction::estimate_text_tokens_calibrated;
use chrono::Utc;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    BrainPageStatus, BrainScope, CONTEXT_RETRIEVAL_DEFAULT_LIMIT, CONTEXT_RETRIEVAL_MAX_LIMIT,
    CONTEXT_SCORE_WEIGHT_AUTHORITY, CONTEXT_SCORE_WEIGHT_CONFIDENCE,
    CONTEXT_SCORE_WEIGHT_FRESHNESS, CONTEXT_SCORE_WEIGHT_RELEVANCE, CONTEXT_SCORE_WEIGHT_SCOPE,
    CONTEXT_TAIL_MAX_TOKENS, ContextRetrievalReport, ContextSourceKind, InstructionPrecedence,
    OkfFreshnessState, OkfTrustTier, RankedContextItem, SKILL_MATCH_IGNORED_TERMS,
    SKILL_MATCH_MIN_SCORE, SKILL_MATCH_WEIGHT_DESCRIPTION, SKILL_MATCH_WEIGHT_EXACT_TRIGGER,
    SKILL_MATCH_WEIGHT_SLUG_NAME, SKILL_MATCH_WEIGHT_TRIGGER_TERM, SkillStatus,
    TOOL_KNOWLEDGE_CATALOG, TOOL_MEMORY, TOOL_PROJECT_BRAIN, TOOL_RESEARCH_VAULT, TOOL_SKILL_VIEW,
    ZPOWERS_META_SKILL_SLUG, compact_preview,
};
use zenko_memory::algorithms::tokenize_terms;
use zenko_memory::brain::{has_hub_wiki, has_project_brain, search_brain_pages_scoped};
use zenko_memory::okf::{parse_okf_timestamp, search_okf_catalog};
use zenko_memory::{
    SkillDoc, SnapshotManager, SqliteStore, assess_cousin_entity_abstention,
    project_scope_for_workspace, rewrite_followup_query,
};

/// One volatile Tier-3 context fragment tagged with explicit precedence and drop policy.
#[derive(Debug, Clone)]
pub struct TailContextBlock {
    pub precedence: InstructionPrecedence,
    pub kind: &'static str,
    pub mandatory: bool,
    pub body: String,
    order: usize,
}

#[derive(Debug, Clone, Default)]
pub struct AssembledTailContext {
    pub rendered: String,
    pub estimated_tokens: usize,
    pub included_kinds: Vec<&'static str>,
    pub dropped_kinds: Vec<&'static str>,
}

/// Precedence-ordered, token-budgeted assembler for Tier-3 `<system_reminder>` tails.
/// Preserves Tier-1/Tier-2 KV-cache prefixes while guaranteeing mandatory safety/task blocks
/// are always placed first and never dropped under tail budget pressure.
#[derive(Debug, Default)]
pub struct TailContextBuilder {
    blocks: Vec<TailContextBlock>,
}

impl TailContextBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(
        &mut self,
        precedence: InstructionPrecedence,
        kind: &'static str,
        mandatory: bool,
        body: String,
    ) {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return;
        }
        let order = self.blocks.len();
        self.blocks.push(TailContextBlock {
            precedence,
            kind,
            mandatory,
            body: trimmed.to_string(),
            order,
        });
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Sorts deterministically by `(precedence_rank, insertion_order)` and enforces `max_tokens`.
    /// Mandatory blocks (e.g. `PlatformSafety`, `ActiveTaskState`, orchestrator hints) are NEVER
    /// dropped; optional lower-precedence blocks are dropped first when tail budget is tight.
    pub fn build(mut self, max_tokens: usize, bytes_per_token: f64) -> AssembledTailContext {
        if self.blocks.is_empty() {
            return AssembledTailContext::default();
        }
        self.blocks
            .sort_by_key(|b| (b.precedence.rank(), b.order));

        let budget = match max_tokens {
            0 => CONTEXT_TAIL_MAX_TOKENS,
            n => n,
        };
        let mut kept: Vec<TailContextBlock> = Vec::with_capacity(self.blocks.len());
        let mut dropped_kinds: Vec<&'static str> = Vec::new();
        let mut used_tokens = 0usize;

        for block in self.blocks {
            let tok = estimate_text_tokens_calibrated(&block.body, bytes_per_token).max(1);
            match block.mandatory || used_tokens.saturating_add(tok) <= budget {
                true => {
                    used_tokens = used_tokens.saturating_add(tok);
                    kept.push(block);
                }
                false => {
                    dropped_kinds.push(block.kind);
                }
            }
        }

        let included_kinds: Vec<&'static str> = kept.iter().map(|b| b.kind).collect();
        let rendered = kept
            .into_iter()
            .map(|b| b.body)
            .collect::<Vec<_>>()
            .join("\n\n");

        AssembledTailContext {
            rendered,
            estimated_tokens: used_tokens,
            included_kinds,
            dropped_kinds,
        }
    }
}

/// Computes the transparent weighted relevance score in `[0.0, 1.0]` using declarative weights.
pub fn compute_context_score(
    relevance: f64,
    scope_match: f64,
    authority: f64,
    freshness: f64,
    confidence: f64,
) -> f64 {
    let clamp01 = |v: f64| v.clamp(0.0, 1.0);
    (CONTEXT_SCORE_WEIGHT_RELEVANCE * clamp01(relevance))
        + (CONTEXT_SCORE_WEIGHT_SCOPE * clamp01(scope_match))
        + (CONTEXT_SCORE_WEIGHT_AUTHORITY * clamp01(authority))
        + (CONTEXT_SCORE_WEIGHT_FRESHNESS * clamp01(freshness))
        + (CONTEXT_SCORE_WEIGHT_CONFIDENCE * clamp01(confidence))
}

fn trust_authority(trust: OkfTrustTier) -> f64 {
    match trust {
        OkfTrustTier::Verified => 1.0,
        OkfTrustTier::Unverified => 0.78,
        OkfTrustTier::SourceDrifted => 0.45,
        OkfTrustTier::Deprecated => 0.20,
    }
}

fn freshness_factor(freshness: OkfFreshnessState, updated_iso: Option<&str>) -> f64 {
    match freshness {
        OkfFreshnessState::Fresh => 1.0,
        OkfFreshnessState::Unspecified => updated_iso
            .and_then(parse_okf_timestamp)
            .map(|ts| memory_age_freshness((Utc::now() - ts).num_days().max(0)))
            .unwrap_or(0.80),
        OkfFreshnessState::ExpiringSoon => 0.65,
        OkfFreshnessState::Stale => 0.35,
    }
}

/// Blends per-source normalized rank score with true query-term lexical coverage so a single
/// weak hit inside a small source cannot self-normalize to `relevance = 1.0`.
fn blended_relevance(raw_norm: f64, q_terms: &BTreeSet<String>, doc_text: &str) -> f64 {
    if q_terms.is_empty() {
        return raw_norm.clamp(0.15, 1.0);
    }
    let d_terms: BTreeSet<String> = tokenize_terms(doc_text).into_iter().collect();
    let coverage = (q_terms.intersection(&d_terms).count() as f64) / (q_terms.len() as f64);
    (0.55 * coverage + 0.45 * raw_norm.clamp(0.0, 1.0)).clamp(0.15, 1.0)
}

fn memory_age_freshness(age_days: i64) -> f64 {
    match age_days {
        d if d <= 7 => 1.0,
        d if d <= 30 => 0.85,
        d if d <= 90 => 0.65,
        _ => 0.45,
    }
}

/// Runs `retrieve_ranked_context` after resolving multi-turn follow-up pronouns, ordinals,
/// locatives, and ellipses against `recent_turns` via zero-LLM `rewrite_followup_query`.
pub fn retrieve_ranked_context_with_history(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    workspace_dir: &Path,
    hub_dir: &Path,
    query: &str,
    recent_turns: &[String],
    limit: usize,
) -> ContextRetrievalReport {
    let rewritten = rewrite_followup_query(query, recent_turns, &[]);
    retrieve_ranked_context(
        store,
        snapshots,
        workspace_dir,
        hub_dir,
        &rewritten.rewritten_query,
        limit,
    )
}

/// Unified multi-source context retrieval across:
/// 1. Repo Project Brain (`brain/`)
/// 2. Personal Hub Wiki (`hub:wiki/`)
/// 3. Repo OKF Knowledge Catalog (`knowledge/` / `docs/`)
/// 4. Scoped & Global SQLite Memories (`memory_entries`)
/// 5. Progressive Skills (`~/.zenko/skills` + repo `.zenko/skills`)
///
/// Pure deterministic Rust (zero LLM calls, zero regex) with explicit precedence tags and
/// ready-to-call `load_hint` instructions for just-in-time progressive disclosure.
pub fn retrieve_ranked_context(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    workspace_dir: &Path,
    hub_dir: &Path,
    query: &str,
    limit: usize,
) -> ContextRetrievalReport {
    let trimmed = query.trim();
    let project_scope = project_scope_for_workspace(workspace_dir);
    let cap = match limit {
        0 => CONTEXT_RETRIEVAL_DEFAULT_LIMIT,
        n => n.clamp(1, CONTEXT_RETRIEVAL_MAX_LIMIT),
    };
    if trimmed.is_empty() {
        return ContextRetrievalReport {
            query: String::new(),
            workspace_scope: project_scope,
            total_candidates: 0,
            items: Vec::new(),
        };
    }

    let mut items: Vec<RankedContextItem> = Vec::new();
    let per_source_cap = cap.max(6);
    let q_terms: BTreeSet<String> = tokenize_terms(trimmed).into_iter().collect();

    // 1. Repo Project Brain (`brain/`)
    if has_project_brain(workspace_dir) {
        let hits = search_brain_pages_scoped(
            workspace_dir,
            hub_dir,
            BrainScope::Workspace,
            trimmed,
            true,
            per_source_cap,
        );
        let max_raw = hits.first().map(|h| h.score).unwrap_or(1.0).max(1.0);
        for h in hits {
            let doc_text = format!(
                "{} {} {} {}",
                h.summary.id,
                h.summary.title,
                h.summary.tags.join(" "),
                h.summary.truth_preview
            );
            let rel = blended_relevance(h.score / max_raw, &q_terms, &doc_text);
            let scope_match = 1.0;
            let auth = match h.summary.status {
                BrainPageStatus::Active => trust_authority(h.summary.trust_tier).max(0.95),
                BrainPageStatus::Draft => 0.72,
                BrainPageStatus::Archived => 0.45,
            };
            let fresh = freshness_factor(h.summary.freshness, Some(&h.summary.updated));
            let conf = match h.summary.has_reversals {
                true => 0.95,
                false => 0.88,
            };
            let score = compute_context_score(rel, scope_match, auth, fresh, conf);
            items.push(RankedContextItem {
                source: ContextSourceKind::ProjectBrain,
                precedence: ContextSourceKind::ProjectBrain.precedence(),
                id: h.summary.id.clone(),
                title: h.summary.title,
                summary: h.summary.truth_preview,
                load_hint: format!(
                    "invoke_tool(tool=\"{TOOL_PROJECT_BRAIN}\", args={{\"scope\":\"workspace\",\"action\":\"read_page\",\"id\":\"{}\"}})",
                    h.summary.id
                ),
                score,
                relevance: rel,
                scope_match,
                authority: auth,
                freshness: fresh,
                confidence: conf,
                tags: h.summary.tags,
            });
        }
    }

    // 2. Personal Hub Wiki (`hub:wiki/`)
    if has_hub_wiki(hub_dir) {
        let hits = search_brain_pages_scoped(
            workspace_dir,
            hub_dir,
            BrainScope::Hub,
            trimmed,
            false,
            per_source_cap,
        );
        let max_raw = hits.first().map(|h| h.score).unwrap_or(1.0).max(1.0);
        for h in hits {
            let doc_text = format!(
                "{} {} {} {}",
                h.summary.id,
                h.summary.title,
                h.summary.tags.join(" "),
                h.summary.truth_preview
            );
            let rel = blended_relevance(h.score / max_raw, &q_terms, &doc_text);
            let scope_match = 0.70;
            let auth = trust_authority(h.summary.trust_tier).max(0.82);
            let fresh = freshness_factor(h.summary.freshness, Some(&h.summary.updated));
            let conf = 0.85;
            let score = compute_context_score(rel, scope_match, auth, fresh, conf);
            items.push(RankedContextItem {
                source: ContextSourceKind::HubWiki,
                precedence: ContextSourceKind::HubWiki.precedence(),
                id: h.summary.id.clone(),
                title: h.summary.title,
                summary: h.summary.truth_preview,
                load_hint: format!(
                    "invoke_tool(tool=\"{TOOL_PROJECT_BRAIN}\", args={{\"scope\":\"hub\",\"action\":\"read_page\",\"id\":\"{}\"}})",
                    h.summary.id
                ),
                score,
                relevance: rel,
                scope_match,
                authority: auth,
                freshness: fresh,
                confidence: conf,
                tags: h.summary.tags,
            });
        }
    }

    // 3. Repo OKF Knowledge Catalog
    let okf_hits = search_okf_catalog(workspace_dir, trimmed, None, false, per_source_cap);
    let okf_max = okf_hits.first().map(|h| h.score).unwrap_or(1.0).max(0.001);
    for h in okf_hits {
        let doc_text = format!("{} {} {}", h.summary.id, h.summary.title, h.summary.preview);
        let rel = blended_relevance(h.score / okf_max, &q_terms, &doc_text);
        let scope_match = 0.95;
        let auth = trust_authority(h.summary.trust_tier);
        let fresh = freshness_factor(h.summary.freshness, None);
        let conf = match h.summary.source_count > 0 {
            true => 0.92,
            false => 0.78,
        };
        let score = compute_context_score(rel, scope_match, auth, fresh, conf);
        items.push(RankedContextItem {
            source: ContextSourceKind::OkfCatalog,
            precedence: ContextSourceKind::OkfCatalog.precedence(),
            id: h.summary.id.clone(),
            title: h.summary.title,
            summary: h.summary.preview,
            load_hint: format!(
                "invoke_tool(tool=\"{TOOL_KNOWLEDGE_CATALOG}\", args={{\"action\":\"read\",\"id\":\"{}\"}})",
                h.summary.id
            ),
            score,
            relevance: rel,
            scope_match,
            authority: auth,
            freshness: fresh,
            confidence: conf,
            tags: vec![h.summary.doc_type],
        });
    }

    // 3b. Internal Research Vault (Hybrid SQLite FTS5 + TurboQuant RRF over curated web dossiers & URLs)
    if let Ok(rv_hits) = store.recall_research_vault(trimmed, None, per_source_cap) {
        let max_rv = rv_hits.first().map(|h| h.score).unwrap_or(1.0).max(0.001);
        for h in rv_hits {
            let doc_text = format!("{} {} {}", h.title, h.summary, h.matched_excerpt);
            let rel = blended_relevance(h.score / max_rv, &q_terms, &doc_text);
            let scope_match = zenko_core::RESEARCH_VAULT_CONTEXT_SCOPE_MATCH;
            let auth = h
                .value_score
                .clamp(zenko_core::RESEARCH_VAULT_CONTEXT_AUTH_MIN, 1.0);
            let fresh = h
                .freshness_score
                .clamp(zenko_core::RESEARCH_VAULT_CONTEXT_FRESH_MIN, 1.0);
            let conf = match h.claims_count > 0 {
                true => zenko_core::RESEARCH_VAULT_CONTEXT_CONF_WITH_CLAIMS,
                false => zenko_core::RESEARCH_VAULT_CONTEXT_CONF_NO_CLAIMS,
            };
            let score = compute_context_score(rel, scope_match, auth, fresh, conf);
            let hint = match h.topic_id.is_empty() {
                false => format!(
                    "{TOOL_RESEARCH_VAULT}(action=\"get\", slug=\"{}\")",
                    h.slug
                ),
                true => format!(
                    "{TOOL_RESEARCH_VAULT}(action=\"recall\", query=\"{}\")",
                    compact_preview(&h.title, 48).replace('"', "'")
                ),
            };
            items.push(RankedContextItem {
                source: ContextSourceKind::ResearchVault,
                precedence: ContextSourceKind::ResearchVault.precedence(),
                id: h.slug.clone(),
                title: h.title,
                summary: format!(
                    "[{} · {} url(s)] {}",
                    h.freshness_state.as_str(),
                    h.sources_count,
                    compact_preview(&h.matched_excerpt, 120)
                ),
                load_hint: hint,
                score,
                relevance: rel,
                scope_match,
                authority: auth,
                freshness: fresh,
                confidence: conf,
                tags: vec![h.category, h.freshness_state.as_str().to_string()],
            });
        }
    }

    // 3c. Verified Direct-Hit FAQs (`QAnything`, <50µs, numeric-conflict-safe)
    if let Ok(faq_hits) = store.match_faq(trimmed, Some(&project_scope), 2) {
        for fh in faq_hits.into_iter().filter(|h| h.direct_hit) {
            items.push(RankedContextItem {
                source: ContextSourceKind::ProjectMemory,
                precedence: ContextSourceKind::ProjectMemory.precedence(),
                id: format!("faq:{}", fh.entry.id),
                title: format!("[Verified FAQ] {}", fh.entry.question),
                summary: compact_preview(&fh.entry.answer, 180),
                load_hint: format!(
                    "invoke_tool(tool=\"{TOOL_MEMORY}\", args={{\"action\":\"faq_match\",\"query\":\"{}\"}})",
                    compact_preview(&fh.entry.question, 48).replace('"', "'")
                ),
                score: 0.99,
                relevance: fh.score,
                scope_match: 1.0,
                authority: 1.0,
                freshness: 1.0,
                confidence: 0.99,
                tags: vec!["faq".into(), "verified".into()],
            });
        }
    }

    // 4. Scoped & Global SQLite Memories (guarded by `MemR3` Cousin-Entity Abstention +
    //    MemKernel MVCC Cold History lookup when the query asks about prior/superseded values)
    let trimmed_low = trimmed.to_ascii_lowercase();
    let wants_mvcc_history = zenko_core::MEMORY_HISTORY_QUERY_CUES
        .iter()
        .any(|cue| trimmed_low.contains(cue));
    let mem_query_res = match wants_mvcc_history {
        true => store.search_memory_with_mvcc_history(
            trimmed,
            Some(&project_scope),
            true,
            Some(workspace_dir),
            per_source_cap,
        ),
        false => store.search_memory_hybrid(
            trimmed,
            Some(&project_scope),
            true,
            Some(workspace_dir),
            per_source_cap,
        ),
    };
    if let Ok(mem_hits) = mem_query_res {
        let abstention = assess_cousin_entity_abstention(trimmed, &mem_hits);
        let mem_hits = match abstention.should_abstain {
            true => Vec::new(),
            false => mem_hits,
        };
        let now = Utc::now();
        let max_mem = mem_hits.first().map(|h| h.score).unwrap_or(1.0).max(0.001);
        for h in mem_hits {
            let is_project = h.entry.scope == project_scope;
            let source = match is_project {
                true => ContextSourceKind::ProjectMemory,
                false => ContextSourceKind::GlobalMemory,
            };
            let doc_text = format!("{} {}", h.entry.title, h.entry.content);
            let rel = blended_relevance(h.score / max_mem, &q_terms, &doc_text);
            let scope_match = match is_project {
                true => 1.0,
                false => 0.55,
            };
            let auth = match is_project {
                true => 0.78,
                false => 0.62,
            };
            let age_days = h
                .entry
                .updated_at
                .or(h.entry.last_accessed_at)
                .map(|ts| (now - ts).num_days().max(0))
                .unwrap_or(0);
            let fresh = memory_age_freshness(age_days);
            let conf = (h.entry.salience / 2.0).clamp(0.4, 1.0);
            let score = compute_context_score(rel, scope_match, auth, fresh, conf);
            let auth_tier = zenko_memory::MemoryAuthorityTier::classify_raw(
                &h.entry.source_trust,
                h.entry.kind.as_str(),
            );
            let mut tags = vec![h.entry.kind.to_string(), h.entry.scope];
            if auth_tier == zenko_memory::MemoryAuthorityTier::Assistant {
                tags.push("assistant_origin".to_string());
            }
            items.push(RankedContextItem {
                source,
                precedence: source.precedence(),
                id: h.entry.id.clone(),
                title: h.entry.title.clone(),
                summary: compact_preview(&h.entry.content, 120),
                load_hint: format!(
                    "invoke_tool(tool=\"{TOOL_MEMORY}\", args={{\"action\":\"search\",\"query\":\"{}\"}})",
                    compact_preview(&h.entry.title, 48).replace('"', "'")
                ),
                score,
                relevance: rel,
                scope_match,
                authority: auth,
                freshness: fresh,
                confidence: conf,
                tags,
            });
        }
    }

    // 5. Progressive Skills (token overlap across slug, name, description, triggers)
    if !q_terms.is_empty()
        && let Ok(skills) = snapshots.list_skills()
    {
        for sk in skills
            .into_iter()
            .filter(|s| s.enabled && s.status == SkillStatus::Active)
        {
            let text = format!(
                "{} {} {} {}",
                sk.slug,
                sk.name,
                sk.description,
                sk.triggers.join(" ")
            );
            let s_terms: BTreeSet<String> = tokenize_terms(&text).into_iter().collect();
            let overlap = q_terms.intersection(&s_terms).count();
            if overlap == 0 {
                continue;
            }
            let rel = ((overlap as f64) / (q_terms.len() as f64)).clamp(0.15, 1.0);
            let scope_match = 0.80;
            let auth = 0.72;
            let fresh = 0.85;
            let conf = 0.85;
            let score = compute_context_score(rel, scope_match, auth, fresh, conf);
            items.push(RankedContextItem {
                source: ContextSourceKind::Skill,
                precedence: ContextSourceKind::Skill.precedence(),
                id: sk.slug.clone(),
                title: sk.name,
                summary: compact_preview(&sk.description, 120),
                load_hint: format!("{TOOL_SKILL_VIEW}(slug=\"{}\")", sk.slug),
                score,
                relevance: rel,
                scope_match,
                authority: auth,
                freshness: fresh,
                confidence: conf,
                tags: sk.triggers,
            });
        }
    }

    let total_candidates = items.len();
    items.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.precedence.rank().cmp(&b.precedence.rank()))
            .then_with(|| a.id.cmp(&b.id))
    });

    // MemKernel Stage-1 Epistemic Zero-Inject Gate: suppress context injection cleanly when even
    // the highest-scoring candidate sits below the relevance floor (`zero_inject_reads`).
    if items
        .first()
        .is_some_and(|top| top.score < zenko_core::CONTEXT_ZERO_INJECT_MIN_SCORE)
    {
        return ContextRetrievalReport {
            query: trimmed.to_string(),
            workspace_scope: project_scope,
            total_candidates,
            items: Vec::new(),
        };
    }

    // MemKernel P2 Read-Time Anti-Crowding Cap: reserve at most `max(1, cap / 3)` slots for
    // assistant-origin memories whenever unselected higher-authority items remain.
    items = apply_assistant_anti_crowding_cap(items, cap);

    // Closed-loop Rank-1 Woodbury Log-Det + AdaGReS redundancy-penalized selection + Twilight
    // heavy-hitter mass cutoff (suppresses cross-source semantic & lexical duplicates and noise tails).
    if items.len() > 1 {
        let scores: Vec<f64> = items.iter().map(|i| i.score).collect();
        let token_sets: Vec<BTreeSet<String>> = items
            .iter()
            .map(|i| {
                tokenize_terms(&format!("{} {}", i.title, i.summary))
                    .into_iter()
                    .collect()
            })
            .collect();
        // Compact 64-dim dense signed-hash projections for Rank-1 Woodbury Log-Det orthogonality
        let dense_vecs: Vec<Vec<f32>> = items
            .iter()
            .map(|i| {
                let mut v = vec![0.0f32; 64];
                for tok in tokenize_terms(&format!("{} {}", i.title, i.summary)) {
                    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
                    for b in tok.as_bytes() {
                        h ^= u64::from(*b);
                        h = h.wrapping_mul(0x0000_0100_0000_01b3);
                    }
                    let slot = (h as usize) & 63;
                    let sign = match (h >> 6) & 1 {
                        0 => 1.0f32,
                        _ => -1.0f32,
                    };
                    v[slot] += sign;
                }
                v
            })
            .collect();
        let logdet_order =
            crate::control_math::woodbury_logdet_select_indices(&scores, &dense_vecs, cap);
        let adagres_order = crate::control_math::adagres_select_default(&scores, &token_sets, cap);
        // Merge Log-Det primary diversity picks with AdaGReS top lexical picks, preserving cap.
        let mut selected_idx: Vec<usize> = Vec::with_capacity(cap);
        for idx in logdet_order.into_iter().chain(adagres_order) {
            if !selected_idx.contains(&idx) {
                selected_idx.push(idx);
                if selected_idx.len() >= cap {
                    break;
                }
            }
        }
        let mut diversified: Vec<RankedContextItem> = Vec::with_capacity(selected_idx.len());
        let mut slots: Vec<Option<RankedContextItem>> = items.into_iter().map(Some).collect();
        for idx in selected_idx {
            if let Some(item) = slots.get_mut(idx).and_then(Option::take) {
                diversified.push(item);
            }
        }
        let div_scores: Vec<f64> = diversified.iter().map(|i| i.score).collect();
        let keep = crate::control_math::twilight_prune_default(&div_scores);
        diversified.truncate(keep);
        items = diversified;
    } else {
        items.truncate(cap);
    }

    ContextRetrievalReport {
        query: trimmed.to_string(),
        workspace_scope: project_scope,
        total_candidates,
        items,
    }
}

/// MemKernel-style read-time anti-crowding cap: defers excess assistant-origin memories once
/// `max(1, cap / MEMORY_ASSISTANT_CROWDING_DIVISOR)` slots are filled so verbose assistant chatter
/// cannot crowd out higher-authority user rules, ADRs, verified FAQs, or tool evidence.
pub fn apply_assistant_anti_crowding_cap(
    items: Vec<RankedContextItem>,
    cap: usize,
) -> Vec<RankedContextItem> {
    if items.len() <= 1 || cap == 0 {
        return items;
    }
    let max_assistant = (cap / zenko_core::MEMORY_ASSISTANT_CROWDING_DIVISOR).max(1);
    let mut prioritized = Vec::with_capacity(items.len());
    let mut deferred_assistant = Vec::new();
    let mut assistant_taken = 0usize;
    for item in items {
        let is_assistant = item.tags.iter().any(|t| t == "assistant_origin");
        if is_assistant && assistant_taken >= max_assistant {
            deferred_assistant.push(item);
        } else {
            if is_assistant {
                assistant_taken += 1;
            }
            prioritized.push(item);
        }
    }
    prioritized.extend(deferred_assistant);
    prioritized
}

/// Deterministic zero-regex suffix check allowing exact matches and standard English inflections
/// (e.g., `test` <-> `tests`/`testing`, `debug` <-> `debugging`, `plan` <-> `planning`) without
/// loose prefix false positives (e.g., `form` != `format`).
fn skill_term_matches(query_term: &str, skill_term: &str) -> bool {
    if query_term == skill_term {
        return true;
    }
    let (short, long) = match query_term.len() <= skill_term.len() {
        true => (query_term, skill_term),
        false => (skill_term, query_term),
    };
    short.len() >= 4
        && long.starts_with(short)
        && matches!(
            &long[short.len()..],
            "s" | "es" | "ed" | "d" | "ing" | "er" | "ers" | "ged" | "ging" | "ned" | "ning"
        )
}

fn is_ignored_skill_term(term: &str) -> bool {
    SKILL_MATCH_IGNORED_TERMS.contains(&term) || zenko_memory::is_stopword(term)
}

/// Deterministic zero-regex word-boundary phrase check on lowercase ASCII/UTF-8 text so short
/// triggers like `"erd"` or `"ui"` never false-match inside `"yesterday"` or `"build"`.
pub fn contains_phrase_word_bounded(haystack_lower: &str, needle_lower: &str) -> bool {
    let needle = needle_lower.trim();
    if needle.is_empty() || haystack_lower.len() < needle.len() {
        return false;
    }
    let h_bytes = haystack_lower.as_bytes();
    let mut offset = 0usize;
    while let Some(rel) = haystack_lower[offset..].find(needle) {
        let start = offset + rel;
        let end = start + needle.len();
        let left_ok = start == 0 || !h_bytes[start - 1].is_ascii_alphanumeric();
        let right_ok = end == h_bytes.len() || !h_bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        offset = start.saturating_add(1);
    }
    false
}

/// Tokenizes skill/query terms with stopword filtering AND valid 2-char domain allowlist support
/// (`SKILL_MATCH_SHORT_ALLOWLIST`, e.g. `ui`, `qa`, `ci`, `db`, `go`, `rs`, `ts`, `py`).
fn tokenize_skill_terms(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    let flush = |buf: &mut String, dst: &mut BTreeSet<String>| {
        if !buf.is_empty() {
            let keep = match buf.len() {
                0 | 1 => false,
                2 => zenko_core::SKILL_MATCH_SHORT_ALLOWLIST
                    .binary_search(&buf.as_str())
                    .is_ok(),
                _ => !is_ignored_skill_term(buf.as_str()),
            };
            if keep {
                dst.insert(buf.clone());
            }
            buf.clear();
        }
    };
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Deterministic zero-regex extractor for file paths mentioned inside a user prompt
/// (used to evaluate `paths:` globs in skill YAML frontmatter).
pub fn extract_prompt_path_candidates(text: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for raw in text.split_whitespace() {
        let trimmed = raw
            .trim_matches(|c: char| {
                matches!(
                    c,
                    '`' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':' | '!' | '?'
                )
            })
            .trim_start_matches("./");
        if trimmed.len() < 3 || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            continue;
        }
        let has_slash = trimmed.contains('/');
        let has_ext = trimmed
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| {
                !stem.is_empty()
                    && (1..=6).contains(&ext.len())
                    && ext.bytes().all(|b| b.is_ascii_alphanumeric())
            });
        if (has_slash || has_ext) && !paths.iter().any(|p| p == trimmed) {
            paths.push(trimmed.to_string());
        }
    }
    paths
}

/// Rich deterministic skill match outcome carrying score, path-glob hits, and exact-match flag
/// so Turn-0 routing can perform SLM-safe high-confidence L1 auto-inlining and `context: fork` hints.
#[derive(Debug, Clone)]
pub struct SkillMatchResult<'a> {
    pub skill: &'a SkillDoc,
    pub score: u32,
    pub matched_paths: Vec<String>,
    pub exact_trigger_or_slug: bool,
}

/// Zero-token deterministic Turn-0 matcher that ranks active installed skills against a user
/// request using exact trigger phrases, trigger tokens, slug/name tokens, and description tokens.
/// Returns at most `max_results` skills scoring at least `SKILL_MATCH_MIN_SCORE`, ordered by
/// descending relevance score then ascending slug so Tier-3 `<recommended_skills>` is stable.
pub fn match_relevant_skills<'a>(
    user_text: &str,
    skills: &'a [SkillDoc],
    max_results: usize,
) -> Vec<&'a SkillDoc> {
    match_relevant_skills_with_adjustments(user_text, skills, max_results, None)
}

/// Closed-loop variant of `match_relevant_skills` that applies bounded observational Skill Lift
/// deltas (`+4` proven boost / `-4` drag demotion) strictly to already-matching skills so
/// unrelated skills never false-trigger while proven winners outrank high-friction drags.
pub fn match_relevant_skills_with_adjustments<'a>(
    user_text: &str,
    skills: &'a [SkillDoc],
    max_results: usize,
    score_adjustments: Option<&std::collections::BTreeMap<String, i32>>,
) -> Vec<&'a SkillDoc> {
    match_relevant_skills_with_session_state(user_text, skills, max_results, score_adjustments, None)
}

/// Session-aware variant of `match_relevant_skills_with_adjustments` enforcing **Loaded-Skill
/// Idempotence** (`tool-lattice` v0.0.6 pattern): excludes skills already loaded into the active
/// non-compacted session context so multi-turn follow-ups never waste tool calls & context tokens
/// re-loading the same skill.
pub fn match_relevant_skills_with_session_state<'a>(
    user_text: &str,
    skills: &'a [SkillDoc],
    max_results: usize,
    score_adjustments: Option<&std::collections::BTreeMap<String, i32>>,
    already_loaded_slugs: Option<&BTreeSet<String>>,
) -> Vec<&'a SkillDoc> {
    match_relevant_skills_detailed(
        user_text,
        skills,
        max_results,
        score_adjustments,
        already_loaded_slugs,
        &[],
    )
    .into_iter()
    .map(|m| m.skill)
    .collect()
}

/// Full precision Turn-0 skill matcher combining word-bounded exact triggers, stopword-filtered &
/// 2-char-allowlist tokens, `paths:` glob activation, Skill Lift deltas, loaded-skill idempotence,
/// and semantic duplicate suppression.
pub fn match_relevant_skills_detailed<'a>(
    user_text: &str,
    skills: &'a [SkillDoc],
    max_results: usize,
    score_adjustments: Option<&std::collections::BTreeMap<String, i32>>,
    already_loaded_slugs: Option<&BTreeSet<String>>,
    active_paths: &[String],
) -> Vec<SkillMatchResult<'a>> {
    if max_results == 0 || skills.is_empty() {
        return Vec::new();
    }
    let trimmed = user_text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let user_lower = trimmed.to_ascii_lowercase();
    let q_terms = tokenize_skill_terms(trimmed);
    let mut candidate_paths = extract_prompt_path_candidates(trimmed);
    for p in active_paths {
        let clean = p.trim().trim_start_matches("./");
        if !clean.is_empty() && !candidate_paths.iter().any(|x| x == clean) {
            candidate_paths.push(clean.to_string());
        }
    }
    if q_terms.is_empty() && candidate_paths.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<SkillMatchResult<'a>> = Vec::new();
    for sk in skills.iter().filter(|s| {
        s.enabled
            && s.status == SkillStatus::Active
            && s.slug != ZPOWERS_META_SKILL_SLUG
            && already_loaded_slugs.is_none_or(|loaded| {
                !loaded.contains(&s.slug) && !loaded.contains(&s.slug.to_ascii_lowercase())
            })
    }) {
        let mut score: u32 = 0;
        let mut exact_trigger_or_slug = false;
        let mut matched_paths: Vec<String> = Vec::new();

        // 1. Exact slug word-bounded match (strongest explicit intent)
        let slug_lower = sk.slug.to_ascii_lowercase();
        if contains_phrase_word_bounded(&user_lower, &slug_lower) {
            score = score.saturating_add(SKILL_MATCH_WEIGHT_EXACT_TRIGGER);
            exact_trigger_or_slug = true;
        }

        // 2. Word-bounded trigger phrases + stopword-filtered trigger token overlap
        for trigger in &sk.triggers {
            let trig_norm = trigger.trim().to_ascii_lowercase();
            let allow_short = trig_norm.len() == 2
                && zenko_core::SKILL_MATCH_SHORT_ALLOWLIST
                    .binary_search(&trig_norm.as_str())
                    .is_ok();
            if trig_norm.len() < 3 && !allow_short {
                continue;
            }
            if contains_phrase_word_bounded(&user_lower, &trig_norm) {
                score = score.saturating_add(SKILL_MATCH_WEIGHT_EXACT_TRIGGER);
                exact_trigger_or_slug = true;
            } else {
                let t_terms = tokenize_skill_terms(&trig_norm);
                let trig_hits = t_terms
                    .iter()
                    .filter(|st| q_terms.iter().any(|qt| skill_term_matches(qt, st)))
                    .count() as u32;
                let min_required = match t_terms.len() {
                    0 => u32::MAX,
                    1 => 1,
                    _ => 2,
                };
                if trig_hits >= min_required {
                    score = score
                        .saturating_add(trig_hits.saturating_mul(SKILL_MATCH_WEIGHT_TRIGGER_TERM));
                }
            }
        }

        // 3. `paths:` glob activation against prompt-referenced & active workspace paths
        if !sk.paths.is_empty() && !candidate_paths.is_empty() {
            for pat in &sk.paths {
                let clean_pat = pat.trim();
                if clean_pat.is_empty() {
                    continue;
                }
                let glob = zenko_tools::glob::CompiledGlob::compile(clean_pat);
                for cand in &candidate_paths {
                    if glob.matches(cand) && !matched_paths.iter().any(|m| m == cand) {
                        matched_paths.push(cand.clone());
                    }
                }
            }
            if !matched_paths.is_empty() {
                score = score.saturating_add(zenko_core::SKILL_MATCH_WEIGHT_PATH_GLOB);
            }
        }

        // 4. Slug/name & description stopword-filtered tokens
        let slug_name_terms = tokenize_skill_terms(&format!("{} {}", sk.slug, sk.name));
        let slug_hits = slug_name_terms
            .iter()
            .filter(|st| q_terms.iter().any(|qt| skill_term_matches(qt, st)))
            .count() as u32;
        score = score.saturating_add(slug_hits.saturating_mul(SKILL_MATCH_WEIGHT_SLUG_NAME));

        let desc_terms: BTreeSet<String> = tokenize_skill_terms(&sk.description)
            .into_iter()
            .filter(|t| !slug_name_terms.contains(t))
            .collect();
        let desc_hits = desc_terms
            .iter()
            .filter(|st| q_terms.iter().any(|qt| skill_term_matches(qt, st)))
            .count() as u32;
        score = score.saturating_add(desc_hits.saturating_mul(SKILL_MATCH_WEIGHT_DESCRIPTION));

        let effective_score = match (score > 0, score_adjustments) {
            (true, Some(adj)) => {
                let delta = adj.get(&slug_lower).copied().unwrap_or(0);
                i64::from(score).saturating_add(i64::from(delta)).max(0) as u32
            }
            _ => score,
        };

        if effective_score >= SKILL_MATCH_MIN_SCORE {
            scored.push(SkillMatchResult {
                skill: sk,
                score: effective_score,
                matched_paths,
                exact_trigger_or_slug,
            });
        }
    }

    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.skill.slug.cmp(&b.skill.slug))
    });

    // Autonomous Tier-2 Turn-0 deduplication: suppress lower-ranked skills whose instructions
    // semantically duplicate an already-selected higher-ranked skill for this turn.
    let mut selected: Vec<SkillMatchResult<'a>> = Vec::with_capacity(max_results);
    for item in scored {
        if selected.len() >= max_results {
            break;
        }
        let redundant = selected.iter().any(|prev| {
            zenko_memory::are_skills_semantically_redundant(
                item.skill,
                prev.skill,
                zenko_core::SKILL_OVERLAP_TURN0_SUPPRESS_THRESHOLD,
            )
        });
        if !redundant {
            selected.push(item);
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{BrainPageCategory, MemoryKind};
    use zenko_memory::brain::{create_brain_page_scoped, ingest_raw_source, lint_brain};

    #[test]
    fn tail_context_builder_enforces_precedence_order_and_never_drops_mandatory_blocks() {
        let mut builder = TailContextBuilder::new();
        builder.push(
            InstructionPrecedence::RuntimeSignals,
            "mailbox",
            false,
            "optional low priority chatter ".repeat(300),
        );
        builder.push(
            InstructionPrecedence::ActiveTaskState,
            "task_dag",
            true,
            "<active_task_dag>Keep step 1 done</active_task_dag>".into(),
        );
        builder.push(
            InstructionPrecedence::PlatformSafety,
            "plan_mode",
            true,
            "<plan_mode>STRICT READ-ONLY</plan_mode>".into(),
        );

        let assembled = builder.build(120, 4.0);
        assert_eq!(assembled.included_kinds, vec!["plan_mode", "task_dag"]);
        assert_eq!(assembled.dropped_kinds, vec!["mailbox"]);
        let idx_plan = assembled
            .rendered
            .find("<plan_mode>")
            .expect("plan_mode present");
        let idx_dag = assembled
            .rendered
            .find("<active_task_dag>")
            .expect("task_dag present");
        assert!(
            idx_plan < idx_dag,
            "PlatformSafety must always precede ActiveTaskState"
        );
    }

    #[test]
    fn unified_context_retrieval_ranks_project_brain_hub_wiki_and_scoped_memory() {
        let base = std::env::temp_dir().join(format!("zenko_ctx_eng_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        let data = base.join("data");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&hub).expect("hub");
        std::fs::create_dir_all(&data).expect("data");

        // Workspace Project Brain page
        let _ = create_brain_page_scoped(
            &ws,
            &hub,
            BrainScope::Workspace,
            "postgres-migrations",
            "PostgreSQL Migration Rules",
            BrainPageCategory::Decision,
            BrainPageStatus::Active,
            &["postgres".into(), "database".into()],
            "All PostgreSQL schema migrations use transactional SQL files.",
            "Adopted transactional migrations",
            "migrations/001.sql",
            &["auth-schema".into()],
            &[],
        )
        .expect("workspace brain");

        // Personal Hub Wiki raw drop + compiled page
        let raw_rel = ingest_raw_source(
            &ws,
            &hub,
            BrainScope::Hub,
            "karpathy-wiki-notes",
            "Karpathy LLM Wiki Notes",
            "https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f",
            "Compile raw sources into interlinked wiki pages with index.md and log.md.",
            &[],
        )
        .expect("ingest raw");
        let _ = create_brain_page_scoped(
            &ws,
            &hub,
            BrainScope::Hub,
            "llm-wiki-pattern",
            "LLM Wiki Architecture",
            BrainPageCategory::Concept,
            BrainPageStatus::Active,
            &["wiki".into(), "postgres".into()],
            "Use raw/, pages/, index.md, log.md, and lint for compounding knowledge.",
            "Compiled from Karpathy gist",
            &raw_rel,
            &[],
            &[],
        )
        .expect("hub wiki");

        // Lint confirms compiled raw source is recognized & missing workspace file is caught
        let hub_lint = lint_brain(&ws, &hub, BrainScope::Hub);
        assert_eq!(hub_lint.raw_sources_count, 1);
        assert!(hub_lint.uncompiled_raw_sources.is_empty());
        let ws_lint = lint_brain(&ws, &hub, BrainScope::Workspace);
        assert!(
            ws_lint
                .broken_links
                .iter()
                .any(|e| e.contains("auth-schema")),
            "lint must flag dangling affects target: {:?}",
            ws_lint.broken_links
        );
        assert!(
            ws_lint
                .missing_source_files
                .iter()
                .any(|f| f == "migrations/001.sql"),
            "lint must flag missing workspace source file"
        );

        let store = SqliteStore::open(&data.join("zenko.db")).expect("db");
        let proj_scope = project_scope_for_workspace(&ws);
        let _ = store.add_memory(
            &proj_scope,
            MemoryKind::Project.as_str(),
            "PostgreSQL Connection Pool",
            "Bounded pool size 16 for PostgreSQL queries.",
            1.4,
        );
        let snapshots = SnapshotManager::new(&data, &ws).with_hub_dir(&hub);

        let report = retrieve_ranked_context(&store, &snapshots, &ws, &hub, "PostgreSQL migrations", 8);
        assert!(report.total_candidates >= 2);
        assert_eq!(
            report.items[0].source,
            ContextSourceKind::ProjectBrain,
            "active repo Project Brain compiled truth must outrank hub/global items: {:?}",
            report.items
        );
        assert_eq!(report.items[0].precedence, InstructionPrecedence::CompiledTruth);
        assert!(report.items[0].load_hint.contains("read_page"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn match_relevant_skills_ranks_triggers_slugs_and_skips_inactive_or_meta_skills() {
        let mk = |slug: &str, name: &str, desc: &str, triggers: &[&str], enabled: bool, status: SkillStatus| SkillDoc {
            slug: slug.into(),
            name: name.into(),
            description: desc.into(),
            content: String::new(),
            enabled,
            status,
            author: zenko_core::SkillAuthor::User,
            source: zenko_core::SkillSource::Global,
            triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 100,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let skills = vec![
            mk(
                ZPOWERS_META_SKILL_SLUG,
                "Using ZPowers",
                "Bootstrap debugging and planning skill",
                &["debug"],
                true,
                SkillStatus::Active,
            ),
            mk(
                "zpowers-debug",
                "ZPowers Systematic Debugging",
                "Root-cause debugging and 3-strike breaker.",
                &[],
                true,
                SkillStatus::Active,
            ),
            mk(
                "zpowers-tdd",
                "ZPowers Test-Driven Development",
                "Red-Green-Refactor unit tests before fixing bugs.",
                &[],
                true,
                SkillStatus::Active,
            ),
            mk(
                "tailwind-ui",
                "Tailwind UI Polish",
                "Responsive CSS layouts and cards.",
                &["landing page", "tailwind"],
                true,
                SkillStatus::Active,
            ),
            mk(
                "disabled-debug",
                "Disabled Debugger",
                "Should never match when disabled.",
                &["debug"],
                false,
                SkillStatus::Active,
            ),
            mk(
                "draft-debug",
                "Draft Debugger",
                "Should never match when draft.",
                &["debug"],
                true,
                SkillStatus::Draft,
            ),
        ];

        let debug_hits = match_relevant_skills("Please debug this crashing login test suite", &skills, 4);
        let debug_slugs: Vec<&str> = debug_hits.iter().map(|s| s.slug.as_str()).collect();
        assert!(debug_slugs.contains(&"zpowers-debug"), "hits={debug_slugs:?}");
        assert!(debug_slugs.contains(&"zpowers-tdd"), "hits={debug_slugs:?}");
        assert!(!debug_slugs.contains(&ZPOWERS_META_SKILL_SLUG));
        assert!(!debug_slugs.contains(&"disabled-debug"));
        assert!(!debug_slugs.contains(&"draft-debug"));
        assert!(!debug_slugs.contains(&"tailwind-ui"));

        let ui_hits = match_relevant_skills("Build a new landing page with tailwind", &skills, 2);
        assert_eq!(ui_hits.first().map(|s| s.slug.as_str()), Some("tailwind-ui"));

        let unrelated = match_relevant_skills("Hello there!", &skills, 4);
        assert!(unrelated.is_empty());
    }

    #[test]
    fn match_relevant_skills_auto_suppresses_semantically_redundant_duplicates() {
        let make = |slug: &str, triggers: &[&str], body: &str| SkillDoc {
            slug: slug.into(),
            name: slug.into(),
            description: "Production Rust error safety and cargo verification discipline.".into(),
            content: body.into(),
            enabled: true,
            status: SkillStatus::Active,
            author: zenko_core::SkillAuthor::User,
            source: zenko_core::SkillSource::Global,
            triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 96,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let rust_primary = make(
            "rust-primary",
            &["rust compile error", "cargo check"],
            "Never call unwrap or expect in production Rust code. Propagate typed errors with the question mark operator, ok_or_else, or explicit match fallbacks. Borrow slices instead of cloning strings unnecessarily, and run cargo check and cargo test after edits.",
        );
        let rust_dup = make(
            "rust-duplicate",
            &["rust compile error"],
            "Do not call unwrap or expect in production Rust code. Propagate typed errors using question mark, ok_or_else, or explicit match fallbacks. Borrow slices instead of cloning strings unnecessarily, and run cargo check and cargo test after edits.",
        );
        let sql_distinct = make(
            "sqlite-wal-tuning",
            &["rust compile error"],
            "Configure SQLite WAL journal mode with bounded page cache, busy timeout, and periodic checkpoint truncation to avoid lock contention and runaway WAL growth.",
        );

        let catalog = [rust_primary, rust_dup, sql_distinct];
        let hits = match_relevant_skills(
            "Fix this rust compile error and run cargo check",
            &catalog,
            3,
        );
        let slugs: Vec<&str> = hits.iter().map(|s| s.slug.as_str()).collect();
        assert!(slugs.contains(&"rust-primary"), "primary must remain: {slugs:?}");
        assert!(
            !slugs.contains(&"rust-duplicate"),
            "semantic duplicate must be auto-suppressed on Turn-0: {slugs:?}"
        );
        assert!(
            slugs.contains(&"sqlite-wal-tuning"),
            "distinct matching skill must be preserved: {slugs:?}"
        );

        // Closed-loop Skill Lift adjustments boost proven winners and demote negative-lift drags
        // strictly among matching skills without ever false-triggering unrelated skills.
        let mut adj = std::collections::BTreeMap::new();
        adj.insert("sqlite-wal-tuning".to_string(), zenko_core::SKILL_LIFT_TURN0_BOOST_POINTS);
        adj.insert("rust-primary".to_string(), zenko_core::SKILL_LIFT_TURN0_PENALTY_POINTS);
        adj.insert("unrelated-boost".to_string(), zenko_core::SKILL_LIFT_TURN0_BOOST_POINTS);
        let adjusted = match_relevant_skills_with_adjustments(
            "Fix this rust compile error",
            &catalog,
            2,
            Some(&adj),
        );
        assert_eq!(
            adjusted.first().map(|s| s.slug.as_str()),
            Some("sqlite-wal-tuning"),
            "boosted skill must outrank demoted peer: {:?}",
            adjusted.iter().map(|s| &s.slug).collect::<Vec<_>>()
        );

        // Loaded-Skill Idempotence: once a skill is already loaded in the active session, Turn-0
        // skips recommending it again until Stage-B compaction or rewind clears `loaded_skills`.
        let mut loaded = BTreeSet::new();
        loaded.insert("rust-primary".to_string());
        let turn2_hits = match_relevant_skills_with_session_state(
            "Fix this rust compile error and run cargo check",
            &catalog,
            3,
            None,
            Some(&loaded),
        );
        assert!(
            !turn2_hits.iter().any(|s| s.slug == "rust-primary"),
            "already-loaded skill must not be re-recommended across turns: {:?}",
            turn2_hits.iter().map(|s| &s.slug).collect::<Vec<_>>()
        );
        assert!(
            turn2_hits.iter().any(|s| s.slug == "sqlite-wal-tuning"),
            "unloaded matching skill must still be recommended cleanly"
        );
    }

    #[test]
    fn multiword_browser_skill_triggers_do_not_false_trigger_on_native_desktop_app_requests() {
        let browser_skill = SkillDoc {
            slug: "browser-automation-core".into(),
            name: "Browser Automation Core".into(),
            description: "Drive headless Chromium sessions, inspect DOM snapshots, and fill forms."
                .into(),
            content: String::new(),
            enabled: true,
            status: SkillStatus::Active,
            author: zenko_core::SkillAuthor::Builtin,
            source: zenko_core::SkillSource::Builtin,
            triggers: vec![
                "open website".into(),
                "web app".into(),
                "fill form".into(),
                "click button".into(),
            ],
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 120,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let catalog = [browser_skill];

        // Native desktop music app request shares only 1 word ("open", "app") with multi-word triggers.
        let desktop_hits = match_relevant_skills(
            "open zuno app and play music in my system",
            &catalog,
            3,
        );
        assert!(
            desktop_hits.is_empty(),
            "browser skill must NOT false-trigger on native desktop app launch: {:?}",
            desktop_hits.iter().map(|s| &s.slug).collect::<Vec<_>>()
        );

        // Genuine browser request matches both words of "open website" / "web app".
        let web_hits = match_relevant_skills(
            "please open the company website and test the web app form",
            &catalog,
            3,
        );
        assert_eq!(
            web_hits.first().map(|s| s.slug.as_str()),
            Some("browser-automation-core")
        );
    }

    #[test]
    fn phase3_skill_matcher_enforces_word_boundaries_short_allowlist_paths_and_fork_metadata() {
        let erd_skill = SkillDoc {
            slug: "db-erd-diagram".into(),
            name: "Database ERD".into(),
            description: "Generate entity relationship diagrams".into(),
            content: "Draw tables".into(),
            enabled: true,
            status: SkillStatus::Active,
            author: zenko_core::SkillAuthor::User,
            source: zenko_core::SkillSource::Global,
            triggers: vec!["erd".into(), "db".into()],
            allowed_tools: Vec::new(),
            paths: vec!["migrations/**/*.sql".into()],
            context_mode: zenko_core::SkillContextMode::Fork,
            token_estimate: 60,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let ui_skill = SkillDoc {
            slug: "ui-polish".into(),
            name: "UI Polish".into(),
            description: "Visual hierarchy and spacing".into(),
            content: "Polish layout".into(),
            enabled: true,
            status: SkillStatus::Active,
            author: zenko_core::SkillAuthor::User,
            source: zenko_core::SkillSource::Global,
            triggers: vec!["ui".into()],
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 50,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let catalog = [erd_skill, ui_skill];

        // 1. Word-boundary guard: "erd" must NOT match inside "yesterday"
        let false_hits = match_relevant_skills("What happened yesterday morning?", &catalog, 3);
        assert!(
            false_hits.is_empty(),
            "substring trigger 'erd' must not match 'yesterday': {:?}",
            false_hits.iter().map(|s| &s.slug).collect::<Vec<_>>()
        );

        // 2. 2-char domain allowlist: "ui" matches cleanly on word boundary
        let ui_hits = match_relevant_skills_detailed("improve the ui layout", &catalog, 3, None, None, &[]);
        assert_eq!(ui_hits.first().map(|m| m.skill.slug.as_str()), Some("ui-polish"));
        assert!(ui_hits[0].exact_trigger_or_slug);

        // 3. `paths:` glob activation triggers on prompt-mentioned SQL migration path
        let path_hits = match_relevant_skills_detailed(
            "Please review migrations/001_init.sql for constraints",
            &catalog,
            3,
            None,
            None,
            &[],
        );
        assert_eq!(path_hits.first().map(|m| m.skill.slug.as_str()), Some("db-erd-diagram"));
        assert_eq!(path_hits[0].matched_paths, vec!["migrations/001_init.sql"]);
        assert_eq!(path_hits[0].skill.context_mode, zenko_core::SkillContextMode::Fork);
    }

    #[test]
    fn assistant_anti_crowding_cap_defers_excess_chatter_behind_higher_authority_items() {
        let mk = |id: &str, score: f64, is_asst: bool| RankedContextItem {
            source: ContextSourceKind::ProjectMemory,
            precedence: ContextSourceKind::ProjectMemory.precedence(),
            id: id.into(),
            title: id.into(),
            summary: id.into(),
            load_hint: String::new(),
            score,
            relevance: score,
            scope_match: 1.0,
            authority: 0.7,
            freshness: 1.0,
            confidence: 0.8,
            tags: match is_asst {
                true => vec!["project".into(), "assistant_origin".into()],
                false => vec!["user".into()],
            },
        };
        let input = vec![
            mk("asst_1", 0.95, true),
            mk("asst_2", 0.94, true),
            mk("asst_3", 0.93, true),
            mk("user_rule_1", 0.80, false),
            mk("user_rule_2", 0.79, false),
        ];
        // cap=6 -> max_assistant = max(1, 6/3) = 2 -> asst_3 must be deferred behind user_rule_1 & user_rule_2!
        let reordered = apply_assistant_anti_crowding_cap(input, 6);
        let ids: Vec<&str> = reordered.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["asst_1", "asst_2", "user_rule_1", "user_rule_2", "asst_3"]);
    }
}
