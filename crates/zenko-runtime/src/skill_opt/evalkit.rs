//! Pure-Rust Statistical Skill Evaluation Engine (`evalkit`).
//!
//! Zero Python, zero external math crates, zero regex, zero `.unwrap()`:
//! - Deterministic FNV-1a `train` / `valid_select` / `valid_unseen` split partitioning.
//! - Exact two-sided McNemar's test computed in log-space (handles arbitrary discordant counts).
//! - Deterministic xorshift64* paired bootstrap 95% confidence intervals.
//! - Hard / Soft / Mixed scoring with optional `gate_no_regression` enforcement.

use crate::context_engine::match_relevant_skills;
use crate::goals::run_verify_argv;
use crate::policy::evaluate_verify_command_safety;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    EvalKitComparison, EvalPairOutcome, PolicyConfig, SKILL_OPT_DEFAULT_MIN_LIFT,
    SKILL_OPT_VALID_SELECT_PCT, SKILL_OPT_VALID_UNSEEN_PCT, SKILL_OPT_VERIFY_TIMEOUT_SECS,
    SkillEvalSplit, SkillEvalTaskSpec, SkillOptConfig, SkillOptGateMetric,
};
use zenko_memory::{SkillDoc, score_skill_quality};

/// Deterministically partitions a task id into `Train` (60%), `ValidSelect` (20%),
/// or `ValidUnseen` (20%) using FNV-1a 64-bit hashing.
pub fn assign_eval_split(task_id: &str) -> SkillEvalSplit {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in task_id.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let bucket = hash % 100;
    match bucket {
        b if b < SKILL_OPT_VALID_UNSEEN_PCT => SkillEvalSplit::ValidUnseen,
        b if b < SKILL_OPT_VALID_UNSEEN_PCT + SKILL_OPT_VALID_SELECT_PCT => {
            SkillEvalSplit::ValidSelect
        }
        _ => SkillEvalSplit::Train,
    }
}

/// Blends binary hard verification (`hard`) and continuous soft score (`soft` in `0.0..=1.0`)
/// according to `SkillOptGateMetric`.
pub fn blend_eval_score(hard: bool, soft: f64, metric: SkillOptGateMetric) -> f64 {
    let h = match hard {
        true => 1.0,
        false => 0.0,
    };
    let s = soft.clamp(0.0, 1.0);
    match metric {
        SkillOptGateMetric::Hard => h,
        SkillOptGateMetric::Soft => s,
        SkillOptGateMetric::Mixed => 0.65 * h + 0.35 * s,
    }
}

/// Log-factorial via exact prefix sum for `n <= 256` and Stirling's series above `256`.
fn ln_factorial(n: usize) -> f64 {
    if n <= 1 {
        return 0.0;
    }
    if n <= 256 {
        let mut acc = 0.0f64;
        for k in 2..=n {
            acc += (k as f64).ln();
        }
        return acc;
    }
    let nf = n as f64;
    nf * nf.ln() - nf + 0.5 * (2.0 * std::f64::consts::PI * nf).ln() + 1.0 / (12.0 * nf)
}

/// Exact two-sided McNemar's test p-value on paired discordant outcomes:
/// `b_only_wins` = candidate passed & baseline failed; `a_only_wins` = baseline passed & candidate failed.
pub fn exact_mcnemar_two_sided_p(b_only_wins: usize, a_only_wins: usize) -> f64 {
    let n = b_only_wins.saturating_add(a_only_wins);
    if n == 0 {
        return 1.0;
    }
    let k = b_only_wins.min(a_only_wins);
    let ln_two_n = (n as f64) * std::f64::consts::LN_2;
    let ln_n_fact = ln_factorial(n);
    let mut tail = 0.0f64;
    for i in 0..=k {
        let ln_prob = ln_n_fact - ln_factorial(i) - ln_factorial(n - i) - ln_two_n;
        tail += ln_prob.exp();
    }
    (2.0 * tail).clamp(0.0, 1.0)
}

/// Deterministic xorshift64* paired bootstrap 95% confidence interval `(low, high)` for mean deltas.
pub fn paired_bootstrap_ci(deltas: &[f64], iterations: usize, seed: u64) -> (f64, f64) {
    if deltas.is_empty() {
        return (0.0, 0.0);
    }
    let n = deltas.len();
    let iters = iterations.clamp(100, 10_000);
    let mut state = match seed {
        0 => 0x9e37_79b9_7f4a_7c15u64,
        s => s,
    };
    let mut means = Vec::with_capacity(iters);
    let inv_n = 1.0 / (n as f64);

    for _ in 0..iters {
        let mut sum = 0.0f64;
        for _ in 0..n {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let rnd = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
            let idx = (rnd as usize) % n;
            sum += deltas[idx];
        }
        means.push(sum * inv_n);
    }

    means.sort_by(|a, b| a.total_cmp(b));
    let low_idx = ((iters as f64) * 0.025).floor() as usize;
    let high_idx = ((iters as f64) * 0.975).ceil() as usize;
    let lo = means[low_idx.min(iters - 1)];
    let hi = means[high_idx.min(iters - 1)];
    (lo, hi)
}

/// Evaluates paired A/B outcomes through the SkillOpt held-out validation gate.
pub fn evaluate_paired_ab_gate(
    all_outcomes: Vec<EvalPairOutcome>,
    cfg: &SkillOptConfig,
) -> EvalKitComparison {
    // Prefer held-out splits (`ValidSelect` / `ValidUnseen`) whenever available so `Train` tasks
    // never mask overfitting.
    let has_heldout = all_outcomes.iter().any(|o| o.split != SkillEvalSplit::Train);
    let gated: Vec<&EvalPairOutcome> = match has_heldout {
        true => all_outcomes
            .iter()
            .filter(|o| o.split != SkillEvalSplit::Train)
            .collect(),
        false => all_outcomes.iter().collect(),
    };

    let pairs_evaluated = gated.len();
    if pairs_evaluated == 0 {
        return EvalKitComparison {
            pairs_evaluated: 0,
            baseline_mean: 0.0,
            candidate_mean: 0.0,
            mean_delta: 0.0,
            b_only_wins: 0,
            a_only_wins: 0,
            mcnemar_p_value: 1.0,
            bootstrap_ci_low: 0.0,
            bootstrap_ci_high: 0.0,
            regressions: 0,
            gate_passed: !cfg.gate_enabled,
            gate_reason: match cfg.gate_enabled {
                true => "no held-out evaluation pairs available".into(),
                false => "gate disabled (greedy mode)".into(),
            },
            outcomes: all_outcomes,
        };
    }

    let inv = 1.0 / (pairs_evaluated as f64);
    let baseline_mean = gated.iter().map(|o| o.baseline_score).sum::<f64>() * inv;
    let candidate_mean = gated.iter().map(|o| o.candidate_score).sum::<f64>() * inv;
    let mean_delta = candidate_mean - baseline_mean;

    let mut b_only_wins = 0usize;
    let mut a_only_wins = 0usize;
    let mut regressions = 0usize;
    let mut deltas = Vec::with_capacity(pairs_evaluated);

    for o in &gated {
        if o.candidate_hard && !o.baseline_hard {
            b_only_wins += 1;
        } else if o.baseline_hard && !o.candidate_hard {
            a_only_wins += 1;
        }
        if o.candidate_score + 1e-6 < o.baseline_score {
            regressions += 1;
        }
        deltas.push(o.candidate_score - o.baseline_score);
    }

    let mcnemar_p_value = exact_mcnemar_two_sided_p(b_only_wins, a_only_wins);
    let (bootstrap_ci_low, bootstrap_ci_high) =
        paired_bootstrap_ci(&deltas, cfg.bootstrap_iterations, 0x51a7_0b17_c0de_f00d);

    let (gate_passed, gate_reason) = if !cfg.gate_enabled {
        (true, "validation gate disabled (greedy mode)".into())
    } else if cfg.gate_no_regression && regressions > 0 {
        (
            false,
            format!(
                "rejected: {regressions} held-out task(s) regressed under gate_no_regression=true"
            ),
        )
    } else if mean_delta >= SKILL_OPT_DEFAULT_MIN_LIFT && bootstrap_ci_low >= -1e-6 {
        (
            true,
            format!(
                "accepted: held-out mean lift {:+.3} (95% CI [{:+.3}, {:+.3}], McNemar p={:.4}, wins={}/losses={})",
                mean_delta, bootstrap_ci_low, bootstrap_ci_high, mcnemar_p_value, b_only_wins, a_only_wins
            ),
        )
    } else if mean_delta > 0.0 && a_only_wins == 0 && regressions == 0 {
        (
            true,
            format!(
                "accepted: non-regressing held-out lift {:+.3} (0 regressions, McNemar p={:.4})",
                mean_delta, mcnemar_p_value
            ),
        )
    } else {
        (
            false,
            format!(
                "rejected: insufficient held-out lift {:+.3} (min {:+.3}, 95% CI [{:+.3}, {:+.3}], McNemar p={:.4})",
                mean_delta, SKILL_OPT_DEFAULT_MIN_LIFT, bootstrap_ci_low, bootstrap_ci_high, mcnemar_p_value
            ),
        )
    };

    EvalKitComparison {
        pairs_evaluated,
        baseline_mean,
        candidate_mean,
        mean_delta,
        b_only_wins,
        a_only_wins,
        mcnemar_p_value,
        bootstrap_ci_low,
        bootstrap_ci_high,
        regressions,
        gate_passed,
        gate_reason,
        outcomes: all_outcomes,
    }
}

/// Deterministic zero-regex check that a YAML scalar/inline value has balanced quotes and
/// brackets (`[...]`, `{...}`, `"..."`, `'...'`).
fn has_balanced_yaml_delimiters(raw: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in raw.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
                continue;
            }
            if q == '"' && ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' => stack.push(']'),
            '{' => stack.push('}'),
            ']' | '}' => {
                if stack.pop() != Some(ch) {
                    return false;
                }
            }
            _ => {}
        }
    }
    quote.is_none() && stack.is_empty()
}

/// Deterministic zero-regex structural frontmatter integrity check for candidate skill Markdown:
/// catches unclosed YAML fences, unbalanced inline brackets/quotes (e.g. `name: [broken`),
/// missing explicit `description:`, or empty bodies before paired A/B scoring runs.
pub fn validate_candidate_frontmatter_integrity(
    candidate: &SkillDoc,
) -> std::result::Result<(), String> {
    let trimmed = candidate.content.trim();
    if trimmed.is_empty() {
        return Err("candidate skill markdown is empty".into());
    }
    if let Some(after_open) = trimmed.strip_prefix("---") {
        let rest = after_open
            .strip_prefix("\r\n")
            .or_else(|| after_open.strip_prefix('\n'))
            .ok_or_else(|| {
                "candidate frontmatter opening `---` must be followed by a newline".to_string()
            })?;
        let mut fm_lines: Vec<&str> = Vec::new();
        let mut closed = false;
        let mut body_non_empty = false;
        for line in rest.lines() {
            if !closed {
                if line.trim() == "---" {
                    closed = true;
                } else {
                    fm_lines.push(line);
                }
            } else if !line.trim().is_empty() {
                body_non_empty = true;
            }
        }
        if !closed {
            return Err("candidate YAML frontmatter is missing closing `---` delimiter".into());
        }
        if !body_non_empty {
            return Err("candidate skill markdown body after frontmatter is empty".into());
        }
        let mut has_explicit_description = false;
        let mut in_block_scalar = false;
        let mut block_indent: usize = 0;
        for line in &fm_lines {
            let trimmed_line = line.trim();
            if trimmed_line.is_empty() || trimmed_line.starts_with('#') {
                continue;
            }
            let indent = line.len().saturating_sub(line.trim_start().len());
            if in_block_scalar {
                if indent > block_indent {
                    continue;
                }
                in_block_scalar = false;
            }
            if trimmed_line.starts_with("- ") {
                let item_val = trimmed_line.trim_start_matches('-').trim();
                if !has_balanced_yaml_delimiters(item_val) {
                    return Err(format!(
                        "malformed YAML list item in candidate frontmatter: `{trimmed_line}`"
                    ));
                }
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once(':') else {
                return Err(format!(
                    "malformed YAML frontmatter line (missing `:`): `{trimmed_line}`"
                ));
            };
            let key = raw_key.trim().to_ascii_lowercase();
            let val = raw_val.trim();
            if key.is_empty() || key.chars().any(char::is_whitespace) {
                return Err(format!(
                    "malformed YAML frontmatter key: `{}`",
                    raw_key.trim()
                ));
            }
            if matches!(val, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
                in_block_scalar = true;
                block_indent = indent;
                if key == "description" {
                    has_explicit_description = true;
                }
                continue;
            }
            if !has_balanced_yaml_delimiters(val) {
                return Err(format!(
                    "malformed YAML syntax for `{key}` in candidate frontmatter: `{val}`"
                ));
            }
            if key == "description" && !val.trim_matches(['"', '\'']).trim().is_empty() {
                has_explicit_description = true;
            }
        }
        if !has_explicit_description {
            return Err(
                "candidate YAML frontmatter must declare a non-empty `description:` field".into(),
            );
        }
    }
    if candidate.name.trim().is_empty() || candidate.description.trim().is_empty() {
        return Err(
            "candidate skill frontmatter must declare non-empty `name` and `description`".into(),
        );
    }
    Ok(())
}

/// Evaluates `baseline` vs `candidate` skill documents across a set of `(split, SkillEvalTaskSpec)`
/// pairs (combining trigger matching, expected/forbidden rule contracts, declarative quality score,
/// and optional safe argv `verify_cmd` execution).
#[allow(clippy::too_many_arguments)]
pub async fn score_skill_candidate_ab(
    baseline: &SkillDoc,
    candidate: &SkillDoc,
    catalog: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
    tasks: &[(SkillEvalSplit, SkillEvalTaskSpec)],
    cfg: &SkillOptConfig,
    policy: &PolicyConfig,
    known_secrets: &[String],
    workspace_dir: &Path,
    run_verifiers: bool,
    cancel: &CancellationToken,
) -> EvalKitComparison {
    let parsed_candidate =
        zenko_memory::parse_skill_doc_from_markdown(&candidate.slug, &candidate.content, candidate);
    if let Err(err) = validate_candidate_frontmatter_integrity(&parsed_candidate) {
        return EvalKitComparison {
            pairs_evaluated: 0,
            baseline_mean: 1.0,
            candidate_mean: 0.0,
            mean_delta: -1.0,
            b_only_wins: 0,
            a_only_wins: 1,
            mcnemar_p_value: 1.0,
            bootstrap_ci_low: -1.0,
            bootstrap_ci_high: -1.0,
            regressions: 1,
            gate_passed: false,
            gate_reason: format!("rejected: {err}"),
            outcomes: Vec::new(),
        };
    }
    let candidate = &parsed_candidate;
    let base_quality = score_skill_quality(baseline, catalog, known_tools, None, cfg.quality_min_score);
    let cand_quality = score_skill_quality(candidate, catalog, known_tools, None, cfg.quality_min_score);

    // Build baseline & candidate catalogs for Turn-0 trigger replay.
    let mut cand_catalog: Vec<SkillDoc> = catalog
        .iter()
        .filter(|s| !s.slug.eq_ignore_ascii_case(&candidate.slug))
        .cloned()
        .collect();
    cand_catalog.push(candidate.clone());

    let mut base_catalog: Vec<SkillDoc> = catalog
        .iter()
        .filter(|s| !s.slug.eq_ignore_ascii_case(&baseline.slug))
        .cloned()
        .collect();
    base_catalog.push(baseline.clone());

    let mut outcomes = Vec::with_capacity(tasks.len().max(1));

    // If no explicit tasks exist yet, synthesize deterministic structural + quality comparison pairs
    // so the validation gate still blocks quality/security regressions cleanly.
    if tasks.is_empty() {
        let base_soft = f64::from(base_quality.total_score) / 100.0;
        let cand_soft = f64::from(cand_quality.total_score) / 100.0;
        let base_hard = base_quality.passed;
        let cand_hard = cand_quality.passed;
        outcomes.push(EvalPairOutcome {
            task_id: "quality_rubric_gate".into(),
            split: SkillEvalSplit::ValidSelect,
            baseline_hard: base_hard,
            candidate_hard: cand_hard,
            baseline_soft: base_soft,
            candidate_soft: cand_soft,
            baseline_score: blend_eval_score(base_hard, base_soft, cfg.gate_metric),
            candidate_score: blend_eval_score(cand_hard, cand_soft, cfg.gate_metric),
        });
        return evaluate_paired_ab_gate(outcomes, cfg);
    }

    for (split, spec) in tasks {
        if cancel.is_cancelled() {
            break;
        }
        let verify_ok = match run_verifiers && !spec.verify_cmd.is_empty() {
            true => {
                if evaluate_verify_command_safety(policy, &spec.verify_cmd).is_ok() {
                    let outcome = run_verify_argv(
                        &spec.verify_cmd,
                        workspace_dir,
                        Duration::from_secs(SKILL_OPT_VERIFY_TIMEOUT_SECS),
                        known_secrets,
                    )
                    .await;
                    outcome.exit_code == 0 && !outcome.timed_out
                } else {
                    false
                }
            }
            false => true,
        };

        let eval_one = |doc: &SkillDoc, cat: &[SkillDoc], qual_score: u8| -> (bool, f64) {
            let prompt_matched = spec.prompt.trim().is_empty()
                || match_relevant_skills(&spec.prompt, cat, zenko_core::SKILL_MATCH_MAX_SUGGESTIONS)
                    .iter()
                    .any(|m| m.slug.eq_ignore_ascii_case(&doc.slug));
            let lower_body = doc.content.to_ascii_lowercase();
            let expected_hits = spec
                .expected_substrings
                .iter()
                .filter(|needle| lower_body.contains(&needle.to_ascii_lowercase()))
                .count();
            let expected_ok = spec.expected_substrings.is_empty()
                || expected_hits == spec.expected_substrings.len();
            let forbidden_hits = spec
                .forbidden_substrings
                .iter()
                .filter(|needle| lower_body.contains(&needle.to_ascii_lowercase()))
                .count();
            let forbidden_ok = forbidden_hits == 0;

            let hard = verify_ok && prompt_matched && expected_ok && forbidden_ok;
            let expected_ratio = match spec.expected_substrings.is_empty() {
                true => 1.0,
                false => (expected_hits as f64) / (spec.expected_substrings.len() as f64),
            };
            let forbidden_penalty = (forbidden_hits as f64 * 0.25).min(0.75);
            let trig_score = match prompt_matched {
                true => 1.0,
                false => 0.0,
            };
            let soft = (0.40 * expected_ratio
                + 0.30 * trig_score
                + 0.30 * (f64::from(qual_score) / 100.0)
                - forbidden_penalty)
                .clamp(0.0, 1.0);
            (hard, soft)
        };

        let (b_hard, b_soft) = eval_one(baseline, &base_catalog, base_quality.total_score);
        let (c_hard, c_soft) = eval_one(candidate, &cand_catalog, cand_quality.total_score);
        outcomes.push(EvalPairOutcome {
            task_id: spec.id.clone(),
            split: *split,
            baseline_hard: b_hard,
            candidate_hard: c_hard,
            baseline_soft: b_soft,
            candidate_soft: c_soft,
            baseline_score: blend_eval_score(b_hard, b_soft, cfg.gate_metric),
            candidate_score: blend_eval_score(c_hard, c_soft, cfg.gate_metric),
        });
    }

    evaluate_paired_ab_gate(outcomes, cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_mcnemar_and_bootstrap_ci_match_known_statistics() {
        // 10 candidate-only wins, 0 baseline-only wins => 2 * (0.5^10) = 2 / 1024 = 0.001953125
        let p = exact_mcnemar_two_sided_p(10, 0);
        assert!((p - 0.001_953_125).abs() < 1e-6, "p={p}");
        assert!((exact_mcnemar_two_sided_p(5, 5) - 1.0).abs() < 1e-6);

        let deltas = vec![0.25, 0.30, 0.15, 0.20, 0.35, 0.10];
        let (lo, hi) = paired_bootstrap_ci(&deltas, 500, 42);
        assert!(lo > 0.05 && hi <= 0.35 && lo < hi, "ci=({lo}, {hi})");
    }

    #[test]
    fn gate_no_regression_rejects_any_regressed_heldout_task() {
        let cfg = SkillOptConfig::default();
        let outcomes = vec![
            EvalPairOutcome {
                task_id: "t1".into(),
                split: SkillEvalSplit::ValidSelect,
                baseline_hard: false,
                candidate_hard: true,
                baseline_soft: 0.4,
                candidate_soft: 0.9,
                baseline_score: 0.14,
                candidate_score: 0.965,
            },
            EvalPairOutcome {
                task_id: "t2".into(),
                split: SkillEvalSplit::ValidUnseen,
                baseline_hard: true,
                candidate_hard: false,
                baseline_soft: 0.9,
                candidate_soft: 0.5,
                baseline_score: 0.965,
                candidate_score: 0.175,
            },
        ];
        let cmp = evaluate_paired_ab_gate(outcomes, &cfg);
        assert_eq!(cmp.regressions, 1);
        assert!(!cmp.gate_passed);
    }

    #[test]
    fn split_assignment_is_deterministic_and_covers_all_three_splits() {
        let mut counts = [0usize; 3];
        for i in 0..200 {
            let id = format!("task_{i}");
            let s1 = assign_eval_split(&id);
            let s2 = assign_eval_split(&id);
            assert_eq!(s1, s2);
            match s1 {
                SkillEvalSplit::Train => counts[0] += 1,
                SkillEvalSplit::ValidSelect => counts[1] += 1,
                SkillEvalSplit::ValidUnseen => counts[2] += 1,
            }
        }
        assert!(counts[0] > 80 && counts[1] > 15 && counts[2] > 15, "counts={counts:?}");
    }

    #[tokio::test]
    async fn phase5_evalkit_rejects_corrupted_candidate_frontmatter_and_reparses_triggers() {
        let base = SkillDoc {
            slug: "sample-skill".into(),
            name: "Sample Skill".into(),
            description: "Good baseline description".into(),
            content: "---\nname: Sample Skill\ndescription: Good baseline description\ntriggers:\n  - build rust\n---\n\nRun cargo check.\n".into(),
            enabled: true,
            status: zenko_core::SkillStatus::Active,
            author: zenko_core::SkillAuthor::User,
            source: zenko_core::SkillSource::Global,
            triggers: vec!["build rust".into()],
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 40,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        };
        let mut broken = base.clone();
        broken.content = "---\nname: Broken\ndescription: Missing closing fence\nRun cargo check.\n".into();
        let cmp = score_skill_candidate_ab(
            &base,
            &broken,
            std::slice::from_ref(&base),
            None,
            &[],
            &SkillOptConfig::default(),
            &PolicyConfig::default(),
            &[],
            Path::new("."),
            false,
            &CancellationToken::new(),
        )
        .await;
        assert!(!cmp.gate_passed, "unclosed YAML frontmatter must fail evalkit gate");
        assert!(cmp.gate_reason.contains("closing `---`"));

        // Also explicitly catch malformed bracket syntax (`name: [broken`) and missing `description:`
        let mut syntax_broken = base.clone();
        syntax_broken.content = "---\nname: [broken\n---\n# Smoke test only\n".into();
        let cmp2 = score_skill_candidate_ab(
            &base,
            &syntax_broken,
            std::slice::from_ref(&base),
            None,
            &[],
            &SkillOptConfig::default(),
            &PolicyConfig::default(),
            &[],
            Path::new("."),
            false,
            &CancellationToken::new(),
        )
        .await;
        assert!(!cmp2.gate_passed, "unbalanced YAML frontmatter must fail evalkit gate");
        assert!(
            cmp2.gate_reason.contains("malformed YAML syntax"),
            "expected explicit YAML syntax rejection, got: {}",
            cmp2.gate_reason
        );
    }
}
