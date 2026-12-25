//! Deferred `arch_map` Tool — Native Rust Multi-Language Architecture Graph,
//! Cycle/Coupling Diagnosis, Git-Diff Blast Radius & Project Brain Sync.

use crate::arch_graph::{
    analyze_workspace_architecture, compute_diff_impact, render_architecture_brain_markdown,
    render_diagnosis_summary, render_stack_brain_markdown,
};
use crate::archify::{
    compile_architecture_ir_from_report, render_diagram_artifact, sanitize_diagram_slug,
    validate_diagram,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ARCH_GRAPH_DEFAULT_MAX_FILES, ARCH_GRAPH_MAX_FILES, ARCH_MAP_ACTIONS, ArchMapAction,
    BrainRootSlot, BrainScope, DiagramIr, DiagramKind, DiagramLayoutDirection, Result, RiskLevel,
    SecretVault, THEME_FAMILIES, TOOL_ARCH_MAP, Tool, ToolConcurrency, ToolContext, ToolExposure,
    ToolOutput, ToolSet, ToolSpec, ZenkoError, is_arch_map_args_mutating,
};
use zenko_memory::brain::update_brain_root_slot_scoped;

pub struct ArchMapTool {
    vault: Option<Arc<SecretVault>>,
}

impl ArchMapTool {
    pub fn new() -> Self {
        Self { vault: None }
    }

    pub fn with_vault(mut self, vault: Arc<SecretVault>) -> Self {
        self.vault = Some(vault);
        self
    }

    fn known_secrets(&self) -> Vec<String> {
        self.vault
            .as_ref()
            .map(|v| v.all_values())
            .unwrap_or_default()
    }
}

impl Default for ArchMapTool {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_scope_subpath(raw: Option<&str>) -> Result<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty() && *s != ".") else {
        return Ok(None);
    };
    let clean = s.replace('\\', "/").trim_matches('/').to_string();
    if clean.split('/').any(|seg| seg == "..") || clean.starts_with('/') {
        return Err(ZenkoError::PolicyDenied(format!(
            "arch_map `scope` (`{s}`) cannot escape workspace root"
        )));
    }
    Ok(Some(clean))
}

#[async_trait]
impl Tool for ArchMapTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CodeIntel
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_arch_map_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        let diagram_kinds: Vec<&str> = DiagramKind::ALL.iter().map(|k| k.as_str()).collect();
        let themes: Vec<&str> = THEME_FAMILIES.iter().map(|t| t.id).collect();
        ToolSpec {
            name: TOOL_ARCH_MAP.into(),
            description: "Multi-language architecture & dependency diagram compiler (Rust, TypeScript, Python, Go): `analyze` module dependency graphs, circular SCCs, and coupling hotspots; `repo_map` ranked codebase orientation; `diff_impact` blast radius; `sync_brain` architecture notes; `validate`/`render` interactive HTML/SVG diagrams.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ARCH_MAP_ACTIONS,
                        "description": "Operation: `analyze`, `repo_map`, `diff_impact`, `sync_brain`, `validate`, or `render`"
                    },
                    "scope": {
                        "type": "string",
                        "description": "Optional workspace-relative subdirectory to restrict scanning (e.g. `crates/` or `webui/src`)"
                    },
                    "focus_files": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional workspace-relative paths to personalize PageRank ranking in `repo_map`"
                    },
                    "token_budget": {
                        "type": "integer",
                        "description": format!(
                            "Target token budget for `repo_map` symbol packing (default {}, max {})",
                            zenko_core::REPO_MAP_DEFAULT_TOKEN_BUDGET,
                            zenko_core::REPO_MAP_MAX_TOKEN_BUDGET
                        )
                    },
                    "base_ref": {
                        "type": "string",
                        "description": "Git base ref for `diff_impact` (default `HEAD` for working tree + staged + untracked; or e.g. `main`, `HEAD~3`)"
                    },
                    "max_files": {
                        "type": "integer",
                        "description": format!("Maximum source files to scan (default {ARCH_GRAPH_DEFAULT_MAX_FILES}, max {ARCH_GRAPH_MAX_FILES})")
                    },
                    "include_edges": {
                        "type": "boolean",
                        "description": "When true on `analyze`, includes sample cross-subsystem import edges with file:line citations"
                    },
                    "granularity": {
                        "type": "string",
                        "enum": ["subsystem", "module"],
                        "description": "Auto-compiled IR granularity for `validate`/`render` when `diagram_ir` is omitted (default `subsystem`)"
                    },
                    "title": {
                        "type": "string",
                        "description": "Optional diagram title override when auto-compiling from the codebase"
                    },
                    "kind": {
                        "type": "string",
                        "enum": diagram_kinds,
                        "description": "Diagram family override (`architecture`, `workflow`, `sequence`, `data_flow`, `lifecycle`, `erd`, `class`, `tree`, `timeline`, `waterfall`)"
                    },
                    "direction": {
                        "type": "string",
                        "enum": ["top_down", "left_right"],
                        "description": "Layout direction for layered diagrams (`top_down` default or `left_right`)"
                    },
                    "slug": {
                        "type": "string",
                        "description": "Artifact filename slug for `render` (writes `hub:artifacts/diagrams/<slug>.html`)"
                    },
                    "theme": {
                        "type": "string",
                        "enum": themes,
                        "description": "Optional Zenko 60/30/10 theme family ID (default `zenko_vermilion`)"
                    },
                    "diagram_ir": {
                        "type": "object",
                        "description": "Optional custom typed `DiagramIr` JSON (`{title, kind, direction, groups, nodes, edges, story}`) with verified `file:line` evidence refs. Omit to auto-compile directly from the live workspace dependency graph."
                    },
                    "strict_evidence": {
                        "type": "boolean",
                        "description": "When true on `validate`/`render`, warns on nodes missing `file:line` evidence citations (default true for auto-compiled diagrams)"
                    },
                    "dry_run": {
                        "type": "boolean",
                        "description": "When true on `sync_brain` or `render`, previews output without writing to disk"
                    }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("`arch_map` requires `action`".into()))?;
        let Some(action) = ArchMapAction::parse(raw_action) else {
            return Ok(ToolOutput::err(format!(
                "Unknown `arch_map` action `{raw_action}`. Valid actions: {}.",
                ARCH_MAP_ACTIONS.join(", ")
            )));
        };
        let scope = sanitize_scope_subpath(args.get("scope").and_then(Value::as_str))?;
        let max_files = args
            .get("max_files")
            .and_then(Value::as_u64)
            .unwrap_or(ARCH_GRAPH_DEFAULT_MAX_FILES as u64) as usize;

        match action {
            ArchMapAction::Analyze => {
                let include_edges = args
                    .get("include_edges")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ws = ctx.workspace_dir.clone();
                let report = tokio::task::spawn_blocking(move || {
                    analyze_workspace_architecture(&ws, scope.as_deref(), max_files)
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("arch_map analyze task failed: {e}")))??;
                let summary = render_diagnosis_summary(&report, include_edges);
                Ok(ToolOutput {
                    content: summary,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            ArchMapAction::RepoMap => {
                let focus_files: Vec<String> = args
                    .get("focus_files")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().trim_start_matches("./").to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let token_budget = args
                    .get("token_budget")
                    .and_then(Value::as_u64)
                    .map(|v| (v as usize).clamp(300, zenko_core::REPO_MAP_MAX_TOKEN_BUDGET))
                    .unwrap_or(zenko_core::REPO_MAP_DEFAULT_TOKEN_BUDGET);
                let ws = ctx.workspace_dir.clone();
                let (rendered, included_files, total_nodes) =
                    tokio::task::spawn_blocking(move || {
                        build_pagerank_repo_map(
                            &ws,
                            scope.as_deref(),
                            max_files,
                            &focus_files,
                            token_budget,
                        )
                    })
                    .await
                    .map_err(|e| ZenkoError::Tool(format!("arch_map repo_map task failed: {e}")))??;
                Ok(ToolOutput {
                    content: rendered,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "action": "repo_map",
                        "included_files": included_files,
                        "total_graph_nodes": total_nodes,
                        "token_budget": token_budget,
                    })),
                })
            }
            ArchMapAction::DiffImpact => {
                let base_ref = args
                    .get("base_ref")
                    .and_then(Value::as_str)
                    .unwrap_or("HEAD")
                    .to_string();
                let ws = ctx.workspace_dir.clone();
                let impact = tokio::task::spawn_blocking(move || {
                    compute_diff_impact(&ws, &base_ref, scope.as_deref(), max_files)
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("arch_map diff_impact task failed: {e}")))??;
                let mut out = format!(
                    "# Architecture Diff Impact (`{}` | risk={} | blast_radius={:.1}%)\nChanged files: {} ({} tracked nodes) | Direct dependents: {} | Transitive blast radius: {} | Affected subsystems ({}): {}\n",
                    impact.base_ref,
                    impact.risk_level,
                    impact.blast_radius_pct,
                    impact.changed_files.len(),
                    impact.changed_nodes.len(),
                    impact.direct_dependents.len(),
                    impact.transitive_blast_radius.len(),
                    impact.affected_subsystems.len(),
                    if impact.affected_subsystems.is_empty() {
                        "none".into()
                    } else {
                        impact.affected_subsystems.join(", ")
                    }
                );
                if !impact.direct_dependents.is_empty() {
                    out.push_str("\n## Direct Dependents\n");
                    for d in impact.direct_dependents.iter().take(20) {
                        out.push_str(&format!("- `{d}`\n"));
                    }
                }
                if !impact.touching_cycles.is_empty() {
                    out.push_str("\n## Cycles Touched by Diff\n");
                    for c in &impact.touching_cycles {
                        out.push_str(&format!("- {}\n", c.nodes.join(" <-> ")));
                    }
                }
                let cai = &impact.cross_artifact_impact;
                if !cai.brain_pages.is_empty()
                    || !cai.okf_concepts.is_empty()
                    || !cai.skills.is_empty()
                {
                    out.push_str("\n## Cross-Artifact Blast Radius\n");
                    if !cai.brain_pages.is_empty() {
                        out.push_str(&format!(
                            "- Brain pages ({}): {}\n",
                            cai.brain_pages.len(),
                            cai.brain_pages.join(", ")
                        ));
                    }
                    if !cai.okf_concepts.is_empty() {
                        out.push_str(&format!(
                            "- OKF concepts ({}): {}\n",
                            cai.okf_concepts.len(),
                            cai.okf_concepts.join(", ")
                        ));
                    }
                    if !cai.skills.is_empty() {
                        out.push_str(&format!(
                            "- Skills ({}): {}\n",
                            cai.skills.len(),
                            cai.skills.join(", ")
                        ));
                    }
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&impact).ok(),
                })
            }
            ArchMapAction::SyncBrain => {
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ws = ctx.workspace_dir.clone();
                let hub = ctx.hub_dir.clone();
                let secrets = self.known_secrets();
                let (report, arch_md, stack_md) = tokio::task::spawn_blocking(move || {
                    let rep = analyze_workspace_architecture(&ws, scope.as_deref(), max_files)?;
                    let a_md = render_architecture_brain_markdown(&rep);
                    let s_md = render_stack_brain_markdown(&rep);
                    if !dry_run {
                        let _ = update_brain_root_slot_scoped(
                            &ws,
                            &hub,
                            BrainScope::Workspace,
                            BrainRootSlot::Architecture,
                            &a_md,
                            &secrets,
                        )?;
                        let _ = update_brain_root_slot_scoped(
                            &ws,
                            &hub,
                            BrainScope::Workspace,
                            BrainRootSlot::Stack,
                            &s_md,
                            &secrets,
                        )?;
                    }
                    Ok::<_, ZenkoError>((rep, a_md, s_md))
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("arch_map sync_brain task failed: {e}")))??;
                let verb = match dry_run {
                    true => "Dry-run synthesized",
                    false => "Synchronized",
                };
                Ok(ToolOutput {
                    content: format!(
                        "{verb} `brain/architecture.md` & `brain/stack.md` from {} scanned files ({} subsystems, health {}/100).\n\n{}",
                        report.files_scanned,
                        report.subsystems.len(),
                        report.health_score,
                        arch_md
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "dry_run": dry_run,
                        "files_scanned": report.files_scanned,
                        "subsystems": report.subsystems.len(),
                        "health_score": report.health_score,
                        "architecture_bytes": arch_md.len(),
                        "stack_bytes": stack_md.len(),
                    })),
                })
            }
            ArchMapAction::Validate | ArchMapAction::Render => {
                let is_render = action == ArchMapAction::Render;
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let granularity = args
                    .get("granularity")
                    .and_then(Value::as_str)
                    .unwrap_or("subsystem")
                    .to_string();
                let title_opt = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let kind_override = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(DiagramKind::parse);
                let direction_opt = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .and_then(DiagramLayoutDirection::parse);
                let custom_ir_val = args.get("diagram_ir").cloned();
                let strict_evidence = args
                    .get("strict_evidence")
                    .and_then(Value::as_bool)
                    .unwrap_or(custom_ir_val.is_none());
                let slug_opt = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let theme_opt = args
                    .get("theme")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let ws = ctx.workspace_dir.clone();
                let hub = ctx.hub_dir.clone();

                let ir: DiagramIr = match custom_ir_val {
                    Some(raw_ir) => {
                        let mut parsed: DiagramIr = serde_json::from_value(raw_ir).map_err(|e| {
                            ZenkoError::Tool(format!("invalid `diagram_ir` payload: {e}"))
                        })?;
                        if let Some(k) = kind_override {
                            parsed.kind = k;
                        }
                        if let Some(d) = direction_opt {
                            parsed.direction = d;
                        }
                        parsed
                    }
                    None => {
                        let ws_scan = ws.clone();
                        let scope_scan = scope.clone();
                        let diag = tokio::task::spawn_blocking(move || {
                            analyze_workspace_architecture(&ws_scan, scope_scan.as_deref(), max_files)
                        })
                        .await
                        .map_err(|e| {
                            ZenkoError::Tool(format!("arch_map auto-compile failed: {e}"))
                        })??;
                        let mut compiled = compile_architecture_ir_from_report(
                            &diag,
                            &granularity,
                            title_opt.as_deref(),
                            direction_opt.unwrap_or(DiagramLayoutDirection::TopDown),
                        );
                        if let Some(k) = kind_override {
                            compiled.kind = k;
                        }
                        compiled
                    }
                };

                if !is_render {
                    let ws_val = ws.clone();
                    let (layout, val_rep) = tokio::task::spawn_blocking(move || {
                        validate_diagram(&ws_val, &ir, strict_evidence)
                    })
                    .await
                    .map_err(|e| ZenkoError::Tool(format!("arch_map validate failed: {e}")))?;
                    let status = match val_rep.passed {
                        true => "PASSED (4/4 gates)",
                        false => "FAILED",
                    };
                    let mut out = format!(
                        "# Archify 4-Gate Validation — {status}\nCanvas: {:.0}x{:.0} | Nodes: {} | Edges: {} | Overlaps: {} | Edge-through-node: {} | Crossings: {} | Evidence: {} verified / {} missing\n",
                        layout.width,
                        layout.height,
                        val_rep.node_count,
                        val_rep.edge_count,
                        val_rep.overlap_count,
                        val_rep.edge_through_node_count,
                        val_rep.crossing_count,
                        val_rep.verified_evidence_count,
                        val_rep.missing_evidence_count,
                    );
                    for issue in val_rep.issues.iter().take(12) {
                        out.push_str(&format!(
                            "- [{}|{}] **{}**: {} → *Hint:* {}\n",
                            issue.gate.as_str(),
                            issue.severity.as_str(),
                            issue.subject,
                            issue.detail,
                            issue.repair_hint
                        ));
                    }
                    return Ok(ToolOutput {
                        content: out,
                        is_error: !val_rep.passed,
                        diff: None,
                        metadata: serde_json::to_value(&val_rep).ok(),
                    });
                }

                let slug = slug_opt
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| sanitize_diagram_slug(&ir.title));
                let res = tokio::task::spawn_blocking(move || {
                    render_diagram_artifact(
                        &ws,
                        &hub,
                        &ir,
                        &slug,
                        theme_opt.as_deref(),
                        strict_evidence,
                        dry_run,
                    )
                })
                .await
                .map_err(|e| ZenkoError::Tool(format!("arch_map render task failed: {e}")))??;
                let verb = match res.dry_run {
                    true => "Dry-run compiled",
                    false => "Rendered interactive 60/30/10 diagram",
                };
                Ok(ToolOutput {
                    content: format!(
                        "{verb} `{}` [{}] ({:.0}x{:.0}px, {} bytes) -> `{}`\nGates: 4/4 passed · {} nodes · {} edges · {} crossings · {} verified evidence refs\n\n{}",
                        res.title,
                        res.kind.label(),
                        res.width,
                        res.height,
                        res.bytes_written,
                        res.hub_uri,
                        res.validation.node_count,
                        res.validation.edge_count,
                        res.validation.crossing_count,
                        res.validation.verified_evidence_count,
                        res.mermaid_summary,
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&res).ok(),
                })
            }
        }
    }
}

/// Pure-Rust zero-regex Personalized PageRank Symbol Repository Map (`arch_map(action="repo_map")`):
/// runs 15 deterministic power iterations over the workspace dependency graph (personalizing
/// teleport weights toward `focus_files` when supplied), extracts structural symbol outlines via
/// `outline::extract_outline`, and packs the highest-authority symbols cleanly within `token_budget`.
fn build_pagerank_repo_map(
    ws: &std::path::Path,
    scope: Option<&str>,
    max_files: usize,
    focus_files: &[String],
    token_budget: usize,
) -> Result<(String, usize, usize)> {
    let report = analyze_workspace_architecture(ws, scope, max_files)?;
    let n = report.nodes.len();
    if n == 0 {
        return Ok(("No source files discovered for repo_map.".into(), 0, 0));
    }

    let id_to_idx: std::collections::HashMap<&str, usize> = report
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let mut outbound: Vec<Vec<usize>> = vec![Vec::new(); n];
    for edge in &report.edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) && u != v
        {
            outbound[u].push(v);
        }
    }

    // Personalization vector `p`: boost focus_files 8x when supplied, else uniform + export density.
    let mut personal = vec![0.0_f64; n];
    for (i, node) in report.nodes.iter().enumerate() {
        let is_focus = focus_files.iter().any(|f| {
            node.path == *f || node.path.ends_with(f) || f.ends_with(&node.path)
        });
        let base = 1.0 + (node.exports_count.min(20) as f64) * 0.05;
        personal[i] = match is_focus {
            true => base * 8.0,
            false => base,
        };
    }
    let p_sum: f64 = personal.iter().sum::<f64>().max(1e-9);
    for p in &mut personal {
        *p /= p_sum;
    }

    let damping = 0.85_f64;
    let mut rank = personal.clone();
    for _ in 0..15 {
        let mut next = vec![0.0_f64; n];
        let mut dangling = 0.0_f64;
        for i in 0..n {
            if outbound[i].is_empty() {
                dangling += rank[i];
            } else {
                let share = (damping * rank[i]) / (outbound[i].len() as f64);
                for &dst in &outbound[i] {
                    next[dst] += share;
                }
            }
        }
        for i in 0..n {
            next[i] += (1.0 - damping + damping * dangling) * personal[i];
        }
        rank = next;
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        rank[b]
            .total_cmp(&rank[a])
            .then_with(|| report.nodes[a].path.cmp(&report.nodes[b].path))
    });

    let mut out = String::new();
    let scope_lbl = scope.unwrap_or(".");
    out.push_str(&format!(
        "# PageRank Symbol Repo Map (`{scope_lbl}` · {n} modules · budget {token_budget} tok)\n"
    ));
    let mut used_tokens = out.len().div_ceil(4);
    let mut included_files = 0usize;

    for idx in order {
        if used_tokens + 24 >= token_budget {
            break;
        }
        let node = &report.nodes[idx];
        let full_path = ws.join(&node.path);
        let Ok(raw) = std::fs::read_to_string(&full_path) else {
            continue;
        };
        let outline = crate::outline::extract_outline(&full_path, &raw, 12);
        let mut block = format!(
            "\n## `{}` (pr={:.3} · {} · {} LOC)\n",
            node.path, rank[idx], node.subsystem, node.loc
        );
        if outline.entries.is_empty() {
            block.push_str("  (no top-level symbols extracted)\n");
        } else {
            for ent in outline.entries.iter().take(10) {
                block.push_str(&format!(
                    "  - L{}: [{}] {}\n",
                    ent.line, ent.kind, ent.signature
                ));
            }
        }
        let blk_toks = block.len().div_ceil(4);
        if included_files > 0 && used_tokens + blk_toks > token_budget {
            continue;
        }
        out.push_str(&block);
        used_tokens += blk_toks;
        included_files += 1;
    }

    Ok((out, included_files, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::new_id;

    #[tokio::test]
    async fn arch_map_tool_analyzes_syncs_brain_and_honors_plan_mode_guard() {
        let root = std::env::temp_dir().join(format!("zenko_arch_tool_{}", new_id()));
        let ws = root.join("ws");
        let hub = root.join("hub");
        let data = root.join("data");
        std::fs::create_dir_all(ws.join("src")).expect("ws");
        std::fs::create_dir_all(&hub).expect("hub");
        std::fs::create_dir_all(&data).expect("data");

        std::fs::write(
            ws.join("Cargo.toml"),
            "[package]\nname = \"sample\"\nversion = \"0.1.0\"\n",
        )
        .expect("cargo");
        std::fs::write(ws.join("src/core.rs"), "pub fn ping() -> u8 { 1 }\n").expect("core");
        std::fs::write(
            ws.join("src/lib.rs"),
            "pub mod core;\nuse crate::core::ping;\npub fn run() -> u8 { ping() }\n",
        )
        .expect("lib");

        assert!(!is_arch_map_args_mutating(&json!({"action": "analyze"})));
        assert!(!is_arch_map_args_mutating(&json!({"action": "diff_impact"})));
        assert!(!is_arch_map_args_mutating(&json!({"action": "validate"})));
        assert!(!is_arch_map_args_mutating(
            &json!({"action": "sync_brain", "dry_run": true})
        ));
        assert!(!is_arch_map_args_mutating(
            &json!({"action": "render", "dry_run": true})
        ));
        assert!(is_arch_map_args_mutating(&json!({"action": "sync_brain"})));
        assert!(is_arch_map_args_mutating(&json!({"action": "render"})));

        let ctx = ToolContext {
            session_id: "sess_arch".into(),
            workspace_dir: ws.clone(),
            hub_dir: hub.clone(),
            data_dir: data.clone(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 30,
            max_output_bytes: 65_536,
            headless_no_wait: true,
            demote_bg: Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        };
        let tool = ArchMapTool::new();
        let analyze_out = tool
            .execute(
                &ctx,
                json!({"action": "analyze", "include_edges": true}),
                CancellationToken::new(),
            )
            .await
            .expect("analyze");
        assert!(!analyze_out.is_error);
        assert!(analyze_out.content.contains("Health"));

        let sync_out = tool
            .execute(
                &ctx,
                json!({"action": "sync_brain"}),
                CancellationToken::new(),
            )
            .await
            .expect("sync_brain");
        assert!(!sync_out.is_error);
        assert!(
            zenko_memory::brain::read_brain_root_slot(&ws, BrainRootSlot::Architecture)
                .expect("architecture.md")
                .contains("Architecture Topology")
        );
        assert!(
            zenko_memory::brain::read_brain_root_slot(&ws, BrainRootSlot::Stack)
                .expect("stack.md")
                .contains("rust")
        );

        let val_out = tool
            .execute(
                &ctx,
                json!({"action": "validate", "granularity": "module"}),
                CancellationToken::new(),
            )
            .await
            .expect("validate");
        assert!(!val_out.is_error);
        assert!(val_out.content.contains("PASSED (4/4 gates)"));

        let render_out = tool
            .execute(
                &ctx,
                json!({"action": "render", "slug": "sample-arch", "granularity": "module"}),
                CancellationToken::new(),
            )
            .await
            .expect("render");
        assert!(!render_out.is_error);
        assert!(render_out.content.contains("hub:artifacts/diagrams/sample-arch.html"));
        assert!(hub.join("artifacts/diagrams/sample-arch.html").is_file());

        let rm_out = tool
            .execute(
                &ctx,
                json!({"action": "repo_map", "token_budget": 1000}),
                CancellationToken::new(),
            )
            .await
            .expect("repo_map");
        assert!(!rm_out.is_error);
        assert!(rm_out.content.contains("PageRank Symbol Repo Map"));
        assert!(rm_out.content.contains("src/core.rs"));

        let _ = std::fs::remove_dir_all(root);
    }
}
