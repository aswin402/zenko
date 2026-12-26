//! Deterministic Hub-and-Spoke Skill Auto-Splitter, Protected Learned-Block Patcher,
//! and Bounded Atomic `SkillEditOp` Applier (zero regex, zero hardcoding).
//!
//! Synthesizes:
//! - Skill_Seekers Hub-and-Spoke splitting (turns >1500-token monoliths into a lean `<420`-token
//!   router `SKILL.md` + `references/<topic>.md` spokes).
//! - SkillOpt-Sleep protected `<!-- zenko:learned:start --> ... <!-- zenko:learned:end -->` blocks
//!   so background consolidation never corrupts human-authored rules.
//! - SkillOpt textual learning-rate (`edit_budget`) bounded atomic edit operators.

use crate::snapshot::{SkillDoc, estimate_tokens};
use std::collections::BTreeSet;
use zenko_core::{
    SKILL_HUB_TARGET_MAX_TOKENS, SKILL_LEARNED_BLOCK_END, SKILL_LEARNED_BLOCK_START,
    SKILL_SPLIT_THRESHOLD_TOKENS, SkillEditOp, SkillSplitPlan, TOOL_SKILL_VIEW,
};

#[derive(Debug, Clone)]
pub struct AppliedSkillOpsOutcome {
    pub content: String,
    pub triggers: Vec<String>,
    pub extra_subfiles: Vec<(String, String)>,
    pub applied_count: usize,
    pub skipped_reasons: Vec<String>,
}

/// Splits a markdown body into `(preamble, Vec<(heading_title, section_body)>)` on `## ` headers,
/// respecting fenced code blocks so `#` comments inside code fences are never treated as headers.
pub fn parse_h2_sections(markdown: &str) -> (String, Vec<(String, String)>) {
    let mut preamble = Vec::new();
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_fence = false;

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && let Some(title) = trimmed.strip_prefix("## ") {
            let clean = title.trim();
            if !clean.is_empty() {
                sections.push((clean.to_string(), Vec::new()));
                continue;
            }
        }
        match sections.last_mut() {
            Some((_, body)) => body.push(line.to_string()),
            None => preamble.push(line.to_string()),
        }
    }

    let pre_str = preamble.join("\n").trim().to_string();
    let secs = sections
        .into_iter()
        .map(|(title, lines)| (title, lines.join("\n").trim().to_string()))
        .collect();
    (pre_str, secs)
}

fn slugify_section_heading(title: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    match trimmed.is_empty() {
        true => "reference".to_string(),
        false => trimmed.chars().take(42).collect(),
    }
}

/// Plans a deterministic Hub-and-Spoke split when `skill` exceeds `split_threshold_tokens`
/// (or when `force` is true and there are >= 2 sections).
pub fn plan_hub_and_spoke_split(
    skill: &SkillDoc,
    split_threshold_tokens: usize,
    force: bool,
) -> SkillSplitPlan {
    let threshold = match split_threshold_tokens {
        0 => SKILL_SPLIT_THRESHOLD_TOKENS,
        n => n,
    };
    let original_tokens = estimate_tokens(&skill.content);
    let (preamble, sections) = parse_h2_sections(&skill.content);

    if (!force && original_tokens <= threshold) || sections.len() < 2 {
        return SkillSplitPlan {
            slug: skill.slug.clone(),
            original_tokens,
            hub_tokens: original_tokens,
            hub_content: skill.content.clone(),
            references: Vec::new(),
            was_split: false,
        };
    }

    let mut references = Vec::new();
    let mut used_paths = BTreeSet::new();
    let mut kept_inline = Vec::new();
    let mut route_rows = Vec::new();

    for (title, body) in &sections {
        let sec_tokens = estimate_tokens(body);
        let low = title.to_ascii_lowercase();
        let keep_in_hub = (low.contains("overview") || low.contains("quick") || low.contains("when to use"))
            && sec_tokens <= 180;
        if keep_in_hub || sec_tokens < 45 {
            kept_inline.push(format!("## {title}\n\n{body}"));
            continue;
        }
        let base_slug = slugify_section_heading(title);
        let mut rel_path = format!("references/{base_slug}.md");
        let mut suffix = 2usize;
        while !used_paths.insert(rel_path.clone()) {
            rel_path = format!("references/{base_slug}-{suffix}.md");
            suffix += 1;
        }
        let summary_line = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("```"))
            .unwrap_or(title)
            .replace('|', "\\|");
        let short_summary: String = summary_line.chars().take(96).collect();
        route_rows.push(format!(
            "| {title} | `{rel_path}` (~{sec_tokens} tok) | {short_summary} |"
        ));
        references.push((rel_path, format!("# {title}\n\n{body}\n")));
    }

    if references.is_empty() {
        return SkillSplitPlan {
            slug: skill.slug.clone(),
            original_tokens,
            hub_tokens: original_tokens,
            hub_content: skill.content.clone(),
            references: Vec::new(),
            was_split: false,
        };
    }

    let mut hub = String::new();
    if !preamble.is_empty() {
        hub.push_str(&preamble);
        hub.push_str("\n\n");
    } else {
        hub.push_str(&format!("# {}\n\n{}\n\n", skill.name, skill.description));
    }
    for sec in kept_inline {
        if estimate_tokens(&hub) + estimate_tokens(&sec) <= SKILL_HUB_TARGET_MAX_TOKENS {
            hub.push_str(&sec);
            hub.push_str("\n\n");
        }
    }
    hub.push_str(&format!(
        "## Reference Routing Map\n\nLoad only the focused subfile needed for the active subtask via `{TOOL_SKILL_VIEW}(\"{}\", file_path=\"...\")`:\n\n| Topic | Reference Subfile | Summary |\n| --- | --- | --- |\n",
        skill.slug
    ));
    for row in route_rows {
        hub.push_str(&row);
        hub.push('\n');
    }

    let hub_tokens = estimate_tokens(&hub);
    SkillSplitPlan {
        slug: skill.slug.clone(),
        original_tokens,
        hub_tokens,
        hub_content: hub,
        references,
        was_split: true,
    }
}

/// Safely creates or updates ONLY the content inside
/// `<!-- zenko:learned:start --> ... <!-- zenko:learned:end -->`, leaving all user-authored
/// prose untouched (SkillOpt-Sleep protected learned-block invariant).
pub fn upsert_protected_learned_block(doc: &str, learned_lines: &[String]) -> String {
    let cleaned: Vec<String> = learned_lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|l| match l.starts_with('-') || l.starts_with('*') {
            true => l.to_string(),
            false => format!("- {l}"),
        })
        .collect();
    if cleaned.is_empty() {
        return doc.to_string();
    }
    let block = format!(
        "{SKILL_LEARNED_BLOCK_START}\n{}\n{SKILL_LEARNED_BLOCK_END}",
        cleaned.join("\n")
    );
    if let Some(start_idx) = doc.find(SKILL_LEARNED_BLOCK_START)
        && let Some(rel_end) = doc[start_idx..].find(SKILL_LEARNED_BLOCK_END)
    {
        let end_idx = start_idx + rel_end + SKILL_LEARNED_BLOCK_END.len();
        let mut out = String::with_capacity(doc.len() + block.len());
        out.push_str(&doc[..start_idx]);
        out.push_str(&block);
        out.push_str(&doc[end_idx..]);
        return out;
    }
    let trimmed = doc.trim_end();
    match trimmed.is_empty() {
        true => format!("{block}\n"),
        false => format!("{trimmed}\n\n## Learned Adaptations\n\n{block}\n"),
    }
}

/// Applies at most `edit_budget` bounded atomic `SkillEditOp` mutations deterministically
/// without regex, returning updated content, triggers, any newly factored reference subfiles,
/// and exact skipped reasons.
pub fn apply_bounded_skill_edit_ops(
    skill: &SkillDoc,
    ops: &[SkillEditOp],
    edit_budget: usize,
) -> AppliedSkillOpsOutcome {
    let cap = edit_budget.max(1);
    let mut content = skill.content.clone();
    let mut triggers = skill.triggers.clone();
    let mut extra_subfiles = Vec::new();
    let mut applied_count = 0usize;
    let mut skipped_reasons = Vec::new();

    for op in ops {
        if applied_count >= cap {
            skipped_reasons.push(format!(
                "edit_budget ({cap}) reached; deferred `{}`",
                op.kind_name()
            ));
            continue;
        }
        match op {
            SkillEditOp::AddRule { section, rule } => {
                let clean_rule = rule.trim();
                if clean_rule.is_empty() || content.contains(clean_rule) {
                    skipped_reasons.push("add_rule skipped (empty or already present)".into());
                    continue;
                }
                let formatted = match clean_rule.starts_with('-') || clean_rule.starts_with('*') {
                    true => clean_rule.to_string(),
                    false => format!("- {clean_rule}"),
                };
                let target_hdr = format!("## {}", section.trim());
                if !section.trim().is_empty()
                    && let Some(pos) = content.find(&target_hdr)
                {
                    let insert_at = content[pos + target_hdr.len()..]
                        .find("\n## ")
                        .map(|rel| pos + target_hdr.len() + rel)
                        .unwrap_or(content.len());
                    let prefix = content[..insert_at].trim_end();
                    let suffix = &content[insert_at..];
                    content = format!("{prefix}\n{formatted}\n{suffix}");
                } else {
                    content = upsert_protected_learned_block(&content, &[formatted]);
                }
                applied_count += 1;
            }
            SkillEditOp::ReplaceRule { anchor, new_rule } => {
                let a = anchor.trim();
                let n = new_rule.trim();
                if a.is_empty() || n.is_empty() || a == n {
                    skipped_reasons.push("replace_rule skipped (empty or no-op)".into());
                    continue;
                }
                if !content.contains(a) {
                    skipped_reasons.push(format!("replace_rule anchor not found: `{a}`"));
                    continue;
                }
                content = content.replacen(a, n, 1);
                applied_count += 1;
            }
            SkillEditOp::DeleteRule { anchor, .. } => {
                let a = anchor.trim();
                if a.is_empty() || !content.contains(a) {
                    skipped_reasons.push(format!("delete_rule anchor not found: `{a}`"));
                    continue;
                }
                content = content.replacen(a, "", 1);
                while content.contains("\n\n\n") {
                    content = content.replace("\n\n\n", "\n\n");
                }
                applied_count += 1;
            }
            SkillEditOp::TuneTriggers { add, remove } => {
                let mut changed = false;
                let rm_low: BTreeSet<String> =
                    remove.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                let before_len = triggers.len();
                triggers.retain(|t| !rm_low.contains(&t.trim().to_ascii_lowercase()));
                if triggers.len() != before_len {
                    changed = true;
                }
                for raw in add {
                    let t = raw.trim();
                    if !t.is_empty()
                        && !triggers.iter().any(|e| e.eq_ignore_ascii_case(t))
                    {
                        triggers.push(t.to_string());
                        changed = true;
                    }
                }
                match changed {
                    true => applied_count += 1,
                    false => skipped_reasons.push("tune_triggers made no changes".into()),
                }
            }
            SkillEditOp::SplitToReference { section, ref_path } => {
                let (pre, secs) = parse_h2_sections(&content);
                let target_low = section.trim().to_ascii_lowercase();
                if let Some(pos) = secs
                    .iter()
                    .position(|(h, _)| h.to_ascii_lowercase() == target_low)
                {
                    let (heading, body) = &secs[pos];
                    let clean_ref = match ref_path.trim().starts_with("references/") {
                        true => ref_path.trim().to_string(),
                        false => format!(
                            "references/{}.md",
                            slugify_section_heading(ref_path.trim())
                        ),
                    };
                    extra_subfiles.push((clean_ref.clone(), format!("# {heading}\n\n{body}\n")));
                    let mut rebuilt = String::new();
                    if !pre.is_empty() {
                        rebuilt.push_str(&pre);
                        rebuilt.push_str("\n\n");
                    }
                    for (idx, (h, b)) in secs.iter().enumerate() {
                        if idx == pos {
                            rebuilt.push_str(&format!(
                                "## {h}\n\nSee `{clean_ref}` via `{TOOL_SKILL_VIEW}(\"{}\", file_path=\"{clean_ref}\")`.\n\n",
                                skill.slug
                            ));
                        } else {
                            rebuilt.push_str(&format!("## {h}\n\n{b}\n\n"));
                        }
                    }
                    content = rebuilt.trim().to_string();
                    applied_count += 1;
                } else {
                    skipped_reasons.push(format!(
                        "split_to_reference section `{section}` not found"
                    ));
                }
            }
            SkillEditOp::MergeSkills { .. } | SkillEditOp::RetireSkill { .. } => {
                skipped_reasons.push(format!(
                    "`{}` is a catalog-level op handled by Sleep coordinator",
                    op.kind_name()
                ));
            }
        }
    }

    AppliedSkillOpsOutcome {
        content,
        triggers,
        extra_subfiles,
        applied_count,
        skipped_reasons,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{SkillAuthor, SkillSource, SkillStatus};

    fn dummy_skill(content: &str) -> SkillDoc {
        SkillDoc {
            slug: "rust-testing".into(),
            name: "Rust Testing".into(),
            description: "Structured Rust testing discipline".into(),
            content: content.into(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::User,
            source: SkillSource::Global,
            triggers: vec!["cargo test".into()],
            allowed_tools: vec!["shell_exec".into()],
            paths: vec![],
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: estimate_tokens(content),
            subfiles: vec![],
            source_dir: None,
            file_path: None,
        }
    }

    #[test]
    fn splits_large_monolith_into_hub_and_spokes_and_preserves_learned_block() {
        let big_a = "Run unit tests with isolated temp directories and check every exit code carefully. ".repeat(35);
        let big_b = "Use deterministic seeds for property tests and verify zero regressions across crates. ".repeat(35);
        let body = format!("# Rust Testing\n\n## Overview\nShort summary.\n\n## Unit Testing\n{big_a}\n\n## Property Testing\n{big_b}\n");
        let sk = dummy_skill(&body);
        let plan = plan_hub_and_spoke_split(&sk, 200, false);
        assert!(plan.was_split);
        assert_eq!(plan.references.len(), 2);
        assert!(plan.hub_tokens < plan.original_tokens);
        assert!(plan.hub_content.contains("references/unit-testing.md"));

        let base = "# Title\nHuman rule stays intact.\n";
        let once = upsert_protected_learned_block(base, &["Prefer --no-fail-fast".into()]);
        let twice = upsert_protected_learned_block(&once, &["Prefer --workspace".into()]);
        assert!(twice.contains("Human rule stays intact."));
        assert!(twice.contains("- Prefer --workspace"));
        assert!(!twice.contains("--no-fail-fast"));
    }

    #[test]
    fn bounded_edit_ops_enforce_learning_rate_budget() {
        let sk = dummy_skill("# Testing\n\n## Rules\n- Old rule A\n");
        let ops = vec![
            SkillEditOp::ReplaceRule {
                anchor: "- Old rule A".into(),
                new_rule: "- Better rule A".into(),
            },
            SkillEditOp::AddRule {
                section: "Rules".into(),
                rule: "Verify clippy clean".into(),
            },
            SkillEditOp::TuneTriggers {
                add: vec!["rust unit test".into()],
                remove: vec![],
            },
        ];
        let out = apply_bounded_skill_edit_ops(&sk, &ops, 2);
        assert_eq!(out.applied_count, 2);
        assert_eq!(out.skipped_reasons.len(), 1);
        assert!(out.content.contains("- Better rule A"));
        assert!(out.content.contains("- Verify clippy clean"));
    }
}
