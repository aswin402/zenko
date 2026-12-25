//! `Supermemory`-Inspired Disjoint `Static` vs `Dynamic` Context Profile Compiler.
//!
//! Partitions active, non-forgotten memories strictly into two zero-overlap zones:
//! - `[STATIC PROFILE]` (durable preferences, project invariants, facts, patterns & `immutable`
//!   locks): stable enough to freeze inside Tier-2 KV-cached prompt prefixes.
//! - `[DYNAMIC FOCUS]` (rolling active workstream scored with 48h exponential half-life decay
//!   `exp(-age_hours * ln(2) / 48)`): injected cleanly into the volatile Tier-3 tail.
//!
//! 100% pure Rust, zero LLM calls, zero regex, zero `.unwrap()`/`.expect()`.

use crate::sqlite::SqliteStore;
use chrono::Utc;
use std::collections::BTreeSet;
use zenko_core::{
    MEMORY_SCOPE_GLOBAL, ProfileItem, Result, SUPERMEMORY_DYNAMIC_HALF_LIFE_HOURS,
    SUPERMEMORY_DYNAMIC_KINDS, SUPERMEMORY_DYNAMIC_MAX_ITEMS, SUPERMEMORY_STATIC_KINDS,
    SUPERMEMORY_STATIC_MAX_ITEMS, StaticDynamicProfile, compact_preview,
};

/// Compiles a strictly disjoint `StaticDynamicProfile` for `project_scope` (+ global).
/// Guarantees:
/// 1. Forgotten or past-`forget_after` memories NEVER leak into either zone.
/// 2. No `memory_id` appears in both `static_items` and `dynamic_items`.
/// 3. Both zones are deterministically sorted and pre-rendered for Tier-2 / Tier-3 injection.
pub fn build_static_dynamic_profile(
    store: &SqliteStore,
    project_scope: Option<&str>,
) -> Result<StaticDynamicProfile> {
    let now = Utc::now();
    let scope_label = project_scope
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(MEMORY_SCOPE_GLOBAL)
        .to_string();

    let active = store.list_memories_for_profile(project_scope, 200)?;

    let mut static_scored: Vec<(f64, ProfileItem)> = Vec::new();
    let mut dynamic_candidates = Vec::new();

    for entry in active {
        // Strict soft-forget isolation
        if entry.forgotten_at.is_some()
            || entry.forget_after.is_some_and(|exp| exp <= now)
            || entry.archived
        {
            continue;
        }
        // Skip poisoned records at read time
        if !zenko_core::screen_text_with_mind(&entry.content).allowed {
            continue;
        }

        let kind_lower = entry.kind.to_ascii_lowercase();
        let is_static_kind = SUPERMEMORY_STATIC_KINDS.contains(&kind_lower.as_str());
        let is_dynamic_kind = SUPERMEMORY_DYNAMIC_KINDS.contains(&kind_lower.as_str());
        let trust_weight = (0.35 + 0.65 * entry.belief).clamp(0.1, 1.0);
        let reverif_mult = match entry.needs_reverification {
            true => zenko_core::MEMORY_REVERIFICATION_PENALTY,
            false => 1.0,
        };

        if entry.immutable || (is_static_kind && entry.salience >= 0.70) {
            let immutable_bonus = match entry.immutable {
                true => 1.50,
                false => 0.0,
            };
            let scope_bonus = match project_scope {
                Some(ps) if entry.scope == ps => 0.25,
                _ => 0.0,
            };
            let score = (entry.salience * trust_weight * reverif_mult) + immutable_bonus + scope_bonus;
            static_scored.push((
                score,
                ProfileItem {
                    memory_id: entry.id,
                    kind: entry.kind,
                    title: entry.title,
                    summary: compact_preview(&entry.content, 160),
                    score,
                    immutable: entry.immutable,
                },
            ));
        } else if is_dynamic_kind || entry.salience >= 0.35 {
            dynamic_candidates.push((entry, trust_weight * reverif_mult));
        }
    }

    static_scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.memory_id.cmp(&b.1.memory_id))
    });
    static_scored.truncate(SUPERMEMORY_STATIC_MAX_ITEMS);

    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut static_items: Vec<ProfileItem> = Vec::with_capacity(static_scored.len());
    for (_, item) in static_scored {
        if used_ids.insert(item.memory_id.clone()) {
            static_items.push(item);
        }
    }

    let ln2 = std::f64::consts::LN_2;
    let mut dynamic_scored: Vec<(f64, ProfileItem)> = Vec::new();
    for (entry, weight) in dynamic_candidates {
        if used_ids.contains(&entry.id) {
            continue;
        }
        let ref_ts = entry.updated_at.unwrap_or(entry.created_at);
        let age_hours = ((now - ref_ts).num_minutes().max(0) as f64) / 60.0;
        let decay = (-age_hours * ln2 / SUPERMEMORY_DYNAMIC_HALF_LIFE_HOURS).exp();
        let score = entry.salience * weight * decay;
        if score < 0.08 {
            continue;
        }
        dynamic_scored.push((
            score,
            ProfileItem {
                memory_id: entry.id,
                kind: entry.kind,
                title: entry.title,
                summary: compact_preview(&entry.content, 150),
                score,
                immutable: entry.immutable,
            },
        ));
    }

    dynamic_scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.memory_id.cmp(&b.1.memory_id))
    });
    dynamic_scored.truncate(SUPERMEMORY_DYNAMIC_MAX_ITEMS);

    let dynamic_items: Vec<ProfileItem> = dynamic_scored.into_iter().map(|(_, item)| item).collect();

    let rendered_static = render_profile_section("STATIC PROFILE", &static_items);
    let rendered_dynamic = render_profile_section("DYNAMIC FOCUS", &dynamic_items);

    Ok(StaticDynamicProfile {
        scope: scope_label,
        static_items,
        dynamic_items,
        rendered_static,
        rendered_dynamic,
    })
}

fn render_profile_section(heading: &str, items: &[ProfileItem]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = format!("[{heading}]\n");
    for item in items {
        let lock = match item.immutable {
            true => " [immutable]",
            false => "",
        };
        out.push_str(&format!(
            "- [{}]{lock} {}: {}\n",
            item.kind,
            compact_preview(&item.title, 64),
            item.summary
        ));
    }
    out
}
