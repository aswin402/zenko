//! SQLite cross-store Context Relation Graph (`context_relations`) and deterministic
//! in-place Memory Consolidation (Union-Find over SimHash64 + shingle Jaccard clustering).
//! Pure Rust, zero regex, zero LLM cost, zero `.unwrap()`.

use super::{SqliteStore, parse_dt};
use crate::algorithms::{compute_simhash64, hamming_distance, shingle_jaccard};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use zenko_core::{
    CONTEXT_ALIAS_DEFAULT_LIMIT, CONTEXT_ALIAS_MAX_HOPS, CONTEXT_ID_PREFIX,
    CONTEXT_OUTCOME_DEFAULT_LIMIT, CONTEXT_OUTCOME_MAX_UTILITY, CONTEXT_OUTCOME_MIN_SAMPLES,
    CONTEXT_OUTCOME_MIN_UTILITY, CONTEXT_RELATION_EDGE_MAX_WEIGHT,
    CONTEXT_RELATION_EDGE_MIN_WEIGHT, CONTEXT_RELATION_EDGE_REINFORCE_STEP,
    CONTEXT_RELATION_MAX_PER_URI, CONTEXT_URI_SCHEME, ContextAlias, ContextOutcomeRecord,
    ContextRelation, ContextRelationKind, MEMORY_CONSOLIDATE_JACCARD_THRESHOLD,
    MEMORY_CONSOLIDATE_MAX_CLUSTERS, MEMORY_CONSOLIDATE_MAX_SCAN,
    MEMORY_CONSOLIDATE_SIMHASH_MAX_HAMMING, MemoryConsolidationCluster,
    MemoryConsolidationReport, MemoryEntry, Result, SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD,
    ZenkoError, new_id,
};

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
        if from.is_empty() || to.is_empty() {
            return Err(ZenkoError::Tool(
                "context relation requires non-empty `from_uri` and `to_uri`".into(),
            ));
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
        let from = normalize_uri(from_uri);
        let to = normalize_uri(to_uri);
        self.with_conn(|conn| {
            let changed = match kind {
                Some(k) => conn.execute(
                    "DELETE FROM context_relations WHERE from_uri = ?1 AND to_uri = ?2 AND relation_kind = ?3",
                    params![from, to, k.as_str()],
                )?,
                None => conn.execute(
                    "DELETE FROM context_relations WHERE from_uri = ?1 AND to_uri = ?2",
                    params![from, to],
                )?,
            };
            Ok(changed > 0)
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

    pub fn list_recent_context_relations(&self, limit: usize) -> Result<Vec<ContextRelation>> {
        let cap = limit.clamp(1, 100) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 ORDER BY created_at DESC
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
        let mut entries_merged = 0usize;
        let mut entries_archived = 0usize;

        for ((scope, kind), group) in buckets {
            if group.len() < 2 {
                continue;
            }
            let n = group.len();
            let texts: Vec<String> = group
                .iter()
                .map(|m| format!("{} {}", m.title, m.content))
                .collect();
            let hashes: Vec<u64> = texts.iter().map(|t| compute_simhash64(t)).collect();

            let mut dsu = DisjointSet::new(n);
            for i in 0..n {
                for j in (i + 1)..n {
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
                // Pick canonical survivor: highest salience -> most accessed -> longest content
                indices.sort_by(|&a, &b| {
                    group[b]
                        .salience
                        .total_cmp(&group[a].salience)
                        .then_with(|| group[b].access_count.cmp(&group[a].access_count))
                        .then_with(|| group[b].content.len().cmp(&group[a].content.len()))
                });
                let keep = &group[indices[0]];
                let siblings: Vec<&MemoryEntry> = indices[1..].iter().map(|&idx| &group[idx]).collect();
                let sibling_bodies: Vec<&str> = siblings.iter().map(|s| s.content.as_str()).collect();
                let (merged_body, lines_added) =
                    merge_unique_content_lines(&keep.content, &sibling_bodies);
                let merged_ids: Vec<String> = siblings.iter().map(|s| s.id.clone()).collect();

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
            Ok(updated)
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
}
