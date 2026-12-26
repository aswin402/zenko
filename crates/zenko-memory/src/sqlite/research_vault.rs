//! SQLite Canonical Storage + Hybrid FTS5 BM25 + TurboQuant Vector RAG Engine
//! for Zenko's Internal Research Vault.
//!
//! Zero external vector DB, 0 MB extra idle RAM, zero regex, zero `.unwrap()`.

use super::*;
use crate::research_dossier::{canonicalize_research_url, sanitize_research_slug};
use std::collections::BTreeSet;
use zenko_core::{
    RESEARCH_VAULT_CLAIM_DEDUP_MAX_HAMMING, RESEARCH_VAULT_CLAIM_DEDUP_MIN_JACCARD,
    RESEARCH_VAULT_DEAD_FAIL_THRESHOLD, RESEARCH_VAULT_DEFAULT_CATEGORY,
    RESEARCH_VAULT_DEFAULT_TEXT_DENSITY, RESEARCH_VAULT_EXCERPT_PREVIEW_CHARS,
    RESEARCH_VAULT_LIST_DEFAULT_LIMIT, RESEARCH_VAULT_LIST_MAX_LIMIT,
    RESEARCH_VAULT_MAX_CHUNKS_PER_SOURCE, RESEARCH_VAULT_MAX_CLAIMS_PER_TOPIC,
    RESEARCH_VAULT_MAX_MATCHED_URLS, RESEARCH_VAULT_MAX_REVISIONS_RETURNED,
    RESEARCH_VAULT_MAX_SOURCES_PER_TOPIC, RESEARCH_VAULT_MAX_SUMMARY_CHARS,
    RESEARCH_VAULT_MAX_TAGS_PER_TOPIC, RESEARCH_VAULT_MAX_TITLE_CHARS,
    RESEARCH_VAULT_RECALL_DEFAULT_LIMIT, RESEARCH_VAULT_RECALL_LONG_LEXICAL_RATIO,
    RESEARCH_VAULT_RECALL_MAX_LIMIT, RESEARCH_VAULT_RECALL_MIN_COSINE,
    RESEARCH_VAULT_RECALL_MIN_SCORE, RESEARCH_VAULT_RECALL_STOPWORDS, RESEARCH_VAULT_RRF_K,
    RESEARCH_VAULT_RRF_WEIGHT_FTS, RESEARCH_VAULT_RRF_WEIGHT_VEC,
    RESEARCH_VAULT_STANDALONE_MIN_SCORE, RESEARCH_VAULT_STANDALONE_SOURCE_FACTOR,
    RESEARCH_VAULT_TOPIC_BASE_VALUE,
    RESEARCH_VAULT_TOPIC_CLAIM_CAP, RESEARCH_VAULT_TOPIC_CLAIM_STEP,
    RESEARCH_VAULT_TOPIC_PIN_BONUS, RESEARCH_VAULT_TURBOQUANT_SCAN_LIMIT, ResearchClaim,
    ResearchClaimStatus, ResearchFreshnessState, ResearchRevisionRecord, ResearchSourceInput,
    ResearchSourceRecord, ResearchSourceRole, ResearchSourceTier, ResearchTopicDetail,
    ResearchTopicRecord, ResearchTopicUpsertInput, ResearchVaultBundle, ResearchVaultHit,
    ResearchVaultStats, ResearchVolatility, WebResearchChunkInput,
    compute_bayesian_domain_reputation, compute_research_freshness, compute_research_recall_score,
    compute_research_source_value, compute_structural_content_density,
};

fn domain_bayesian_reputation_tx(conn: &Connection, domain: &str) -> f64 {
    let stats = conn
        .query_row(
            "SELECT COALESCE(SUM(citation_count), 0), COALESCE(SUM(fetch_count), 0),
                    COALESCE(SUM(fail_count), 0), COALESCE(SUM(pinned), 0)
             FROM research_sources
             WHERE domain = ?1 AND archived = 0",
            params![domain],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .unwrap_or((0, 0, 0, 0));
    compute_bayesian_domain_reputation(stats.0, stats.1, stats.2, stats.3)
}

struct TopicRrfAccum {
    rrf: f64,
    max_cos: f32,
    excerpt: String,
    matched_urls: BTreeSet<String>,
}

fn accumulate_topic_rrf(
    topic_rrf: &mut HashMap<String, TopicRrfAccum>,
    topic_id: String,
    rrf: f64,
    cos: f32,
    excerpt: &str,
    url: Option<String>,
) {
    let entry = topic_rrf.entry(topic_id).or_insert_with(|| TopicRrfAccum {
        rrf: 0.0,
        max_cos: 0.0,
        excerpt: String::new(),
        matched_urls: BTreeSet::new(),
    });
    entry.rrf += rrf;
    if cos > entry.max_cos {
        entry.max_cos = cos;
    }
    if entry.excerpt.is_empty() && !excerpt.is_empty() {
        entry.excerpt = compact_preview(excerpt, RESEARCH_VAULT_EXCERPT_PREVIEW_CHARS);
    }
    if let Some(u) = url {
        entry.matched_urls.insert(u);
    }
}

/// Deterministic zero-regex extractor of atomic lowercase alphanumeric query terms,
/// filtering generic Research Vault boilerplate (`open`, `source`, `best`, `2026`, ...)
/// with fallback to all non-trivial terms if a query consists exclusively of stopwords.
fn extract_meaningful_vault_terms(query: &str) -> Vec<String> {
    let mut all_terms: Vec<String> = Vec::new();
    let mut seen_all: BTreeSet<String> = BTreeSet::new();
    for raw in query.split(|c: char| !c.is_alphanumeric()) {
        let lower = raw.to_ascii_lowercase();
        if lower.len() >= 2 && seen_all.insert(lower.clone()) {
            all_terms.push(lower);
        }
    }
    let meaningful: Vec<String> = all_terms
        .iter()
        .filter(|t| !RESEARCH_VAULT_RECALL_STOPWORDS.contains(&t.as_str()))
        .cloned()
        .collect();
    match meaningful.is_empty() {
        true => all_terms,
        false => meaningful,
    }
}

fn tokenize_vault_corpus(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() >= 2)
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Exact or simple English inflection match (`-s`, `-es`, `-ed`, `-ing`), avoiding
/// false stems like `"engine"` matching `"engineer"`.
fn vault_token_matches(q: &str, doc_tokens: &BTreeSet<String>) -> bool {
    if doc_tokens.contains(q) {
        return true;
    }
    if q.len() < 4 {
        return false;
    }
    for suffix in ["s", "es", "ed", "ing"] {
        if doc_tokens.contains(&format!("{q}{suffix}")) {
            return true;
        }
        if let Some(stem) = q.strip_suffix(suffix)
            && stem.len() >= 4
            && doc_tokens.contains(stem)
        {
            return true;
        }
    }
    false
}

fn compute_vault_lexical_overlap(q_terms: &[String], corpus: &str) -> (usize, usize, f64) {
    let total = q_terms.len();
    if total == 0 {
        return (0, 0, 0.0);
    }
    let doc_tokens = tokenize_vault_corpus(corpus);
    let matched = q_terms
        .iter()
        .filter(|t| vault_token_matches(t, &doc_tokens))
        .count();
    (matched, total, (matched as f64) / (total as f64))
}

fn min_lexical_terms_needed(total_terms: usize) -> usize {
    match total_terms {
        0 => 0,
        1 => 1,
        2..=3 => 2,
        n => ((n as f64) * RESEARCH_VAULT_RECALL_LONG_LEXICAL_RATIO)
            .ceil()
            .max(2.0) as usize,
    }
}

fn trim_chars(raw: &str, max_chars: usize) -> String {
    let t = raw.trim();
    match t.chars().count() <= max_chars {
        true => t.to_string(),
        false => t.chars().take(max_chars).collect(),
    }
}

fn topic_doc_key(topic_id: &str) -> String {
    format!("topic:{topic_id}")
}

fn chunk_doc_key(canonical_url: &str, chunk_index: usize) -> String {
    format!("chunk:{canonical_url}#{chunk_index}")
}

fn row_to_source(
    r: &rusqlite::Row<'_>,
    role: Option<ResearchSourceRole>,
    now: DateTime<Utc>,
) -> rusqlite::Result<ResearchSourceRecord> {
    let tier = ResearchSourceTier::parse(&r.get::<_, String>(4)?).unwrap_or_default();
    let last_verified_at = parse_dt(&r.get::<_, String>(14)?);
    let (freshness_score, freshness_state) =
        compute_research_freshness(last_verified_at, now, tier.default_volatility());
    Ok(ResearchSourceRecord {
        canonical_url: r.get(0)?,
        raw_url: r.get(1)?,
        domain: r.get(2)?,
        title: r.get(3)?,
        source_tier: tier,
        value_score: r.get(5)?,
        etag: r.get(6)?,
        last_modified: r.get(7)?,
        content_sha256: r.get(8)?,
        http_status: r.get::<_, Option<i64>>(9)?.map(|v| v.clamp(0, 65535) as u16),
        fetch_count: r.get(10)?,
        fail_count: r.get(11)?,
        citation_count: r.get(12)?,
        pinned: r.get::<_, i64>(13)? != 0,
        last_verified_at,
        first_seen_at: parse_dt(&r.get::<_, String>(15)?),
        last_changed_at: r.get::<_, Option<String>>(16)?.map(|s| parse_dt(&s)),
        archived: r.get::<_, i64>(17)? != 0,
        role,
        freshness_score,
        freshness_state,
    })
}

fn row_to_topic(
    r: &rusqlite::Row<'_>,
    source_count: usize,
    now: DateTime<Utc>,
) -> rusqlite::Result<ResearchTopicRecord> {
    let volatility = ResearchVolatility::parse(&r.get::<_, String>(4)?).unwrap_or_default();
    let claims_raw: String = r.get(6)?;
    let tags_raw: String = r.get(7)?;
    let claims: Vec<ResearchClaim> = serde_json::from_str(&claims_raw).unwrap_or_default();
    let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
    let last_verified_at = parse_dt(&r.get::<_, String>(12)?);
    let (freshness_score, freshness_state) =
        compute_research_freshness(last_verified_at, now, volatility);
    Ok(ResearchTopicRecord {
        id: r.get(0)?,
        slug: r.get(1)?,
        title: r.get(2)?,
        category: r.get(3)?,
        volatility,
        summary: r.get(5)?,
        claims,
        tags,
        pinned: r.get::<_, i64>(8)? != 0,
        value_score: r.get(9)?,
        access_count: r.get(10)?,
        revision_count: r.get(11)?,
        last_verified_at,
        created_at: parse_dt(&r.get::<_, String>(13)?),
        updated_at: parse_dt(&r.get::<_, String>(14)?),
        archived: r.get::<_, i64>(15)? != 0,
        freshness_score,
        freshness_state,
        source_count,
    })
}

fn row_to_revision(r: &rusqlite::Row<'_>) -> rusqlite::Result<ResearchRevisionRecord> {
    Ok(ResearchRevisionRecord {
        id: r.get(0)?,
        topic_id: r.get(1)?,
        revision_num: r.get(2)?,
        trigger: r.get(3)?,
        delta_summary: r.get(4)?,
        added_urls: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        changed_urls: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
        superseded_claims: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
        created_at: parse_dt(&r.get::<_, String>(8)?),
    })
}

fn index_research_vector(
    conn: &Connection,
    doc_key: &str,
    topic_id: Option<&str>,
    source_url: Option<&str>,
    text: &str,
    now_str: &str,
) -> rusqlite::Result<()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let vec = TurboQuantCodec::default_memory_codec().encode_text(trimmed);
    let blob = vec.to_bytes();
    conn.execute(
        "INSERT OR REPLACE INTO research_vectors (doc_key, topic_id, source_url, dim, bits, vec_blob, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            doc_key,
            topic_id,
            source_url,
            vec.dim as i64,
            vec.bits.bits_per_coord() as i64,
            blob,
            now_str,
        ],
    )?;
    Ok(())
}

impl SqliteStore {
    // ─── Internal Research Vault (CRUD + Hybrid FTS5/TurboQuant + Delta Tracking) ───

    /// Upserts a canonical URL into `research_sources` with declarative value scoring,
    /// conditional HTTP metadata (`etag`/`last_modified`/`content_sha256`), and optional chunk RAG.
    pub fn upsert_research_source(
        &self,
        input: &ResearchSourceInput,
        secrets: &[String],
    ) -> Result<ResearchSourceRecord> {
        let (canonical, domain, _path) = canonicalize_research_url(&input.url);
        if canonical.is_empty() || domain.is_empty() {
            return Err(ZenkoError::Storage("research source URL is empty or invalid".into()));
        }
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let tier = input.source_tier.unwrap_or_default();
        let clean_title = sanitize_memory_text_with_secrets(
            input
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&domain),
            secrets,
        );
        let title_capped = trim_chars(&clean_title, RESEARCH_VAULT_MAX_TITLE_CHARS);
        let engine_consensus = input.engine_consensus.unwrap_or(1);
        let text_density = input
            .text_density
            .unwrap_or_else(|| compute_structural_content_density(&input.chunks));

        self.with_conn(|conn| {
            let domain_rep = domain_bayesian_reputation_tx(conn, &domain);
            let existing: Option<(i64, i64, i64, i64, Option<String>, Option<String>, Option<String>, Option<String>, String)> = conn
                .query_row(
                    "SELECT fetch_count, fail_count, citation_count, pinned, etag, last_modified, content_sha256, last_changed_at, source_tier
                     FROM research_sources WHERE canonical_url = ?1",
                    params![canonical],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
                )
                .optional()?;

            let (fetch_count, fail_count, citation_count, pinned, etag, last_modified, prev_sha, prev_changed, resolved_tier) =
                match existing {
                    Some((fc, fail, cite, pin, e, lm, sha, chg, prev_tier_str)) => {
                        let prev_tier = ResearchSourceTier::parse(&prev_tier_str).unwrap_or_default();
                        let next_tier = input.source_tier.unwrap_or(prev_tier);
                        (
                            fc.saturating_add(1),
                            fail,
                            cite,
                            pin != 0 || input.pinned,
                            input.etag.clone().or(e),
                            input.last_modified.clone().or(lm),
                            sha,
                            chg,
                            next_tier,
                        )
                    }
                    None => (
                        1,
                        0,
                        0,
                        input.pinned,
                        input.etag.clone(),
                        input.last_modified.clone(),
                        None,
                        Some(now_str.clone()),
                        tier,
                    ),
                };

            let next_sha = input.content_sha256.clone().or(prev_sha.clone());
            let changed_at = match (&prev_sha, &input.content_sha256) {
                (Some(old), Some(new_h)) if old != new_h => Some(now_str.clone()),
                (None, Some(_)) => Some(now_str.clone()),
                _ => prev_changed,
            };
            let value_score = compute_research_source_value(
                resolved_tier,
                domain_rep,
                engine_consensus,
                text_density,
                citation_count,
                fail_count,
                fetch_count,
                pinned,
            );

            conn.execute(
                "INSERT INTO research_sources (
                    canonical_url, raw_url, domain, title, source_tier, value_score,
                    etag, last_modified, content_sha256, http_status,
                    fetch_count, fail_count, citation_count, pinned,
                    last_verified_at, first_seen_at, last_changed_at, archived
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15, ?16, 0)
                 ON CONFLICT(canonical_url) DO UPDATE SET
                    raw_url = excluded.raw_url,
                    title = CASE WHEN length(excluded.title) > 0 THEN excluded.title ELSE research_sources.title END,
                    source_tier = excluded.source_tier,
                    value_score = excluded.value_score,
                    etag = COALESCE(excluded.etag, research_sources.etag),
                    last_modified = COALESCE(excluded.last_modified, research_sources.last_modified),
                    content_sha256 = COALESCE(excluded.content_sha256, research_sources.content_sha256),
                    http_status = COALESCE(excluded.http_status, research_sources.http_status),
                    fetch_count = excluded.fetch_count,
                    pinned = excluded.pinned,
                    last_verified_at = excluded.last_verified_at,
                    last_changed_at = COALESCE(excluded.last_changed_at, research_sources.last_changed_at),
                    archived = 0",
                params![
                    canonical,
                    input.url.trim(),
                    domain,
                    title_capped,
                    resolved_tier.as_str(),
                    value_score,
                    etag,
                    last_modified,
                    next_sha,
                    input.http_status.map(i64::from),
                    fetch_count,
                    fail_count,
                    citation_count,
                    i64::from(pinned),
                    now_str,
                    changed_at,
                ],
            )?;

            if !input.chunks.is_empty() {
                replace_source_chunks_tx(conn, &canonical, &title_capped, &input.chunks, secrets, &now_str)?;
            }

            conn.query_row(
                "SELECT canonical_url, raw_url, domain, title, source_tier, value_score,
                        etag, last_modified, content_sha256, http_status,
                        fetch_count, fail_count, citation_count, pinned,
                        last_verified_at, first_seen_at, last_changed_at, archived
                 FROM research_sources WHERE canonical_url = ?1",
                params![canonical],
                |r| row_to_source(r, Some(input.role), now),
            )
        })
    }

    /// Creates or merges a curated Research Vault topic dossier with structured claims,
    /// linked canonical sources, FTS5 + TurboQuant indexing, and an append-only revision log.
    pub fn upsert_research_topic(
        &self,
        input: &ResearchTopicUpsertInput,
        secrets: &[String],
    ) -> Result<ResearchTopicDetail> {
        let raw_slug = input
            .slug
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&input.title);
        let slug = sanitize_research_slug(raw_slug);
        let clean_title = trim_chars(
            &sanitize_memory_text_with_secrets(&input.title, secrets),
            RESEARCH_VAULT_MAX_TITLE_CHARS,
        );
        if clean_title.is_empty() {
            return Err(ZenkoError::Storage("research topic title cannot be empty".into()));
        }
        let clean_summary = trim_chars(
            &sanitize_memory_text_with_secrets(&input.summary, secrets),
            RESEARCH_VAULT_MAX_SUMMARY_CHARS,
        );
        let now = Utc::now();
        let now_str = now.to_rfc3339();

        // First upsert all supplied sources so canonical URLs & chunks exist.
        let mut linked_sources: Vec<(String, ResearchSourceRole, f64)> = Vec::new();
        let mut added_urls: Vec<String> = Vec::new();
        for src_in in input.sources.iter().take(RESEARCH_VAULT_MAX_SOURCES_PER_TOPIC) {
            if src_in.url.trim().is_empty() {
                continue;
            }
            if let Ok(rec) = self.upsert_research_source(src_in, secrets) {
                if !linked_sources.iter().any(|(u, _, _)| u == &rec.canonical_url) {
                    linked_sources.push((rec.canonical_url.clone(), src_in.role, rec.value_score));
                    added_urls.push(rec.canonical_url);
                }
            }
        }

        let topic_id = self.with_conn(|conn| {
            let existing: Option<(String, String, String, String, String, String, i64, i64, String)> = conn
                .query_row(
                    "SELECT id, category, volatility, summary, claims_json, tags_json, pinned, revision_count, created_at
                     FROM research_topics WHERE slug = ?1",
                    params![slug],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                        ))
                    },
                )
                .optional()?;

            let (id, category, volatility, mut claims, mut tags, pinned, next_rev, created_at_str, is_new) =
                match existing {
                    Some((id, prev_cat, prev_vol, _prev_sum, prev_claims, prev_tags, prev_pin, prev_rev, prev_created)) => {
                        let cat = input
                            .category
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .unwrap_or(prev_cat);
                        let vol = input
                            .volatility
                            .or_else(|| ResearchVolatility::parse(&prev_vol))
                            .unwrap_or_default();
                        let parsed_claims: Vec<ResearchClaim> =
                            serde_json::from_str(&prev_claims).unwrap_or_default();
                        let parsed_tags: Vec<String> =
                            serde_json::from_str(&prev_tags).unwrap_or_default();
                        let pin = input.pinned.unwrap_or(prev_pin != 0);
                        (id, cat, vol, parsed_claims, parsed_tags, pin, prev_rev.saturating_add(1), prev_created, false)
                    }
                    None => {
                        let cat = input
                            .category
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(RESEARCH_VAULT_DEFAULT_CATEGORY)
                            .to_string();
                        let vol = input.volatility.unwrap_or(ResearchVolatility::FastMoving);
                        let pin = input.pinned.unwrap_or(false);
                        (new_id(), cat, vol, Vec::new(), Vec::new(), pin, 1, now_str.clone(), true)
                    }
                };

            // Mark explicitly superseded claims cleanly (preserving full provenance history).
            let mut superseded_ids: Vec<String> = Vec::new();
            for c in &mut claims {
                if input.supersede_claim_ids.iter().any(|sid| sid == &c.id)
                    && c.status != ResearchClaimStatus::Superseded
                {
                    c.status = ResearchClaimStatus::Superseded;
                    superseded_ids.push(c.id.clone());
                }
            }

            // Merge incoming claims with SimHash/Jaccard dedup (zero duplicate claim bloat).
            for raw_c in &input.claims {
                let clean_stmt = sanitize_memory_text_with_secrets(raw_c.statement.trim(), secrets);
                if clean_stmt.is_empty() {
                    continue;
                }
                let incoming_hash = compute_simhash64(&clean_stmt);
                let canon_urls: Vec<String> = raw_c
                    .source_urls
                    .iter()
                    .map(|u| canonicalize_research_url(u).0)
                    .filter(|u| !u.is_empty())
                    .collect();

                match claims.iter_mut().find(|existing_c| {
                    existing_c.status == ResearchClaimStatus::Active
                        && hamming_distance(incoming_hash, compute_simhash64(&existing_c.statement))
                            <= RESEARCH_VAULT_CLAIM_DEDUP_MAX_HAMMING
                        && shingle_jaccard(&clean_stmt, &existing_c.statement)
                            >= RESEARCH_VAULT_CLAIM_DEDUP_MIN_JACCARD
                }) {
                    Some(prev) => {
                        prev.statement = clean_stmt;
                        prev.confidence = prev.confidence.max(raw_c.confidence).clamp(0.1, 1.0);
                        prev.verified_at = now;
                        for u in canon_urls {
                            if !prev.source_urls.contains(&u) {
                                prev.source_urls.push(u);
                            }
                        }
                    }
                    None => {
                        let cid = match raw_c.id.trim().is_empty() {
                            true => format!("clm_{}", &new_id()[..8]),
                            false => raw_c.id.trim().to_string(),
                        };
                        claims.push(ResearchClaim {
                            id: cid,
                            statement: clean_stmt,
                            source_urls: canon_urls,
                            confidence: raw_c.confidence.clamp(0.1, 1.0),
                            verified_at: now,
                            status: raw_c.status,
                            superseded_by: raw_c.superseded_by.clone(),
                        });
                    }
                }
            }
            if claims.len() > RESEARCH_VAULT_MAX_CLAIMS_PER_TOPIC {
                let overflow = claims.len() - RESEARCH_VAULT_MAX_CLAIMS_PER_TOPIC;
                claims.drain(0..overflow);
            }

            // Merge tags deterministically.
            let mut tag_set: BTreeSet<String> = tags.drain(..).collect();
            for t in &input.tags {
                let norm = t.trim().to_ascii_lowercase();
                if !norm.is_empty() {
                    tag_set.insert(norm);
                }
            }
            let merged_tags: Vec<String> = tag_set
                .into_iter()
                .take(RESEARCH_VAULT_MAX_TAGS_PER_TOPIC)
                .collect();

            let claims_json = serde_json::to_string(&claims).unwrap_or_else(|_| "[]".into());
            let tags_json = serde_json::to_string(&merged_tags).unwrap_or_else(|_| "[]".into());

            // Upsert parent topic BEFORE linking foreign-key rows in `research_topic_sources`.
            conn.execute(
                "INSERT INTO research_topics (
                    id, slug, title, category, volatility, summary, claims_json, tags_json,
                    pinned, value_score, access_count, revision_count,
                    last_verified_at, created_at, updated_at, archived
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0.65, 0, ?10, ?11, ?12, ?11, 0)
                 ON CONFLICT(slug) DO UPDATE SET
                    title = excluded.title,
                    category = excluded.category,
                    volatility = excluded.volatility,
                    summary = excluded.summary,
                    claims_json = excluded.claims_json,
                    tags_json = excluded.tags_json,
                    pinned = excluded.pinned,
                    revision_count = excluded.revision_count,
                    last_verified_at = excluded.last_verified_at,
                    updated_at = excluded.updated_at,
                    archived = 0",
                params![
                    id,
                    slug,
                    clean_title,
                    category,
                    volatility.as_str(),
                    clean_summary,
                    claims_json,
                    tags_json,
                    i64::from(pinned),
                    next_rev,
                    now_str,
                    created_at_str,
                ],
            )?;

            // Link sources in join table now that parent topic exists.
            for (canon_url, role, _) in &linked_sources {
                conn.execute(
                    "INSERT INTO research_topic_sources (topic_id, canonical_url, role, linked_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(topic_id, canonical_url) DO UPDATE SET role = excluded.role",
                    params![id, canon_url, role.as_str(), now_str],
                )?;
            }

            // Compute aggregate topic value score from linked sources + claims + pin status.
            let avg_src_val: f64 = conn
                .query_row(
                    "SELECT COALESCE(AVG(s.value_score), ?2)
                     FROM research_topic_sources ts
                     JOIN research_sources s ON s.canonical_url = ts.canonical_url
                     WHERE ts.topic_id = ?1 AND s.archived = 0",
                    params![id, RESEARCH_VAULT_TOPIC_BASE_VALUE],
                    |r| r.get(0),
                )
                .unwrap_or(RESEARCH_VAULT_TOPIC_BASE_VALUE);
            let claim_boost =
                ((claims.len() as f64) * RESEARCH_VAULT_TOPIC_CLAIM_STEP).min(RESEARCH_VAULT_TOPIC_CLAIM_CAP);
            let pin_boost = match pinned {
                true => RESEARCH_VAULT_TOPIC_PIN_BONUS,
                false => 0.0,
            };
            let topic_value = (avg_src_val + claim_boost + pin_boost).clamp(0.0, 1.0);
            conn.execute(
                "UPDATE research_topics SET value_score = ?1 WHERE id = ?2",
                params![topic_value, id],
            )?;

            // Index topic summary + active claims + tags in FTS5 & TurboQuant vectors.
            let claims_blob: String = claims
                .iter()
                .filter(|c| c.status == ResearchClaimStatus::Active)
                .map(|c| c.statement.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let combined_body = format!(
                "{clean_summary}\n{claims_blob}\n{}",
                merged_tags.join(" ")
            );
            let dkey = topic_doc_key(&id);
            conn.execute("DELETE FROM research_fts WHERE doc_key = ?1", params![dkey])?;
            conn.execute(
                "INSERT INTO research_fts (doc_key, topic_id, source_url, title, heading_path, content)
                 VALUES (?1, ?2, '', ?3, ?4, ?5)",
                params![dkey, id, clean_title, merged_tags.join(" · "), combined_body],
            )?;
            let vec_text = format!("{clean_title} {combined_body}");
            index_research_vector(conn, &dkey, Some(&id), None, &vec_text, &now_str)?;

            // Record append-only revision entry.
            let trigger = input
                .trigger
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(match is_new {
                    true => "create",
                    false => "update",
                });
            let delta = input
                .delta_summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| match is_new {
                    true => format!(
                        "Created dossier with {} claim(s) and {} source(s)",
                        claims.len(),
                        added_urls.len()
                    ),
                    false => format!(
                        "Updated dossier (r{next_rev}): {} active claim(s), {} linked URL(s)",
                        claims
                            .iter()
                            .filter(|c| c.status == ResearchClaimStatus::Active)
                            .count(),
                        added_urls.len()
                    ),
                });
            conn.execute(
                "INSERT INTO research_revisions (
                    id, topic_id, revision_num, trigger, delta_summary,
                    added_urls_json, changed_urls_json, superseded_claims_json, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', ?7, ?8)",
                params![
                    new_id(),
                    id,
                    next_rev,
                    trigger,
                    sanitize_memory_text_with_secrets(&delta, secrets),
                    serde_json::to_string(&added_urls).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&superseded_ids).unwrap_or_else(|_| "[]".into()),
                    now_str,
                ],
            )?;

            Ok(id)
        })?;

        self.get_research_topic(&topic_id, false)?
            .ok_or_else(|| ZenkoError::Storage("failed to reload upserted research topic".into()))
    }

    /// Loads full topic detail (dossier + linked canonical sources + revision history).
    pub fn get_research_topic(
        &self,
        slug_or_id: &str,
        touch_access: bool,
    ) -> Result<Option<ResearchTopicDetail>> {
        let needle = slug_or_id.trim();
        if needle.is_empty() {
            return Ok(None);
        }
        let norm_slug = sanitize_research_slug(needle);
        let now = Utc::now();

        self.with_conn(|conn| {
            let topic_opt = conn
                .query_row(
                    "SELECT t.id, t.slug, t.title, t.category, t.volatility, t.summary, t.claims_json, t.tags_json,
                            t.pinned, t.value_score, t.access_count, t.revision_count,
                            t.last_verified_at, t.created_at, t.updated_at, t.archived,
                            (SELECT COUNT(*) FROM research_topic_sources ts WHERE ts.topic_id = t.id)
                     FROM research_topics t
                     WHERE t.slug = ?1 OR t.id = ?2
                     LIMIT 1",
                    params![norm_slug, needle],
                    |r| {
                        let sc: i64 = r.get(16)?;
                        row_to_topic(r, sc.max(0) as usize, now)
                    },
                )
                .optional()?;

            let Some(mut topic) = topic_opt else {
                return Ok(None);
            };

            if touch_access {
                let _ = conn.execute(
                    "UPDATE research_topics SET access_count = access_count + 1 WHERE id = ?1",
                    params![topic.id],
                );
                topic.access_count = topic.access_count.saturating_add(1);
            }

            let mut src_stmt = conn.prepare(
                "SELECT s.canonical_url, s.raw_url, s.domain, s.title, s.source_tier, s.value_score,
                        s.etag, s.last_modified, s.content_sha256, s.http_status,
                        s.fetch_count, s.fail_count, s.citation_count, s.pinned,
                        s.last_verified_at, s.first_seen_at, s.last_changed_at, s.archived,
                        ts.role
                 FROM research_topic_sources ts
                 JOIN research_sources s ON s.canonical_url = ts.canonical_url
                 WHERE ts.topic_id = ?1
                 ORDER BY s.pinned DESC, s.value_score DESC, s.last_verified_at DESC",
            )?;
            let sources = src_stmt
                .query_map(params![topic.id], |r| {
                    let role = ResearchSourceRole::parse(&r.get::<_, String>(18)?);
                    row_to_source(r, role, now)
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            let mut rev_stmt = conn.prepare(
                "SELECT id, topic_id, revision_num, trigger, delta_summary,
                        added_urls_json, changed_urls_json, superseded_claims_json, created_at
                 FROM research_revisions
                 WHERE topic_id = ?1
                 ORDER BY revision_num DESC
                 LIMIT ?2",
            )?;
            let revisions = rev_stmt
                .query_map(params![topic.id, RESEARCH_VAULT_MAX_REVISIONS_RETURNED as i64], row_to_revision)?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            Ok(Some(ResearchTopicDetail {
                topic,
                sources,
                revisions,
                dossier_path: None,
            }))
        })
    }

    /// Lists Research Vault topics with optional archival/pin/category/freshness filtering.
    pub fn list_research_topics(
        &self,
        include_archived: bool,
        pinned_only: bool,
        category: Option<&str>,
        freshness_filter: Option<ResearchFreshnessState>,
        limit: usize,
    ) -> Result<Vec<ResearchTopicRecord>> {
        let cap = match limit {
            0 => RESEARCH_VAULT_LIST_DEFAULT_LIMIT,
            n => n.clamp(1, RESEARCH_VAULT_LIST_MAX_LIMIT),
        };
        let cat_filter = category.map(str::trim).filter(|s| !s.is_empty());
        let now = Utc::now();

        let rows = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.id, t.slug, t.title, t.category, t.volatility, t.summary, t.claims_json, t.tags_json,
                        t.pinned, t.value_score, t.access_count, t.revision_count,
                        t.last_verified_at, t.created_at, t.updated_at, t.archived,
                        (SELECT COUNT(*) FROM research_topic_sources ts WHERE ts.topic_id = t.id)
                 FROM research_topics t
                 WHERE (?1 = 1 OR t.archived = 0)
                   AND (?2 = 0 OR t.pinned = 1)
                   AND (?3 IS NULL OR lower(t.category) = lower(?3))
                 ORDER BY t.pinned DESC, t.updated_at DESC
                 LIMIT ?4",
            )?;
            let mapped = stmt.query_map(
                params![
                    i64::from(include_archived),
                    i64::from(pinned_only),
                    cat_filter,
                    (cap * 2) as i64,
                ],
                |r| {
                    let sc: i64 = r.get(16)?;
                    row_to_topic(r, sc.max(0) as usize, now)
                },
            )?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()
        })?;

        let filtered = rows
            .into_iter()
            .filter(|t| freshness_filter.is_none_or(|f| t.freshness_state == f))
            .take(cap)
            .collect();
        Ok(filtered)
    }

    /// Lists canonical sources stored in the Research Vault.
    pub fn list_research_sources(
        &self,
        pinned_only: bool,
        include_archived: bool,
        limit: usize,
    ) -> Result<Vec<ResearchSourceRecord>> {
        let cap = match limit {
            0 => RESEARCH_VAULT_LIST_DEFAULT_LIMIT,
            n => n.clamp(1, RESEARCH_VAULT_LIST_MAX_LIMIT),
        };
        let now = Utc::now();
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT canonical_url, raw_url, domain, title, source_tier, value_score,
                        etag, last_modified, content_sha256, http_status,
                        fetch_count, fail_count, citation_count, pinned,
                        last_verified_at, first_seen_at, last_changed_at, archived
                 FROM research_sources
                 WHERE (?1 = 1 OR archived = 0)
                   AND (?2 = 0 OR pinned = 1)
                 ORDER BY pinned DESC, value_score DESC, last_verified_at DESC
                 LIMIT ?3",
            )?;
            let mapped = stmt.query_map(
                params![i64::from(include_archived), i64::from(pinned_only), cap as i64],
                |r| row_to_source(r, None, now),
            )?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Returns stored chunks for a canonical source URL (used for SimHash delta diff on refresh).
    pub fn get_research_source_chunks(&self, canonical_url: &str) -> Result<Vec<WebResearchChunkInput>> {
        let (canon, _, _) = canonicalize_research_url(canonical_url);
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT heading_path, chunk_index, content
                 FROM research_chunks
                 WHERE canonical_url = ?1
                 ORDER BY chunk_index ASC",
            )?;
            let rows = stmt.query_map(params![canon], |r| {
                Ok(WebResearchChunkInput {
                    heading_path: r.get(0)?,
                    chunk_index: r.get::<_, i64>(1)?.max(0) as usize,
                    content: r.get(2)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Records the outcome of a conditional HTTP refresh (`304 Not Modified`, unchanged SHA-256,
    /// updated content chunks, or fetch failure) and recalculates source value score.
    #[allow(clippy::too_many_arguments)]
    pub fn record_research_source_refresh(
        &self,
        canonical_url: &str,
        title: Option<&str>,
        etag: Option<&str>,
        last_modified: Option<&str>,
        content_sha256: Option<&str>,
        http_status: Option<u16>,
        new_chunks: Option<&[WebResearchChunkInput]>,
        failed: bool,
        secrets: &[String],
    ) -> Result<()> {
        let (canon, _, _) = canonicalize_research_url(canonical_url);
        let now_str = Utc::now().to_rfc3339();

        self.with_conn(|conn| {
            let Some((domain, tier_str, fetch_c, fail_c, cite_c, pinned_i, cur_title)) = conn
                .query_row(
                    "SELECT domain, source_tier, fetch_count, fail_count, citation_count, pinned, title
                     FROM research_sources WHERE canonical_url = ?1",
                    params![canon],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)?,
                            r.get::<_, i64>(5)?,
                            r.get::<_, String>(6)?,
                        ))
                    },
                )
                .optional()?
            else {
                return Ok(());
            };

            let tier = ResearchSourceTier::parse(&tier_str).unwrap_or_default();
            let domain_rep = domain_bayesian_reputation_tx(conn, &domain);
            let (next_fetch, next_fail) = match failed {
                true => (fetch_c, fail_c.saturating_add(1)),
                false => (fetch_c.saturating_add(1), 0),
            };
            let next_title = title
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| trim_chars(&sanitize_memory_text_with_secrets(s, secrets), RESEARCH_VAULT_MAX_TITLE_CHARS))
                .unwrap_or(cur_title);
            let next_density = new_chunks
                .map(compute_structural_content_density)
                .unwrap_or(RESEARCH_VAULT_DEFAULT_TEXT_DENSITY);
            let next_value = compute_research_source_value(
                tier,
                domain_rep,
                1,
                next_density,
                cite_c,
                next_fail,
                next_fetch,
                pinned_i != 0,
            );
            let changed_at_opt = match new_chunks.is_some() {
                true => Some(now_str.clone()),
                false => None,
            };

            match failed {
                true => {
                    conn.execute(
                        "UPDATE research_sources
                         SET fail_count = ?1, http_status = COALESCE(?2, http_status), value_score = ?3
                         WHERE canonical_url = ?4",
                        params![next_fail, http_status.map(i64::from), next_value, canon],
                    )?;
                }
                false => {
                    conn.execute(
                        "UPDATE research_sources
                         SET title = ?1,
                             etag = COALESCE(?2, etag),
                             last_modified = COALESCE(?3, last_modified),
                             content_sha256 = COALESCE(?4, content_sha256),
                             http_status = COALESCE(?5, http_status),
                             fetch_count = ?6,
                             fail_count = 0,
                             value_score = ?7,
                             last_verified_at = ?8,
                             last_changed_at = COALESCE(?9, last_changed_at)
                         WHERE canonical_url = ?10",
                        params![
                            next_title,
                            etag,
                            last_modified,
                            content_sha256,
                            http_status.map(i64::from),
                            next_fetch,
                            next_value,
                            now_str,
                            changed_at_opt,
                            canon,
                        ],
                    )?;
                    if let Some(chunks) = new_chunks
                        && !chunks.is_empty()
                    {
                        replace_source_chunks_tx(conn, &canon, &next_title, chunks, secrets, &now_str)?;
                    }
                }
            }
            Ok(())
        })
    }

    /// Bumps a topic's `last_verified_at` and appends a `delta_refresh` revision entry after refresh.
    pub fn record_topic_refresh_revision(
        &self,
        topic_id: &str,
        delta_summary: &str,
        changed_urls: &[String],
        trigger: &str,
    ) -> Result<()> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let next_rev: i64 = conn
                .query_row(
                    "SELECT revision_count + 1 FROM research_topics WHERE id = ?1",
                    params![topic_id],
                    |r| r.get(0),
                )
                .unwrap_or(1);
            conn.execute(
                "UPDATE research_topics
                 SET last_verified_at = ?1, updated_at = ?1, revision_count = ?2
                 WHERE id = ?3",
                params![now_str, next_rev, topic_id],
            )?;
            conn.execute(
                "INSERT INTO research_revisions (
                    id, topic_id, revision_num, trigger, delta_summary,
                    added_urls_json, changed_urls_json, superseded_claims_json, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, '[]', ?6, '[]', ?7)",
                params![
                    new_id(),
                    topic_id,
                    next_rev,
                    trigger,
                    delta_summary,
                    serde_json::to_string(changed_urls).unwrap_or_else(|_| "[]".into()),
                    now_str,
                ],
            )?;
            Ok(())
        })
    }

    /// Hybrid FTS5 BM25 + TurboQuant Vector RRF Recall across curated topics & staged sources.
    pub fn recall_research_vault(
        &self,
        query: &str,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ResearchVaultHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let cap = match limit {
            0 => RESEARCH_VAULT_RECALL_DEFAULT_LIMIT,
            n => n.clamp(1, RESEARCH_VAULT_RECALL_MAX_LIMIT),
        };
        let cat_filter = category.map(str::trim).filter(|s| !s.is_empty());
        let now = Utc::now();

        let q_terms = extract_meaningful_vault_terms(trimmed);
        let min_lex_needed = min_lexical_terms_needed(q_terms.len());

        let (fts_ranks, vec_ranks, vec_cosines, snippets_by_key) = self.with_conn(|conn| {
            // 1. FTS5 3-tier BM25 retrieval
            let plan = build_fts5_query_plan(trimmed);
            let mut fts_ranks: HashMap<String, usize> = HashMap::new();
            let mut snippets: HashMap<String, (Option<String>, Option<String>, String)> = HashMap::new();

            for tier_q in [
                plan.exact_and.as_deref(),
                plan.split_and.as_deref(),
                plan.relaxed_or.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                if !fts_ranks.is_empty() {
                    break;
                }
                let mut stmt = conn.prepare(
                    "SELECT doc_key, topic_id, source_url, content
                     FROM research_fts
                     WHERE research_fts MATCH ?1
                     ORDER BY bm25(research_fts) ASC
                     LIMIT ?2",
                )?;
                if let Ok(rows) = stmt.query_map(params![tier_q, (cap * 6) as i64], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                }) {
                    for (idx, row) in rows.flatten().enumerate() {
                        fts_ranks.entry(row.0.clone()).or_insert(idx + 1);
                        snippets.entry(row.0).or_insert((
                            (!row.1.is_empty()).then_some(row.1),
                            (!row.2.is_empty()).then_some(row.2),
                            row.3,
                        ));
                    }
                }
            }

            // 2. Pure-Rust TurboQuant semantic vector retrieval
            let codec = TurboQuantCodec::default_memory_codec();
            let prepared = codec.prepare_text_query(trimmed);
            let mut vec_scored: Vec<(String, Option<String>, Option<String>, f32)> = Vec::new();
            let mut vstmt = conn.prepare(
                "SELECT doc_key, topic_id, source_url, vec_blob
                 FROM research_vectors
                 ORDER BY updated_at DESC
                 LIMIT ?1",
            )?;
            let vrows = vstmt.query_map(params![RESEARCH_VAULT_TURBOQUANT_SCAN_LIMIT as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Vec<u8>>(3)?,
                ))
            })?;
            for row in vrows.flatten() {
                if let Some(tq) = TurboQuantVector::from_bytes(&row.3) {
                    let cos = prepared.cosine(&tq);
                    if cos >= TURBOQUANT_MIN_COSINE {
                        vec_scored.push((row.0, row.1, row.2, cos));
                    }
                }
            }
            vec_scored.sort_by(|a, b| b.3.total_cmp(&a.3));
            let mut vec_ranks: HashMap<String, usize> = HashMap::new();
            let mut vec_cosines: HashMap<String, f32> = HashMap::new();
            for (idx, (dkey, tid, surl, cos)) in vec_scored.into_iter().take(cap * 6).enumerate() {
                vec_ranks.insert(dkey.clone(), idx + 1);
                vec_cosines.insert(dkey.clone(), cos);
                snippets.entry(dkey).or_insert((tid, surl, String::new()));
            }

            Ok((fts_ranks, vec_ranks, vec_cosines, snippets))
        })?;

        // 3. Fuse FTS5 + TurboQuant via Reciprocal Rank Fusion (RRF) & aggregate by topic / source
        let mut all_keys: BTreeSet<String> = BTreeSet::new();
        all_keys.extend(fts_ranks.keys().cloned());
        all_keys.extend(vec_ranks.keys().cloned());

        if all_keys.is_empty() {
            return Ok(Vec::new());
        }

        let mut topic_rrf: HashMap<String, TopicRrfAccum> = HashMap::new();
        let mut standalone_sources: HashMap<String, (f64, String)> = HashMap::new();

        self.with_conn(|conn| {
            for key in all_keys {
                let rrf_fts = fts_ranks
                    .get(&key)
                    .map(|&r| RESEARCH_VAULT_RRF_WEIGHT_FTS / (RESEARCH_VAULT_RRF_K + r as f64))
                    .unwrap_or(0.0);
                let rrf_vec = vec_ranks
                    .get(&key)
                    .map(|&r| RESEARCH_VAULT_RRF_WEIGHT_VEC / (RESEARCH_VAULT_RRF_K + r as f64))
                    .unwrap_or(0.0);
                let rrf = rrf_fts + rrf_vec;
                let cos = vec_cosines.get(&key).copied().unwrap_or(0.0);
                let (tid_opt, surl_opt, excerpt) = snippets_by_key
                    .get(&key)
                    .cloned()
                    .unwrap_or((None, None, String::new()));

                match (tid_opt, surl_opt) {
                    (Some(tid), url_opt) => {
                        accumulate_topic_rrf(&mut topic_rrf, tid, rrf, cos, &excerpt, url_opt);
                    }
                    (None, Some(url)) => {
                        // Map staged source chunks to any parent topics linked in `research_topic_sources`.
                        let mut p_stmt = conn.prepare(
                            "SELECT topic_id FROM research_topic_sources WHERE canonical_url = ?1",
                        )?;
                        let parent_topics: Vec<String> = p_stmt
                            .query_map(params![url], |r| r.get(0))?
                            .flatten()
                            .collect();
                        match parent_topics.is_empty() {
                            true => {
                                let se = standalone_sources
                                    .entry(url)
                                    .or_insert((0.0, String::new()));
                                se.0 += rrf;
                                if se.1.is_empty() && !excerpt.is_empty() {
                                    se.1 = compact_preview(&excerpt, RESEARCH_VAULT_EXCERPT_PREVIEW_CHARS);
                                }
                            }
                            false => {
                                for pid in parent_topics {
                                    accumulate_topic_rrf(
                                        &mut topic_rrf,
                                        pid,
                                        rrf,
                                        cos,
                                        &excerpt,
                                        Some(url.clone()),
                                    );
                                }
                            }
                        }
                    }
                    (None, None) => {}
                }
            }
            Ok(())
        })?;

        let max_rrf = topic_rrf
            .values()
            .map(|a| a.rrf)
            .chain(standalone_sources.values().map(|(v, _)| *v))
            .fold(0.0001_f64, f64::max);

        let mut hits: Vec<ResearchVaultHit> = Vec::new();

        self.with_conn(|conn| {
            for (tid, accum) in topic_rrf {
                let TopicRrfAccum {
                    rrf,
                    max_cos,
                    excerpt,
                    mut matched_urls,
                } = accum;
                let Some(topic) = conn
                    .query_row(
                        "SELECT t.id, t.slug, t.title, t.category, t.volatility, t.summary, t.claims_json, t.tags_json,
                                t.pinned, t.value_score, t.access_count, t.revision_count,
                                t.last_verified_at, t.created_at, t.updated_at, t.archived,
                                (SELECT COUNT(*) FROM research_topic_sources ts WHERE ts.topic_id = t.id)
                         FROM research_topics t
                         WHERE t.id = ?1 AND t.archived = 0",
                        params![tid],
                        |r| {
                            let sc: i64 = r.get(16)?;
                            row_to_topic(r, sc.max(0) as usize, now)
                        },
                    )
                    .optional()?
                else {
                    continue;
                };
                if let Some(cat) = cat_filter
                    && !topic.category.eq_ignore_ascii_case(cat)
                {
                    continue;
                }

                // Relevance gate: require genuine meaningful-term lexical overlap OR strong semantic
                // cosine similarity so relaxed FTS5 OR / low-cosine noise never cross-contaminates topics.
                let claims_text: String = topic
                    .claims
                    .iter()
                    .filter(|c| c.status == ResearchClaimStatus::Active)
                    .take(6)
                    .map(|c| c.statement.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let corpus = format!(
                    "{} {} {} {} {} {}",
                    topic.slug,
                    topic.title,
                    topic.tags.join(" "),
                    topic.summary,
                    claims_text,
                    excerpt
                );
                let (lex_matched, lex_total, lex_ratio) =
                    compute_vault_lexical_overlap(&q_terms, &corpus);
                let lex_ok = lex_total > 0 && lex_matched >= min_lex_needed;
                let vec_ok = max_cos >= RESEARCH_VAULT_RECALL_MIN_COSINE;
                if !lex_ok && !vec_ok {
                    continue;
                }

                let mut ustmt = conn.prepare(
                    "SELECT s.canonical_url FROM research_topic_sources ts
                     JOIN research_sources s ON s.canonical_url = ts.canonical_url
                     WHERE ts.topic_id = ?1 AND s.archived = 0
                     ORDER BY s.pinned DESC, s.value_score DESC LIMIT ?2",
                )?;
                for u in ustmt
                    .query_map(params![topic.id, RESEARCH_VAULT_MAX_MATCHED_URLS as i64], |r| {
                        r.get::<_, String>(0)
                    })?
                    .flatten()
                {
                    matched_urls.insert(u);
                }

                let rrf_norm = (rrf / max_rrf).clamp(0.0, 1.0);
                let abs_rel = lex_ratio.max(match vec_ok {
                    true => f64::from(max_cos),
                    false => 0.0,
                });
                let calibrated_rrf = rrf_norm * (0.30 + 0.70 * abs_rel);
                let score = compute_research_recall_score(
                    calibrated_rrf,
                    topic.value_score,
                    topic.freshness_score,
                );
                if score < RESEARCH_VAULT_RECALL_MIN_SCORE {
                    continue;
                }
                let final_excerpt = match excerpt.is_empty() {
                    true => compact_preview(&topic.summary, RESEARCH_VAULT_EXCERPT_PREVIEW_CHARS),
                    false => excerpt,
                };
                hits.push(ResearchVaultHit {
                    topic_id: topic.id,
                    slug: topic.slug,
                    title: topic.title,
                    category: topic.category,
                    volatility: topic.volatility,
                    freshness_score: topic.freshness_score,
                    freshness_state: topic.freshness_state,
                    last_verified_at: topic.last_verified_at,
                    summary: topic.summary,
                    matched_excerpt: final_excerpt,
                    matched_urls: matched_urls.into_iter().collect(),
                    score,
                    rrf_score: calibrated_rrf,
                    value_score: topic.value_score,
                    pinned: topic.pinned,
                    claims_count: topic
                        .claims
                        .iter()
                        .filter(|c| c.status == ResearchClaimStatus::Active)
                        .count(),
                    sources_count: topic.source_count,
                });
            }

            // Include top standalone staged sources ONLY when they pass strict lexical relevance
            // and the higher standalone score floor (prevents raw cached pages from polluting misses).
            for (url, (rrf, excerpt)) in standalone_sources {
                let Some(src) = conn
                    .query_row(
                        "SELECT canonical_url, raw_url, domain, title, source_tier, value_score,
                                etag, last_modified, content_sha256, http_status,
                                fetch_count, fail_count, citation_count, pinned,
                                last_verified_at, first_seen_at, last_changed_at, archived
                         FROM research_sources
                         WHERE canonical_url = ?1 AND archived = 0",
                        params![url],
                        |r| row_to_source(r, None, now),
                    )
                    .optional()?
                else {
                    continue;
                };
                let src_corpus = format!("{} {} {}", src.title, src.domain, excerpt);
                let (lex_matched, lex_total, lex_ratio) =
                    compute_vault_lexical_overlap(&q_terms, &src_corpus);
                if lex_total == 0 || lex_matched < min_lex_needed {
                    continue;
                }
                let rrf_norm = (rrf / max_rrf).clamp(0.0, 1.0);
                let calibrated_rrf = rrf_norm * (0.25 + 0.75 * lex_ratio);
                let score = compute_research_recall_score(
                    calibrated_rrf,
                    src.value_score,
                    src.freshness_score,
                ) * RESEARCH_VAULT_STANDALONE_SOURCE_FACTOR;
                if score < RESEARCH_VAULT_STANDALONE_MIN_SCORE {
                    continue;
                }
                let preview = match excerpt.is_empty() {
                    true => format!("Staged {} source from {}", src.source_tier.as_str(), src.domain),
                    false => excerpt,
                };
                hits.push(ResearchVaultHit {
                    topic_id: String::new(),
                    slug: format!("source:{}", src.domain),
                    title: src.title,
                    category: src.source_tier.as_str().to_string(),
                    volatility: src.source_tier.default_volatility(),
                    freshness_score: src.freshness_score,
                    freshness_state: src.freshness_state,
                    last_verified_at: src.last_verified_at,
                    summary: preview.clone(),
                    matched_excerpt: preview,
                    matched_urls: vec![src.canonical_url],
                    score,
                    rrf_score: calibrated_rrf,
                    value_score: src.value_score,
                    pinned: src.pinned,
                    claims_count: 0,
                    sources_count: 1,
                });
            }

            // Reinforce cited/recalled hits (implicit quality reinforcement).
            hits.sort_by(|a, b| b.score.total_cmp(&a.score));
            hits.truncate(cap);
            for h in &hits {
                if !h.topic_id.is_empty() {
                    let _ = conn.execute(
                        "UPDATE research_topics SET access_count = access_count + 1 WHERE id = ?1",
                        params![h.topic_id],
                    );
                }
                for u in h.matched_urls.iter().take(3) {
                    let _ = conn.execute(
                        "UPDATE research_sources SET citation_count = citation_count + 1 WHERE canonical_url = ?1",
                        params![u],
                    );
                }
            }
            Ok(())
        })?;

        Ok(hits)
    }

    pub fn pin_research_topic(&self, slug: &str, pinned: bool) -> Result<bool> {
        let clean = sanitize_research_slug(slug);
        self.with_conn(|conn| {
            let n = conn.execute(
                "UPDATE research_topics SET pinned = ?1, updated_at = ?2 WHERE slug = ?3 OR id = ?4",
                params![i64::from(pinned), Utc::now().to_rfc3339(), clean, slug.trim()],
            )?;
            Ok(n > 0)
        })
    }

    pub fn pin_research_source(&self, url: &str, pinned: bool) -> Result<bool> {
        let (canon, _, _) = canonicalize_research_url(url);
        self.with_conn(|conn| {
            let n = conn.execute(
                "UPDATE research_sources SET pinned = ?1 WHERE canonical_url = ?2",
                params![i64::from(pinned), canon],
            )?;
            Ok(n > 0)
        })
    }

    pub fn archive_research_topic(&self, slug: &str, archived: bool) -> Result<bool> {
        let clean = sanitize_research_slug(slug);
        self.with_conn(|conn| {
            let n = conn.execute(
                "UPDATE research_topics SET archived = ?1, updated_at = ?2 WHERE slug = ?3 OR id = ?4",
                params![i64::from(archived), Utc::now().to_rfc3339(), clean, slug.trim()],
            )?;
            Ok(n > 0)
        })
    }

    fn delete_research_topic_rows(&self, slug_or_id: &str) -> Result<Option<String>> {
        let clean = sanitize_research_slug(slug_or_id);
        self.with_conn(|conn| {
            let found: Option<(String, String)> = conn
                .query_row(
                    "SELECT id, slug FROM research_topics WHERE slug = ?1 OR id = ?2 LIMIT 1",
                    params![clean, slug_or_id.trim()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((id, slug)) = found else {
                return Ok(None);
            };
            let dkey = topic_doc_key(&id);
            conn.execute("DELETE FROM research_fts WHERE doc_key = ?1", params![dkey])?;
            conn.execute("DELETE FROM research_vectors WHERE doc_key = ?1", params![dkey])?;
            conn.execute("DELETE FROM research_topics WHERE id = ?1", params![id])?;
            Ok(Some(slug))
        })
    }

    pub fn delete_research_topic(&self, slug_or_id: &str) -> Result<Option<String>> {
        let deleted_slug = self.delete_research_topic_rows(slug_or_id)?;
        if let Some(ref slug) = deleted_slug {
            let uri = format!("{CONTEXT_URI_SCHEME}research/{slug}");
            let _ = self.purge_context_uri(&uri);
        }
        Ok(deleted_slug)
    }

    pub fn delete_research_source(&self, url: &str) -> Result<bool> {
        let (canon, _, _) = canonicalize_research_url(url);
        self.with_conn(|conn| {
            conn.execute("DELETE FROM research_fts WHERE source_url = ?1", params![canon])?;
            conn.execute("DELETE FROM research_vectors WHERE source_url = ?1", params![canon])?;
            let n = conn.execute(
                "DELETE FROM research_sources WHERE canonical_url = ?1",
                params![canon],
            )?;
            Ok(n > 0)
        })
    }

    /// Merges `source_slug` cleanly into `target_slug` (combining claims, tags, and sources)
    /// and archives/removes `source_slug`.
    pub fn merge_research_topics(
        &self,
        source_slug: &str,
        target_slug: &str,
        secrets: &[String],
    ) -> Result<ResearchTopicDetail> {
        let src = self
            .get_research_topic(source_slug, false)?
            .ok_or_else(|| ZenkoError::Storage(format!("source topic `{source_slug}` not found")))?;
        let dst = self
            .get_research_topic(target_slug, false)?
            .ok_or_else(|| ZenkoError::Storage(format!("target topic `{target_slug}` not found")))?;
        if src.topic.id == dst.topic.id {
            return Ok(dst);
        }

        let merged_summary = match dst.topic.summary.contains(src.topic.summary.trim()) {
            true => dst.topic.summary.clone(),
            false => format!("{}\n\n{}", dst.topic.summary.trim(), src.topic.summary.trim()),
        };
        let mut combined_sources: Vec<ResearchSourceInput> = Vec::new();
        for s in src.sources.into_iter().chain(dst.sources.into_iter()) {
            combined_sources.push(ResearchSourceInput {
                url: s.canonical_url,
                title: Some(s.title),
                source_tier: Some(s.source_tier),
                role: s.role.unwrap_or_default(),
                pinned: s.pinned,
                etag: s.etag,
                last_modified: s.last_modified,
                content_sha256: s.content_sha256,
                http_status: s.http_status,
                engine_consensus: None,
                text_density: None,
                chunks: Vec::new(),
            });
        }
        let mut tags = dst.topic.tags.clone();
        tags.extend(src.topic.tags.clone());

        let updated = self.upsert_research_topic(
            &ResearchTopicUpsertInput {
                slug: Some(dst.topic.slug.clone()),
                title: dst.topic.title.clone(),
                category: Some(dst.topic.category.clone()),
                volatility: Some(dst.topic.volatility),
                summary: merged_summary,
                claims: src.topic.claims,
                tags,
                sources: combined_sources,
                pinned: Some(dst.topic.pinned || src.topic.pinned),
                trigger: Some("merge".into()),
                delta_summary: Some(format!("Merged topic `{}` into `{}`", src.topic.slug, dst.topic.slug)),
                supersede_claim_ids: Vec::new(),
            },
            secrets,
        )?;
        let _ = self.delete_research_topic_rows(&src.topic.slug);
        let src_uri = format!(
            "{}research/{}",
            zenko_core::CONTEXT_URI_SCHEME,
            src.topic.slug
        );
        let dst_uri = format!(
            "{}research/{}",
            zenko_core::CONTEXT_URI_SCHEME,
            updated.topic.slug
        );
        let _ = self.ensure_stable_id_for_uri(&dst_uri);
        let _ = self.upsert_context_relation(
            &dst_uri,
            &src_uri,
            zenko_core::ContextRelationKind::Supersedes,
            "Merged Research Vault dossier into canonical topic",
            None,
        );
        let _ = self.repoint_context_aliases(
            &src_uri,
            &dst_uri,
            "Merged Research Vault dossier",
        );
        Ok(updated)
    }

    /// Prunes dead unpinned sources (`fail_count >= threshold`) and optionally archives stale unpinned topics.
    pub fn prune_stale_research(&self, max_age_days: Option<i64>) -> Result<(u64, u64)> {
        let now = Utc::now();
        self.with_conn(|conn| {
            let dead_urls: Vec<String> = {
                let mut stmt = conn.prepare(
                    "SELECT canonical_url FROM research_sources
                     WHERE pinned = 0 AND fail_count >= ?1",
                )?;
                stmt.query_map(params![RESEARCH_VAULT_DEAD_FAIL_THRESHOLD], |r| r.get(0))?
                    .flatten()
                    .collect()
            };
            let mut pruned_sources = 0u64;
            for u in dead_urls {
                conn.execute("DELETE FROM research_fts WHERE source_url = ?1", params![u])?;
                conn.execute("DELETE FROM research_vectors WHERE source_url = ?1", params![u])?;
                let n = conn.execute(
                    "DELETE FROM research_sources WHERE canonical_url = ?1",
                    params![u],
                )?;
                pruned_sources += n as u64;
            }

            let mut archived_topics = 0u64;
            if let Some(days) = max_age_days
                && days > 0
            {
                let cutoff = (now - Duration::days(days)).to_rfc3339();
                let n = conn.execute(
                    "UPDATE research_topics
                     SET archived = 1, updated_at = ?1
                     WHERE pinned = 0 AND archived = 0 AND last_verified_at < ?2",
                    params![now.to_rfc3339(), cutoff],
                )?;
                archived_topics = n as u64;
            }
            Ok((pruned_sources, archived_topics))
        })
    }

    /// Lists pinned active topics whose continuous freshness has decayed to `Aging` or `Stale`
    /// (used by idle Dream cycles for autonomous self-improvement refreshes).
    pub fn list_pinned_aging_research_topics(&self, limit: usize) -> Result<Vec<ResearchTopicDetail>> {
        let candidates = self.list_research_topics(false, true, None, None, limit.saturating_mul(3).max(6))?;
        let mut out = Vec::new();
        for t in candidates {
            if matches!(
                t.freshness_state,
                ResearchFreshnessState::Aging | ResearchFreshnessState::Stale
            ) && let Some(detail) = self.get_research_topic(&t.slug, false)?
            {
                out.push(detail);
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
    }

    pub fn research_vault_stats(&self) -> Result<ResearchVaultStats> {
        let now = Utc::now();
        let active_topics = self.list_research_topics(false, false, None, None, RESEARCH_VAULT_LIST_MAX_LIMIT)?;
        let (mut fresh, mut aging, mut stale, mut pinned_t) = (0u64, 0u64, 0u64, 0u64);
        for t in &active_topics {
            if t.pinned {
                pinned_t += 1;
            }
            match t.freshness_state {
                ResearchFreshnessState::Fresh => fresh += 1,
                ResearchFreshnessState::Aging => aging += 1,
                ResearchFreshnessState::Stale => stale += 1,
            }
        }
        let _ = now;
        self.with_conn(|conn| {
            let topics_active: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_topics WHERE archived = 0",
                [],
                |r| r.get(0),
            )?;
            let topics_archived: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_topics WHERE archived = 1",
                [],
                |r| r.get(0),
            )?;
            let sources_active: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_sources WHERE archived = 0",
                [],
                |r| r.get(0),
            )?;
            let sources_pinned: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_sources WHERE archived = 0 AND pinned = 1",
                [],
                |r| r.get(0),
            )?;
            let sources_dead: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_sources WHERE fail_count >= ?1",
                params![RESEARCH_VAULT_DEAD_FAIL_THRESHOLD],
                |r| r.get(0),
            )?;
            let chunks_total: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_chunks",
                [],
                |r| r.get(0),
            )?;
            let vectors_total: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_vectors",
                [],
                |r| r.get(0),
            )?;
            let revisions_total: i64 = conn.query_row(
                "SELECT COUNT(*) FROM research_revisions",
                [],
                |r| r.get(0),
            )?;
            Ok(ResearchVaultStats {
                topics_active: topics_active.max(0) as u64,
                topics_archived: topics_archived.max(0) as u64,
                topics_pinned: pinned_t,
                topics_fresh: fresh,
                topics_aging: aging,
                topics_stale: stale,
                sources_active: sources_active.max(0) as u64,
                sources_pinned: sources_pinned.max(0) as u64,
                sources_dead: sources_dead.max(0) as u64,
                chunks_total: chunks_total.max(0) as u64,
                vectors_total: vectors_total.max(0) as u64,
                revisions_total: revisions_total.max(0) as u64,
            })
        })
    }

    /// Lists active `(topic_slug, canonical_url, domain)` links in a single indexed join so the
    /// Knowledge Graph can synthesize shared-source & shared-domain edges without N+1 queries.
    pub fn list_research_topic_source_links(
        &self,
        limit: usize,
    ) -> Result<Vec<(String, String, String)>> {
        let cap = limit.clamp(1, 1000) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.slug, s.canonical_url, s.domain
                 FROM research_topic_sources ts
                 JOIN research_topics t ON t.id = ts.topic_id
                 JOIN research_sources s ON s.canonical_url = ts.canonical_url
                 WHERE t.archived = 0 AND s.archived = 0
                 ORDER BY ts.linked_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt
                .query_map(params![cap], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    pub fn export_research_vault_bundle(&self, limit: usize) -> Result<ResearchVaultBundle> {
        let topics = self.list_research_topics(false, false, None, None, limit)?;
        let mut details = Vec::with_capacity(topics.len());
        for t in topics {
            if let Some(d) = self.get_research_topic(&t.slug, false)? {
                details.push(d);
            }
        }
        Ok(ResearchVaultBundle {
            schema_version: 1,
            exported_at: Utc::now(),
            topics: details,
        })
    }

    pub fn import_research_vault_bundle(
        &self,
        bundle: &ResearchVaultBundle,
        secrets: &[String],
    ) -> Result<(usize, usize)> {
        let mut imported_topics = 0usize;
        let mut imported_sources = 0usize;
        for d in bundle.topics.iter().take(RESEARCH_VAULT_LIST_MAX_LIMIT) {
            let sources: Vec<ResearchSourceInput> = d
                .sources
                .iter()
                .map(|s| ResearchSourceInput {
                    url: s.canonical_url.clone(),
                    title: Some(s.title.clone()),
                    source_tier: Some(s.source_tier),
                    role: s.role.unwrap_or_default(),
                    pinned: s.pinned,
                    etag: s.etag.clone(),
                    last_modified: s.last_modified.clone(),
                    content_sha256: s.content_sha256.clone(),
                    http_status: s.http_status,
                    engine_consensus: None,
                    text_density: None,
                    chunks: Vec::new(),
                })
                .collect();
            imported_sources += sources.len();
            let _ = self.upsert_research_topic(
                &ResearchTopicUpsertInput {
                    slug: Some(d.topic.slug.clone()),
                    title: d.topic.title.clone(),
                    category: Some(d.topic.category.clone()),
                    volatility: Some(d.topic.volatility),
                    summary: d.topic.summary.clone(),
                    claims: d.topic.claims.clone(),
                    tags: d.topic.tags.clone(),
                    sources,
                    pinned: Some(d.topic.pinned),
                    trigger: Some("import".into()),
                    delta_summary: Some("Imported from portable Research Vault bundle".into()),
                    supersede_claim_ids: Vec::new(),
                },
                secrets,
            )?;
            imported_topics += 1;
        }
        Ok((imported_topics, imported_sources))
    }
}

fn replace_source_chunks_tx(
    conn: &Connection,
    canonical_url: &str,
    title: &str,
    chunks: &[WebResearchChunkInput],
    secrets: &[String],
    now_str: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM research_chunks WHERE canonical_url = ?1",
        params![canonical_url],
    )?;
    conn.execute(
        "DELETE FROM research_fts WHERE source_url = ?1",
        params![canonical_url],
    )?;
    conn.execute(
        "DELETE FROM research_vectors WHERE source_url = ?1",
        params![canonical_url],
    )?;

    let mut used_indices = std::collections::HashSet::new();
    let mut next_fallback = 0usize;
    for chunk in chunks.iter().take(RESEARCH_VAULT_MAX_CHUNKS_PER_SOURCE) {
        let clean_content = sanitize_memory_text_with_secrets(chunk.content.trim(), secrets);
        if clean_content.is_empty() {
            continue;
        }
        let clean_heading = sanitize_memory_text_with_secrets(chunk.heading_path.trim(), secrets);
        let simhash = compute_simhash64(&clean_content);
        let cidx = match used_indices.insert(chunk.chunk_index) {
            true => chunk.chunk_index,
            false => {
                while !used_indices.insert(next_fallback) {
                    next_fallback += 1;
                }
                next_fallback
            }
        };
        let dkey = chunk_doc_key(canonical_url, cidx);

        conn.execute(
            "INSERT INTO research_chunks (canonical_url, heading_path, chunk_index, content, content_simhash, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![canonical_url, clean_heading, cidx as i64, clean_content, simhash as i64, now_str],
        )?;
        conn.execute(
            "INSERT INTO research_fts (doc_key, topic_id, source_url, title, heading_path, content)
             VALUES (?1, '', ?2, ?3, ?4, ?5)",
            params![dkey, canonical_url, title, clean_heading, clean_content],
        )?;
        let vec_text = format!("{title} {clean_heading} {clean_content}");
        index_research_vector(conn, &dkey, None, Some(canonical_url), &vec_text, now_str)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research_dossier::{
        build_research_vault_index_from_hub, rebuild_research_index, sync_topic_dossier,
    };

    #[test]
    fn research_vault_crud_hybrid_recall_merge_prune_and_dossier_mirror() {
        let base = std::env::temp_dir().join(format!("zenko_rv_test_{}", new_id()));
        let db = SqliteStore::open(base.join("zenko.db")).expect("open db");
        let hub = base.join("hub");

        let created = db
            .upsert_research_topic(
                &ResearchTopicUpsertInput {
                    slug: Some("hermes-agent".into()),
                    title: "Hermes Agent".into(),
                    category: Some("ai".into()),
                    volatility: Some(ResearchVolatility::FastMoving),
                    summary: "Autonomous open-source agent framework by Nous Research with persistent skills and tool use.".into(),
                    claims: vec![ResearchClaim {
                        id: "c1".into(),
                        statement: "Hermes Agent supports autonomous tool execution and memory persistence.".into(),
                        source_urls: vec!["https://www.github.com/NousResearch/hermes-agent?utm_source=x#readme".into()],
                        confidence: 0.92,
                        verified_at: Utc::now(),
                        status: ResearchClaimStatus::Active,
                        superseded_by: None,
                    }],
                    tags: vec!["agents".into(), "nous".into()],
                    sources: vec![ResearchSourceInput {
                        url: "https://www.github.com/NousResearch/hermes-agent?utm_source=x#readme".into(),
                        title: Some("NousResearch/hermes-agent".into()),
                        source_tier: None,
                        role: ResearchSourceRole::Primary,
                        pinned: true,
                        etag: Some("\"v1\"".into()),
                        last_modified: None,
                        content_sha256: Some("abc123".into()),
                        http_status: Some(200),
                        engine_consensus: Some(2),
                        text_density: Some(0.85),
                        chunks: vec![WebResearchChunkInput {
                            heading_path: "Overview".into(),
                            chunk_index: 0,
                            content: "Hermes Agent provides modular memory, tool routing, and multi-channel execution.".into(),
                        }],
                    }],
                    pinned: Some(true),
                    trigger: Some("test".into()),
                    delta_summary: Some("Initial Hermes Agent dossier".into()),
                    supersede_claim_ids: Vec::new(),
                },
                &[],
            )
            .expect("upsert hermes-agent");

        assert_eq!(created.topic.slug, "hermes-agent");
        assert_eq!(created.sources.len(), 1);
        assert_eq!(
            created.sources[0].canonical_url,
            "https://github.com/NousResearch/hermes-agent"
        );
        assert_eq!(created.sources[0].source_tier, ResearchSourceTier::General);

        // Mirror dossier + Tier-2 index scan
        let path = sync_topic_dossier(&hub, &created, &[]).expect("sync dossier");
        assert!(path.ends_with("hermes-agent/DOSSIER.md"));
        let all = db.list_research_topics(false, false, None, None, 20).expect("list");
        rebuild_research_index(&hub, &all).expect("rebuild index");
        let (idx_count, idx_lines) = build_research_vault_index_from_hub(&hub);
        assert_eq!(idx_count, 1);
        assert!(idx_lines[0].contains("hermes-agent"));

        // Hybrid FTS5 + TurboQuant Recall
        let hits = db
            .recall_research_vault("Nous Research autonomous agent", None, 5)
            .expect("recall");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].slug, "hermes-agent");
        assert!(hits[0].matched_urls.iter().any(|u| u.contains("hermes-agent")));

        // Update superseding old claim & verify revision history + .history/ backup
        let updated = db
            .upsert_research_topic(
                &ResearchTopicUpsertInput {
                    slug: Some("hermes-agent".into()),
                    title: "Hermes Agent".into(),
                    category: None,
                    volatility: None,
                    summary: "Updated summary with v2 streaming tool orchestration.".into(),
                    claims: vec![ResearchClaim {
                        id: "c2".into(),
                        statement: "Hermes Agent v2 adds streaming tool orchestration.".into(),
                        source_urls: vec!["https://github.com/NousResearch/hermes-agent/releases".into()],
                        confidence: 0.95,
                        verified_at: Utc::now(),
                        status: ResearchClaimStatus::Active,
                        superseded_by: None,
                    }],
                    tags: vec!["v2".into()],
                    sources: Vec::new(),
                    pinned: None,
                    trigger: Some("delta_refresh".into()),
                    delta_summary: Some("Superseded c1 with v2 release facts".into()),
                    supersede_claim_ids: vec!["c1".into()],
                },
                &[],
            )
            .expect("update");
        assert_eq!(updated.topic.revision_count, 2);
        assert!(
            updated
                .topic
                .claims
                .iter()
                .any(|c| c.id == "c1" && c.status == ResearchClaimStatus::Superseded)
        );
        sync_topic_dossier(&hub, &updated, &[]).expect("sync v2 dossier");
        let hist_count = std::fs::read_dir(hub.join("research/hermes-agent/.history"))
            .expect("history dir")
            .count();
        assert_eq!(hist_count, 1);

        // Prune dead unpinned source while preserving pinned source
        let dead_src = db
            .upsert_research_source(
                &ResearchSourceInput {
                    url: "https://example.org/broken-page".into(),
                    title: Some("Broken".into()),
                    source_tier: None,
                    role: ResearchSourceRole::Reference,
                    pinned: false,
                    etag: None,
                    last_modified: None,
                    content_sha256: None,
                    http_status: Some(404),
                    engine_consensus: None,
                    text_density: None,
                    chunks: Vec::new(),
                },
                &[],
            )
            .expect("add broken");
        for _ in 0..3 {
            db.record_research_source_refresh(
                &dead_src.canonical_url,
                None,
                None,
                None,
                None,
                Some(404),
                None,
                true,
                &[],
            )
            .expect("fail refresh");
        }
        let (pruned, _) = db.prune_stale_research(None).expect("prune");
        assert_eq!(pruned, 1);

        let stats = db.research_vault_stats().expect("stats");
        assert_eq!(stats.topics_active, 1);
        assert_eq!(stats.sources_active, 1);

        // Bundle export & delete/import roundtrip
        let bundle = db.export_research_vault_bundle(10).expect("export");
        assert_eq!(bundle.topics.len(), 1);
        assert!(db.delete_research_topic("hermes-agent").expect("del").is_some());
        let (imp_t, _) = db.import_research_vault_bundle(&bundle, &[]).expect("import");
        assert_eq!(imp_t, 1);
        assert!(db.get_research_topic("hermes-agent", false).expect("reload").is_some());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn research_vault_recall_rejects_unrelated_topics_and_unlinked_noise() {
        let base = std::env::temp_dir().join(format!("zenko_rv_precision_{}", new_id()));
        let db = SqliteStore::open(base.join("zenko.db")).expect("open db");

        // Seed two unrelated topics (`hermes-agent` + `nvda-stock`) and an unlinked staged page
        // mirroring session `01M8V4Y3KTHY6E9XSYVYZTFTGP`.
        db.upsert_research_topic(
            &ResearchTopicUpsertInput {
                slug: Some("hermes-agent".into()),
                title: "Hermes Agent (Nous Research) — self-improving open-source AI agent".into(),
                category: Some("ai".into()),
                volatility: Some(ResearchVolatility::FastMoving),
                summary: "MIT-licensed Python open-source AI agent that creates skills and searches its own past workflows. Reverse engineer plugins supported.".into(),
                claims: Vec::new(),
                tags: vec!["agents".into(), "nous".into()],
                sources: Vec::new(),
                pinned: Some(false),
                trigger: Some("test".into()),
                delta_summary: None,
                supersede_claim_ids: Vec::new(),
            },
            &[],
        )
        .expect("seed hermes");

        db.upsert_research_topic(
            &ResearchTopicUpsertInput {
                slug: Some("nvda-stock".into()),
                title: "NVIDIA (NVDA) stock — valuation & market snapshot".into(),
                category: Some("finance".into()),
                volatility: Some(ResearchVolatility::Realtime),
                summary: "NVDA live snapshot USD 158.35 market cap 3.82T trailing P/E 17.".into(),
                claims: Vec::new(),
                tags: vec!["nvda".into(), "stocks".into()],
                sources: Vec::new(),
                pinned: Some(false),
                trigger: Some("test".into()),
                delta_summary: None,
                supersede_claim_ids: Vec::new(),
            },
            &[],
        )
        .expect("seed nvda");

        db.upsert_research_source(
            &ResearchSourceInput {
                url: "https://www.geeky-gadgets.com/hermes-agent-open-source/".into(),
                title: Some("Hermes Agent Open Source Overview".into()),
                source_tier: None,
                role: ResearchSourceRole::Reference,
                pinned: false,
                etag: None,
                last_modified: None,
                content_sha256: None,
                http_status: Some(200),
                engine_consensus: Some(1),
                text_density: Some(0.6),
                chunks: vec![WebResearchChunkInput {
                    heading_path: "Intro".into(),
                    chunk_index: 0,
                    content: "Open source AI assistant overview from Geeky Gadgets.".into(),
                }],
            },
            &[],
        )
        .expect("seed unlinked source");

        // Unrelated query sharing only boilerplate (`open source`) MUST return 0 hits!
        let miss = db
            .recall_research_vault("open source search engine", None, 5)
            .expect("recall miss");
        assert!(
            miss.is_empty(),
            "unrelated topics/sources must not leak into `open source search engine` recall, got: {:?}",
            miss.iter().map(|h| (&h.slug, h.score)).collect::<Vec<_>>()
        );

        // Genuine queries against seeded dossiers MUST still recall cleanly!
        let hermes_hits = db
            .recall_research_vault("Nous Research Hermes Agent", None, 5)
            .expect("recall hermes");
        assert_eq!(hermes_hits.len(), 1);
        assert_eq!(hermes_hits[0].slug, "hermes-agent");

        let nvda_hits = db
            .recall_research_vault("NVIDIA NVDA valuation", None, 5)
            .expect("recall nvda");
        assert_eq!(nvda_hits.len(), 1);
        assert_eq!(nvda_hits[0].slug, "nvda-stock");

        // Once the real dossier is saved, `"open source search engine"` recalls ONLY that dossier.
        db.upsert_research_topic(
            &ResearchTopicUpsertInput {
                slug: Some("oss-search-engines".into()),
                title: "Open-Source Search Engines — Verified Landscape".into(),
                category: Some("it".into()),
                volatility: Some(ResearchVolatility::Evolving),
                summary: "SearXNG, Meilisearch, Typesense, OpenSearch, and Vespa open-source search engines comparison.".into(),
                claims: Vec::new(),
                tags: vec!["search-engine".into(), "searxng".into(), "meilisearch".into()],
                sources: Vec::new(),
                pinned: Some(false),
                trigger: Some("test".into()),
                delta_summary: None,
                supersede_claim_ids: Vec::new(),
            },
            &[],
        )
        .expect("seed oss-search-engines");

        let hit = db
            .recall_research_vault("open source search engine", None, 5)
            .expect("recall oss");
        assert_eq!(hit.len(), 1, "expected only oss-search-engines, got: {hit:?}");
        assert_eq!(hit[0].slug, "oss-search-engines");

        let _ = std::fs::remove_dir_all(&base);
    }
}
