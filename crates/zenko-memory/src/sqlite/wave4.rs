//! Wave 4 SQLite Persistence: `PoEM` Execution Receipts, `Supermemory` Living Memory Transitions
//! (`Extends`, `Derives`, Soft-Forget, `immutable` Lock), and Verified `FaqRegistry`.

use super::*;
use crate::query_intelligence::{is_faq_candidate_hit, is_faq_direct_hit, score_faq_candidate};
use zenko_core::{
    ContextRelationKind, ExecutionReceipt, FAQ_MAX_VARIANTS, FaqEntry, FaqMatchHit,
    POEM_MAX_RECEIPTS_RETAINED, POEM_RECEIPT_MAX_AGE_SECS, SUPERMEMORY_DERIVE_BELIEF_DISCOUNT,
    issue_poem_execution_receipt, verify_poem_execution_receipt,
};

const POEM_SIGNING_KEY_KV: &str = "poem_hmac_signing_key_v1";

fn memory_uri(id: &str) -> String {
    format!("{CONTEXT_URI_SCHEME}memories/{id}")
}

impl SqliteStore {
    // ─── `PoEM` Cryptographic Execution Receipts ─────────────────────────────

    /// Returns (or deterministically initializes) the local 32-byte HMAC-SHA256 signing key
    /// persisted in `kv_state` so `PoEM` receipts survive daemon restarts without requiring
    /// an external vault secret.
    pub fn poem_signing_key(&self) -> Result<Vec<u8>> {
        if let Some(existing) = self.get_kv(POEM_SIGNING_KEY_KV)? {
            let trimmed = existing.trim();
            if trimmed.len() >= 32 {
                return Ok(trimmed.as_bytes().to_vec());
            }
        }
        let generated = format!("{}{}", new_id(), new_id());
        self.set_kv(POEM_SIGNING_KEY_KV, &generated)?;
        Ok(generated.into_bytes())
    }

    /// Issues and persists a signed `PoEM` receipt for a verified exit-0 tool/test run.
    pub fn issue_and_store_execution_receipt(
        &self,
        session_id: &str,
        tool_name: &str,
        command_summary: &str,
        output_body: &str,
        exit_code: i32,
    ) -> Result<ExecutionReceipt> {
        let key = self.poem_signing_key()?;
        let receipt = issue_poem_execution_receipt(
            &key,
            session_id,
            tool_name,
            command_summary,
            output_body,
            exit_code,
        );
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO execution_receipts
                 (id, session_id, tool_name, command_summary, command_sha256, output_sha256, exit_code, mac_hex, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    receipt.id,
                    receipt.session_id,
                    receipt.tool_name,
                    receipt.command_summary,
                    receipt.command_sha256,
                    receipt.output_sha256,
                    receipt.exit_code,
                    receipt.mac_hex,
                    receipt.created_at.to_rfc3339(),
                ],
            )?;
            // Bounded retention pruning (zero unbounded table growth)
            let _ = conn.execute(
                "DELETE FROM execution_receipts
                 WHERE id NOT IN (
                     SELECT id FROM execution_receipts ORDER BY created_at DESC LIMIT ?1
                 )",
                params![POEM_MAX_RECEIPTS_RETAINED as i64],
            );
            Ok(())
        })?;
        Ok(receipt)
    }

    /// Loads and cryptographically verifies a stored `PoEM` receipt ID (exit_code == 0,
    /// valid constant-time HMAC, and within max receipt age).
    pub fn verify_execution_receipt_id(&self, receipt_id: &str) -> Result<Option<ExecutionReceipt>> {
        let trimmed = receipt_id.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let maybe = self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, session_id, tool_name, command_summary, command_sha256, output_sha256, exit_code, mac_hex, created_at
                 FROM execution_receipts WHERE id = ?1",
                params![trimmed],
                |r| {
                    Ok(ExecutionReceipt {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        tool_name: r.get(2)?,
                        command_summary: r.get(3)?,
                        command_sha256: r.get(4)?,
                        output_sha256: r.get(5)?,
                        exit_code: r.get(6)?,
                        mac_hex: r.get(7)?,
                        created_at: parse_dt(&r.get::<_, String>(8)?),
                    })
                },
            )
            .optional()
        })?;
        let Some(receipt) = maybe else {
            return Ok(None);
        };
        let age = (Utc::now() - receipt.created_at).num_seconds();
        if age > POEM_RECEIPT_MAX_AGE_SECS {
            return Ok(None);
        }
        let key = self.poem_signing_key()?;
        match verify_poem_execution_receipt(&key, &receipt) {
            true => Ok(Some(receipt)),
            false => Ok(None),
        }
    }

    pub fn list_recent_execution_receipts(
        &self,
        session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ExecutionReceipt>> {
        let cap = limit.clamp(1, 64) as i64;
        self.with_conn(|conn| match session_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(sid) => {
                let mut stmt = conn.prepare(
                    "SELECT id, session_id, tool_name, command_summary, command_sha256, output_sha256, exit_code, mac_hex, created_at
                     FROM execution_receipts
                     WHERE session_id = ?1
                     ORDER BY created_at DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![sid, cap], |r| {
                    Ok(ExecutionReceipt {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        tool_name: r.get(2)?,
                        command_summary: r.get(3)?,
                        command_sha256: r.get(4)?,
                        output_sha256: r.get(5)?,
                        exit_code: r.get(6)?,
                        mac_hex: r.get(7)?,
                        created_at: parse_dt(&r.get::<_, String>(8)?),
                    })
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, session_id, tool_name, command_summary, command_sha256, output_sha256, exit_code, mac_hex, created_at
                     FROM execution_receipts
                     ORDER BY created_at DESC LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![cap], |r| {
                    Ok(ExecutionReceipt {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        tool_name: r.get(2)?,
                        command_summary: r.get(3)?,
                        command_sha256: r.get(4)?,
                        output_sha256: r.get(5)?,
                        exit_code: r.get(6)?,
                        mac_hex: r.get(7)?,
                        created_at: parse_dt(&r.get::<_, String>(8)?),
                    })
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
        })
    }

    // ─── `Supermemory` Living Memory Transitions (`immutable`, `Extends`, `Derives`, Soft-Forget)

    pub fn set_memory_immutable(&self, id: &str, immutable: bool) -> Result<bool> {
        let now_str = Utc::now().to_rfc3339();
        let changed = self.with_conn(|conn| {
            conn.execute(
                "UPDATE memory_entries SET immutable = ?1, updated_at = ?2 WHERE id = ?3",
                params![if immutable { 1 } else { 0 }, now_str, id],
            )
        })?;
        if changed > 0 {
            self.bump_memory_revision();
        }
        Ok(changed > 0)
    }

    /// Non-destructive `Supermemory` enrichment (`ContextRelationKind::Extends`):
    /// creates a linked extension memory without superseding or mutating the target memory.
    pub fn extend_memory(
        &self,
        target_id: &str,
        title: Option<&str>,
        extension_content: &str,
        salience: f64,
        known_secrets: &[String],
    ) -> Result<MemoryEntry> {
        let target = self
            .get_memory(target_id)?
            .ok_or_else(|| ZenkoError::Storage(format!("target memory `{target_id}` not found")))?;
        let ext_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("{} (Extension)", target.title));
        let res = self.upsert_memory_dedup_with_secrets(
            &target.scope,
            &target.kind,
            &ext_title,
            extension_content,
            salience.clamp(0.1, 3.0),
            None,
            None,
            false,
            known_secrets,
        )?;
        let _ = self.upsert_context_relation(
            &memory_uri(&res.entry.id),
            &memory_uri(&target.id),
            ContextRelationKind::Extends,
            "non-destructive memory extension",
            None,
        );
        Ok(res.entry)
    }

    /// Inferred secondary conclusion (`ContextRelationKind::Derives`) with conservative
    /// Subjective Logic provenance discounting (`derived_belief <= min_source_belief * 0.92`)
    /// so inferred conclusions never outrank primary verified evidence.
    pub fn derive_memory(
        &self,
        source_ids: &[String],
        scope: &str,
        title: &str,
        content: &str,
        salience: f64,
        known_secrets: &[String],
    ) -> Result<MemoryEntry> {
        let mut sources = Vec::new();
        for sid in source_ids {
            if let Some(entry) = self.get_memory(sid.trim())? {
                sources.push(entry);
            }
        }
        if sources.is_empty() {
            return Err(ZenkoError::Storage(
                "derive_memory requires at least one valid source_id".into(),
            ));
        }
        let min_belief = sources
            .iter()
            .map(|s| s.belief)
            .fold(1.0_f64, f64::min);
        let derived_belief = (min_belief * SUPERMEMORY_DERIVE_BELIEF_DISCOUNT).clamp(0.10, 0.90);
        let derived_uncertainty = (1.0 - derived_belief).clamp(0.10, 0.90);
        let resolved_scope = match scope.trim().is_empty() {
            true => sources[0].scope.as_str(),
            false => scope.trim(),
        };
        let res = self.upsert_memory_dedup_with_secrets(
            resolved_scope,
            "lesson",
            title,
            content,
            salience.clamp(0.1, 3.0),
            None,
            None,
            false,
            known_secrets,
        )?;
        let _ = self.with_conn(|conn| {
            conn.execute(
                "UPDATE memory_entries SET belief = ?1, uncertainty = ?2 WHERE id = ?3",
                params![derived_belief, derived_uncertainty, res.entry.id],
            )
        });
        let derived_uri = memory_uri(&res.entry.id);
        for src in &sources {
            let _ = self.upsert_context_relation(
                &derived_uri,
                &memory_uri(&src.id),
                ContextRelationKind::Derives,
                "provenance-discounted inference",
                None,
            );
        }
        self.bump_memory_revision();
        let mut entry = res.entry;
        entry.belief = derived_belief;
        entry.uncertainty = derived_uncertainty;
        Ok(entry)
    }

    /// Auditable soft-forget: hides memory from active retrieval while preserving full audit trail
    /// and allowing `unforget_memory`. Refuses to forget `immutable` locked invariants.
    pub fn soft_forget_memory(
        &self,
        id: &str,
        reason: Option<&str>,
        forget_after: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        let Some(existing) = self.get_memory(id)? else {
            return Ok(false);
        };
        if existing.immutable {
            return Err(ZenkoError::Storage(format!(
                "memory `{id}` is locked `immutable` — unlock it before forgetting"
            )));
        }
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let reason_str = reason
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(String::from);
        let (forgotten_at_str, forget_after_str) = match forget_after {
            Some(future) if future > now => (None, Some(future.to_rfc3339())),
            Some(past_or_now) => (Some(now_str.clone()), Some(past_or_now.to_rfc3339())),
            None => (Some(now_str.clone()), None),
        };
        let changed = self.with_conn(|conn| {
            conn.execute(
                "UPDATE memory_entries
                 SET forgotten_at = ?1, forget_after = ?2, forget_reason = ?3, updated_at = ?4
                 WHERE id = ?5",
                params![forgotten_at_str, forget_after_str, reason_str, now_str, id],
            )
        })?;
        if changed > 0 {
            self.bump_memory_revision();
            if forgotten_at_str.is_some() {
                let uri = memory_uri(id);
                let _ = self.invalidate_context_uri_caches(&uri);
            }
        }
        Ok(changed > 0)
    }

    /// Restores a previously soft-forgotten memory entry back into active retrieval.
    pub fn unforget_memory(&self, id: &str) -> Result<bool> {
        let now_str = Utc::now().to_rfc3339();
        let changed = self.with_conn(|conn| {
            conn.execute(
                "UPDATE memory_entries
                 SET forgotten_at = NULL, forget_after = NULL, forget_reason = NULL, updated_at = ?1
                 WHERE id = ?2",
                params![now_str, id],
            )
        })?;
        if changed > 0 {
            self.bump_memory_revision();
            let uri = memory_uri(id);
            let _ = self.invalidate_context_uri_caches(&uri);
        }
        Ok(changed > 0)
    }

    pub fn list_memories_for_profile(
        &self,
        project_scope: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>> {
        let cap = limit.clamp(1, 500) as i64;
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| match project_scope.map(str::trim).filter(|s| !s.is_empty()) {
            Some(ps) => {
                let sql = format!(
                    "SELECT {MEMORY_SELECT_COLS}
                     FROM memory_entries
                     WHERE archived = 0
                       AND kind != ?1
                       AND forgotten_at IS NULL
                       AND (forget_after IS NULL OR forget_after > ?2)
                       AND (scope = ?3 OR scope = ?4)
                     ORDER BY immutable DESC, COALESCE(updated_at, created_at) DESC
                     LIMIT ?5"
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map(
                    params![
                        MEMORY_KIND_SUPPRESSION_TOMBSTONE,
                        now_str,
                        ps,
                        MEMORY_SCOPE_GLOBAL,
                        cap
                    ],
                    row_to_memory,
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
            None => {
                let sql = format!(
                    "SELECT {MEMORY_SELECT_COLS}
                     FROM memory_entries
                     WHERE archived = 0
                       AND kind != ?1
                       AND forgotten_at IS NULL
                       AND (forget_after IS NULL OR forget_after > ?2)
                     ORDER BY immutable DESC, COALESCE(updated_at, created_at) DESC
                     LIMIT ?3"
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map(
                    params![MEMORY_KIND_SUPPRESSION_TOMBSTONE, now_str, cap],
                    row_to_memory,
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
        })
    }

    // ─── `QAnything` Verified `FaqRegistry` ──────────────────────────────────

    pub fn upsert_faq(
        &self,
        scope: &str,
        question: &str,
        variants: &[String],
        answer: &str,
        verified: bool,
        known_secrets: &[String],
    ) -> Result<FaqEntry> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let norm_scope = match scope.trim().is_empty() {
            true => MEMORY_SCOPE_GLOBAL.to_string(),
            false => scope.trim().to_string(),
        };
        let clean_q = sanitize_memory_text_with_secrets(question.trim(), known_secrets);
        let clean_a = sanitize_memory_text_with_secrets(answer.trim(), known_secrets);
        if clean_q.is_empty() || clean_a.is_empty() {
            return Err(ZenkoError::Storage(
                "FAQ question and answer must be non-empty".into(),
            ));
        }
        let clean_variants: Vec<String> = variants
            .iter()
            .map(|v| sanitize_memory_text_with_secrets(v.trim(), known_secrets))
            .filter(|v| !v.is_empty())
            .take(FAQ_MAX_VARIANTS)
            .collect();
        let variants_json =
            serde_json::to_string(&clean_variants).unwrap_or_else(|_| "[]".to_string());

        // Idempotent upsert by normalized (scope, lower(question))
        let existing_id: Option<String> = self.with_conn(|conn| {
            conn.query_row(
                "SELECT id FROM memory_faqs WHERE scope = ?1 AND lower(question) = lower(?2) LIMIT 1",
                params![norm_scope, clean_q],
                |r| r.get(0),
            )
            .optional()
        })?;

        let id = existing_id.unwrap_or_else(new_id);
        let created_at = self.with_conn(|conn| {
            let prev_created: Option<String> = conn
                .query_row(
                    "SELECT created_at FROM memory_faqs WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()?;
            let c_str = prev_created.unwrap_or_else(|| now_str.clone());
            conn.execute(
                "INSERT INTO memory_faqs (id, scope, question, variants_json, answer, verified, hit_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   question = excluded.question,
                   variants_json = excluded.variants_json,
                   answer = excluded.answer,
                   verified = excluded.verified,
                   updated_at = excluded.updated_at",
                params![
                    id,
                    norm_scope,
                    clean_q,
                    variants_json,
                    clean_a,
                    if verified { 1 } else { 0 },
                    c_str,
                    now_str,
                ],
            )?;
            Ok(parse_dt(&c_str))
        })?;

        Ok(FaqEntry {
            id,
            scope: norm_scope,
            question: clean_q,
            variants: clean_variants,
            answer: clean_a,
            verified,
            hit_count: 0,
            created_at,
            updated_at: now,
        })
    }

    pub fn delete_faq(&self, id: &str) -> Result<bool> {
        let changed = self.with_conn(|conn| {
            conn.execute("DELETE FROM memory_faqs WHERE id = ?1", params![id.trim()])
        })?;
        Ok(changed > 0)
    }

    pub fn list_faqs(&self, project_scope: Option<&str>, limit: usize) -> Result<Vec<FaqEntry>> {
        let cap = limit.clamp(1, 200) as i64;
        self.with_conn(|conn| match project_scope.map(str::trim).filter(|s| !s.is_empty()) {
            Some(ps) => {
                let mut stmt = conn.prepare(
                    "SELECT id, scope, question, variants_json, answer, verified, hit_count, created_at, updated_at
                     FROM memory_faqs
                     WHERE scope = ?1 OR scope = ?2
                     ORDER BY verified DESC, hit_count DESC, updated_at DESC
                     LIMIT ?3",
                )?;
                let rows = stmt.query_map(params![ps, MEMORY_SCOPE_GLOBAL, cap], row_to_faq)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, scope, question, variants_json, answer, verified, hit_count, created_at, updated_at
                     FROM memory_faqs
                     ORDER BY verified DESC, hit_count DESC, updated_at DESC
                     LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![cap], row_to_faq)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
        })
    }

    /// Sub-millisecond direct-hit FAQ matching with numeric conflict guard.
    pub fn match_faq(
        &self,
        query: &str,
        project_scope: Option<&str>,
        limit: usize,
    ) -> Result<Vec<FaqMatchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let faqs = self.list_faqs(project_scope, 200)?;
        let mut hits: Vec<FaqMatchHit> = Vec::new();
        for faq in faqs {
            let raw = score_faq_candidate(trimmed, &faq.question, &faq.variants);
            if !is_faq_candidate_hit(raw) {
                continue;
            }
            let scope_bonus = match project_scope {
                Some(ps) if faq.scope == ps => 0.03,
                _ => 0.0,
            };
            let score = (raw + scope_bonus).clamp(0.0, 1.0);
            let direct_hit = faq.verified && is_faq_direct_hit(raw);
            hits.push(FaqMatchHit {
                entry: faq,
                score,
                direct_hit,
            });
        }
        hits.sort_by(|a, b| {
            b.direct_hit
                .cmp(&a.direct_hit)
                .then_with(|| {
                    b.score
                        .partial_cmp(&a.score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        hits.truncate(limit.clamp(1, 20));
        if let Some(top) = hits.first()
            && top.direct_hit
        {
            let _ = self.with_conn(|conn| {
                conn.execute(
                    "UPDATE memory_faqs SET hit_count = hit_count + 1 WHERE id = ?1",
                    params![top.entry.id],
                )
            });
        }
        Ok(hits)
    }
}

fn row_to_faq(r: &rusqlite::Row<'_>) -> rusqlite::Result<FaqEntry> {
    let variants_raw: String = r.get(3)?;
    let variants: Vec<String> = serde_json::from_str(&variants_raw).unwrap_or_default();
    Ok(FaqEntry {
        id: r.get(0)?,
        scope: r.get(1)?,
        question: r.get(2)?,
        variants,
        answer: r.get(4)?,
        verified: r.get::<_, i64>(5)? != 0,
        hit_count: r.get::<_, i64>(6)?.max(0) as u64,
        created_at: parse_dt(&r.get::<_, String>(7)?),
        updated_at: parse_dt(&r.get::<_, String>(8)?),
    })
}
