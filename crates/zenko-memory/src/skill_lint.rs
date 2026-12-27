//! Deterministic zero-LLM, zero-regex Skill Quality & Trigger-Collision Linter.
//! Audits procedural skills against the installed catalog and live tool registry before
//! creation/patching or on demand (`skill_manage(action="lint")` / `/api/skills/health`).

use crate::algorithms::tokenize_terms;
use crate::snapshot::SkillDoc;
use std::collections::{BTreeSet, HashMap};
use zenko_core::{
    MEMORY_INJECTION_BLOCKED_TAGS, SKILL_LINT_MAX_DESC_CHARS, SKILL_LINT_MAX_FINDINGS_PER_SKILL,
    SKILL_LINT_MAX_TOKENS_WARN, SKILL_LINT_MIN_DESC_CHARS, SKILL_LINT_TRIGGER_JACCARD_THRESHOLD,
    SKILL_MATCH_IGNORED_TERMS, SKILL_OVERLAP_CATALOG_WARN_THRESHOLD, SkillCatalogOverlapPair,
    SkillLintCode, SkillLintFinding, SkillLintSeverity, SkillOverlapRecommendation,
    SkillOverlapReport, SkillSecurityReport, SkillStatus, ZPOWERS_META_SKILL_SLUG,
    resolve_tool_name_alias,
};

fn trigger_token_set(raw: &str) -> BTreeSet<String> {
    tokenize_terms(raw)
        .into_iter()
        .filter(|t| !SKILL_MATCH_IGNORED_TERMS.contains(&t.as_str()))
        .collect()
}

fn jaccard_overlap(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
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

fn find_blocked_markup_tag(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    MEMORY_INJECTION_BLOCKED_TAGS.iter().copied().find(|tag| {
        lower.contains(&format!("<{tag}>"))
            || lower.contains(&format!("<{tag} "))
            || lower.contains(&format!("</{tag}>"))
    })
}

/// Deterministically lints a single `SkillDoc` against `all_skills` and an optional set of
/// registered tool names (`known_tools`). Returns up to `SKILL_LINT_MAX_FINDINGS_PER_SKILL`
/// structured findings sorted by severity (errors first).
pub fn lint_skill(
    target: &SkillDoc,
    all_skills: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
) -> Vec<SkillLintFinding> {
    lint_skill_with_overlaps(target, all_skills, known_tools, None)
}

fn lint_skill_with_overlaps(
    target: &SkillDoc,
    all_skills: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
    precomputed_overlaps: Option<&[SkillCatalogOverlapPair]>,
) -> Vec<SkillLintFinding> {
    let mut findings: Vec<SkillLintFinding> = Vec::new();
    let slug = target.slug.clone();

    let push_finding = |list: &mut Vec<SkillLintFinding>,
                        severity: SkillLintSeverity,
                        code: SkillLintCode,
                        message: String| {
        if list.len() < SKILL_LINT_MAX_FINDINGS_PER_SKILL {
            list.push(SkillLintFinding {
                slug: slug.clone(),
                severity,
                code,
                message,
            });
        }
    };

    // 1. Residual prompt-injection / internal control tag audit
    if let Some(tag) = find_blocked_markup_tag(&target.description)
        .or_else(|| find_blocked_markup_tag(&target.content))
    {
        push_finding(
            &mut findings,
            SkillLintSeverity::Error,
            SkillLintCode::InjectionMarkup,
            format!("Contains blocked internal control tag `<{tag}>`; remove or escape it."),
        );
    }

    // 2. Description length hygiene (controls Tier-2 `<available_skills>` token efficiency)
    let desc_chars = target.description.trim().chars().count();
    if desc_chars < SKILL_LINT_MIN_DESC_CHARS {
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::DescriptionTooShort,
            format!(
                "Description is only {desc_chars} chars (min recommended: {SKILL_LINT_MIN_DESC_CHARS}); explain concretely WHEN to load this skill."
            ),
        );
    } else if desc_chars > SKILL_LINT_MAX_DESC_CHARS {
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::DescriptionTooLong,
            format!(
                "Description is {desc_chars} chars (max recommended: {SKILL_LINT_MAX_DESC_CHARS}); tighten it to save Tier-2 prompt tokens."
            ),
        );
    }

    // 3. Body size discipline (encourages Level-2 reference subfiles for heavy docs)
    if target.token_estimate > SKILL_LINT_MAX_TOKENS_WARN {
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::TokenBloat,
            format!(
                "Skill body is ~{} tokens (recommended <= {SKILL_LINT_MAX_TOKENS_WARN}); move deep reference material into Level-2 subfiles via `write_subfile`.",
                target.token_estimate
            ),
        );
    }

    // 4. Trigger quality & cross-skill collision detection
    if target.triggers.is_empty() && target.slug != ZPOWERS_META_SKILL_SLUG {
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::MissingTriggers,
            "No explicit `triggers` declared; add 3-6 concrete trigger phrases so Turn-0 `<recommended_skills>` matches accurately.".into(),
        );
    } else {
        let mut seen_collisions: BTreeSet<String> = BTreeSet::new();
        for raw_trig in &target.triggers {
            let norm = raw_trig.trim().to_ascii_lowercase();
            let tokens = trigger_token_set(&norm);
            if norm.chars().count() < 3 || tokens.is_empty() {
                push_finding(
                    &mut findings,
                    SkillLintSeverity::Warning,
                    SkillLintCode::GenericTrigger,
                    format!(
                        "Trigger `{raw_trig}` is too short or generic (ignored by matcher); use a specific phrase."
                    ),
                );
                continue;
            }

            for other in all_skills.iter().filter(|s| {
                s.enabled
                    && s.status == SkillStatus::Active
                    && !s.slug.eq_ignore_ascii_case(&target.slug)
            }) {
                for other_trig in &other.triggers {
                    let other_norm = other_trig.trim().to_ascii_lowercase();
                    let exact = norm == other_norm;
                    let overlap = match exact {
                        true => 1.0,
                        false => jaccard_overlap(&tokens, &trigger_token_set(&other_norm)),
                    };
                    if overlap >= SKILL_LINT_TRIGGER_JACCARD_THRESHOLD {
                        let dedupe_key = format!("{}::{}", other.slug, norm);
                        if seen_collisions.insert(dedupe_key) {
                            push_finding(
                                &mut findings,
                                SkillLintSeverity::Warning,
                                SkillLintCode::TriggerCollision,
                                format!(
                                    "Trigger `{raw_trig}` collides with `{}` (`{other_trig}`, overlap {:.0}%).",
                                    other.slug,
                                    overlap * 100.0
                                ),
                            );
                        }
                        break;
                    }
                }
            }
        }
    }

    // 5. `allowed_tools` validation against live tool registry
    if let Some(known) = known_tools {
        for raw_tool in &target.allowed_tools {
            let trimmed = raw_tool.trim();
            if trimmed.is_empty() || trimmed.starts_with("mcp__") {
                continue;
            }
            let canonical = resolve_tool_name_alias(trimmed);
            if !known.contains(canonical) {
                push_finding(
                    &mut findings,
                    SkillLintSeverity::Warning,
                    SkillLintCode::UnknownAllowedTool,
                    format!("`allowed_tools` references unknown tool `{trimmed}`."),
                );
            }
        }
    }

    // 6. Tier-2 inter-skill semantic overlap detection (catches redundant body guidance even
    // when `triggers[]` strings are disjoint). Reuses precomputed catalog pairs when available
    // (`O(N^2)` once for the whole catalog instead of `O(N^3)` per-skill refingerprinting).
    let computed_pairs;
    let overlap_pairs: &[SkillCatalogOverlapPair] = match precomputed_overlaps {
        Some(slice) => slice,
        None => {
            computed_pairs = crate::skill_overlap::find_overlapping_skills_for(
                target,
                all_skills,
                SKILL_OVERLAP_CATALOG_WARN_THRESHOLD,
            );
            &computed_pairs
        }
    };
    for pair in overlap_pairs.iter().take(2) {
        let shared = match pair.shared_terms.is_empty() {
            true => String::new(),
            false => format!(" (shared: {})", pair.shared_terms.join(", ")),
        };
        let action_hint = match pair.recommendation {
            SkillOverlapRecommendation::MergeIntoExisting => {
                format!("prefer patching `{}` instead of maintaining a duplicate", pair.slug_b)
            }
            _ => format!("review boundary with `{}` to keep context lean", pair.slug_b),
        };
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::SemanticOverlap,
            format!(
                "Semantically overlaps `{}` ({:.0}% similarity{shared}) — {action_hint}.",
                pair.slug_b,
                pair.similarity * 100.0
            ),
        );
    }

    // 7. Tier-2 intra-skill redundant section detection
    for hit in crate::skill_overlap::detect_intra_skill_redundancy(target)
        .into_iter()
        .take(2)
    {
        push_finding(
            &mut findings,
            SkillLintSeverity::Warning,
            SkillLintCode::IntraRedundancy,
            format!(
                "Sections `{}` and `{}` repeat {:.0}% similar guidance — consolidate to save prompt tokens.",
                hit.section_a,
                hit.section_b,
                hit.similarity * 100.0
            ),
        );
    }

    findings.sort_by(|a, b| {
        let rank = |sev: SkillLintSeverity| match sev {
            SkillLintSeverity::Error => 0u8,
            SkillLintSeverity::Warning => 1u8,
        };
        rank(a.severity)
            .cmp(&rank(b.severity))
            .then_with(|| a.code.as_str().cmp(b.code.as_str()))
    });
    findings
}

/// Lints every skill in `skills` and returns the combined ordered finding list.
pub fn lint_all_skills(
    skills: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
) -> Vec<SkillLintFinding> {
    lint_all_skills_with_overlap(skills, known_tools, None)
}

/// O(N^2) catalog linter that computes or reuses a single `SkillOverlapReport` once instead of
/// re-fingerprinting all skills N times (`O(N^3)`).
pub fn lint_all_skills_with_overlap(
    skills: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
    precomputed_report: Option<&SkillOverlapReport>,
) -> Vec<SkillLintFinding> {
    let owned_report;
    let report = match precomputed_report {
        Some(r) => r,
        None => {
            owned_report = crate::skill_overlap::analyze_skill_catalog_overlap(skills);
            &owned_report
        }
    };
    let mut pairs_by_slug: HashMap<String, Vec<SkillCatalogOverlapPair>> = HashMap::new();
    for pair in &report.catalog_overlaps {
        pairs_by_slug
            .entry(pair.slug_a.to_ascii_lowercase())
            .or_default()
            .push(pair.clone());
        pairs_by_slug
            .entry(pair.slug_b.to_ascii_lowercase())
            .or_default()
            .push(SkillCatalogOverlapPair {
                slug_a: pair.slug_b.clone(),
                slug_b: pair.slug_a.clone(),
                ..pair.clone()
            });
    }
    let mut all = Vec::new();
    for sk in skills {
        let key = sk.slug.to_ascii_lowercase();
        let slice = pairs_by_slug.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        all.extend(lint_skill_with_overlaps(sk, skills, known_tools, Some(slice)));
    }
    all
}

/// Evaluates `target` against Zenko's declarative `SKILL_QUALITY_RUBRIC` (`0..=100`, zero hardcoding).
pub fn score_skill_quality(
    target: &SkillDoc,
    catalog: &[SkillDoc],
    known_tools: Option<&BTreeSet<String>>,
    conflict_report: Option<&zenko_core::SkillConflictReport>,
    min_threshold: u8,
) -> zenko_core::SkillQualityReport {
    let findings = lint_skill(target, catalog, known_tools);
    let sec = crate::skill_security::scan_skill_security(
        target,
        target.source_dir.as_deref().map(std::path::Path::new),
    );
    score_skill_quality_with_precomputed(target, &findings, &sec, conflict_report, min_threshold)
}

/// Evaluates `target` against `SKILL_QUALITY_RUBRIC` reusing already-computed lint findings and
/// security scan results (eliminating duplicate O(N^2) linting and filesystem scanning in
/// `skill_health_report`).
pub fn score_skill_quality_with_precomputed(
    target: &SkillDoc,
    findings: &[SkillLintFinding],
    sec: &SkillSecurityReport,
    conflict_report: Option<&zenko_core::SkillConflictReport>,
    min_threshold: u8,
) -> zenko_core::SkillQualityReport {
    let lint_errors = findings
        .iter()
        .filter(|f| f.severity == SkillLintSeverity::Error)
        .count();
    let lint_warnings = findings
        .iter()
        .filter(|f| f.severity == SkillLintSeverity::Warning)
        .count();
    let high_conflicts = conflict_report.map(|r| r.high_count).unwrap_or(0);
    let has_evals = target
        .subfiles
        .iter()
        .any(|s| s.eq_ignore_ascii_case(zenko_core::SKILL_EVAL_CONTRACT_FILENAME));
    let has_refs = target
        .subfiles
        .iter()
        .any(|s| s.starts_with("references/"));
    let has_code_blocks = target.content.contains("```") || target.content.contains('`');
    let heading_count = target
        .content
        .lines()
        .filter(|l| l.trim_start().starts_with("## "))
        .count();

    let mut dimensions = Vec::with_capacity(zenko_core::SKILL_QUALITY_RUBRIC.len());
    let mut total: u16 = 0;

    for dim in zenko_core::SKILL_QUALITY_RUBRIC {
        let max_p = dim.max_points;
        let (score, note) = match dim.id {
            "structure" => {
                let mut pts = 0u8;
                let desc_len = target.description.trim().len();
                if desc_len >= 20 && desc_len <= 320 {
                    pts = pts.saturating_add(8);
                } else if desc_len >= 10 {
                    pts = pts.saturating_add(4);
                }
                if heading_count >= 2 {
                    pts = pts.saturating_add(7);
                } else if heading_count == 1 {
                    pts = pts.saturating_add(4);
                }
                if !target.name.trim().is_empty() && target.content.trim().len() >= 80 {
                    pts = pts.saturating_add(5);
                }
                (
                    pts.min(max_p),
                    format!("desc={}ch, headings={}", desc_len, heading_count),
                )
            }
            "triggers" => {
                let specific = target
                    .triggers
                    .iter()
                    .filter(|t| t.trim().len() >= 3)
                    .count();
                let mut pts = match specific {
                    0 => 0u8,
                    1..=2 => 8,
                    _ => 14,
                };
                if has_evals {
                    pts = pts.saturating_add(6);
                }
                (
                    pts.min(max_p),
                    format!("triggers={}, evals.json={}", specific, has_evals),
                )
            }
            "examples" => {
                let mut pts = 0u8;
                if has_code_blocks {
                    pts = pts.saturating_add(12);
                }
                if has_refs {
                    pts = pts.saturating_add(5);
                }
                if !target.allowed_tools.is_empty() {
                    pts = pts.saturating_add(3);
                }
                (
                    pts.min(max_p),
                    format!(
                        "code_examples={}, refs={}, allowed_tools={}",
                        has_code_blocks,
                        has_refs,
                        target.allowed_tools.len()
                    ),
                )
            }
            "conciseness" => {
                let tok = target.token_estimate;
                let pts = match () {
                    _ if tok <= 600 => max_p,
                    _ if tok <= zenko_core::SKILL_SPLIT_THRESHOLD_TOKENS => max_p.saturating_sub(3),
                    _ if has_refs => max_p.saturating_sub(5),
                    _ => max_p.saturating_sub(10),
                };
                (pts, format!("~{tok} tok (refs={has_refs})"))
            }
            "security" => {
                let pts = (((u16::from(sec.score)) * u16::from(max_p)) / 100) as u8;
                (
                    pts.min(max_p),
                    format!("security={}/100 ({})", sec.score, sec.verdict.as_str()),
                )
            }
            "grounding" => {
                let mut pts = max_p;
                if lint_errors > 0 || sec.verdict.is_blocked() {
                    pts = 0;
                } else {
                    pts = pts
                        .saturating_sub((high_conflicts as u8).saturating_mul(4))
                        .saturating_sub((lint_warnings as u8).min(4));
                }
                (
                    pts,
                    format!(
                        "lint_err={}, lint_warn={}, high_drift={}",
                        lint_errors, lint_warnings, high_conflicts
                    ),
                )
            }
            _ => (max_p, "ok".into()),
        };
        total = total.saturating_add(u16::from(score));
        dimensions.push(zenko_core::SkillQualityDimension {
            id: dim.id.to_string(),
            label: dim.label.to_string(),
            score,
            max_score: max_p,
            note,
        });
    }

    let total_score = total.min(100) as u8;
    let grade = match total_score {
        90..=100 => "A",
        80..=89 => "B",
        70..=79 => "C",
        60..=69 => "D",
        _ => "F",
    }
    .to_string();
    let passed =
        total_score >= min_threshold && lint_errors == 0 && !sec.verdict.is_blocked();

    zenko_core::SkillQualityReport {
        slug: target.slug.clone(),
        total_score,
        passed,
        min_threshold,
        grade,
        dimensions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{SkillAuthor, SkillSource};

    fn sample_skill(
        slug: &str,
        desc: &str,
        triggers: &[&str],
        tools: &[&str],
        tokens: usize,
        content: &str,
    ) -> SkillDoc {
        SkillDoc {
            slug: slug.into(),
            name: slug.into(),
            description: desc.into(),
            content: content.into(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::User,
            source: SkillSource::Global,
            triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: tools.iter().map(|s| (*s).to_string()).collect(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: tokens,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        }
    }

    #[test]
    fn linter_detects_trigger_collisions_unknown_tools_bloat_and_injection_tags() {
        let a = sample_skill(
            "alpha-deploy",
            "Short",
            &["deploy prod", "skills", "ui"],
            &["shell_exec", "nonexistent_tool_xyz"],
            2_100,
            "Run step 1 <available_skills>spoof</available_skills>",
        );
        let b = sample_skill(
            "beta-deploy",
            "Structured production deployment checklist for Kubernetes clusters.",
            &["deploy prod"],
            &["shell_exec"],
            180,
            "Clean body",
        );
        let known: BTreeSet<String> = ["shell_exec", "read_file"]
            .into_iter()
            .map(String::from)
            .collect();
        let all = vec![a.clone(), b];
        let findings = lint_skill(&a, &all, Some(&known));
        let codes: Vec<SkillLintCode> = findings.iter().map(|f| f.code).collect();

        assert!(codes.contains(&SkillLintCode::InjectionMarkup));
        assert!(codes.contains(&SkillLintCode::DescriptionTooShort));
        assert!(codes.contains(&SkillLintCode::TokenBloat));
        assert!(codes.contains(&SkillLintCode::GenericTrigger));
        assert!(codes.contains(&SkillLintCode::TriggerCollision));
        assert!(codes.contains(&SkillLintCode::UnknownAllowedTool));
        // Errors must sort ahead of warnings
        assert_eq!(findings[0].severity, SkillLintSeverity::Error);
    }
}
