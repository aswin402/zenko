//! SQLite persistence for closed-loop Skill Telemetry (`skill_telemetry`) and reviewable
//! Dream/Agent Skill Patch Proposals (`skill_patch_proposals`).

use super::{SqliteStore, parse_dt};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use std::collections::BTreeSet;
use zenko_core::{
    Result, SKILL_TELEMETRY_FRICTION_ERROR_THRESHOLD, SKILL_TELEMETRY_HIGH_FRICTION_RATE,
    SKILL_TELEMETRY_LOW_ADOPTION_RATE, SKILL_TELEMETRY_MIN_LOADED_FOR_FRICTION,
    SKILL_TELEMETRY_MIN_RECOMMENDED_FOR_ADOPTION, SkillAuthor, SkillHealthStatus,
    SkillPatchProposal, SkillPatchProposalStatus, SkillTelemetryRecord, new_id,
};

fn compute_skill_health(
    recommended_count: u64,
    loaded_count: u64,
    turns_with_retries: u64,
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
    let health = match () {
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
    let (adoption_rate, friction_rate, health) =
        compute_skill_health(recommended_count, loaded_count, turns_with_retries);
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
        last_recommended_at: r.get::<_, Option<String>>(6)?.map(|s| parse_dt(&s)),
        last_loaded_at: r.get::<_, Option<String>>(7)?.map(|s| parse_dt(&s)),
        updated_at: parse_dt(&r.get::<_, String>(8)?),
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
    /// Zero-LLM end-of-turn skill telemetry recorder (single SQLite transaction).
    /// Increments `recommended_count` for Turn-0 `<recommended_skills>` hits and `loaded_count`
    /// plus success/friction counters for skills actually loaded via `skill_view`.
    pub fn record_turn_skill_telemetry(
        &self,
        recommended_slugs: &BTreeSet<String>,
        loaded_slugs: &BTreeSet<String>,
        turn_succeeded: bool,
        turn_tool_errors: u32,
    ) -> Result<()> {
        if recommended_slugs.is_empty() && loaded_slugs.is_empty() {
            return Ok(());
        }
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

        self.with_conn(|conn| {
            for raw_slug in recommended_slugs {
                let slug = raw_slug.trim().to_ascii_lowercase();
                if slug.is_empty() {
                    continue;
                }
                conn.execute(
                    "INSERT INTO skill_telemetry
                     (slug, recommended_count, loaded_count, turns_succeeded, turns_with_retries,
                      total_tool_errors, last_recommended_at, last_loaded_at, updated_at)
                     VALUES (?1, 1, 0, 0, 0, 0, ?2, NULL, ?2)
                     ON CONFLICT(slug) DO UPDATE SET
                        recommended_count = recommended_count + 1,
                        last_recommended_at = excluded.last_recommended_at,
                        updated_at = excluded.updated_at",
                    params![slug, now_str],
                )?;
            }

            for raw_slug in loaded_slugs {
                let slug = raw_slug.trim().to_ascii_lowercase();
                if slug.is_empty() {
                    continue;
                }
                conn.execute(
                    "INSERT INTO skill_telemetry
                     (slug, recommended_count, loaded_count, turns_succeeded, turns_with_retries,
                      total_tool_errors, last_recommended_at, last_loaded_at, updated_at)
                     VALUES (?1, 0, 1, ?2, ?3, ?4, NULL, ?5, ?5)
                     ON CONFLICT(slug) DO UPDATE SET
                        loaded_count = loaded_count + 1,
                        turns_succeeded = turns_succeeded + excluded.turns_succeeded,
                        turns_with_retries = turns_with_retries + excluded.turns_with_retries,
                        total_tool_errors = total_tool_errors + excluded.total_tool_errors,
                        last_loaded_at = excluded.last_loaded_at,
                        updated_at = excluded.updated_at",
                    params![slug, succ_inc, had_friction, err_inc, now_str],
                )?;
            }
            Ok(())
        })
    }

    /// Lists per-skill telemetry ordered with high-friction and low-adoption skills first,
    /// followed by most frequently loaded skills.
    pub fn list_skill_telemetry(&self) -> Result<Vec<SkillTelemetryRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT slug, recommended_count, loaded_count, turns_succeeded,
                        turns_with_retries, total_tool_errors, last_recommended_at,
                        last_loaded_at, updated_at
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
                    SkillHealthStatus::HighFriction => 0u8,
                    SkillHealthStatus::LowAdoption => 1u8,
                    SkillHealthStatus::Healthy => 2u8,
                    SkillHealthStatus::Unused => 3u8,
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

        let _ = std::fs::remove_file(path);
    }
}
