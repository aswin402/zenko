//! Archify-Grade Typed Diagram IR Compiler, 4-Gate Geometric & Evidence Validator,
//! and Interactive 60/30/10 HTML/SVG Generator (100% native Rust, zero Node.js, zero regex).

pub mod layout;
pub mod render_html;
pub mod validate;

use crate::jail::atomic_write_jailed;
use layout::{ComputedLayout, compute_layout};
use render_html::{render_interactive_html, render_mermaid_summary};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use validate::validate_diagram_gates;
use zenko_core::{
    ArchDiagnosisReport, DiagramEdge, DiagramEdgeKind, DiagramEvidenceRef, DiagramGroup, DiagramIr,
    DiagramKind, DiagramLayoutDirection, DiagramNode, DiagramNodeKind, DiagramRenderResult,
    DiagramStoryStep, DiagramValidationReport, HUB_PATH_PREFIX, HUB_SUBDIR_ARTIFACTS_DIAGRAMS,
    Result, ZenkoError,
};

/// Sanitizes a diagram slug for safe filenames under `hub:artifacts/diagrams/<slug>.html`.
pub fn sanitize_diagram_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if matches!(ch, '-' | '_' | ' ' | '/' | '.') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let clean = out.trim_matches('-').chars().take(48).collect::<String>();
    match clean.is_empty() {
        true => "architecture".to_string(),
        false => clean,
    }
}

/// Automatically compiles a live `ArchDiagnosisReport` (from `arch_graph`) into an
/// evidence-grounded `DiagramIr` with verified `file:line` refs, coupling metrics, cycle markers,
/// and an auto-generated Guided Story Walkthrough.
pub fn compile_architecture_ir_from_report(
    report: &ArchDiagnosisReport,
    granularity: &str,
    title_opt: Option<&str>,
    direction: DiagramLayoutDirection,
) -> DiagramIr {
    let title = title_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| "Codebase Architecture Topology".to_string());

    let module_mode = granularity.trim().eq_ignore_ascii_case("module");

    if module_mode && report.nodes.len() <= 36 {
        return compile_module_level_ir(report, title, direction);
    }
    compile_subsystem_level_ir(report, title, direction)
}

fn compile_subsystem_level_ir(
    report: &ArchDiagnosisReport,
    title: String,
    direction: DiagramLayoutDirection,
) -> DiagramIr {
    let cycle_subs: BTreeSet<&str> = report
        .subsystem_cycles
        .iter()
        .flat_map(|c| c.nodes.iter().map(String::as_str))
        .collect();

    // Representative verified evidence files per subsystem
    let mut evidence_by_sub: BTreeMap<&str, Vec<DiagramEvidenceRef>> = BTreeMap::new();
    let mut node_to_sub: BTreeMap<&str, &str> = BTreeMap::new();
    for n in &report.nodes {
        node_to_sub.insert(n.id.as_str(), n.subsystem.as_str());
        let entry = evidence_by_sub.entry(n.subsystem.as_str()).or_default();
        if entry.len() < 3 {
            entry.push(DiagramEvidenceRef {
                file: n.path.clone(),
                line: n.evidence_line.max(1),
                symbol: None,
                git_commit: report.git_commit.clone(),
            });
        }
    }

    let nodes: Vec<DiagramNode> = report
        .subsystems
        .iter()
        .take(28)
        .map(|sub| DiagramNode {
            id: sub.name.clone(),
            label: sub.name.clone(),
            subtitle: Some(format!(
                "{} · {} files · {} LOC",
                sub.primary_language, sub.file_count, sub.total_loc
            )),
            kind: DiagramNodeKind::Service,
            group_id: None,
            metrics_badge: Some(format!(
                "in:{} out:{} I:{:.2}",
                sub.inbound_edges, sub.outbound_edges, sub.instability
            )),
            highlight: cycle_subs.contains(sub.name.as_str()) || sub.inbound_edges >= 4,
            evidence: evidence_by_sub
                .get(sub.name.as_str())
                .cloned()
                .unwrap_or_default(),
        })
        .collect();
    let active_ids: BTreeSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();

    let mut pair_counts: BTreeMap<(&str, &str), (usize, DiagramEvidenceRef)> = BTreeMap::new();
    for e in &report.edges {
        if let (Some(&s_from), Some(&s_to)) = (
            node_to_sub.get(e.from.as_str()),
            node_to_sub.get(e.to.as_str()),
        ) && s_from != s_to
            && active_ids.contains(s_from)
            && active_ids.contains(s_to)
        {
            pair_counts
                .entry((s_from, s_to))
                .and_modify(|(c, _)| *c += 1)
                .or_insert_with(|| {
                    (
                        1,
                        DiagramEvidenceRef {
                            file: e.evidence_file.clone(),
                            line: e.evidence_line.max(1),
                            symbol: None,
                            git_commit: report.git_commit.clone(),
                        },
                    )
                });
        }
    }

    let edges: Vec<DiagramEdge> = pair_counts
        .into_iter()
        .map(|((from, to), (count, ev))| {
            let is_cycle = cycle_subs.contains(from) && cycle_subs.contains(to);
            DiagramEdge {
                from: from.to_string(),
                to: to.to_string(),
                label: Some(match count {
                    1 => "1 import".into(),
                    n => format!("{n} imports"),
                }),
                kind: DiagramEdgeKind::Dependency,
                dashed: false,
                is_cycle,
                evidence: Some(ev),
            }
        })
        .collect();

    let story = build_auto_story(&nodes, &edges, report.health_score);

    DiagramIr {
        title,
        subtitle: Some(format!(
            "{} files across {} subsystems · {} cross-subsystem links",
            report.files_scanned,
            nodes.len(),
            edges.len()
        )),
        kind: DiagramKind::Architecture,
        direction,
        git_commit: report.git_commit.clone(),
        health_score: Some(report.health_score),
        groups: Vec::new(),
        nodes,
        edges,
        story,
    }
}

fn compile_module_level_ir(
    report: &ArchDiagnosisReport,
    title: String,
    direction: DiagramLayoutDirection,
) -> DiagramIr {
    let cycle_nodes: BTreeSet<&str> = report
        .cycles
        .iter()
        .flat_map(|c| c.nodes.iter().map(String::as_str))
        .collect();
    let metrics_map: BTreeMap<&str, &zenko_core::ArchCouplingMetric> = report
        .metrics
        .iter()
        .map(|m| (m.node_id.as_str(), m))
        .collect();

    let groups: Vec<DiagramGroup> = report
        .subsystems
        .iter()
        .map(|s| DiagramGroup {
            id: s.name.clone(),
            label: s.name.clone(),
            subtitle: Some(format!("{} files", s.file_count)),
            accent: false,
        })
        .collect();

    let nodes: Vec<DiagramNode> = report
        .nodes
        .iter()
        .map(|n| {
            let m = metrics_map.get(n.id.as_str()).copied();
            let short_label = n.path.rsplit('/').next().unwrap_or(&n.path).to_string();
            DiagramNode {
                id: n.id.clone(),
                label: short_label,
                subtitle: Some(n.path.clone()),
                kind: DiagramNodeKind::Module,
                group_id: Some(n.subsystem.clone()),
                metrics_badge: m.map(|mm| format!("in:{} out:{} I:{:.2}", mm.fan_in, mm.fan_out, mm.instability)),
                highlight: cycle_nodes.contains(n.id.as_str())
                    || m.is_some_and(|mm| mm.is_hub || mm.is_god_module),
                evidence: vec![DiagramEvidenceRef {
                    file: n.path.clone(),
                    line: n.evidence_line.max(1),
                    symbol: None,
                    git_commit: report.git_commit.clone(),
                }],
            }
        })
        .collect();

    let edges: Vec<DiagramEdge> = report
        .edges
        .iter()
        .map(|e| DiagramEdge {
            from: e.from.clone(),
            to: e.to.clone(),
            label: None,
            kind: DiagramEdgeKind::Dependency,
            dashed: !e.cross_subsystem,
            is_cycle: cycle_nodes.contains(e.from.as_str()) && cycle_nodes.contains(e.to.as_str()),
            evidence: Some(DiagramEvidenceRef {
                file: e.evidence_file.clone(),
                line: e.evidence_line.max(1),
                symbol: None,
                git_commit: report.git_commit.clone(),
            }),
        })
        .collect();

    let story = build_auto_story(&nodes, &edges, report.health_score);

    DiagramIr {
        title,
        subtitle: Some(format!(
            "Module-level graph: {} modules, {} edges",
            nodes.len(),
            edges.len()
        )),
        kind: DiagramKind::Architecture,
        direction,
        git_commit: report.git_commit.clone(),
        health_score: Some(report.health_score),
        groups,
        nodes,
        edges,
        story,
    }
}

fn build_auto_story(
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
    health_score: u8,
) -> Vec<DiagramStoryStep> {
    if nodes.is_empty() {
        return Vec::new();
    }
    let mut steps = Vec::new();
    steps.push(DiagramStoryStep {
        title: "1. System Overview".into(),
        summary: format!(
            "Full grounded topology covering {} components and {} verified edges (health {health_score}/100).",
            nodes.len(),
            edges.len()
        ),
        active_nodes: Vec::new(),
        active_edges: Vec::new(),
    });

    let hubs: Vec<String> = nodes
        .iter()
        .filter(|n| n.highlight)
        .take(6)
        .map(|n| n.id.clone())
        .collect();
    if !hubs.is_empty() {
        let hub_set: BTreeSet<&str> = hubs.iter().map(String::as_str).collect();
        let hub_edges: Vec<usize> = edges
            .iter()
            .enumerate()
            .filter(|(_, e)| hub_set.contains(e.from.as_str()) || hub_set.contains(e.to.as_str()))
            .map(|(i, _)| i)
            .collect();
        steps.push(DiagramStoryStep {
            title: "2. Core Hubs & High-Coupling Focal Points".into(),
            summary: format!("Highlighted core components: {}.", hubs.join(", ")),
            active_nodes: hubs,
            active_edges: hub_edges,
        });
    }

    let cycle_edges: Vec<usize> = edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.is_cycle)
        .map(|(i, _)| i)
        .collect();
    if !cycle_edges.is_empty() {
        let mut cyc_nodes = BTreeSet::new();
        for &ei in &cycle_edges {
            if let Some(e) = edges.get(ei) {
                cyc_nodes.insert(e.from.clone());
                cyc_nodes.insert(e.to.clone());
            }
        }
        steps.push(DiagramStoryStep {
            title: "3. Circular Dependencies Detected".into(),
            summary: format!(
                "{} cycle edge(s) highlighted in accent — candidate boundary to break cleanly.",
                cycle_edges.len()
            ),
            active_nodes: cyc_nodes.into_iter().collect(),
            active_edges: cycle_edges,
        });
    }
    steps
}

/// Computes layout and runs all 4 Archify validation gates.
pub fn validate_diagram(
    workspace_root: &Path,
    ir: &DiagramIr,
    strict_evidence: bool,
) -> (ComputedLayout, DiagramValidationReport) {
    let layout = compute_layout(ir);
    let validation = validate_diagram_gates(workspace_root, ir, &layout, strict_evidence);
    (layout, validation)
}

/// Validates all 4 gates and compiles a standalone interactive 60/30/10 HTML+SVG artifact
/// atomically into `hub:artifacts/diagrams/<slug>.html` (or previews when `dry_run` is true).
pub fn render_diagram_artifact(
    workspace_root: &Path,
    hub_dir: &Path,
    ir: &DiagramIr,
    slug: &str,
    theme_id: Option<&str>,
    strict_evidence: bool,
    dry_run: bool,
) -> Result<DiagramRenderResult> {
    let (layout, validation) = validate_diagram(workspace_root, ir, strict_evidence);
    let mermaid_summary = render_mermaid_summary(ir);

    if !validation.passed {
        let summary_issues: Vec<String> = validation
            .issues
            .iter()
            .take(5)
            .map(|i| format!("[{}] {}: {} (hint: {})", i.code, i.subject, i.detail, i.repair_hint))
            .collect();
        return Err(ZenkoError::Tool(format!(
            "Diagram failed Archify 4-gate pre-delivery check ({} issue(s)):\n- {}",
            validation.issues.len(),
            summary_issues.join("\n- ")
        )));
    }

    let html = render_interactive_html(ir, &layout, &validation, theme_id);
    let clean_slug = sanitize_diagram_slug(slug);
    let rel_hub = format!("{HUB_SUBDIR_ARTIFACTS_DIAGRAMS}/{clean_slug}.html");
    let abs_out = hub_dir.join(&rel_hub);
    if !dry_run {
        if let Some(parent) = abs_out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write_jailed(hub_dir, &abs_out, html.as_bytes())?;
    }

    Ok(DiagramRenderResult {
        artifact_path: abs_out.display().to_string(),
        hub_uri: format!("{HUB_PATH_PREFIX}{rel_hub}"),
        title: ir.title.clone(),
        kind: ir.kind,
        width: layout.width,
        height: layout.height,
        bytes_written: html.len(),
        dry_run,
        validation,
        mermaid_summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arch_graph::analyze_workspace_architecture;
    use zenko_core::new_id;

    #[test]
    fn validates_and_renders_all_ten_diagram_families_with_zero_overlaps() {
        let root = std::env::temp_dir().join(format!("zenko_archify_10_{}", new_id()));
        let ws = root.join("ws");
        let hub = root.join("hub");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&hub).expect("hub");
        std::fs::write(ws.join("main.rs"), "pub fn entry() {}\npub fn step() {}\n").expect("main");

        for &kind in DiagramKind::ALL {
            let ir = DiagramIr {
                title: format!("{} Sample", kind.label()),
                subtitle: Some("Verified native diagram".into()),
                kind,
                direction: DiagramLayoutDirection::LeftRight,
                git_commit: Some("abc1234".into()),
                health_score: Some(96),
                groups: vec![],
                nodes: vec![
                    DiagramNode {
                        id: "a".into(),
                        label: "Ingress".into(),
                        subtitle: Some("HTTP gateway".into()),
                        kind: DiagramNodeKind::Actor,
                        group_id: None,
                        metrics_badge: Some("p99 4ms".into()),
                        highlight: true,
                        evidence: vec![DiagramEvidenceRef {
                            file: "main.rs".into(),
                            line: 1,
                            symbol: Some("entry".into()),
                            git_commit: None,
                        }],
                    },
                    DiagramNode {
                        id: "b".into(),
                        label: "Processor".into(),
                        subtitle: Some("Core engine".into()),
                        kind: DiagramNodeKind::Service,
                        group_id: None,
                        metrics_badge: None,
                        highlight: false,
                        evidence: vec![DiagramEvidenceRef {
                            file: "main.rs".into(),
                            line: 2,
                            symbol: Some("step".into()),
                            git_commit: None,
                        }],
                    },
                    DiagramNode {
                        id: "c".into(),
                        label: "SQLite WAL".into(),
                        subtitle: Some("State store".into()),
                        kind: DiagramNodeKind::Database,
                        group_id: None,
                        metrics_badge: None,
                        highlight: false,
                        evidence: vec![DiagramEvidenceRef {
                            file: "main.rs".into(),
                            line: 1,
                            symbol: None,
                            git_commit: None,
                        }],
                    },
                ],
                edges: vec![
                    DiagramEdge {
                        from: "a".into(),
                        to: "b".into(),
                        label: Some("dispatch".into()),
                        kind: DiagramEdgeKind::DataFlow,
                        dashed: false,
                        is_cycle: false,
                        evidence: None,
                    },
                    DiagramEdge {
                        from: "b".into(),
                        to: "c".into(),
                        label: Some("persist".into()),
                        kind: DiagramEdgeKind::Dependency,
                        dashed: false,
                        is_cycle: false,
                        evidence: None,
                    },
                ],
                story: vec![DiagramStoryStep {
                    title: "Request Flow".into(),
                    summary: "Ingress routes to Processor and persists to SQLite.".into(),
                    active_nodes: vec!["a".into(), "b".into()],
                    active_edges: vec![0],
                }],
            };

            let rendered = render_diagram_artifact(
                &ws,
                &hub,
                &ir,
                kind.as_str(),
                None,
                true,
                false,
            )
            .expect("render must pass all 4 gates");
            assert!(rendered.validation.passed);
            assert_eq!(rendered.validation.overlap_count, 0);
            assert_eq!(rendered.validation.verified_evidence_count, 3);
            assert!(Path::new(&rendered.artifact_path).is_file());
            let html = std::fs::read_to_string(&rendered.artifact_path).expect("read html");
            assert!(html.contains("<svg "));
            assert!(html.contains("#0a0a0b"));
            assert!(html.contains("#ea5829"));
        }

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validator_blocks_hallucinated_evidence_and_dangling_edges_with_repair_hints() {
        let root = std::env::temp_dir().join(format!("zenko_archify_reject_{}", new_id()));
        std::fs::create_dir_all(&root).expect("mkdir");
        std::fs::write(root.join("real.rs"), "pub fn real() {}\n").expect("real");

        let bad_ir = DiagramIr {
            title: "Broken Spec".into(),
            subtitle: None,
            kind: DiagramKind::Architecture,
            direction: DiagramLayoutDirection::TopDown,
            git_commit: None,
            health_score: None,
            groups: vec![],
            nodes: vec![DiagramNode {
                id: "ghost".into(),
                label: "Hallucinated Service".into(),
                subtitle: None,
                kind: DiagramNodeKind::Service,
                group_id: None,
                metrics_badge: None,
                highlight: false,
                evidence: vec![
                    DiagramEvidenceRef {
                        file: "src/does_not_exist.rs".into(),
                        line: 10,
                        symbol: None,
                        git_commit: None,
                    },
                    DiagramEvidenceRef {
                        file: "real.rs".into(),
                        line: 999,
                        symbol: None,
                        git_commit: None,
                    },
                ],
            }],
            edges: vec![DiagramEdge {
                from: "ghost".into(),
                to: "missing_node".into(),
                label: None,
                kind: DiagramEdgeKind::Dependency,
                dashed: false,
                is_cycle: false,
                evidence: None,
            }],
            story: vec![],
        };

        let (_, rep) = validate_diagram(&root, &bad_ir, true);
        assert!(!rep.passed);
        assert!(!rep.gate_schema_ok);
        assert!(!rep.gate_evidence_ok);
        assert_eq!(rep.missing_evidence_count, 2);
        assert!(rep.issues.iter().all(|i| !i.repair_hint.is_empty()));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn compiles_real_codebase_diagnosis_into_validated_interactive_html_artifact() {
        let root = std::env::temp_dir().join(format!("zenko_archify_e2e_{}", new_id()));
        let ws = root.join("ws");
        let hub = root.join("hub");
        std::fs::create_dir_all(ws.join("crates/core/src")).expect("core");
        std::fs::create_dir_all(ws.join("crates/app/src")).expect("app");
        std::fs::create_dir_all(&hub).expect("hub");
        std::fs::write(
            ws.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core_lib\"\nversion = \"0.1.0\"\n",
        )
        .expect("core toml");
        std::fs::write(
            ws.join("crates/app/Cargo.toml"),
            "[package]\nname = \"app_bin\"\nversion = \"0.1.0\"\n",
        )
        .expect("app toml");
        std::fs::write(ws.join("crates/core/src/lib.rs"), "pub fn init() {}\n").expect("core lib");
        std::fs::write(
            ws.join("crates/app/src/main.rs"),
            "use core_lib::init;\nfn main() { init(); }\n",
        )
        .expect("app main");

        let diagnosis = analyze_workspace_architecture(&ws, None, 100).expect("analyze");
        let ir = compile_architecture_ir_from_report(
            &diagnosis,
            "subsystem",
            Some("Workspace Topology"),
            DiagramLayoutDirection::TopDown,
        );
        let res = render_diagram_artifact(&ws, &hub, &ir, "workspace-topology", None, true, false)
            .expect("render");
        assert!(res.validation.passed);
        assert!(res.hub_uri == "hub:artifacts/diagrams/workspace-topology.html");
        assert!(res.mermaid_summary.contains("flowchart TD"));
        assert!(Path::new(&res.artifact_path).is_file());

        let _ = std::fs::remove_dir_all(root);
    }
}
