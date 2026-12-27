use super::*;

fn active_vector_model_tag(model: Option<&Model2VecModel>) -> String {
    match model {
        Some(m) => format!("m2v4:{}", m.model_name()),
        None => MEMORY_VECTOR_LEXICAL_MODEL_TAG.to_string(),
    }
}

fn encode_memory_vector(
    codec: &TurboQuantCodec,
    model: Option<&Model2VecModel>,
    text: &str,
) -> (TurboQuantVector, String) {
    let tag = active_vector_model_tag(model);
    let vec = match model {
        Some(m) => match m.embed_f32(text) {
            Some(emb) => codec.encode(&emb),
            None => codec.encode(&[]),
        },
        None => codec.encode_text(text),
    };
    (vec, tag)
}

fn prepare_memory_query(
    codec: &TurboQuantCodec,
    model: Option<&Model2VecModel>,
    query: &str,
) -> (PreparedTurboQuery, String) {
    let tag = active_vector_model_tag(model);
    let prepared = match model {
        Some(m) => match m.embed_f32(query) {
            Some(emb) => codec.prepare_query(&emb),
            None => codec.prepare_query(&[]),
        },
        None => codec.prepare_text_query(query),
    };
    (prepared, tag)
}

fn normalize_structured_claim_key(raw: &str, fallback_predicate: &str, scope: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("::") {
        let parts: Vec<String> = trimmed
            .split("::")
            .map(|seg| {
                seg.trim()
                    .to_ascii_lowercase()
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>()
                    .join("_")
            })
            .filter(|seg| !seg.is_empty())
            .collect();
        return match parts.len() {
            0 => None,
            1 => canonical_claim_key(&parts[0], fallback_predicate, scope),
            2 => canonical_claim_key(&parts[0], &parts[1], scope),
            _ => Some(parts.join("::")),
        };
    }
    canonical_claim_key(trimmed, fallback_predicate, scope)
}

/// Additive line-preserving merge used by category policies (`Profile`, `Entity`, `Case`, `Pattern`):
/// retains all existing lines and appends genuinely new non-duplicate lines (`shingle_jaccard < 0.80`)
/// so shorter follow-up details are never silently dropped.
fn merge_non_duplicate_lines(existing: &str, incoming: &str) -> String {
    let base = existing.trim();
    let inc = incoming.trim();
    if base.is_empty() {
        return inc.to_string();
    }
    if inc.is_empty() {
        return base.to_string();
    }
    let existing_lines: Vec<&str> = base
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut additions = Vec::new();
    for raw in inc.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let dup = existing_lines.iter().any(|old| {
            old.eq_ignore_ascii_case(line) || shingle_jaccard(old, line) >= 0.80
        });
        if !dup {
            additions.push(line);
        }
    }
    match additions.is_empty() {
        true => match inc.len() > base.len() {
            true => inc.to_string(),
            false => base.to_string(),
        },
        false => format!("{base}\n{}", additions.join("\n")),
    }
}

impl SqliteStore {
    // ─── Episodic Memory (Scoped FTS5 + SimHash/Jaccard Dedup + RRF Hybrid) ────

    pub fn add_memory(
        &self,
        scope: &str,
        kind: &str,
        title: &str,
        content: &str,
        salience: f64,
    ) -> Result<MemoryEntry> {
        let res = self.upsert_memory_dedup(scope, kind, title, content, salience, None, None, true)?;
        Ok(res.entry)
    }

    /// Inserts a sanitized, SimHash-indexed memory entry — or merges into an existing near-duplicate
    /// in the same scope when `dedup_enabled` and `shingle_jaccard >= MEMORY_DEDUP_JACCARD_THRESHOLD`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_memory_dedup(
        &self,
        scope: &str,
        kind: &str,
        title: &str,
        content: &str,
        salience: f64,
        source_session_id: Option<&str>,
        source_event_id: Option<&str>,
        dedup_enabled: bool,
    ) -> Result<MemoryUpsertResult> {
        self.upsert_memory_dedup_with_secrets(
            scope,
            kind,
            title,
            content,
            salience,
            source_session_id,
            source_event_id,
            dedup_enabled,
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_memory_dedup_with_secrets(
        &self,
        scope: &str,
        kind: &str,
        title: &str,
        content: &str,
        salience: f64,
        source_session_id: Option<&str>,
        source_event_id: Option<&str>,
        dedup_enabled: bool,
        known_secrets: &[String],
    ) -> Result<MemoryUpsertResult> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let clean_title = sanitize_memory_text_with_secrets(title.trim(), known_secrets);
        let raw_clean_content = sanitize_memory_text_with_secrets(content.trim(), known_secrets);
        let norm_scope = match scope.trim().is_empty() {
            true => MEMORY_SCOPE_GLOBAL.to_string(),
            false => scope.trim().to_string(),
        };
        let policy = zenko_core::memory_category_policy(kind);
        let category_str = policy.category.as_str().to_string();
        let owner_scope_str = policy.default_owner_scope.to_string();
        let norm_kind = MemoryKind::from_str_loose(kind).as_str().to_string();
        // Write-time relative-date temporal anchoring (zero LLM, idempotent, skips tombstones)
        let clean_content = match norm_kind == MEMORY_KIND_SUPPRESSION_TOMBSTONE {
            true => raw_clean_content,
            false => append_temporal_anchor_if_needed(
                &raw_clean_content,
                CalendarDate::from_utc(now),
            ),
        };
        let clamped_salience = salience.clamp(0.1, 3.0);
        let combined = format!("{clean_title} {clean_content}");
        let simhash = compute_simhash64(&combined);
        let lower_content = clean_content.to_ascii_lowercase();
        let has_contradiction_cue = zenko_core::MEMORY_SUPERSEDE_CONTRADICTION_MARKERS
            .iter()
            .any(|m| lower_content.contains(m));

        let mut superseded_prev_id: Option<String> = None;
        let model_opt = global_model2vec();
        let tq_codec = TurboQuantCodec::default_memory_codec();

        if dedup_enabled {
            let existing: Vec<MemoryEntry> = self.with_conn(|conn| {
                let sql = format!(
                    "SELECT {MEMORY_SELECT_COLS}
                     FROM memory_entries
                     WHERE scope = ?1 AND archived = 0
                     ORDER BY created_at DESC LIMIT 200"
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map(params![norm_scope], row_to_memory)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })?;

            let mut best_match: Option<(MemoryEntry, f64)> = None;
            let dedup_floor = policy
                .dedup_jaccard_threshold
                .min(MEMORY_DEDUP_JACCARD_THRESHOLD);
            for cand in existing {
                let cand_text = format!("{} {}", cand.title, cand.content);
                let cand_hash = match cand.content_simhash {
                    0 => compute_simhash64(&cand_text),
                    h => h,
                };
                let title_match = !clean_title.is_empty()
                    && cand.title.eq_ignore_ascii_case(&clean_title);
                if hamming_distance(simhash, cand_hash) > MEMORY_DEDUP_SIMHASH_MAX_HAMMING
                    && !title_match
                {
                    continue;
                }
                let sim = shingle_jaccard(&combined, &cand_text);
                if (sim >= dedup_floor || title_match)
                    && best_match.as_ref().is_none_or(|(_, s)| sim > *s)
                {
                    best_match = Some((cand, sim));
                }
            }

            if let Some((mut prev, sim)) = best_match {
                // 0. Immutable invariant lock & Kernel Authority Lock (MemKernel U > T > A):
                // never overwrite, merge into, or downgrade locked or higher-authority memories.
                if prev.immutable
                    || !crate::belief::can_supersede_memory(
                        crate::belief::SourceTrust::AgentInferred.as_str(),
                        &norm_kind,
                        &prev.source_trust,
                        prev.kind.as_str(),
                        prev.immutable,
                    )
                {
                    return Ok(MemoryUpsertResult {
                        entry: prev,
                        merged: true,
                        similarity: sim,
                        verdict: zenko_core::MemoryDedupVerdict::Skip,
                        superseded_id: None,
                    });
                }

                // 1. Near-exact duplicate -> Skip (zero churn, preserves existing timestamp & links)
                if sim >= policy.skip_jaccard_threshold
                    && !has_contradiction_cue
                {
                    return Ok(MemoryUpsertResult {
                        entry: prev,
                        merged: true,
                        similarity: sim,
                        verdict: zenko_core::MemoryDedupVerdict::Skip,
                        superseded_id: None,
                    });
                }

                // 2. Dispatch declaratively on `policy.merge_strategy` (zero if/else chains!)
                match policy.merge_strategy {
                    zenko_core::MemoryMergeStrategy::AppendImmutable => {
                        // Chronological `Event` milestones are never overwritten once recorded.
                    }
                    zenko_core::MemoryMergeStrategy::TopicSupersede
                        if has_contradiction_cue
                            || (!clean_title.is_empty()
                                && prev.title.eq_ignore_ascii_case(&clean_title)) =>
                    {
                        // Close bi-temporal interval on older preference/rule and fall through.
                        let _ = self.with_conn(|conn| {
                            conn.execute(
                                "UPDATE memory_entries SET archived = 1, valid_until = ?1, updated_at = ?1 WHERE id = ?2",
                                params![now_str, prev.id],
                            )?;
                            conn.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![prev.id])?;
                            conn.execute("DELETE FROM memory_vectors WHERE entry_id = ?1", params![prev.id])?;
                            Ok(())
                        });
                        superseded_prev_id = Some(prev.id);
                    }
                    _ => {
                        // Line-preserving additive merge (never silently drops shorter new details!)
                        let merged_salience =
                            (prev.salience.max(clamped_salience).min(3.0) + 0.05).min(3.0);
                        let merged_content = merge_non_duplicate_lines(&prev.content, &clean_content);
                        let merged_title = match clean_title.is_empty() {
                            true => prev.title.clone(),
                            false => clean_title,
                        };
                        let merged_text = format!("{merged_title} {merged_content}");
                        let merged_hash = compute_simhash64(&merged_text);
                        let (merged_tq, merged_model_tag) =
                            encode_memory_vector(&tq_codec, model_opt.as_deref(), &merged_text);
                        let merged_tq_blob = merged_tq.to_bytes();
                        let merged_sid = source_session_id
                            .map(String::from)
                            .or_else(|| prev.source_session_id.clone());
                        let merged_eid = source_event_id
                            .map(String::from)
                            .or_else(|| prev.source_event_id.clone());

                        self.with_conn(|conn| {
                            conn.execute(
                                "UPDATE memory_entries
                                 SET kind = ?1, category = ?2, owner_scope = ?3, title = ?4, content = ?5,
                                     salience = ?6, updated_at = ?7, content_simhash = ?8,
                                     source_session_id = ?9, source_event_id = ?10
                                 WHERE id = ?11",
                                params![
                                    norm_kind,
                                    category_str,
                                    owner_scope_str,
                                    merged_title,
                                    merged_content,
                                    merged_salience,
                                    now_str,
                                    merged_hash as i64,
                                    merged_sid,
                                    merged_eid,
                                    prev.id,
                                ],
                            )?;
                            conn.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![prev.id])?;
                            conn.execute(
                                "INSERT INTO memory_fts (entry_id, title, content) VALUES (?1, ?2, ?3)",
                                params![prev.id, merged_title, merged_content],
                            )?;
                            conn.execute(
                                "INSERT OR REPLACE INTO memory_vectors (entry_id, dim, bits, vec_blob, model_tag, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                                params![
                                    prev.id,
                                    merged_tq.dim as i64,
                                    merged_tq.bits.bits_per_coord() as i64,
                                    merged_tq_blob,
                                    merged_model_tag,
                                    now_str,
                                ],
                            )?;
                            Ok(())
                        })?;

                        prev.kind = norm_kind;
                        prev.category = Some(category_str);
                        prev.owner_scope = Some(owner_scope_str);
                        prev.title = merged_title;
                        prev.content = merged_content;
                        prev.salience = merged_salience;
                        prev.updated_at = Some(now);
                        prev.content_simhash = merged_hash;
                        prev.source_session_id = merged_sid;
                        prev.source_event_id = merged_eid;
                        self.bump_memory_revision_incremental_upsert(
                            &prev.id,
                            &prev.scope,
                            &merged_model_tag,
                            &merged_tq,
                        );
                        return Ok(MemoryUpsertResult {
                            entry: prev,
                            merged: true,
                            similarity: sim,
                            verdict: zenko_core::MemoryDedupVerdict::Merge,
                            superseded_id: None,
                        });
                    }
                }
            }
        }

        let entry = MemoryEntry {
            id: new_id(),
            scope: norm_scope,
            kind: norm_kind,
            category: Some(category_str.clone()),
            owner_scope: Some(owner_scope_str.clone()),
            title: clean_title,
            content: clean_content,
            salience: clamped_salience,
            access_count: 0,
            last_accessed_at: None,
            updated_at: Some(now),
            content_simhash: simhash,
            source_session_id: source_session_id.map(String::from),
            source_event_id: source_event_id.map(String::from),
            archived: false,
            created_at: now,
            valid_from: Some(now),
            valid_until: None,
            claim_key: None,
            belief: MEMORY_DEFAULT_BELIEF,
            uncertainty: MEMORY_DEFAULT_UNCERTAINTY,
            needs_reverification: false,
            immutable: false,
            forget_after: None,
            forgotten_at: None,
            forget_reason: None,
            source_trust: SourceTrust::AgentInferred.as_str().to_string(),
        };
        let (entry_tq, entry_model_tag) =
            encode_memory_vector(&tq_codec, model_opt.as_deref(), &combined);
        let entry_tq_blob = entry_tq.to_bytes();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO memory_entries
                 (id, scope, kind, category, owner_scope, title, content, salience, access_count, last_accessed_at, updated_at, content_simhash, source_session_id, source_event_id, archived, created_at, valid_from, valid_until, claim_key, source_trust, belief, uncertainty, needs_reverification)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, NULL, ?9, ?10, ?11, ?12, 0, ?13, ?13, NULL, NULL, ?14, ?15, ?16, 0)",
                params![
                    entry.id,
                    entry.scope,
                    entry.kind,
                    category_str,
                    owner_scope_str,
                    entry.title,
                    entry.content,
                    entry.salience,
                    now_str,
                    entry.content_simhash as i64,
                    entry.source_session_id,
                    entry.source_event_id,
                    now_str,
                    SourceTrust::AgentInferred.as_str(),
                    entry.belief,
                    entry.uncertainty,
                ],
            )?;
            conn.execute(
                "INSERT INTO memory_fts (entry_id, title, content) VALUES (?1, ?2, ?3)",
                params![entry.id, entry.title, entry.content],
            )?;
            conn.execute(
                "INSERT OR REPLACE INTO memory_vectors (entry_id, dim, bits, vec_blob, model_tag, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    entry.id,
                    entry_tq.dim as i64,
                    entry_tq.bits.bits_per_coord() as i64,
                    entry_tq_blob,
                    entry_model_tag,
                    now_str,
                ],
            )?;
            Ok(())
        })?;
        if let Some(ref old_id) = superseded_prev_id {
            let new_uri = format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, entry.id);
            let old_uri = format!("{}memories/{old_id}", zenko_core::CONTEXT_URI_SCHEME);
            let _ = self.upsert_context_relation(
                &new_uri,
                &old_uri,
                zenko_core::ContextRelationKind::Supersedes,
                "Category policy superseded older preference/rule on write",
                None,
            );
            let _ = self.propagate_supersession_staleness(&old_uri, STATEMEM_MAX_CASCADE_DEPTH);
            let _ = self.repoint_context_aliases(
                &old_uri,
                &new_uri,
                "Superseded by newer typed memory",
            );
            let _ = self.bump_memory_revision_incremental_delete(old_id);
        }
        self.bump_memory_revision_incremental_upsert(
            &entry.id,
            &entry.scope,
            &entry_model_tag,
            &entry_tq,
        );
        let verdict = match superseded_prev_id.is_some() {
            true => zenko_core::MemoryDedupVerdict::Supersede,
            false => zenko_core::MemoryDedupVerdict::Create,
        };
        Ok(MemoryUpsertResult {
            entry,
            merged: false,
            similarity: 0.0,
            verdict,
            superseded_id: superseded_prev_id,
        })
    }

    /// `PoEM`-guarded wrapper for `upsert_structured_claim`: whenever `SourceTrust::VerifiedTest`
    /// is requested, requires a valid cryptographic `ExecutionReceipt` ID issued by a real exit-0
    /// verification run; otherwise downgrades trust to `SourceTrust::AgentInferred` so forged
    /// reasoning cannot fabricate verified test provenance.
    /// Returns `(entry, decision, cascaded, receipt_verified)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_structured_claim_with_receipt(
        &self,
        scope: &str,
        kind: &str,
        claim_key: &str,
        title: &str,
        content: &str,
        salience: f64,
        requested_trust: SourceTrust,
        poem_receipt_id: Option<&str>,
        valid_from: Option<DateTime<Utc>>,
        source_session_id: Option<&str>,
        known_secrets: &[String],
    ) -> Result<(MemoryEntry, BeliefRevisionDecision, usize, bool)> {
        let (effective_trust, receipt_ok) = match requested_trust {
            SourceTrust::VerifiedTest => {
                let valid = poem_receipt_id
                    .and_then(|rid| self.verify_execution_receipt_id(rid).ok().flatten())
                    .is_some();
                match valid {
                    true => (SourceTrust::VerifiedTest, true),
                    false => (SourceTrust::AgentInferred, false),
                }
            }
            other => (other, true),
        };
        let (entry, decision, cascaded) = self.upsert_structured_claim(
            scope,
            kind,
            claim_key,
            title,
            content,
            salience,
            effective_trust,
            valid_from,
            source_session_id,
            known_secrets,
        )?;
        Ok((entry, decision, cascaded, receipt_ok))
    }

    /// Guarded bi-temporal structured claim upsert (strictly opt-in via explicit `claim_key` —
    /// never guessed from loose prose!). Runs Subjective Logic AGM belief revision:
    /// - `InsertNew`: stores active claim with `[valid_from, None)` interval & source-trust opinion.
    /// - `Corroborate`: fuses opinion cumulatively & clears `needs_reverification`.
    /// - `SupersedeOld`: closes old claim's `valid_until`, inserts new active claim, links
    ///   `Supersedes`, and runs `StateMem` downstream staleness cascade (`propagate_supersession_staleness`).
    /// - `QuarantineDisputed`: keeps high-trust active truth untouched and logs low-trust attempt as
    ///   an archived disputed entry with a `Contradicts` relation edge.
    /// - `FlagConflict`: weakens both conflicting claims and marks both `needs_reverification = true`.
    ///
    /// Returns `(persisted_entry, decision, downstream_stale_cascaded_count)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_structured_claim(
        &self,
        scope: &str,
        kind: &str,
        claim_key: &str,
        title: &str,
        content: &str,
        salience: f64,
        source_trust: SourceTrust,
        valid_from: Option<DateTime<Utc>>,
        source_session_id: Option<&str>,
        known_secrets: &[String],
    ) -> Result<(MemoryEntry, BeliefRevisionDecision, usize)> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let incoming_vf = valid_from.unwrap_or(now);
        let incoming_vf_str = incoming_vf.to_rfc3339();
        let norm_scope = match scope.trim().is_empty() {
            true => MEMORY_SCOPE_GLOBAL.to_string(),
            false => scope.trim().to_string(),
        };
        let policy = zenko_core::memory_category_policy(kind);
        let category_str = policy.category.as_str().to_string();
        let owner_scope_str = policy.default_owner_scope.to_string();
        let norm_kind = MemoryKind::from_str_loose(kind).as_str().to_string();
        let canonical_key = normalize_structured_claim_key(claim_key, &norm_kind, &norm_scope)
            .ok_or_else(|| {
                ZenkoError::Tool("structured claim requires a non-empty `claim_key`".into())
            })?;

        let clean_title = sanitize_memory_text_with_secrets(title.trim(), known_secrets);
        let raw_clean = sanitize_memory_text_with_secrets(content.trim(), known_secrets);
        let clean_content =
            append_temporal_anchor_if_needed(&raw_clean, CalendarDate::from_utc(incoming_vf));
        let clamped_salience = salience.clamp(0.1, 3.0);
        let combined = format!("{clean_title} {clean_content}");
        let simhash = compute_simhash64(&combined);
        let incoming_opinion = source_trust.default_opinion();
        let model_opt = global_model2vec();
        let tq_codec = TurboQuantCodec::default_memory_codec();

        let existing_opt: Option<(MemoryEntry, SourceTrust)> = self.with_conn(|conn| {
            let sql = format!(
                "SELECT {MEMORY_SELECT_COLS}
                 FROM memory_entries
                 WHERE scope = ?1 AND claim_key = ?2 AND archived = 0 AND valid_until IS NULL
                 ORDER BY COALESCE(valid_from, created_at) DESC
                 LIMIT 1"
            );
            conn.query_row(&sql, params![norm_scope, canonical_key], |r| {
                let entry = row_to_memory(r)?;
                let trust = SourceTrust::parse(&entry.source_trust);
                Ok((entry, trust))
            })
            .optional()
        })?;

        let insert_claim_row = |entry: &MemoryEntry,
                                trust: SourceTrust,
                                index_active: bool|
         -> Result<()> {
            let (tq, model_tag) = encode_memory_vector(&tq_codec, model_opt.as_deref(), &combined);
            let blob = tq.to_bytes();
            self.with_conn(|conn| {
                conn.execute(
                    "INSERT INTO memory_entries
                     (id, scope, kind, category, owner_scope, title, content, salience, access_count, last_accessed_at, updated_at, content_simhash, source_session_id, source_event_id, archived, created_at, valid_from, valid_until, claim_key, source_trust, belief, uncertainty, needs_reverification)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, NULL, ?9, ?10, ?11, NULL, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
                    params![
                        entry.id,
                        entry.scope,
                        entry.kind,
                        entry.category,
                        entry.owner_scope,
                        entry.title,
                        entry.content,
                        entry.salience,
                        now_str,
                        entry.content_simhash as i64,
                        entry.source_session_id,
                        i64::from(entry.archived),
                        now_str,
                        entry.valid_from.map(|d| d.to_rfc3339()),
                        entry.valid_until.map(|d| d.to_rfc3339()),
                        entry.claim_key,
                        trust.as_str(),
                        entry.belief,
                        entry.uncertainty,
                        i64::from(entry.needs_reverification),
                    ],
                )?;
                if index_active {
                    conn.execute(
                        "INSERT INTO memory_fts (entry_id, title, content) VALUES (?1, ?2, ?3)",
                        params![entry.id, entry.title, entry.content],
                    )?;
                    conn.execute(
                        "INSERT OR REPLACE INTO memory_vectors (entry_id, dim, bits, vec_blob, model_tag, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            entry.id,
                            tq.dim as i64,
                            tq.bits.bits_per_coord() as i64,
                            blob,
                            model_tag,
                            now_str,
                        ],
                    )?;
                }
                Ok(())
            })
        };

        let Some((mut existing, existing_trust)) = existing_opt else {
            let entry = MemoryEntry {
                id: new_id(),
                scope: norm_scope,
                kind: norm_kind,
                category: Some(category_str),
                owner_scope: Some(owner_scope_str),
                title: clean_title,
                content: clean_content,
                salience: clamped_salience,
                access_count: 0,
                last_accessed_at: None,
                updated_at: Some(now),
                content_simhash: simhash,
                source_session_id: source_session_id.map(String::from),
                source_event_id: None,
                archived: false,
                created_at: now,
                valid_from: Some(incoming_vf),
                valid_until: None,
                claim_key: Some(canonical_key),
                belief: incoming_opinion.belief,
                uncertainty: incoming_opinion.uncertainty,
                needs_reverification: false,
                immutable: false,
                forget_after: None,
                forgotten_at: None,
                forget_reason: None,
                source_trust: source_trust.as_str().to_string(),
            };
            insert_claim_row(&entry, source_trust, true)?;
            self.bump_memory_revision();
            return Ok((entry, BeliefRevisionDecision::InsertNew, 0));
        };

        // Immutable invariant guard: locked claims cannot be silently superseded.
        if existing.immutable && !existing.content.eq_ignore_ascii_case(&clean_content) {
            return Err(ZenkoError::Storage(format!(
                "structured claim `{}` (id `{}`) is locked `immutable` — unlock it before revision",
                canonical_key, existing.id
            )));
        }

        let existing_opinion = Opinion::from_stored(existing.belief, existing.uncertainty);
        let existing_vf = existing.valid_from.unwrap_or(existing.created_at);
        let decision = evaluate_structured_claim_revision(
            &existing.content,
            existing_opinion,
            existing_trust,
            &clean_content,
            incoming_opinion,
            source_trust,
            incoming_vf > existing_vf,
        );

        match decision {
            BeliefRevisionDecision::Corroborate { fused } => {
                let raised_trust = match source_trust.authority_rank() > existing_trust.authority_rank() {
                    true => source_trust,
                    false => existing_trust,
                };
                self.with_conn(|conn| {
                    conn.execute(
                        "UPDATE memory_entries
                         SET belief = ?1, uncertainty = ?2, needs_reverification = 0,
                             source_trust = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![
                            fused.belief,
                            fused.uncertainty,
                            raised_trust.as_str(),
                            now_str,
                            existing.id,
                        ],
                    )?;
                    Ok(())
                })?;
                existing.belief = fused.belief;
                existing.uncertainty = fused.uncertainty;
                existing.needs_reverification = false;
                existing.updated_at = Some(now);
                self.bump_memory_revision();
                Ok((existing, decision, 0))
            }
            BeliefRevisionDecision::SupersedeOld { new_opinion } => {
                // Close old claim's bi-temporal interval so point-in-time `as_of` queries remain exact.
                self.with_conn(|conn| {
                    conn.execute(
                        "UPDATE memory_entries
                         SET archived = 1, valid_until = ?1, updated_at = ?2
                         WHERE id = ?3",
                        params![incoming_vf_str, now_str, existing.id],
                    )?;
                    conn.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![existing.id])?;
                    conn.execute(
                        "DELETE FROM memory_vectors WHERE entry_id = ?1",
                        params![existing.id],
                    )?;
                    Ok(())
                })?;
                let new_entry = MemoryEntry {
                    id: new_id(),
                    scope: norm_scope,
                    kind: norm_kind,
                    category: Some(category_str),
                    owner_scope: Some(owner_scope_str),
                    title: clean_title,
                    content: clean_content,
                    salience: clamped_salience,
                    access_count: 0,
                    last_accessed_at: None,
                    updated_at: Some(now),
                    content_simhash: simhash,
                    source_session_id: source_session_id.map(String::from),
                    source_event_id: None,
                    archived: false,
                    created_at: now,
                    valid_from: Some(incoming_vf),
                    valid_until: None,
                    claim_key: Some(canonical_key),
                    belief: new_opinion.belief,
                    uncertainty: new_opinion.uncertainty,
                    needs_reverification: false,
                    immutable: false,
                    forget_after: None,
                    forgotten_at: None,
                    forget_reason: None,
                    source_trust: source_trust.as_str().to_string(),
                };
                insert_claim_row(&new_entry, source_trust, true)?;
                self.bump_memory_revision();
                let new_uri = format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, new_entry.id);
                let old_uri = format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, existing.id);
                let _ = self.upsert_context_relation(
                    &new_uri,
                    &old_uri,
                    zenko_core::ContextRelationKind::Supersedes,
                    "Guarded AGM belief revision superseded prior structured claim",
                    None,
                );
                let cascaded = self
                    .propagate_supersession_staleness(&old_uri, STATEMEM_MAX_CASCADE_DEPTH)
                    .unwrap_or(0);
                let _ = self.repoint_context_aliases(
                    &old_uri,
                    &new_uri,
                    "Superseded structured claim",
                );
                Ok((new_entry, decision, cascaded))
            }
            BeliefRevisionDecision::QuarantineDisputed { attenuated } => {
                // Keep high-trust active truth untouched; log low-trust attempt with empty [t, t) validity.
                let disputed = MemoryEntry {
                    id: new_id(),
                    scope: norm_scope,
                    kind: norm_kind,
                    category: Some(category_str),
                    owner_scope: Some(owner_scope_str),
                    title: clean_title,
                    content: clean_content,
                    salience: (clamped_salience * 0.5).max(0.1),
                    access_count: 0,
                    last_accessed_at: None,
                    updated_at: Some(now),
                    content_simhash: simhash,
                    source_session_id: source_session_id.map(String::from),
                    source_event_id: None,
                    archived: true,
                    created_at: now,
                    valid_from: Some(now),
                    valid_until: Some(now),
                    claim_key: Some(canonical_key),
                    belief: attenuated.belief,
                    uncertainty: attenuated.uncertainty,
                    needs_reverification: true,
                    immutable: false,
                    forget_after: None,
                    forgotten_at: None,
                    forget_reason: None,
                    source_trust: source_trust.as_str().to_string(),
                };
                insert_claim_row(&disputed, source_trust, false)?;
                self.bump_memory_revision();
                let disputed_uri =
                    format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, disputed.id);
                let existing_uri =
                    format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, existing.id);
                let _ = self.upsert_context_relation(
                    &disputed_uri,
                    &existing_uri,
                    zenko_core::ContextRelationKind::Contradicts,
                    "Quarantined low-trust claim conflicting with verified truth",
                    None,
                );
                Ok((disputed, decision, 0))
            }
            BeliefRevisionDecision::FlagConflict {
                old_weakened,
                new_weakened,
            } => {
                self.with_conn(|conn| {
                    conn.execute(
                        "UPDATE memory_entries
                         SET belief = ?1, uncertainty = ?2, needs_reverification = 1, updated_at = ?3
                         WHERE id = ?4",
                        params![
                            old_weakened.belief,
                            old_weakened.uncertainty,
                            now_str,
                            existing.id,
                        ],
                    )?;
                    Ok(())
                })?;
                let conflicting = MemoryEntry {
                    id: new_id(),
                    scope: norm_scope,
                    kind: norm_kind,
                    category: Some(category_str),
                    owner_scope: Some(owner_scope_str),
                    title: clean_title,
                    content: clean_content,
                    salience: clamped_salience,
                    access_count: 0,
                    last_accessed_at: None,
                    updated_at: Some(now),
                    content_simhash: simhash,
                    source_session_id: source_session_id.map(String::from),
                    source_event_id: None,
                    archived: false,
                    created_at: now,
                    valid_from: Some(incoming_vf),
                    valid_until: None,
                    claim_key: Some(canonical_key),
                    belief: new_weakened.belief,
                    uncertainty: new_weakened.uncertainty,
                    needs_reverification: true,
                    immutable: false,
                    forget_after: None,
                    forgotten_at: None,
                    forget_reason: None,
                    source_trust: source_trust.as_str().to_string(),
                };
                insert_claim_row(&conflicting, source_trust, true)?;
                self.bump_memory_revision();
                let new_uri =
                    format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, conflicting.id);
                let old_uri =
                    format!("{}memories/{}", zenko_core::CONTEXT_URI_SCHEME, existing.id);
                let _ = self.upsert_context_relation(
                    &new_uri,
                    &old_uri,
                    zenko_core::ContextRelationKind::Contradicts,
                    "Equal-authority conflict flagged for reverification",
                    None,
                );
                Ok((conflicting, decision, 0))
            }
            BeliefRevisionDecision::InsertNew => unreachable!("existing claim was present"),
        }
    }

    pub fn update_memory(
        &self,
        id: &str,
        title: Option<&str>,
        content: Option<&str>,
        kind: Option<&str>,
        salience: Option<f64>,
        scope: Option<&str>,
    ) -> Result<Option<MemoryEntry>> {
        self.update_memory_with_secrets(id, title, content, kind, salience, scope, &[])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_memory_with_secrets(
        &self,
        id: &str,
        title: Option<&str>,
        content: Option<&str>,
        kind: Option<&str>,
        salience: Option<f64>,
        scope: Option<&str>,
        known_secrets: &[String],
    ) -> Result<Option<MemoryEntry>> {
        let Some(mut cur) = self.get_memory(id)? else {
            return Ok(None);
        };
        if cur.immutable {
            return Err(ZenkoError::Storage(format!(
                "memory `{id}` is locked `immutable` — unlock it before updating"
            )));
        }
        if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
            cur.title = sanitize_memory_text_with_secrets(t, known_secrets);
        }
        if let Some(c) = content.map(str::trim).filter(|s| !s.is_empty()) {
            cur.content = sanitize_memory_text_with_secrets(c, known_secrets);
        }
        if let Some(k) = kind.map(str::trim).filter(|s| !s.is_empty()) {
            let policy = zenko_core::memory_category_policy(k);
            cur.kind = MemoryKind::from_str_loose(k).as_str().to_string();
            cur.category = Some(policy.category.as_str().to_string());
            cur.owner_scope = Some(policy.default_owner_scope.to_string());
        }
        if let Some(s) = salience {
            cur.salience = s.clamp(0.1, 3.0);
        }
        if let Some(sc) = scope.map(str::trim).filter(|s| !s.is_empty()) {
            cur.scope = sc.to_string();
        }
        let now = Utc::now();
        cur.updated_at = Some(now);
        let cur_combined = format!("{} {}", cur.title, cur.content);
        cur.content_simhash = compute_simhash64(&cur_combined);
        let model_opt = global_model2vec();
        let (cur_tq, cur_model_tag) = encode_memory_vector(
            &TurboQuantCodec::default_memory_codec(),
            model_opt.as_deref(),
            &cur_combined,
        );
        let cur_tq_blob = cur_tq.to_bytes();

        self.with_conn(|conn| {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            tx.execute(
                "UPDATE memory_entries
                 SET scope = ?1, kind = ?2, title = ?3, content = ?4, salience = ?5, updated_at = ?6, content_simhash = ?7, category = ?8, owner_scope = ?9
                 WHERE id = ?10",
                params![
                    cur.scope,
                    cur.kind,
                    cur.title,
                    cur.content,
                    cur.salience,
                    now.to_rfc3339(),
                    cur.content_simhash as i64,
                    cur.category,
                    cur.owner_scope,
                    cur.id,
                ],
            )?;
            tx.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![cur.id])?;
            tx.execute("DELETE FROM memory_vectors WHERE entry_id = ?1", params![cur.id])?;
            if !cur.archived {
                tx.execute(
                    "INSERT INTO memory_fts (entry_id, title, content) VALUES (?1, ?2, ?3)",
                    params![cur.id, cur.title, cur.content],
                )?;
                tx.execute(
                    "INSERT OR REPLACE INTO memory_vectors (entry_id, dim, bits, vec_blob, model_tag, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        cur.id,
                        cur_tq.dim as i64,
                        cur_tq.bits.bits_per_coord() as i64,
                        cur_tq_blob,
                        cur_model_tag,
                        now.to_rfc3339(),
                    ],
                )?;
            }
            tx.commit()?;
            Ok(())
        })?;
        self.bump_memory_revision();
        Ok(Some(cur))
    }

    pub fn get_memory(&self, id: &str) -> Result<Option<MemoryEntry>> {
        self.with_conn(|conn| {
            let sql = format!("SELECT {MEMORY_SELECT_COLS} FROM memory_entries WHERE id = ?1");
            conn.query_row(&sql, params![id], row_to_memory).optional()
        })
    }

    pub fn archive_memory(&self, id: &str) -> Result<bool> {
        if self.get_memory(id)?.is_some_and(|e| e.immutable) {
            return Ok(false);
        }
        let now = Utc::now().to_rfc3339();
        let n = self.with_conn(|conn| {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            tx.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![id])?;
            tx.execute("DELETE FROM memory_vectors WHERE entry_id = ?1", params![id])?;
            let changed = tx.execute(
                "UPDATE memory_entries SET archived = 1, valid_until = COALESCE(valid_until, ?1), updated_at = ?1 WHERE id = ?2 AND archived = 0 AND immutable = 0",
                params![now, id],
            )?;
            tx.commit()?;
            Ok(changed)
        })?;
        if n > 0 {
            self.bump_memory_revision_incremental_delete(id);
            let uri = format!("{CONTEXT_URI_SCHEME}memories/{id}");
            let _ = self.invalidate_context_uri_caches(&uri);
        }
        Ok(n > 0)
    }

    pub fn search_memory_fts(&self, query: &str, limit: usize) -> Result<Vec<MemoryEntry>> {
        let hits = self.search_memory_hybrid(query, None, true, None, limit)?;
        Ok(hits.into_iter().map(|h| h.entry).collect())
    }

    /// Workspace-scoped pure-Rust Reciprocal Rank Fusion (RRF) memory search with
    /// revision-guarded `SemanticQueryCache`, flat Byte-LUT `TurboQuantSlab` + 1-bit QJL,
    /// `Model2Vec-Q4` + `ColBERT MaxSim`, soft-forget isolation, and optional `min_score` floor.
    pub fn search_memory_hybrid(
        &self,
        query: &str,
        project_scope: Option<&str>,
        include_global: bool,
        workspace_dir: Option<&Path>,
        limit: usize,
    ) -> Result<Vec<ScoredMemoryHit>> {
        self.search_memory_hybrid_opts(
            query,
            project_scope,
            include_global,
            workspace_dir,
            limit,
            zenko_core::MEMORY_DEFAULT_SCORE_THRESHOLD,
            false,
        )
    }

    /// Extended hybrid memory search with hard post-rerank `min_score` relevance floor
    /// (`QAnything` `score_threshold`) and `show_forgotten` visibility control (`Supermemory`).
    #[allow(clippy::too_many_arguments)]
    pub fn search_memory_hybrid_opts(
        &self,
        query: &str,
        project_scope: Option<&str>,
        include_global: bool,
        workspace_dir: Option<&Path>,
        limit: usize,
        min_score: f64,
        show_forgotten: bool,
    ) -> Result<Vec<ScoredMemoryHit>> {
        let cap = limit.clamp(1, 50);
        let trimmed = query.trim();
        let rev = self.memory_revision();
        let scope_cache_key = match (project_scope, workspace_dir) {
            (Some(ps), Some(ws)) => format!("{ps}|{}", ws.to_string_lossy()),
            (Some(ps), None) => ps.to_string(),
            (None, Some(ws)) => format!("*|{}", ws.to_string_lossy()),
            (None, None) => "*".to_string(),
        };

        if !trimmed.is_empty()
            && let Ok(mut qc) = self.query_cache.lock()
            && let Some(cached) = qc.get(
                rev,
                &scope_cache_key,
                include_global,
                show_forgotten,
                min_score,
                cap,
                trimmed,
            )
        {
            return Ok(cached);
        }

        let scope_matches = |entry_scope: &str| -> bool {
            match (project_scope, include_global) {
                (Some(ps), true) => entry_scope == ps || entry_scope == MEMORY_SCOPE_GLOBAL,
                (Some(ps), false) => entry_scope == ps,
                (None, true) => true,
                (None, false) => entry_scope == MEMORY_SCOPE_GLOBAL,
            }
        };

        if trimmed.is_empty() {
            let rows = self.list_memories_scoped(project_scope, include_global, false, cap)?;
            let now = Utc::now();
            return Ok(rows
                .into_iter()
                .filter(|entry| entry.kind != MEMORY_KIND_SUPPRESSION_TOMBSTONE)
                .map(|entry| {
                    let stale_paths = workspace_dir
                        .map(|ws| find_missing_workspace_paths(ws, &entry.content))
                        .unwrap_or_default();
                    let age = (now - entry.updated_at.unwrap_or(entry.created_at)).num_hours() as f64
                        / 24.0;
                    let is_proj = project_scope.is_some_and(|ps| entry.scope == ps);
                    let score = hybrid_memory_score(
                        None,
                        None,
                        age,
                        MemoryKind::from_str_loose(&entry.kind),
                        entry.salience,
                        entry.access_count,
                        is_proj,
                        !stale_paths.is_empty(),
                    );
                    ScoredMemoryHit {
                        entry,
                        score,
                        stale_paths,
                    }
                })
                .collect());
        }

        let plan = build_fts5_query_plan(trimmed);
        let candidate_cap = (cap * 4).max(24) as i64;
        let mut bm25_ordered: Vec<MemoryEntry> = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();

        self.with_conn(|conn| {
            let run_fts = |fts_q: &str,
                           require_overlap: bool,
                           out: &mut Vec<MemoryEntry>,
                           seen: &mut std::collections::HashSet<String>|
             -> rusqlite::Result<()> {
                let collected: Vec<MemoryEntry> = match (project_scope, include_global) {
                    (Some(ps), true) => {
                        let sql = format!(
                            "SELECT {MEMORY_SELECT_COLS_M}
                             FROM memory_fts f
                             JOIN memory_entries m ON m.id = f.entry_id
                             WHERE memory_fts MATCH ?1 AND m.archived = 0
                               AND (m.scope = ?2 OR m.scope = ?3)
                             ORDER BY bm25(memory_fts) ASC
                             LIMIT ?4"
                        );
                        let mut stmt = conn.prepare(&sql)?;
                        stmt.query_map(
                            params![fts_q, ps, MEMORY_SCOPE_GLOBAL, candidate_cap],
                            row_to_memory,
                        )?
                        .flatten()
                        .collect()
                    }
                    (Some(ps), false) => {
                        let sql = format!(
                            "SELECT {MEMORY_SELECT_COLS_M}
                             FROM memory_fts f
                             JOIN memory_entries m ON m.id = f.entry_id
                             WHERE memory_fts MATCH ?1 AND m.archived = 0
                               AND m.scope = ?2
                             ORDER BY bm25(memory_fts) ASC
                             LIMIT ?3"
                        );
                        let mut stmt = conn.prepare(&sql)?;
                        stmt.query_map(params![fts_q, ps, candidate_cap], row_to_memory)?
                            .flatten()
                            .collect()
                    }
                    (None, true) => {
                        let sql = format!(
                            "SELECT {MEMORY_SELECT_COLS_M}
                             FROM memory_fts f
                             JOIN memory_entries m ON m.id = f.entry_id
                             WHERE memory_fts MATCH ?1 AND m.archived = 0
                             ORDER BY bm25(memory_fts) ASC
                             LIMIT ?2"
                        );
                        let mut stmt = conn.prepare(&sql)?;
                        stmt.query_map(params![fts_q, candidate_cap], row_to_memory)?
                            .flatten()
                            .collect()
                    }
                    (None, false) => {
                        let sql = format!(
                            "SELECT {MEMORY_SELECT_COLS_M}
                             FROM memory_fts f
                             JOIN memory_entries m ON m.id = f.entry_id
                             WHERE memory_fts MATCH ?1 AND m.archived = 0
                               AND m.scope = ?2
                             ORDER BY bm25(memory_fts) ASC
                             LIMIT ?3"
                        );
                        let mut stmt = conn.prepare(&sql)?;
                        stmt.query_map(
                            params![fts_q, MEMORY_SCOPE_GLOBAL, candidate_cap],
                            row_to_memory,
                        )?
                        .flatten()
                        .collect()
                    }
                };
                for row in collected {
                    if row.kind == MEMORY_KIND_SUPPRESSION_TOMBSTONE || !scope_matches(&row.scope) {
                        continue;
                    }
                    if require_overlap {
                        let hay = format!("{} {}", row.title, row.content);
                        if relaxed_term_overlap(&plan.signal_terms, &hay) < MEMORY_RELAXED_MIN_OVERLAP
                        {
                            continue;
                        }
                    }
                    if seen.insert(row.id.clone()) {
                        out.push(row);
                    }
                }
                Ok(())
            };

            if let Some(ref eq) = plan.exact_and {
                let _ = run_fts(eq, false, &mut bm25_ordered, &mut seen_ids);
            }
            if bm25_ordered.len() < cap
                && let Some(ref sq) = plan.split_and {
                    let _ = run_fts(sq, false, &mut bm25_ordered, &mut seen_ids);
                }
            if bm25_ordered.len() < cap
                && let Some(ref rq) = plan.relaxed_or {
                    let _ = run_fts(rq, true, &mut bm25_ordered, &mut seen_ids);
                }
            Ok(())
        })?;

        let now = Utc::now();
        let now_str = now.to_rfc3339();

        // Enforce soft-forget isolation on FTS candidates unless `show_forgotten` is requested.
        if !show_forgotten {
            bm25_ordered.retain(|e| {
                e.forgotten_at.is_none() && e.forget_after.is_none_or(|exp| exp > now)
            });
            seen_ids = bm25_ordered.iter().map(|e| e.id.clone()).collect();
        }

        // Signal 3: Flat contiguous Byte-LUT `TurboQuantSlab` (+ 1-bit QJL shortlist rescoring)
        // cached per `(memory_revision, active_model_tag)` to avoid per-query BLOB deserialization.
        let model_opt = global_model2vec();
        let tq_codec = TurboQuantCodec::default_memory_codec();
        let (tq_query, active_model_tag) =
            prepare_memory_query(&tq_codec, model_opt.as_deref(), trimmed);
        let mut vec_candidates: Vec<(MemoryEntry, f32)> = Vec::new();
        if !tq_query.is_zero() {
            let need_rebuild = self
                .vector_slab
                .lock()
                .ok()
                .map(|guard| {
                    guard.as_ref().is_none_or(|s| {
                        s.revision != rev
                            || s.model_tag != active_model_tag
                            || s.dim != tq_codec.dim()
                    })
                })
                .unwrap_or(true);

            if need_rebuild {
                let scan_limit = MEMORY_VECTOR_MAX_SCAN.min(zenko_core::TURBOQUANT_SLAB_MAX_VECTORS) as i64;
                let scanned_blobs: Vec<(String, String, Option<Vec<u8>>, Option<String>)> =
                    self.with_conn(|conn| {
                        let sql = "SELECT m.id, m.scope, v.vec_blob, v.model_tag
                                   FROM memory_entries m
                                   LEFT JOIN memory_vectors v ON v.entry_id = m.id
                                   WHERE m.archived = 0 AND m.kind != ?1
                                     AND m.forgotten_at IS NULL
                                     AND (m.forget_after IS NULL OR m.forget_after > ?2)
                                   ORDER BY COALESCE(m.updated_at, m.created_at) DESC LIMIT ?3";
                        let mut stmt = conn.prepare(sql)?;
                        let rows = stmt.query_map(
                            params![MEMORY_KIND_SUPPRESSION_TOMBSTONE, now_str, scan_limit],
                            |r| {
                                Ok((
                                    r.get::<_, String>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, Option<Vec<u8>>>(2)?,
                                    r.get::<_, Option<String>>(3)?,
                                ))
                            },
                        )?;
                        Ok(rows.flatten().collect())
                    })?;

                let mut slab = TurboQuantSlab::new(
                    rev,
                    active_model_tag.clone(),
                    tq_codec.dim(),
                    scanned_blobs.len(),
                );
                let mut stale_ids: Vec<(String, String)> = Vec::new();
                for (id, scope, maybe_blob, maybe_tag) in scanned_blobs {
                    let tag_matches = maybe_tag.as_deref() == Some(active_model_tag.as_str());
                    match (
                        tag_matches,
                        maybe_blob.as_deref().and_then(TurboQuantVector::from_bytes),
                    ) {
                        (true, Some(tq_vec)) if (tq_vec.dim as usize) == tq_codec.dim() => {
                            slab.push(id, scope, &tq_vec);
                        }
                        _ => {
                            if stale_ids.len() < MEMORY_VECTOR_LAZY_BACKFILL_BATCH {
                                stale_ids.push((id, scope));
                            }
                        }
                    }
                }

                if !stale_ids.is_empty() {
                    let stale_rows: Vec<(String, String, String, String)> =
                        self.with_conn(|conn| {
                            let placeholders = vec!["?"; stale_ids.len()].join(",");
                            let sql = format!(
                                "SELECT id, scope, title, content FROM memory_entries WHERE id IN ({placeholders})"
                            );
                            let mut stmt = conn.prepare(&sql)?;
                            let binds: Vec<rusqlite::types::Value> = stale_ids
                                .iter()
                                .map(|(id, _)| rusqlite::types::Value::Text(id.clone()))
                                .collect();
                            let rows = stmt.query_map(rusqlite::params_from_iter(binds), |r| {
                                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                            })?;
                            Ok(rows.flatten().collect())
                        })?;

                    let mut backfill: Vec<(String, u16, u8, Vec<u8>, String)> =
                        Vec::with_capacity(stale_rows.len());
                    for (id, scope, title, content) in stale_rows {
                        let text = format!("{title} {content}");
                        let (encoded, tag) =
                            encode_memory_vector(&tq_codec, model_opt.as_deref(), &text);
                        slab.push(id.clone(), scope, &encoded);
                        backfill.push((
                            id,
                            encoded.dim,
                            encoded.bits.bits_per_coord(),
                            encoded.to_bytes(),
                            tag,
                        ));
                    }
                    if !backfill.is_empty() {
                        let _ = self.with_conn(|conn| {
                            for (id, dim, bits, blob, tag) in &backfill {
                                let _ = conn.execute(
                                    "INSERT OR REPLACE INTO memory_vectors (entry_id, dim, bits, vec_blob, model_tag, updated_at)
                                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                                    params![id, *dim as i64, *bits as i64, blob, tag, now_str],
                                );
                            }
                            Ok(())
                        });
                    }
                }

                let _ = slab.compact_cold_tier_by_leverage(
                    zenko_core::TURBOQUANT_SLAB_HOT_CAPACITY,
                    &[],
                );
                if let Ok(mut guard) = self.vector_slab.lock() {
                    *guard = Some(slab);
                }
            }

            let scored_ids: Vec<(String, f32)> = self
                .vector_slab
                .lock()
                .ok()
                .and_then(|guard| {
                    guard.as_ref().map(|slab| {
                        slab.search_top_k(
                            &tq_query,
                            project_scope,
                            include_global,
                            TURBOQUANT_MIN_COSINE,
                            (cap * 3).max(24),
                        )
                    })
                })
                .unwrap_or_default();

            if !scored_ids.is_empty() {
                let hydrated_map: HashMap<String, MemoryEntry> = self.with_conn(|conn| {
                    let placeholders = vec!["?"; scored_ids.len()].join(",");
                    let sql = format!(
                        "SELECT {MEMORY_SELECT_COLS} FROM memory_entries WHERE id IN ({placeholders})"
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    let binds: Vec<rusqlite::types::Value> = scored_ids
                        .iter()
                        .map(|(id, _)| rusqlite::types::Value::Text(id.clone()))
                        .collect();
                    let rows = stmt.query_map(rusqlite::params_from_iter(binds), row_to_memory)?;
                    let mut map = HashMap::with_capacity(scored_ids.len());
                    for entry in rows.flatten() {
                        if show_forgotten
                            || (entry.forgotten_at.is_none()
                                && entry.forget_after.is_none_or(|exp| exp > now))
                        {
                            map.insert(entry.id.clone(), entry);
                        }
                    }
                    Ok(map)
                })?;
                for (id, cos) in scored_ids {
                    if let Some(entry) = hydrated_map.get(&id) {
                        vec_candidates.push((entry.clone(), cos));
                    }
                }
            }
        }

        // Unify FTS5 candidates with TurboQuant semantic rescue candidates
        let mut bm25_rank_by_id: HashMap<String, usize> = HashMap::with_capacity(bm25_ordered.len());
        let mut unified: Vec<MemoryEntry> = Vec::with_capacity(bm25_ordered.len() + vec_candidates.len());
        for (rank, entry) in bm25_ordered.into_iter().enumerate() {
            bm25_rank_by_id.insert(entry.id.clone(), rank);
            unified.push(entry);
        }
        let mut vec_rank_by_id: HashMap<String, usize> =
            HashMap::with_capacity(vec_candidates.len());
        for (rank, (entry, _cos)) in vec_candidates.into_iter().enumerate() {
            vec_rank_by_id.insert(entry.id.clone(), rank);
            if seen_ids.insert(entry.id.clone()) {
                unified.push(entry);
            }
        }

        if unified.is_empty() {
            return Ok(Vec::new());
        }

        // Signal 2: Symbol-aware shingle Jaccard rank across unified candidates
        let doc_texts: Vec<String> = unified
            .iter()
            .map(|e| format!("{} {}", e.title, e.content))
            .collect();
        let mut jac_pairs: Vec<(usize, f64)> = doc_texts
            .iter()
            .enumerate()
            .map(|(idx, text)| (idx, shingle_jaccard(trimmed, text)))
            .collect();
        jac_pairs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut jac_rank_map: HashMap<usize, usize> = HashMap::with_capacity(jac_pairs.len());
        for (rank, (orig_idx, sim)) in jac_pairs.into_iter().enumerate() {
            if sim > 0.0 {
                jac_rank_map.insert(orig_idx, rank);
            }
        }

        // Signal 4 (Optional): Cached 4-bit `ColBERT MaxSim` token-level late-interaction rerank
        let maxsim_scores: Vec<f64> = match model_opt.as_deref() {
            Some(m) => {
                let doc_refs: Vec<&str> = doc_texts.iter().map(String::as_str).collect();
                m.maxsim_scores(trimmed, &doc_refs)
            }
            None => Vec::new(),
        };

        let mut scored: Vec<ScoredMemoryHit> = unified
            .into_iter()
            .enumerate()
            .map(|(idx, entry)| {
                let stale_paths = workspace_dir
                    .map(|ws| find_missing_workspace_paths(ws, &entry.content))
                    .unwrap_or_default();
                let ref_ts = entry.updated_at.unwrap_or(entry.created_at);
                let age_days = (now - ref_ts).num_hours().max(0) as f64 / 24.0;
                let is_proj = project_scope.is_some_and(|ps| entry.scope == ps);
                let bm25_rank = bm25_rank_by_id.get(&entry.id).copied();
                let vec_rank = vec_rank_by_id.get(&entry.id).copied();
                let base_score = hybrid_memory_score_with_vector(
                    bm25_rank,
                    jac_rank_map.get(&idx).copied(),
                    vec_rank,
                    age_days,
                    MemoryKind::from_str_loose(&entry.kind),
                    entry.salience,
                    entry.access_count,
                    is_proj,
                    !stale_paths.is_empty(),
                );
                let maxsim_mult = 1.0
                    + MODEL2VEC_MAXSIM_RERANK_WEIGHT
                        * maxsim_scores.get(idx).copied().unwrap_or(0.0);
                let epistemic =
                    Opinion::from_stored(entry.belief, entry.uncertainty).epistemic_strength();
                let belief_mult = 0.75 + 0.35 * epistemic;
                let stale_dep_mult = match entry.needs_reverification {
                    true => MEMORY_REVERIFICATION_PENALTY,
                    false => 1.0,
                };
                let score = base_score * maxsim_mult * belief_mult * stale_dep_mult;
                ScoredMemoryHit {
                    entry,
                    score,
                    stale_paths,
                }
            })
            .collect();

        if min_score > 0.0 {
            scored.retain(|h| h.score >= min_score);
        }
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(cap);

        // ACT-R access reinforcement on returned hits
        let hit_ids: Vec<String> = scored.iter().map(|h| h.entry.id.clone()).collect();
        let _ = self.with_conn(|conn| {
            for id in &hit_ids {
                let _ = conn.execute(
                    "UPDATE memory_entries SET access_count = access_count + 1, last_accessed_at = ?1 WHERE id = ?2",
                    params![now_str, id],
                );
            }
            Ok(())
        });
        for hit in &mut scored {
            hit.entry.access_count += 1;
            hit.entry.last_accessed_at = Some(now);
        }

        if let Ok(mut qc) = self.query_cache.lock() {
            qc.put(
                rev,
                &scope_cache_key,
                include_global,
                show_forgotten,
                min_score,
                cap,
                trimmed,
                scored.clone(),
            );
        }

        Ok(scored)
    }

    /// MemKernel-style MVCC Cold History lookup: runs active `search_memory_hybrid_opts` PLUS
    /// recalls matching explicitly-superseded historical rows (`archived = 1`, `valid_until IS NOT NULL`,
    /// `forgotten_at IS NULL`, non-tombstone) discounted by `MVCC_SUPERSEDED_COARSE_PENALTY` and
    /// annotated with `[SUPERSEDED on YYYY-MM-DD]` so historical change queries see both live and
    /// prior values without polluting normal active searches.
    pub fn search_memory_with_mvcc_history(
        &self,
        query: &str,
        project_scope: Option<&str>,
        include_global: bool,
        workspace_dir: Option<&Path>,
        limit: usize,
    ) -> Result<Vec<ScoredMemoryHit>> {
        let cap = limit.clamp(1, 50);
        let mut hits = self.search_memory_hybrid_opts(
            query,
            project_scope,
            include_global,
            workspace_dir,
            cap,
            0.0,
            false,
        )?;
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(hits);
        }

        let raw_q_terms = crate::algorithms::filter_query_terms(trimmed);
        let topic_terms: Vec<String> = raw_q_terms
            .iter()
            .filter(|t| {
                !zenko_core::MEMORY_HISTORY_QUERY_CUES
                    .iter()
                    .any(|cue| cue.split_ascii_whitespace().any(|w| w == t.as_str()))
            })
            .cloned()
            .collect();
        let q_terms = match topic_terms.is_empty() {
            true => raw_q_terms,
            false => topic_terms,
        };
        if q_terms.is_empty() {
            return Ok(hits);
        }
        let archived_rows: Vec<MemoryEntry> = self.with_conn(|conn| {
            let mut sql = format!(
                "SELECT {MEMORY_SELECT_COLS}
                 FROM memory_entries
                 WHERE archived = 1 AND valid_until IS NOT NULL AND forgotten_at IS NULL
                   AND kind != ?"
            );
            let mut binds: Vec<rusqlite::types::Value> = vec![rusqlite::types::Value::Text(
                MEMORY_KIND_SUPPRESSION_TOMBSTONE.to_string(),
            )];
            match (project_scope, include_global) {
                (Some(ps), true) => {
                    sql.push_str(" AND (scope = ? OR scope = ?)");
                    binds.push(rusqlite::types::Value::Text(ps.to_string()));
                    binds.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (Some(ps), false) => {
                    sql.push_str(" AND scope = ?");
                    binds.push(rusqlite::types::Value::Text(ps.to_string()));
                }
                (None, false) => {
                    sql.push_str(" AND scope = ?");
                    binds.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (None, true) => {}
            }
            sql.push_str(" ORDER BY valid_until DESC LIMIT 48");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(binds), row_to_memory)?;
            Ok(rows.flatten().collect())
        })?;

        let existing_ids: std::collections::HashSet<String> =
            hits.iter().map(|h| h.entry.id.clone()).collect();
        let top_active = hits.first().map(|h| h.score).unwrap_or(0.60).max(0.30);
        for mut entry in archived_rows {
            if existing_ids.contains(&entry.id) {
                continue;
            }
            let doc_text = format!("{} {}", entry.title, entry.content);
            let overlap = relaxed_term_overlap(&q_terms, &doc_text);
            if overlap < MEMORY_RELAXED_MIN_OVERLAP {
                continue;
            }
            let date_str = entry
                .valid_until
                .or(entry.updated_at)
                .unwrap_or(entry.created_at)
                .format("%Y-%m-%d")
                .to_string();
            let tag = format!("{}{date_str}] ", zenko_core::MVCC_SUPERSEDED_TAG_PREFIX);
            if !entry.title.starts_with(zenko_core::MVCC_SUPERSEDED_TAG_PREFIX) {
                entry.title = format!("{tag}{}", entry.title);
            }
            let hist_score =
                (top_active * overlap - zenko_core::MVCC_SUPERSEDED_COARSE_PENALTY).max(0.05);
            hits.push(ScoredMemoryHit {
                entry,
                score: hist_score,
                stale_paths: Vec::new(),
            });
        }

        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(cap);
        Ok(hits)
    }

    /// Bi-temporal point-in-time memory recall: returns memories (including superseded historical
    /// rows) whose validity interval `[valid_from, valid_until)` contains `as_of`, excluding
    /// erasure tombstones and empty `[t, t)` quarantined claims.
    pub fn search_memory_as_of(
        &self,
        query: &str,
        as_of: DateTime<Utc>,
        project_scope: Option<&str>,
        include_global: bool,
        limit: usize,
    ) -> Result<Vec<ScoredMemoryHit>> {
        let cap = limit.clamp(1, 50);
        let trimmed = query.trim();
        let candidates: Vec<MemoryEntry> = self.with_conn(|conn| {
            let mut sql = format!(
                "SELECT {MEMORY_SELECT_COLS} FROM memory_entries WHERE kind != ?"
            );
            let mut bind_vals: Vec<rusqlite::types::Value> = vec![
                rusqlite::types::Value::Text(MEMORY_KIND_SUPPRESSION_TOMBSTONE.to_string()),
            ];
            match (project_scope, include_global) {
                (Some(ps), true) => {
                    sql.push_str(" AND (scope = ? OR scope = ?)");
                    bind_vals.push(rusqlite::types::Value::Text(ps.to_string()));
                    bind_vals.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (Some(ps), false) => {
                    sql.push_str(" AND scope = ?");
                    bind_vals.push(rusqlite::types::Value::Text(ps.to_string()));
                }
                (None, false) => {
                    sql.push_str(" AND scope = ?");
                    bind_vals.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (None, true) => {}
            }
            sql.push_str(" ORDER BY COALESCE(valid_from, created_at) DESC LIMIT 1024");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind_vals), row_to_memory)?;
            Ok(rows.flatten().collect())
        })?;

        let valid_entries: Vec<MemoryEntry> = candidates
            .into_iter()
            .filter(|e| {
                let eff_from = e.valid_from.unwrap_or(e.created_at);
                let after_start = eff_from <= as_of;
                let before_end = e.valid_until.is_none_or(|until| until > as_of);
                after_start && before_end
            })
            .collect();
        if valid_entries.is_empty() {
            return Ok(Vec::new());
        }

        let plan = build_fts5_query_plan(trimmed);
        let doc_texts: Vec<String> = valid_entries
            .iter()
            .map(|e| format!("{} {} {}", e.title, e.content, e.claim_key.as_deref().unwrap_or("")))
            .collect();
        let maxsim_scores: Vec<f64> = match (trimmed.is_empty(), global_model2vec()) {
            (false, Some(m)) => {
                let refs: Vec<&str> = doc_texts.iter().map(String::as_str).collect();
                m.maxsim_scores(trimmed, &refs)
            }
            _ => Vec::new(),
        };

        let mut scored: Vec<ScoredMemoryHit> = valid_entries
            .into_iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let epistemic =
                    Opinion::from_stored(entry.belief, entry.uncertainty).epistemic_strength();
                let text = &doc_texts[idx];
                let score = match trimmed.is_empty() {
                    true => (0.5 + epistemic) * entry.salience,
                    false => {
                        let jac = shingle_jaccard(trimmed, text);
                        let overlap = relaxed_term_overlap(&plan.signal_terms, text);
                        let maxsim = maxsim_scores.get(idx).copied().unwrap_or(0.0);
                        let rel = jac * 1.4 + overlap * 1.2 + maxsim * 1.1;
                        if rel <= 0.0 {
                            return None;
                        }
                        rel * (0.70 + 0.40 * epistemic) * (0.85 + 0.15 * entry.salience.min(2.0))
                    }
                };
                Some(ScoredMemoryHit {
                    entry,
                    score,
                    stale_paths: Vec::new(),
                })
            })
            .collect();
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        scored.truncate(cap);
        Ok(scored)
    }

    pub fn list_memories(&self, limit: usize) -> Result<Vec<MemoryEntry>> {
        self.list_memories_scoped(None, true, false, limit)
    }

    /// Lists active erasure suppression tombstones (`kind = 'suppression_tombstone'`) so
    /// Dream consolidation and hygiene never resurrect explicitly forgotten topics.
    pub fn list_suppression_tombstones(&self, limit: usize) -> Result<Vec<MemoryEntry>> {
        self.with_conn(|conn| {
            let sql = format!(
                "SELECT {MEMORY_SELECT_COLS}
                 FROM memory_entries
                 WHERE archived = 0 AND kind = ?1
                 ORDER BY created_at DESC LIMIT ?2"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(
                params![MEMORY_KIND_SUPPRESSION_TOMBSTONE, limit.clamp(1, 500) as i64],
                row_to_memory,
            )?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn list_memories_scoped(
        &self,
        project_scope: Option<&str>,
        include_global: bool,
        include_archived: bool,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>> {
        self.with_conn(|conn| {
            let mut sql = format!("SELECT {MEMORY_SELECT_COLS} FROM memory_entries WHERE 1=1");
            let mut bind_vals: Vec<rusqlite::types::Value> = Vec::new();
            if !include_archived {
                let now_str = Utc::now().to_rfc3339();
                sql.push_str(
                    " AND archived = 0 AND forgotten_at IS NULL AND (forget_after IS NULL OR forget_after > ?)",
                );
                bind_vals.push(rusqlite::types::Value::Text(now_str));
            }
            match (project_scope, include_global) {
                (Some(ps), true) => {
                    sql.push_str(" AND (scope = ? OR scope = ?)");
                    bind_vals.push(rusqlite::types::Value::Text(ps.to_string()));
                    bind_vals.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (Some(ps), false) => {
                    sql.push_str(" AND scope = ?");
                    bind_vals.push(rusqlite::types::Value::Text(ps.to_string()));
                }
                (None, false) => {
                    sql.push_str(" AND scope = ?");
                    bind_vals.push(rusqlite::types::Value::Text(MEMORY_SCOPE_GLOBAL.to_string()));
                }
                (None, true) => {}
            }
            sql.push_str(" ORDER BY created_at DESC LIMIT ?");
            bind_vals.push(rusqlite::types::Value::Integer(limit.clamp(1, 200) as i64));

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind_vals), row_to_memory)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Stage-0 zero-LLM deterministic hygiene:
    /// 1. Oldest-first SQL sweep archiving dormant low-salience entries older than `MEMORY_ARCHIVE_INACTIVE_DAYS`
    ///    (never cut off by recent-200 caps even on multi-month 24/7 databases).
    /// 2. Live workspace path staleness check with bounded salience demotion (`MEMORY_STALE_SALIENCE_DEMOTION`).
    /// 3. SimHash + Jaccard near-duplicate archival within each scope.
    pub fn run_memory_hygiene(&self, workspace_dir: Option<&Path>) -> Result<MemoryHygieneReport> {
        let mut report = MemoryHygieneReport::default();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let cutoff = (now - Duration::days(MEMORY_ARCHIVE_INACTIVE_DAYS)).to_rfc3339();

        // Pass 1: Dedicated oldest-first archival of dormant low-salience memories
        // (suppression tombstones are explicitly exempted so erasure guarantees never expire).
        let dormant_ids: Vec<String> = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id FROM memory_entries
                 WHERE archived = 0
                   AND kind != ?3
                   AND access_count = 0
                   AND salience <= ?1
                   AND COALESCE(last_accessed_at, updated_at, created_at) < ?2
                 ORDER BY created_at ASC
                 LIMIT 500",
            )?;
            let rows = stmt.query_map(
                params![
                    MEMORY_ARCHIVE_MAX_SALIENCE,
                    cutoff,
                    MEMORY_KIND_SUPPRESSION_TOMBSTONE
                ],
                |r| r.get(0),
            )?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        for id in dormant_ids {
            if self.archive_memory(&id).unwrap_or(false) {
                report.entries_archived += 1;
            }
        }

        // Pass 2: Active scan (up to 500 entries) for stale-path demotion + SimHash/Jaccard dedup
        let entries: Vec<MemoryEntry> = self.with_conn(|conn| {
            let sql = format!(
                "SELECT {MEMORY_SELECT_COLS}
                 FROM memory_entries
                 WHERE archived = 0
                 ORDER BY created_at DESC LIMIT 500"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], row_to_memory)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;

        let mut kept: Vec<(String, String, u64, String)> = Vec::new();
        for e in entries {
            if e.kind == MEMORY_KIND_SUPPRESSION_TOMBSTONE {
                continue;
            }
            if let Some(ws) = workspace_dir
                && !find_missing_workspace_paths(ws, &e.content).is_empty() {
                    report.stale_flagged += 1;
                    let demoted = (e.salience - MEMORY_STALE_SALIENCE_DEMOTION).max(0.2);
                    if (demoted - e.salience).abs() > f64::EPSILON {
                        let _ = self.with_conn(|conn| {
                            conn.execute(
                                "UPDATE memory_entries SET salience = ?1, updated_at = ?2 WHERE id = ?3",
                                params![demoted, now_str, e.id],
                            )?;
                            Ok(())
                        });
                    }
                }

            let text = format!("{} {}", e.title, e.content);
            let hash = match e.content_simhash {
                0 => compute_simhash64(&text),
                h => h,
            };
            let is_dup = kept.iter().any(|(_, sc, kh, kt)| {
                sc == &e.scope
                    && hamming_distance(hash, *kh) <= MEMORY_DEDUP_SIMHASH_MAX_HAMMING
                    && shingle_jaccard(&text, kt) >= MEMORY_DEDUP_JACCARD_THRESHOLD
            });
            match is_dup {
                true => {
                    if self.archive_memory(&e.id).unwrap_or(false) {
                        report.duplicates_merged += 1;
                    }
                }
                false => kept.push((e.id, e.scope, hash, text)),
            }
        }
        Ok(report)
    }

    pub fn delete_memory(&self, id: &str) -> Result<bool> {
        if self.get_memory(id)?.is_some_and(|e| e.immutable) {
            return Err(ZenkoError::Storage(format!(
                "memory `{id}` is locked `immutable` — unlock it before deleting"
            )));
        }
        let n = self.with_conn(|conn| {
            conn.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![id])?;
            conn.execute("DELETE FROM memory_vectors WHERE entry_id = ?1", params![id])?;
            conn.execute(
                "DELETE FROM memory_entries WHERE id = ?1 AND immutable = 0",
                params![id],
            )
        })?;
        if n > 0 {
            self.bump_memory_revision();
            let uri = format!("{CONTEXT_URI_SCHEME}memories/{id}");
            let _ = self.purge_context_uri(&uri);
        }
        Ok(n > 0)
    }

    // ─── Cross-Session Recall (`session_events_fts`) ───────────────────────────

    /// Sub-millisecond cross-session FTS5 recall with 3-tier exact->split->relaxed planner and filters.
    pub fn search_sessions_fts(
        &self,
        filter: &SessionSearchFilter,
    ) -> Result<Vec<SessionSearchHit>> {
        let limit = filter
            .limit
            .unwrap_or(SESSION_SEARCH_DEFAULT_LIMIT)
            .clamp(1, SESSION_SEARCH_MAX_LIMIT);
        let plan = build_fts5_query_plan(&filter.query);
        if plan.exact_and.is_none() && plan.split_and.is_none() && plan.relaxed_or.is_none() {
            return Ok(Vec::new());
        }

        let mut results: Vec<SessionSearchHit> = Vec::new();
        let mut seen_events = std::collections::HashSet::new();

        self.with_conn(|conn| {
            let run_query = |fts_q: &str,
                             rem: usize,
                             require_overlap: bool,
                             out: &mut Vec<SessionSearchHit>,
                             seen: &mut std::collections::HashSet<String>|
             -> rusqlite::Result<()> {
                let mut sql = String::from(
                    "SELECT s.id, s.title, s.channel, s.workspace_dir, e.id, e.role,
                            snippet(session_events_fts, 3, '', '', '...', 24) AS snip,
                            bm25(session_events_fts) AS rank,
                            e.created_at
                     FROM session_events_fts f
                     JOIN session_events e ON e.id = f.event_id
                     JOIN sessions s ON s.id = f.session_id
                     WHERE session_events_fts MATCH ?",
                );
                let mut binds: Vec<rusqlite::types::Value> =
                    vec![rusqlite::types::Value::Text(fts_q.to_string())];

                if let Some(since) = filter.since {
                    sql.push_str(" AND e.created_at >= ?");
                    binds.push(rusqlite::types::Value::Text(since.to_rfc3339()));
                }
                if let Some(ref ch) = filter.channel
                    && !ch.trim().is_empty() && !ch.eq_ignore_ascii_case("all") {
                        sql.push_str(" AND s.channel = ?");
                        binds.push(rusqlite::types::Value::Text(ch.trim().to_string()));
                    }
                if let Some(ref ws) = filter.workspace_dir
                    && !ws.trim().is_empty() {
                        sql.push_str(" AND s.workspace_dir = ?");
                        binds.push(rusqlite::types::Value::Text(ws.trim().to_string()));
                    }
                if let Some(ref sid) = filter.session_id
                    && !sid.trim().is_empty() {
                        sql.push_str(" AND s.id = ?");
                        binds.push(rusqlite::types::Value::Text(sid.trim().to_string()));
                    }
                if let Some(ref ex_sid) = filter.exclude_session_id
                    && !ex_sid.trim().is_empty() {
                        sql.push_str(" AND s.id != ?");
                        binds.push(rusqlite::types::Value::Text(ex_sid.trim().to_string()));
                    }
                if let Some(ref role) = filter.role
                    && !role.trim().is_empty() && !role.eq_ignore_ascii_case("all") {
                        sql.push_str(" AND e.role = ?");
                        binds.push(rusqlite::types::Value::Text(role.trim().to_string()));
                    }

                sql.push_str(" ORDER BY rank ASC, e.created_at DESC LIMIT ?");
                binds.push(rusqlite::types::Value::Integer((rem * 2).max(8) as i64));

                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map(rusqlite::params_from_iter(binds), |r| {
                    Ok(SessionSearchHit {
                        session_id: r.get(0)?,
                        session_title: r.get(1)?,
                        channel: r.get(2)?,
                        workspace_dir: r.get(3)?,
                        event_id: r.get(4)?,
                        role: r.get(5)?,
                        snippet: r.get(6)?,
                        rank: r.get(7)?,
                        created_at: parse_dt(&r.get::<_, String>(8)?),
                    })
                })?;
                for hit in rows.flatten() {
                    if require_overlap
                        && relaxed_term_overlap(&plan.signal_terms, &hit.snippet)
                            < MEMORY_RELAXED_MIN_OVERLAP
                    {
                        continue;
                    }
                    if seen.insert(hit.event_id.clone()) {
                        out.push(hit);
                        if out.len() >= limit {
                            break;
                        }
                    }
                }
                Ok(())
            };

            if let Some(ref eq) = plan.exact_and {
                let _ = run_query(eq, limit, false, &mut results, &mut seen_events);
            }
            if results.len() < limit
                && let Some(ref sq) = plan.split_and {
                    let rem = limit.saturating_sub(results.len());
                    let _ = run_query(sq, rem, false, &mut results, &mut seen_events);
                }
            if results.len() < limit
                && let Some(ref rq) = plan.relaxed_or {
                    let rem = limit.saturating_sub(results.len());
                    let _ = run_query(rq, rem, true, &mut results, &mut seen_events);
                }
            Ok(())
        })?;

        Ok(results)
    }

    /// Hermes-style lineage traversal: expands ±`window` surrounding events around `event_id`
    /// on that session's active branch (or chronological event log) in sub-millisecond SQLite I/O.
    pub fn get_session_event_context(
        &self,
        event_id: &str,
        window: usize,
    ) -> Result<Option<SessionContextWindow>> {
        let sid_opt: Option<String> = self.with_conn(|conn| {
            conn.query_row(
                "SELECT session_id FROM session_events WHERE id = ?1",
                params![event_id],
                |r| r.get(0),
            )
            .optional()
        })?;
        let Some(sid) = sid_opt else {
            return Ok(None);
        };
        let Some(session) = self.get_session(&sid)? else {
            return Ok(None);
        };
        let mut events = self.get_active_branch(&sid)?;
        if !events.iter().any(|e| e.id == event_id) {
            events = self.list_all_session_events(&sid)?;
        }
        let Some(anchor_idx) = events.iter().position(|e| e.id == event_id) else {
            return Ok(None);
        };
        let rad = window.clamp(1, SESSION_CONTEXT_MAX_WINDOW);
        let start = anchor_idx.saturating_sub(rad);
        let end = (anchor_idx + rad + 1).min(events.len());
        let turns = events[start..end]
            .iter()
            .filter_map(|ev| {
                let text = extract_searchable_event_text(ev.role, ev.kind, &ev.content_json);
                if text.is_empty() && ev.id != event_id {
                    return None;
                }
                Some(SessionContextTurn {
                    event_id: ev.id.clone(),
                    role: ev.role.as_str().to_string(),
                    kind: ev.kind.as_str().to_string(),
                    text,
                    is_anchor: ev.id == event_id,
                    created_at: ev.created_at,
                })
            })
            .collect();

        Ok(Some(SessionContextWindow {
            session_id: session.id,
            session_title: session.title,
            channel: session.channel,
            workspace_dir: session.workspace_dir,
            anchor_event_id: event_id.to_string(),
            events: turns,
        }))
    }

    pub fn get_rollout_summary(
        &self,
        session_id: &str,
        expected_updated_at: &str,
    ) -> Result<Option<SessionRolloutSummary>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT session_id, scope, digest, session_updated_at, created_at
                 FROM session_rollout_summaries
                 WHERE session_id = ?1 AND session_updated_at = ?2",
                params![session_id, expected_updated_at],
                |r| {
                    Ok(SessionRolloutSummary {
                        session_id: r.get(0)?,
                        scope: r.get(1)?,
                        digest: r.get(2)?,
                        session_updated_at: r.get(3)?,
                        created_at: parse_dt(&r.get::<_, String>(4)?),
                    })
                },
            )
            .optional()
        })
    }

    pub fn upsert_rollout_summary(&self, summary: &SessionRolloutSummary) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO session_rollout_summaries
                 (session_id, scope, digest, session_updated_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    summary.session_id,
                    summary.scope,
                    summary.digest,
                    summary.session_updated_at,
                    summary.created_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    // ─── Autonomous Dream Consolidation Lease, Watermark & Audit Log ───────────

    /// Transactional time-bounded SQLite lease (Codex `codex-rs` pattern — self-heals on crash,
    /// immune to stale lockfiles). Uses an RAII `IMMEDIATE` transaction so any error automatically
    /// rolls back without leaving the shared connection stuck inside an open transaction.
    pub fn try_claim_dream_lease(&self, owner_token: &str, lease_secs: i64) -> Result<bool> {
        let now = Utc::now();
        let clamped_secs = lease_secs.clamp(30, 86_400 * 7);
        let expires = now + Duration::seconds(clamped_secs);
        self.with_conn(|conn| {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            let existing: Option<String> = tx
                .query_row(
                    "SELECT v FROM kv_state WHERE k = ?1",
                    params![DREAM_KV_LEASE_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            let occupied = existing
                .as_deref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .is_some_and(|v| {
                    let owner = v["owner"].as_str().unwrap_or("");
                    let exp = v["expires_at"].as_str().map(parse_dt).unwrap_or(now);
                    owner != owner_token && exp > now
                });
            if occupied {
                tx.rollback()?;
                return Ok(false);
            }
            let payload = serde_json::json!({
                "owner": owner_token,
                "expires_at": expires.to_rfc3339(),
            })
            .to_string();
            tx.execute(
                "INSERT OR REPLACE INTO kv_state (k, v, updated_at) VALUES (?1, ?2, ?3)",
                params![DREAM_KV_LEASE_KEY, payload, now.to_rfc3339()],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    pub fn release_dream_lease(&self, owner_token: &str) -> Result<()> {
        self.with_conn(|conn| {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT v FROM kv_state WHERE k = ?1",
                    params![DREAM_KV_LEASE_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            let owns = existing
                .as_deref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .is_some_and(|v| v["owner"].as_str() == Some(owner_token));
            if owns {
                conn.execute("DELETE FROM kv_state WHERE k = ?1", params![DREAM_KV_LEASE_KEY])?;
            }
            Ok(())
        })
    }

    pub fn is_dream_lease_active(&self) -> bool {
        let now = Utc::now();
        self.get_kv(DREAM_KV_LEASE_KEY)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .is_some_and(|v| {
                v["expires_at"].as_str().map(parse_dt).is_some_and(|e| e > now)
            })
    }

    /// Lists idle sessions updated after `since_ts` that have at least `min_events` events.
    pub fn list_sessions_for_dream(
        &self,
        since_ts: Option<&str>,
        min_events: usize,
        limit: usize,
    ) -> Result<Vec<Session>> {
        self.with_conn(|conn| {
            let mut sql = format!(
                "SELECT {SESSION_SELECT_COLS}
                 FROM sessions s
                 WHERE s.status = 'idle'
                   AND s.parent_session_id IS NULL
                   AND s.channel NOT IN (?, ?, ?)
                   AND (SELECT COUNT(*) FROM session_events e WHERE e.session_id = s.id AND e.role != 'system') >= ?"
            );
            let mut binds: Vec<rusqlite::types::Value> = vec![
                rusqlite::types::Value::Text(zenko_core::SESSION_CHANNEL_EPHEMERAL.into()),
                rusqlite::types::Value::Text(zenko_core::SESSION_CHANNEL_WORKFLOW.into()),
                rusqlite::types::Value::Text(zenko_core::SESSION_CHANNEL_DREAM.into()),
                rusqlite::types::Value::Integer(min_events as i64),
            ];
            if let Some(ts) = since_ts.map(str::trim).filter(|s| !s.is_empty()) {
                sql.push_str(" AND s.updated_at > ?");
                binds.push(rusqlite::types::Value::Text(ts.to_string()));
            }
            sql.push_str(" ORDER BY s.updated_at ASC LIMIT ?");
            binds.push(rusqlite::types::Value::Integer(limit.clamp(1, 50) as i64));

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(binds), row_to_session)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn insert_dream_run(&self, rec: &DreamRunRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO dream_runs
                 (id, trigger, status, model, sessions_scanned, memories_added, memories_merged, memories_archived, docs_patched, skills_proposed, diff_preview, detail, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    rec.id,
                    rec.trigger,
                    rec.status,
                    rec.model,
                    rec.sessions_scanned as i64,
                    rec.memories_added as i64,
                    rec.memories_merged as i64,
                    rec.memories_archived as i64,
                    rec.docs_patched as i64,
                    rec.skills_proposed as i64,
                    rec.diff_preview,
                    rec.detail,
                    rec.started_at.to_rfc3339(),
                    rec.finished_at.map(|t| t.to_rfc3339()),
                ],
            )?;
            Ok(())
        })
    }

    pub fn finish_dream_run(&self, rec: &DreamRunRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE dream_runs
                 SET status = ?1, model = ?2, sessions_scanned = ?3, memories_added = ?4,
                     memories_merged = ?5, memories_archived = ?6, docs_patched = ?7,
                     skills_proposed = ?8, diff_preview = ?9, detail = ?10, finished_at = ?11
                 WHERE id = ?12",
                params![
                    rec.status,
                    rec.model,
                    rec.sessions_scanned as i64,
                    rec.memories_added as i64,
                    rec.memories_merged as i64,
                    rec.memories_archived as i64,
                    rec.docs_patched as i64,
                    rec.skills_proposed as i64,
                    rec.diff_preview,
                    rec.detail,
                    rec.finished_at.map(|t| t.to_rfc3339()),
                    rec.id,
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_dream_runs(&self, limit: usize) -> Result<Vec<DreamRunRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, trigger, status, model, sessions_scanned, memories_added, memories_merged,
                        memories_archived, docs_patched, skills_proposed, diff_preview, detail, started_at, finished_at
                 FROM dream_runs ORDER BY started_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit.clamp(1, 50) as i64], |r| {
                Ok(DreamRunRecord {
                    id: r.get(0)?,
                    trigger: r.get(1)?,
                    status: r.get(2)?,
                    model: r.get(3)?,
                    sessions_scanned: r.get::<_, i64>(4)?.max(0) as usize,
                    memories_added: r.get::<_, i64>(5)?.max(0) as usize,
                    memories_merged: r.get::<_, i64>(6)?.max(0) as usize,
                    memories_archived: r.get::<_, i64>(7)?.max(0) as usize,
                    docs_patched: r.get::<_, i64>(8)?.max(0) as usize,
                    skills_proposed: r.get::<_, i64>(9).unwrap_or(0).max(0) as usize,
                    diff_preview: r.get(10)?,
                    detail: r.get(11)?,
                    started_at: parse_dt(&r.get::<_, String>(12)?),
                    finished_at: r.get::<_, Option<String>>(13)?.map(|s| parse_dt(&s)),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Escapes SQL `LIKE` wildcards (`\`, `%`, `_`) deterministically without regex.
    fn escape_like_pattern(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len() + 8);
        for ch in raw.chars() {
            match ch {
                '\\' | '%' | '_' => {
                    out.push('\\');
                    out.push(ch);
                }
                other => out.push(other),
            }
        }
        format!("%{out}%")
    }

    /// Multi-layer SQLite semantic erasure across 5 durable database layers:
    /// 1. `sqlite_memory_entries` (`memory_entries` + `memory_fts` + `memory_vectors`, excluding tombstones)
    /// 2. `sqlite_memory_faqs` (`memory_faqs`)
    /// 3. `sqlite_session_vars` (`session_vars`)
    /// 4. `sqlite_session_events` (in-place redaction preserving `parent_id` DAG + `session_events_fts` + `session_archives`)
    /// 5. `sqlite_context_graph` (`context_relations` + `context_aliases` + `context_tier_cache` + `tool_jargon_aliases`)
    ///
    /// When `!dry_run`, also records a durable `SuppressionTombstone` so Dream consolidation
    /// never resurrects the erased topic.
    pub fn scrub_semantic_across_tables(
        &self,
        query: &str,
        receipt_id: &str,
        reason: &str,
        dry_run: bool,
    ) -> Result<(Vec<zenko_core::ErasureLayerSummary>, bool)> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(ZenkoError::Tool("erasure query must not be empty".into()));
        }
        let needle = trimmed.to_ascii_lowercase();
        let pat = Self::escape_like_pattern(&needle);
        let marker = format!("{} receipt={receipt_id}]", zenko_core::ERASURE_MARKER_PREFIX);
        let redacted_event_json = serde_json::json!({
            "text": marker,
            "erased": true,
            "receipt_id": receipt_id,
        })
        .to_string();

        let (layers, tombstone_created) = self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;

            // Layer 1: memory_entries (+ memory_fts + memory_vectors)
            let mem_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM memory_entries
                     WHERE kind != ?1
                       AND (LOWER(title) LIKE ?2 ESCAPE '\\' OR LOWER(content) LIKE ?2 ESCAPE '\\')",
                )?;
                let rows = stmt.query_map(
                    params![MEMORY_KIND_SUPPRESSION_TOMBSTONE, &pat],
                    |r| r.get::<_, String>(0),
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let mut mem_scrubbed = 0usize;
            if !dry_run {
                for id in &mem_ids {
                    let _ = tx.execute("DELETE FROM memory_fts WHERE entry_id = ?1", params![id]);
                    let _ = tx.execute("DELETE FROM memory_vectors WHERE entry_id = ?1", params![id]);
                    let n = tx.execute("DELETE FROM memory_entries WHERE id = ?1", params![id])?;
                    mem_scrubbed = mem_scrubbed.saturating_add(n);
                    let mem_uri = format!("{CONTEXT_URI_SCHEME}memories/{id}");
                    let _ = super::context_graph::purge_context_uri_in_conn(&tx, &mem_uri);
                }
            }

            // Layer 2: memory_faqs
            let faq_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM memory_faqs
                     WHERE LOWER(question) LIKE ?1 ESCAPE '\\'
                        OR LOWER(variants_json) LIKE ?1 ESCAPE '\\'
                        OR LOWER(answer) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let faq_scrubbed = match dry_run || faq_matched == 0 {
                true => 0,
                false => tx.execute(
                    "DELETE FROM memory_faqs
                     WHERE LOWER(question) LIKE ?1 ESCAPE '\\'
                        OR LOWER(variants_json) LIKE ?1 ESCAPE '\\'
                        OR LOWER(answer) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                )?,
            };

            // Layer 3: session_vars
            let var_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM session_vars
                     WHERE LOWER(var_key) LIKE ?1 ESCAPE '\\'
                        OR LOWER(summary) LIKE ?1 ESCAPE '\\'
                        OR LOWER(value) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let var_scrubbed = match dry_run || var_matched == 0 {
                true => 0,
                false => tx.execute(
                    "DELETE FROM session_vars
                     WHERE LOWER(var_key) LIKE ?1 ESCAPE '\\'
                        OR LOWER(summary) LIKE ?1 ESCAPE '\\'
                        OR LOWER(value) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                )?,
            };

            // Layer 4: session_events (in-place preserving parent_id DAG) + session_events_fts + session_archives
            let event_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM session_events
                     WHERE LOWER(content_json) LIKE ?1 ESCAPE '\\'",
                )?;
                let rows = stmt.query_map(params![&pat], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let archive_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM session_archives
                     WHERE LOWER(l0_abstract) LIKE ?1 ESCAPE '\\'
                        OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'
                        OR LOWER(body) LIKE ?1 ESCAPE '\\'",
                )?;
                let rows = stmt.query_map(params![&pat], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let ev_matched = event_ids.len().saturating_add(archive_ids.len());
            let mut ev_scrubbed = 0usize;
            if !dry_run {
                for eid in &event_ids {
                    let n = tx.execute(
                        "UPDATE session_events SET content_json = ?1 WHERE id = ?2",
                        params![&redacted_event_json, eid],
                    )?;
                    let _ = tx.execute(
                        "DELETE FROM session_events_fts WHERE event_id = ?1",
                        params![eid],
                    );
                    ev_scrubbed = ev_scrubbed.saturating_add(n);
                }
                for aid in &archive_ids {
                    let n = tx.execute(
                        "UPDATE session_archives
                         SET l0_abstract = ?1, l1_overview = ?1, body = ?1
                         WHERE id = ?2",
                        params![&marker, aid],
                    )?;
                    ev_scrubbed = ev_scrubbed.saturating_add(n);
                }
            }

            // Layer 5: context_relations, context_aliases, context_tier_cache, tool_jargon_aliases
            let rel_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM context_relations
                     WHERE LOWER(from_uri) LIKE ?1 ESCAPE '\\'
                        OR LOWER(to_uri) LIKE ?1 ESCAPE '\\'
                        OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let alias_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM context_aliases
                     WHERE LOWER(alias_uri) LIKE ?1 ESCAPE '\\'
                        OR LOWER(canonical_uri) LIKE ?1 ESCAPE '\\'
                        OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let tier_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM context_tier_cache
                     WHERE LOWER(uri) LIKE ?1 ESCAPE '\\'
                        OR LOWER(title) LIKE ?1 ESCAPE '\\'
                        OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\'
                        OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let jargon_matched: usize = tx
                .query_row(
                    "SELECT COUNT(*) FROM tool_jargon_aliases
                     WHERE LOWER(stem) LIKE ?1 ESCAPE '\\'",
                    params![&pat],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            let derived_count_sqls = [
                "SELECT COUNT(*) FROM mental_models WHERE LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\' OR LOWER(source_uris_json) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_outcomes WHERE LOWER(uri) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_coaccess_pairs WHERE LOWER(uri_a) LIKE ?1 ESCAPE '\\' OR LOWER(uri_b) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM tame_trust_ledger WHERE LOWER(uri) LIKE ?1 ESCAPE '\\' OR LOWER(last_violation_reason) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM research_topics WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM research_chunks WHERE LOWER(heading) LIKE ?1 ESCAPE '\\' OR LOWER(content) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM mounted_resources WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM host_app_patterns WHERE LOWER(intent_key) LIKE ?1 ESCAPE '\\' OR LOWER(label) LIKE ?1 ESCAPE '\\' OR LOWER(notes) LIKE ?1 ESCAPE '\\'",
            ];
            let mut derived_matched = 0usize;
            for sql in derived_count_sqls {
                let c: i64 = tx.query_row(sql, params![&pat], |r| r.get(0)).unwrap_or(0);
                derived_matched = derived_matched.saturating_add(c.max(0) as usize);
            }
            let graph_matched = rel_matched
                .saturating_add(alias_matched)
                .saturating_add(tier_matched)
                .saturating_add(jargon_matched)
                .saturating_add(derived_matched);
            let mut graph_scrubbed = 0usize;
            if !dry_run && graph_matched > 0 {
                for del_sql in [
                    "DELETE FROM context_relations WHERE LOWER(from_uri) LIKE ?1 ESCAPE '\\' OR LOWER(to_uri) LIKE ?1 ESCAPE '\\' OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM context_aliases WHERE LOWER(alias_uri) LIKE ?1 ESCAPE '\\' OR LOWER(canonical_uri) LIKE ?1 ESCAPE '\\' OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM context_tier_cache WHERE LOWER(uri) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM tool_jargon_aliases WHERE LOWER(stem) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM mental_models WHERE LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\' OR LOWER(source_uris_json) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM context_outcomes WHERE LOWER(uri) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM context_coaccess_pairs WHERE LOWER(uri_a) LIKE ?1 ESCAPE '\\' OR LOWER(uri_b) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM tame_trust_ledger WHERE LOWER(uri) LIKE ?1 ESCAPE '\\' OR LOWER(last_violation_reason) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM research_fts WHERE LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(content) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM research_chunks WHERE LOWER(heading) LIKE ?1 ESCAPE '\\' OR LOWER(content) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM research_topics WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM mounted_resources WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                    "DELETE FROM host_app_patterns WHERE LOWER(intent_key) LIKE ?1 ESCAPE '\\' OR LOWER(label) LIKE ?1 ESCAPE '\\' OR LOWER(notes) LIKE ?1 ESCAPE '\\'",
                ] {
                    graph_scrubbed = graph_scrubbed.saturating_add(tx.execute(del_sql, params![&pat])?);
                }
            }

            // Record durable SuppressionTombstone directly (skipping memory_fts so it never surfaces in search)
            let mut tomb = false;
            if !dry_run {
                let now_str = Utc::now().to_rfc3339();
                let tomb_id = zenko_core::new_id();
                let clean_reason = match reason.trim().is_empty() {
                    true => "semantic erasure".to_string(),
                    false => zenko_core::compact_preview(reason.trim(), 96),
                };
                let title = format!("Suppressed erased topic ({receipt_id})");
                let content = format!(
                    "User/agent explicitly {}{trimmed}` (receipt `{receipt_id}`, reason: {clean_reason}). Do not re-extract or re-persist this topic during Dream consolidation.",
                    zenko_core::TOMBSTONE_TOPIC_PREFIX
                );
                let inserted = tx.execute(
                    "INSERT INTO memory_entries (id, scope, kind, title, content, salience, created_at, updated_at, category, owner_scope, immutable)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0.1, ?6, ?6, 'policy', 'global', 1)",
                    params![
                        tomb_id,
                        MEMORY_SCOPE_GLOBAL,
                        MEMORY_KIND_SUPPRESSION_TOMBSTONE,
                        title,
                        content,
                        now_str
                    ],
                )?;
                tomb = inserted > 0;
            }

            tx.commit()?;
            Ok((
                vec![
                    zenko_core::ErasureLayerSummary {
                        layer: "sqlite_memory_entries".into(),
                        matched: mem_ids.len(),
                        scrubbed: mem_scrubbed,
                    },
                    zenko_core::ErasureLayerSummary {
                        layer: "sqlite_memory_faqs".into(),
                        matched: faq_matched,
                        scrubbed: faq_scrubbed,
                    },
                    zenko_core::ErasureLayerSummary {
                        layer: "sqlite_session_vars".into(),
                        matched: var_matched,
                        scrubbed: var_scrubbed,
                    },
                    zenko_core::ErasureLayerSummary {
                        layer: "sqlite_session_events".into(),
                        matched: ev_matched,
                        scrubbed: ev_scrubbed,
                    },
                    zenko_core::ErasureLayerSummary {
                        layer: "sqlite_context_graph".into(),
                        matched: graph_matched,
                        scrubbed: graph_scrubbed,
                    },
                ],
                tomb,
            ))
        })?;

        Ok((layers, tombstone_created))
    }

    /// Post-scrub zero-residue verification across all durable SQLite tables (excluding tombstones).
    pub fn count_semantic_residue(&self, query: &str) -> Result<usize> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Ok(0);
        }
        let pat = Self::escape_like_pattern(&needle);
        self.with_conn(|conn| {
            let mut total = 0usize;
            let q_mem: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM memory_entries
                     WHERE kind != ?1
                       AND (LOWER(title) LIKE ?2 ESCAPE '\\' OR LOWER(content) LIKE ?2 ESCAPE '\\')",
                    params![MEMORY_KIND_SUPPRESSION_TOMBSTONE, &pat],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            total = total.saturating_add(q_mem.max(0) as usize);

            for sql in [
                "SELECT COUNT(*) FROM memory_faqs WHERE LOWER(question) LIKE ?1 ESCAPE '\\' OR LOWER(variants_json) LIKE ?1 ESCAPE '\\' OR LOWER(answer) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM session_vars WHERE LOWER(var_key) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\' OR LOWER(value) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM session_events WHERE LOWER(content_json) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM session_archives WHERE LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\' OR LOWER(body) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_relations WHERE LOWER(from_uri) LIKE ?1 ESCAPE '\\' OR LOWER(to_uri) LIKE ?1 ESCAPE '\\' OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_aliases WHERE LOWER(alias_uri) LIKE ?1 ESCAPE '\\' OR LOWER(canonical_uri) LIKE ?1 ESCAPE '\\' OR LOWER(reason) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_tier_cache WHERE LOWER(uri) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM tool_jargon_aliases WHERE LOWER(stem) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM mental_models WHERE LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\' OR LOWER(source_uris_json) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_outcomes WHERE LOWER(uri) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM context_coaccess_pairs WHERE LOWER(uri_a) LIKE ?1 ESCAPE '\\' OR LOWER(uri_b) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM tame_trust_ledger WHERE LOWER(uri) LIKE ?1 ESCAPE '\\' OR LOWER(last_violation_reason) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM research_topics WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(summary) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM research_chunks WHERE LOWER(heading) LIKE ?1 ESCAPE '\\' OR LOWER(content) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM mounted_resources WHERE LOWER(slug) LIKE ?1 ESCAPE '\\' OR LOWER(title) LIKE ?1 ESCAPE '\\' OR LOWER(l0_abstract) LIKE ?1 ESCAPE '\\' OR LOWER(l1_overview) LIKE ?1 ESCAPE '\\'",
                "SELECT COUNT(*) FROM host_app_patterns WHERE LOWER(intent_key) LIKE ?1 ESCAPE '\\' OR LOWER(label) LIKE ?1 ESCAPE '\\' OR LOWER(notes) LIKE ?1 ESCAPE '\\'",
            ] {
                let c: i64 = conn.query_row(sql, params![&pat], |r| r.get(0)).unwrap_or(0);
                total = total.saturating_add(c.max(0) as usize);
            }
            Ok(total)
        })
    }
}
