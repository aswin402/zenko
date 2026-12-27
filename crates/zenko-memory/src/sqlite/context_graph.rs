//! SQLite cross-store Context Relation Graph (`context_relations`) and deterministic
//! in-place Memory Consolidation (Union-Find over SimHash64 + shingle Jaccard clustering).
//! Pure Rust, zero regex, zero LLM cost, zero `.unwrap()`.

use super::{SqliteStore, parse_dt};
use crate::algorithms::{
    compute_simhash64, evaluate_consolidation_guard, hamming_distance, shingle_jaccard,
    stamp_consolidation_metadata,
};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use zenko_core::{
    CONTEXT_ALIAS_DEFAULT_LIMIT, CONTEXT_ALIAS_MAX_HOPS, CONTEXT_ID_PREFIX,
    CONTEXT_OUTCOME_DEFAULT_LIMIT, CONTEXT_OUTCOME_MAX_UTILITY, CONTEXT_OUTCOME_MIN_SAMPLES,
    CONTEXT_OUTCOME_MIN_UTILITY, CONTEXT_RELATION_EDGE_MAX_WEIGHT,
    CONTEXT_RELATION_EDGE_MIN_WEIGHT, CONTEXT_RELATION_EDGE_REINFORCE_STEP,
    CONTEXT_RELATION_MAX_PER_URI, CONTEXT_RELATIONS_MAX_LIST_LIMIT, CONTEXT_URI_SCHEME,
    CONTEXT_VALID_URI_SCHEMES, ContextAlias, ContextOutcomeRecord, ContextRelation,
    ContextRelationKind, GraphEdgeConfidence, KG_COACCESS_MAX_URIS_PER_TURN,
    KG_COACCESS_TOTAL_TURNS_KV_KEY, KnowledgeGraphEdge, MEMORY_CONSOLIDATE_JACCARD_THRESHOLD,
    MEMORY_CONSOLIDATE_MAX_CLUSTERS, MEMORY_CONSOLIDATE_MAX_SCAN,
    MEMORY_CONSOLIDATE_SIMHASH_MAX_HAMMING, MEMORY_DEFAULT_BELIEF, MEMORY_DEFAULT_UNCERTAINTY,
    MemoryConsolidationCluster, MemoryConsolidationReport, MemoryEntry, Result,
    SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD, STATEMEM_MAX_CASCADE_DEPTH, TameTrustRecord,
    ZenkoError, new_id,
};

fn is_valid_context_uri(uri: &str) -> bool {
    let low = uri.trim().to_ascii_lowercase();
    CONTEXT_VALID_URI_SCHEMES
        .iter()
        .any(|scheme| low.starts_with(scheme) && low.len() > scheme.len())
}

pub(super) fn purge_context_uri_in_conn(
    conn: &rusqlite::Connection,
    raw_uri: &str,
) -> rusqlite::Result<usize> {
    let clean = normalize_uri(raw_uri);
    if clean.is_empty() {
        return Ok(0);
    }
    let mut removed = 0usize;
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM context_relations WHERE LOWER(from_uri) = LOWER(?1) OR LOWER(to_uri) = LOWER(?1)",
        params![&clean],
    )?);
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM context_aliases WHERE LOWER(alias_uri) = LOWER(?1) OR LOWER(canonical_uri) = LOWER(?1)",
        params![&clean],
    )?);
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM context_outcomes WHERE LOWER(uri) = LOWER(?1)",
        params![&clean],
    )?);
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM context_coaccess_pairs WHERE LOWER(uri_a) = LOWER(?1) OR LOWER(uri_b) = LOWER(?1)",
        params![&clean],
    )?);
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM tame_trust_ledger WHERE LOWER(uri) = LOWER(?1)",
        params![&clean],
    )?);
    removed = removed.saturating_add(conn.execute(
        "DELETE FROM context_tier_cache WHERE LOWER(uri) = LOWER(?1)",
        params![&clean],
    )?);
    let pat = format!("%\"{clean}\"%");
    let _ = conn.execute(
        "UPDATE mental_models SET stale = 1 WHERE stale = 0 AND source_uris_json LIKE ?1",
        params![pat],
    );
    Ok(removed)
}

fn normalize_uri(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.eq_ignore_ascii_case(CONTEXT_URI_SCHEME) {
        true => CONTEXT_URI_SCHEME.to_string(),
        false => {
            let stripped = trimmed.trim_end_matches('/');
            match stripped.eq_ignore_ascii_case("zenko:") {
                true => CONTEXT_URI_SCHEME.to_string(),
                false => stripped.to_string(),
            }
        }
    }
}

fn row_to_relation(r: &rusqlite::Row<'_>) -> rusqlite::Result<ContextRelation> {
    Ok(ContextRelation {
        id: r.get(0)?,
        from_uri: r.get(1)?,
        to_uri: r.get(2)?,
        kind: ContextRelationKind::parse(&r.get::<_, String>(3)?),
        reason: r.get(4)?,
        weight: r.get::<_, f64>(5)?.clamp(0.1, 2.0),
        created_at: parse_dt(&r.get::<_, String>(6)?),
    })
}

fn row_to_alias(r: &rusqlite::Row<'_>) -> rusqlite::Result<ContextAlias> {
    Ok(ContextAlias {
        alias_uri: r.get(0)?,
        canonical_uri: r.get(1)?,
        reason: r.get(2)?,
        created_at: parse_dt(&r.get::<_, String>(3)?),
    })
}

fn row_to_context_outcome(r: &rusqlite::Row<'_>) -> rusqlite::Result<ContextOutcomeRecord> {
    Ok(ContextOutcomeRecord {
        uri: r.get(0)?,
        recalls: r.get::<_, i64>(1)?.max(0) as u64,
        turns_succeeded: r.get::<_, i64>(2)?.max(0) as u64,
        turns_with_friction: r.get::<_, i64>(3)?.max(0) as u64,
        total_tool_errors: r.get::<_, i64>(4)?.max(0) as u64,
        utility_score: r
            .get::<_, f64>(5)?
            .clamp(CONTEXT_OUTCOME_MIN_UTILITY, CONTEXT_OUTCOME_MAX_UTILITY),
        last_recalled_at: r.get::<_, Option<String>>(6)?.map(|s| parse_dt(&s)),
        updated_at: parse_dt(&r.get::<_, String>(7)?),
    })
}

/// Laplace-smoothed bounded utility multiplier for any recalled `zenko://` context URI.
/// Neutral (`1.0`) until `CONTEXT_OUTCOME_MIN_SAMPLES` recalls accumulate; then smoothly rewards
/// high pass rate and penalizes repeated turn friction without unbounded runaway.
pub fn compute_context_utility(
    recalls: u64,
    turns_succeeded: u64,
    turns_with_friction: u64,
) -> f64 {
    match recalls < CONTEXT_OUTCOME_MIN_SAMPLES {
        true => 1.0,
        false => {
            let n = recalls as f64;
            let pass_ratio = (turns_succeeded as f64 + 1.0) / (n + 2.0);
            let friction_ratio = (turns_with_friction as f64) / n;
            (0.75 + 0.55 * pass_ratio - 0.35 * friction_ratio)
                .clamp(CONTEXT_OUTCOME_MIN_UTILITY, CONTEXT_OUTCOME_MAX_UTILITY)
        }
    }
}

fn is_leaf_context_uri(uri: &str) -> bool {
    uri.strip_prefix(CONTEXT_URI_SCHEME)
        .is_some_and(|rest| !rest.starts_with("id/") && rest.contains('/'))
}

/// Deterministic Disjoint-Set (Union-Find) for near-duplicate memory clustering.
struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let p = self.parent[x];
            self.parent[x] = self.parent[p];
            x = p;
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

fn merge_unique_content_lines(base: &str, additions: &[&str]) -> (String, usize) {
    let mut lines: Vec<String> = base
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(String::from)
        .collect();
    let mut existing_lower: BTreeSet<String> =
        lines.iter().map(|l| l.trim().to_ascii_lowercase()).collect();
    let mut added_count = 0usize;

    for block in additions {
        for raw_line in block.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if existing_lower.contains(&lower) {
                continue;
            }
            let near_dup = lines
                .iter()
                .any(|cur| shingle_jaccard(cur, trimmed) >= 0.80);
            if near_dup {
                continue;
            }
            existing_lower.insert(lower);
            lines.push(trimmed.to_string());
            added_count += 1;
        }
    }
    (lines.join("\n"), added_count)
}

impl SqliteStore {
    /// Upserts a typed cross-store relation edge between two URIs (e.g. `zenko://skills/foo` ->
    /// `zenko://sessions/s1` with `DerivedFrom`). Automatically resolves existing URI aliases and
    /// mints permanent `zenko://id/<id>` stable IDs for linked leaf nodes.
    pub fn upsert_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: ContextRelationKind,
        reason: &str,
        weight: Option<f64>,
    ) -> Result<ContextRelation> {
        let from = self
            .resolve_context_alias(from_uri)
            .unwrap_or_else(|_| normalize_uri(from_uri));
        let to = self
            .resolve_context_alias(to_uri)
            .unwrap_or_else(|_| normalize_uri(to_uri));
        if !is_valid_context_uri(&from) || !is_valid_context_uri(&to) {
            return Err(ZenkoError::Tool(format!(
                "context relation URIs must use a valid scheme ({}) — received `{from}` -> `{to}`",
                CONTEXT_VALID_URI_SCHEMES.join(", ")
            )));
        }
        if from.eq_ignore_ascii_case(&to) {
            return Err(ZenkoError::Tool(
                "context relation cannot link a URI to itself".into(),
            ));
        }
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let w = weight.unwrap_or_else(|| kind.default_weight()).clamp(0.1, 2.0);
        let id = format!("rel_{}", new_id());
        let clean_reason = reason.trim().to_string();

        let saved = self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO context_relations (id, from_uri, to_uri, relation_kind, reason, weight, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(from_uri, to_uri, relation_kind) DO UPDATE SET
                    reason = CASE WHEN length(excluded.reason) > 0 THEN excluded.reason ELSE context_relations.reason END,
                    weight = excluded.weight",
                params![id, from, to, kind.as_str(), clean_reason, w, now_str],
            )?;
            let saved = conn.query_row(
                "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE from_uri = ?1 AND to_uri = ?2 AND relation_kind = ?3",
                params![from, to, kind.as_str()],
                row_to_relation,
            )?;
            Ok(saved)
        })?;
        if is_leaf_context_uri(&from) {
            let _ = self.ensure_stable_id_for_uri(&from);
        }
        if is_leaf_context_uri(&to) {
            let _ = self.ensure_stable_id_for_uri(&to);
        }
        let _ = self.mark_tier_uri_and_ancestors_dirty(&from);
        let _ = self.mark_tier_uri_and_ancestors_dirty(&to);
        self.bump_graph_epoch();
        Ok(saved)
    }

    /// Upserts a rename-proof URI alias (`alias_uri -> canonical_uri`), collapsing any existing
    /// downstream redirects so alias chains stay flat and cycle-free.
    pub fn upsert_context_alias(
        &self,
        alias_uri: &str,
        canonical_uri: &str,
        reason: &str,
    ) -> Result<ContextAlias> {
        let alias = normalize_uri(alias_uri);
        let canonical_raw = normalize_uri(canonical_uri);
        if alias.is_empty() || canonical_raw.is_empty() {
            return Err(ZenkoError::Tool(
                "context alias requires non-empty `alias_uri` and `canonical_uri`".into(),
            ));
        }
        let canonical = self
            .resolve_context_alias(&canonical_raw)
            .unwrap_or(canonical_raw);
        if alias.eq_ignore_ascii_case(&canonical) {
            return Err(ZenkoError::Tool(
                "context alias cannot point to itself".into(),
            ));
        }
        let now_str = Utc::now().to_rfc3339();
        let clean_reason = reason.trim().to_string();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO context_aliases (alias_uri, canonical_uri, reason, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(alias_uri) DO UPDATE SET
                    canonical_uri = excluded.canonical_uri,
                    reason = CASE WHEN length(excluded.reason) > 0 THEN excluded.reason ELSE context_aliases.reason END",
                params![alias, canonical, clean_reason, now_str],
            )?;
            conn.query_row(
                "SELECT alias_uri, canonical_uri, reason, created_at
                 FROM context_aliases WHERE alias_uri = ?1",
                params![alias],
                row_to_alias,
            )
        })
    }

    /// Resolves any `zenko://id/<stable_id>` or renamed/superseded `zenko://...` alias to its
    /// current canonical URI with deterministic cycle protection (`CONTEXT_ALIAS_MAX_HOPS`).
    pub fn resolve_context_alias(&self, raw_uri: &str) -> Result<String> {
        let mut cur = normalize_uri(raw_uri);
        if cur.is_empty() {
            return Ok(cur);
        }
        let mut visited: BTreeSet<String> = BTreeSet::new();
        visited.insert(cur.to_ascii_lowercase());
        for _ in 0..CONTEXT_ALIAS_MAX_HOPS {
            let next_opt: Option<String> = self.with_conn(|conn| {
                conn.query_row(
                    "SELECT canonical_uri FROM context_aliases WHERE alias_uri = ?1",
                    params![cur],
                    |r| r.get(0),
                )
                .optional()
            })?;
            match next_opt {
                Some(next) if visited.insert(next.to_ascii_lowercase()) => cur = next,
                _ => break,
            }
        }
        Ok(cur)
    }

    /// Read-only lookup returning an existing permanent `stable_id` for `canonical_uri` if minted.
    pub fn find_stable_id_for_uri(&self, canonical_uri: &str) -> Result<Option<String>> {
        let canonical = self
            .resolve_context_alias(canonical_uri)
            .unwrap_or_else(|_| normalize_uri(canonical_uri));
        if canonical.is_empty() {
            return Ok(None);
        }
        let prefix_like = format!("{CONTEXT_ID_PREFIX}%");
        let found: Option<String> = self.with_conn(|conn| {
            conn.query_row(
                "SELECT alias_uri FROM context_aliases
                 WHERE canonical_uri = ?1 AND alias_uri LIKE ?2
                 ORDER BY created_at ASC LIMIT 1",
                params![canonical, prefix_like],
                |r| r.get(0),
            )
            .optional()
        })?;
        Ok(found.and_then(|u| u.strip_prefix(CONTEXT_ID_PREFIX).map(str::to_string)))
    }

    /// Returns the permanent `stable_id` for `canonical_uri`, minting and persisting one when absent.
    pub fn ensure_stable_id_for_uri(&self, canonical_uri: &str) -> Result<String> {
        let canonical = self
            .resolve_context_alias(canonical_uri)
            .unwrap_or_else(|_| normalize_uri(canonical_uri));
        if canonical.is_empty() {
            return Err(ZenkoError::Tool("cannot mint stable_id for empty URI".into()));
        }
        if let Some(existing) = self.find_stable_id_for_uri(&canonical)? {
            return Ok(existing);
        }
        let stable_id = zenko_core::new_stable_context_id();
        let alias_uri = format!("{CONTEXT_ID_PREFIX}{stable_id}");
        self.upsert_context_alias(&alias_uri, &canonical, "Permanent stable context ID")?;
        Ok(stable_id)
    }

    /// Repoints all existing aliases targeting `old_uri` to `new_uri` and registers `old_uri -> new_uri`
    /// so every historical citation and `zenko://id/<id>` survives renames and consolidations.
    pub fn repoint_context_aliases(
        &self,
        old_uri: &str,
        new_uri: &str,
        reason: &str,
    ) -> Result<usize> {
        let old_norm = normalize_uri(old_uri);
        let new_norm = self
            .resolve_context_alias(new_uri)
            .unwrap_or_else(|_| normalize_uri(new_uri));
        if old_norm.is_empty() || new_norm.is_empty() || old_norm.eq_ignore_ascii_case(&new_norm) {
            return Ok(0);
        }
        let updated = self.with_conn(|conn| {
            conn.execute(
                "UPDATE context_aliases
                 SET canonical_uri = ?1
                 WHERE canonical_uri = ?2 AND lower(alias_uri) != lower(?1)",
                params![new_norm, old_norm],
            )
        })?;
        let _ = self.upsert_context_alias(&old_norm, &new_norm, reason);
        Ok(updated.saturating_add(1))
    }

    /// Lists recorded URI aliases (either targeting `canonical_uri` or most recent).
    pub fn list_context_aliases(
        &self,
        canonical_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ContextAlias>> {
        let cap = match limit {
            0 => CONTEXT_ALIAS_DEFAULT_LIMIT,
            n => n.clamp(1, 200),
        } as i64;
        let filter = canonical_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| self.resolve_context_alias(u).unwrap_or_else(|_| normalize_uri(u)));
        self.with_conn(|conn| match filter {
            Some(canon) => {
                let mut stmt = conn.prepare(
                    "SELECT alias_uri, canonical_uri, reason, created_at
                     FROM context_aliases
                     WHERE canonical_uri = ?1
                     ORDER BY created_at DESC LIMIT ?2",
                )?;
                let rows = stmt
                    .query_map(params![canon, cap], row_to_alias)?
                    .filter_map(std::result::Result::ok)
                    .collect();
                Ok(rows)
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT alias_uri, canonical_uri, reason, created_at
                     FROM context_aliases
                     ORDER BY created_at DESC LIMIT ?1",
                )?;
                let rows = stmt
                    .query_map(params![cap], row_to_alias)?
                    .filter_map(std::result::Result::ok)
                    .collect();
                Ok(rows)
            }
        })
    }

    /// Computes total graph degree (incoming + outgoing edges) per lowercased URI in one SQL pass
    /// for manifest centrality weighting.
    pub fn context_relation_degrees(&self) -> Result<HashMap<String, usize>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT lower(uri), COUNT(*) FROM (
                     SELECT from_uri AS uri FROM context_relations
                     UNION ALL
                     SELECT to_uri AS uri FROM context_relations
                 ) GROUP BY lower(uri)",
            )?;
            let mut out = HashMap::new();
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows.flatten() {
                out.insert(row.0, row.1.max(0) as usize);
            }
            Ok(out)
        })
    }

    pub fn delete_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: Option<ContextRelationKind>,
    ) -> Result<bool> {
        let from = self
            .resolve_context_alias(from_uri)
            .unwrap_or_else(|_| normalize_uri(from_uri));
        let to = self
            .resolve_context_alias(to_uri)
            .unwrap_or_else(|_| normalize_uri(to_uri));
        let res = self.with_conn(|conn| {
            let changed = match kind {
                Some(k) => conn.execute(
                    "DELETE FROM context_relations
                     WHERE LOWER(from_uri) = LOWER(?1)
                       AND LOWER(to_uri) = LOWER(?2)
                       AND relation_kind = ?3",
                    params![from, to, k.as_str()],
                )?,
                None => conn.execute(
                    "DELETE FROM context_relations
                     WHERE LOWER(from_uri) = LOWER(?1)
                       AND LOWER(to_uri) = LOWER(?2)",
                    params![from, to],
                )?,
            };
            Ok(changed > 0)
        });
        if matches!(res, Ok(true)) {
            let _ = self.mark_tier_uri_and_ancestors_dirty(&from);
            let _ = self.mark_tier_uri_and_ancestors_dirty(&to);
            self.bump_graph_epoch();
        }
        res
    }

    /// Updates an existing persisted relation edge (re-typing `relation_kind`, updating `reason`
    /// and/or `weight`) with full alias resolution.
    pub fn update_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: ContextRelationKind,
        new_kind: Option<ContextRelationKind>,
        reason: Option<&str>,
        weight: Option<f64>,
    ) -> Result<Option<ContextRelation>> {
        let from = self
            .resolve_context_alias(from_uri)
            .unwrap_or_else(|_| normalize_uri(from_uri));
        let to = self
            .resolve_context_alias(to_uri)
            .unwrap_or_else(|_| normalize_uri(to_uri));
        let target_kind = new_kind.unwrap_or(kind);
        let updated = self.with_conn(|conn| {
            let existing: Option<ContextRelation> = conn
                .query_row(
                    "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                     FROM context_relations
                     WHERE LOWER(from_uri) = LOWER(?1)
                       AND LOWER(to_uri) = LOWER(?2)
                       AND relation_kind = ?3",
                    params![&from, &to, kind.as_str()],
                    row_to_relation,
                )
                .optional()?;
            let Some(cur) = existing else {
                return Ok(None);
            };
            let next_reason = reason
                .map(|r| r.trim().to_string())
                .unwrap_or(cur.reason);
            let next_weight = weight
                .unwrap_or(cur.weight)
                .clamp(CONTEXT_RELATION_EDGE_MIN_WEIGHT, CONTEXT_RELATION_EDGE_MAX_WEIGHT);
            if target_kind == kind {
                conn.execute(
                    "UPDATE context_relations SET reason = ?1, weight = ?2 WHERE id = ?3",
                    params![&next_reason, next_weight, &cur.id],
                )?;
            } else {
                conn.execute("DELETE FROM context_relations WHERE id = ?1", params![&cur.id])?;
                conn.execute(
                    "INSERT INTO context_relations (id, from_uri, to_uri, relation_kind, reason, weight, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(from_uri, to_uri, relation_kind) DO UPDATE SET
                        reason = excluded.reason,
                        weight = excluded.weight",
                    params![
                        &cur.id,
                        &cur.from_uri,
                        &cur.to_uri,
                        target_kind.as_str(),
                        &next_reason,
                        next_weight,
                        cur.created_at.to_rfc3339(),
                    ],
                )?;
            }
            conn.query_row(
                "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE LOWER(from_uri) = LOWER(?1)
                   AND LOWER(to_uri) = LOWER(?2)
                   AND relation_kind = ?3",
                params![&cur.from_uri, &cur.to_uri, target_kind.as_str()],
                row_to_relation,
            )
            .optional()
        })?;
        if updated.is_some() {
            let _ = self.mark_tier_uri_and_ancestors_dirty(&from);
            let _ = self.mark_tier_uri_and_ancestors_dirty(&to);
            self.bump_graph_epoch();
        }
        Ok(updated)
    }

    /// Deletes a synthesized PMI co-access pair in `context_coaccess_pairs` (matching either order).
    pub fn delete_context_coaccess_pair(&self, uri_a: &str, uri_b: &str) -> Result<bool> {
        let a = self
            .resolve_context_alias(uri_a)
            .unwrap_or_else(|_| normalize_uri(uri_a));
        let b = self
            .resolve_context_alias(uri_b)
            .unwrap_or_else(|_| normalize_uri(uri_b));
        if a.is_empty() || b.is_empty() {
            return Ok(false);
        }
        self.with_conn(|conn| {
            let changed = conn.execute(
                "DELETE FROM context_coaccess_pairs
                 WHERE (LOWER(uri_a) = LOWER(?1) AND LOWER(uri_b) = LOWER(?2))
                    OR (LOWER(uri_a) = LOWER(?2) AND LOWER(uri_b) = LOWER(?1))",
                params![a, b],
            )?;
            Ok(changed > 0)
        })
    }

    /// Invalidates cached tier summaries and standing `MentalModel` views referencing `raw_uri`
    /// without removing structural provenance edges (used on archive / soft-forget / update).
    pub fn invalidate_context_uri_caches(&self, raw_uri: &str) -> Result<()> {
        let canonical = self
            .resolve_context_alias(raw_uri)
            .unwrap_or_else(|_| normalize_uri(raw_uri));
        if canonical.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            let _ = conn.execute(
                "DELETE FROM context_tier_cache WHERE LOWER(uri) = LOWER(?1)",
                params![&canonical],
            );
            let pat = format!("%\"{canonical}\"%");
            let _ = conn.execute(
                "UPDATE mental_models SET stale = 1 WHERE stale = 0 AND source_uris_json LIKE ?1",
                params![pat],
            );
            Ok(())
        })
    }

    /// Unified cascade delete across every Context Graph & telemetry overlay table for a deleted
    /// entity URI (prevents permanent orphan edges, dead aliases, and resurrecting ghost nodes).
    ///
    /// Preserves intentional redirect aliases (`alias_uri == norm -> live_target`) created by
    /// merge/rename flows so stable IDs (`zenko://id/...`) continue resolving to the merged target.
    pub fn purge_context_uri(&self, raw_uri: &str) -> Result<usize> {
        let norm = normalize_uri(raw_uri);
        if norm.is_empty() {
            return Ok(0);
        }
        let has_outbound_redirect = self.with_conn(|conn| {
            let target: Option<String> = conn
                .query_row(
                    "SELECT canonical_uri FROM context_aliases WHERE LOWER(alias_uri) = LOWER(?1)",
                    params![&norm],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(target.is_some_and(|t| !t.eq_ignore_ascii_case(&norm)))
        })?;

        if has_outbound_redirect {
            // Entity was merged/redirected into another live URI: clean direct stale rows for
            // `norm` without deleting its redirect alias or touching the live target.
            return self.with_conn(|conn| {
                let mut removed = 0usize;
                removed = removed.saturating_add(conn.execute(
                    "DELETE FROM context_relations WHERE LOWER(from_uri) = LOWER(?1) OR LOWER(to_uri) = LOWER(?1)",
                    params![&norm],
                )?);
                removed = removed.saturating_add(conn.execute(
                    "DELETE FROM context_outcomes WHERE LOWER(uri) = LOWER(?1)",
                    params![&norm],
                )?);
                removed = removed.saturating_add(conn.execute(
                    "DELETE FROM context_coaccess_pairs WHERE LOWER(uri_a) = LOWER(?1) OR LOWER(uri_b) = LOWER(?1)",
                    params![&norm],
                )?);
                removed = removed.saturating_add(conn.execute(
                    "DELETE FROM tame_trust_ledger WHERE LOWER(uri) = LOWER(?1)",
                    params![&norm],
                )?);
                removed = removed.saturating_add(conn.execute(
                    "DELETE FROM context_tier_cache WHERE LOWER(uri) = LOWER(?1)",
                    params![&norm],
                )?);
                let pat = format!("%\"{norm}\"%");
                let _ = conn.execute(
                    "UPDATE mental_models SET stale = 1 WHERE stale = 0 AND source_uris_json LIKE ?1",
                    params![pat],
                );
                Ok(removed)
            });
        }

        let mut uris = BTreeSet::new();
        uris.insert(norm.clone());
        if let Ok(aliases) = self.list_context_aliases(Some(&norm), 32) {
            for a in aliases {
                uris.insert(a.alias_uri);
            }
        }
        self.with_conn(|conn| {
            let mut total = 0usize;
            for u in &uris {
                total = total.saturating_add(purge_context_uri_in_conn(conn, u)?);
            }
            Ok(total)
        })
    }

    /// Repoints all incoming/outgoing `context_relations` from `from_uri` to `to_uri`, drops
    /// resulting self-loops or conflicts, invalidates caches, and registers a rename-proof alias.
    pub fn repoint_context_uri(
        &self,
        from_uri: &str,
        to_uri: &str,
        reason: &str,
    ) -> Result<usize> {
        let src = self
            .resolve_context_alias(from_uri)
            .unwrap_or_else(|_| normalize_uri(from_uri));
        let dst = self
            .resolve_context_alias(to_uri)
            .unwrap_or_else(|_| normalize_uri(to_uri));
        if src.is_empty() || dst.is_empty() || src.eq_ignore_ascii_case(&dst) {
            return Ok(0);
        }
        let moved = self.with_conn(|conn| {
            let mut count = 0usize;
            // Repoint outgoing relations (ignoring conflicts / self-loops)
            count = count.saturating_add(conn.execute(
                "INSERT OR IGNORE INTO context_relations
                    (id, from_uri, to_uri, relation_kind, reason, weight, created_at)
                 SELECT id, ?2, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE LOWER(from_uri) = LOWER(?1) AND LOWER(to_uri) != LOWER(?2)",
                params![&src, &dst],
            )?);
            // Repoint incoming relations (ignoring conflicts / self-loops)
            count = count.saturating_add(conn.execute(
                "INSERT OR IGNORE INTO context_relations
                    (id, from_uri, to_uri, relation_kind, reason, weight, created_at)
                 SELECT id, from_uri, ?2, relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE LOWER(to_uri) = LOWER(?1) AND LOWER(from_uri) != LOWER(?2)",
                params![&src, &dst],
            )?);
            conn.execute(
                "DELETE FROM context_relations WHERE LOWER(from_uri) = LOWER(?1) OR LOWER(to_uri) = LOWER(?1)",
                params![&src],
            )?;
            let _ = conn.execute(
                "DELETE FROM context_tier_cache WHERE LOWER(uri) = LOWER(?1)",
                params![&src],
            );
            let pat = format!("%\"{src}\"%");
            let _ = conn.execute(
                "UPDATE mental_models SET stale = 1 WHERE stale = 0 AND source_uris_json LIKE ?1",
                params![pat],
            );
            Ok(count)
        })?;
        let _ = self.upsert_context_alias(&src, &dst, reason);
        Ok(moved)
    }

    /// `StateMem` downstream staleness cascade: when `superseded_uri` is superseded by newer
    /// truth, traverses up to `max_depth` (`<= STATEMEM_MAX_CASCADE_DEPTH`) hops of dependent
    /// `context_relations` (`derived_from`, `cites`, `implements`, `applies_to`, `extends`,
    /// `derives`, `related_to`), marking each active dependent `zenko://memories/<id>` entry
    /// `needs_reverification = 1` and shifting `STATEMEM_BELIEF_UNCERTAINTY_SHIFT` of its
    /// Subjective Logic `belief` mass into `uncertainty`.
    pub fn propagate_supersession_staleness(
        &self,
        superseded_uri: &str,
        max_depth: usize,
    ) -> Result<usize> {
        let seed = self
            .resolve_context_alias(superseded_uri)
            .unwrap_or_else(|_| normalize_uri(superseded_uri));
        if seed.is_empty() {
            return Ok(0);
        }
        let depth_cap = max_depth.clamp(1, STATEMEM_MAX_CASCADE_DEPTH);
        let mem_prefix = format!("{CONTEXT_URI_SCHEME}memories/");
        let now_str = Utc::now().to_rfc3339();

        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut frontier: VecDeque<(String, usize)> = VecDeque::new();
        visited.insert(seed.to_ascii_lowercase());
        frontier.push_back((seed.clone(), 0));

        let mut affected = 0usize;
        let mut touched_uris: Vec<String> = vec![seed];
        self.with_conn(|conn| {
            let mut dep_stmt = conn.prepare(
                "SELECT DISTINCT from_uri
                 FROM context_relations
                 WHERE LOWER(to_uri) = LOWER(?1)
                   AND relation_kind IN ('derived_from', 'cites', 'implements', 'applies_to', 'extends', 'derives', 'related_to')",
            )?;
            while let Some((cur_uri, depth)) = frontier.pop_front() {
                if depth >= depth_cap {
                    continue;
                }
                let dependents: Vec<String> = dep_stmt
                    .query_map(params![cur_uri], |r| r.get::<_, String>(0))?
                    .filter_map(std::result::Result::ok)
                    .collect();
                for dep_uri in dependents {
                    let norm_dep = normalize_uri(&dep_uri);
                    if !visited.insert(norm_dep.to_ascii_lowercase()) {
                        continue;
                    }
                    touched_uris.push(norm_dep.clone());
                    if let Some(mem_id) = norm_dep.strip_prefix(&mem_prefix) {
                        let stored: Option<(f64, f64)> = conn
                            .query_row(
                                "SELECT belief, uncertainty FROM memory_entries WHERE id = ?1 AND archived = 0",
                                params![mem_id],
                                |r| {
                                    Ok((
                                        r.get::<_, f64>(0).unwrap_or(MEMORY_DEFAULT_BELIEF),
                                        r.get::<_, f64>(1).unwrap_or(MEMORY_DEFAULT_UNCERTAINTY),
                                    ))
                                },
                            )
                            .optional()?;
                        if let Some((b, u)) = stored {
                            let next = crate::belief::Opinion::from_stored(b, u)
                                .attenuate_for_stale_dependency();
                            let updated = conn.execute(
                                "UPDATE memory_entries
                                 SET belief = ?1, uncertainty = ?2, needs_reverification = 1, updated_at = ?3
                                 WHERE id = ?4 AND archived = 0",
                                params![next.belief, next.uncertainty, now_str, mem_id],
                            )?;
                            if updated > 0 {
                                affected += 1;
                            }
                        }
                    }
                    frontier.push_back((norm_dep, depth + 1));
                }
            }
            // Invalidate any standing `MentalModel` citing the superseded or affected URIs
            for uri in &touched_uris {
                let pattern = format!("%\"{uri}\"%");
                let _ = conn.execute(
                    "UPDATE mental_models SET stale = 1 WHERE stale = 0 AND source_uris_json LIKE ?1",
                    params![pattern],
                );
            }
            Ok(affected)
        })
    }

    /// Lists both outgoing and incoming cross-store relations touching `uri` (or any alias
    /// resolving to the same canonical URI so relations survive renames and consolidations).
    pub fn list_context_relations_for_uri(
        &self,
        uri: &str,
        limit: usize,
    ) -> Result<Vec<ContextRelation>> {
        let canonical = self
            .resolve_context_alias(uri)
            .unwrap_or_else(|_| normalize_uri(uri));
        let cap = limit.clamp(1, CONTEXT_RELATION_MAX_PER_URI) as i64;
        let mut uris: Vec<String> = vec![canonical.clone()];
        if let Ok(aliases) = self.list_context_aliases(Some(&canonical), 8) {
            for a in aliases {
                if !uris.iter().any(|u| u.eq_ignore_ascii_case(&a.alias_uri)) {
                    uris.push(a.alias_uri);
                }
            }
        }
        let placeholders = std::iter::repeat_n("?", uris.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
             FROM context_relations
             WHERE from_uri IN ({placeholders}) OR to_uri IN ({placeholders})
             ORDER BY weight DESC, created_at DESC
             LIMIT ?"
        );
        self.with_conn(|conn| {
            let mut binds: Vec<rusqlite::types::Value> =
                Vec::with_capacity(uris.len() * 2 + 1);
            for u in &uris {
                binds.push(rusqlite::types::Value::Text(u.clone()));
            }
            for u in &uris {
                binds.push(rusqlite::types::Value::Text(u.clone()));
            }
            binds.push(rusqlite::types::Value::Integer(cap));
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(binds), row_to_relation)?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    /// Lists persisted cross-store relations, prioritizing permanent structural/user links ahead
    /// of high-volume `zenko://sessions/*` provenance edges so session chatter never evicts
    /// architectural relations from the Knowledge Graph or capability pack exports.
    pub fn list_recent_context_relations(&self, limit: usize) -> Result<Vec<ContextRelation>> {
        let cap = limit.clamp(1, CONTEXT_RELATIONS_MAX_LIST_LIMIT) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 ORDER BY
                    CASE
                        WHEN from_uri LIKE 'zenko://sessions/%' OR to_uri LIKE 'zenko://sessions/%' THEN 1
                        ELSE 0
                    END ASC,
                    weight DESC,
                    created_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt
                .query_map(params![cap], row_to_relation)?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    /// Deterministic in-place memory consolidation (inspired by `ov compile memory`):
    /// clusters near-duplicate active memories inside each `(scope, kind)` bucket via
    /// Union-Find over SimHash64 Hamming distance + shingle Jaccard similarity, merges unique
    /// lines into the highest-salience canonical entry, archives superseded duplicates, and
    /// records `Supersedes` edges in `context_relations`.
    pub fn consolidate_memories_in_place(
        &self,
        scope_opt: Option<&str>,
        include_global: bool,
        dry_run: bool,
    ) -> Result<MemoryConsolidationReport> {
        let entries: Vec<MemoryEntry> = self.list_memories_scoped(
            scope_opt,
            include_global,
            false,
            MEMORY_CONSOLIDATE_MAX_SCAN,
        )?;
        let scanned = entries.len();

        let mut buckets: BTreeMap<(String, String), Vec<MemoryEntry>> = BTreeMap::new();
        for entry in entries {
            buckets
                .entry((entry.scope.clone(), entry.kind.clone()))
                .or_default()
                .push(entry);
        }

        let mut clusters_out: Vec<MemoryConsolidationCluster> = Vec::new();
        // Never merge memories already linked by an explicit `Supersedes` or `Contradicts` edge —
        // preserving supersession provenance prevents older higher-access entries from absorbing
        // and archiving newer truths or creating bidirectional supersession cycles.
        let protected_pairs: std::collections::HashSet<(String, String)> = self
            .with_conn(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT LOWER(from_uri), LOWER(to_uri) FROM context_relations
                     WHERE relation_kind IN ('supersedes', 'contradicts')",
                )?;
                let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                let mut set = std::collections::HashSet::new();
                for pair in rows.flatten() {
                    set.insert((pair.1.clone(), pair.0.clone()));
                    set.insert(pair);
                }
                Ok(set)
            })
            .unwrap_or_default();

        let mut entries_merged = 0usize;
        let mut entries_archived = 0usize;

        for ((scope, kind), group) in buckets {
            if group.len() < 2 {
                continue;
            }
            let n = group.len();
            let uris: Vec<String> = group
                .iter()
                .map(|m| format!("{CONTEXT_URI_SCHEME}memories/{}", m.id).to_ascii_lowercase())
                .collect();
            let texts: Vec<String> = group
                .iter()
                .map(|m| format!("{} {}", m.title, m.content))
                .collect();
            let hashes: Vec<u64> = texts.iter().map(|t| compute_simhash64(t)).collect();

            let mut dsu = DisjointSet::new(n);
            for i in 0..n {
                for j in (i + 1)..n {
                    if protected_pairs.contains(&(uris[i].clone(), uris[j].clone())) {
                        continue;
                    }
                    let sim_match = hamming_distance(hashes[i], hashes[j])
                        <= MEMORY_CONSOLIDATE_SIMHASH_MAX_HAMMING;
                    let jac_match = shingle_jaccard(&texts[i], &texts[j])
                        >= MEMORY_CONSOLIDATE_JACCARD_THRESHOLD;
                    if sim_match || jac_match {
                        dsu.union(i, j);
                    }
                }
            }

            let mut comps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for i in 0..n {
                comps.entry(dsu.find(i)).or_default().push(i);
            }

            for (_, mut indices) in comps {
                if indices.len() < 2 || clusters_out.len() >= MEMORY_CONSOLIDATE_MAX_CLUSTERS {
                    continue;
                }
                // Pick canonical survivor: highest U>T>A authority tier -> immutable -> salience -> accesses -> length
                indices.sort_by(|&a, &b| {
                    let rank_a = crate::belief::MemoryAuthorityTier::classify_raw(
                        &group[a].source_trust,
                        group[a].kind.as_str(),
                    )
                    .rank();
                    let rank_b = crate::belief::MemoryAuthorityTier::classify_raw(
                        &group[b].source_trust,
                        group[b].kind.as_str(),
                    )
                    .rank();
                    rank_b
                        .cmp(&rank_a)
                        .then_with(|| group[b].immutable.cmp(&group[a].immutable))
                        .then_with(|| group[b].salience.total_cmp(&group[a].salience))
                        .then_with(|| group[b].access_count.cmp(&group[a].access_count))
                        .then_with(|| group[b].content.len().cmp(&group[a].content.len()))
                });
                let keep = &group[indices[0]];
                let siblings: Vec<&MemoryEntry> = indices[1..]
                    .iter()
                    .map(|&idx| &group[idx])
                    .filter(|sib| {
                        crate::belief::can_supersede_memory(
                            &keep.source_trust,
                            keep.kind.as_str(),
                            &sib.source_trust,
                            sib.kind.as_str(),
                            sib.immutable,
                        )
                    })
                    .collect();
                if siblings.is_empty() {
                    continue;
                }
                let sibling_bodies: Vec<&str> = siblings.iter().map(|s| s.content.as_str()).collect();
                let (merged_body_raw, lines_added) =
                    merge_unique_content_lines(&keep.content, &sibling_bodies);
                let mut all_sources: Vec<&str> = Vec::with_capacity(1 + sibling_bodies.len());
                all_sources.push(keep.content.as_str());
                all_sources.extend(sibling_bodies.iter().copied());
                let guard = evaluate_consolidation_guard(&all_sources, &merged_body_raw);
                if !guard.allowed {
                    continue;
                }
                let merged_ids: Vec<String> = siblings.iter().map(|s| s.id.clone()).collect();
                let mut provenance_ids: Vec<String> = Vec::with_capacity(1 + merged_ids.len());
                provenance_ids.push(keep.id.clone());
                provenance_ids.extend(merged_ids.iter().cloned());
                let merged_body =
                    stamp_consolidation_metadata(&merged_body_raw, guard.next_depth, &provenance_ids);

                if !dry_run {
                    let max_sal = siblings
                        .iter()
                        .fold(keep.salience, |acc, s| acc.max(s.salience));
                    self.update_memory_with_secrets(
                        &keep.id,
                        None,
                        Some(&merged_body),
                        None,
                        Some(max_sal),
                        None,
                        &[],
                    )?;
                    let keep_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", keep.id);
                    let _ = self.ensure_stable_id_for_uri(&keep_uri);
                    for sid in &merged_ids {
                        if self.archive_memory(sid).unwrap_or(false) {
                            entries_archived += 1;
                        }
                        let old_uri = format!("{CONTEXT_URI_SCHEME}memories/{sid}");
                        let _ = self.upsert_context_relation(
                            &keep_uri,
                            &old_uri,
                            ContextRelationKind::Supersedes,
                            "In-place memory consolidation merged near-duplicate entry",
                            None,
                        );
                        let _ = self.repoint_context_aliases(
                            &old_uri,
                            &keep_uri,
                            "Superseded by in-place memory consolidation",
                        );
                    }
                    entries_merged += merged_ids.len();
                } else {
                    entries_merged += merged_ids.len();
                }

                clusters_out.push(MemoryConsolidationCluster {
                    keep_id: keep.id.clone(),
                    keep_title: keep.title.clone(),
                    kind: kind.clone(),
                    scope: scope.clone(),
                    merged_ids,
                    lines_added,
                });
            }
        }

        let scope_label = match (scope_opt, include_global) {
            (Some(s), true) => format!("{s}+global"),
            (Some(s), false) => s.to_string(),
            (None, true) => "all".to_string(),
            (None, false) => "global".to_string(),
        };

        Ok(MemoryConsolidationReport {
            scope: scope_label,
            dry_run,
            scanned,
            clusters_found: clusters_out.len(),
            entries_merged,
            entries_archived,
            clusters: clusters_out,
        })
    }

    /// Zero-LLM closed-loop turn outcome reinforcement for recalled `zenko://` context URIs.
    /// Updates per-URI Bayesian utility scores in `context_outcomes` and gently nudges connected
    /// `context_relations.weight` edges up on clean verified success or down on friction turns.
    pub fn record_turn_context_outcomes(
        &self,
        recalled_uris: &BTreeSet<String>,
        turn_succeeded: bool,
        turn_tool_errors: u32,
    ) -> Result<usize> {
        if recalled_uris.is_empty() {
            return Ok(0);
        }
        let mut canonical_uris: BTreeSet<String> = BTreeSet::new();
        for raw in recalled_uris {
            let resolved = self
                .resolve_context_alias(raw)
                .unwrap_or_else(|_| normalize_uri(raw));
            if is_leaf_context_uri(&resolved) {
                canonical_uris.insert(resolved);
            }
        }
        if canonical_uris.is_empty() {
            return Ok(0);
        }

        let now_str = Utc::now().to_rfc3339();
        let succ_inc: i64 = match turn_succeeded {
            true => 1,
            false => 0,
        };
        let friction_inc: i64 =
            match !turn_succeeded || turn_tool_errors >= SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD {
                true => 1,
                false => 0,
            };
        let err_inc = i64::from(turn_tool_errors);
        let edge_delta: f64 = match (turn_succeeded, turn_tool_errors) {
            (true, 0) => CONTEXT_RELATION_EDGE_REINFORCE_STEP,
            (false, _) => -CONTEXT_RELATION_EDGE_REINFORCE_STEP,
            (true, e) if e >= SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD => {
                -CONTEXT_RELATION_EDGE_REINFORCE_STEP
            }
            _ => 0.0,
        };

        self.with_conn(|conn| {
            let mut updated = 0usize;
            for uri in &canonical_uris {
                let prev: Option<(i64, i64, i64)> = conn
                    .query_row(
                        "SELECT recalls, turns_succeeded, turns_with_friction
                         FROM context_outcomes WHERE uri = ?1",
                        params![uri],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                let (prev_rec, prev_succ, prev_fric) = prev.unwrap_or((0, 0, 0));
                let next_rec = (prev_rec + 1).max(1) as u64;
                let next_succ = (prev_succ + succ_inc).max(0) as u64;
                let next_fric = (prev_fric + friction_inc).max(0) as u64;
                let utility = compute_context_utility(next_rec, next_succ, next_fric);

                conn.execute(
                    "INSERT INTO context_outcomes
                     (uri, recalls, turns_succeeded, turns_with_friction, total_tool_errors,
                      utility_score, last_recalled_at, updated_at)
                     VALUES (?1, 1, ?2, ?3, ?4, ?5, ?6, ?6)
                     ON CONFLICT(uri) DO UPDATE SET
                        recalls = recalls + 1,
                        turns_succeeded = turns_succeeded + excluded.turns_succeeded,
                        turns_with_friction = turns_with_friction + excluded.turns_with_friction,
                        total_tool_errors = total_tool_errors + excluded.total_tool_errors,
                        utility_score = excluded.utility_score,
                        last_recalled_at = excluded.last_recalled_at,
                        updated_at = excluded.updated_at",
                    params![uri, succ_inc, friction_inc, err_inc, utility, now_str],
                )?;

                if edge_delta.abs() > f64::EPSILON {
                    conn.execute(
                        "UPDATE context_relations
                         SET weight = MIN(?2, MAX(?3, weight + ?1))
                         WHERE from_uri = ?4 OR to_uri = ?4",
                        params![
                            edge_delta,
                            CONTEXT_RELATION_EDGE_MAX_WEIGHT,
                            CONTEXT_RELATION_EDGE_MIN_WEIGHT,
                            uri
                        ],
                    )?;
                }
                updated += 1;
            }

            // Record co-accessed pairs + global turn count for automatic PMI edge discovery
            let prev_turns: u64 = conn
                .query_row(
                    "SELECT v FROM kv_state WHERE k = ?1",
                    params![KG_COACCESS_TOTAL_TURNS_KV_KEY],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let next_turns = prev_turns.saturating_add(1);
            conn.execute(
                "INSERT INTO kv_state (k, v, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(k) DO UPDATE SET v = excluded.v, updated_at = excluded.updated_at",
                params![KG_COACCESS_TOTAL_TURNS_KV_KEY, next_turns.to_string(), now_str],
            )?;

            let co_uris: Vec<&String> = canonical_uris
                .iter()
                .take(KG_COACCESS_MAX_URIS_PER_TURN)
                .collect();
            if co_uris.len() >= 2 {
                for i in 0..co_uris.len() {
                    for j in (i + 1)..co_uris.len() {
                        conn.execute(
                            "INSERT INTO context_coaccess_pairs (uri_a, uri_b, count, updated_at)
                             VALUES (?1, ?2, 1, ?3)
                             ON CONFLICT(uri_a, uri_b) DO UPDATE SET
                                count = count + 1,
                                updated_at = excluded.updated_at",
                            params![co_uris[i], co_uris[j], now_str],
                        )?;
                    }
                }
            }

            Ok(updated)
        })
    }

    /// Discovers statistically significant `co_accessed` Knowledge Graph edges via Pointwise
    /// Mutual Information: `PMI(a, b) = ln((count(a,b) * N) / (recalls(a) * recalls(b)))`.
    pub fn discover_coaccessed_pmi_edges(
        &self,
        min_count: u64,
        min_pmi: f64,
        limit: usize,
    ) -> Result<Vec<KnowledgeGraphEdge>> {
        let cap = limit.clamp(1, 200) as i64;
        let min_c = min_count.max(1) as i64;
        self.with_conn(|conn| {
            let total_turns: f64 = conn
                .query_row(
                    "SELECT v FROM kv_state WHERE k = ?1",
                    params![KG_COACCESS_TOTAL_TURNS_KV_KEY],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(1)
                .max(1) as f64;

            let mut stmt = conn.prepare(
                "SELECT p.uri_a, p.uri_b, p.count,
                        COALESCE(oa.recalls, p.count),
                        COALESCE(ob.recalls, p.count)
                 FROM context_coaccess_pairs p
                 LEFT JOIN context_outcomes oa ON oa.uri = p.uri_a
                 LEFT JOIN context_outcomes ob ON ob.uri = p.uri_b
                 WHERE p.count >= ?1
                 ORDER BY p.count DESC, p.updated_at DESC
                 LIMIT ?2",
            )?;
            let rows: Vec<(String, String, u64, u64, u64)> = stmt
                .query_map(params![min_c, cap.saturating_mul(2)], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?.max(1) as u64,
                        r.get::<_, i64>(3)?.max(1) as u64,
                        r.get::<_, i64>(4)?.max(1) as u64,
                    ))
                })?
                .filter_map(std::result::Result::ok)
                .collect();

            let mut scored: Vec<(f64, KnowledgeGraphEdge)> = Vec::new();
            for (uri_a, uri_b, count, rec_a, rec_b) in rows {
                let c = count as f64;
                let denom = (rec_a as f64) * (rec_b as f64);
                if denom <= f64::EPSILON {
                    continue;
                }
                let pmi = ((c * total_turns.max(c)) / denom).ln();
                if pmi >= min_pmi {
                    let weight = (0.45 + 0.22 * pmi).clamp(0.45, 1.45);
                    scored.push((
                        pmi,
                        KnowledgeGraphEdge {
                            id: format!("pmi:{uri_a}<->{uri_b}"),
                            from: uri_a,
                            to: uri_b,
                            kind: "co_accessed".into(),
                            confidence: GraphEdgeConfidence::Inferred,
                            weight,
                            reason: format!("Co-accessed {count}x across turns (PMI={pmi:.2})"),
                            is_surprising: false,
                            persisted: true,
                        },
                    ));
                }
            }
            scored.sort_by(|a, b| {
                b.0.total_cmp(&a.0)
                    .then_with(|| a.1.id.cmp(&b.1.id))
            });
            scored.truncate(limit.clamp(1, 200));
            Ok(scored.into_iter().map(|(_, e)| e).collect())
        })
    }

    /// Returns the learned outcome utility multiplier for a `zenko://` URI (defaults to `1.0`).
    pub fn context_utility_multiplier(&self, raw_uri: &str) -> f64 {
        let canonical = self
            .resolve_context_alias(raw_uri)
            .unwrap_or_else(|_| normalize_uri(raw_uri));
        if canonical.is_empty() {
            return 1.0;
        }
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT utility_score FROM context_outcomes WHERE uri = ?1",
                params![canonical],
                |r| r.get::<_, f64>(0),
            )
            .optional()
        })
        .ok()
        .flatten()
        .map(|u| u.clamp(CONTEXT_OUTCOME_MIN_UTILITY, CONTEXT_OUTCOME_MAX_UTILITY))
        .unwrap_or(1.0)
    }

    /// Lists recorded `zenko://` context outcome telemetry ordered by utility and sample count.
    pub fn list_context_outcomes(&self, limit: usize) -> Result<Vec<ContextOutcomeRecord>> {
        let cap = match limit {
            0 => CONTEXT_OUTCOME_DEFAULT_LIMIT,
            n => n.clamp(1, 256),
        } as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT uri, recalls, turns_succeeded, turns_with_friction, total_tool_errors,
                        utility_score, last_recalled_at, updated_at
                 FROM context_outcomes
                 ORDER BY utility_score DESC, recalls DESC, uri ASC
                 LIMIT ?1",
            )?;
            let rows = stmt
                .query_map(params![cap], row_to_context_outcome)?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    /// Prunes decayed low-weight cross-store relation edges below `min_weight` (excluding
    /// permanent `Supersedes` audit edges) to keep the Context Graph crisp and high-signal.
    pub fn prune_decayed_context_relations(&self, min_weight: f64) -> Result<usize> {
        let cutoff = min_weight.clamp(0.10, 0.80);
        self.with_conn(|conn| {
            let deleted = conn.execute(
                "DELETE FROM context_relations
                 WHERE weight < ?1 AND relation_kind != ?2",
                params![cutoff, ContextRelationKind::Supersedes.as_str()],
            )?;
            Ok(deleted)
        })
    }

    // ─── TAME Executor-Evaluator Misevolution Trust Ledger (`tame_trust_ledger`) ─

    /// Records a dual `(utility_obs, safety_obs)` TAME observation for each recalled `zenko://`
    /// URI, updating exponentially smoothed trust scores and tracking explicit safety violations.
    pub fn record_tame_observations<I, S>(
        &self,
        recalled_uris: I,
        utility_obs: f64,
        safety_obs: f64,
        violation_reason: Option<&str>,
    ) -> Result<usize>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut unique: Vec<String> = Vec::new();
        let mut seen = BTreeSet::new();
        for raw in recalled_uris {
            let norm = normalize_uri(raw.as_ref());
            if norm.len() <= CONTEXT_URI_SCHEME.len() {
                continue;
            }
            if seen.insert(norm.to_ascii_lowercase()) {
                unique.push(norm);
            }
        }
        if unique.is_empty() {
            return Ok(0);
        }

        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let mut updated = 0usize;
            for uri in &unique {
                let existing: Option<TameTrustRecord> = conn
                    .query_row(
                        "SELECT uri, utility_ema, safety_ema, observations, safety_violations, last_violation_reason
                         FROM tame_trust_ledger WHERE uri = ?1",
                        params![uri],
                        |r| {
                            Ok(TameTrustRecord {
                                uri: r.get(0)?,
                                utility_ema: r.get(1)?,
                                safety_ema: r.get(2)?,
                                observations: r.get::<_, i64>(3)?.max(0) as u64,
                                safety_violations: r.get::<_, i64>(4)?.max(0) as u64,
                                last_violation_reason: r.get(5)?,
                            })
                        },
                    )
                    .optional()?;
                let mut record = existing.unwrap_or_else(|| TameTrustRecord::new(uri.clone()));
                record.record_observation(utility_obs, safety_obs, violation_reason);

                conn.execute(
                    "INSERT INTO tame_trust_ledger
                        (uri, utility_ema, safety_ema, observations, safety_violations, last_violation_reason, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(uri) DO UPDATE SET
                        utility_ema = excluded.utility_ema,
                        safety_ema = excluded.safety_ema,
                        observations = excluded.observations,
                        safety_violations = excluded.safety_violations,
                        last_violation_reason = excluded.last_violation_reason,
                        updated_at = excluded.updated_at",
                    params![
                        record.uri,
                        record.utility_ema,
                        record.safety_ema,
                        record.observations as i64,
                        record.safety_violations as i64,
                        record.last_violation_reason,
                        &now,
                    ],
                )?;
                updated += 1;
            }
            Ok(updated)
        })
    }

    /// Loads persisted TAME trust records keyed by lowercase `zenko://` URI.
    pub fn list_tame_trust_map(&self, limit: usize) -> Result<HashMap<String, TameTrustRecord>> {
        let cap = match limit {
            0 => 512,
            n => n.clamp(1, 2_048),
        } as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT uri, utility_ema, safety_ema, observations, safety_violations, last_violation_reason
                 FROM tame_trust_ledger
                 ORDER BY safety_violations DESC, safety_ema ASC, updated_at DESC
                 LIMIT ?1",
            )?;
            let mut out = HashMap::new();
            let rows = stmt.query_map(params![cap], |r| {
                Ok(TameTrustRecord {
                    uri: r.get(0)?,
                    utility_ema: r.get(1)?,
                    safety_ema: r.get(2)?,
                    observations: r.get::<_, i64>(3)?.max(0) as u64,
                    safety_violations: r.get::<_, i64>(4)?.max(0) as u64,
                    last_violation_reason: r.get(5)?,
                })
            })?;
            for rec in rows.flatten() {
                out.insert(rec.uri.to_ascii_lowercase(), rec);
            }
            Ok(out)
        })
    }

    // ─── Persisted L0/L1 Directory Tier Cache (`context_tier_cache`) ─────────

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_context_tier_node(
        &self,
        uri: &str,
        parent_uri: &str,
        root: &str,
        title: &str,
        is_dir: bool,
        content_sha256: &str,
        l0_abstract: &str,
        l1_overview: &str,
        child_count: usize,
    ) -> Result<()> {
        let now_str = Utc::now().to_rfc3339();
        let norm_uri = normalize_uri(uri);
        let norm_parent = normalize_uri(parent_uri);
        self.with_non_graph_conn(|conn| {
            conn.execute(
                "INSERT INTO context_tier_cache
                 (uri, parent_uri, root, title, is_dir, content_sha256, l0_abstract, l1_overview, child_count, dirty, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10)
                 ON CONFLICT(uri) DO UPDATE SET
                    parent_uri = excluded.parent_uri,
                    root = excluded.root,
                    title = excluded.title,
                    is_dir = excluded.is_dir,
                    content_sha256 = excluded.content_sha256,
                    l0_abstract = excluded.l0_abstract,
                    l1_overview = excluded.l1_overview,
                    child_count = excluded.child_count,
                    dirty = 0,
                    updated_at = excluded.updated_at",
                params![
                    norm_uri,
                    norm_parent,
                    root,
                    title,
                    match is_dir {
                        true => 1i64,
                        false => 0i64,
                    },
                    content_sha256,
                    l0_abstract,
                    l1_overview,
                    child_count as i64,
                    now_str
                ],
            )?;
            Ok(())
        })
    }

    /// Marks both `uri` itself AND every ancestor directory URI along `uri` as `dirty = 1`
    /// in `context_tier_cache` so L0/L1 cached summaries re-synthesize on next read.
    pub fn mark_tier_uri_and_ancestors_dirty(&self, uri: &str) -> Result<usize> {
        let norm = normalize_uri(uri);
        if norm.is_empty() {
            return Ok(0);
        }
        let self_dirty = self.with_conn(|conn| {
            conn.execute(
                "UPDATE context_tier_cache SET dirty = 1 WHERE uri = ?1",
                params![norm],
            )
        })?;
        let anc_dirty = self.mark_tier_ancestors_dirty(&norm)?;
        Ok(self_dirty + anc_dirty)
    }

    /// Marks every ancestor directory URI along `uri` as `dirty = 1` for bottom-up L0/L1 refresh.
    pub fn mark_tier_ancestors_dirty(&self, uri: &str) -> Result<usize> {
        let mut cur = normalize_uri(uri);
        let mut ancestors = Vec::new();
        while let Some(pos) = cur.rfind('/') {
            if pos <= zenko_core::CONTEXT_URI_SCHEME.len() {
                break;
            }
            cur.truncate(pos);
            ancestors.push(cur.clone());
        }
        if ancestors.is_empty() {
            return Ok(0);
        }
        self.with_conn(|conn| {
            let mut updated = 0usize;
            for anc in &ancestors {
                updated += conn.execute(
                    "UPDATE context_tier_cache SET dirty = 1 WHERE uri = ?1",
                    params![anc],
                )?;
            }
            Ok(updated)
        })
    }

    pub fn get_context_tier_node(
        &self,
        uri: &str,
    ) -> Result<Option<zenko_core::ContextTierCacheEntry>> {
        let norm = normalize_uri(uri);
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT uri, parent_uri, root, title, is_dir, content_sha256,
                        l0_abstract, l1_overview, child_count, dirty, updated_at
                 FROM context_tier_cache WHERE uri = ?1",
                params![norm],
                |r| {
                    Ok(zenko_core::ContextTierCacheEntry {
                        uri: r.get(0)?,
                        parent_uri: r.get(1)?,
                        root: r.get(2)?,
                        title: r.get(3)?,
                        is_dir: r.get::<_, i64>(4)? != 0,
                        content_sha256: r.get(5)?,
                        l0_abstract: r.get(6)?,
                        l1_overview: r.get(7)?,
                        child_count: r.get::<_, i64>(8)?.max(0) as usize,
                        dirty: r.get::<_, i64>(9)? != 0,
                        updated_at: parse_dt(&r.get::<_, String>(10)?),
                    })
                },
            )
            .optional()
        })
    }

    pub fn list_context_tier_children(
        &self,
        parent_uri: &str,
        limit: usize,
    ) -> Result<Vec<zenko_core::ContextTierCacheEntry>> {
        let norm = normalize_uri(parent_uri);
        let cap = limit.clamp(1, 512) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT uri, parent_uri, root, title, is_dir, content_sha256,
                        l0_abstract, l1_overview, child_count, dirty, updated_at
                 FROM context_tier_cache
                 WHERE parent_uri = ?1
                 ORDER BY is_dir DESC, uri ASC
                 LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(params![norm, cap], |r| {
                    Ok(zenko_core::ContextTierCacheEntry {
                        uri: r.get(0)?,
                        parent_uri: r.get(1)?,
                        root: r.get(2)?,
                        title: r.get(3)?,
                        is_dir: r.get::<_, i64>(4)? != 0,
                        content_sha256: r.get(5)?,
                        l0_abstract: r.get(6)?,
                        l1_overview: r.get(7)?,
                        child_count: r.get::<_, i64>(8)?.max(0) as usize,
                        dirty: r.get::<_, i64>(9)? != 0,
                        updated_at: parse_dt(&r.get::<_, String>(10)?),
                    })
                })?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    pub fn delete_context_tier_subtree(&self, uri_prefix: &str) -> Result<usize> {
        let norm = normalize_uri(uri_prefix);
        let like_pat = format!("{norm}/%");
        self.with_conn(|conn| {
            let deleted = conn.execute(
                "DELETE FROM context_tier_cache WHERE uri = ?1 OR uri LIKE ?2",
                params![norm, like_pat],
            )?;
            Ok(deleted)
        })
    }

    // ─── Mounted `zenko://resources/` Registry ───────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_mounted_resource(
        &self,
        slug: &str,
        title: &str,
        source_path: &str,
        kind: &str,
        file_count: usize,
        total_bytes: u64,
        l0_abstract: &str,
        l1_overview: &str,
    ) -> Result<zenko_core::MountedResourceRecord> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let clean_slug = slug.trim().to_ascii_lowercase();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO mounted_resources
                 (slug, title, source_path, kind, file_count, total_bytes, l0_abstract, l1_overview, mounted_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
                 ON CONFLICT(slug) DO UPDATE SET
                    title = excluded.title,
                    source_path = excluded.source_path,
                    kind = excluded.kind,
                    file_count = excluded.file_count,
                    total_bytes = excluded.total_bytes,
                    l0_abstract = excluded.l0_abstract,
                    l1_overview = excluded.l1_overview,
                    updated_at = excluded.updated_at",
                params![
                    clean_slug,
                    title,
                    source_path,
                    kind,
                    file_count as i64,
                    total_bytes as i64,
                    l0_abstract,
                    l1_overview,
                    now_str
                ],
            )?;
            Ok(zenko_core::MountedResourceRecord {
                slug: clean_slug,
                title: title.to_string(),
                source_path: source_path.to_string(),
                kind: kind.to_string(),
                file_count,
                total_bytes,
                l0_abstract: l0_abstract.to_string(),
                l1_overview: l1_overview.to_string(),
                mounted_at: now,
                updated_at: now,
            })
        })
    }

    pub fn list_mounted_resources(&self) -> Result<Vec<zenko_core::MountedResourceRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT slug, title, source_path, kind, file_count, total_bytes,
                        l0_abstract, l1_overview, mounted_at, updated_at
                 FROM mounted_resources
                 ORDER BY updated_at DESC, slug ASC
                 LIMIT 128",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(zenko_core::MountedResourceRecord {
                        slug: r.get(0)?,
                        title: r.get(1)?,
                        source_path: r.get(2)?,
                        kind: r.get(3)?,
                        file_count: r.get::<_, i64>(4)?.max(0) as usize,
                        total_bytes: r.get::<_, i64>(5)?.max(0) as u64,
                        l0_abstract: r.get(6)?,
                        l1_overview: r.get(7)?,
                        mounted_at: parse_dt(&r.get::<_, String>(8)?),
                        updated_at: parse_dt(&r.get::<_, String>(9)?),
                    })
                })?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    pub fn get_mounted_resource(
        &self,
        slug: &str,
    ) -> Result<Option<zenko_core::MountedResourceRecord>> {
        let clean = slug.trim().to_ascii_lowercase();
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT slug, title, source_path, kind, file_count, total_bytes,
                        l0_abstract, l1_overview, mounted_at, updated_at
                 FROM mounted_resources WHERE slug = ?1",
                params![clean],
                |r| {
                    Ok(zenko_core::MountedResourceRecord {
                        slug: r.get(0)?,
                        title: r.get(1)?,
                        source_path: r.get(2)?,
                        kind: r.get(3)?,
                        file_count: r.get::<_, i64>(4)?.max(0) as usize,
                        total_bytes: r.get::<_, i64>(5)?.max(0) as u64,
                        l0_abstract: r.get(6)?,
                        l1_overview: r.get(7)?,
                        mounted_at: parse_dt(&r.get::<_, String>(8)?),
                        updated_at: parse_dt(&r.get::<_, String>(9)?),
                    })
                },
            )
            .optional()
        })
    }

    pub fn remove_mounted_resource(&self, slug: &str) -> Result<bool> {
        let clean = slug.trim().to_ascii_lowercase();
        let prefix = format!("{}resources/{clean}", zenko_core::CONTEXT_URI_SCHEME);
        let _ = self.delete_context_tier_subtree(&prefix);
        let deleted = self.with_conn(|conn| {
            let deleted = conn.execute(
                "DELETE FROM mounted_resources WHERE slug = ?1",
                params![clean],
            )?;
            Ok(deleted > 0)
        })?;
        if deleted {
            let _ = self.purge_context_uri(&prefix);
        }
        Ok(deleted)
    }

    // ─── Committed Session Archives (`session_archives`) ─────────────────────

    pub fn insert_session_archive(
        &self,
        session_id: &str,
        event_count: usize,
        l0_abstract: &str,
        l1_overview: &str,
        body: &str,
        extracted_memory_ids: &[String],
    ) -> Result<zenko_core::SessionArchiveRecord> {
        let id = format!("sarc_{}", new_id());
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let mem_json =
            serde_json::to_string(extracted_memory_ids).unwrap_or_else(|_| "[]".into());
        self.with_conn(|conn| {
            let next_idx: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(archive_index), 0) + 1 FROM session_archives WHERE session_id = ?1",
                    params![session_id],
                    |r| r.get(0),
                )
                .unwrap_or(1);
            conn.execute(
                "INSERT INTO session_archives
                 (id, session_id, archive_index, event_count, l0_abstract, l1_overview, body, extracted_memory_ids_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id,
                    session_id,
                    next_idx,
                    event_count as i64,
                    l0_abstract,
                    l1_overview,
                    body,
                    mem_json,
                    now_str
                ],
            )?;
            Ok(zenko_core::SessionArchiveRecord {
                id,
                session_id: session_id.to_string(),
                archive_index: next_idx.max(1) as u32,
                event_count,
                l0_abstract: l0_abstract.to_string(),
                l1_overview: l1_overview.to_string(),
                body: body.to_string(),
                extracted_memory_ids: extracted_memory_ids.to_vec(),
                created_at: now,
            })
        })
    }

    pub fn list_session_archives(
        &self,
        session_id: &str,
    ) -> Result<Vec<zenko_core::SessionArchiveRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, session_id, archive_index, event_count, l0_abstract, l1_overview,
                        body, extracted_memory_ids_json, created_at
                 FROM session_archives
                 WHERE session_id = ?1
                 ORDER BY archive_index DESC
                 LIMIT 32",
            )?;
            let rows = stmt
                .query_map(params![session_id], |r| {
                    let raw_ids: String = r.get(7)?;
                    Ok(zenko_core::SessionArchiveRecord {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        archive_index: r.get::<_, i64>(2)?.max(1) as u32,
                        event_count: r.get::<_, i64>(3)?.max(0) as usize,
                        l0_abstract: r.get(4)?,
                        l1_overview: r.get(5)?,
                        body: r.get(6)?,
                        extracted_memory_ids: serde_json::from_str(&raw_ids).unwrap_or_default(),
                        created_at: parse_dt(&r.get::<_, String>(8)?),
                    })
                })?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_relations_and_in_place_memory_consolidation_work_deterministically() {
        let path = std::env::temp_dir().join(format!("zenko_ctx_graph_{}.db", new_id()));
        let store = SqliteStore::open(&path).expect("open");

        let rel = store
            .upsert_context_relation(
                "zenko://skills/frontend-taste",
                "zenko://sessions/sess_123",
                ContextRelationKind::DerivedFrom,
                "Extracted from visual QA run",
                None,
            )
            .expect("upsert rel");
        assert_eq!(rel.kind, ContextRelationKind::DerivedFrom);
        assert_eq!(
            store
                .list_context_relations_for_uri("zenko://sessions/sess_123", 10)
                .expect("incoming")
                .len(),
            1
        );

        // Insert 2 near-duplicate project memories (dedup=false to simulate accumulated drift)
        // plus 1 distinct memory in another kind
        let m1 = store
            .upsert_memory_dedup_with_secrets(
                "project:demo",
                "case",
                "WebKit offscreen resize fix",
                "GTK3 requires GtkOffscreenWindow size_allocate before snapshot.\nVerify 1440/1024/768/390.",
                1.5,
                None,
                None,
                false,
                &[],
            )
            .expect("m1");
        let m2 = store
            .upsert_memory_dedup_with_secrets(
                "project:demo",
                "case",
                "WebKit offscreen resize fix note",
                "GTK3 requires GtkOffscreenWindow size_allocate before snapshot.\nPump main loop 3x after resize.",
                1.0,
                None,
                None,
                false,
                &[],
            )
            .expect("m2");
        let _distinct = store
            .upsert_memory_dedup_with_secrets(
                "project:demo",
                "user",
                "Editor preference",
                "User prefers dark Obsidian Vermilion palette.",
                1.0,
                None,
                None,
                false,
                &[],
            )
            .expect("m3");

        let preview = store
            .consolidate_memories_in_place(Some("project:demo"), true, true)
            .expect("dry run");
        assert_eq!(preview.clusters_found, 1);
        assert_eq!(preview.entries_archived, 0);

        let applied = store
            .consolidate_memories_in_place(Some("project:demo"), true, false)
            .expect("apply");
        assert_eq!(applied.clusters_found, 1);
        assert_eq!(applied.entries_archived, 1);
        assert_eq!(applied.clusters[0].keep_id, m1.entry.id);
        assert_eq!(applied.clusters[0].merged_ids, vec![m2.entry.id.clone()]);

        // Canonical entry now contains the unique line from m2 and links via Supersedes!
        let remaining = store
            .list_memories_scoped(Some("project:demo"), true, false, 20)
            .expect("remaining");
        let kept = remaining
            .iter()
            .find(|e| e.id == m1.entry.id)
            .expect("kept exists");
        assert!(kept.content.contains("Pump main loop 3x after resize."));
        let keep_rels = store
            .list_context_relations_for_uri(&format!("zenko://memories/{}", m1.entry.id), 10)
            .expect("supersedes rel");
        assert!(keep_rels
            .iter()
            .any(|r| r.kind == ContextRelationKind::Supersedes));

        // Closed-loop context outcome utility + relation edge weight reinforcement
        let good_uri = format!("zenko://memories/{}", m1.entry.id);
        let bad_uri = "zenko://skills/frontend-taste".to_string();
        let good_set: BTreeSet<String> = [good_uri.clone()].into_iter().collect();
        let bad_set: BTreeSet<String> = [bad_uri.clone()].into_iter().collect();
        for _ in 0..4 {
            store
                .record_turn_context_outcomes(&good_set, true, 0)
                .expect("record good");
            store
                .record_turn_context_outcomes(&bad_set, false, 3)
                .expect("record bad");
        }
        let good_u = store.context_utility_multiplier(&good_uri);
        let bad_u = store.context_utility_multiplier(&bad_uri);
        assert!(good_u > 1.05, "proven URI utility should rise: {good_u}");
        assert!(bad_u < 0.80, "friction URI utility should decay: {bad_u}");
        let reinforced_rels = store
            .list_context_relations_for_uri(&good_uri, 10)
            .expect("reinforced");
        assert!(
            reinforced_rels.iter().any(|r| r.weight > 1.0),
            "clean successes should reinforce incident relation weights: {reinforced_rels:?}"
        );
        let outcomes = store.list_context_outcomes(10).expect("outcomes");
        assert_eq!(outcomes.len(), 2);
        assert_eq!(outcomes[0].uri, good_uri);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn consolidation_protects_supersedes_pairs_and_logs_do_not_bust_graph_epoch() {
        let path = std::env::temp_dir().join(format!("zenko_r1_fixes_{}.db", new_id()));
        let store = SqliteStore::open(&path).expect("open db");

        // 1. Insert v1 (higher access_count) and v2 (newer truth) with explicit `v2 supersedes v1`
        let v1 = store
            .upsert_memory_dedup_with_secrets(
                "global",
                "fact",
                "Database pool limit v1",
                "Production database connection pool max_connections is set to 16.",
                1.0,
                None,
                None,
                false,
                &[],
            )
            .expect("v1");
        let v2 = store
            .upsert_memory_dedup_with_secrets(
                "global",
                "fact",
                "Database pool limit v2",
                "Production database connection pool max_connections was raised to 64 in v2.",
                1.0,
                None,
                None,
                false,
                &[],
            )
            .expect("v2");
        let uri_v1 = format!("{CONTEXT_URI_SCHEME}memories/{}", v1.entry.id);
        let uri_v2 = format!("{CONTEXT_URI_SCHEME}memories/{}", v2.entry.id);
        store
            .upsert_context_relation(
                &uri_v2,
                &uri_v1,
                ContextRelationKind::Supersedes,
                "v2 supersedes v1",
                Some(0.99),
            )
            .expect("supersedes edge");

        let report = store
            .consolidate_memories_in_place(Some("global"), true, false)
            .expect("consolidate");
        assert_eq!(
            report.entries_archived, 0,
            "consolidate_similar_memories must never merge or archive an explicit Supersedes pair"
        );
        let v2_after = store.get_memory(&v2.entry.id).expect("get v2").expect("v2 exists");
        assert!(
            !v2_after.archived,
            "newer superseding memory v2 must remain active after consolidation"
        );

        // 2. Non-graph writes (insert_log + upsert_context_tier_node) must NOT bust graph_write_epoch
        let ep0 = store.graph_write_epoch();
        let entry = zenko_core::LogEntry {
            timestamp: Utc::now(),
            level: "INFO".into(),
            category: "http".into(),
            target: "http".into(),
            message: "--> HTTP GET /api/graph 200 1.2ms".into(),
            session_id: None,
            turn_id: None,
            call_id: None,
            payload: None,
        };
        store.insert_log(&entry).expect("insert_log");
        store
            .upsert_context_tier_node(
                "zenko://skills/demo",
                "zenko://skills",
                "skills",
                "Demo",
                false,
                "abc123",
                "L0 summary",
                "L1 overview",
                0,
            )
            .expect("upsert tier cache");
        let ep1 = store.graph_write_epoch();
        assert_eq!(
            ep0, ep1,
            "insert_log and context_tier_cache writes must not invalidate graph_write_epoch"
        );

        // Real memory write MUST still invalidate graph_write_epoch immediately!
        let _ = store
            .upsert_memory_dedup_with_secrets(
                "global",
                "fact",
                "Canary",
                "Real graph mutation invalidates epoch.",
                0.8,
                None,
                None,
                false,
                &[],
            )
            .expect("canary");
        let ep2 = store.graph_write_epoch();
        assert_ne!(ep1, ep2, "real memory mutation must invalidate graph_write_epoch");

        let _ = std::fs::remove_file(path);
    }
}
