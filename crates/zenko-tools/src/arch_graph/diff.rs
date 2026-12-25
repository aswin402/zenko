//! Git-Diff Architecture Blast-Radius Analyzer (zero regex, pure Rust BFS over reverse graph).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::process::Command;
use zenko_core::{
    ARCH_DIFF_MAX_BLAST_HOPS, ArchCrossArtifactImpact, ArchCycleGroup, ArchDiagnosisReport,
    ArchDiffImpactReport, BrainScope,
};

/// Resolves current short git HEAD commit SHA if `root` is inside a git repository.
pub fn resolve_git_short_head(root: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_string();
    match sha.is_empty() {
        true => None,
        false => Some(sha),
    }
}

/// Computes transitive upstream architectural blast radius of changed files against `base_ref`.
pub fn compute_git_diff_impact(
    root: &Path,
    base_ref: &str,
    report: &ArchDiagnosisReport,
) -> ArchDiffImpactReport {
    let clean_ref = match base_ref.trim().is_empty() {
        true => "HEAD",
        false => base_ref.trim(),
    };
    let changed_files = collect_changed_files(root, clean_ref);
    let node_by_id: BTreeMap<&str, &str> = report
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.subsystem.as_str()))
        .collect();

    let changed_nodes: Vec<String> = changed_files
        .iter()
        .filter(|f| node_by_id.contains_key(f.as_str()))
        .cloned()
        .collect();
    let changed_set: BTreeSet<&str> = changed_nodes.iter().map(String::as_str).collect();

    // Reverse adjacency: `dependency -> set of dependents importing it`
    let mut reverse_adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for edge in &report.edges {
        reverse_adj
            .entry(edge.to.as_str())
            .or_default()
            .insert(edge.from.as_str());
    }

    let mut direct_set: BTreeSet<String> = BTreeSet::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();

    for n in &changed_nodes {
        visited.insert(n.clone());
        queue.push_back((n.clone(), 0));
    }

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= ARCH_DIFF_MAX_BLAST_HOPS {
            continue;
        }
        if let Some(dependents) = reverse_adj.get(cur.as_str()) {
            for &dep in dependents {
                if depth == 0 && !changed_set.contains(dep) {
                    direct_set.insert(dep.to_string());
                }
                if visited.insert(dep.to_string()) {
                    queue.push_back((dep.to_string(), depth + 1));
                }
            }
        }
    }

    let transitive_blast_radius: Vec<String> = visited
        .iter()
        .filter(|id| !changed_set.contains(id.as_str()))
        .cloned()
        .collect();

    let mut affected_subsystems_set: BTreeSet<String> = BTreeSet::new();
    for id in &visited {
        if let Some(&sub) = node_by_id.get(id.as_str()) {
            affected_subsystems_set.insert(sub.to_string());
        }
    }
    let affected_subsystems: Vec<String> = affected_subsystems_set.into_iter().collect();

    let total_nodes = report.nodes.len().max(1);
    let blast_radius_pct = ((visited.len() as f64) / (total_nodes as f64) * 100.0).min(100.0);

    let touching_cycles: Vec<ArchCycleGroup> = report
        .cycles
        .iter()
        .filter(|c| c.nodes.iter().any(|n| visited.contains(n)))
        .cloned()
        .collect();

    let risk_level = match (
        !touching_cycles.is_empty() || blast_radius_pct >= 30.0 || affected_subsystems.len() >= 4,
        blast_radius_pct >= 12.0 || affected_subsystems.len() >= 2,
    ) {
        (true, _) => "high",
        (false, true) => "medium",
        (false, false) => "low",
    }
    .to_string();

    let cross_artifact_impact = compute_cross_artifact_impact(root, &visited);

    ArchDiffImpactReport {
        base_ref: clean_ref.to_string(),
        git_commit: report.git_commit.clone(),
        changed_files,
        changed_nodes,
        affected_subsystems,
        direct_dependents: direct_set.into_iter().collect(),
        transitive_blast_radius,
        blast_radius_pct,
        touching_cycles,
        risk_level,
        cross_artifact_impact,
    }
}

/// Propagates code blast-radius file paths into Zenko's Project Brain pages, OKF concepts,
/// and repo-local Skills so code changes automatically surface impacted documentation & skills.
pub fn compute_cross_artifact_impact(
    root: &Path,
    impacted_files: &BTreeSet<String>,
) -> ArchCrossArtifactImpact {
    if impacted_files.is_empty() {
        return ArchCrossArtifactImpact::default();
    }
    let needles: Vec<String> = impacted_files
        .iter()
        .flat_map(|p| {
            let norm = p.replace('\\', "/").to_ascii_lowercase();
            let base = Path::new(&norm)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string);
            std::iter::once(norm).chain(base.filter(|b| b.len() >= 6))
        })
        .collect();

    let matches_any = |haystack: &str| -> bool {
        let low = haystack.to_ascii_lowercase();
        needles.iter().any(|n| low.contains(n))
    };

    let mut brain_pages = Vec::new();
    if zenko_memory::brain::has_project_brain(root) {
        for page in zenko_memory::brain::list_brain_pages_scoped(
            root,
            root,
            BrainScope::Workspace,
            None,
            None,
        ) {
            let hay = format!("{} {} {}", page.id, page.title, page.truth_preview);
            if matches_any(&hay)
                || zenko_memory::brain::read_brain_page_scoped(
                    root,
                    root,
                    BrainScope::Workspace,
                    &page.id,
                )
                .ok()
                .is_some_and(|full| {
                    matches_any(&full.compiled_truth) || full.sources.iter().any(|s| matches_any(s))
                })
            {
                brain_pages.push(page.id);
            }
        }
    }
    // Also scan top-level root brain slot markdown files (`brain/*.md`, `.zenko/brain/*.md`).
    for brain_dir in [root.join("brain"), root.join(".zenko").join("brain")] {
        if let Ok(entries) = std::fs::read_dir(&brain_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("md")
                    && let Ok(body) = std::fs::read_to_string(&p)
                    && matches_any(&body)
                {
                    let name = ent.file_name().to_string_lossy().to_string();
                    if !brain_pages.contains(&name) {
                        brain_pages.push(name);
                    }
                }
            }
        }
    }

    let mut okf_concepts = Vec::new();
    for c in zenko_memory::okf::scan_okf_catalog(root) {
        if c.sources.iter().any(|s| matches_any(s)) || matches_any(&c.body) {
            okf_concepts.push(c.id);
        }
    }

    let mut skills = Vec::new();
    let repo_skills_dir = root.join(".zenko").join("skills");
    if let Ok(entries) = std::fs::read_dir(&repo_skills_dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            let (skill_md, label) = match p.is_dir() {
                true => (
                    p.join("SKILL.md"),
                    format!("{}/SKILL.md", ent.file_name().to_string_lossy()),
                ),
                false => (p.clone(), ent.file_name().to_string_lossy().to_string()),
            };
            if let Ok(body) = std::fs::read_to_string(&skill_md)
                && matches_any(&body)
            {
                skills.push(label);
            }
        }
    }

    brain_pages.sort();
    okf_concepts.sort();
    skills.sort();
    ArchCrossArtifactImpact {
        brain_pages,
        okf_concepts,
        skills,
    }
}

fn collect_changed_files(root: &Path, base_ref: &str) -> Vec<String> {
    let mut files: BTreeSet<String> = BTreeSet::new();

    if base_ref.eq_ignore_ascii_case("working_tree") || base_ref.eq_ignore_ascii_case("head") {
        // Working tree + staged + untracked files
        if let Ok(out) = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["diff", "--name-only", "HEAD"])
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let clean = line.trim().replace('\\', "/");
                if !clean.is_empty() {
                    files.insert(clean);
                }
            }
        }
        if let Ok(out) = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["ls-files", "--others", "--exclude-standard"])
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let clean = line.trim().replace('\\', "/");
                if !clean.is_empty() {
                    files.insert(clean);
                }
            }
        }
        return files.into_iter().collect();
    }

    if let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["diff", "--name-only", base_ref])
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let clean = line.trim().replace('\\', "/");
            if !clean.is_empty() {
                files.insert(clean);
            }
        }
    }
    files.into_iter().collect()
}
