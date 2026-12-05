//! SQLite persistence for closed-loop Skill Telemetry (`skill_telemetry`) and reviewable
//! Dream/Agent Skill Patch Proposals (`skill_patch_proposals`).

use super::{SqliteStore, parse_dt};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use std::collections::BTreeSet;
use zenko_core::{
    Result, SKILL_LIFT_MIN_BASELINE_TURNS, SKILL_REGRESSION_FRICTION_DELTA,
    SKILL_REGRESSION_MIN_POST_PATCH_TURNS, SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD,
    SKILL_TELEMETRY_HIGH_FRICTION_RATE, SKILL_TELEMETRY_LOW_ADOPTION_RATE,
    SKILL_TELEMETRY_MIN_LOADED_FOR_FRICTION, SKILL_TELEMETRY_MIN_RECOMMENDED_FOR_ADOPTION,
    SkillAuthor, SkillHealthStatus, SkillLiftBaselineRecord, SkillPatchProposal,
    SkillPatchProposalStatus, SkillTelemetryRecord, new_id,
};

fn compute_skill_health(
    recommended_count: u64,
    loaded_count: u64,
    turns_with_retries: u64,
    baseline_friction_rate: Option<f64>,
    post_patch_loads: u64,
    post_patch_retries: u64,
) -> (f64, f64, SkillHealthStatus) {
    let adoption_rate = match recommended_count > 0 {
        true => (loaded_count as f64) / (recommended_count as f64),
        false => match loaded_count > 0 {
            true => 1.0,
            false => 0.0,
        },
    };
    let friction_rate = match loaded_count > 0 {
        true => (turns_with_retries as f64) / (loaded_count as f64),
        false => 0.0,
    };
    let regressed = baseline_friction_rate.is_some_and(|base| {
        post_patch_loads >= SKILL_REGRESSION_MIN_POST_PATCH_TURNS && {
            let post_rate = (post_patch_retries as f64) / (post_patch_loads as f64);
            post_rate >= base + SKILL_REGRESSION_FRICTION_DELTA
        }
    });
    let health = match () {
        _ if regressed => SkillHealthStatus::Regressed,
        _ if recommended_count == 0 && loaded_count == 0 => SkillHealthStatus::Unused,
        _ if loaded_count >= SKILL_TELEMETRY_MIN_LOADED_FOR_FRICTION
            && friction_rate >= SKILL_TELEMETRY_HIGH_FRICTION_RATE =>
        {
            SkillHealthStatus::HighFriction
        }
        _ if recommended_count >= SKILL_TELEMETRY_MIN_RECOMMENDED_FOR_ADOPTION
            && adoption_rate < SKILL_TELEMETRY_LOW_ADOPTION_RATE =>
        {
            SkillHealthStatus::LowAdoption
        }
        _ => SkillHealthStatus::Healthy,
    };
    (adoption_rate, friction_rate, health)
}

fn row_to_skill_telemetry(r: &rusqlite::Row<'_>) -> rusqlite::Result<SkillTelemetryRecord> {
    let recommended_count = r.get::<_, i64>(1)?.max(0) as u64;
    let loaded_count = r.get::<_, i64>(2)?.max(0) as u64;
    let turns_succeeded = r.get::<_, i64>(3)?.max(0) as u64;
    let turns_with_retries = r.get::<_, i64>(4)?.max(0) as u64;
    let total_tool_errors = r.get::<_, i64>(5)?.max(0) as u64;
    let baseline_friction_rate: Option<f64> = r.get(6)?;
    let post_patch_loads = r.get::<_, Option<i64>>(7)?.unwrap_or(0).max(0) as u64;
    let post_patch_retries = r.get::<_, Option<i64>>(8)?.unwrap_or(0).max(0) as u64;
    let patched_at = r.get::<_, Option<String>>(9)?.map(|s| parse_dt(&s));
    let (adoption_rate, friction_rate, health) = compute_skill_health(
        recommended_count,
        loaded_count,
        turns_with_retries,
        baseline_friction_rate,
        post_patch_loads,
        post_patch_retries,
    );
    Ok(SkillTelemetryRecord {
        slug: r.get(0)?,
        recommended_count,
        loaded_count,
        turns_succeeded,
        turns_with_retries,
        total_tool_errors,
        adoption_rate,
        friction_rate,
        health,
        baseline_friction_rate,
        post_patch_loads,
        post_patch_retries,
        patched_at,
        last_recommended_at: r.get::<_, Option<String>>(10)?.map(|s| parse_dt(&s)),
        last_loaded_at: r.get::<_, Option<String>>(11)?.map(|s| parse_dt(&s)),
        updated_at: parse_dt(&r.get::<_, String>(12)?),
        total_tokens_loaded: r.get::<_, Option<i64>>(13)?.unwrap_or(0).max(0) as u64,
        baseline_unloaded_turns: r.get::<_, Option<i64>>(14)?.unwrap_or(0).max(0) as u64,
        baseline_unloaded_succeeded: r.get::<_, Option<i64>>(15)?.unwrap_or(0).max(0) as u64,
        baseline_unloaded_retries: r.get::<_, Option<i64>>(16)?.unwrap_or(0).max(0) as u64,
        baseline_unloaded_tokens: r.get::<_, Option<i64>>(17)?.unwrap_or(0).max(0) as u64,
    })
}

fn row_to_patch_proposal(r: &rusqlite::Row<'_>) -> rusqlite::Result<SkillPatchProposal> {
    let sess_raw: String = r.get(8)?;
    let source_session_ids: Vec<String> = serde_json::from_str(&sess_raw).unwrap_or_default();
    Ok(SkillPatchProposal {
        id: r.get(0)?,
        slug: r.get(1)?,
        reason: r.get(2)?,
        old_text: r.get(3)?,
        new_text: r.get(4)?,
        diff_preview: r.get(5)?,
        author: SkillAuthor::from_str_loose(&r.get::<_, String>(6)?),
        status: SkillPatchProposalStatus::from_str_loose(&r.get::<_, String>(7)?),
        source_session_ids,
        created_at: parse_dt(&r.get::<_, String>(9)?),
        updated_at: parse_dt(&r.get::<_, String>(10)?),
    })
}

impl SqliteStore {
    /// Zero-LLM end-of-turn skill telemetry recorder (delegates to full observational lift tracker).
    pub fn record_turn_skill_telemetry(
        &self,
        recommended_slugs: &BTreeSet<String>,
        loaded_slugs: &BTreeSet<String>,
        turn_succeeded: bool,
        turn_tool_errors: u32,
    ) -> Result<()> {
        self.record_turn_skill_lift_observation(
            zenko_core::MEMORY_SCOPE_GLOBAL,
            recommended_slugs,
            loaded_slugs,
            turn_succeeded,
            turn_tool_errors,
            0,
        )
    }

    /// Zero-LLM end-of-turn observational Skill Lift recorder (single SQLite transaction):
    /// - Loaded skills record treatment outcome + token cost (`total_tokens_loaded`).
    /// - Recommended-but-unloaded skills record direct matched-control observations
    ///   (`baseline_unloaded_*`).
    /// - Turns with zero loaded skills update the rolling domain baseline (`skill_lift_baselines`).
    pub fn record_turn_skill_lift_observation(
        &self,
        scope: &str,
        recommended_slugs: &BTreeSet<String>,
        loaded_slugs: &BTreeSet<String>,
        turn_succeeded: bool,
        turn_tool_errors: u32,
        turn_total_tokens: u64,
    ) -> Result<()> {
        let now_str = Utc::now().to_rfc3339();
        let had_friction: i64 = match turn_tool_errors >= SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD {
            true => 1,
            false => 0,
        };
        let succ_inc: i64 = match turn_succeeded {
            true => 1,
            false => 0,
        };
        let err_inc = i64::from(turn_tool_errors);
        let tok_inc = i64::try_from(turn_total_tokens).unwrap_or(i64::MAX);
        let loaded_lower: BTreeSet<String> = loaded_slugs
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();

        self.with_conn(|conn| {
            for raw_slug in recommended_slugs {
                let slug = raw_slug.trim().to_ascii_lowercase();
                if slug.is_empty() {
                    continue;
                }
                let unloaded_inc: i64 = match loaded_lower.contains(&slug) {
                    true => 0,
                    false => 1,
                };
                let base_succ = succ_inc * unloaded_inc;
                let base_retry = had_friction * unloaded_inc;
                let base_tok = tok_inc * unloaded_inc;
                conn.execute(
                    "INSERT INTO skill_telemetry
                     (slug, recommended_count, loaded_count, turns_succeeded, turns_with_retries,
                      total_tool_errors, total_tokens_loaded, baseline_unloaded_turns,
                      baseline_unloaded_succeeded, baseline_unloaded_retries,
                      baseline_unloaded_tokens, last_recommended_at, last_loaded_at, updated_at)
                     VALUES (?1, 1, 0, 0, 0, 0, 0, ?2, ?3, ?4, ?5, ?6, NULL, ?6)
                     ON CONFLICT(slug) DO UPDATE SET
                        recommended_count = recommended_count + 1,
                        baseline_unloaded_turns = baseline_unloaded_turns + excluded.baseline_unloaded_turns,
                        baseline_unloaded_succeeded = baseline_unloaded_succeeded + excluded.baseline_unloaded_succeeded,
                        baseline_unloaded_retries = baseline_unloaded_retries + excluded.baseline_unloaded_retries,
                        baseline_unloaded_tokens = baseline_unloaded_tokens + excluded.baseline_unloaded_tokens,
                        last_recommended_at = excluded.last_recommended_at,
                        updated_at = excluded.updated_at",
                    params![slug, unloaded_inc, base_succ, base_retry, base_tok, now_str],
                )?;
            }

            for slug in &loaded_lower {
                conn.execute(
                    "INSERT INTO skill_telemetry
                     (slug, recommended_count, loaded_count, turns_succeeded, turns_with_retries,
                      total_tool_errors, total_tokens_loaded, last_recommended_at, last_loaded_at, updated_at)
                     VALUES (?1, 0, 1, ?2, ?3, ?4, ?5, NULL, ?6, ?6)
                     ON CONFLICT(slug) DO UPDATE SET
                        loaded_count = loaded_count + 1,
                        turns_succeeded = turns_succeeded + excluded.turns_succeeded,
                        turns_with_retries = turns_with_retries + excluded.turns_with_retries,
                        total_tool_errors = total_tool_errors + excluded.total_tool_errors,
                        total_tokens_loaded = total_tokens_loaded + excluded.total_tokens_loaded,
                        post_patch_loads = CASE WHEN patched_at IS NOT NULL THEN post_patch_loads + 1 ELSE post_patch_loads END,
                        post_patch_retries = CASE WHEN patched_at IS NOT NULL THEN post_patch_retries + excluded.turns_with_retries ELSE post_patch_retries END,
                        last_loaded_at = excluded.last_loaded_at,
                        updated_at = excluded.updated_at",
                    params![slug, succ_inc, had_friction, err_inc, tok_inc, now_str],
                )?;
            }

            // Record no-skill turns into the rolling domain baseline (`scope` + global fallback)
            if loaded_lower.is_empty() {
                let norm_scope = match scope.trim().is_empty() {
                    true => zenko_core::MEMORY_SCOPE_GLOBAL,
                    false => scope.trim(),
                };
                let mut scopes: Vec<&str> = vec![norm_scope];
                if norm_scope != zenko_core::MEMORY_SCOPE_GLOBAL {
                    scopes.push(zenko_core::MEMORY_SCOPE_GLOBAL);
                }
                for sc in scopes {
                    conn.execute(
                        "INSERT INTO skill_lift_baselines
                         (scope, turns_total, turns_succeeded, turns_with_retries, total_tokens, updated_at)
                         VALUES (?1, 1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(scope) DO UPDATE SET
                            turns_total = turns_total + 1,
                            turns_succeeded = turns_succeeded + excluded.turns_succeeded,
                            turns_with_retries = turns_with_retries + excluded.turns_with_retries,
                            total_tokens = total_tokens + excluded.total_tokens,
                            updated_at = excluded.updated_at",
                        params![sc, succ_inc, had_friction, tok_inc, now_str],
                    )?;
                }
            }
            Ok(())
        })
    }

    /// Loads the rolling no-skill observational baseline for `scope`, gracefully falling back
    /// to `"global"` when the project scope has fewer than `SKILL_LIFT_MIN_BASELINE_TURNS`.
    pub fn get_skill_lift_baseline(&self, scope: &str) -> Result<Option<SkillLiftBaselineRecord>> {
        self.with_conn(|conn| {
            let fetch = |sc: &str| -> rusqlite::Result<Option<SkillLiftBaselineRecord>> {
                conn.query_row(
                    "SELECT scope, turns_total, turns_succeeded, turns_with_retries, total_tokens, updated_at
                     FROM skill_lift_baselines WHERE scope = ?1",
                    params![sc],
                    |r| {
                        Ok(SkillLiftBaselineRecord {
                            scope: r.get(0)?,
                            turns_total: r.get::<_, i64>(1)?.max(0) as u64,
                            turns_succeeded: r.get::<_, i64>(2)?.max(0) as u64,
                            turns_with_retries: r.get::<_, i64>(3)?.max(0) as u64,
                            total_tokens: r.get::<_, i64>(4)?.max(0) as u64,
                            updated_at: parse_dt(&r.get::<_, String>(5)?),
                        })
                    },
                )
                .optional()
            };
            let trimmed = scope.trim();
            if !trimmed.is_empty() && trimmed != zenko_core::MEMORY_SCOPE_GLOBAL {
                if let Some(proj) = fetch(trimmed)?
                    && proj.turns_total >= SKILL_LIFT_MIN_BASELINE_TURNS
                {
                    return Ok(Some(proj));
                }
            }
            fetch(zenko_core::MEMORY_SCOPE_GLOBAL)
        })
    }

    /// Snapshots a skill's current friction rate as its capability-preserving baseline when a
    /// patch or manual edit lands, enabling automatic post-patch regression detection.
    pub fn record_skill_patch_baseline(&self, slug: &str) -> Result<()> {
        let norm_slug = slug.trim().to_ascii_lowercase();
        if norm_slug.is_empty() {
            return Ok(());
        }
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let prev: Option<(i64, i64)> = conn
                .query_row(
                    "SELECT loaded_count, turns_with_retries FROM skill_telemetry WHERE slug = ?1",
                    params![norm_slug],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let baseline = match prev {
                Some((loads, retries)) if loads > 0 => {
                    (retries.max(0) as f64) / (loads.max(1) as f64)
                }
                _ => 0.0,
            };
            conn.execute(
                "INSERT INTO skill_telemetry
                 (slug, recommended_count, loaded_count, turns_succeeded, turns_with_retries,
                  total_tool_errors, baseline_friction_rate, post_patch_loads, post_patch_retries,
                  patched_at, last_recommended_at, last_loaded_at, updated_at)
                 VALUES (?1, 0, 0, 0, 0, 0, ?2, 0, 0, ?3, NULL, NULL, ?3)
                 ON CONFLICT(slug) DO UPDATE SET
                    baseline_friction_rate = excluded.baseline_friction_rate,
                    post_patch_loads = 0,
                    post_patch_retries = 0,
                    patched_at = excluded.patched_at,
                    updated_at = excluded.updated_at",
                params![norm_slug, baseline, now_str],
            )?;
            Ok(())
        })
    }

    /// Lists per-skill telemetry ordered with regressed, high-friction, and low-adoption skills
    /// first, followed by most frequently loaded skills.
    pub fn list_skill_telemetry(&self) -> Result<Vec<SkillTelemetryRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT slug, recommended_count, loaded_count, turns_succeeded,
                        turns_with_retries, total_tool_errors, baseline_friction_rate,
                        post_patch_loads, post_patch_retries, patched_at,
                        last_recommended_at, last_loaded_at, updated_at,
                        total_tokens_loaded, baseline_unloaded_turns,
                        baseline_unloaded_succeeded, baseline_unloaded_retries,
                        baseline_unloaded_tokens
                 FROM skill_telemetry
                 ORDER BY loaded_count DESC, recommended_count DESC, slug ASC
                 LIMIT 256",
            )?;
            let mut rows: Vec<SkillTelemetryRecord> = stmt
                .query_map([], row_to_skill_telemetry)?
                .filter_map(std::result::Result::ok)
                .collect();
            rows.sort_by(|a, b| {
                let rank = |h: SkillHealthStatus| match h {
                    SkillHealthStatus::Regressed => 0u8,
                    SkillHealthStatus::HighFriction => 1u8,
                    SkillHealthStatus::LowAdoption => 2u8,
                    SkillHealthStatus::Healthy => 3u8,
                    SkillHealthStatus::Unused => 4u8,
                };
                rank(a.health)
                    .cmp(&rank(b.health))
                    .then_with(|| b.loaded_count.cmp(&a.loaded_count))
                    .then_with(|| b.recommended_count.cmp(&a.recommended_count))
                    .then_with(|| a.slug.cmp(&b.slug))
            });
            Ok(rows)
        })
    }

    /// Inserts (or deduplicates) a pending reviewable skill patch proposal.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_skill_patch_proposal(
        &self,
        slug: &str,
        reason: &str,
        old_text: &str,
        new_text: &str,
        diff_preview: &str,
        author: SkillAuthor,
        source_session_ids: &[String],
    ) -> Result<SkillPatchProposal> {
        let norm_slug = slug.trim().to_ascii_lowercase();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let sess_json =
            serde_json::to_string(source_session_ids).unwrap_or_else(|_| "[]".into());

        self.with_conn(|conn| {
            let existing: Option<SkillPatchProposal> = conn
                .query_row(
                    "SELECT id, slug, reason, old_text, new_text, diff_preview, author, status,
                            source_session_ids_json, created_at, updated_at
                     FROM skill_patch_proposals
                     WHERE slug = ?1 AND status = 'pending' AND old_text = ?2 AND new_text = ?3
                     LIMIT 1",
                    params![norm_slug, old_text, new_text],
                    row_to_patch_proposal,
                )
                .optional()?;

            if let Some(mut prop) = existing {
                prop.reason = reason.trim().to_string();
                prop.diff_preview = diff_preview.to_string();
                prop.updated_at = now;
                conn.execute(
                    "UPDATE skill_patch_proposals
                     SET reason = ?1, diff_preview = ?2, source_session_ids_json = ?3, updated_at = ?4
                     WHERE id = ?5",
                    params![prop.reason, prop.diff_preview, sess_json, now_str, prop.id],
                )?;
                return Ok(prop);
            }

            let id = format!("skp_{}", new_id());
            conn.execute(
                "INSERT INTO skill_patch_proposals
                 (id, slug, reason, old_text, new_text, diff_preview, author, status,
                  source_session_ids_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?9)",
                params![
                    id,
                    norm_slug,
                    reason.trim(),
                    old_text,
                    new_text,
                    diff_preview,
                    author.as_str(),
                    sess_json,
                    now_str
                ],
            )?;
            Ok(SkillPatchProposal {
                id,
                slug: norm_slug,
                reason: reason.trim().to_string(),
                old_text: old_text.to_string(),
                new_text: new_text.to_string(),
                diff_preview: diff_preview.to_string(),
                author,
                status: SkillPatchProposalStatus::Pending,
                source_session_ids: source_session_ids.to_vec(),
                created_at: now,
                updated_at: now,
            })
        })
    }

    pub fn get_skill_patch_proposal(&self, id: &str) -> Result<Option<SkillPatchProposal>> {
        self.with_conn(|conn| {
            let rec = conn
                .query_row(
                    "SELECT id, slug, reason, old_text, new_text, diff_preview, author, status,
                            source_session_ids_json, created_at, updated_at
                     FROM skill_patch_proposals
                     WHERE id = ?1",
                    params![id],
                    row_to_patch_proposal,
                )
                .optional()?;
            Ok(rec)
        })
    }

    pub fn list_skill_patch_proposals(
        &self,
        pending_only: bool,
        limit: usize,
    ) -> Result<Vec<SkillPatchProposal>> {
        let cap = limit.clamp(1, 100) as i64;
        self.with_conn(|conn| {
            let sql = match pending_only {
                true => {
                    "SELECT id, slug, reason, old_text, new_text, diff_preview, author, status,
                            source_session_ids_json, created_at, updated_at
                     FROM skill_patch_proposals
                     WHERE status = 'pending'
                     ORDER BY updated_at DESC
                     LIMIT ?1"
                }
                false => {
                    "SELECT id, slug, reason, old_text, new_text, diff_preview, author, status,
                            source_session_ids_json, created_at, updated_at
                     FROM skill_patch_proposals
                     ORDER BY CASE status WHEN 'pending' THEN 0 WHEN 'applied' THEN 1 ELSE 2 END,
                              updated_at DESC
                     LIMIT ?1"
                }
            };
            let mut stmt = conn.prepare(sql)?;
            let rows = stmt
                .query_map(params![cap], row_to_patch_proposal)?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }

    pub fn set_skill_patch_proposal_status(
        &self,
        id: &str,
        status: SkillPatchProposalStatus,
    ) -> Result<bool> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE skill_patch_proposals SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status.as_str(), now_str, id],
            )?;
            Ok(changed > 0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_telemetry_tracks_adoption_friction_and_patch_proposals_dedup() {
        let path = std::env::temp_dir().join(format!("zenko_sk_tel_{}.db", new_id()));
        let store = SqliteStore::open(&path).expect("open");

        let rec_high: BTreeSet<String> = ["frontend-taste".into()].into_iter().collect();
        let loaded_high: BTreeSet<String> = ["frontend-taste".into()].into_iter().collect();
        for _ in 0..3 {
            store
                .record_turn_skill_telemetry(&rec_high, &loaded_high, true, 2)
                .expect("record friction");
        }

        let rec_low: BTreeSet<String> = ["ignored-skill".into()].into_iter().collect();
        let empty: BTreeSet<String> = BTreeSet::new();
        for _ in 0..6 {
            store
                .record_turn_skill_telemetry(&rec_low, &empty, true, 0)
                .expect("record low adoption");
        }

        let rows = store.list_skill_telemetry().expect("list telemetry");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].slug, "frontend-taste");
        assert_eq!(rows[0].health, SkillHealthStatus::HighFriction);
        assert_eq!(rows[1].slug, "ignored-skill");
        assert_eq!(rows[1].health, SkillHealthStatus::LowAdoption);

        // Patch proposal deduplicates identical pending diff and transitions cleanly
        let p1 = store
            .upsert_skill_patch_proposal(
                "frontend-taste",
                "Add viewport timeout note",
                "Step 1",
                "Step 1 (with 15s wait)",
                "--- a\n+++ b\n-Step 1\n+Step 1 (with 15s wait)\n",
                SkillAuthor::Dream,
                &["s1".into()],
            )
            .expect("p1");
        let p2 = store
            .upsert_skill_patch_proposal(
                "frontend-taste",
                "Updated reason",
                "Step 1",
                "Step 1 (with 15s wait)",
                "--- a\n+++ b\n-Step 1\n+Step 1 (with 15s wait)\n",
                SkillAuthor::Dream,
                &["s1".into(), "s2".into()],
            )
            .expect("p2");
        assert_eq!(p1.id, p2.id, "identical pending patch proposal must deduplicate");
        assert_eq!(
            store.list_skill_patch_proposals(true, 10).expect("list").len(),
            1
        );
        assert!(
            store
                .set_skill_patch_proposal_status(&p1.id, SkillPatchProposalStatus::Applied)
                .expect("apply")
        );
        assert!(
            store
                .list_skill_patch_proposals(true, 10)
                .expect("list empty")
                .is_empty()
        );

        // Capability-preserving regression guard: healthy skill patched -> elevated post-patch friction flags Regressed
        let healthy_set: BTreeSet<String> = ["rust-clean".into()].into_iter().collect();
        for _ in 0..4 {
            store
                .record_turn_skill_telemetry(&healthy_set, &healthy_set, true, 0)
                .expect("clean baseline");
        }
        store
            .record_skill_patch_baseline("rust-clean")
            .expect("snapshot baseline");
        for _ in 0..3 {
            store
                .record_turn_skill_telemetry(&healthy_set, &healthy_set, true, 2)
                .expect("post-patch friction");
        }
        let rows_after = store.list_skill_telemetry().expect("list after patch");
        let reg = rows_after
            .iter()
            .find(|r| r.slug == "rust-clean")
            .expect("rust-clean row");
        assert_eq!(reg.health, SkillHealthStatus::Regressed);
        assert_eq!(rows_after[0].slug, "rust-clean", "regressed skill sorts first");

        let _ = std::fs::remove_file(path);
    }
}
