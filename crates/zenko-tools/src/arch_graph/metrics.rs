//! Deterministic Architecture Graph Metrics, Tarjan SCC Cycle Detection,
//! Robert C. Martin Coupling/Instability Scoring, and Project Brain Boundary Drift Audit.

use super::scanner::ScannedWorkspaceGraph;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use zenko_core::{
    ARCH_ENTRYPOINT_FILENAMES, ARCH_GOD_MODULE_FAN_OUT_THRESHOLD, ARCH_HUB_FAN_IN_THRESHOLD,
    ARCH_INSTABILITY_HIGH_THRESHOLD, ArchCouplingMetric, ArchCycleGroup, ArchDependencyEdge,
    ArchDiagnosisIssue, ArchDiagnosisReport, ArchIssueKind, ArchIssueSeverity, ArchModuleNode,
    ArchSubsystemSummary, BrainRootSlot,
};

/// Computes full architecture diagnostics (cycles, coupling, hotspots, boundary drift, health score).
pub fn diagnose_workspace_graph(
    root: &Path,
    git_commit: Option<String>,
    scanned: ScannedWorkspaceGraph,
) -> ArchDiagnosisReport {
    let node_ids: Vec<String> = scanned.nodes.iter().map(|n| n.id.clone()).collect();
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut fan_in: BTreeMap<String, usize> = BTreeMap::new();
    let mut fan_out: BTreeMap<String, usize> = BTreeMap::new();

    for id in &node_ids {
        adj.entry(id.clone()).or_default();
        fan_in.entry(id.clone()).or_insert(0);
        fan_out.entry(id.clone()).or_insert(0);
    }
    for edge in &scanned.edges {
        adj.entry(edge.from.clone())
            .or_default()
            .insert(edge.to.clone());
        *fan_out.entry(edge.from.clone()).or_insert(0) += 1;
        *fan_in.entry(edge.to.clone()).or_insert(0) += 1;
    }

    let cycles = find_tarjan_cycles(&node_ids, &adj);

    // Subsystem-level dependency graph & cycle detection
    let node_subsystem: BTreeMap<&str, &str> = scanned
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.subsystem.as_str()))
        .collect();
    let mut sub_adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for n in &scanned.nodes {
        sub_adj.entry(n.subsystem.clone()).or_default();
    }
    for e in &scanned.edges {
        if let (Some(&s_from), Some(&s_to)) = (
            node_subsystem.get(e.from.as_str()),
            node_subsystem.get(e.to.as_str()),
        ) && s_from != s_to
        {
            sub_adj
                .entry(s_from.to_string())
                .or_default()
                .insert(s_to.to_string());
        }
    }
    let sub_ids: Vec<String> = sub_adj.keys().cloned().collect();
    let subsystem_cycles = find_tarjan_cycles(&sub_ids, &sub_adj);

    let subsystems = build_subsystem_summaries(&scanned.nodes, &scanned.edges);
    let metrics = build_coupling_metrics(&scanned.nodes, &fan_in, &fan_out);
    let mut issues = collect_diagnosis_issues(&cycles, &subsystem_cycles, &metrics);
    detect_brain_boundary_drift(root, &subsystems, &mut issues);

    let health_score = compute_health_score(&issues, scanned.nodes.len());

    ArchDiagnosisReport {
        workspace_root: root.display().to_string(),
        git_commit,
        files_scanned: scanned.files_scanned,
        languages: scanned.languages,
        subsystems,
        nodes: scanned.nodes,
        edges: scanned.edges,
        cycles,
        subsystem_cycles,
        metrics,
        issues,
        health_score,
    }
}

/// Deterministic Tarjan Strongly Connected Components (SCC) cycle detector — O(V + E), zero regex.
pub fn find_tarjan_cycles(
    node_ids: &[String],
    adj: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<ArchCycleGroup> {
    struct TarjanState<'a> {
        adj: &'a BTreeMap<String, BTreeSet<String>>,
        index: usize,
        indices: BTreeMap<String, usize>,
        lowlink: BTreeMap<String, usize>,
        stack: Vec<String>,
        on_stack: BTreeSet<String>,
        sccs: Vec<Vec<String>>,
    }

    fn strongconnect(v: &str, st: &mut TarjanState<'_>) {
        let cur_idx = st.index;
        st.index += 1;
        st.indices.insert(v.to_string(), cur_idx);
        st.lowlink.insert(v.to_string(), cur_idx);
        st.stack.push(v.to_string());
        st.on_stack.insert(v.to_string());

        let neighbors: Vec<String> = st
            .adj
            .get(v)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();

        for w in neighbors {
            if !st.indices.contains_key(&w) {
                strongconnect(&w, st);
                let low_w = st.lowlink.get(&w).copied().unwrap_or(usize::MAX);
                let low_v = st.lowlink.get(v).copied().unwrap_or(usize::MAX);
                st.lowlink.insert(v.to_string(), low_v.min(low_w));
            } else if st.on_stack.contains(&w) {
                let idx_w = st.indices.get(&w).copied().unwrap_or(usize::MAX);
                let low_v = st.lowlink.get(v).copied().unwrap_or(usize::MAX);
                st.lowlink.insert(v.to_string(), low_v.min(idx_w));
            }
        }

        if st.lowlink.get(v) == st.indices.get(v) {
            let mut comp = Vec::new();
            while let Some(w) = st.stack.pop() {
                st.on_stack.remove(&w);
                let done = w == v;
                comp.push(w);
                if done {
                    break;
                }
            }
            if !comp.is_empty() {
                comp.sort();
                st.sccs.push(comp);
            }
        }
    }

    let mut state = TarjanState {
        adj,
        index: 0,
        indices: BTreeMap::new(),
        lowlink: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        sccs: Vec::new(),
    };

    for id in node_ids {
        if !state.indices.contains_key(id) {
            strongconnect(id, &mut state);
        }
    }

    let mut cycles: Vec<ArchCycleGroup> = Vec::new();
    for comp in state.sccs {
        let is_cycle = match comp.len() {
            0 => false,
            1 => adj
                .get(&comp[0])
                .is_some_and(|targets| targets.contains(&comp[0])),
            _ => true,
        };
        if !is_cycle {
            continue;
        }
        let members: BTreeSet<&str> = comp.iter().map(String::as_str).collect();
        let edge_count = comp
            .iter()
            .filter_map(|n| adj.get(n))
            .flat_map(|targets| targets.iter())
            .filter(|t| members.contains(t.as_str()))
            .count();
        cycles.push(ArchCycleGroup {
            nodes: comp,
            edge_count,
        });
    }
    cycles.sort_by(|a, b| b.nodes.len().cmp(&a.nodes.len()).then_with(|| a.nodes.cmp(&b.nodes)));
    cycles
}

fn build_subsystem_summaries(
    nodes: &[ArchModuleNode],
    edges: &[ArchDependencyEdge],
) -> Vec<ArchSubsystemSummary> {
    struct Accum {
        file_count: usize,
        total_loc: usize,
        langs: BTreeMap<String, usize>,
        internal_edges: usize,
        inbound_edges: usize,
        outbound_edges: usize,
    }

    let mut by_sub: BTreeMap<String, Accum> = BTreeMap::new();
    let mut node_to_sub: BTreeMap<&str, &str> = BTreeMap::new();

    for n in nodes {
        node_to_sub.insert(n.id.as_str(), n.subsystem.as_str());
        let acc = by_sub.entry(n.subsystem.clone()).or_insert_with(|| Accum {
            file_count: 0,
            total_loc: 0,
            langs: BTreeMap::new(),
            internal_edges: 0,
            inbound_edges: 0,
            outbound_edges: 0,
        });
        acc.file_count += 1;
        acc.total_loc += n.loc;
        *acc.langs.entry(n.language.as_str().to_string()).or_insert(0) += 1;
    }

    for e in edges {
        if let (Some(&s_from), Some(&s_to)) = (
            node_to_sub.get(e.from.as_str()),
            node_to_sub.get(e.to.as_str()),
        ) {
            if s_from == s_to {
                if let Some(acc) = by_sub.get_mut(s_from) {
                    acc.internal_edges += 1;
                }
            } else {
                if let Some(acc) = by_sub.get_mut(s_from) {
                    acc.outbound_edges += 1;
                }
                if let Some(acc) = by_sub.get_mut(s_to) {
                    acc.inbound_edges += 1;
                }
            }
        }
    }

    let mut summaries: Vec<ArchSubsystemSummary> = by_sub
        .into_iter()
        .map(|(name, acc)| {
            let primary_language = acc
                .langs
                .into_iter()
                .max_by_key(|(_, c)| *c)
                .map(|(l, _)| l)
                .unwrap_or_else(|| "unknown".into());
            let denom = acc.inbound_edges + acc.outbound_edges;
            let instability = match denom {
                0 => 0.0,
                d => acc.outbound_edges as f64 / d as f64,
            };
            ArchSubsystemSummary {
                name,
                primary_language,
                file_count: acc.file_count,
                total_loc: acc.total_loc,
                internal_edges: acc.internal_edges,
                inbound_edges: acc.inbound_edges,
                outbound_edges: acc.outbound_edges,
                instability,
            }
        })
        .collect();
    summaries.sort_by(|a, b| b.file_count.cmp(&a.file_count).then_with(|| a.name.cmp(&b.name)));
    summaries
}

fn build_coupling_metrics(
    nodes: &[ArchModuleNode],
    fan_in_map: &BTreeMap<String, usize>,
    fan_out_map: &BTreeMap<String, usize>,
) -> Vec<ArchCouplingMetric> {
    let mut metrics: Vec<ArchCouplingMetric> = nodes
        .iter()
        .map(|n| {
            let fi = fan_in_map.get(&n.id).copied().unwrap_or(0);
            let fo = fan_out_map.get(&n.id).copied().unwrap_or(0);
            let instability = match fi + fo {
                0 => 0.0,
                d => fo as f64 / d as f64,
            };
            let fname = n.path.rsplit('/').next().unwrap_or(&n.path);
            let is_entry = ARCH_ENTRYPOINT_FILENAMES
                .iter()
                .any(|e| fname.eq_ignore_ascii_case(e));
            ArchCouplingMetric {
                node_id: n.id.clone(),
                subsystem: n.subsystem.clone(),
                fan_in: fi,
                fan_out: fo,
                instability,
                is_hub: fi >= ARCH_HUB_FAN_IN_THRESHOLD,
                is_god_module: fo >= ARCH_GOD_MODULE_FAN_OUT_THRESHOLD,
                is_orphan: fi == 0 && fo == 0 && !is_entry,
            }
        })
        .collect();
    metrics.sort_by(|a, b| {
        (b.fan_in + b.fan_out)
            .cmp(&(a.fan_in + a.fan_out))
            .then_with(|| a.node_id.cmp(&b.node_id))
    });
    metrics
}

fn collect_diagnosis_issues(
    cycles: &[ArchCycleGroup],
    subsystem_cycles: &[ArchCycleGroup],
    metrics: &[ArchCouplingMetric],
) -> Vec<ArchDiagnosisIssue> {
    let mut issues = Vec::new();
    for cyc in subsystem_cycles {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::CircularDependency,
            severity: ArchIssueSeverity::Critical,
            subject: cyc.nodes.join(" <-> "),
            detail: format!(
                "Cross-subsystem circular dependency across {} subsystems ({} edges)",
                cyc.nodes.len(),
                cyc.edge_count
            ),
            evidence_files: cyc.nodes.clone(),
        });
    }
    for cyc in cycles.iter().take(12) {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::CircularDependency,
            severity: ArchIssueSeverity::Warning,
            subject: cyc.nodes.join(" <-> "),
            detail: format!(
                "Module-level circular dependency across {} files ({} internal edges)",
                cyc.nodes.len(),
                cyc.edge_count
            ),
            evidence_files: cyc.nodes.clone(),
        });
    }
    for m in metrics.iter().filter(|m| m.is_god_module).take(10) {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::GodModule,
            severity: ArchIssueSeverity::Warning,
            subject: m.node_id.clone(),
            detail: format!(
                "High efferent coupling: fan_out={} (threshold {}), fan_in={}, instability={:.2}",
                m.fan_out, ARCH_GOD_MODULE_FAN_OUT_THRESHOLD, m.fan_in, m.instability
            ),
            evidence_files: vec![m.node_id.clone()],
        });
    }
    for m in metrics
        .iter()
        .filter(|m| m.is_hub && m.instability >= ARCH_INSTABILITY_HIGH_THRESHOLD)
        .take(8)
    {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::HighInstabilityCore,
            severity: ArchIssueSeverity::Warning,
            subject: m.node_id.clone(),
            detail: format!(
                "Depended-on hub (`fan_in={}`) has high instability ({:.2} >= {:.2}); violates Stable Dependencies Principle",
                m.fan_in, m.instability, ARCH_INSTABILITY_HIGH_THRESHOLD
            ),
            evidence_files: vec![m.node_id.clone()],
        });
    }
    let orphans: Vec<String> = metrics
        .iter()
        .filter(|m| m.is_orphan)
        .take(12)
        .map(|m| m.node_id.clone())
        .collect();
    if !orphans.is_empty() {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::OrphanModule,
            severity: ArchIssueSeverity::Info,
            subject: format!("{} unreferenced module(s)", orphans.len()),
            detail: format!(
                "Modules with 0 internal inbound and 0 outbound workspace edges: {}",
                orphans.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            ),
            evidence_files: orphans,
        });
    }
    issues
}

fn detect_brain_boundary_drift(
    root: &Path,
    subsystems: &[ArchSubsystemSummary],
    issues: &mut Vec<ArchDiagnosisIssue>,
) {
    let Ok(arch_doc) = zenko_memory::brain::read_brain_root_slot(root, BrainRootSlot::Architecture) else {
        return;
    };
    let low_doc = arch_doc.to_ascii_lowercase();
    let undocumented: Vec<String> = subsystems
        .iter()
        .filter(|s| s.file_count >= 3)
        .filter(|s| !low_doc.contains(&s.name.to_ascii_lowercase()))
        .map(|s| s.name.clone())
        .collect();
    if !undocumented.is_empty() {
        issues.push(ArchDiagnosisIssue {
            kind: ArchIssueKind::BoundaryDrift,
            severity: ArchIssueSeverity::Info,
            subject: format!("{} undocumented subsystem(s)", undocumented.len()),
            detail: format!(
                "Active subsystems absent from `brain/architecture.md`: {} — run `arch_map(action=\"sync_brain\")` to refresh.",
                undocumented.join(", ")
            ),
            evidence_files: vec!["brain/architecture.md".into()],
        });
    }
}

fn compute_health_score(issues: &[ArchDiagnosisIssue], total_nodes: usize) -> u8 {
    if total_nodes == 0 {
        return 100;
    }
    let mut penalty: i32 = 0;
    for issue in issues {
        let delta = match (issue.kind, issue.severity) {
            (ArchIssueKind::CircularDependency, ArchIssueSeverity::Critical) => 18,
            (ArchIssueKind::CircularDependency, _) => 8,
            (ArchIssueKind::HighInstabilityCore, _) => 6,
            (ArchIssueKind::GodModule, _) => 4,
            (ArchIssueKind::BoundaryDrift, _) => 4,
            (ArchIssueKind::OrphanModule, _) => 2,
        };
        penalty += delta;
    }
    (100 - penalty.min(85)).clamp(15, 100) as u8
}
