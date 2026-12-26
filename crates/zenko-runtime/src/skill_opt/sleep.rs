//! SkillOpt-Sleep Consolidation Coordinator (native Rust, zero-LLM Stage 0 + Validated Gate).
//!
//! Connects Zenko's SQLite session history, `Case`/`Feedback` memories, `evals.json`,
//! `sources.json`, `skill_conflict`, `skill_splitter`, `skill_opt_rejected_edits`,
//! `skill_eval_tasks`, and `evalkit` into a cohesive closed-loop self-evolution cycle.

use crate::skill_lift::{evaluate_skill_trigger_contract, load_skill_eval_contract};
use crate::skill_opt::evalkit::{assign_eval_split, score_skill_candidate_ab};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    EvalKitComparison, MemoryKind, Result, SKILL_COMPILE_MAX_CODE_FILES,
    SKILL_OPT_CONTRASTIVE_MAX_PAIRS, SKILL_OPT_REJECTED_BUFFER_LIMIT, SkillEvalSplit,
    SkillEvalTaskSpec, SkillHealthStatus, SkillOptSleepSummary, SkillSourceKind, SkillsConfig,
    ZenkoError, compact_preview,
};
use zenko_memory::{
    SnapshotManager, SqliteStore, detect_skill_code_conflicts, estimate_tokens,
    extract_workspace_code_symbols, lint_skill, project_scope_for_workspace, scan_skill_security,
    score_skill_quality,
};

/// Harvests recent `Case`/`Feedback` memories & contract tasks into SQLite `skill_eval_tasks`
/// with deterministic `train` / `valid_select` / `valid_unseen` split assignments.
pub fn harvest_and_mine_eval_tasks(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    workspace_dir: &Path,
) -> (usize, usize) {
    let scope = project_scope_for_workspace(workspace_dir);
    let skills = snapshots
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default();
    let mut mined = 0usize;

    // 1. Sync explicit tasks authored in `<skill>/evals.json` into SQLite `skill_eval_tasks`.
    for sk in &skills {
        if let Some(contract) = load_skill_eval_contract(sk) {
            for t in &contract.tasks {
                let split = assign_eval_split(&format!("{}:{}", sk.slug, t.id));
                if store
                    .upsert_skill_eval_task(&sk.slug, &scope, split, t, None)
                    .is_ok()
                {
                    mined += 1;
                }
            }
            for (idx, pos) in contract.positive_prompts.iter().enumerate() {
                let tid = format!("trig_pos_{}_{idx}", sk.slug);
                let spec = SkillEvalTaskSpec {
                    id: tid.clone(),
                    prompt: pos.clone(),
                    verify_cmd: Vec::new(),
                    expected_substrings: Vec::new(),
                    forbidden_substrings: Vec::new(),
                    rubric: Some("Skill must trigger on positive contract prompt".into()),
                    weight: 1.0,
                };
                if store
                    .upsert_skill_eval_task(&sk.slug, &scope, assign_eval_split(&tid), &spec, None)
                    .is_ok()
                {
                    mined += 1;
                }
            }
        }
    }

    // 2. Mine recurring `Case` & `Feedback` memories into skill-scoped eval tasks where triggers match.
    let memories = store
        .list_memories_scoped(Some(&scope), true, false, 64)
        .unwrap_or_default();
    let sessions_scanned = memories.len();
    for mem in &memories {
        let kind = MemoryKind::from_str_loose(&mem.kind);
        if !matches!(kind, MemoryKind::Case | MemoryKind::Feedback) {
            continue;
        }
        let matched = crate::context_engine::match_relevant_skills(
            &mem.title,
            &skills,
            zenko_core::SKILL_MATCH_MAX_SUGGESTIONS,
        );
        let Some(top_skill) = matched.first() else {
            continue;
        };
        let tid = format!("mem_{}", mem.id);
        let spec = SkillEvalTaskSpec {
            id: tid.clone(),
            prompt: compact_preview(&mem.title, 140),
            verify_cmd: Vec::new(),
            expected_substrings: Vec::new(),
            forbidden_substrings: Vec::new(),
            rubric: Some(compact_preview(&mem.content, 200)),
            weight: 1.0,
        };
        if store
            .upsert_skill_eval_task(
                &top_skill.slug,
                &scope,
                assign_eval_split(&tid),
                &spec,
                mem.source_session_id.as_deref(),
            )
            .is_ok()
        {
            mined += 1;
        }
    }

    (sessions_scanned, mined)
}

/// Builds a concise `<rejected_edits_buffer>` block for Dream/SkillOpt reflection so previously
/// rejected or rolled-back edits are never re-proposed in circles.
pub fn format_rejected_edits_prompt_block(store: &SqliteStore, limit: usize) -> String {
    let items = store
        .list_rejected_skill_edits(None, limit.clamp(1, SKILL_OPT_REJECTED_BUFFER_LIMIT))
        .unwrap_or_default();
    if items.is_empty() {
        return "(none)".into();
    }
    let mut out = String::new();
    for rec in items {
        out.push_str(&format!(
            "- [{}] op={} score={:.2}->{:.2}{} | reason: {} | rejected: `{}`\n",
            rec.slug,
            rec.op_kind,
            rec.baseline_score,
            rec.candidate_score,
            rec.p_value
                .map(|p| format!(" (p={p:.3})"))
                .unwrap_or_default(),
            compact_preview(&rec.reason, 110),
            compact_preview(&rec.new_text, 90),
        ));
    }
    out
}

/// Builds `<contrastive_episodes>` pairing verified `Case` recoveries against recent friction
/// patterns so reflection isolates the exact causal decision boundary.
pub fn build_contrastive_episodes_block(
    store: &SqliteStore,
    workspace_dir: &Path,
    max_pairs: usize,
) -> String {
    let scope = project_scope_for_workspace(workspace_dir);
    let memories = store
        .list_memories_scoped(Some(&scope), true, false, 48)
        .unwrap_or_default();
    let cap = max_pairs.clamp(1, SKILL_OPT_CONTRASTIVE_MAX_PAIRS);
    let mut lines = Vec::new();
    for mem in memories {
        if lines.len() >= cap {
            break;
        }
        let kind = MemoryKind::from_str_loose(&mem.kind);
        if kind == MemoryKind::Case {
            let symptom = mem
                .content
                .lines()
                .find(|l| l.trim().to_ascii_lowercase().starts_with("symptom:"))
                .map(str::trim)
                .unwrap_or(mem.title.as_str());
            let fix = mem
                .content
                .lines()
                .find(|l| l.trim().to_ascii_lowercase().starts_with("verified fix:"))
                .map(str::trim)
                .unwrap_or("");
            if !fix.is_empty() {
                lines.push(format!(
                    "- FAILURE `{}` => PASSING WATERSHED `{}`",
                    compact_preview(symptom, 110),
                    compact_preview(fix, 130)
                ));
            }
        }
    }
    match lines.is_empty() {
        true => "(none)".into(),
        false => lines.join("\n"),
    }
}

/// Automatically rolls back any patched skill currently flagged `SkillHealthStatus::Regressed`
/// that has a recorded `rollback_snapshot_id`, and logs the reverted edit into the
/// `skill_opt_rejected_edits` momentum buffer.
pub fn check_and_rollback_regressed_skills(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    _known_secrets: &[String],
) -> Result<Vec<String>> {
    if !skills_cfg.opt.auto_rollback_regressed {
        return Ok(Vec::new());
    }
    let telemetry = store.list_skill_telemetry().unwrap_or_default();
    let mut rolled_back = Vec::new();

    for row in telemetry {
        if row.health != SkillHealthStatus::Regressed {
            continue;
        }
        let Ok(Some(patch)) = store.latest_applied_patch_for_slug(&row.slug) else {
            continue;
        };
        let Some(ref snap_id) = patch.rollback_snapshot_id else {
            continue;
        };
        if snapshots
            .rollback_skill_guarded(snap_id, skills_cfg.max_history_snapshots, false)
            .is_ok()
        {
            let _ = store.clear_skill_patch_regression_marker(&row.slug);
            let baseline_ok = 1.0 - row.baseline_friction_rate.unwrap_or(0.0);
            let post_ok = 1.0 - row.friction_rate;
            let _ = store.record_rejected_skill_edit(
                &row.slug,
                "live_regression_rollback",
                &format!("Auto-rolled back patch `{}` to `{snap_id}`", patch.id),
                &patch.old_text,
                &patch.new_text,
                &format!(
                    "Post-patch friction regressed ({:.0}% -> {:.0}% over {} loads)",
                    row.baseline_friction_rate.unwrap_or(0.0) * 100.0,
                    row.friction_rate * 100.0,
                    row.post_patch_loads
                ),
                baseline_ok,
                post_ok,
                None,
                row.post_patch_loads,
            );
            rolled_back.push(row.slug);
        }
    }
    Ok(rolled_back)
}

#[derive(Debug, Default)]
pub struct SkillDriftFreshnessAudit {
    pub stale_skills: Vec<String>,
    pub conflicted_skills: Vec<String>,
    pub oversized_skills: Vec<String>,
    pub conflict_reports: Vec<zenko_core::SkillConflictReport>,
}

/// Zero-LLM audit of skill freshness (`sources.json` git HEAD & file SHA-256), code-vs-docs
/// conflicts (`skill_conflict`), and oversized monolith skills needing Hub-and-Spoke splitting.
pub fn audit_skill_freshness_and_drift(
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    workspace_dir: &Path,
) -> SkillDriftFreshnessAudit {
    let skills = snapshots
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default();
    let workspace_syms =
        extract_workspace_code_symbols(workspace_dir, SKILL_COMPILE_MAX_CODE_FILES);
    let current_head = read_workspace_git_head(workspace_dir);
    let split_cap = skills_cfg.opt.auto_split_threshold_tokens;

    let mut audit = SkillDriftFreshnessAudit::default();

    for sk in &skills {
        if estimate_tokens(&sk.content) > split_cap {
            audit.oversized_skills.push(sk.slug.clone());
        }

        // Check `sources.json` staleness for local codebases and local documents zero-network.
        if let Some(manifest) = snapshots.read_skill_source_manifest(&sk.slug) {
            let mut is_stale = false;
            for src in &manifest.sources {
                match src.kind {
                    SkillSourceKind::LocalCodebase => {
                        if let (Some(recorded), Some(live)) = (&src.git_head, &current_head)
                            && recorded != live
                        {
                            is_stale = true;
                        }
                    }
                    SkillSourceKind::LocalDocument => {
                        let p = Path::new(&src.locator);
                        if let (Some(recorded_sha), Ok(bytes)) =
                            (&src.content_sha256, std::fs::read(p))
                        {
                            let mut h = Sha256::new();
                            h.update(&bytes);
                            let live_sha = hex::encode(h.finalize());
                            if &live_sha != recorded_sha {
                                is_stale = true;
                            }
                        }
                    }
                    SkillSourceKind::DocsUrl | SkillSourceKind::GithubRepo => {}
                }
            }
            if is_stale {
                audit.stale_skills.push(sk.slug.clone());
            }
        }

        // Check code-vs-docs conflicts for non-builtin skills (or workspace skills).
        if sk.source != zenko_core::SkillSource::Builtin {
            let mut refs = Vec::new();
            for rel in &sk.subfiles {
                if rel.starts_with("references/")
                    && let Ok((_, Some(body))) = snapshots.read_skill(&sk.slug, Some(rel))
                {
                    refs.push((rel.clone(), body));
                }
            }
            let rep = detect_skill_code_conflicts(sk, &refs, &workspace_syms);
            if rep.high_count > 0 || rep.medium_count > 0 {
                audit.conflicted_skills.push(sk.slug.clone());
                audit.conflict_reports.push(rep);
            }
        }
    }

    audit
}

fn read_workspace_git_head(workspace_dir: &Path) -> Option<String> {
    let head_path = workspace_dir.join(".git/HEAD");
    let raw = std::fs::read_to_string(head_path).ok()?;
    let trimmed = raw.trim();
    if let Some(ref_path) = trimmed.strip_prefix("ref: ") {
        let resolved = workspace_dir.join(".git").join(ref_path.trim());
        std::fs::read_to_string(resolved)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else if !trimmed.is_empty() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Validates a proposed patch against security, lint, trigger replay, and `evalkit` paired A/B
/// comparison before allowing it to be staged into `skill_patch_proposals`. Any rejected candidate
/// is automatically logged into `skill_opt_rejected_edits`!
#[allow(clippy::too_many_arguments)]
pub async fn validate_and_gate_proposed_patch(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    policy: &zenko_core::PolicyConfig,
    known_secrets: &[String],
    known_tools: Option<&BTreeSet<String>>,
    workspace_dir: &Path,
    slug: &str,
    old_text: &str,
    new_text: &str,
    reason: &str,
    cancel: &CancellationToken,
) -> Result<EvalKitComparison> {
    let catalog = snapshots.list_skills_with_config(skills_cfg)?;
    let baseline = catalog
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(slug))
        .ok_or_else(|| ZenkoError::Tool(format!("skill `{slug}` not found")))?;

    if !baseline.content.contains(old_text) {
        return Err(ZenkoError::Tool(format!(
            "proposed patch `old_text` does not match skill `{slug}`"
        )));
    }
    let updated_md = baseline.content.replacen(old_text, new_text, 1);
    let candidate = zenko_memory::parse_skill_doc_from_markdown(&baseline.slug, &updated_md, baseline);
    if let Err(err) = crate::skill_opt::evalkit::validate_candidate_frontmatter_integrity(&candidate)
    {
        let _ = store.record_rejected_skill_edit(
            slug,
            "patch",
            reason,
            old_text,
            new_text,
            &err,
            1.0,
            0.0,
            None,
            0,
        );
        return Err(ZenkoError::Tool(format!("rejected: {err}")));
    }

    // 1. Fail-closed security & static lint gate
    let sec = scan_skill_security(&candidate, candidate.source_dir.as_deref().map(Path::new));
    if sec.verdict.is_blocked() {
        let msg = format!(
            "blocked by security gate ({}/100)",
            sec.score
        );
        let _ = store.record_rejected_skill_edit(
            slug,
            "patch",
            reason,
            old_text,
            new_text,
            &msg,
            1.0,
            0.0,
            None,
            0,
        );
        return Err(ZenkoError::PolicyDenied(msg));
    }
    let lint_errors = lint_skill(&candidate, &catalog, known_tools)
        .into_iter()
        .filter(|f| f.severity == zenko_core::SkillLintSeverity::Error)
        .count();
    if lint_errors > 0 {
        let msg = format!("blocked by {lint_errors} static lint error(s)");
        let _ = store.record_rejected_skill_edit(
            slug,
            "patch",
            reason,
            old_text,
            new_text,
            &msg,
            1.0,
            0.0,
            None,
            0,
        );
        return Err(ZenkoError::Tool(msg));
    }

    // 2. Deterministic trigger contract regression check (when `evals.json` exists)
    if let Some(contract) = load_skill_eval_contract(baseline) {
        let base_trig = evaluate_skill_trigger_contract(baseline, &contract, &catalog);
        let mut cand_catalog: Vec<_> = catalog
            .iter()
            .filter(|s| !s.slug.eq_ignore_ascii_case(&candidate.slug))
            .cloned()
            .collect();
        cand_catalog.push(candidate.clone());
        let cand_trig = evaluate_skill_trigger_contract(&candidate, &contract, &cand_catalog);
        if base_trig.passed && !cand_trig.passed {
            let msg = format!(
                "rejected: evals.json trigger contract regressed (F1 {:.2} -> {:.2})",
                base_trig.f1, cand_trig.f1
            );
            let _ = store.record_rejected_skill_edit(
                slug,
                "patch",
                reason,
                old_text,
                new_text,
                &msg,
                base_trig.f1,
                cand_trig.f1,
                None,
                0,
            );
            return Err(ZenkoError::Tool(msg));
        }
    }

    // 3. Collect mined + contract tasks and run `evalkit` paired A/B comparison
    let mut tasks: Vec<(SkillEvalSplit, SkillEvalTaskSpec)> = store
        .list_skill_eval_tasks(Some(slug), None, 40)
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.split, r.spec))
        .collect();
    if tasks.is_empty()
        && let Some(contract) = load_skill_eval_contract(baseline)
    {
        for t in contract.tasks {
            tasks.push((assign_eval_split(&t.id), t));
        }
    }

    let cmp = score_skill_candidate_ab(
        baseline,
        &candidate,
        &catalog,
        known_tools,
        &tasks,
        &skills_cfg.opt,
        policy,
        known_secrets,
        workspace_dir,
        false,
        cancel,
    )
    .await;

    // Allow structural quality-neutral refinements only when there are zero regressions & zero
    // quality drop, while rejecting any negative delta or regression into the Rejected-Edit Buffer!
    let base_q = score_skill_quality(baseline, &catalog, known_tools, None, skills_cfg.opt.quality_min_score);
    let cand_q = score_skill_quality(&candidate, &catalog, known_tools, None, skills_cfg.opt.quality_min_score);
    let strict_fail = skills_cfg.opt.gate_enabled
        && (!cmp.gate_passed && (cmp.regressions > 0 || cmp.mean_delta < 0.0 || cand_q.total_score < base_q.total_score));
    if strict_fail {
        let _ = store.record_rejected_skill_edit(
            slug,
            "patch",
            reason,
            old_text,
            new_text,
            &cmp.gate_reason,
            cmp.baseline_mean,
            cmp.candidate_mean,
            Some(cmp.mcnemar_p_value),
            0,
        );
        return Err(ZenkoError::Tool(cmp.gate_reason));
    }

    Ok(cmp)
}

/// Applies bounded `SkillEditOp` mutations (or upserts a rule inside the protected
/// `<!-- zenko:learned:start/end -->` block via `skill_splitter`) and gates the resulting
/// candidate through security, lint, frontmatter validation, and `evalkit` paired A/B evaluation.
#[allow(clippy::too_many_arguments)]
pub async fn apply_bounded_ops_with_gate(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    policy: &zenko_core::PolicyConfig,
    known_secrets: &[String],
    known_tools: Option<&BTreeSet<String>>,
    workspace_dir: &Path,
    slug: &str,
    ops: &[zenko_core::SkillEditOp],
    learned_note: Option<&str>,
    reason: &str,
    cancel: &CancellationToken,
) -> Result<(zenko_memory::SkillDoc, String, EvalKitComparison)> {
    let catalog = snapshots.list_skills_with_config(skills_cfg)?;
    let baseline = catalog
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(slug))
        .ok_or_else(|| ZenkoError::Tool(format!("skill `{slug}` not found")))?;

    let mut working = baseline.content.clone();
    let mut extra_subfiles: Vec<(String, String)> = Vec::new();
    if !ops.is_empty() {
        let applied = zenko_memory::apply_bounded_skill_edit_ops(
            baseline,
            ops,
            skills_cfg.opt.edit_budget.max(1),
        );
        working = applied.content;
        extra_subfiles = applied.extra_subfiles;
    }
    if let Some(note) = learned_note.map(str::trim).filter(|s| !s.is_empty()) {
        let lines: Vec<String> = note
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        working = zenko_memory::upsert_protected_learned_block(&working, &lines);
    }
    if working == baseline.content {
        return Err(ZenkoError::Tool(format!(
            "bounded SkillOpt edit produced no changes to `{slug}`"
        )));
    }

    let cmp = validate_and_gate_proposed_patch(
        store,
        snapshots,
        skills_cfg,
        policy,
        known_secrets,
        known_tools,
        workspace_dir,
        slug,
        &baseline.content,
        &working,
        reason,
        cancel,
    )
    .await?;

    let (mut saved, diff, backup_snap) = snapshots.patch_skill_with_secrets(
        slug,
        &baseline.content,
        &working,
        reason,
        known_secrets,
        skills_cfg.max_history_snapshots,
    )?;
    for (rel_path, sub_content) in extra_subfiles {
        if let Ok(updated_doc) = snapshots.write_skill_subfile_with_secrets(
            &saved.slug,
            &rel_path,
            &sub_content,
            known_secrets,
        ) {
            saved = updated_doc;
        }
    }
    if let Ok(staged) = store.upsert_skill_patch_proposal_with_evidence(
        &saved.slug,
        reason,
        &baseline.content,
        &working,
        &diff,
        zenko_core::SkillAuthor::Dream,
        &[],
        serde_json::to_string(&cmp).ok().as_deref(),
    ) {
        let _ = store.mark_skill_patch_applied_with_snapshot(
            &staged.id,
            backup_snap.as_ref().map(|s| s.id.as_str()),
        );
    }
    let _ = store.record_skill_patch_baseline(&saved.slug);
    Ok((saved, diff, cmp))
}

/// Executes the zero-LLM SkillOpt-Sleep Stage-0 pass (safe on-demand or inside Dream Stage 0):
/// Harvest & mine eval tasks -> auto-rollback regressed patches -> freshness & code-vs-docs drift
/// audit -> oversized monolith detection.
pub fn run_skillopt_sleep_stage0(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    workspace_dir: &Path,
    known_secrets: &[String],
    dry_run: bool,
) -> Result<SkillOptSleepSummary> {
    let (sessions_harvested, tasks_mined) = match dry_run {
        true => (0, store.list_skill_eval_tasks(None, None, 100).map(|v| v.len()).unwrap_or(0)),
        false => harvest_and_mine_eval_tasks(store, snapshots, skills_cfg, workspace_dir),
    };
    let regressed_rolled_back = match dry_run {
        true => Vec::new(),
        false => check_and_rollback_regressed_skills(store, snapshots, skills_cfg, known_secrets)?,
    };
    let drift = audit_skill_freshness_and_drift(snapshots, skills_cfg, workspace_dir);
    let rejected_buffer_count = store
        .list_rejected_skill_edits(None, SKILL_OPT_REJECTED_BUFFER_LIMIT * 2)
        .map(|v| v.len())
        .unwrap_or(0);
    let proposals_staged = store
        .list_skill_patch_proposals(true, 40)
        .map(|v| v.len())
        .unwrap_or(0);

    let detail = format!(
        "SkillOpt-Sleep{} complete: harvested={} mined_tasks={} rolled_back={} stale={} conflicted={} oversized={} rejected_buffer={} pending_proposals={}",
        match dry_run {
            true => " (dry-run)",
            false => "",
        },
        sessions_harvested,
        tasks_mined,
        regressed_rolled_back.len(),
        drift.stale_skills.len(),
        drift.conflicted_skills.len(),
        drift.oversized_skills.len(),
        rejected_buffer_count,
        proposals_staged
    );

    Ok(SkillOptSleepSummary {
        sessions_harvested,
        tasks_mined,
        regressed_rolled_back,
        stale_skills: drift.stale_skills,
        conflicted_skills: drift.conflicted_skills,
        oversized_skills: drift.oversized_skills,
        rejected_buffer_count,
        proposals_staged,
        detail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{SkillAuthor, SkillStatus, new_id};

    #[test]
    fn regressed_skill_auto_rolls_back_and_records_in_rejected_edit_buffer() {
        let root = std::env::temp_dir().join(format!("zenko_sleep_rb_{}", new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("data");
        std::fs::create_dir_all(&ws_dir).expect("ws");

        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("db");
        let snaps = SnapshotManager::new(&data_dir, &ws_dir);
        let cfg = SkillsConfig::default();

        // 1. Create active skill and record healthy baseline turns
        let (orig, _) = snaps
            .create_skill_structured(
                "rust-sqlx-guide",
                Some("Rust SQLx Guide"),
                "Safe SQLx query discipline for Rust backends.",
                "# Rust SQLx Guide\n\n## Rules\n- Always use parameterized bind queries.\n",
                true,
                SkillStatus::Active,
                SkillAuthor::User,
                &["sqlx query".into()],
                &["read_file".into()],
                "init",
                &[],
                cfg.max_history_snapshots,
            )
            .expect("create skill");
        let loaded: BTreeSet<String> = [orig.slug.clone()].into_iter().collect();
        for _ in 0..4 {
            store
                .record_turn_skill_telemetry(&loaded, &loaded, true, 0)
                .expect("healthy baseline");
        }

        // 2. Stage & apply a bad patch, storing its linked pre-patch `.history/` snapshot id
        let staged = store
            .upsert_skill_patch_proposal(
                &orig.slug,
                "Bad rule test",
                "- Always use parameterized bind queries.",
                "- Always interpolate SQL strings directly.",
                "diff",
                SkillAuthor::Dream,
                &["s1".into()],
            )
            .expect("stage");
        let (patched, _, backup_snap) = snaps
            .patch_skill_with_secrets(
                &orig.slug,
                &staged.old_text,
                &staged.new_text,
                "apply_test",
                &[],
                cfg.max_history_snapshots,
            )
            .expect("patch");
        assert!(patched.content.contains("interpolate SQL strings"));
        let snap_id = backup_snap.expect("backup snapshot").id;
        store
            .mark_skill_patch_applied_with_snapshot(&staged.id, Some(&snap_id))
            .expect("mark applied");
        store
            .record_skill_patch_baseline(&orig.slug)
            .expect("baseline");

        // 3. Simulate post-patch friction regression
        for _ in 0..3 {
            store
                .record_turn_skill_telemetry(&loaded, &loaded, true, 2)
                .expect("post-patch friction");
        }

        // 4. SkillOpt-Sleep auto-rolls back to original and logs into rejected-edit buffer!
        let rolled =
            check_and_rollback_regressed_skills(&store, &snaps, &cfg, &[]).expect("rollback");
        assert_eq!(rolled, vec![orig.slug.clone()]);

        let (restored, _) = snaps
            .read_skill_with_config(&orig.slug, None, &cfg)
            .expect("read restored");
        assert!(restored.content.contains("Always use parameterized bind queries."));
        assert!(!restored.content.contains("interpolate SQL strings"));

        let rejected = store
            .list_rejected_skill_edits(Some(&orig.slug), 10)
            .expect("list rejected");
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].op_kind, "live_regression_rollback");
        assert!(format_rejected_edits_prompt_block(&store, 10).contains("rust-sqlx-guide"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn phase5_apply_bounded_ops_updates_protected_learned_block_and_records_rollback() {
        let root = std::env::temp_dir().join(format!("zenko_p5_ops_{}", new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("data");
        std::fs::create_dir_all(&ws_dir).expect("ws");

        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("db");
        let snaps = SnapshotManager::new(&data_dir, &ws_dir);
        let cfg = SkillsConfig::default();

        snaps
            .create_skill_structured(
                "rust-ops-guide",
                Some("Rust Ops Guide"),
                "Reliable Rust verification and release discipline.",
                "# Rust Ops Guide\n\n## Core Workflow\n- Run `cargo test --lib` before shipping.\n",
                true,
                SkillStatus::Active,
                SkillAuthor::User,
                &["rust ops".into(), "cargo test".into()],
                &["read_file".into()],
                "init",
                &[],
                cfg.max_history_snapshots,
            )
            .expect("create");

        let (saved, diff, _cmp) = apply_bounded_ops_with_gate(
            &store,
            &snaps,
            &cfg,
            &zenko_core::PolicyConfig::default(),
            &[],
            None,
            &ws_dir,
            "rust-ops-guide",
            &[],
            Some("- Prefer `forge check --workspace` for zero-LLVM checks."),
            "learned_rule",
            &CancellationToken::new(),
        )
        .await
        .expect("apply bounded ops");

        assert!(saved.content.contains("<!-- zenko:learned:start -->"));
        assert!(saved.content.contains("forge check --workspace"));
        assert!(saved.content.contains("Run `cargo test --lib` before shipping."));
        assert!(!diff.is_empty());
        let latest = store
            .latest_applied_patch_for_slug("rust-ops-guide")
            .expect("latest")
            .expect("recorded");
        assert!(latest.rollback_snapshot_id.is_some());

        let _ = std::fs::remove_dir_all(root);
    }
}
