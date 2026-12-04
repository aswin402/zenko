//! Zero-LLM Agent Workflow Memory (AWM) Trajectory Miner.
//!
//! Pure Rust, zero regex, zero `.unwrap()` in production paths, zero `/commands`:
//! Observes recurring verified multi-stage tool trajectories (`recon -> edit -> passing verify`)
//! across distinct sessions. Once the same safe verification trajectory recurs across
//! `WORKFLOW_MINER_MIN_SESSIONS` sessions, deterministically drafts a Kahn-validated
//! `WorkflowStatus::Draft` DAG workflow in `<workspace>/.zenko/workflows/` (never auto-activated
//! without operator approval) and links `DerivedFrom` provenance edges to source sessions.

use crate::policy::evaluate_verify_command_safety;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CONTEXT_URI_SCHEME, ContextRelationKind, MUTATING_FILE_TOOLS, PolicyConfig, READ_ONLY_TOOLS,
    SkillAuthor, TOOL_BATCH_TOOLS, TOOL_CODE_REFACTOR, TOOL_INVOKE_TOOL, TOOL_SHELL_EXEC,
    TOOL_TOOL_SEARCH, TOOL_WORKFLOW, WORKFLOW_MINER_MAX_TOOL_SUBSET, WORKFLOW_MINER_MIN_SESSIONS,
    WorkflowSource, WorkflowSpec, WorkflowStage, WorkflowStageKind, WorkflowStatus,
};
use zenko_memory::{
    SqliteStore, get_workflow, project_scope_for_workspace, sanitize_workflow_slug, save_workflow,
};

#[derive(Debug, Clone, Default)]
pub struct TurnWorkflowTrace {
    pub has_recon: bool,
    pub has_mutation: bool,
    pub observed_tools: BTreeSet<String>,
    pub passing_verify_argv: Option<Vec<String>>,
}

/// Deterministic quote-aware argv tokenizer that rejects shell metacharacters (`|`, `&`, `;`,
/// `>`, `<`, `` ` ``, `$`, `(`, `)`) so mined verification commands stay strictly argv-only.
pub fn split_simple_safe_argv(cmd: &str) -> Option<Vec<String>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Quote {
        None,
        Single,
        Double,
    }
    let trimmed = cmd.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return None;
    }
    let mut quote = Quote::None;
    let mut current = String::new();
    let mut argv: Vec<String> = Vec::new();

    for ch in trimmed.chars() {
        match (quote, ch) {
            (Quote::None, '\'' ) => quote = Quote::Single,
            (Quote::Single, '\'') => quote = Quote::None,
            (Quote::None, '"') => quote = Quote::Double,
            (Quote::Double, '"') => quote = Quote::None,
            (Quote::None, '|' | '&' | ';' | '>' | '<' | '`' | '$' | '(' | ')' | '\n' | '\r') => {
                return None;
            }
            (Quote::Double, '`' | '$') => return None,
            (Quote::None, c) if c.is_ascii_whitespace() => {
                if !current.is_empty() {
                    argv.push(std::mem::take(&mut current));
                }
            }
            (_, c) => current.push(c),
        }
    }
    if quote != Quote::None {
        return None;
    }
    if !current.is_empty() {
        argv.push(current);
    }
    match argv.is_empty() {
        true => None,
        false => Some(argv),
    }
}

impl TurnWorkflowTrace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_tool_outcome(&mut self, tool_name: &str, args: &Value, is_error: bool) {
        if is_error
            || matches!(
                tool_name,
                TOOL_TOOL_SEARCH | TOOL_INVOKE_TOOL | TOOL_BATCH_TOOLS | TOOL_WORKFLOW
            )
        {
            return;
        }
        if READ_ONLY_TOOLS.contains(&tool_name) {
            self.has_recon = true;
        }
        if MUTATING_FILE_TOOLS.contains(&tool_name) || tool_name == TOOL_CODE_REFACTOR {
            self.has_mutation = true;
        }
        if self.observed_tools.len() < WORKFLOW_MINER_MAX_TOOL_SUBSET {
            self.observed_tools.insert(tool_name.to_string());
        }
        if tool_name == TOOL_SHELL_EXEC
            && let Some(cmd) = args.get("command").and_then(Value::as_str)
            && crate::orchestrator::is_verification_command(cmd)
            && let Some(argv) = split_simple_safe_argv(cmd)
        {
            self.passing_verify_argv = Some(argv);
        }
    }
}

/// Records a clean verified turn trajectory and, once observed across `WORKFLOW_MINER_MIN_SESSIONS`
/// distinct sessions, deterministically stages a `WorkflowStatus::Draft` DAG workflow for review.
#[allow(clippy::too_many_arguments)]
pub fn mine_turn_workflow_trajectory(
    store: &SqliteStore,
    policy: &PolicyConfig,
    data_dir: &Path,
    workspace_dir: &Path,
    session_id: &str,
    trace: &TurnWorkflowTrace,
    known_secrets: &[String],
) -> Option<WorkflowSpec> {
    if !trace.has_mutation {
        return None;
    }
    let verify_argv = trace.passing_verify_argv.as_ref()?;
    if evaluate_verify_command_safety(policy, verify_argv).is_err() {
        return None;
    }
    let repo_scope = project_scope_for_workspace(workspace_dir);
    let canonical_cmd = verify_argv.join(" ");
    let signature = format!("{repo_scope}::{canonical_cmd}");
    let label: String = verify_argv
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let mut tool_subset: Vec<String> = trace.observed_tools.iter().cloned().collect();
    if !tool_subset.iter().any(|t| t == TOOL_SHELL_EXEC) {
        tool_subset.push(TOOL_SHELL_EXEC.to_string());
    }

    let rec = store
        .record_workflow_trajectory(
            &signature,
            &repo_scope,
            &label,
            verify_argv,
            &tool_subset,
            session_id,
        )
        .ok()?;
    if rec.promoted_slug.is_some() || rec.sample_sessions.len() < WORKFLOW_MINER_MIN_SESSIONS {
        return None;
    }

    let slug = sanitize_workflow_slug(&format!("auto-{label}")).ok()?;
    if get_workflow(data_dir, workspace_dir, &slug).is_some() {
        let _ = store.mark_workflow_trajectory_promoted(&signature, &slug);
        return None;
    }

    let mut triggers: Vec<String> = vec![label.to_ascii_lowercase(), format!("verify {label}").to_ascii_lowercase()];
    triggers.sort();
    triggers.dedup();

    let draft = WorkflowSpec {
        slug: slug.clone(),
        stable_id: None,
        name: format!("Auto-Mined: {label} Verify Loop"),
        description: format!(
            "Automatically induced from {} verified sessions running `{canonical_cmd}` after workspace edits.",
            rec.sample_sessions.len()
        ),
        triggers,
        status: WorkflowStatus::Draft,
        source: WorkflowSource::Workspace,
        author: SkillAuthor::Dream,
        auto_checkpoint: true,
        rollback_on_failure: false,
        stages: vec![
            WorkflowStage {
                id: "recon".into(),
                title: "Workspace Diff Fan-Out".into(),
                kind: WorkflowStageKind::ParallelFanOut,
                depends_on: Vec::new(),
                command: Vec::new(),
                parallel_commands: vec![
                    vec!["git".into(), "status".into(), "--short".into()],
                    vec!["git".into(), "diff".into(), "--stat".into()],
                ],
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            },
            WorkflowStage {
                id: "implement".into(),
                title: format!("Implement Changes for `{label}`"),
                kind: WorkflowStageKind::AgentLoop,
                depends_on: vec!["recon".into()],
                command: Vec::new(),
                parallel_commands: Vec::new(),
                prompt: Some(format!(
                    "Implement the requested changes cleanly using the scoped repo tools, then ensure `{canonical_cmd}` passes."
                )),
                skill_slug: None,
                allowed_tools: rec.tool_subset.clone(),
                max_iterations: Some(10),
                model_tier: Some(zenko_core::ModelRoutingRole::Lead),
                on_fail_stage: None,
                max_retries: 0,
            },
            WorkflowStage {
                id: "verify".into(),
                title: format!("Deterministic Gate: `{label}`"),
                kind: WorkflowStageKind::VerifyGate,
                depends_on: vec!["implement".into()],
                command: rec.verify_argv.clone(),
                parallel_commands: Vec::new(),
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: Some("implement".into()),
                max_retries: 2,
            },
        ],
        updated_at: None,
    };

    let saved = save_workflow(data_dir, workspace_dir, draft, true, known_secrets).ok()?;
    let _ = store.mark_workflow_trajectory_promoted(&signature, &saved.slug);
    let wf_uri = format!("{CONTEXT_URI_SCHEME}workflows/{}", saved.slug);
    for sid in &rec.sample_sessions {
        let _ = store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}sessions/{sid}"),
            ContextRelationKind::DerivedFrom,
            "Auto-mined AWM draft workflow from repeated verified sessions",
            None,
        );
    }
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn awm_workflow_miner_induces_draft_after_two_distinct_verified_sessions_and_blocks_shell_chains() {
        assert!(split_simple_safe_argv("cargo test && rm -rf /").is_none());
        assert!(split_simple_safe_argv("cargo test | head").is_none());
        assert_eq!(
            split_simple_safe_argv("cargo test -p zenko-core"),
            Some(vec![
                "cargo".into(),
                "test".into(),
                "-p".into(),
                "zenko-core".into()
            ])
        );

        let root = std::env::temp_dir().join(format!("zenko_wf_miner_{}", zenko_core::new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");
        let store = SqliteStore::open(data_dir.join("test.db")).expect("open sqlite");
        let policy = PolicyConfig::default();

        let mut trace = TurnWorkflowTrace::new();
        trace.record_tool_outcome(zenko_core::TOOL_READ_FILE, &json!({ "path": "src/lib.rs" }), false);
        trace.record_tool_outcome(zenko_core::TOOL_HASH_EDIT, &json!({ "path": "src/lib.rs" }), false);
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "cargo test -p zenko-core" }),
            false,
        );

        // Session 1: recorded, not yet promoted (< 2 distinct sessions)
        let s1 = mine_turn_workflow_trajectory(
            &store,
            &policy,
            &data_dir,
            &ws_dir,
            "sess_alpha",
            &trace,
            &[],
        );
        assert!(s1.is_none(), "single session should not promote draft yet");

        // Same session again: still only 1 distinct session
        let s1_dup = mine_turn_workflow_trajectory(
            &store,
            &policy,
            &data_dir,
            &ws_dir,
            "sess_alpha",
            &trace,
            &[],
        );
        assert!(s1_dup.is_none(), "repeat in same session must not trigger promotion");

        // Session 2: promotes clean Draft workflow + links DerivedFrom provenance
        let s2 = mine_turn_workflow_trajectory(
            &store,
            &policy,
            &data_dir,
            &ws_dir,
            "sess_beta",
            &trace,
            &[],
        )
        .expect("second distinct session should mine draft workflow");
        assert_eq!(s2.status, WorkflowStatus::Draft);
        assert_eq!(s2.source, WorkflowSource::Workspace);
        assert_eq!(s2.stages.len(), 3);
        assert_eq!(s2.stages[2].kind, WorkflowStageKind::VerifyGate);
        assert_eq!(
            s2.stages[2].command,
            vec!["cargo", "test", "-p", "zenko-core"]
        );

        let rels = store
            .list_context_relations_for_uri(&format!("{CONTEXT_URI_SCHEME}workflows/{}", s2.slug), 10)
            .expect("provenance rels");
        assert_eq!(rels.len(), 2, "must link both source sessions: {rels:?}");

        let _ = std::fs::remove_dir_all(root);
    }
}
