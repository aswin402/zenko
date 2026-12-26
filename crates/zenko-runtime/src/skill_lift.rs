//! Pure-Rust, Zero-LLM 5-Dimension Observational Skill Lift Engine & Declarative
//! `evals.json` Trigger Precision/Recall Replay.
//!
//! Computes baseline-vs-treatment observational lift directly from SQLite `skill_telemetry`
//! and `skill_lift_baselines` (zero extra LLM spend, zero Docker/Harbor bloat):
//! - **Correctness** (0-100): treatment turn completion accuracy
//! - **Discoverability** (0-100): Turn-0 adoption rate (`loaded / recommended`)
//! - **Effectiveness** (0-100): low-friction execution rate (`1 - friction_rate`) + lift delta
//! - **Efficiency** (0-100): token consumption improvement vs matched/domain baseline
//! - **Security** (0-100): compound `scan_skill_security` score (incl. Level-2 subfiles)
//!
//! Feeds bounded `+4` / `-4` closed-loop ranking adjustments back into Turn-0
//! `<recommended_skills>` and surfaces `NegativeLift` & failing `evals.json` contracts to
//! Dream and `zenko eval`.

use crate::context_engine::match_relevant_skills;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use zenko_core::{
    SECURITY_SCAN_MAX_SUBFILE_BYTES, SKILL_5D_CORRECTNESS_WEIGHT, SKILL_5D_DISCOVERABILITY_WEIGHT,
    SKILL_5D_EFFECTIVENESS_WEIGHT, SKILL_5D_EFFICIENCY_WEIGHT, SKILL_5D_SECURITY_WEIGHT,
    SKILL_EVAL_CONTRACT_FILENAME, SKILL_EVAL_MAX_PROMPTS, SKILL_LIFT_EFFICIENCY_WEIGHT,
    SKILL_LIFT_FRICTION_WEIGHT, SKILL_LIFT_MIN_BASELINE_TURNS, SKILL_LIFT_MIN_TREATMENT_TURNS,
    SKILL_LIFT_NEGATIVE_THRESHOLD, SKILL_LIFT_POSITIVE_THRESHOLD, SKILL_LIFT_SUCCESS_WEIGHT,
    SKILL_LIFT_TURN0_BOOST_POINTS, SKILL_LIFT_TURN0_PENALTY_POINTS, SKILL_MATCH_MAX_SUGGESTIONS,
    SkillEvalContract, SkillFiveDimensionScore, SkillHealthStatus, SkillLiftBaselineRecord,
    SkillLiftSummary, SkillLiftVerdict, SkillTelemetryRecord, SkillTriggerReplayReport,
};
use zenko_memory::{SkillDoc, scan_skill_security};

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn clamp_u8_pct(ratio: f64) -> u8 {
    (ratio.clamp(0.0, 1.0) * 100.0).round() as u8
}

struct BaselineStats {
    turns: u64,
    success_rate: f64,
    friction_rate: f64,
    avg_tokens: f64,
}

fn resolve_baseline_for_skill(
    rec: &SkillTelemetryRecord,
    domain_baseline: Option<&SkillLiftBaselineRecord>,
) -> Option<BaselineStats> {
    // 1. Prefer direct matched-control turns (same skill recommended at Turn-0, not loaded)
    if rec.baseline_unloaded_turns >= SKILL_LIFT_MIN_BASELINE_TURNS {
        let t = rec.baseline_unloaded_turns as f64;
        return Some(BaselineStats {
            turns: rec.baseline_unloaded_turns,
            success_rate: (rec.baseline_unloaded_succeeded as f64 / t).clamp(0.0, 1.0),
            friction_rate: (rec.baseline_unloaded_retries as f64 / t).clamp(0.0, 1.0),
            avg_tokens: (rec.baseline_unloaded_tokens as f64) / t,
        });
    }
    // 2. Fallback to rolling no-skill observational baseline for the workspace/global scope
    if let Some(base) = domain_baseline
        && base.turns_total >= SKILL_LIFT_MIN_BASELINE_TURNS
    {
        let t = base.turns_total as f64;
        return Some(BaselineStats {
            turns: base.turns_total,
            success_rate: (base.turns_succeeded as f64 / t).clamp(0.0, 1.0),
            friction_rate: (base.turns_with_retries as f64 / t).clamp(0.0, 1.0),
            avg_tokens: (base.total_tokens as f64) / t,
        });
    }
    None
}

/// Computes observational Baseline-vs-Treatment Skill Lift & 5-dimension scorecards across
/// all skills with recorded telemetry.
pub fn compute_skill_lift_summaries(
    telemetry: &[SkillTelemetryRecord],
    skills: &[SkillDoc],
    domain_baseline: Option<&SkillLiftBaselineRecord>,
) -> Vec<SkillLiftSummary> {
    let skill_map: BTreeMap<String, &SkillDoc> = skills
        .iter()
        .map(|s| (s.slug.to_ascii_lowercase(), s))
        .collect();

    let mut out: Vec<SkillLiftSummary> = Vec::with_capacity(telemetry.len());
    for rec in telemetry {
        if rec.loaded_count == 0 && rec.recommended_count == 0 {
            continue;
        }
        let treat_turns = rec.loaded_count;
        let treat_succ_rate = match treat_turns > 0 {
            true => (rec.turns_succeeded as f64 / treat_turns as f64).clamp(0.0, 1.0),
            false => 0.0,
        };
        let treat_friction_rate = rec.friction_rate.clamp(0.0, 1.0);
        let treat_avg_tokens = match treat_turns > 0 {
            true => (rec.total_tokens_loaded as f64) / (treat_turns as f64),
            false => 0.0,
        };

        let baseline = resolve_baseline_for_skill(rec, domain_baseline);
        let (baseline_turns, base_succ_rate, delta_succ, delta_fric, delta_tok_eff, composite_lift) =
            match baseline {
                Some(ref b) if treat_turns >= SKILL_LIFT_MIN_TREATMENT_TURNS => {
                    let ds = treat_succ_rate - b.success_rate;
                    // Positive delta_fric means LESS friction when the skill is loaded
                    let df = b.friction_rate - treat_friction_rate;
                    let dt = match b.avg_tokens > 0.0 && treat_avg_tokens > 0.0 {
                        true => ((b.avg_tokens - treat_avg_tokens) / b.avg_tokens).clamp(-1.0, 1.0),
                        false => 0.0,
                    };
                    let comp = SKILL_LIFT_SUCCESS_WEIGHT * ds
                        + SKILL_LIFT_FRICTION_WEIGHT * df
                        + SKILL_LIFT_EFFICIENCY_WEIGHT * dt;
                    (b.turns, b.success_rate, ds, df, dt, comp)
                }
                Some(ref b) => (b.turns, b.success_rate, 0.0, 0.0, 0.0, 0.0),
                None => (0, 0.0, 0.0, 0.0, 0.0, 0.0),
            };

        let verdict = match (
            treat_turns >= SKILL_LIFT_MIN_TREATMENT_TURNS
                && baseline_turns >= SKILL_LIFT_MIN_BASELINE_TURNS,
            composite_lift,
        ) {
            (false, _) => SkillLiftVerdict::InsufficientData,
            (true, lift) if lift >= SKILL_LIFT_POSITIVE_THRESHOLD => SkillLiftVerdict::PositiveLift,
            (true, lift) if lift <= SKILL_LIFT_NEGATIVE_THRESHOLD => SkillLiftVerdict::NegativeLift,
            (true, _) => SkillLiftVerdict::Neutral,
        };

        let security_score: u8 = skill_map
            .get(&rec.slug.to_ascii_lowercase())
            .map(|sk| scan_skill_security(sk, sk.source_dir.as_deref().map(Path::new)).score)
            .unwrap_or(100);

        let correctness = match treat_turns > 0 {
            true => clamp_u8_pct(treat_succ_rate),
            false => 75,
        };
        let discoverability = clamp_u8_pct(rec.adoption_rate);
        let effectiveness = match treat_turns > 0 {
            true => clamp_u8_pct((1.0 - treat_friction_rate + 0.25 * delta_succ).clamp(0.0, 1.0)),
            false => 75,
        };
        let efficiency = match treat_avg_tokens > 0.0 && baseline_turns >= SKILL_LIFT_MIN_BASELINE_TURNS
        {
            true => clamp_u8_pct((0.50 + 0.50 * delta_tok_eff).clamp(0.0, 1.0)),
            false => 75,
        };
        let overall = (SKILL_5D_CORRECTNESS_WEIGHT * f64::from(correctness)
            + SKILL_5D_DISCOVERABILITY_WEIGHT * f64::from(discoverability)
            + SKILL_5D_EFFECTIVENESS_WEIGHT * f64::from(effectiveness)
            + SKILL_5D_EFFICIENCY_WEIGHT * f64::from(efficiency)
            + SKILL_5D_SECURITY_WEIGHT * f64::from(security_score))
        .round()
        .clamp(0.0, 100.0) as u8;

        let turn0_score_delta = match (verdict, rec.health) {
            (_, SkillHealthStatus::Regressed) | (SkillLiftVerdict::NegativeLift, _) => {
                SKILL_LIFT_TURN0_PENALTY_POINTS
            }
            (SkillLiftVerdict::PositiveLift, SkillHealthStatus::Healthy) => {
                SKILL_LIFT_TURN0_BOOST_POINTS
            }
            _ => 0,
        };

        out.push(SkillLiftSummary {
            slug: rec.slug.clone(),
            verdict,
            treatment_turns: treat_turns,
            baseline_turns,
            treatment_success_rate: round3(treat_succ_rate),
            baseline_success_rate: round3(base_succ_rate),
            delta_success_rate: round3(delta_succ),
            delta_friction_rate: round3(delta_fric),
            delta_token_efficiency: round3(delta_tok_eff),
            composite_lift: round3(composite_lift),
            dimensions: SkillFiveDimensionScore {
                correctness,
                discoverability,
                effectiveness,
                efficiency,
                security: security_score,
                overall,
            },
            turn0_score_delta,
        });
    }

    // Order NegativeLift first (highest remediation priority), then lowest composite lift
    out.sort_by(|a, b| {
        let rank = |v: SkillLiftVerdict| match v {
            SkillLiftVerdict::NegativeLift => 0u8,
            SkillLiftVerdict::PositiveLift => 1u8,
            SkillLiftVerdict::Neutral => 2u8,
            SkillLiftVerdict::InsufficientData => 3u8,
        };
        rank(a.verdict)
            .cmp(&rank(b.verdict))
            .then_with(|| a.composite_lift.total_cmp(&b.composite_lift))
            .then_with(|| a.slug.cmp(&b.slug))
    });
    out
}

/// Builds a compact slug -> Turn-0 score adjustment map (`+4` proven boost / `-4` drag demotion)
/// for autonomous closed-loop skill ranking without extra LLM calls.
pub fn build_turn0_lift_adjustments(
    telemetry: &[SkillTelemetryRecord],
    skills: &[SkillDoc],
    domain_baseline: Option<&SkillLiftBaselineRecord>,
) -> BTreeMap<String, i32> {
    compute_skill_lift_summaries(telemetry, skills, domain_baseline)
        .into_iter()
        .filter(|s| s.turn0_score_delta != 0)
        .map(|s| (s.slug.to_ascii_lowercase(), s.turn0_score_delta))
        .collect()
}

/// Loads an optional declarative `evals.json` contract from `skill.source_dir` with fail-closed
/// symlink-escape containment and byte/prompt caps.
pub fn load_skill_eval_contract(skill: &SkillDoc) -> Option<SkillEvalContract> {
    let root = Path::new(skill.source_dir.as_deref()?);
    let canon_root = fs::canonicalize(root).ok()?;
    let eval_path = canon_root.join(SKILL_EVAL_CONTRACT_FILENAME);
    if !eval_path.is_file() {
        return None;
    }
    let canon_file = fs::canonicalize(&eval_path).ok()?;
    if !canon_file.starts_with(&canon_root) {
        return None;
    }
    let meta = fs::metadata(&canon_file).ok()?;
    if meta.len() > SECURITY_SCAN_MAX_SUBFILE_BYTES {
        return None;
    }
    let raw = fs::read_to_string(&canon_file).ok()?;
    let mut parsed: SkillEvalContract = serde_json::from_str(&raw).ok()?;
    parsed.positive_prompts.truncate(SKILL_EVAL_MAX_PROMPTS);
    parsed.negative_prompts.truncate(SKILL_EVAL_MAX_PROMPTS);
    parsed.min_precision = parsed.min_precision.clamp(0.0, 1.0);
    parsed.min_recall = parsed.min_recall.clamp(0.0, 1.0);
    Some(parsed)
}

/// Deterministically replays a skill's `evals.json` positive & negative prompts against Zenko's
/// live Turn-0 skill matcher, returning exact precision, recall, F1, and missed/false triggers.
pub fn evaluate_skill_trigger_contract(
    skill: &SkillDoc,
    contract: &SkillEvalContract,
    catalog: &[SkillDoc],
) -> SkillTriggerReplayReport {
    let mut tp = 0usize;
    let mut fn_count = 0usize;
    let mut fp = 0usize;
    let mut tn = 0usize;
    let mut missed_positive = Vec::new();
    let mut false_negative = Vec::new();

    for prompt in &contract.positive_prompts {
        let p = prompt.trim();
        if p.is_empty() {
            continue;
        }
        let hits = match_relevant_skills(p, catalog, SKILL_MATCH_MAX_SUGGESTIONS);
        let matched = hits.iter().any(|h| h.slug.eq_ignore_ascii_case(&skill.slug));
        match matched {
            true => tp += 1,
            false => {
                fn_count += 1;
                missed_positive.push(p.to_string());
            }
        }
    }

    for prompt in &contract.negative_prompts {
        let p = prompt.trim();
        if p.is_empty() {
            continue;
        }
        let hits = match_relevant_skills(p, catalog, SKILL_MATCH_MAX_SUGGESTIONS);
        let matched = hits.iter().any(|h| h.slug.eq_ignore_ascii_case(&skill.slug));
        match matched {
            true => {
                fp += 1;
                false_negative.push(p.to_string());
            }
            false => tn += 1,
        }
    }

    let precision = match tp + fp {
        0 => 1.0,
        denom => (tp as f64) / (denom as f64),
    };
    let recall = match tp + fn_count {
        0 => 1.0,
        denom => (tp as f64) / (denom as f64),
    };
    let f1 = match precision + recall > 0.0 {
        true => 2.0 * precision * recall / (precision + recall),
        false => 0.0,
    };
    let passed = precision >= contract.min_precision && recall >= contract.min_recall;

    SkillTriggerReplayReport {
        slug: skill.slug.clone(),
        passed,
        true_positives: tp,
        false_positives: fp,
        false_negatives: fn_count,
        true_negatives: tn,
        precision: round3(precision),
        recall: round3(recall),
        f1: round3(f1),
        missed_positive_prompts: missed_positive,
        false_triggered_negative_prompts: false_negative,
    }
}

/// Evaluates every skill in `catalog` that provides an optional `evals.json` Level-2 subfile.
pub fn evaluate_all_skill_trigger_contracts(catalog: &[SkillDoc]) -> Vec<SkillTriggerReplayReport> {
    let mut reports = Vec::new();
    for sk in catalog {
        if let Some(contract) = load_skill_eval_contract(sk) {
            reports.push(evaluate_skill_trigger_contract(sk, &contract, catalog));
        }
    }
    reports.sort_by(|a, b| a.passed.cmp(&b.passed).then_with(|| a.slug.cmp(&b.slug)));
    reports
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use zenko_core::{SkillAuthor, SkillSource, SkillStatus};

    fn make_skill(slug: &str, triggers: &[&str], desc: &str) -> SkillDoc {
        SkillDoc {
            slug: slug.into(),
            name: slug.into(),
            description: desc.into(),
            content: "# Clean Skill\nFollow deterministic verification steps cleanly.\n".into(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::User,
            source: SkillSource::Global,
            triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 48,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        }
    }

    fn make_telemetry(
        slug: &str,
        rec: u64,
        loaded: u64,
        succ: u64,
        retries: u64,
        tokens: u64,
        base_turns: u64,
        base_succ: u64,
        base_retries: u64,
        base_tokens: u64,
    ) -> SkillTelemetryRecord {
        SkillTelemetryRecord {
            slug: slug.into(),
            recommended_count: rec,
            loaded_count: loaded,
            turns_succeeded: succ,
            turns_with_retries: retries,
            total_tool_errors: retries * 2,
            adoption_rate: if rec > 0 { loaded as f64 / rec as f64 } else { 1.0 },
            friction_rate: if loaded > 0 { retries as f64 / loaded as f64 } else { 0.0 },
            health: SkillHealthStatus::Healthy,
            baseline_friction_rate: None,
            post_patch_loads: 0,
            post_patch_retries: 0,
            patched_at: None,
            last_recommended_at: Some(Utc::now()),
            last_loaded_at: Some(Utc::now()),
            total_tokens_loaded: tokens,
            baseline_unloaded_turns: base_turns,
            baseline_unloaded_succeeded: base_succ,
            baseline_unloaded_retries: base_retries,
            baseline_unloaded_tokens: base_tokens,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn computes_positive_and_negative_observational_skill_lift_and_turn0_deltas() {
        let sk_good = make_skill("rust-winner", &["cargo error"], "Rust build fixes.");
        let sk_bad = make_skill("noisy-drag", &["deploy"], "Bloated deploy checklist.");

        // Winner: 100% success, 0% friction, 8k tok vs baseline 60% success, 40% friction, 12k tok
        let tel_good = make_telemetry("rust-winner", 6, 5, 5, 0, 40_000, 5, 3, 2, 60_000);
        // Drag: 40% success, 60% friction, 18k tok vs baseline 80% success, 20% friction, 10k tok
        let tel_bad = make_telemetry("noisy-drag", 8, 5, 2, 3, 90_000, 5, 4, 1, 50_000);

        let catalog = [sk_good, sk_bad];
        let tel = [tel_good, tel_bad];
        let summaries = compute_skill_lift_summaries(&tel, &catalog, None);

        let bad = summaries.iter().find(|s| s.slug == "noisy-drag").expect("bad");
        assert_eq!(bad.verdict, SkillLiftVerdict::NegativeLift);
        assert!(bad.composite_lift <= SKILL_LIFT_NEGATIVE_THRESHOLD);
        assert_eq!(bad.turn0_score_delta, SKILL_LIFT_TURN0_PENALTY_POINTS);

        let good = summaries.iter().find(|s| s.slug == "rust-winner").expect("good");
        assert_eq!(good.verdict, SkillLiftVerdict::PositiveLift);
        assert!(good.composite_lift >= SKILL_LIFT_POSITIVE_THRESHOLD);
        assert_eq!(good.turn0_score_delta, SKILL_LIFT_TURN0_BOOST_POINTS);
        assert!(good.dimensions.overall > bad.dimensions.overall);
        assert_eq!(good.dimensions.security, 100);
    }

    #[test]
    fn trigger_contract_replay_computes_exact_precision_recall_and_catches_misses() {
        let rust_sk = make_skill(
            "rust-borrow-guide",
            &["borrow checker error", "cargo clippy lint"],
            "Rust borrow checker and clippy diagnostics discipline.",
        );
        let py_sk = make_skill(
            "python-pytest-guide",
            &["pytest fixture failure"],
            "Python pytest async test patterns.",
        );
        let catalog = [rust_sk.clone(), py_sk];

        let passing_contract = SkillEvalContract {
            positive_prompts: vec![
                "Help me fix this borrow checker error in main.rs".into(),
                "Run cargo clippy lint on my crate".into(),
            ],
            negative_prompts: vec![
                "Fix my pytest fixture failure in test_api.py".into(),
                "Design a CSS flexbox navbar".into(),
            ],
            min_precision: 0.80,
            min_recall: 0.80,
            tasks: Vec::new(),
        };
        let rep_ok = evaluate_skill_trigger_contract(&rust_sk, &passing_contract, &catalog);
        assert!(rep_ok.passed, "expected pass: {rep_ok:?}");
        assert_eq!(rep_ok.precision, 1.0);
        assert_eq!(rep_ok.recall, 1.0);
        assert_eq!(rep_ok.f1, 1.0);

        let failing_contract = SkillEvalContract {
            positive_prompts: vec![
                "Fix this borrow checker error".into(),
                "Optimize SQLite vacuum WAL checkpoints".into(), // should NOT match rust-borrow-guide
            ],
            negative_prompts: vec!["Run cargo clippy lint now".into()], // false positive!
            min_precision: 0.80,
            min_recall: 0.80,
            tasks: Vec::new(),
        };
        let rep_fail = evaluate_skill_trigger_contract(&rust_sk, &failing_contract, &catalog);
        assert!(!rep_fail.passed);
        assert_eq!(rep_fail.missed_positive_prompts.len(), 1);
        assert_eq!(rep_fail.false_triggered_negative_prompts.len(), 1);
    }
}
