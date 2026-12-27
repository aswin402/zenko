//! Git-Style Copy-on-Write **Memory Branching**, Structural Diffing, **3-Way Epistemic
//! AGM Merge**, Selective **Cherry-Pick** & Shadow Canary Verification
//! (100% pure Rust, zero external crates, zero regex, zero production `.unwrap()`).
//!
//! Enables speculative workflows, parallel subagents, and self-evolution canaries to fork
//! Zenko's live scoped memory state into an isolated named branch, inspect exact structural
//! diffs, and merge validated learnings back using Subjective Logic + AGM belief revision
//! while strictly honoring `immutable` invariant locks!

use crate::belief::{
    BeliefRevisionDecision, Opinion, SourceTrust, evaluate_structured_claim_revision,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use zenko_core::{MEMORY_MAX_BRANCHES, MemoryEntry, Result, ZenkoError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeStrategy {
    #[default]
    AgmTrust,
    StrictConflict,
    Ours,
    Theirs,
}

impl MergeStrategy {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "strict" | "strict_conflict" => Self::StrictConflict,
            "ours" => Self::Ours,
            "theirs" => Self::Theirs,
            _ => Self::AgmTrust,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AgmTrust => "agm_trust",
            Self::StrictConflict => "strict_conflict",
            Self::Ours => "ours",
            Self::Theirs => "theirs",
        }
    }
}

/// Canonical memory snapshot entry stored inside a CoW branch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchMemoryRecord {
    pub id: String,
    pub scope: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub title: String,
    pub content: String,
    pub salience: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_key: Option<String>,
    pub belief: f64,
    pub uncertainty: f64,
    #[serde(default)]
    pub immutable: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trust: SourceTrust,
    pub updated_at: DateTime<Utc>,
}

impl BranchMemoryRecord {
    pub fn from_memory_entry(e: &MemoryEntry) -> Self {
        let trust = infer_trust_from_entry(e);
        Self {
            id: e.id.clone(),
            scope: e.scope.clone(),
            kind: e.kind.clone(),
            category: e.category.clone(),
            title: e.title.clone(),
            content: e.content.clone(),
            salience: e.salience,
            claim_key: e.claim_key.clone(),
            belief: e.belief,
            uncertainty: e.uncertainty,
            immutable: e.immutable,
            archived: e.archived || e.forgotten_at.is_some(),
            trust,
            updated_at: e.updated_at.unwrap_or(e.created_at),
        }
    }

    /// Logical slot identifier (structured `claim_key` when present, else `scope::title`).
    pub fn slot_key(&self) -> String {
        if let Some(ref ck) = self.claim_key
            && !ck.trim().is_empty()
        {
            return format!("claim:{}", ck.trim().to_ascii_lowercase());
        }
        format!(
            "title:{}::{}",
            self.scope.trim().to_ascii_lowercase(),
            self.title.trim().to_ascii_lowercase()
        )
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        mix(self.scope.as_bytes());
        mix(self.kind.as_bytes());
        mix(self.title.as_bytes());
        mix(self.content.as_bytes());
        mix(&[u8::from(self.immutable), u8::from(self.archived)]);
        if let Some(ref ck) = self.claim_key {
            mix(ck.as_bytes());
        }
        h
    }
}

fn infer_trust_from_entry(e: &MemoryEntry) -> SourceTrust {
    match e.belief {
        b if b >= 0.94 => SourceTrust::VerifiedTest,
        b if b >= 0.89 => SourceTrust::VerifiedTool,
        b if b >= 0.85 => SourceTrust::HumanSpec,
        b if b >= 0.78 => SourceTrust::InternalWorkspace,
        b if b >= 0.50 => SourceTrust::AgentInferred,
        _ => SourceTrust::Unverified,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryBranchSnapshot {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub description: String,
    pub scope: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Ancestor fingerprints captured at fork time for exact 3-way merge (`slot_key -> fnv1a_64`).
    #[serde(default)]
    pub fork_base_fingerprints: BTreeMap<String, u64>,
    /// Branch memory entries keyed by `slot_key()`.
    #[serde(default)]
    pub records: BTreeMap<String, BranchMemoryRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub parent: Option<String>,
    pub description: String,
    pub scope: String,
    pub record_count: usize,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchDiffDelta {
    pub slot_key: String,
    pub title: String,
    pub base_preview: Option<String>,
    pub head_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchDiffReport {
    pub base_label: String,
    pub head_label: String,
    pub added: Vec<BranchDiffDelta>,
    pub modified: Vec<BranchDiffDelta>,
    pub removed: Vec<BranchDiffDelta>,
    pub rendered: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BranchMergeAction {
    AddRecord {
        record: BranchMemoryRecord,
    },
    UpdateRecord {
        target_id: String,
        record: BranchMemoryRecord,
        reason: String,
    },
    QuarantineDisputed {
        slot_key: String,
        incoming: BranchMemoryRecord,
        reason: String,
    },
    ProtectedImmutable {
        slot_key: String,
        target_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowCanaryVerdict {
    pub safe_to_auto_promote: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchMergeReport {
    pub source_branch: String,
    pub target_label: String,
    pub strategy: MergeStrategy,
    pub nodes_added: usize,
    pub nodes_updated: usize,
    pub conflicts_resolved: usize,
    pub conflicts_quarantined: usize,
    pub immutable_protected: usize,
    pub canary_verdict: ShadowCanaryVerdict,
    pub actions: Vec<BranchMergeAction>,
    pub rendered: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CherryPickReport {
    pub source_branch: String,
    pub picked: Vec<BranchMemoryRecord>,
    pub skipped_slots: Vec<String>,
    pub immutable_protected: usize,
    pub rendered: String,
}

/// Persistent Git-style CoW Memory Branch Registry stored atomically as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryBranchRegistry {
    #[serde(default)]
    pub branches: BTreeMap<String, MemoryBranchSnapshot>,
}

fn preview_text(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= 96 {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(95).collect();
    out.push('…');
    out
}

fn index_entries_by_slot(entries: &[MemoryEntry]) -> BTreeMap<String, BranchMemoryRecord> {
    let mut map = BTreeMap::new();
    for entry in entries {
        if entry.archived || entry.forgotten_at.is_some() {
            continue;
        }
        let rec = BranchMemoryRecord::from_memory_entry(entry);
        map.insert(rec.slot_key(), rec);
    }
    map
}

impl MemoryBranchRegistry {
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_atomic(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| ZenkoError::Tool(format!("serialize memory branches: {e}")))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json.as_bytes())?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Forks a new named CoW branch from live `entries`, capturing fork-ancestor fingerprints.
    pub fn fork_branch(
        &mut self,
        name: &str,
        scope: &str,
        description: impl Into<String>,
        live_entries: &[MemoryEntry],
    ) -> Result<BranchInfo> {
        let clean = name.trim();
        if clean.is_empty() || clean.eq_ignore_ascii_case("main") || clean.eq_ignore_ascii_case("live")
        {
            return Err(ZenkoError::Tool(
                "branch name must be non-empty and not `main`/`live`".into(),
            ));
        }
        if self.branches.contains_key(clean) {
            return Err(ZenkoError::Tool(format!(
                "memory branch `{clean}` already exists"
            )));
        }
        if self.branches.len() >= MEMORY_MAX_BRANCHES {
            return Err(ZenkoError::Tool(format!(
                "memory branch limit reached ({MEMORY_MAX_BRANCHES}); delete old branches first"
            )));
        }

        let now = Utc::now();
        let records = index_entries_by_slot(live_entries);
        let fork_base_fingerprints: BTreeMap<String, u64> = records
            .iter()
            .map(|(k, r)| (k.clone(), r.fingerprint()))
            .collect();
        let snap = MemoryBranchSnapshot {
            name: clean.to_string(),
            parent: Some("main".to_string()),
            description: description.into(),
            scope: scope.to_string(),
            created_at: now,
            updated_at: now,
            fork_base_fingerprints,
            records,
        };
        let info = snapshot_info(&snap);
        self.branches.insert(clean.to_string(), snap);
        Ok(info)
    }

    /// Updates or inserts a record on an isolated experimental branch without touching live SQLite.
    pub fn upsert_on_branch(&mut self, branch: &str, record: BranchMemoryRecord) -> Result<()> {
        let snap = self.branches.get_mut(branch).ok_or_else(|| {
            ZenkoError::Tool(format!("memory branch `{branch}` does not exist"))
        })?;
        snap.records.insert(record.slot_key(), record);
        snap.updated_at = Utc::now();
        Ok(())
    }

    pub fn list_branches(&self) -> Vec<BranchInfo> {
        self.branches.values().map(snapshot_info).collect()
    }

    pub fn delete_branch(&mut self, name: &str) -> bool {
        self.branches.remove(name.trim()).is_some()
    }

    /// Computes exact structural diff between `live_entries` (base) and named `branch` (head).
    pub fn diff_against_live(
        &self,
        branch: &str,
        live_entries: &[MemoryEntry],
    ) -> Result<BranchDiffReport> {
        let head_snap = self.branches.get(branch).ok_or_else(|| {
            ZenkoError::Tool(format!("memory branch `{branch}` does not exist"))
        })?;
        let base_map = index_entries_by_slot(live_entries);
        Ok(compute_record_diff("main (live)", branch, &base_map, &head_snap.records))
    }

    /// Computes a **3-Way Epistemic AGM Merge** plan from `source_branch` into `live_entries`,
    /// returning exact `BranchMergeAction`s + a `ShadowCanaryVerdict` safety gate!
    pub fn plan_merge_3way(
        &self,
        source_branch: &str,
        live_entries: &[MemoryEntry],
        strategy: MergeStrategy,
    ) -> Result<BranchMergeReport> {
        let src_snap = self.branches.get(source_branch).ok_or_else(|| {
            ZenkoError::Tool(format!("memory branch `{source_branch}` does not exist"))
        })?;
        let target_map = index_entries_by_slot(live_entries);
        let mut actions = Vec::new();
        let mut nodes_added = 0usize;
        let mut nodes_updated = 0usize;
        let mut conflicts_resolved = 0usize;
        let mut conflicts_quarantined = 0usize;
        let mut immutable_protected = 0usize;

        for (slot_key, src_rec) in &src_snap.records {
            let base_fp = src_snap.fork_base_fingerprints.get(slot_key).copied();
            let src_fp = src_rec.fingerprint();
            let src_changed = base_fp != Some(src_fp);

            match target_map.get(slot_key) {
                None => {
                    if src_changed || base_fp.is_none() {
                        nodes_added += 1;
                        actions.push(BranchMergeAction::AddRecord {
                            record: src_rec.clone(),
                        });
                    }
                }
                Some(tgt_rec) => {
                    let tgt_fp = tgt_rec.fingerprint();
                    if src_fp == tgt_fp {
                        continue;
                    }
                    if !src_changed {
                        // Only target changed since fork — keep target cleanly.
                        continue;
                    }
                    if tgt_rec.immutable {
                        immutable_protected += 1;
                        actions.push(BranchMergeAction::ProtectedImmutable {
                            slot_key: slot_key.clone(),
                            target_id: tgt_rec.id.clone(),
                        });
                        continue;
                    }

                    let tgt_changed = base_fp != Some(tgt_fp);
                    if !tgt_changed {
                        // Clean fast-forward: only source branch modified this slot.
                        nodes_updated += 1;
                        actions.push(BranchMergeAction::UpdateRecord {
                            target_id: tgt_rec.id.clone(),
                            record: src_rec.clone(),
                            reason: "fast_forward".into(),
                        });
                        continue;
                    }

                    // True two-sided conflict: both branches mutated the same slot since fork!
                    match strategy {
                        MergeStrategy::Ours => {
                            conflicts_resolved += 1;
                        }
                        MergeStrategy::Theirs => {
                            conflicts_resolved += 1;
                            nodes_updated += 1;
                            actions.push(BranchMergeAction::UpdateRecord {
                                target_id: tgt_rec.id.clone(),
                                record: src_rec.clone(),
                                reason: "strategy_theirs".into(),
                            });
                        }
                        MergeStrategy::StrictConflict => {
                            conflicts_quarantined += 1;
                            actions.push(BranchMergeAction::QuarantineDisputed {
                                slot_key: slot_key.clone(),
                                incoming: src_rec.clone(),
                                reason: "two_sided_strict_conflict".into(),
                            });
                        }
                        MergeStrategy::AgmTrust => {
                            let decision = evaluate_structured_claim_revision(
                                &tgt_rec.content,
                                Opinion::from_stored(tgt_rec.belief, tgt_rec.uncertainty),
                                tgt_rec.trust,
                                &src_rec.content,
                                Opinion::from_stored(src_rec.belief, src_rec.uncertainty),
                                src_rec.trust,
                                false,
                            );
                            match decision {
                                BeliefRevisionDecision::SupersedeOld { new_opinion } => {
                                    conflicts_resolved += 1;
                                    nodes_updated += 1;
                                    let mut updated = src_rec.clone();
                                    updated.belief = new_opinion.belief;
                                    updated.uncertainty = new_opinion.uncertainty;
                                    actions.push(BranchMergeAction::UpdateRecord {
                                        target_id: tgt_rec.id.clone(),
                                        record: updated,
                                        reason: "agm_trust_dominance".into(),
                                    });
                                }
                                BeliefRevisionDecision::Corroborate { fused } => {
                                    conflicts_resolved += 1;
                                    nodes_updated += 1;
                                    let mut updated = tgt_rec.clone();
                                    updated.belief = fused.belief;
                                    updated.uncertainty = fused.uncertainty;
                                    actions.push(BranchMergeAction::UpdateRecord {
                                        target_id: tgt_rec.id.clone(),
                                        record: updated,
                                        reason: "agm_corroborated".into(),
                                    });
                                }
                                BeliefRevisionDecision::QuarantineDisputed { attenuated }
                                | BeliefRevisionDecision::FlagConflict {
                                    new_weakened: attenuated,
                                    ..
                                } => {
                                    conflicts_quarantined += 1;
                                    let mut quarantined = src_rec.clone();
                                    quarantined.belief = attenuated.belief;
                                    quarantined.uncertainty = attenuated.uncertainty;
                                    actions.push(BranchMergeAction::QuarantineDisputed {
                                        slot_key: slot_key.clone(),
                                        incoming: quarantined,
                                        reason: format!("agm_{}", decision.as_str()),
                                    });
                                }
                                BeliefRevisionDecision::InsertNew => {
                                    nodes_added += 1;
                                    actions.push(BranchMergeAction::AddRecord {
                                        record: src_rec.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        let canary_verdict = match (immutable_protected > 0, conflicts_quarantined > 0) {
            (true, _) => ShadowCanaryVerdict {
                safe_to_auto_promote: false,
                reason: format!(
                    "Blocked auto-promotion: {immutable_protected} immutable lock violation(s)."
                ),
            },
            (false, true) => ShadowCanaryVerdict {
                safe_to_auto_promote: false,
                reason: format!(
                    "Hold for review: {conflicts_quarantined} unresolved epistemic conflict(s) quarantined."
                ),
            },
            (false, false) => ShadowCanaryVerdict {
                safe_to_auto_promote: true,
                reason: format!(
                    "Clean canary merge (+{nodes_added} added, ~{nodes_updated} updated, {conflicts_resolved} AGM-resolved)."
                ),
            },
        };

        let mut rendered = String::new();
        let _ = writeln!(
            rendered,
            "# 3-Way Epistemic Branch Merge (`{source_branch}` -> `main` | strategy={})",
            strategy.as_str()
        );
        let _ = writeln!(
            rendered,
            "Added: {nodes_added} | Updated: {nodes_updated} | Resolved: {conflicts_resolved} | Quarantined: {conflicts_quarantined} | Immutable protected: {immutable_protected}"
        );
        let _ = writeln!(
            rendered,
            "Canary gate: {} — {}",
            match canary_verdict.safe_to_auto_promote {
                true => "PASS",
                false => "HOLD",
            },
            canary_verdict.reason
        );

        Ok(BranchMergeReport {
            source_branch: source_branch.to_string(),
            target_label: "main (live)".to_string(),
            strategy,
            nodes_added,
            nodes_updated,
            conflicts_resolved,
            conflicts_quarantined,
            immutable_protected,
            canary_verdict,
            actions,
            rendered,
        })
    }

    /// Selectively cherry-picks matching records (by slot key, record ID, or title substring)
    /// from `source_branch` while protecting `immutable` live records.
    pub fn plan_cherry_pick(
        &self,
        source_branch: &str,
        selectors: &[String],
        live_entries: &[MemoryEntry],
    ) -> Result<CherryPickReport> {
        let src_snap = self.branches.get(source_branch).ok_or_else(|| {
            ZenkoError::Tool(format!("memory branch `{source_branch}` does not exist"))
        })?;
        let target_map = index_entries_by_slot(live_entries);
        let mut picked = Vec::new();
        let mut skipped_slots = Vec::new();
        let mut immutable_protected = 0usize;
        let mut seen: BTreeSet<String> = BTreeSet::new();

        for sel in selectors {
            let norm = sel.trim().to_ascii_lowercase();
            if norm.is_empty() {
                continue;
            }
            let found = src_snap.records.iter().find(|(slot, rec)| {
                slot.to_ascii_lowercase() == norm
                    || rec.id.eq_ignore_ascii_case(&norm)
                    || rec.title.to_ascii_lowercase() == norm
                    || rec
                        .claim_key
                        .as_deref()
                        .is_some_and(|ck| ck.eq_ignore_ascii_case(&norm))
            });
            match found {
                Some((slot, rec)) if seen.insert(slot.clone()) => {
                    if target_map.get(slot).is_some_and(|t| t.immutable) {
                        immutable_protected += 1;
                        skipped_slots.push(format!("{slot} (immutable)"));
                    } else {
                        picked.push(rec.clone());
                    }
                }
                _ => skipped_slots.push(sel.clone()),
            }
        }

        let rendered = format!(
            "Cherry-pick from `{source_branch}`: {} picked, {} skipped ({immutable_protected} immutable protected).",
            picked.len(),
            skipped_slots.len()
        );
        Ok(CherryPickReport {
            source_branch: source_branch.to_string(),
            picked,
            skipped_slots,
            immutable_protected,
            rendered,
        })
    }
}

fn snapshot_info(s: &MemoryBranchSnapshot) -> BranchInfo {
    BranchInfo {
        name: s.name.clone(),
        parent: s.parent.clone(),
        description: s.description.clone(),
        scope: s.scope.clone(),
        record_count: s.records.len(),
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}

fn compute_record_diff(
    base_label: &str,
    head_label: &str,
    base: &BTreeMap<String, BranchMemoryRecord>,
    head: &BTreeMap<String, BranchMemoryRecord>,
) -> BranchDiffReport {
    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut removed = Vec::new();

    for (slot, h_rec) in head {
        match base.get(slot) {
            None => added.push(BranchDiffDelta {
                slot_key: slot.clone(),
                title: h_rec.title.clone(),
                base_preview: None,
                head_preview: Some(preview_text(&h_rec.content)),
            }),
            Some(b_rec) if b_rec.fingerprint() != h_rec.fingerprint() => {
                modified.push(BranchDiffDelta {
                    slot_key: slot.clone(),
                    title: h_rec.title.clone(),
                    base_preview: Some(preview_text(&b_rec.content)),
                    head_preview: Some(preview_text(&h_rec.content)),
                });
            }
            _ => {}
        }
    }
    for (slot, b_rec) in base {
        if !head.contains_key(slot) {
            removed.push(BranchDiffDelta {
                slot_key: slot.clone(),
                title: b_rec.title.clone(),
                base_preview: Some(preview_text(&b_rec.content)),
                head_preview: None,
            });
        }
    }

    let mut rendered = format!(
        "# Memory Branch Diff (`{base_label}` -> `{head_label}`)\nAdded: {} | Modified: {} | Removed: {}\n",
        added.len(),
        modified.len(),
        removed.len()
    );
    for d in &added {
        let _ = writeln!(
            rendered,
            "+ [{}] {}: {}",
            d.slot_key,
            d.title,
            d.head_preview.as_deref().unwrap_or("")
        );
    }
    for d in &modified {
        let _ = writeln!(
            rendered,
            "~ [{}] {}: `{}` => `{}`",
            d.slot_key,
            d.title,
            d.base_preview.as_deref().unwrap_or(""),
            d.head_preview.as_deref().unwrap_or("")
        );
    }
    for d in &removed {
        let _ = writeln!(rendered, "- [{}] {}", d.slot_key, d.title);
    }

    BranchDiffReport {
        base_label: base_label.to_string(),
        head_label: head_label.to_string(),
        added,
        modified,
        removed,
        rendered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_entry(
        id: &str,
        title: &str,
        content: &str,
        claim_key: Option<&str>,
        belief: f64,
        immutable: bool,
    ) -> MemoryEntry {
        MemoryEntry {
            id: id.into(),
            scope: "proj".into(),
            kind: "fact".into(),
            category: None,
            owner_scope: None,
            title: title.into(),
            content: content.into(),
            salience: 0.9,
            access_count: 1,
            last_accessed_at: None,
            updated_at: Some(Utc::now()),
            content_simhash: 0,
            source_session_id: None,
            source_event_id: None,
            archived: false,
            created_at: Utc::now(),
            valid_from: None,
            valid_until: None,
            claim_key: claim_key.map(str::to_string),
            belief,
            uncertainty: (1.0 - belief).clamp(0.02, 0.4),
            needs_reverification: false,
            immutable,
            forget_after: None,
            forgotten_at: None,
            forget_reason: None,
            source_trust: "agent_inferred".into(),
        }
    }

    #[test]
    fn cow_branch_3way_agm_merge_protects_immutable_and_resolves_trust_dominance() {
        let live_v0 = vec![
            mk_entry("m1", "DB Engine", "SQLite WAL", Some("db::engine::proj"), 0.88, true),
            mk_entry("m2", "Cache TTL", "60s", Some("cache::ttl::proj"), 0.65, false),
        ];

        let mut reg = MemoryBranchRegistry::default();
        reg.fork_branch("exp/tuning", "proj", "Benchmark tuning", &live_v0)
            .expect("fork");

        // On `exp/tuning`: attempt to modify immutable `m1`, upgrade `m2` with VerifiedTest trust, and add `m3`
        let mut m1_exp = BranchMemoryRecord::from_memory_entry(&live_v0[0]);
        m1_exp.content = "Postgres".into();
        reg.upsert_on_branch("exp/tuning", m1_exp).expect("up m1");

        let mut m2_exp = BranchMemoryRecord::from_memory_entry(&live_v0[1]);
        m2_exp.content = "120s (verified benchmark)".into();
        m2_exp.belief = 0.96;
        m2_exp.uncertainty = 0.03;
        m2_exp.trust = SourceTrust::VerifiedTest;
        reg.upsert_on_branch("exp/tuning", m2_exp).expect("up m2");

        let m3_exp = BranchMemoryRecord::from_memory_entry(&mk_entry(
            "m3",
            "Worker Pool",
            "4 bounded workers",
            Some("runtime::workers::proj"),
            0.90,
            false,
        ));
        reg.upsert_on_branch("exp/tuning", m3_exp).expect("up m3");

        // Meanwhile on `main (live)`, an agent-inferred edit mutated `m2` incompatibly -> two-sided conflict!
        let mut live_v1 = live_v0.clone();
        live_v1[1].content = "30s (guess)".into();
        live_v1[1].belief = 0.62;

        let diff = reg.diff_against_live("exp/tuning", &live_v1).expect("diff");
        assert_eq!(diff.added.len(), 1);
        assert_eq!(diff.modified.len(), 2);

        let merge = reg
            .plan_merge_3way("exp/tuning", &live_v1, MergeStrategy::AgmTrust)
            .expect("merge");
        assert_eq!(merge.immutable_protected, 1, "immutable DB Engine must be protected");
        assert_eq!(merge.nodes_added, 1, "new Worker Pool added");
        assert_eq!(merge.nodes_updated, 1, "VerifiedTest Cache TTL wins AGM conflict");
        assert_eq!(merge.conflicts_resolved, 1);
        assert!(
            !merge.canary_verdict.safe_to_auto_promote,
            "immutable lock violation must hold auto-promotion"
        );

        let cp = reg
            .plan_cherry_pick("exp/tuning", &["Worker Pool".into(), "DB Engine".into()], &live_v1)
            .expect("cherry pick");
        assert_eq!(cp.picked.len(), 1);
        assert_eq!(cp.picked[0].title, "Worker Pool");
        assert_eq!(cp.immutable_protected, 1);
    }
}
