//! Zero-LLM Instinct Evolution Engine (`repo_micro_skills` -> Confidence Decay -> Clustering -> Draft Skill).
//!
//! Synthesizes ECC's `continuous-learning-v2` instinct confidence & `/evolve` clustering loop
//! natively in pure Rust with zero regex, zero LLM cost, and zero `.unwrap()` in production:
//! 1. Scores every non-retired `RepoMicroSkill` in `[0.30, 0.95]` from corroborations, distinct
//!    sessions, `need_hits / exposures`, contradictions, and exponential 45-day half-life decay.
//! 2. Retires stale uncorroborated candidates whose confidence decayed below `0.34` after 60+ days.
//! 3. Clusters high-confidence (`>= 0.70`, `corroborations >= 2` or `need_hits >= 2`) instincts by
//!    shared primary toolchain head (`extract_command_head`) OR semantic token Jaccard overlap (`>= 0.30`).
//! 4. Synthesizes clusters of `>= 3` instincts into `skill_lint`-clean `Draft` procedural skills
//!    under `~/.zenko/skills/evolved-<domain>-<scope>.md` and links `DerivedFrom` context graph edges.

use super::micro_skills::extract_command_head;
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{
    CONTEXT_URI_SCHEME, ContextRelationKind, EvolvedInstinctCluster, FNV1A_OFFSET_BASIS,
    FNV1A_PRIME, INSTINCT_CONFIDENCE_BASE, INSTINCT_CONFIDENCE_HALF_LIFE_DAYS,
    INSTINCT_CONFIDENCE_MAX, INSTINCT_CONFIDENCE_MIN, INSTINCT_DECAY_RETIRE_MAX_CONFIDENCE,
    INSTINCT_DECAY_RETIRE_MIN_AGE_DAYS, INSTINCT_EVOLVE_JACCARD_THRESHOLD,
    INSTINCT_EVOLVE_MAX_DRAFTS_PER_RUN, INSTINCT_EVOLVE_MIN_CLUSTER_SIZE,
    INSTINCT_EVOLVE_MIN_CONFIDENCE, INSTINCT_EVOLVE_MIN_CORROBORATIONS, InstinctEvolutionReport,
    RepoMicroSkill, Result, SKILL_MATCH_IGNORED_TERMS, ScoredInstinct, SkillAuthor,
    SkillLintSeverity, SkillStatus, SkillsConfig,
};
use zenko_memory::{SnapshotManager, SqliteStore, lint_skill, tokenize_terms};

/// Deterministic bounded confidence score in `[0.30, 0.95]` with contradiction penalties and
/// exponential age half-life decay (zero LLM cost).
pub fn compute_micro_skill_confidence(skill: &RepoMicroSkill, now: DateTime<Utc>) -> (f64, i64) {
    let age_days = (now - skill.updated_at).num_days().max(0);
    let corr_boost = ((skill.corroborations.saturating_sub(1)) as f64 * 0.18).min(0.42);
    let sess_boost = ((skill.session_ids.len().saturating_sub(1)) as f64 * 0.10).min(0.18);
    let utility_adj = match skill.exposures >= 2 {
        true => {
            let rate = (skill.need_hits as f64) / (skill.exposures as f64);
            ((rate - 0.25) * 0.16).clamp(-0.08, 0.12)
        }
        false => 0.0,
    };
    let contradiction_pen = (skill.contradictions as f64) * 0.18;

    let raw = (INSTINCT_CONFIDENCE_BASE + corr_boost + sess_boost + utility_adj - contradiction_pen)
        .clamp(INSTINCT_CONFIDENCE_MIN, INSTINCT_CONFIDENCE_MAX);

    // Decay excess confidence above floor smoothly using 45-day half-life.
    let excess = (raw - INSTINCT_CONFIDENCE_MIN).max(0.0);
    let decay = (-std::f64::consts::LN_2 * (age_days as f64) / INSTINCT_CONFIDENCE_HALF_LIFE_DAYS)
        .exp();
    let final_conf = (INSTINCT_CONFIDENCE_MIN + excess * decay)
        .clamp(INSTINCT_CONFIDENCE_MIN, INSTINCT_CONFIDENCE_MAX);

    ((final_conf * 1000.0).round() / 1000.0, age_days)
}

pub fn should_retire_by_decay(skill: &RepoMicroSkill, confidence: f64, age_days: i64) -> bool {
    confidence < INSTINCT_DECAY_RETIRE_MAX_CONFIDENCE
        && age_days >= INSTINCT_DECAY_RETIRE_MIN_AGE_DAYS
        && skill.corroborations <= 1
        && skill.need_hits == 0
}

fn sanitize_slug_segment(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    match trimmed.is_empty() {
        true => "workspace".to_string(),
        false => trimmed.chars().take(24).collect(),
    }
}

fn short_scope_hash(repo_scope: &str) -> String {
    let mut h = FNV1A_OFFSET_BASIS;
    for b in repo_scope.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV1A_PRIME);
    }
    format!("{:06x}", (h & 0x00ff_ffff))
}

fn extract_instinct_domain(skill: &RepoMicroSkill) -> String {
    let cmd_source = match skill.fixed_cmd.trim().is_empty() {
        false => skill.fixed_cmd.as_str(),
        true => skill.failed_cmd.as_str(),
    };
    if let Some(head) = extract_command_head(cmd_source)
        && let Some(bin) = head.split_whitespace().next()
    {
        let clean = sanitize_slug_segment(bin.rsplit('/').next().unwrap_or(bin));
        if clean.len() >= 2 && !SKILL_MATCH_IGNORED_TERMS.contains(&clean.as_str()) {
            return clean;
        }
    }
    for tok in tokenize_terms(&skill.fact) {
        if tok.len() >= 3 && !SKILL_MATCH_IGNORED_TERMS.contains(&tok.as_str()) {
            return sanitize_slug_segment(&tok);
        }
    }
    "workflow".to_string()
}

fn instinct_token_set(skill: &RepoMicroSkill) -> BTreeSet<String> {
    let mut combined = String::with_capacity(skill.fact.len() + skill.fixed_cmd.len() + 2);
    combined.push_str(&skill.fact);
    combined.push(' ');
    combined.push_str(&skill.fixed_cmd);
    tokenize_terms(&combined)
        .into_iter()
        .filter(|t| t.len() >= 3 && !SKILL_MATCH_IGNORED_TERMS.contains(&t.as_str()))
        .collect()
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    match union > 0.0 {
        true => inter / union,
        false => 0.0,
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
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
            match ra < rb {
                true => self.parent[rb] = ra,
                false => self.parent[ra] = rb,
            }
        }
    }
}

fn build_cluster_triggers(domain: &str, members: &[&RepoMicroSkill]) -> Vec<String> {
    let mut triggers: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    let mut push_trigger = |raw: String| {
        let clean = raw.trim().to_ascii_lowercase();
        if clean.len() >= 5 && seen.insert(clean.clone()) && triggers.len() < 6 {
            triggers.push(clean);
        }
    };

    for m in members {
        if let Some(head) = extract_command_head(&m.fixed_cmd) {
            push_trigger(format!("run {head}"));
        }
        if let Some(head) = extract_command_head(&m.failed_cmd) {
            push_trigger(format!("fix {head} error"));
        }
    }

    push_trigger(format!("{domain} build error"));
    push_trigger(format!("{domain} command failed"));
    push_trigger(format!("{domain} troubleshooting"));

    triggers
}

fn render_evolved_skill_markdown(
    domain: &str,
    repo_scope: &str,
    avg_confidence: f64,
    members: &[(&RepoMicroSkill, f64)],
) -> String {
    let mut out = format!(
        "# Evolved `{domain}` Repository Playbook\n\n\
         Auto-synthesized from {} high-confidence corroborated repository micro-skills \
         (scope: `{repo_scope}`, avg confidence: {:.0}%).\n\n\
         ## Verified Rules & Command Recipes\n",
        members.len(),
        avg_confidence * 100.0
    );

    for (skill, conf) in members {
        out.push_str(&format!(
            "- **[{:.0}% | {}x corroborated]** {}\n",
            conf * 100.0,
            skill.corroborations,
            skill.fact.trim()
        ));
        if !skill.failed_cmd.trim().is_empty() && !skill.fixed_cmd.trim().is_empty() {
            out.push_str(&format!(
                "  - Avoid: `{}` -> Prefer: `{}`\n",
                skill.failed_cmd.trim(),
                skill.fixed_cmd.trim()
            ));
        }
    }

    out.push_str(
        "\n## Operating Guidance\n\
         - Apply the verified command recipes above on the first attempt instead of repeating previously failed flags or commands.\n\
         - If repository tooling changes and a rule no longer holds, update or retire this skill.\n",
    );
    out
}

/// Runs deterministic zero-LLM Instinct Evolution on `repo_scope`:
/// computes confidence + decay, optionally retires stale low-confidence candidates,
/// clusters corroborated instincts (`>= 3`), and synthesizes lint-verified `Draft` skills.
pub fn run_instinct_evolution(
    store: &SqliteStore,
    snaps: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    repo_scope: &str,
    known_secrets: &[String],
    dry_run: bool,
    now: DateTime<Utc>,
) -> Result<InstinctEvolutionReport> {
    let skills = store.list_repo_micro_skills(repo_scope, false)?;
    let mut scored_instincts: Vec<ScoredInstinct> = Vec::with_capacity(skills.len());
    let mut eligible: Vec<(&RepoMicroSkill, String, f64, BTreeSet<String>)> = Vec::new();
    let mut retired_by_decay = 0usize;

    for sk in &skills {
        let (conf, age_days) = compute_micro_skill_confidence(sk, now);
        let domain = extract_instinct_domain(sk);
        let decayed = should_retire_by_decay(sk, conf, age_days);
        let is_eligible = !decayed
            && conf >= INSTINCT_EVOLVE_MIN_CONFIDENCE
            && (sk.corroborations >= INSTINCT_EVOLVE_MIN_CORROBORATIONS || sk.need_hits >= 2);

        if decayed && !dry_run && store.retire_micro_skill(&sk.id).unwrap_or(false) {
            retired_by_decay += 1;
        } else if decayed && dry_run {
            retired_by_decay += 1;
        }

        scored_instincts.push(ScoredInstinct {
            id: sk.id.clone(),
            fact: sk.fact.clone(),
            domain: domain.clone(),
            confidence: conf,
            age_days,
            corroborations: sk.corroborations,
            contradictions: sk.contradictions,
            eligible_for_evolution: is_eligible,
            decayed_for_retirement: decayed,
        });

        if is_eligible {
            eligible.push((sk, domain, conf, instinct_token_set(sk)));
        }
    }

    // Deterministic single-linkage clustering via shared toolchain domain OR token Jaccard >= 0.30.
    let mut uf = UnionFind::new(eligible.len());
    for i in 0..eligible.len() {
        for j in (i + 1)..eligible.len() {
            let same_domain = eligible[i].1 == eligible[j].1 && eligible[i].1 != "workflow";
            let sim_ok = jaccard(&eligible[i].3, &eligible[j].3) >= INSTINCT_EVOLVE_JACCARD_THRESHOLD;
            if same_domain || sim_ok {
                uf.union(i, j);
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for idx in 0..eligible.len() {
        groups.entry(uf.find(idx)).or_default().push(idx);
    }

    let existing_skills = snaps
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default();
    let mut existing_slugs: BTreeSet<String> = existing_skills
        .iter()
        .map(|s| s.slug.to_ascii_lowercase())
        .collect();

    let scope_tag = short_scope_hash(repo_scope);
    let mut clusters: Vec<EvolvedInstinctCluster> = Vec::new();
    let mut drafts_created = 0usize;

    for indices in groups.into_values() {
        if indices.len() < INSTINCT_EVOLVE_MIN_CLUSTER_SIZE {
            continue;
        }
        // Pick majority domain label deterministically
        let mut domain_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for &i in &indices {
            *domain_counts.entry(eligible[i].1.as_str()).or_insert(0) += 1;
        }
        let domain = domain_counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(d, _)| d.to_string())
            .unwrap_or_else(|| "workspace".to_string());

        let proposed_slug = format!("evolved-{domain}-{scope_tag}");
        let members: Vec<(&RepoMicroSkill, f64)> = indices
            .iter()
            .map(|&i| (eligible[i].0, eligible[i].2))
            .collect();
        let raw_members: Vec<&RepoMicroSkill> = members.iter().map(|(m, _)| *m).collect();
        let avg_conf = members.iter().map(|(_, c)| *c).sum::<f64>() / (members.len() as f64);
        let avg_conf = (avg_conf * 1000.0).round() / 1000.0;
        let triggers = build_cluster_triggers(&domain, &raw_members);
        let member_ids: Vec<String> = raw_members.iter().map(|m| m.id.clone()).collect();
        let member_facts: Vec<String> = raw_members.iter().map(|m| m.fact.clone()).collect();

        if existing_slugs.contains(&proposed_slug) {
            clusters.push(EvolvedInstinctCluster {
                domain,
                proposed_slug,
                avg_confidence: avg_conf,
                member_ids,
                member_facts,
                triggers,
                drafted: false,
                skipped_reason: Some("already_exists".to_string()),
            });
            continue;
        }

        if dry_run || drafts_created >= INSTINCT_EVOLVE_MAX_DRAFTS_PER_RUN {
            clusters.push(EvolvedInstinctCluster {
                domain,
                proposed_slug,
                avg_confidence: avg_conf,
                member_ids,
                member_facts,
                triggers,
                drafted: false,
                skipped_reason: Some(match dry_run {
                    true => "dry_run".to_string(),
                    false => "max_drafts_cap".to_string(),
                }),
            });
            continue;
        }

        let name = format!("Evolved {} Playbook", domain);
        let desc = format!(
            "Verified {} command recipes & troubleshooting rules evolved from {} corroborated instincts.",
            domain,
            members.len()
        );
        let content = render_evolved_skill_markdown(&domain, repo_scope, avg_conf, &members);

        // Autonomous Tier-2 semantic overlap gate: avoid spawning a duplicate skill when an
        // existing active skill already covers >= 68% of the same guidance.
        let candidate_doc = zenko_memory::SkillDoc {
            slug: proposed_slug.clone(),
            name: name.clone(),
            description: desc.clone(),
            content: content.clone(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::Dream,
            source: zenko_core::SkillSource::Global,
            triggers: triggers.clone(),
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: zenko_memory::estimate_tokens(&content),
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        if let Some(top_overlap) = zenko_memory::find_overlapping_skills_for(
            &candidate_doc,
            &existing_skills,
            zenko_core::SKILL_OVERLAP_MERGE_SUGGEST_THRESHOLD,
        )
        .into_iter()
        .next()
        {
            clusters.push(EvolvedInstinctCluster {
                domain,
                proposed_slug,
                avg_confidence: avg_conf,
                member_ids,
                member_facts,
                triggers,
                drafted: false,
                skipped_reason: Some(format!(
                    "merge_into_existing:{} ({:.0}% semantic overlap)",
                    top_overlap.slug_b,
                    top_overlap.similarity * 100.0
                )),
            });
            continue;
        }

        let (status, enabled) = match skills_cfg.require_approval {
            true => (SkillStatus::Draft, false),
            false => (SkillStatus::Active, true),
        };

        match snaps.create_skill_structured(
            &proposed_slug,
            Some(&name),
            &desc,
            &content,
            enabled,
            status,
            SkillAuthor::Dream,
            &triggers,
            &[],
            "instinct_evolve",
            known_secrets,
            skills_cfg.max_history_snapshots,
        ) {
            Ok((saved, _)) => {
                let has_lint_err = lint_skill(&saved, &existing_skills, None)
                    .into_iter()
                    .any(|f| f.severity == SkillLintSeverity::Error);
                let sec_blocked = zenko_memory::scan_skill_security(&saved, None)
                    .verdict
                    .is_blocked();
                if has_lint_err || sec_blocked {
                    let _ = snaps.delete_skill(&saved.slug);
                    clusters.push(EvolvedInstinctCluster {
                        domain,
                        proposed_slug,
                        avg_confidence: avg_conf,
                        member_ids,
                        member_facts,
                        triggers,
                        drafted: false,
                        skipped_reason: Some(match sec_blocked {
                            true => "security_blocked".to_string(),
                            false => "lint_error".to_string(),
                        }),
                    });
                } else {
                    existing_slugs.insert(saved.slug.to_ascii_lowercase());
                    drafts_created += 1;
                    let skill_uri = format!("{CONTEXT_URI_SCHEME}skills/{}", saved.slug);
                    if let Some(first_sess) = raw_members
                        .iter()
                        .find_map(|m| m.session_ids.first())
                    {
                        let _ = store.upsert_context_relation(
                            &skill_uri,
                            &format!("{CONTEXT_URI_SCHEME}sessions/{first_sess}"),
                            ContextRelationKind::DerivedFrom,
                            "Evolved from corroborated repository micro-skill cluster",
                            None,
                        );
                    }
                    clusters.push(EvolvedInstinctCluster {
                        domain,
                        proposed_slug: saved.slug,
                        avg_confidence: avg_conf,
                        member_ids,
                        member_facts,
                        triggers,
                        drafted: true,
                        skipped_reason: None,
                    });
                }
            }
            Err(e) => {
                clusters.push(EvolvedInstinctCluster {
                    domain,
                    proposed_slug,
                    avg_confidence: avg_conf,
                    member_ids,
                    member_facts,
                    triggers,
                    drafted: false,
                    skipped_reason: Some(format!("save_failed: {e}")),
                });
            }
        }
    }

    Ok(InstinctEvolutionReport {
        repo_scope: repo_scope.to_string(),
        dry_run,
        instincts_evaluated: skills.len(),
        high_confidence_count: eligible.len(),
        retired_by_decay,
        drafts_created,
        clusters,
        scored_instincts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use std::path::PathBuf;
    use zenko_core::{MicroSkillStatus, new_id};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("zenko_evolve_test_{}", new_id()));
            std::fs::create_dir_all(&p).expect("temp dir");
            Self(p)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample_skill(corr: u32, contradictions: u32, age_days: i64) -> RepoMicroSkill {
        let now = Utc::now();
        let ts = now - Duration::days(age_days);
        RepoMicroSkill {
            id: new_id(),
            repo_scope: "proj:test".into(),
            signature: "ms_test".into(),
            fact: "Use cargo test --workspace".into(),
            failed_cmd: "cargo test".into(),
            fixed_cmd: "cargo test --workspace".into(),
            corroborations: corr,
            session_ids: (0..corr).map(|i| format!("s{i}")).collect(),
            need_hits: corr,
            exposures: corr.max(1),
            contradictions,
            status: MicroSkillStatus::Active,
            created_at: ts,
            updated_at: ts,
        }
    }

    #[test]
    fn confidence_rises_with_corroborations_and_decays_with_age_and_contradictions() {
        let now = Utc::now();
        let fresh_strong = sample_skill(4, 0, 1);
        let (c_strong, _) = compute_micro_skill_confidence(&fresh_strong, now);
        assert!(c_strong >= 0.80, "expected >=0.80 got {c_strong}");

        let contradicted = sample_skill(4, 3, 1);
        let (c_contra, _) = compute_micro_skill_confidence(&contradicted, now);
        assert!(c_contra < c_strong - 0.30);

        let stale = sample_skill(1, 0, 90);
        let (c_stale, age) = compute_micro_skill_confidence(&stale, now);
        assert!(c_stale < INSTINCT_DECAY_RETIRE_MAX_CONFIDENCE);
        assert!(should_retire_by_decay(&RepoMicroSkill { need_hits: 0, ..stale }, c_stale, age));

        // Phase 5: 2 corroborations across 2 distinct sessions cleanly reaches evolve threshold (0.70)
        let two_sess = RepoMicroSkill {
            need_hits: 0,
            exposures: 0,
            ..sample_skill(2, 0, 0)
        };
        let (c_two, _) = compute_micro_skill_confidence(&two_sess, now);
        assert!(
            c_two >= INSTINCT_EVOLVE_MIN_CONFIDENCE,
            "2 corroborations across 2 sessions must reach evolve threshold (got {c_two})"
        );
    }

    #[test]
    fn clusters_three_corroborated_cargo_instincts_into_lint_clean_draft_skill() {
        let dir = TestDir::new();
        let data_dir = dir.0.join("data");
        let ws_dir = dir.0.join("ws");
        std::fs::create_dir_all(&data_dir).expect("data");
        std::fs::create_dir_all(&ws_dir).expect("ws");
        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("db");
        let snaps = SnapshotManager::new(&data_dir, &ws_dir);
        let scope = "proj:evolve-unit";

        let recipes = [
            ("sig1", "Run cargo check --workspace before editing", "cargo check", "cargo check --workspace"),
            ("sig2", "Run cargo test --lib for fast feedback", "cargo test", "cargo test --lib"),
            ("sig3", "Run cargo clippy --all-targets to catch warnings", "cargo clippy", "cargo clippy --all-targets"),
        ];
        for (sig, fact, fail, fix) in recipes {
            for sess in ["sess_a", "sess_b", "sess_c"] {
                store
                    .upsert_micro_skill_evidence(scope, sig, fact, fail, fix, sess, 2)
                    .expect("upsert");
            }
        }

        let cfg = SkillsConfig::default();
        let rep = run_instinct_evolution(&store, &snaps, &cfg, scope, &[], false, Utc::now())
            .expect("evolve");
        assert_eq!(rep.instincts_evaluated, 3);
        assert_eq!(rep.high_confidence_count, 3);
        assert_eq!(rep.drafts_created, 1);
        assert_eq!(rep.clusters.len(), 1);
        assert!(rep.clusters[0].drafted);
        assert!(rep.clusters[0].proposed_slug.starts_with("evolved-cargo-"));

        // Second run is idempotent (already_exists, zero duplicate drafts)
        let rep2 = run_instinct_evolution(&store, &snaps, &cfg, scope, &[], false, Utc::now())
            .expect("evolve 2");
        assert_eq!(rep2.drafts_created, 0);
        assert_eq!(
            rep2.clusters[0].skipped_reason.as_deref(),
            Some("already_exists")
        );
    }
}
