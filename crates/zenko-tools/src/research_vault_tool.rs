//! `research_vault` — Zenko's Permanent Internal Research Vault Tool & Conditional Delta Refresh Engine.
//!
//! Features:
//! - Full CRUD over curated research dossiers + canonical high-value URLs (`recall`, `get`, `list`,
//!   `stats`, `upsert`, `update`, `add_source`, `pin`, `refresh`, `merge`, `archive`, `delete_topic`,
//!   `delete_source`, `prune_stale`, `export`, `import`).
//! - Hybrid FTS5 BM25 + TurboQuant quantized vector RRF recall with continuous exponential freshness decay.
//! - Parallel SSRF-hardened conditional HTTP refresh (`If-None-Match` ETag / `If-Modified-Since` /
//!   `SHA-256` content hash + section-level SimHash & Jaccard delta diffing).
//! - Atomic human-readable Markdown dossier mirror in `hub:research/<slug>/DOSSIER.md` + `.history/`.

use crate::html_md::{html_to_readable_markdown, should_parse_as_html};
use crate::web::{build_ssrf_safe_http_client, parse_http_url, verify_url_safe};
use crate::zcrawl::dom::{CssSelectorList, DomTree};
use crate::zsearch::extract::{chunk_markdown_by_headers, read_capped_bytes, resolve_redirect_url};
use crate::zsearch::pdf::{extract_pdf_text, is_pdf_payload};
use async_trait::async_trait;
use chrono::Utc;
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DEFAULT_WEB_FETCH_MAX_REDIRECTS, DEFAULT_WEB_FETCH_USER_AGENT, HUB_SUBDIR_ARTIFACTS_RESEARCH,
    RESEARCH_VAULT_ACCEPT_HEADER, RESEARCH_VAULT_CHUNK_JACCARD_SAME_THRESHOLD,
    RESEARCH_VAULT_CHUNK_SIMHASH_MAX_HAMMING, RESEARCH_VAULT_DEFAULT_CLAIM_CONFIDENCE,
    RESEARCH_VAULT_DELTA_CHUNK_PREVIEW_CHARS, RESEARCH_VAULT_DELTA_MAX_CHUNKS_PREVIEW,
    RESEARCH_VAULT_DELTA_PREVIEW_CHARS, RESEARCH_VAULT_LIST_DEFAULT_LIMIT,
    RESEARCH_VAULT_LIST_MAX_LIMIT, RESEARCH_VAULT_MAX_REFRESH_CONCURRENCY,
    RESEARCH_VAULT_MAX_REFRESH_SOURCES, RESEARCH_VAULT_RECALL_DEFAULT_LIMIT,
    RESEARCH_VAULT_RECALL_EXCERPT_CHARS, RESEARCH_VAULT_RECALL_MAX_LIMIT, RESEARCH_WATCH_KV_PREFIX,
    RESEARCH_WATCH_MAX_TRACKED, RESEARCH_WATCH_OPS, ResearchClaim,
    ResearchClaimStatus, ResearchFreshnessState, ResearchRefreshReport,
    ResearchRefreshSourceOutcome, ResearchRefreshStatus, ResearchSourceInput, ResearchSourceRecord,
    ResearchSourceRole, ResearchSourceTier, ResearchTopicUpsertInput, ResearchVaultAction,
    ResearchVaultBundle, ResearchVaultConfig, ResearchVolatility, Result, RiskLevel, SecretVault,
    TOOL_RESEARCH_VAULT, Tool, ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure,
    ToolOutput, ToolSet, ToolSpec, WebResearchChunkInput, ZSEARCH_CHUNK_MAX_CHARS,
    ZSEARCH_MAX_PAGE_BYTES, ZSEARCH_PAGE_TIMEOUT_SECS, ZSEARCH_PDF_MAX_BYTES,
    ZSEARCH_PDF_MAX_CHARS, ZenkoError, compact_preview, sanitize_untrusted_markup, scrub_secrets,
};
use zenko_memory::algorithms::{compute_simhash64, hamming_distance, shingle_jaccard};
use zenko_memory::research_dossier::{
    delete_topic_dossier, rebuild_research_index, sanitize_research_slug, sync_topic_dossier,
};
use zenko_memory::SqliteStore;

pub struct ResearchVaultTool {
    http: Client,
    store: SqliteStore,
    config: Arc<RwLock<ResearchVaultConfig>>,
    vault: Arc<SecretVault>,
}

impl ResearchVaultTool {
    pub fn new(
        fallback_http: Client,
        store: SqliteStore,
        config: Arc<RwLock<ResearchVaultConfig>>,
        vault: Arc<SecretVault>,
    ) -> Self {
        let http = build_ssrf_safe_http_client().unwrap_or(fallback_http);
        Self {
            http,
            store,
            config,
            vault,
        }
    }

    fn current_config(&self) -> ResearchVaultConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

#[async_trait]
impl Tool for ResearchVaultTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Web
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Keyed(zenko_core::ResourceLockKey::ResearchVault)
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match zenko_core::is_research_vault_args_mutating(args) {
            false => ToolConcurrency::Shared,
            true => ToolConcurrency::Keyed(zenko_core::ResourceLockKey::ResearchVault),
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn is_available(&self, _ctx: &ToolAvailabilityContext) -> bool {
        self.current_config().enabled
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_RESEARCH_VAULT.into(),
            description: "Zenko's persistent internal Research Vault (SQLite FTS5 + TurboQuant vector RAG + `hub:research/` Markdown dossiers) + standalone Wigolo-style page change diff & URL watch monitor (`diff`, `watch`). ALWAYS call `recall` first before re-researching a topic; call `refresh` on aging/stale hits to conditionally re-verify stored canonical URLs (`ETag`/`SHA-256` delta diff); call `upsert`/`update` to store or evolve high-value findings; use `diff` / `watch` to track arbitrary docs, changelog, or pricing URLs (with optional CSS `selector` scoping) across runs.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "recall", "get", "list", "stats",
                            "upsert", "update", "add_source", "pin",
                            "refresh", "merge", "archive",
                            "delete_topic", "delete_source", "prune_stale",
                            "export", "import", "diff", "watch"
                        ],
                        "description": "Research Vault operation (default `recall`). Use `diff` for one-call page change comparison vs prior visit, or `watch` (`watch_op=add|check|list|remove`) to monitor tracked URLs."
                    },
                    "query": { "type": "string", "description": "Hybrid semantic + keyword recall query." },
                    "slug": { "type": "string", "description": "Topic slug (e.g. `hermes-agent`) or topic ID." },
                    "target_slug": { "type": "string", "description": "Destination topic slug for `merge`." },
                    "title": { "type": "string", "description": "Human-readable topic or source title." },
                    "summary": { "type": "string", "description": "Synthesized compiled truth summary for `upsert`/`update`." },
                    "category": { "type": "string", "description": "Domain category (e.g. `ai`, `rust`, `finance`, `science`, `general`)." },
                    "volatility": {
                        "type": "string",
                        "enum": ["realtime", "fast_moving", "evolving", "evergreen"],
                        "description": "Continuous freshness decay class (`realtime`=1h, `fast_moving`=3d, `evolving`=14d, `evergreen`=90d)."
                    },
                    "claims": {
                        "type": "array",
                        "description": "Structured claims (`statement`, `source_urls`, `confidence`, `status`).",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "statement": { "type": "string" },
                                "source_urls": { "type": "array", "items": { "type": "string" } },
                                "confidence": { "type": "number" },
                                "status": { "type": "string", "enum": ["active", "superseded", "disputed"] }
                            },
                            "required": ["statement"]
                        }
                    },
                    "supersede_claim_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Existing claim IDs to mark `superseded` during `update`/`upsert`."
                    },
                    "sources": {
                        "type": "array",
                        "description": "Canonical high-value URLs linked to the topic (`url`, `title`, `source_tier`, `role`, `pinned`).",
                        "items": {
                            "type": "object",
                            "properties": {
                                "url": { "type": "string" },
                                "title": { "type": "string" },
                                "source_tier": { "type": "string", "enum": ["official_docs", "source_repo", "paper_spec", "release_notes", "tech_blog", "news", "community", "general"] },
                                "role": { "type": "string", "enum": ["primary", "benchmark", "changelog", "reference"] },
                                "pinned": { "type": "boolean" }
                            },
                            "required": ["url"]
                        }
                    },
                    "url": { "type": "string", "description": "Single URL for `add_source`, `pin`, `delete_source`, `diff`, or `watch`." },
                    "selector": { "type": "string", "description": "Optional CSS selector scoping for `diff` or `watch` (e.g. `main`, `article`, `.pricing-table`)." },
                    "watch_op": { "type": "string", "enum": RESEARCH_WATCH_OPS, "description": "Sub-operation for `action=\"watch\"`: `add`, `check` (default), `list`, or `remove`." },
                    "name": { "type": "string", "description": "Optional human-friendly slug/label for `diff` or `watch`." },
                    "source_tier": { "type": "string", "description": "Optional source tier override for `add_source`." },
                    "role": { "type": "string", "description": "Optional source role for `add_source`." },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "pinned": { "type": "boolean", "description": "Pin/unpin flag for `upsert`, `update`, `add_source`, `pin`." },
                    "archived": { "type": "boolean", "description": "Archive/unarchive flag for `archive` (default `true`) or filter for `list`." },
                    "target": { "type": "string", "enum": ["topics", "sources"], "description": "Listing target for `list` (default `topics`)." },
                    "freshness": { "type": "string", "enum": ["fresh", "aging", "stale"], "description": "Optional freshness filter for `list`." },
                    "delta_summary": { "type": "string", "description": "Short changelog note describing what changed in this revision." },
                    "max_age_days": { "type": "integer", "description": "Optional age cutoff in days for `prune_stale`." },
                    "bundle_name": { "type": "string", "description": "Filename slug under `hub:artifacts/research/<slug>.json` for `export`/`import`." },
                    "limit": { "type": "integer", "description": "Result cap." }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let cfg = self.current_config();
        if !cfg.enabled {
            return Err(ZenkoError::Tool(
                "`research_vault` is disabled in `zenko.toml` (`[research_vault].enabled = false`).".into(),
            ));
        }

        let action_str = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("recall");
        let action = ResearchVaultAction::parse(action_str).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "unknown `research_vault` action `{action_str}`"
            ))
        })?;
        let secrets = self.vault.all_values();

        match action {
            ResearchVaultAction::Recall => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .or_else(|| args.get("slug").and_then(Value::as_str))
                    .unwrap_or("")
                    .trim();
                if query.is_empty() {
                    return Err(ZenkoError::Tool("`recall` requires a non-empty `query`".into()));
                }
                let category = args.get("category").and_then(Value::as_str);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| (n as usize).clamp(1, RESEARCH_VAULT_RECALL_MAX_LIMIT))
                    .unwrap_or(RESEARCH_VAULT_RECALL_DEFAULT_LIMIT);

                let hits = self.store.recall_research_vault(query, category, limit)?;
                let mut seen_urls: std::collections::HashSet<String> = hits
                    .iter()
                    .flat_map(|h| h.matched_urls.iter().map(|u| u.to_ascii_lowercase()))
                    .collect();
                let remaining = limit.saturating_sub(hits.len());
                let ephemeral_hits: Vec<_> = match remaining {
                    0 => Vec::new(),
                    rem => self
                        .store
                        .recall_web_research(query, None, category, rem.min(4))
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|e| seen_urls.insert(e.url.to_ascii_lowercase()))
                        .collect(),
                };
                if hits.is_empty() && ephemeral_hits.is_empty() {
                    return Ok(ToolOutput::ok(format!(
                        "Research Vault miss for `{query}`. Run `zsearch(query=..., read_top=2..3)` (or `zcrawl`/`zbrowser`) to gather live evidence, then store durable findings and canonical URLs via `research_vault(action=\"upsert\", ...)`."
                    )));
                }
                let now = Utc::now();
                let mut text = format!(
                    "Research Vault Recall (`{query}` — {} vault hit(s){}):\n",
                    hits.len(),
                    match ephemeral_hits.is_empty() {
                        true => String::new(),
                        false => format!(", {} ephemeral web-cache hit(s)", ephemeral_hits.len()),
                    }
                );
                for (idx, h) in hits.iter().enumerate() {
                    let age_h = (now - h.last_verified_at).num_hours().max(0);
                    let age_str = match age_h {
                        0..=23 => format!("{age_h}h ago"),
                        h_total => format!("{}d ago", h_total / 24),
                    };
                    let refresh_hint = match (h.freshness_state, h.topic_id.is_empty()) {
                        (ResearchFreshnessState::Aging | ResearchFreshnessState::Stale, false) => {
                            format!(" · REFRESH RECOMMENDED: `research_vault(action=\"refresh\", slug=\"{}\")`", h.slug)
                        }
                        _ => String::new(),
                    };
                    let urls_line = match h.matched_urls.is_empty() {
                        true => String::new(),
                        false => format!("\n   URLs: {}", h.matched_urls.join(" | ")),
                    };
                    text.push_str(&format!(
                        "\n{}. `{}` — {} [{} · {} ({:.0}%) · verified {} · score={:.2} · val={:.2} · {} claims · {} urls]{}\n   Summary: {}{}\n",
                        idx + 1,
                        h.slug,
                        h.title,
                        h.volatility.as_str(),
                        h.freshness_state.as_str(),
                        h.freshness_score * 100.0,
                        age_str,
                        h.score,
                        h.value_score,
                        h.claims_count,
                        h.sources_count,
                        refresh_hint,
                        compact_preview(&h.matched_excerpt, RESEARCH_VAULT_RECALL_EXCERPT_CHARS),
                        urls_line,
                    ));
                }
                if !ephemeral_hits.is_empty() {
                    text.push_str("\n### Ephemeral Web Cache Hits (from prior `zsearch`/`zcrawl`; promote durable findings with `research_vault(action=\"upsert\")`):\n");
                    for (idx, eh) in ephemeral_hits.iter().enumerate() {
                        text.push_str(&format!(
                            "\nE{}. [{}]({}) [{} · score={:.2}]\n   Section: {}\n   {}\n",
                            idx + 1,
                            eh.title,
                            eh.url,
                            eh.category,
                            eh.score,
                            eh.heading_path,
                            compact_preview(&eh.content, RESEARCH_VAULT_RECALL_EXCERPT_CHARS),
                        ));
                    }
                }
                let mut out = ToolOutput::ok(text);
                out.metadata = match ephemeral_hits.is_empty() {
                    true => serde_json::to_value(&hits).ok(),
                    false => Some(json!({
                        "vault_hits": hits,
                        "ephemeral_hits": ephemeral_hits,
                    })),
                };
                Ok(out)
            }

            ResearchVaultAction::Get => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .or_else(|| args.get("query").and_then(Value::as_str))
                    .unwrap_or("")
                    .trim();
                if slug.is_empty() {
                    return Err(ZenkoError::Tool("`get` requires `slug`".into()));
                }
                let Some(detail) = self.store.get_research_topic(slug, true)? else {
                    return Ok(ToolOutput::ok(format!("Research topic `{slug}` not found.")));
                };
                let t = &detail.topic;
                let mut text = format!(
                    "Research Dossier `{}` — {}\nCategory: {} · Volatility: {} · Freshness: {} ({:.0}%) · Pinned: {} · Rev: r{} · Verified: {}\n\nSummary:\n{}\n",
                    t.slug,
                    t.title,
                    t.category,
                    t.volatility.as_str(),
                    t.freshness_state.as_str(),
                    t.freshness_score * 100.0,
                    t.pinned,
                    t.revision_count,
                    t.last_verified_at.format("%Y-%m-%d %H:%M UTC"),
                    t.summary,
                );
                if !t.claims.is_empty() {
                    text.push_str("\nClaims:\n");
                    for c in &t.claims {
                        let cites = match c.source_urls.is_empty() {
                            true => String::new(),
                            false => format!(" [{}]", c.source_urls.join(", ")),
                        };
                        text.push_str(&format!(
                            "- `{}` [{} · conf={:.2} · {}] {}{}\n",
                            c.id,
                            c.status.as_str(),
                            c.confidence,
                            c.verified_at.format("%Y-%m-%d"),
                            c.statement,
                            cites
                        ));
                    }
                }
                if !detail.sources.is_empty() {
                    text.push_str("\nCanonical Sources:\n");
                    for s in &detail.sources {
                        text.push_str(&format!(
                            "- [{}]({}) [{} · val={:.2} · {} · fails={} · pinned={}]\n",
                            s.title,
                            s.canonical_url,
                            s.source_tier.as_str(),
                            s.value_score,
                            s.freshness_state.as_str(),
                            s.fail_count,
                            s.pinned
                        ));
                    }
                }
                if !detail.revisions.is_empty() {
                    text.push_str("\nRecent Revisions:\n");
                    for rev in detail.revisions.iter().take(6) {
                        text.push_str(&format!(
                            "- r{} ({} · {}): {}\n",
                            rev.revision_num,
                            rev.created_at.format("%Y-%m-%d"),
                            rev.trigger,
                            rev.delta_summary
                        ));
                    }
                }
                let mut out = ToolOutput::ok(text);
                out.metadata = serde_json::to_value(&detail).ok();
                Ok(out)
            }

            ResearchVaultAction::List => {
                let target = args
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("topics");
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| (n as usize).clamp(1, RESEARCH_VAULT_LIST_MAX_LIMIT))
                    .unwrap_or(RESEARCH_VAULT_LIST_DEFAULT_LIMIT);
                let include_archived = args.get("archived").and_then(Value::as_bool).unwrap_or(false);
                let pinned_only = args.get("pinned").and_then(Value::as_bool).unwrap_or(false);

                match target.eq_ignore_ascii_case("sources") {
                    true => {
                        let sources = self.store.list_research_sources(pinned_only, include_archived, limit)?;
                        let mut text = format!("Research Vault Sources ({} item(s)):\n", sources.len());
                        for s in &sources {
                            text.push_str(&format!(
                                "- [{}]({}) [{} · val={:.2} · {} · cites={} · fails={} · pinned={}]\n",
                                s.title,
                                s.canonical_url,
                                s.source_tier.as_str(),
                                s.value_score,
                                s.freshness_state.as_str(),
                                s.citation_count,
                                s.fail_count,
                                s.pinned
                            ));
                        }
                        let mut out = ToolOutput::ok(text);
                        out.metadata = serde_json::to_value(&sources).ok();
                        Ok(out)
                    }
                    false => {
                        let category = args.get("category").and_then(Value::as_str);
                        let freshness = args
                            .get("freshness")
                            .and_then(Value::as_str)
                            .and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
                                "fresh" => Some(ResearchFreshnessState::Fresh),
                                "aging" => Some(ResearchFreshnessState::Aging),
                                "stale" => Some(ResearchFreshnessState::Stale),
                                _ => None,
                            });
                        let topics = self.store.list_research_topics(
                            include_archived,
                            pinned_only,
                            category,
                            freshness,
                            limit,
                        )?;
                        let mut text = format!("Research Vault Topics ({} item(s)):\n", topics.len());
                        for t in &topics {
                            text.push_str(&format!(
                                "- `{}` — {} [{} · {} ({:.0}%) · val={:.2} · {} url(s) · r{} · pinned={}]\n",
                                t.slug,
                                t.title,
                                t.volatility.as_str(),
                                t.freshness_state.as_str(),
                                t.freshness_score * 100.0,
                                t.value_score,
                                t.source_count,
                                t.revision_count,
                                t.pinned
                            ));
                        }
                        let mut out = ToolOutput::ok(text);
                        out.metadata = serde_json::to_value(&topics).ok();
                        Ok(out)
                    }
                }
            }

            ResearchVaultAction::Stats => {
                let stats = self.store.research_vault_stats()?;
                let text = format!(
                    "Research Vault Stats: topics={} active ({} fresh / {} aging / {} stale / {} pinned / {} archived) · sources={} active ({} pinned / {} dead) · chunks={} · vectors={} · revisions={}",
                    stats.topics_active,
                    stats.topics_fresh,
                    stats.topics_aging,
                    stats.topics_stale,
                    stats.topics_pinned,
                    stats.topics_archived,
                    stats.sources_active,
                    stats.sources_pinned,
                    stats.sources_dead,
                    stats.chunks_total,
                    stats.vectors_total,
                    stats.revisions_total,
                );
                let mut out = ToolOutput::ok(text);
                out.metadata = serde_json::to_value(&stats).ok();
                Ok(out)
            }

            ResearchVaultAction::Upsert | ResearchVaultAction::Update => {
                let existing = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .and_then(|s| self.store.get_research_topic(s, false).ok().flatten());

                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| existing.as_ref().map(|d| d.topic.title.clone()))
                    .ok_or_else(|| ZenkoError::Tool("`upsert`/`update` requires `title` (or an existing `slug`)".into()))?;

                let summary = args
                    .get("summary")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| existing.as_ref().map(|d| d.topic.summary.clone()))
                    .ok_or_else(|| ZenkoError::Tool("`upsert`/`update` requires `summary` (or an existing `slug`)".into()))?;

                let input = ResearchTopicUpsertInput {
                    slug: args
                        .get("slug")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .or_else(|| existing.as_ref().map(|d| d.topic.slug.clone())),
                    title,
                    category: args.get("category").and_then(Value::as_str).map(str::to_string),
                    volatility: args
                        .get("volatility")
                        .and_then(Value::as_str)
                        .and_then(ResearchVolatility::parse),
                    summary,
                    claims: parse_claims_arg(args.get("claims")),
                    tags: parse_tags_arg(args.get("tags")),
                    sources: parse_sources_arg(args.get("sources"), &cfg.domain_tier_overrides),
                    pinned: args.get("pinned").and_then(Value::as_bool),
                    trigger: Some(match action {
                        ResearchVaultAction::Update => "agent_update".into(),
                        _ => "agent_upsert".into(),
                    }),
                    delta_summary: args.get("delta_summary").and_then(Value::as_str).map(str::to_string),
                    supersede_claim_ids: parse_tags_arg(args.get("supersede_claim_ids")),
                };

                let mut detail = self.store.upsert_research_topic(&input, &secrets)?;
                let dossier_path = sync_topic_dossier(&ctx.hub_dir, &detail, &secrets)?;
                detail.dossier_path = Some(dossier_path.clone());
                if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                    let _ = rebuild_research_index(&ctx.hub_dir, &all);
                }
                let mut out = ToolOutput::ok(format!(
                    "Saved Research Vault dossier `{}` (r{} · {} claim(s) · {} source(s) · mirror=`{}`).",
                    detail.topic.slug,
                    detail.topic.revision_count,
                    detail.topic.claims.len(),
                    detail.sources.len(),
                    dossier_path
                ));
                out.metadata = serde_json::to_value(&detail).ok();
                Ok(out)
            }

            ResearchVaultAction::AddSource => {
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if url.is_empty() {
                    return Err(ZenkoError::Tool("`add_source` requires `url`".into()));
                }
                let (_, src_domain, _) = zenko_memory::research_dossier::canonicalize_research_url(url);
                let src_in = ResearchSourceInput {
                    url: url.to_string(),
                    title: args.get("title").and_then(Value::as_str).map(str::to_string),
                    source_tier: args
                        .get("source_tier")
                        .and_then(Value::as_str)
                        .and_then(ResearchSourceTier::parse)
                        .or_else(|| {
                            zenko_core::resolve_domain_tier_override(
                                &src_domain,
                                &cfg.domain_tier_overrides,
                            )
                        }),
                    role: args
                        .get("role")
                        .and_then(Value::as_str)
                        .and_then(ResearchSourceRole::parse)
                        .unwrap_or_default(),
                    pinned: args.get("pinned").and_then(Value::as_bool).unwrap_or(false),
                    etag: None,
                    last_modified: None,
                    content_sha256: None,
                    http_status: None,
                    engine_consensus: None,
                    text_density: None,
                    chunks: Vec::new(),
                };
                let saved = self.store.upsert_research_source(&src_in, &secrets)?;

                // Optionally link immediately into an existing topic if `slug` was supplied.
                if let Some(slug) = args.get("slug").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
                    && let Some(existing) = self.store.get_research_topic(slug, false)?
                {
                    let detail = self.store.upsert_research_topic(
                        &ResearchTopicUpsertInput {
                            slug: Some(existing.topic.slug),
                            title: existing.topic.title,
                            category: Some(existing.topic.category),
                            volatility: Some(existing.topic.volatility),
                            summary: existing.topic.summary,
                            claims: Vec::new(),
                            tags: Vec::new(),
                            sources: vec![src_in],
                            pinned: None,
                            trigger: Some("add_source".into()),
                            delta_summary: Some(format!("Linked canonical URL {}", saved.canonical_url)),
                            supersede_claim_ids: Vec::new(),
                        },
                        &secrets,
                    )?;
                    let _ = sync_topic_dossier(&ctx.hub_dir, &detail, &secrets);
                }

                let mut out = ToolOutput::ok(format!(
                    "Stored canonical source [{}]({}) [tier={} · val={:.2} · pinned={}].",
                    saved.title,
                    saved.canonical_url,
                    saved.source_tier.as_str(),
                    saved.value_score,
                    saved.pinned
                ));
                out.metadata = serde_json::to_value(&saved).ok();
                Ok(out)
            }

            ResearchVaultAction::Pin => {
                let pinned = args
                    .get("pinned")
                    .and_then(Value::as_bool)
                    .unwrap_or(!action_str.eq_ignore_ascii_case("unpin"));
                if let Some(url) = args.get("url").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    let ok = self.store.pin_research_source(url, pinned)?;
                    return Ok(ToolOutput::ok(format!(
                        "Source `{url}` pin={pinned} (updated={ok})."
                    )));
                }
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if slug.is_empty() {
                    return Err(ZenkoError::Tool("`pin` requires `slug` or `url`".into()));
                }
                let ok = self.store.pin_research_topic(slug, pinned)?;
                if ok && let Some(detail) = self.store.get_research_topic(slug, false)? {
                    let _ = sync_topic_dossier(&ctx.hub_dir, &detail, &secrets);
                    if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                        let _ = rebuild_research_index(&ctx.hub_dir, &all);
                    }
                }
                Ok(ToolOutput::ok(format!(
                    "Topic `{slug}` pin={pinned} (updated={ok})."
                )))
            }

            ResearchVaultAction::Refresh => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if slug.is_empty() {
                    return Err(ZenkoError::Tool("`refresh` requires `slug`".into()));
                }
                let report = refresh_research_topic_sources(
                    &self.http,
                    &self.store,
                    &ctx.hub_dir,
                    slug,
                    "agent_refresh",
                    &secrets,
                    cancel,
                )
                .await?;
                let mut text = format!(
                    "Research Vault Delta Refresh (`{}`): checked={} · 304_not_modified={} · unchanged_hash={} · updated={} · failed={}\n",
                    report.topic_slug,
                    report.checked_sources,
                    report.not_modified,
                    report.unchanged_hash,
                    report.updated_sources,
                    report.failed_sources,
                );
                for o in &report.outcomes {
                    text.push_str(&format!(
                        "\n- [{}]({}) -> `{}` (http={:?}, changed_chunks={})",
                        o.title, o.canonical_url, o.status.as_str(), o.http_status, o.changed_chunks
                    ));
                    if let Some(ref err) = o.error {
                        text.push_str(&format!("\n  Error: {err}"));
                    }
                    if let Some(ref delta) = o.delta_excerpt
                        && !delta.is_empty()
                    {
                        text.push_str(&format!("\n  Delta:\n  {}", delta.replace('\n', "\n  ")));
                    }
                }
                text.push_str("\n\nNext step: Run a targeted `zsearch(recency=...)` if new external developments may exist beyond stored URLs, then persist updated findings via `research_vault(action=\"update\", slug=..., ...)`." );
                let mut out = ToolOutput::ok(text);
                out.metadata = serde_json::to_value(&report).ok();
                Ok(out)
            }

            ResearchVaultAction::Merge => {
                let source_slug = args.get("slug").and_then(Value::as_str).unwrap_or("").trim();
                let target_slug = args
                    .get("target_slug")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if source_slug.is_empty() || target_slug.is_empty() {
                    return Err(ZenkoError::Tool("`merge` requires `slug` and `target_slug`".into()));
                }
                let merged = self
                    .store
                    .merge_research_topics(source_slug, target_slug, &secrets)?;
                let _ = delete_topic_dossier(&ctx.hub_dir, source_slug);
                let _ = sync_topic_dossier(&ctx.hub_dir, &merged, &secrets);
                if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                    let _ = rebuild_research_index(&ctx.hub_dir, &all);
                }
                let mut out = ToolOutput::ok(format!(
                    "Merged `{source_slug}` into `{}` (now {} claims, {} sources).",
                    merged.topic.slug,
                    merged.topic.claims.len(),
                    merged.sources.len()
                ));
                out.metadata = serde_json::to_value(&merged).ok();
                Ok(out)
            }

            ResearchVaultAction::Archive => {
                let slug = args.get("slug").and_then(Value::as_str).unwrap_or("").trim();
                if slug.is_empty() {
                    return Err(ZenkoError::Tool("`archive` requires `slug`".into()));
                }
                let archived = args
                    .get("archived")
                    .and_then(Value::as_bool)
                    .unwrap_or(!action_str.eq_ignore_ascii_case("unarchive"));
                let ok = self.store.archive_research_topic(slug, archived)?;
                if ok && let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                    let _ = rebuild_research_index(&ctx.hub_dir, &all);
                }
                Ok(ToolOutput::ok(format!(
                    "Topic `{slug}` archived={archived} (updated={ok})."
                )))
            }

            ResearchVaultAction::DeleteTopic => {
                let slug = args.get("slug").and_then(Value::as_str).unwrap_or("").trim();
                if slug.is_empty() {
                    return Err(ZenkoError::Tool("`delete_topic` requires `slug`".into()));
                }
                let deleted = self.store.delete_research_topic(slug)?;
                if let Some(ref removed_slug) = deleted {
                    let _ = delete_topic_dossier(&ctx.hub_dir, removed_slug);
                    if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                        let _ = rebuild_research_index(&ctx.hub_dir, &all);
                    }
                }
                Ok(ToolOutput::ok(format!(
                    "Deleted research topic `{slug}` (removed={}).",
                    deleted.is_some()
                )))
            }

            ResearchVaultAction::DeleteSource => {
                let url = args.get("url").and_then(Value::as_str).unwrap_or("").trim();
                if url.is_empty() {
                    return Err(ZenkoError::Tool("`delete_source` requires `url`".into()));
                }
                let ok = self.store.delete_research_source(url)?;
                Ok(ToolOutput::ok(format!(
                    "Deleted canonical research source `{url}` (removed={ok})."
                )))
            }

            ResearchVaultAction::PruneStale => {
                let max_age_days = args.get("max_age_days").and_then(Value::as_i64);
                let (sources_pruned, topics_archived) = self.store.prune_stale_research(max_age_days)?;
                if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                    let _ = rebuild_research_index(&ctx.hub_dir, &all);
                }
                Ok(ToolOutput::ok(format!(
                    "Pruned {sources_pruned} dead unpinned source(s) and archived {topics_archived} stale unpinned topic(s)."
                )))
            }

            ResearchVaultAction::Export => {
                let raw_name = args
                    .get("bundle_name")
                    .and_then(Value::as_str)
                    .unwrap_or("research-vault-export");
                let slug = sanitize_research_slug(raw_name);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| (n as usize).clamp(1, RESEARCH_VAULT_LIST_MAX_LIMIT))
                    .unwrap_or(RESEARCH_VAULT_LIST_MAX_LIMIT);
                let bundle = self.store.export_research_vault_bundle(limit)?;
                let dir = ctx.hub_dir.join(HUB_SUBDIR_ARTIFACTS_RESEARCH);
                std::fs::create_dir_all(&dir)?;
                let file = dir.join(format!("{slug}.json"));
                let pretty = serde_json::to_string_pretty(&bundle)
                    .map_err(|e| ZenkoError::Tool(format!("failed to serialize bundle: {e}")))?;
                let scrubbed = scrub_secrets(&pretty, &secrets);
                std::fs::write(&file, scrubbed)?;
                Ok(ToolOutput::ok(format!(
                    "Exported {} research topic(s) to `hub:{HUB_SUBDIR_ARTIFACTS_RESEARCH}/{slug}.json`.",
                    bundle.topics.len()
                )))
            }

            ResearchVaultAction::Import => {
                let raw_name = args
                    .get("bundle_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if raw_name.is_empty() {
                    return Err(ZenkoError::Tool("`import` requires `bundle_name`".into()));
                }
                let slug = sanitize_research_slug(raw_name);
                let file = ctx
                    .hub_dir
                    .join(HUB_SUBDIR_ARTIFACTS_RESEARCH)
                    .join(format!("{slug}.json"));
                let raw = std::fs::read_to_string(&file).map_err(|e| {
                    ZenkoError::Tool(format!(
                        "failed to read `hub:{HUB_SUBDIR_ARTIFACTS_RESEARCH}/{slug}.json`: {e}"
                    ))
                })?;
                let bundle: ResearchVaultBundle = serde_json::from_str(&raw)
                    .map_err(|e| ZenkoError::Tool(format!("invalid Research Vault bundle JSON: {e}")))?;
                let (topics_n, sources_n) = self.store.import_research_vault_bundle(&bundle, &secrets)?;
                if let Ok(all) = self.store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
                    for t in &all {
                        if let Ok(Some(d)) = self.store.get_research_topic(&t.slug, false) {
                            let _ = sync_topic_dossier(&ctx.hub_dir, &d, &secrets);
                        }
                    }
                    let _ = rebuild_research_index(&ctx.hub_dir, &all);
                }
                Ok(ToolOutput::ok(format!(
                    "Imported {topics_n} research topic(s) and {sources_n} source link(s) from `hub:{HUB_SUBDIR_ARTIFACTS_RESEARCH}/{slug}.json`."
                )))
            }

            ResearchVaultAction::Diff => {
                let raw_url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let name = args
                    .get("name")
                    .or_else(|| args.get("slug"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let selector = args
                    .get("selector")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                let mut watches = load_web_watches(&self.store);
                let resolved_target = match (raw_url, name) {
                    (Some(u), _) => (
                        derive_watch_slug(name, u, selector),
                        u.to_string(),
                        selector.map(String::from),
                    ),
                    (None, Some(n)) => {
                        let slug = sanitize_research_slug(n);
                        let found = watches
                            .iter()
                            .find(|w| w.slug == slug)
                            .ok_or_else(|| {
                                ZenkoError::Tool(format!(
                                    "watch `{slug}` not found; provide `url` to diff a new page"
                                ))
                            })?;
                        (found.slug.clone(), found.url.clone(), found.selector.clone())
                    }
                    (None, None) => {
                        return Err(ZenkoError::Tool(
                            "`diff` requires `url` (or an existing watch `name`/`slug`)".into(),
                        ));
                    }
                };

                let report = run_page_diff_for_target(
                    &self.http,
                    &self.store,
                    &mut watches,
                    &resolved_target.0,
                    &resolved_target.1,
                    resolved_target.2.as_deref(),
                    false,
                    &secrets,
                    &cancel,
                )
                .await?;
                let mut out = ToolOutput::ok(report.rendered);
                out.metadata = Some(report.metadata);
                Ok(out)
            }

            ResearchVaultAction::Watch => {
                let op = args
                    .get("watch_op")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_else(|| {
                        match args.get("url").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()) {
                            true => "add".into(),
                            false => "check".into(),
                        }
                    });
                let mut watches = load_web_watches(&self.store);
                match op.as_str() {
                    "list" => {
                        if watches.is_empty() {
                            return Ok(ToolOutput::ok(
                                "No URL watches registered. Add one via `research_vault(action=\"watch\", watch_op=\"add\", url=\"https://...\")`.",
                            ));
                        }
                        let mut text = format!("Tracked URL Watches ({}):\n", watches.len());
                        for (i, w) in watches.iter().enumerate() {
                            let sel_note = match w.selector.as_deref() {
                                Some(s) => format!(" · selector=`{s}`"),
                                None => String::new(),
                            };
                            text.push_str(&format!(
                                "{}. `{}` — {} [changes={} · checked={}{sel_note}]\n",
                                i + 1,
                                w.slug,
                                w.url,
                                w.change_count,
                                w.last_checked_at
                            ));
                        }
                        let mut out = ToolOutput::ok(text);
                        out.metadata = serde_json::to_value(&watches).ok();
                        Ok(out)
                    }
                    "remove" | "delete" => {
                        let key = args
                            .get("name")
                            .or_else(|| args.get("slug"))
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                ZenkoError::Tool("`watch(remove)` requires `name`, `slug`, or `url`".into())
                            })?;
                        let want_slug = sanitize_research_slug(key);
                        let before = watches.len();
                        let mut removed_slugs = Vec::new();
                        watches.retain(|w| {
                            let hit = w.slug == want_slug || w.url.eq_ignore_ascii_case(key);
                            if hit {
                                removed_slugs.push(w.slug.clone());
                            }
                            !hit
                        });
                        if watches.len() == before {
                            return Ok(ToolOutput::ok(format!("No watch matched `{key}`.")));
                        }
                        for slug in &removed_slugs {
                            let _ = self.store.delete_kv(&watch_snapshot_kv_key(slug));
                        }
                        save_web_watches(&self.store, &watches)?;
                        Ok(ToolOutput::ok(format!(
                            "Removed watch(es): {}. Remaining: {}.",
                            removed_slugs.join(", "),
                            watches.len()
                        )))
                    }
                    "add" => {
                        let url = args
                            .get("url")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| ZenkoError::Tool("`watch(add)` requires `url`".into()))?;
                        let name = args
                            .get("name")
                            .or_else(|| args.get("slug"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let selector = args
                            .get("selector")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let slug = derive_watch_slug(name, url, selector);
                        if watches.len() >= RESEARCH_WATCH_MAX_TRACKED
                            && !watches.iter().any(|w| w.slug == slug)
                        {
                            return Err(ZenkoError::Tool(format!(
                                "watch limit ({RESEARCH_WATCH_MAX_TRACKED}) reached; remove an existing watch first"
                            )));
                        }
                        let report = run_page_diff_for_target(
                            &self.http,
                            &self.store,
                            &mut watches,
                            &slug,
                            url,
                            selector,
                            true,
                            &secrets,
                            &cancel,
                        )
                        .await?;
                        let mut out = ToolOutput::ok(format!(
                            "{}\n(Registered persistent watch `{slug}`; run `watch_op=\"check\"` anytime or schedule via `cron_tool`.)",
                            report.rendered
                        ));
                        out.metadata = Some(report.metadata);
                        Ok(out)
                    }
                    "check" => {
                        let target_filter = args
                            .get("name")
                            .or_else(|| args.get("slug"))
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let targets: Vec<WebWatchRecord> = match target_filter {
                            Some(f) => {
                                let slug = sanitize_research_slug(f);
                                watches
                                    .iter()
                                    .filter(|w| w.slug == slug || w.url.eq_ignore_ascii_case(f))
                                    .cloned()
                                    .collect()
                            }
                            None => watches.clone(),
                        };
                        if targets.is_empty() {
                            return Ok(ToolOutput::ok(
                                "No matching URL watches to check. Register one with `research_vault(action=\"watch\", watch_op=\"add\", url=\"https://...\")`.",
                            ));
                        }
                        let mut changed_n = 0usize;
                        let mut unchanged_n = 0usize;
                        let mut failed_n = 0usize;
                        let mut sections: Vec<String> = Vec::new();
                        let mut reports_meta: Vec<Value> = Vec::new();
                        for w in &targets {
                            match run_page_diff_for_target(
                                &self.http,
                                &self.store,
                                &mut watches,
                                &w.slug,
                                &w.url,
                                w.selector.as_deref(),
                                true,
                                &secrets,
                                &cancel,
                            )
                            .await
                            {
                                Ok(rep) => {
                                    let status = rep
                                        .metadata
                                        .get("status")
                                        .and_then(Value::as_str)
                                        .unwrap_or("unchanged");
                                    if status == "changed" {
                                        changed_n += 1;
                                    } else {
                                        unchanged_n += 1;
                                    }
                                    sections.push(rep.rendered);
                                    reports_meta.push(rep.metadata);
                                }
                                Err(e) => {
                                    failed_n += 1;
                                    sections.push(format!("- `{}` ({}) — ERROR: {e}", w.slug, w.url));
                                }
                            }
                        }
                        let header = format!(
                            "URL Watch Check ({} checked: {} changed, {} unchanged, {} failed):\n\n",
                            targets.len(),
                            changed_n,
                            unchanged_n,
                            failed_n
                        );
                        let mut out = ToolOutput::ok(format!("{header}{}", sections.join("\n\n")));
                        out.metadata = Some(json!({
                            "checked": targets.len(),
                            "changed": changed_n,
                            "unchanged": unchanged_n,
                            "failed": failed_n,
                            "results": reports_meta,
                        }));
                        Ok(out)
                    }
                    other => Err(ZenkoError::Tool(format!(
                        "invalid `watch_op` `{other}` (expected: {})",
                        RESEARCH_WATCH_OPS.join(", ")
                    ))),
                }
            }
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct WebWatchRecord {
    slug: String,
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selector: Option<String>,
    last_sha256: String,
    last_title: String,
    last_checked_at: String,
    change_count: u64,
}

struct PageDiffReport {
    rendered: String,
    metadata: Value,
}

fn watch_index_kv_key() -> String {
    format!("{RESEARCH_WATCH_KV_PREFIX}index")
}

fn watch_snapshot_kv_key(slug: &str) -> String {
    format!("{RESEARCH_WATCH_KV_PREFIX}snap:{slug}")
}

fn load_web_watches(store: &SqliteStore) -> Vec<WebWatchRecord> {
    store
        .get_kv(&watch_index_kv_key())
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<WebWatchRecord>>(&raw).ok())
        .unwrap_or_default()
}

fn save_web_watches(store: &SqliteStore, watches: &[WebWatchRecord]) -> Result<()> {
    let raw = serde_json::to_string(watches)
        .map_err(|e| ZenkoError::Tool(format!("failed to serialize watches: {e}")))?;
    store.set_kv(&watch_index_kv_key(), &raw)
}

fn derive_watch_slug(name: Option<&str>, url: &str, selector: Option<&str>) -> String {
    if let Some(n) = name.map(str::trim).filter(|s| !s.is_empty()) {
        return sanitize_research_slug(n);
    }
    let mut h = Sha256::new();
    h.update(url.trim().as_bytes());
    h.update(b"|");
    h.update(selector.unwrap_or("").trim().as_bytes());
    let digest = hex::encode(h.finalize());
    let host_part = parse_http_url(url)
        .map(|p| sanitize_research_slug(&p.host))
        .unwrap_or_else(|_| "page".into());
    format!("{}-{}", zenko_core::truncate_utf8_prefix(&host_part, 28), &digest[..10])
}

async fn fetch_watch_page_chunks(
    client: &Client,
    initial_url: &str,
    selector: Option<&str>,
    cancel: &CancellationToken,
) -> Result<(String, String, Vec<WebResearchChunkInput>)> {
    let mut current = initial_url.to_string();
    let mut final_resp = None;
    for _ in 0..=DEFAULT_WEB_FETCH_MAX_REDIRECTS {
        verify_url_safe(&current).await?;
        let fut = client
            .get(&current)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .header("Accept", RESEARCH_VAULT_ACCEPT_HEADER)
            .send();
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(ZenkoError::Cancelled),
            r = tokio::time::timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS), fut) => {
                match r {
                    Ok(Ok(res)) => res,
                    Ok(Err(e)) => return Err(ZenkoError::Tool(format!("watch fetch failed: {e}"))),
                    Err(_) => return Err(ZenkoError::Tool("watch fetch timed out".into())),
                }
            }
        };
        if resp.status().is_redirection()
            && let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok())
            && let Ok(next_url) = resolve_redirect_url(&current, loc)
        {
            current = next_url;
            continue;
        }
        final_resp = Some(resp);
        break;
    }
    let resp = final_resp.ok_or_else(|| ZenkoError::Tool("too many redirects".into()))?;
    if !resp.status().is_success() {
        return Err(ZenkoError::Tool(format!(
            "HTTP {} fetching `{current}`",
            resp.status()
        )));
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let is_pdf = is_pdf_payload(ct.as_deref(), &current, &[]);
    let cap = match is_pdf {
        true => ZSEARCH_PDF_MAX_BYTES,
        false => ZSEARCH_MAX_PAGE_BYTES,
    };
    let bytes = read_capped_bytes(resp, cap).await?;
    let (title, markdown) = if is_pdf_payload(ct.as_deref(), &current, &bytes) {
        let txt = extract_pdf_text(&bytes, ZSEARCH_PDF_MAX_CHARS)
            .unwrap_or_else(|| "(unreadable PDF)".into());
        (current.clone(), txt)
    } else {
        let body = String::from_utf8_lossy(&bytes);
        if should_parse_as_html(ct.as_deref(), &body) {
            let parsed = parse_http_url(&current).ok();
            let (html_title, full_md) = html_to_readable_markdown(
                &body,
                parsed.as_ref().map(|p| p.origin.as_str()),
                parsed.as_ref().map(|p| p.base_dir.as_str()),
            );
            let title = html_title.unwrap_or_else(|| current.clone());
            if let Some(sel_raw) = selector {
                let sel = CssSelectorList::parse(sel_raw)?;
                let dom = DomTree::parse(&body);
                let matched_ids = dom.select(0, &sel);
                let scoped: Vec<String> = matched_ids
                    .into_iter()
                    .take(40)
                    .map(|id| dom.text_content(id))
                    .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|s| !s.is_empty())
                    .collect();
                if scoped.is_empty() {
                    return Err(ZenkoError::Tool(format!(
                        "CSS selector `{sel_raw}` matched 0 elements on `{current}`"
                    )));
                }
                (title, scoped.join("\n\n"))
            } else {
                (title, full_md)
            }
        } else {
            (current.clone(), body.into_owned())
        }
    };
    let normalized = sanitize_untrusted_markup(markdown.trim());
    let sha = hex::encode(Sha256::digest(normalized.as_bytes()));
    let chunks = chunk_markdown_by_headers(&title, &normalized, ZSEARCH_CHUNK_MAX_CHARS);
    Ok((title, sha, chunks))
}

#[allow(clippy::too_many_arguments)]
async fn run_page_diff_for_target(
    client: &Client,
    store: &SqliteStore,
    watches: &mut Vec<WebWatchRecord>,
    slug: &str,
    url: &str,
    selector: Option<&str>,
    register_watch: bool,
    secrets: &[String],
    cancel: &CancellationToken,
) -> Result<PageDiffReport> {
    let (title, new_sha, new_chunks) = fetch_watch_page_chunks(client, url, selector, cancel).await?;
    let snap_key = watch_snapshot_kv_key(slug);
    let prev_chunks: Option<Vec<WebResearchChunkInput>> = store
        .get_kv(&snap_key)?
        .and_then(|raw| serde_json::from_str(&raw).ok());
    let prev_meta = watches.iter().find(|w| w.slug == slug).cloned();
    let now_iso = Utc::now().to_rfc3339();

    let (status, rendered, delta_summary) = match prev_chunks {
        None => {
            let msg = format!(
                "Baseline saved for `{slug}` ({url}) — {} chunk(s), sha256=`{}`.",
                new_chunks.len(),
                &new_sha[..12]
            );
            ("baseline", msg, None)
        }
        Some(old_chunks) => {
            let prev_sha = prev_meta
                .as_ref()
                .map(|m| m.last_sha256.as_str())
                .unwrap_or("");
            let chunks_identical = old_chunks.len() == new_chunks.len()
                && old_chunks
                    .iter()
                    .zip(new_chunks.iter())
                    .all(|(a, b)| a.heading_path == b.heading_path && a.content == b.content);
            if (!prev_sha.is_empty() && prev_sha == new_sha) || chunks_identical {
                let since = prev_meta
                    .as_ref()
                    .map(|m| m.last_checked_at.split('.').next().unwrap_or(m.last_checked_at.as_str()))
                    .unwrap_or("previous check");
                let msg = format!(
                    "No changes on `{slug}` ({url}) — sha256=`{}` unchanged since {since}.",
                    &new_sha[..12]
                );
                ("unchanged", msg, None)
            } else {
                let added_or_mod = compute_chunk_delta(&old_chunks, &new_chunks);
                let removed = compute_chunk_delta(&new_chunks, &old_chunks);
                let mut lines: Vec<String> = Vec::new();
                for c in added_or_mod.iter().take(RESEARCH_VAULT_DELTA_MAX_CHUNKS_PREVIEW) {
                    lines.push(format!(
                        "+ [{}] {}",
                        c.heading_path,
                        compact_preview(&c.content, RESEARCH_VAULT_DELTA_CHUNK_PREVIEW_CHARS)
                    ));
                }
                for c in removed.iter().take(RESEARCH_VAULT_DELTA_MAX_CHUNKS_PREVIEW) {
                    lines.push(format!(
                        "- [{}] {}",
                        c.heading_path,
                        compact_preview(&c.content, RESEARCH_VAULT_DELTA_CHUNK_PREVIEW_CHARS)
                    ));
                }
                let raw_delta = match lines.is_empty() {
                    true => format!(
                        "Content hash changed ({} -> {} chunks).",
                        old_chunks.len(),
                        new_chunks.len()
                    ),
                    false => lines.join("\n"),
                };
                let safe_delta = scrub_secrets(&raw_delta, secrets);
                let msg = format!(
                    "CHANGED `{slug}` ({url}) — sha256=`{}`:\n{safe_delta}",
                    &new_sha[..12]
                );
                ("changed", msg, Some(safe_delta))
            }
        }
    };

    let serialized_chunks = serde_json::to_string(&new_chunks)
        .map_err(|e| ZenkoError::Tool(format!("failed to serialize snapshot chunks: {e}")))?;
    store.set_kv(&snap_key, &serialized_chunks)?;

    if let Some(existing) = watches.iter_mut().find(|w| w.slug == slug) {
        existing.last_sha256 = new_sha.clone();
        existing.last_title = title.clone();
        existing.last_checked_at = now_iso.clone();
        if status == "changed" {
            existing.change_count = existing.change_count.saturating_add(1);
        }
        save_web_watches(store, watches)?;
    } else if register_watch {
        watches.push(WebWatchRecord {
            slug: slug.to_string(),
            url: url.to_string(),
            selector: selector.map(String::from),
            last_sha256: new_sha.clone(),
            last_title: title.clone(),
            last_checked_at: now_iso.clone(),
            change_count: 0,
        });
        save_web_watches(store, watches)?;
    }

    let metadata = json!({
        "slug": slug,
        "url": url,
        "selector": selector,
        "title": title,
        "status": status,
        "sha256": new_sha,
        "chunks": new_chunks.len(),
        "checked_at": now_iso,
        "delta": delta_summary,
    });
    Ok(PageDiffReport { rendered, metadata })
}

/// Shared parallel conditional HTTP delta refresh engine used by `research_vault(action="refresh")`,
/// Dream consolidation, and the WebUI 1-click Refresh endpoint.
pub async fn refresh_research_topic_sources(
    client: &Client,
    store: &SqliteStore,
    hub_dir: &Path,
    slug_or_id: &str,
    trigger: &str,
    secrets: &[String],
    cancel: CancellationToken,
) -> Result<ResearchRefreshReport> {
    let detail = store
        .get_research_topic(slug_or_id, false)?
        .ok_or_else(|| ZenkoError::Tool(format!("research topic `{slug_or_id}` not found")))?;

    let sem = Arc::new(Semaphore::new(RESEARCH_VAULT_MAX_REFRESH_CONCURRENCY));
    let mut join_set: JoinSet<ResearchRefreshSourceOutcome> = JoinSet::new();

    for src in detail
        .sources
        .iter()
        .filter(|s| !s.archived)
        .take(RESEARCH_VAULT_MAX_REFRESH_SOURCES)
        .cloned()
    {
        let client_cl = client.clone();
        let store_cl = store.clone();
        let secrets_cl = secrets.to_vec();
        let cancel_cl = cancel.clone();
        let sem_cl = sem.clone();

        join_set.spawn(async move {
            let Ok(_permit) = sem_cl.acquire_owned().await else {
                return ResearchRefreshSourceOutcome {
                    canonical_url: src.canonical_url,
                    title: src.title,
                    status: ResearchRefreshStatus::Failed,
                    http_status: None,
                    changed_chunks: 0,
                    delta_excerpt: None,
                    error: Some("refresh semaphore closed".into()),
                };
            };
            refresh_single_source(&client_cl, &store_cl, &src, &secrets_cl, cancel_cl).await
        });
    }

    let mut outcomes = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(outcome) = res {
            outcomes.push(outcome);
        }
    }

    let (mut not_mod, mut same_hash, mut updated, mut failed) = (0usize, 0usize, 0usize, 0usize);
    let mut changed_urls = Vec::new();
    for o in &outcomes {
        match o.status {
            ResearchRefreshStatus::NotModified => not_mod += 1,
            ResearchRefreshStatus::UnchangedHash => same_hash += 1,
            ResearchRefreshStatus::Updated => {
                updated += 1;
                changed_urls.push(o.canonical_url.clone());
            }
            ResearchRefreshStatus::Failed => failed += 1,
        }
    }

    let summary = format!(
        "Conditional refresh checked {} URL(s): {} 304-unchanged, {} hash-unchanged, {} updated, {} failed",
        outcomes.len(),
        not_mod,
        same_hash,
        updated,
        failed
    );
    let _ = store.record_topic_refresh_revision(&detail.topic.id, &summary, &changed_urls, trigger);
    if let Ok(Some(fresh_detail)) = store.get_research_topic(&detail.topic.slug, false) {
        let _ = sync_topic_dossier(hub_dir, &fresh_detail, secrets);
        if let Ok(all) = store.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT) {
            let _ = rebuild_research_index(hub_dir, &all);
        }
    }

    Ok(ResearchRefreshReport {
        topic_slug: detail.topic.slug,
        refreshed_at: Utc::now(),
        checked_sources: outcomes.len(),
        not_modified: not_mod,
        unchanged_hash: same_hash,
        updated_sources: updated,
        failed_sources: failed,
        outcomes,
    })
}

async fn refresh_single_source(
    client: &Client,
    store: &SqliteStore,
    src: &ResearchSourceRecord,
    secrets: &[String],
    cancel: CancellationToken,
) -> ResearchRefreshSourceOutcome {
    let fetched = fetch_conditional_ssrf_safe(
        client,
        &src.raw_url,
        src.etag.as_deref(),
        src.last_modified.as_deref(),
        cancel,
    )
    .await;

    match fetched {
        Err((status_opt, err_msg)) => {
            let _ = store.record_research_source_refresh(
                &src.canonical_url,
                None,
                None,
                None,
                None,
                status_opt,
                None,
                true,
                secrets,
            );
            ResearchRefreshSourceOutcome {
                canonical_url: src.canonical_url.clone(),
                title: src.title.clone(),
                status: ResearchRefreshStatus::Failed,
                http_status: status_opt,
                changed_chunks: 0,
                delta_excerpt: None,
                error: Some(err_msg),
            }
        }
        Ok(ConditionalFetch::NotModified { etag, last_modified }) => {
            let _ = store.record_research_source_refresh(
                &src.canonical_url,
                None,
                etag.as_deref(),
                last_modified.as_deref(),
                None,
                Some(304),
                None,
                false,
                secrets,
            );
            ResearchRefreshSourceOutcome {
                canonical_url: src.canonical_url.clone(),
                title: src.title.clone(),
                status: ResearchRefreshStatus::NotModified,
                http_status: Some(304),
                changed_chunks: 0,
                delta_excerpt: None,
                error: None,
            }
        }
        Ok(ConditionalFetch::Body {
            final_url,
            http_status,
            content_type,
            etag,
            last_modified,
            bytes,
        }) => {
            let (title_opt, extracted_md) = match is_pdf_payload(content_type.as_deref(), &final_url, &bytes) {
                true => (
                    None,
                    extract_pdf_text(&bytes, ZSEARCH_PDF_MAX_CHARS).unwrap_or_default(),
                ),
                false => {
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    let parsed = parse_http_url(&final_url).ok();
                    let origin = parsed.as_ref().map(|p| p.origin.as_str());
                    let base_dir = parsed.as_ref().map(|p| p.base_dir.as_str());
                    match should_parse_as_html(content_type.as_deref(), &body) {
                        true => html_to_readable_markdown(&body, origin, base_dir),
                        false => (None, body),
                    }
                }
            };
            let safe_title = scrub_secrets(
                &sanitize_untrusted_markup(title_opt.as_deref().unwrap_or(&src.title)),
                secrets,
            );
            let safe_md = scrub_secrets(&sanitize_untrusted_markup(&extracted_md), secrets);
            let new_sha = sha256_hex_str(&safe_md);

            if src.content_sha256.as_deref() == Some(new_sha.as_str()) {
                let _ = store.record_research_source_refresh(
                    &src.canonical_url,
                    Some(&safe_title),
                    etag.as_deref(),
                    last_modified.as_deref(),
                    Some(&new_sha),
                    Some(http_status),
                    None,
                    false,
                    secrets,
                );
                return ResearchRefreshSourceOutcome {
                    canonical_url: src.canonical_url.clone(),
                    title: safe_title,
                    status: ResearchRefreshStatus::UnchangedHash,
                    http_status: Some(http_status),
                    changed_chunks: 0,
                    delta_excerpt: None,
                    error: None,
                };
            }

            let old_chunks = store
                .get_research_source_chunks(&src.canonical_url)
                .unwrap_or_default();
            let new_chunks = chunk_markdown_by_headers(&safe_title, &safe_md, ZSEARCH_CHUNK_MAX_CHARS);
            let delta_chunks = compute_chunk_delta(&old_chunks, &new_chunks);
            let delta_preview = match delta_chunks.is_empty() {
                true => Some(compact_preview(&safe_md, RESEARCH_VAULT_DELTA_PREVIEW_CHARS)),
                false => {
                    let joined = delta_chunks
                        .iter()
                        .take(RESEARCH_VAULT_DELTA_MAX_CHUNKS_PREVIEW)
                        .map(|c| {
                            format!(
                                "[{}] {}",
                                c.heading_path,
                                compact_preview(&c.content, RESEARCH_VAULT_DELTA_CHUNK_PREVIEW_CHARS)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    Some(joined)
                }
            };

            let _ = store.record_research_source_refresh(
                &src.canonical_url,
                Some(&safe_title),
                etag.as_deref(),
                last_modified.as_deref(),
                Some(&new_sha),
                Some(http_status),
                Some(&new_chunks),
                false,
                secrets,
            );

            ResearchRefreshSourceOutcome {
                canonical_url: src.canonical_url.clone(),
                title: safe_title,
                status: ResearchRefreshStatus::Updated,
                http_status: Some(http_status),
                changed_chunks: delta_chunks.len(),
                delta_excerpt: delta_preview,
                error: None,
            }
        }
    }
}

/// Deterministic section-level SimHash + Jaccard delta diffing between previous and newly fetched chunks.
pub fn compute_chunk_delta(
    old_chunks: &[WebResearchChunkInput],
    new_chunks: &[WebResearchChunkInput],
) -> Vec<WebResearchChunkInput> {
    if old_chunks.is_empty() {
        return new_chunks.iter().take(4).cloned().collect();
    }
    let old_sigs: Vec<(u64, &str)> = old_chunks
        .iter()
        .map(|c| (compute_simhash64(&c.content), c.content.as_str()))
        .collect();

    let mut changed = Vec::new();
    for nc in new_chunks {
        let nh = compute_simhash64(&nc.content);
        let unchanged = old_sigs.iter().any(|(oh, old_txt)| {
            hamming_distance(nh, *oh) <= RESEARCH_VAULT_CHUNK_SIMHASH_MAX_HAMMING
                && shingle_jaccard(&nc.content, old_txt) >= RESEARCH_VAULT_CHUNK_JACCARD_SAME_THRESHOLD
        });
        if !unchanged {
            changed.push(nc.clone());
        }
    }
    changed
}

enum ConditionalFetch {
    NotModified {
        etag: Option<String>,
        last_modified: Option<String>,
    },
    Body {
        final_url: String,
        http_status: u16,
        content_type: Option<String>,
        etag: Option<String>,
        last_modified: Option<String>,
        bytes: Vec<u8>,
    },
}

async fn fetch_conditional_ssrf_safe(
    client: &Client,
    start_url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    cancel: CancellationToken,
) -> std::result::Result<ConditionalFetch, (Option<u16>, String)> {
    let mut current = start_url.trim().to_string();
    let timeout = Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS);

    for _hop in 0..=DEFAULT_WEB_FETCH_MAX_REDIRECTS {
        verify_url_safe(&current)
            .await
            .map_err(|e| (None, e.to_string()))?;

        let mut req = client
            .get(&current)
            .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT)
            .header("Accept", RESEARCH_VAULT_ACCEPT_HEADER);
        if let Some(et) = etag.filter(|s| !s.trim().is_empty()) {
            req = req.header("If-None-Match", et);
        }
        if let Some(lm) = last_modified.filter(|s| !s.trim().is_empty()) {
            req = req.header("If-Modified-Since", lm);
        }

        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err((None, "cancelled".into())),
            res = tokio::time::timeout(timeout, req.send()) => match res {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => return Err((None, format!("HTTP request error: {e}"))),
                Err(_) => return Err((None, "conditional refresh timed out".into())),
            }
        };

        let status = resp.status();
        let resp_etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let resp_lm = resp
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        match status {
            reqwest::StatusCode::NOT_MODIFIED => {
                return Ok(ConditionalFetch::NotModified {
                    etag: resp_etag,
                    last_modified: resp_lm,
                });
            }
            s if s.is_redirection() => {
                let Some(loc) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return Err((Some(s.as_u16()), "redirect missing Location".into()));
                };
                current = resolve_redirect_url(&current, loc)
                    .map_err(|e| (Some(s.as_u16()), e.to_string()))?;
                continue;
            }
            s if s.is_success() => {
                let ct = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                let is_pdf = ct
                    .as_deref()
                    .is_some_and(|c| c.to_ascii_lowercase().contains("application/pdf"));
                let cap = match is_pdf {
                    true => ZSEARCH_PDF_MAX_BYTES,
                    false => ZSEARCH_MAX_PAGE_BYTES,
                };
                let bytes = read_capped_bytes(resp, cap)
                    .await
                    .map_err(|e| (Some(s.as_u16()), e.to_string()))?;
                return Ok(ConditionalFetch::Body {
                    final_url: current,
                    http_status: s.as_u16(),
                    content_type: ct,
                    etag: resp_etag,
                    last_modified: resp_lm,
                    bytes,
                });
            }
            other => return Err((Some(other.as_u16()), format!("HTTP {other}"))),
        }
    }
    Err((None, "too many redirects".into()))
}

fn sha256_hex_str(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_tags_arg(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn parse_claims_arg(val: Option<&Value>) -> Vec<ResearchClaim> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let stmt = item.get("statement").and_then(Value::as_str)?.trim();
            if stmt.is_empty() {
                return None;
            }
            Some(ResearchClaim {
                id: item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                statement: stmt.to_string(),
                source_urls: parse_tags_arg(item.get("source_urls")),
                confidence: item
                    .get("confidence")
                    .and_then(Value::as_f64)
                    .unwrap_or(RESEARCH_VAULT_DEFAULT_CLAIM_CONFIDENCE)
                    .clamp(0.1, 1.0),
                verified_at: Utc::now(),
                status: item
                    .get("status")
                    .and_then(Value::as_str)
                    .and_then(ResearchClaimStatus::parse)
                    .unwrap_or_default(),
                superseded_by: item
                    .get("superseded_by")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
        })
        .collect()
}

fn parse_sources_arg(
    val: Option<&Value>,
    overrides: &std::collections::BTreeMap<String, ResearchSourceTier>,
) -> Vec<ResearchSourceInput> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            if let Some(raw_url) = item.as_str() {
                let u = raw_url.trim();
                let (_, dom, _) = zenko_memory::research_dossier::canonicalize_research_url(u);
                return (!u.is_empty()).then(|| ResearchSourceInput {
                    url: u.to_string(),
                    title: None,
                    source_tier: zenko_core::resolve_domain_tier_override(&dom, overrides),
                    role: ResearchSourceRole::Primary,
                    pinned: false,
                    etag: None,
                    last_modified: None,
                    content_sha256: None,
                    http_status: None,
                    engine_consensus: None,
                    text_density: None,
                    chunks: Vec::new(),
                });
            }
            let u = item.get("url").and_then(Value::as_str)?.trim();
            if u.is_empty() {
                return None;
            }
            let (_, dom, _) = zenko_memory::research_dossier::canonicalize_research_url(u);
            Some(ResearchSourceInput {
                url: u.to_string(),
                title: item.get("title").and_then(Value::as_str).map(str::to_string),
                source_tier: item
                    .get("source_tier")
                    .and_then(Value::as_str)
                    .and_then(ResearchSourceTier::parse)
                    .or_else(|| zenko_core::resolve_domain_tier_override(&dom, overrides)),
                role: item
                    .get("role")
                    .and_then(Value::as_str)
                    .and_then(ResearchSourceRole::parse)
                    .unwrap_or_default(),
                pinned: item.get("pinned").and_then(Value::as_bool).unwrap_or(false),
                etag: None,
                last_modified: None,
                content_sha256: None,
                http_status: None,
                engine_consensus: None,
                text_density: None,
                chunks: Vec::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_delta_isolates_only_modified_sections() {
        let old = vec![
            WebResearchChunkInput {
                heading_path: "Install".into(),
                chunk_index: 0,
                content: "Install via cargo install zenko-cli and configure zenko.toml cleanly.".into(),
            },
            WebResearchChunkInput {
                heading_path: "Features".into(),
                chunk_index: 1,
                content: "Supports SQLite WAL, mimalloc, and rustls networking out of the box.".into(),
            },
        ];
        let new = vec![
            WebResearchChunkInput {
                heading_path: "Install".into(),
                chunk_index: 0,
                content: "Install via cargo install zenko-cli and configure zenko.toml cleanly.".into(),
            },
            WebResearchChunkInput {
                heading_path: "Release v2".into(),
                chunk_index: 1,
                content: "New v2 release introduces hybrid Research Vault with TurboQuant vector search and conditional ETag refresh.".into(),
            },
        ];
        let delta = compute_chunk_delta(&old, &new);
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].heading_path, "Release v2");
    }

    #[tokio::test]
    async fn research_vault_tool_full_crud_roundtrip() {
        let base = std::env::temp_dir().join(format!("zenko_rv_tool_{}", zenko_core::new_id()));
        let store = SqliteStore::open(base.join("zenko.db")).expect("db");
        let vault = Arc::new(SecretVault::open(base.join("vault.enc"), base.join("vault.key")));
        let cfg = Arc::new(RwLock::new(ResearchVaultConfig::default()));
        let tool = ResearchVaultTool::new(Client::new(), store, cfg, vault);
        let ctx = ToolContext {
            session_id: "s_test".into(),
            workspace_dir: base.join("ws"),
            data_dir: base.join("data"),
            hub_dir: base.join("hub"),
            shell_timeout_secs: 30,
            auto_background_after_secs: 15,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        };
        let cancel = CancellationToken::new();

        // 1. Upsert
        let res = tool
            .execute(
                &ctx,
                json!({
                    "action": "upsert",
                    "slug": "hermes-agent",
                    "title": "Hermes Agent",
                    "category": "ai",
                    "volatility": "fast_moving",
                    "summary": "Nous Research autonomous coding & research agent.",
                    "sources": [{"url": "https://github.com/NousResearch/hermes-agent", "title": "GitHub Repo", "pinned": true}],
                    "claims": [{"statement": "Supports tool calling and memory.", "confidence": 0.9}]
                }),
                cancel.clone(),
            )
            .await
            .expect("upsert");
        assert!(!res.is_error);
        assert!(res.content.contains("hermes-agent"));

        // 2. Recall
        let rec = tool
            .execute(
                &ctx,
                json!({ "action": "recall", "query": "Nous Research autonomous agent" }),
                cancel.clone(),
            )
            .await
            .expect("recall");
        assert!(rec.content.contains("hermes-agent"));
        assert!(rec.content.contains("https://github.com/NousResearch/hermes-agent"));

        // 3. Stats & Export
        let st = tool
            .execute(&ctx, json!({ "action": "stats" }), cancel.clone())
            .await
            .expect("stats");
        assert!(st.content.contains("topics=1 active"));

        let exp = tool
            .execute(
                &ctx,
                json!({ "action": "export", "bundle_name": "rv-backup" }),
                cancel.clone(),
            )
            .await
            .expect("export");
        assert!(exp.content.contains("rv-backup.json"));

        // 4. Delete & Re-import
        let del = tool
            .execute(
                &ctx,
                json!({ "action": "delete_topic", "slug": "hermes-agent" }),
                cancel.clone(),
            )
            .await
            .expect("delete");
        assert!(del.content.contains("removed=true"));

        let imp = tool
            .execute(
                &ctx,
                json!({ "action": "import", "bundle_name": "rv-backup" }),
                cancel,
            )
            .await
            .expect("import");
        assert!(imp.content.contains("Imported 1 research topic"));

        // 5. Watch registry & diff slug determinism
        assert_eq!(ResearchVaultAction::parse("diff"), Some(ResearchVaultAction::Diff));
        assert_eq!(ResearchVaultAction::parse("watch"), Some(ResearchVaultAction::Watch));
        let slug1 = derive_watch_slug(None, "https://docs.rs/tokio", Some("main"));
        let slug2 = derive_watch_slug(None, "https://docs.rs/tokio", Some("main"));
        let slug3 = derive_watch_slug(None, "https://docs.rs/tokio", None);
        assert_eq!(slug1, slug2);
        assert_ne!(slug1, slug3);
        let empty_list = tool
            .execute(&ctx, json!({ "action": "watch", "watch_op": "list" }), CancellationToken::new())
            .await
            .expect("watch list");
        assert!(empty_list.content.contains("No URL watches registered"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
