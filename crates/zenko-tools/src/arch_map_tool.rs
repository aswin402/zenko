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
            description: "Native pure-Rust multi-language architecture intelligence & Archify diagram compiler (Rust, TypeScript/JS, Python, Go — zero regex, zero Node.js): `analyze` builds live dependency graph, Tarjan SCC circular dependencies, Robert C. Martin coupling hotspots & boundary drift; `diff_impact` computes git-diff transitive blast radius; `sync_brain` grounds `brain/architecture.md` & `brain/stack.md`; `validate` checks any `DiagramIr` (or auto-compiled codebase IR) against all 4 Archify gates (schema, zero-overlap geometry, on-disk `file:line` evidence, visual quality) with repair hints; `render` delivers a standalone interactive 60/30/10 HTML/SVG diagram to `hub:artifacts/diagrams/<slug>.html` plus a Mermaid summary.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ARCH_MAP_ACTIONS,
                        "description": "Operation: `analyze`, `diff_impact`, `sync_brain`, `validate`, or `render`"
                    },
                    "scope": {
                        "type": "string",
                        "description": "Optional workspace-relative subdirectory to restrict scanning (e.g. `crates/` or `webui/src`)"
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

        let _ = std::fs::remove_dir_all(root);
    }
}
