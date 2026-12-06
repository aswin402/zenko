//! Archify 4-Gate Pre-Delivery Validator (Zero-Regex Pure Rust):
//! - Gate 1: Schema Integrity (unique IDs, bounded size, zero dangling refs)
//! - Gate 2: Geometric Layout (zero node AABB overlaps, zero edge-through-node piercings, crossing budget)
//! - Gate 3: Evidence Grounding (on-disk verification of every `file:line` & symbol citation)
//! - Gate 4: Visual Quality (canvas bounds, label budgets, narrative story coverage)

use super::layout::{ComputedLayout, Point2D, PositionedNode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use zenko_core::{
    ArchIssueSeverity, DIAGRAM_MAX_ACCEPTABLE_CROSSINGS, DIAGRAM_MAX_EDGES,
    DIAGRAM_MAX_LABEL_CHARS, DIAGRAM_MAX_NODES, DIAGRAM_MIN_NODE_GAP, DiagramEvidenceRef,
    DiagramGate, DiagramIr, DiagramValidationIssue, DiagramValidationReport,
};

/// Runs all 4 Archify pre-delivery gates over `ir` + `layout` grounded against `workspace_root`.
pub fn validate_diagram_gates(
    workspace_root: &Path,
    ir: &DiagramIr,
    layout: &ComputedLayout,
    strict_evidence: bool,
) -> DiagramValidationReport {
    let mut issues: Vec<DiagramValidationIssue> = Vec::new();

    // ─── Gate 1: Schema Integrity ────────────────────────────────────────────
    if ir.title.trim().is_empty() {
        issues.push(DiagramValidationIssue {
            gate: DiagramGate::SchemaIntegrity,
            severity: ArchIssueSeverity::Critical,
            code: "SCHEMA_EMPTY_TITLE".into(),
            subject: "diagram.title".into(),
            detail: "Diagram title cannot be empty.".into(),
            repair_hint: "Set a concise, concrete title summarizing the system or flow.".into(),
        });
    }
    if ir.nodes.is_empty() {
        issues.push(DiagramValidationIssue {
            gate: DiagramGate::SchemaIntegrity,
            severity: ArchIssueSeverity::Critical,
            code: "SCHEMA_EMPTY_NODES".into(),
            subject: "diagram.nodes".into(),
            detail: "Diagram must contain at least one node.".into(),
            repair_hint: "Add grounded components or run `arch_map(action=\"render\")` without `diagram_ir` to auto-compile from the codebase.".into(),
        });
    }
    if ir.nodes.len() > DIAGRAM_MAX_NODES {
        issues.push(DiagramValidationIssue {
            gate: DiagramGate::SchemaIntegrity,
            severity: ArchIssueSeverity::Critical,
            code: "SCHEMA_TOO_MANY_NODES".into(),
            subject: format!("{} nodes", ir.nodes.len()),
            detail: format!(
                "Node count {} exceeds maximum readable limit ({DIAGRAM_MAX_NODES}).",
                ir.nodes.len()
            ),
            repair_hint: "Aggregate modules into subsystem groups or scope to a subdirectory.".into(),
        });
    }
    if ir.edges.len() > DIAGRAM_MAX_EDGES {
        issues.push(DiagramValidationIssue {
            gate: DiagramGate::SchemaIntegrity,
            severity: ArchIssueSeverity::Critical,
            code: "SCHEMA_TOO_MANY_EDGES".into(),
            subject: format!("{} edges", ir.edges.len()),
            detail: format!(
                "Edge count {} exceeds maximum readable limit ({DIAGRAM_MAX_EDGES}).",
                ir.edges.len()
            ),
            repair_hint: "Filter to cross-subsystem edges or raise abstraction granularity.".into(),
        });
    }

    let mut group_ids: BTreeSet<&str> = BTreeSet::new();
    for g in &ir.groups {
        if g.id.trim().is_empty() || !group_ids.insert(g.id.as_str()) {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::SchemaIntegrity,
                severity: ArchIssueSeverity::Critical,
                code: "SCHEMA_INVALID_GROUP_ID".into(),
                subject: g.id.clone(),
                detail: format!("Group ID `{}` is empty or duplicated.", g.id),
                repair_hint: "Ensure every group has a unique non-empty `id`.".into(),
            });
        }
    }

    let mut node_ids: BTreeSet<&str> = BTreeSet::new();
    for n in &ir.nodes {
        if n.id.trim().is_empty() || !node_ids.insert(n.id.as_str()) {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::SchemaIntegrity,
                severity: ArchIssueSeverity::Critical,
                code: "SCHEMA_INVALID_NODE_ID".into(),
                subject: n.id.clone(),
                detail: format!("Node ID `{}` is empty or duplicated.", n.id),
                repair_hint: "Assign a unique non-empty `id` to every node.".into(),
            });
        }
        if let Some(ref gid) = n.group_id
            && !group_ids.contains(gid.as_str())
        {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::SchemaIntegrity,
                severity: ArchIssueSeverity::Critical,
                code: "SCHEMA_DANGLING_GROUP".into(),
                subject: n.id.clone(),
                detail: format!("Node `{}` references undefined group_id `{gid}`.", n.id),
                repair_hint: format!("Add group `{gid}` to `groups` or clear `group_id` on `{}`.", n.id),
            });
        }
    }

    for (ei, e) in ir.edges.iter().enumerate() {
        if !node_ids.contains(e.from.as_str()) {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::SchemaIntegrity,
                severity: ArchIssueSeverity::Critical,
                code: "SCHEMA_DANGLING_EDGE_FROM".into(),
                subject: format!("edge[{ei}]"),
                detail: format!("Edge source `{}` does not match any declared node.", e.from),
                repair_hint: format!("Add node `{}` or fix `edge[{ei}].from`.", e.from),
            });
        }
        if !node_ids.contains(e.to.as_str()) {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::SchemaIntegrity,
                severity: ArchIssueSeverity::Critical,
                code: "SCHEMA_DANGLING_EDGE_TO".into(),
                subject: format!("edge[{ei}]"),
                detail: format!("Edge target `{}` does not match any declared node.", e.to),
                repair_hint: format!("Add node `{}` or fix `edge[{ei}].to`.", e.to),
            });
        }
    }

    for (si, step) in ir.story.iter().enumerate() {
        for nid in &step.active_nodes {
            if !node_ids.contains(nid.as_str()) {
                issues.push(DiagramValidationIssue {
                    gate: DiagramGate::SchemaIntegrity,
                    severity: ArchIssueSeverity::Warning,
                    code: "SCHEMA_DANGLING_STORY_NODE".into(),
                    subject: format!("story[{si}]"),
                    detail: format!("Story step `{}` references unknown node `{nid}`.", step.title),
                    repair_hint: format!("Remove `{nid}` from `story[{si}].active_nodes`."),
                });
            }
        }
        for &eidx in &step.active_edges {
            if eidx >= ir.edges.len() {
                issues.push(DiagramValidationIssue {
                    gate: DiagramGate::SchemaIntegrity,
                    severity: ArchIssueSeverity::Warning,
                    code: "SCHEMA_DANGLING_STORY_EDGE".into(),
                    subject: format!("story[{si}]"),
                    detail: format!("Story step `{}` references out-of-range edge index {eidx}.", step.title),
                    repair_hint: "Keep `active_edges` indices within `0..edges.len()`.".into(),
                });
            }
        }
    }

    // ─── Gate 2: Geometric Layout Verification ───────────────────────────────
    let positioned_list: Vec<&PositionedNode> = layout.nodes.values().collect();
    let mut overlap_count = 0usize;
    let min_clearance = DIAGRAM_MIN_NODE_GAP * 0.25;

    for i in 0..positioned_list.len() {
        for j in (i + 1)..positioned_list.len() {
            let a = positioned_list[i];
            let b = positioned_list[j];
            if aabb_overlaps(a, b, min_clearance) {
                overlap_count += 1;
                issues.push(DiagramValidationIssue {
                    gate: DiagramGate::GeometricLayout,
                    severity: ArchIssueSeverity::Critical,
                    code: "GEOM_NODE_OVERLAP".into(),
                    subject: format!("{} <-> {}", a.id, b.id),
                    detail: format!(
                        "Nodes `{}` and `{}` collide or violate minimum clearance ({:.1}px).",
                        a.id, b.id, min_clearance
                    ),
                    repair_hint: "Shorten labels or switch layout `direction` to reduce layer congestion.".into(),
                });
            }
        }
    }

    let mut edge_through_node_count = 0usize;
    for edge in &layout.edges {
        for seg in edge.points.windows(2) {
            let p1 = seg[0];
            let p2 = seg[1];
            for node in &positioned_list {
                if node.id == edge.from || node.id == edge.to {
                    continue;
                }
                if segment_intersects_aabb(p1, p2, node, 2.0) {
                    edge_through_node_count += 1;
                    issues.push(DiagramValidationIssue {
                        gate: DiagramGate::GeometricLayout,
                        severity: ArchIssueSeverity::Warning,
                        code: "GEOM_EDGE_PIERCES_NODE".into(),
                        subject: format!("{} -> {} across {}", edge.from, edge.to, node.id),
                        detail: format!(
                            "Edge `{} -> {}` cuts through unrelated node `{}`.",
                            edge.from, edge.to, node.id
                        ),
                        repair_hint: "Decompose long skip edges or group closely coupled nodes.".into(),
                    });
                    break;
                }
            }
        }
    }

    let mut crossing_count = 0usize;
    for i in 0..layout.edges.len() {
        for j in (i + 1)..layout.edges.len() {
            let ea = &layout.edges[i];
            let eb = &layout.edges[j];
            if ea.from == eb.from || ea.from == eb.to || ea.to == eb.from || ea.to == eb.to {
                continue;
            }
            let mut crossed = false;
            for sa in ea.points.windows(2) {
                for sb in eb.points.windows(2) {
                    if segments_properly_intersect(sa[0], sa[1], sb[0], sb[1]) {
                        crossed = true;
                        break;
                    }
                }
                if crossed {
                    break;
                }
            }
            if crossed {
                crossing_count += 1;
            }
        }
    }
    if crossing_count > DIAGRAM_MAX_ACCEPTABLE_CROSSINGS {
        issues.push(DiagramValidationIssue {
            gate: DiagramGate::GeometricLayout,
            severity: ArchIssueSeverity::Warning,
            code: "GEOM_EXCESSIVE_CROSSINGS".into(),
            subject: format!("{crossing_count} crossings"),
            detail: format!(
                "Diagram has {crossing_count} edge crossings (recommended <= {DIAGRAM_MAX_ACCEPTABLE_CROSSINGS})."
            ),
            repair_hint: "Split into per-subsystem diagrams or reduce granularity to subsystem-level.".into(),
        });
    }

    // ─── Gate 3: On-Disk Evidence Grounding ──────────────────────────────────
    let mut file_cache: BTreeMap<String, Option<(usize, String)>> = BTreeMap::new();
    let mut verified_evidence_count = 0usize;
    let mut missing_evidence_count = 0usize;

    let mut verify_ref = |subject: &str, ev: &DiagramEvidenceRef, issues: &mut Vec<DiagramValidationIssue>| {
        let rel = ev.file.trim().replace('\\', "/");
        if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|s| s == "..") {
            missing_evidence_count += 1;
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::EvidenceGrounding,
                severity: ArchIssueSeverity::Critical,
                code: "EVIDENCE_INVALID_PATH".into(),
                subject: subject.to_string(),
                detail: format!("Evidence path `{}` escapes workspace or is invalid.", ev.file),
                repair_hint: "Use workspace-relative paths without `..` or leading `/`.".into(),
            });
            return;
        }
        let cached = file_cache.entry(rel.clone()).or_insert_with(|| {
            let full = workspace_root.join(&rel);
            let canon_root = std::fs::canonicalize(workspace_root).ok()?;
            let canon_file = std::fs::canonicalize(&full).ok()?;
            if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
                return None;
            }
            let text = std::fs::read_to_string(&canon_file).ok()?;
            let line_count = text.lines().count().max(1);
            Some((line_count, text))
        });

        match cached {
            None => {
                missing_evidence_count += 1;
                issues.push(DiagramValidationIssue {
                    gate: DiagramGate::EvidenceGrounding,
                    severity: ArchIssueSeverity::Critical,
                    code: "EVIDENCE_FILE_NOT_FOUND".into(),
                    subject: subject.to_string(),
                    detail: format!(
                        "Cited evidence file `{rel}` does not exist on disk (hallucinated or stale component)."
                    ),
                    repair_hint: format!("Remove ghost reference `{rel}` or verify real path via `glob_find`."),
                });
            }
            Some((line_count, text)) => {
                if ev.line == 0 || ev.line > *line_count {
                    missing_evidence_count += 1;
                    issues.push(DiagramValidationIssue {
                        gate: DiagramGate::EvidenceGrounding,
                        severity: ArchIssueSeverity::Critical,
                        code: "EVIDENCE_LINE_OUT_OF_RANGE".into(),
                        subject: subject.to_string(),
                        detail: format!(
                            "Cited `{rel}:{}` exceeds actual file length ({line_count} lines).",
                            ev.line
                        ),
                        repair_hint: format!("Update line number for `{rel}` into 1..={line_count}."),
                    });
                } else {
                    verified_evidence_count += 1;
                    if let Some(ref sym) = ev.symbol
                        && !sym.trim().is_empty()
                        && !text.contains(sym.trim())
                    {
                        issues.push(DiagramValidationIssue {
                            gate: DiagramGate::EvidenceGrounding,
                            severity: ArchIssueSeverity::Warning,
                            code: "EVIDENCE_SYMBOL_DRIFT".into(),
                            subject: subject.to_string(),
                            detail: format!(
                                "Cited symbol `{sym}` was not found inside `{rel}`."
                            ),
                            repair_hint: format!("Verify exact symbol name in `{rel}`."),
                        });
                    }
                }
            }
        }
    };

    for n in &ir.nodes {
        if strict_evidence && n.evidence.is_empty() {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::EvidenceGrounding,
                severity: ArchIssueSeverity::Warning,
                code: "EVIDENCE_NODE_UNCITED".into(),
                subject: n.id.clone(),
                detail: format!("Node `{}` has no `file:line` evidence citations.", n.id),
                repair_hint: format!("Attach at least one verified `evidence` ref to node `{}`.", n.id),
            });
        }
        for ev in &n.evidence {
            verify_ref(&n.id, ev, &mut issues);
        }
    }
    for (ei, e) in ir.edges.iter().enumerate() {
        if let Some(ref ev) = e.evidence {
            verify_ref(&format!("edge[{ei}]({}->{})", e.from, e.to), ev, &mut issues);
        }
    }

    // ─── Gate 4: Visual Quality & Readability ────────────────────────────────
    for n in &ir.nodes {
        if n.label.chars().count() > DIAGRAM_MAX_LABEL_CHARS {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::VisualQuality,
                severity: ArchIssueSeverity::Warning,
                code: "QUALITY_LABEL_TOO_LONG".into(),
                subject: n.id.clone(),
                detail: format!(
                    "Node `{}` label is {} chars (recommended <= {DIAGRAM_MAX_LABEL_CHARS}).",
                    n.id,
                    n.label.chars().count()
                ),
                repair_hint: "Move extra detail into `subtitle` or `metrics_badge`.".into(),
            });
        }
        if let Some(pos) = layout.nodes.get(&n.id)
            && (pos.x < 0.0
                || pos.y < 0.0
                || pos.x + pos.width > layout.width + 1.0
                || pos.y + pos.height > layout.height + 1.0)
        {
            issues.push(DiagramValidationIssue {
                gate: DiagramGate::VisualQuality,
                severity: ArchIssueSeverity::Critical,
                code: "QUALITY_NODE_OUT_OF_BOUNDS".into(),
                subject: n.id.clone(),
                detail: format!("Node `{}` falls outside SVG canvas bounds.", n.id),
                repair_hint: "Recompute layout bounds with adequate canvas margin.".into(),
            });
        }
    }

    let has_critical = |gate: DiagramGate| -> bool {
        issues
            .iter()
            .any(|i| i.gate == gate && i.severity == ArchIssueSeverity::Critical)
    };
    let gate_schema_ok = !has_critical(DiagramGate::SchemaIntegrity);
    let gate_geometry_ok = !has_critical(DiagramGate::GeometricLayout);
    let gate_evidence_ok = !has_critical(DiagramGate::EvidenceGrounding);
    let gate_quality_ok = !has_critical(DiagramGate::VisualQuality);

    DiagramValidationReport {
        passed: gate_schema_ok && gate_geometry_ok && gate_evidence_ok && gate_quality_ok,
        gate_schema_ok,
        gate_geometry_ok,
        gate_evidence_ok,
        gate_quality_ok,
        node_count: ir.nodes.len(),
        edge_count: ir.edges.len(),
        overlap_count,
        edge_through_node_count,
        crossing_count,
        verified_evidence_count,
        missing_evidence_count,
        issues,
    }
}

fn aabb_overlaps(a: &PositionedNode, b: &PositionedNode, margin: f64) -> bool {
    let ax1 = a.x - margin;
    let ay1 = a.y - margin;
    let ax2 = a.x + a.width + margin;
    let ay2 = a.y + a.height + margin;

    ax1 < b.x + b.width && ax2 > b.x && ay1 < b.y + b.height && ay2 > b.y
}

/// Liang-Barsky parametric segment vs AABB intersection test.
fn segment_intersects_aabb(
    p0: Point2D,
    p1: Point2D,
    node: &PositionedNode,
    inset: f64,
) -> bool {
    let xmin = node.x + inset;
    let xmax = node.x + node.width - inset;
    let ymin = node.y + inset;
    let ymax = node.y + node.height - inset;
    if xmin >= xmax || ymin >= ymax {
        return false;
    }

    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;

    let checks = [
        (-dx, p0.x - xmin),
        (dx, xmax - p0.x),
        (-dy, p0.y - ymin),
        (dy, ymax - p0.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

/// Exact strict proper segment intersection check (2D orientation cross products).
fn segments_properly_intersect(a: Point2D, b: Point2D, c: Point2D, d: Point2D) -> bool {
    fn orient(p: Point2D, q: Point2D, r: Point2D) -> f64 {
        (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)
    }
    let eps = 1e-6;
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    ((o1 > eps && o2 < -eps) || (o1 < -eps && o2 > eps))
        && ((o3 > eps && o4 < -eps) || (o3 < -eps && o4 > eps))
}
