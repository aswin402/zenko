//! Native Rust Multi-Language Architecture Graph & Diagnosis Engine (`arch_graph`).
//! Pure Rust, zero regex, zero external binaries: token-stream multi-language import scanner,
//! Tarjan SCC cycle detector, Robert C. Martin coupling metrics, git-diff blast radius, and
//! grounded `brain/{architecture,stack}.md` synthesis.

pub mod diff;
pub mod metrics;
pub mod scanner;

use std::path::Path;
use zenko_core::{ArchDiagnosisReport, ArchDiffImpactReport, Result};

/// Scans the workspace and returns full architecture topology, cycles, coupling hotspots & score.
pub fn analyze_workspace_architecture(
    root: &Path,
    scope_subpath: Option<&str>,
    max_files: usize,
) -> Result<ArchDiagnosisReport> {
    let git_commit = diff::resolve_git_short_head(root);
    let scanned = scanner::scan_workspace_graph(root, scope_subpath, max_files)?;
    Ok(metrics::diagnose_workspace_graph(root, git_commit, scanned))
}

/// Computes the git-diff transitive blast radius against `base_ref` (default `"HEAD"`).
pub fn compute_diff_impact(
    root: &Path,
    base_ref: &str,
    scope_subpath: Option<&str>,
    max_files: usize,
) -> Result<ArchDiffImpactReport> {
    let report = analyze_workspace_architecture(root, scope_subpath, max_files)?;
    Ok(diff::compute_git_diff_impact(root, base_ref, &report))
}

/// Renders a dense, evidence-backed CLI/LLM architecture diagnosis digest.
pub fn render_diagnosis_summary(report: &ArchDiagnosisReport, include_edges: bool) -> String {
    let commit_note = report
        .git_commit
        .as_deref()
        .map(|s| format!(" @ `{s}`"))
        .unwrap_or_default();
    let langs: Vec<String> = report
        .languages
        .iter()
        .map(|(k, v)| format!("{k}:{v}"))
        .collect();
    let mut out = format!(
        "# Architecture Diagnosis{commit_note} — Health {}/100\nFiles: {} | Languages: {} | Subsystems: {} | Edges: {} | Cycles: {} (subsystem: {})\n",
        report.health_score,
        report.files_scanned,
        if langs.is_empty() {
            "none".into()
        } else {
            langs.join(", ")
        },
        report.subsystems.len(),
        report.edges.len(),
        report.cycles.len(),
        report.subsystem_cycles.len(),
    );

    if !report.subsystems.is_empty() {
        out.push_str("\n## Subsystems\n");
        for sub in report.subsystems.iter().take(20) {
            out.push_str(&format!(
                "- **{}** [{}]: {} files, {} LOC | in={} out={} internal={} | I={:.2}\n",
                sub.name,
                sub.primary_language,
                sub.file_count,
                sub.total_loc,
                sub.inbound_edges,
                sub.outbound_edges,
                sub.internal_edges,
                sub.instability
            ));
        }
    }

    if !report.issues.is_empty() {
        out.push_str("\n## Diagnosis Issues\n");
        for issue in report.issues.iter().take(16) {
            out.push_str(&format!(
                "- [{}|{}] **{}**: {}\n",
                issue.severity.as_str(),
                issue.kind.as_str(),
                issue.subject,
                issue.detail
            ));
        }
    } else {
        out.push_str("\n## Diagnosis Issues\n- No circular dependencies, god modules, or boundary drift detected.\n");
    }

    let hotspots: Vec<_> = report
        .metrics
        .iter()
        .filter(|m| m.is_hub || m.is_god_module)
        .take(10)
        .collect();
    if !hotspots.is_empty() {
        out.push_str("\n## Coupling Hotspots (Hubs & God Modules)\n");
        for h in hotspots {
            out.push_str(&format!(
                "- `{}` [{}]: fan_in={} fan_out={} I={:.2}{}{}\n",
                h.node_id,
                h.subsystem,
                h.fan_in,
                h.fan_out,
                h.instability,
                if h.is_hub { " [hub]" } else { "" },
                if h.is_god_module { " [god-module]" } else { "" },
            ));
        }
    }

    if !report.cycle_breakers.is_empty() {
        out.push_str("\n## Recommended Cycle-Breaker Edges\n");
        for cb in report.cycle_breakers.iter().take(8) {
            out.push_str(&format!(
                "- Cut `{}` -> `{}` ({})\n",
                cb.from, cb.to, cb.reason
            ));
        }
    }

    if !report.dominators.is_empty() {
        out.push_str("\n## Dominator Choke-Points\n");
        for dom in report.dominators.iter().take(8) {
            out.push_str(&format!(
                "- `{}` [{}]: dominates {} downstream module(s)\n",
                dom.node_id, dom.subsystem, dom.dominated_count
            ));
        }
    }

    if !report.spof_bridges.is_empty() || !report.spof_nodes.is_empty() {
        out.push_str("\n## Single Points of Failure (SPOF)\n");
        if !report.spof_nodes.is_empty() {
            out.push_str(&format!(
                "- Cut-vertices ({}): {}\n",
                report.spof_nodes.len(),
                report
                    .spof_nodes
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        for br in report.spof_bridges.iter().take(6) {
            out.push_str(&format!(
                "- Bridge edge `{}` <-> `{}`{}\n",
                br.from,
                br.to,
                match br.cross_subsystem {
                    true => " [cross-subsystem]",
                    false => "",
                }
            ));
        }
    }

    if include_edges && !report.edges.is_empty() {
        out.push_str("\n## Sample Cross-Subsystem Edges\n");
        for e in report
            .edges
            .iter()
            .filter(|e| e.cross_subsystem)
            .take(25)
        {
            out.push_str(&format!(
                "- `{}` -> `{}` (`{}` @ {}:{})\n",
                e.from, e.to, e.import_spec, e.evidence_file, e.evidence_line
            ));
        }
    }
    out
}

/// Synthesizes grounded Markdown for Project Brain `brain/architecture.md`.
pub fn render_architecture_brain_markdown(report: &ArchDiagnosisReport) -> String {
    let commit = report.git_commit.as_deref().unwrap_or("working-tree");
    let mut out = format!(
        "# Architecture Topology\n\nAuto-grounded from codebase scan (`{commit}`, {} files, health {}/100).\n\n## Subsystems\n",
        report.files_scanned, report.health_score
    );
    for sub in &report.subsystems {
        out.push_str(&format!(
            "- **{}** (`{}`): {} files, {} LOC — inbound: {}, outbound: {}, instability: {:.2}\n",
            sub.name,
            sub.primary_language,
            sub.file_count,
            sub.total_loc,
            sub.inbound_edges,
            sub.outbound_edges,
            sub.instability
        ));
    }
    out.push_str("\n## Architectural Health & Hotspots\n");
    if report.issues.is_empty() {
        out.push_str("- Zero circular dependencies or god-module warnings detected.\n");
    } else {
        for issue in report.issues.iter().take(12) {
            out.push_str(&format!(
                "- [{}] **{}**: {}\n",
                issue.severity.as_str(),
                issue.subject,
                issue.detail
            ));
        }
    }
    out
}

/// Synthesizes grounded Markdown for Project Brain `brain/stack.md`.
pub fn render_stack_brain_markdown(report: &ArchDiagnosisReport) -> String {
    let mut out = String::from("# Technology Stack & Module Breakdown\n\n## Languages\n");
    for (lang, count) in &report.languages {
        out.push_str(&format!("- **{}**: {} source file(s)\n", lang, count));
    }
    out.push_str("\n## Primary Entrypoints & Hubs\n");
    for m in report.metrics.iter().take(10) {
        out.push_str(&format!(
            "- `{}` ({}): fan_in={}, fan_out={}, instability={:.2}\n",
            m.node_id, m.subsystem, m.fan_in, m.fan_out, m.instability
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::new_id;

    #[test]
    fn analyzes_multilang_graph_detects_tarjan_cycles_and_coupling_hotspots() {
        let root = std::env::temp_dir().join(format!("zenko_arch_test_{}", new_id()));
        let crate_a = root.join("crates").join("alpha").join("src");
        let crate_b = root.join("crates").join("beta").join("src");
        let web_dir = root.join("web").join("src");
        let py_dir = root.join("pypkg");
        let go_dir = root.join("goapp");
        std::fs::create_dir_all(&crate_a).expect("mkdir alpha");
        std::fs::create_dir_all(&crate_b).expect("mkdir beta");
        std::fs::create_dir_all(&web_dir).expect("mkdir web");
        std::fs::create_dir_all(&py_dir).expect("mkdir py");
        std::fs::create_dir_all(&go_dir.join("svc")).expect("mkdir go svc");

        std::fs::write(
            root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo alpha");
        std::fs::write(
            root.join("crates/beta/Cargo.toml"),
            "[package]\nname = \"beta\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo beta");
        // Cross-crate Rust cycle: alpha -> beta -> alpha
        std::fs::write(
            crate_a.join("lib.rs"),
            "// comment: use fake::ignored;\nuse beta::helper;\npub fn run() {}\n",
        )
        .expect("alpha lib");
        std::fs::write(
            crate_b.join("lib.rs"),
            "use alpha::run;\npub fn helper() {}\n",
        )
        .expect("beta lib");

        // TypeScript relative import + tsconfig alias
        std::fs::write(
            root.join("web/tsconfig.json"),
            "{ /* jsonc comment */ \"compilerOptions\": { \"paths\": { \"@/*\": [\"./src/*\"] } } }",
        )
        .expect("tsconfig");
        std::fs::write(
            web_dir.join("app.ts"),
            "import { api } from '@/api';\nexport const App = () => api();\n",
        )
        .expect("app.ts");
        std::fs::write(web_dir.join("api.ts"), "export function api() { return 1; }\n")
            .expect("api.ts");

        // Python import
        std::fs::write(py_dir.join("__init__.py"), "").expect("init.py");
        std::fs::write(py_dir.join("core.py"), "def compute():\n    return 42\n").expect("core.py");
        std::fs::write(
            py_dir.join("worker.py"),
            "from .core import compute\ndef run_worker():\n    return compute()\n",
        )
        .expect("worker.py");

        // Go import
        std::fs::write(root.join("go.mod"), "module example.com/demo\n\ngo 1.22\n").expect("go.mod");
        std::fs::write(
            go_dir.join("svc/handler.go"),
            "package svc\nfunc Handle() {}\n",
        )
        .expect("handler.go");
        std::fs::write(
            go_dir.join("main.go"),
            "package main\nimport (\n    \"example.com/demo/goapp/svc\"\n)\nfunc main() {}\n",
        )
        .expect("main.go");

        let report = analyze_workspace_architecture(&root, None, 200).expect("analyze");
        assert!(report.files_scanned >= 8);
        assert!(report.languages.contains_key("rust"));
        assert!(report.languages.contains_key("typescript"));
        assert!(report.languages.contains_key("python"));
        assert!(report.languages.contains_key("go"));

        // Must detect the alpha <-> beta cycle at both module and subsystem levels
        assert!(
            !report.cycles.is_empty(),
            "expected Tarjan module cycle: {:?}",
            report.edges
        );
        assert!(
            !report.subsystem_cycles.is_empty(),
            "expected Tarjan subsystem cycle: {:?}",
            report.subsystem_cycles
        );
        // Must resolve TS alias `@/api` -> `web/src/api.ts`
        assert!(
            report
                .edges
                .iter()
                .any(|e| e.from == "web/src/app.ts" && e.to == "web/src/api.ts"),
            "expected TS alias edge: {:?}",
            report.edges
        );
        // Must resolve Python relative import
        assert!(
            report
                .edges
                .iter()
                .any(|e| e.from == "pypkg/worker.py" && e.to == "pypkg/core.py"),
            "expected Python edge: {:?}",
            report.edges
        );
        // Must resolve Go intra-module import
        assert!(
            report
                .edges
                .iter()
                .any(|e| e.from == "goapp/main.go" && e.to == "goapp/svc/handler.go"),
            "expected Go edge: {:?}",
            report.edges
        );
        assert!(report.health_score < 100);

        let arch_md = render_architecture_brain_markdown(&report);
        assert!(arch_md.contains("alpha"));
        assert!(arch_md.contains("beta"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn git_diff_impact_computes_transitive_blast_radius() {
        let root = std::env::temp_dir().join(format!("zenko_blast_test_{}", new_id()));
        let src = root.join("src");
        std::fs::create_dir_all(&src).expect("mkdir");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo");
        std::fs::write(src.join("base.rs"), "pub fn base() {}\n").expect("base");
        std::fs::write(src.join("mid.rs"), "use crate::base::base;\npub fn mid() { base(); }\n")
            .expect("mid");
        std::fs::write(src.join("top.rs"), "use crate::mid::mid;\npub fn top() { mid(); }\n")
            .expect("top");

        // Initialize git repo, commit baseline, then modify `src/base.rs`
        let _ = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["config", "user.email", "test@zenko.local"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["config", "user.name", "Zenko Test"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["commit", "-q", "-m", "init"])
            .current_dir(&root)
            .status();

        std::fs::write(src.join("base.rs"), "pub fn base() -> u32 { 2 }\n").expect("modify base");

        let impact = compute_diff_impact(&root, "HEAD", None, 100).expect("impact");
        assert!(impact.changed_nodes.iter().any(|n| n == "src/base.rs"));
        assert!(impact.direct_dependents.iter().any(|n| n == "src/mid.rs"));
        assert!(
            impact
                .transitive_blast_radius
                .iter()
                .any(|n| n == "src/top.rs"),
            "transitive blast radius must include top.rs via mid.rs: {:?}",
            impact
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn arch_graph_computes_dominators_spof_cycle_breakers_and_cross_artifact_impact() {
        let root = std::env::temp_dir().join(format!("zenko_wave5_arch_{}", new_id()));
        let src = root.join("src");
        let gate_dir = src.join("gate");
        let brain = root.join(".zenko/brain");
        let skills = root.join(".zenko/skills/audit");
        std::fs::create_dir_all(&gate_dir).expect("mkdir gate");
        std::fs::create_dir_all(&brain).expect("mkdir brain");
        std::fs::create_dir_all(&skills).expect("mkdir skills");

        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"topo\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo");
        // True dominator topology: main -> gate/mod.rs -> {leaf_a, leaf_b, cyc_a <-> cyc_b}
        std::fs::write(gate_dir.join("leaf_a.rs"), "pub fn a() {}\n").expect("leaf_a");
        std::fs::write(gate_dir.join("leaf_b.rs"), "pub fn b() {}\n").expect("leaf_b");
        std::fs::write(
            gate_dir.join("cyc_a.rs"),
            "use super::cyc_b::cb;\npub fn ca() { cb(); }\n",
        )
        .expect("cyc_a");
        std::fs::write(
            gate_dir.join("cyc_b.rs"),
            "use super::cyc_a::ca;\npub fn cb() { ca(); }\n",
        )
        .expect("cyc_b");
        std::fs::write(
            gate_dir.join("mod.rs"),
            "pub mod leaf_a;\npub mod leaf_b;\npub mod cyc_a;\npub mod cyc_b;\npub fn run() { leaf_a::a(); leaf_b::b(); cyc_a::ca(); }\n",
        )
        .expect("gate");
        std::fs::write(
            src.join("main.rs"),
            "mod gate;\nfn main() { gate::run(); }\n",
        )
        .expect("main");

        // Cross-artifact references pointing to `src/gate/mod.rs`
        std::fs::write(
            brain.join("architecture.md"),
            "# Architecture\nCore choke point lives in `src/gate/mod.rs`.\n",
        )
        .expect("brain");
        std::fs::write(
            skills.join("SKILL.md"),
            "---\nname: audit\n---\nAlways review `src/gate/mod.rs` before merge.\n",
        )
        .expect("skill");

        let report = analyze_workspace_architecture(&root, None, 100).expect("analyze");
        assert!(
            !report.cycle_breakers.is_empty(),
            "expected cycle breaker for cyc_a <-> cyc_b"
        );
        assert!(
            report.dominators.iter().any(|d| d.node_id == "src/gate/mod.rs"),
            "expected src/gate/mod.rs dominator choke-point: {:?}",
            report.dominators
        );
        assert!(
            report.spof_nodes.iter().any(|n| n == "src/gate/mod.rs"),
            "expected src/gate/mod.rs SPOF cut-vertex: {:?}",
            report.spof_nodes
        );
        assert!(
            !report.spof_bridges.is_empty(),
            "expected SPOF bridge edges: {:?}",
            report.spof_bridges
        );

        let summary = render_diagnosis_summary(&report, false);
        assert!(summary.contains("Recommended Cycle-Breaker Edges"));
        assert!(summary.contains("Dominator Choke-Points"));
        assert!(summary.contains("Single Points of Failure"));

        // Verify cross-artifact blast radius propagates to brain & skill
        let _ = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["config", "user.email", "t@z.local"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["config", "user.name", "Z"])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&root)
            .status();
        let _ = std::process::Command::new("git")
            .args(["commit", "-q", "-m", "init"])
            .current_dir(&root)
            .status();
        std::fs::write(
            gate_dir.join("mod.rs"),
            "pub mod leaf_a;\npub mod leaf_b;\npub mod cyc_a;\npub mod cyc_b;\npub fn run() { leaf_a::a(); leaf_b::b(); cyc_a::ca(); /* changed */ }\n",
        )
        .expect("mod gate");

        let impact = compute_diff_impact(&root, "HEAD", None, 100).expect("impact");
        let cai = &impact.cross_artifact_impact;
        assert!(
            cai.brain_pages.iter().any(|p| p.contains("architecture.md")),
            "expected brain page impact: {:?}",
            cai
        );
        assert!(
            cai.skills.iter().any(|s| s.contains("SKILL.md")),
            "expected skill impact: {:?}",
            cai
        );

        let _ = std::fs::remove_dir_all(root);
    }
}
