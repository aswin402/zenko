//! Deterministic zero-LLM, zero-regex Skill Quality & Trigger-Collision Linter.
//! Audits procedural skills against the installed catalog and live tool registry before
//! creation/patching or on demand (`skill_manage(action="lint")` / `/api/skills/health`).

use crate::algorithms::tokenize_terms;
use crate::snapshot::SkillDoc;
use std::collections::BTreeSet;
use zenko_core::{
    MEMORY_INJECTION_BLOCKED_TAGS, SKILL_LINT_MAX_DESC_CHARS, SKILL_LINT_MAX_FINDINGS_PER_SKILL,
    SKILL_LINT_MAX_TOKENS_WARN, SKILL_LINT_MIN_DESC_CHARS, SKILL_LINT_TRIGGER_JACCARD_THRESHOLD,
    SKILL_MATCH_IGNORED_TERMS, SKILL_OVERLAP_CATALOG_WARN_THRESHOLD, SkillLintCode,
    SkillLintFinding, SkillLintSeverity, SkillOverlapRecommendation, SkillStatus,
    ZPOWERS_META_SKILL_SLUG, resolve_tool_name_alias,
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
    // when `triggers[]` strings are disjoint).
    for pair in crate::skill_overlap::find_overlapping_skills_for(
        target,
        all_skills,
        SKILL_OVERLAP_CATALOG_WARN_THRESHOLD,
    )
    .into_iter()
    .take(2)
    {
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
    let mut all = Vec::new();
    for sk in skills {
        all.extend(lint_skill(sk, skills, known_tools));
    }
    all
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
