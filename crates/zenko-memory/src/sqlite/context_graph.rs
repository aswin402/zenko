//! SQLite cross-store Context Relation Graph (`context_relations`) and deterministic
//! in-place Memory Consolidation (Union-Find over SimHash64 + shingle Jaccard clustering).
//! Pure Rust, zero regex, zero LLM cost, zero `.unwrap()`.

use super::{SqliteStore, parse_dt};
use crate::algorithms::{compute_simhash64, hamming_distance, shingle_jaccard};
use chrono::Utc;
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{
    CONTEXT_RELATION_MAX_PER_URI, CONTEXT_URI_SCHEME, ContextRelation, ContextRelationKind,
    MEMORY_CONSOLIDATE_JACCARD_THRESHOLD, MEMORY_CONSOLIDATE_MAX_CLUSTERS,
    MEMORY_CONSOLIDATE_MAX_SCAN, MEMORY_CONSOLIDATE_SIMHASH_MAX_HAMMING, MemoryConsolidationCluster,
    MemoryConsolidationReport, MemoryEntry, Result, ZenkoError, new_id,
};

fn normalize_uri(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_string()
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
    /// `zenko://sessions/s1` with `DerivedFrom`). Rejects empty or self-loop edges.
    pub fn upsert_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: ContextRelationKind,
        reason: &str,
        weight: Option<f64>,
    ) -> Result<ContextRelation> {
        let from = normalize_uri(from_uri);
        let to = normalize_uri(to_uri);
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

        self.with_conn(|conn| {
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

    /// Lists both outgoing and incoming cross-store relations touching `uri`.
    pub fn list_context_relations_for_uri(
        &self,
        uri: &str,
        limit: usize,
    ) -> Result<Vec<ContextRelation>> {
        let norm = normalize_uri(uri);
        let cap = limit.clamp(1, CONTEXT_RELATION_MAX_PER_URI) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, from_uri, to_uri, relation_kind, reason, weight, created_at
                 FROM context_relations
                 WHERE from_uri = ?1 OR to_uri = ?1
                 ORDER BY weight DESC, created_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(params![norm, cap], row_to_relation)?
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

        let _ = std::fs::remove_file(path);
    }
}
