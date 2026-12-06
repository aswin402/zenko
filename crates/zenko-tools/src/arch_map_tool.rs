//! Deferred `arch_map` Tool — Native Rust Multi-Language Architecture Graph,
//! Cycle/Coupling Diagnosis, Git-Diff Blast Radius & Project Brain Sync.

use crate::arch_graph::{
    analyze_workspace_architecture, compute_diff_impact, render_architecture_brain_markdown,
    render_diagnosis_summary, render_stack_brain_markdown,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ARCH_GRAPH_DEFAULT_MAX_FILES, ARCH_GRAPH_MAX_FILES, ARCH_MAP_ACTIONS, ArchMapAction,
    BrainRootSlot, BrainScope, Result, RiskLevel, SecretVault, TOOL_ARCH_MAP, Tool,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZenkoError,
    is_arch_map_args_mutating,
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
        ToolSpec {
            name: TOOL_ARCH_MAP.into(),
            description: "Native pure-Rust multi-language architecture intelligence (Rust, TypeScript/JS, Python, Go — zero regex): `analyze` builds the live dependency graph, Tarjan SCC circular dependency report, Robert C. Martin coupling/instability hotspots, and Project Brain boundary drift score; `diff_impact` computes transitive upstream blast radius for git changes; `sync_brain` refreshes `brain/architecture.md` and `brain/stack.md` from verified ground truth.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ARCH_MAP_ACTIONS,
                        "description": "Operation: `analyze` (dependency graph & diagnosis), `diff_impact` (git blast radius), or `sync_brain` (ground `brain/architecture.md` & `brain/stack.md`)"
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
                    "dry_run": {
                        "type": "boolean",
                        "description": "When true on `sync_brain`, previews rendered `architecture.md` and `stack.md` without writing to disk"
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
        assert!(!is_arch_map_args_mutating(
            &json!({"action": "sync_brain", "dry_run": true})
        ));
        assert!(is_arch_map_args_mutating(&json!({"action": "sync_brain"})));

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

        let _ = std::fs::remove_dir_all(root);
    }
}
