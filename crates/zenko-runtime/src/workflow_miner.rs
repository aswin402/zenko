//! Zero-LLM Agent Workflow Memory (AWM) Trajectory Miner & Host Pattern Auto-Enricher.
//!
//! Pure Rust, zero regex, zero `.unwrap()` in production paths, zero `/commands`:
//! 1. Observes recurring verified multi-stage trajectories across distinct sessions:
//!    - `CodeVerifyLoop`: workspace file edits followed by a safe passing verification gate.
//!    - `HostAppRecipe`: `desktop_open` launches with verified companion/IPC control or
//!      directory/intent reuse (global scope so recipes transfer across workspaces).
//!    - `OperationalChain`: recurring non-code multi-tool sequences with at least one
//!      substantive action/synthesis tool (e.g., `zsearch -> web_fetch -> research_vault`).
//! 2. Once a trajectory recurs across `WORKFLOW_MINER_MIN_SESSIONS` distinct sessions,
//!    deterministically drafts a Kahn-validated `WorkflowStatus::Draft` DAG workflow
//!    (never auto-activated without operator approval) and links `DerivedFrom` provenance.
//! 3. Immediately enriches `host_app_patterns.notes` when a turn pairs `desktop_open` with a
//!    verified post-launch control/verification command (dynamically matching the launched app's
//!    registered `companion_clis` or standard desktop control utilities — zero hardcoded app names).

use crate::policy::evaluate_verify_command_safety;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CONTEXT_URI_SCHEME, ContextRelationKind, HOST_APP_CONTROL_BINS,
    HOST_APP_CONTROL_PROBE_SUBCOMMANDS, MUTATING_FILE_TOOLS, ModelRoutingRole, PLANNING_TOOLS,
    PolicyConfig, READ_ONLY_TOOLS, SkillAuthor, TOOL_BATCH_TOOLS, TOOL_CODE_REFACTOR,
    TOOL_DESKTOP_OPEN, TOOL_HOST_ENV, TOOL_INVOKE_TOOL, TOOL_READ_FILE, TOOL_SHELL_EXEC,
    TOOL_TOOL_SEARCH, TOOL_WORKFLOW, WORKFLOW_MINER_HOST_GLOBAL_SCOPE,
    WORKFLOW_MINER_MAX_CHAIN_STEPS, WORKFLOW_MINER_MAX_FOLLOWUP_STEPS,
    WORKFLOW_MINER_MAX_TOOL_SUBSET, WORKFLOW_MINER_MIN_OP_TOOLS, WORKFLOW_MINER_MIN_SESSIONS,
    WORKFLOW_MINER_OP_GLOBAL_SCOPE, WORKFLOW_MINER_WORKSPACE_SCOPED_TOOLS, WorkflowSource,
    WorkflowSpec, WorkflowStage, WorkflowStageKind, WorkflowStatus,
};
use zenko_memory::{
    SqliteStore, get_workflow, project_scope_for_workspace, sanitize_memory_text_with_secrets,
    sanitize_workflow_slug, save_workflow,
};

/// Maximum post-launch shell commands buffered per turn for follow-up control classification.
const MAX_POST_LAUNCH_COMMANDS: usize = 12;

/// Structured observation of a successful `desktop_open` tool execution inside a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopLaunchObservation {
    pub app_id: String,
    pub intent_key: String,
    pub dir_alias: Option<String>,
    pub resolved_target: Option<String>,
    pub resolved_argv: Vec<String>,
}

/// Verified post-launch control and/or status-check commands observed after `desktop_open`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerifiedHostFollowUps {
    pub action_argv: Option<Vec<String>>,
    pub verify_probe_argv: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FollowUpRole {
    Action,
    Probe,
    Unrelated,
}

#[derive(Debug, Clone)]
enum MinedCandidate {
    CodeVerifyLoop {
        verify_argv: Vec<String>,
    },
    HostAppRecipe {
        launch: DesktopLaunchObservation,
        followups: VerifiedHostFollowUps,
    },
    OperationalChain {
        chain: Vec<String>,
        workspace_scope: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub struct TurnWorkflowTrace {
    pub has_recon: bool,
    pub has_mutation: bool,
    pub observed_tools: BTreeSet<String>,
    pub ordered_tools: Vec<String>,
    pub passing_verify_argv: Option<Vec<String>>,
    pub desktop_launch: Option<DesktopLaunchObservation>,
    pub post_launch_shell_argvs: Vec<Vec<String>>,
}

/// Deterministic quote-aware argv tokenizer that rejects shell metacharacters (`|`, `&`, `;`,
/// `>`, `<`, `` ` ``, `$`, `(`, `)`) so mined verification and control commands stay argv-only.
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
            (Quote::None, '\'') => quote = Quote::Single,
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

fn clean_non_empty_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn normalize_identifier_slug(raw: &str) -> String {
    sanitize_workflow_slug(raw).unwrap_or_default()
}

fn extract_desktop_launch(args: &Value, metadata: Option<&Value>) -> Option<DesktopLaunchObservation> {
    let app_id_raw = metadata
        .and_then(|m| clean_non_empty_str(m.get("resolved_app")))
        .or_else(|| clean_non_empty_str(args.get("app_id")))?;
    let app_id = normalize_identifier_slug(&app_id_raw);
    if app_id.is_empty() {
        return None;
    }
    let intent_raw = metadata
        .and_then(|m| clean_non_empty_str(m.get("intent_key")))
        .or_else(|| clean_non_empty_str(args.get("intent")))
        .unwrap_or_else(|| format!("open-{app_id}"));
    let intent_key = normalize_identifier_slug(&intent_raw);
    if intent_key.is_empty() {
        return None;
    }
    let dir_alias = metadata
        .and_then(|m| clean_non_empty_str(m.get("dir_alias")))
        .or_else(|| clean_non_empty_str(args.get("dir_alias")))
        .map(|s| normalize_identifier_slug(&s))
        .filter(|s| !s.is_empty());
    let resolved_target = metadata
        .and_then(|m| clean_non_empty_str(m.get("resolved_target")))
        .or_else(|| clean_non_empty_str(args.get("target")));
    let resolved_argv = metadata
        .and_then(|m| m.get("resolved_argv"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Some(DesktopLaunchObservation {
        app_id,
        intent_key,
        dir_alias,
        resolved_target,
        resolved_argv,
    })
}

impl TurnWorkflowTrace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_tool_outcome(&mut self, tool_name: &str, args: &Value, is_error: bool) {
        self.record_tool_outcome_with_meta(tool_name, args, None, is_error);
    }

    pub fn record_tool_outcome_with_meta(
        &mut self,
        tool_name: &str,
        args: &Value,
        metadata: Option<&Value>,
        is_error: bool,
    ) {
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
        let max_ordered = WORKFLOW_MINER_MAX_CHAIN_STEPS.saturating_mul(2);
        if self.ordered_tools.len() < max_ordered
            && self.ordered_tools.last().map(String::as_str) != Some(tool_name)
        {
            self.ordered_tools.push(tool_name.to_string());
        }
        match tool_name {
            TOOL_DESKTOP_OPEN => {
                if let Some(obs) = extract_desktop_launch(args, metadata) {
                    self.desktop_launch = Some(obs);
                }
            }
            TOOL_SHELL_EXEC => {
                if let Some(cmd) = args.get("command").and_then(Value::as_str)
                    && let Some(argv) = split_simple_safe_argv(cmd)
                {
                    if crate::orchestrator::is_verification_command(cmd) {
                        self.passing_verify_argv = Some(argv.clone());
                    }
                    if self.desktop_launch.is_some()
                        && self.post_launch_shell_argvs.len() < MAX_POST_LAUNCH_COMMANDS
                    {
                        self.post_launch_shell_argvs.push(argv);
                    }
                }
            }
            _ => {}
        }
    }
}

fn argv_bin_basename(argv: &[String]) -> Option<String> {
    let first = argv.first()?.trim();
    if first.is_empty() {
        return None;
    }
    let name = Path::new(first)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(first);
    Some(name.to_ascii_lowercase())
}

fn primary_subcommand_token(argv: &[String]) -> Option<&str> {
    argv.iter()
        .skip(1)
        .map(String::as_str)
        .find(|tok| !tok.starts_with('-'))
}

fn classify_post_launch_command(
    argv: &[String],
    app_bins: &BTreeSet<String>,
) -> FollowUpRole {
    let Some(bin) = argv_bin_basename(argv) else {
        return FollowUpRole::Unrelated;
    };
    let is_related =
        app_bins.contains(&bin) || HOST_APP_CONTROL_BINS.contains(&bin.as_str());
    if !is_related {
        return FollowUpRole::Unrelated;
    }
    if argv
        .iter()
        .skip(1)
        .any(|tok| matches!(tok.as_str(), "--help" | "-h" | "--version" | "-v"))
    {
        return FollowUpRole::Probe;
    }
    match primary_subcommand_token(argv) {
        Some(sub)
            if HOST_APP_CONTROL_PROBE_SUBCOMMANDS
                .contains(&sub.to_ascii_lowercase().as_str()) =>
        {
            FollowUpRole::Probe
        }
        _ => FollowUpRole::Action,
    }
}

/// Checks whether a follow-up control/verify argv is reusable across sessions without baking in
/// ephemeral or user-specific filesystem paths (while permitting IPC/D-Bus object paths such as
/// `/org/mpris/MediaPlayer2`).
fn is_reusable_deterministic_argv(argv: &[String]) -> bool {
    if argv.is_empty() {
        return false;
    }
    argv.iter().skip(1).all(|tok| {
        let low = tok.to_ascii_lowercase();
        let is_user_path_prefix = low.starts_with("/home/")
            || low.starts_with("/users/")
            || low.starts_with("/tmp/")
            || low.starts_with("/var/tmp/")
            || low.starts_with("~/")
            || low.starts_with("/mnt/")
            || low.starts_with("/media/");
        !is_user_path_prefix && !Path::new(tok).is_file()
    })
}

fn collect_related_app_bins(store: &SqliteStore, launch: &DesktopLaunchObservation) -> BTreeSet<String> {
    let mut bins = BTreeSet::new();
    bins.insert(launch.app_id.to_ascii_lowercase());
    if let Some(exec_bin) = argv_bin_basename(&launch.resolved_argv) {
        bins.insert(exec_bin);
    }
    if let Ok(Some(app)) = store.get_host_app(&launch.app_id) {
        if let Some(exec_bin) = argv_bin_basename(&app.exec_argv) {
            bins.insert(exec_bin);
        }
        for companion in &app.companion_clis {
            let name = Path::new(companion.trim())
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(companion.trim());
            if !name.is_empty() {
                bins.insert(name.to_ascii_lowercase());
            }
        }
    }
    bins
}

/// Extracts the last verified post-launch control action and (if observed afterward) the last
/// post-action verification probe from a turn's `shell_exec` history.
pub fn extract_verified_host_followups(
    store: &SqliteStore,
    policy: &PolicyConfig,
    launch: &DesktopLaunchObservation,
    post_launch_argvs: &[Vec<String>],
) -> VerifiedHostFollowUps {
    if post_launch_argvs.is_empty() {
        return VerifiedHostFollowUps::default();
    }
    let app_bins = collect_related_app_bins(store, launch);
    let mut last_action: Option<(usize, Vec<String>)> = None;
    let mut probes: Vec<(usize, Vec<String>)> = Vec::new();

    for (idx, argv) in post_launch_argvs.iter().enumerate() {
        if evaluate_verify_command_safety(policy, argv).is_err() {
            continue;
        }
        match classify_post_launch_command(argv, &app_bins) {
            FollowUpRole::Action => last_action = Some((idx, argv.clone())),
            FollowUpRole::Probe => probes.push((idx, argv.clone())),
            FollowUpRole::Unrelated => {}
        }
    }

    let Some((action_idx, action_argv)) = last_action else {
        return VerifiedHostFollowUps::default();
    };
    let verify_probe_argv = probes
        .into_iter()
        .rev()
        .find(|(probe_idx, _)| *probe_idx > action_idx)
        .map(|(_, argv)| argv);

    VerifiedHostFollowUps {
        action_argv: Some(action_argv),
        verify_probe_argv,
    }
}

fn format_followup_note(followups: &VerifiedHostFollowUps, known_secrets: &[String]) -> Option<String> {
    let action_argv = followups.action_argv.as_ref()?;
    let mut steps: Vec<String> = Vec::with_capacity(WORKFLOW_MINER_MAX_FOLLOWUP_STEPS);
    steps.push(format!("`{}`", action_argv.join(" ")));
    if steps.len() < WORKFLOW_MINER_MAX_FOLLOWUP_STEPS
        && let Some(probe_argv) = followups.verify_probe_argv.as_ref()
    {
        steps.push(format!("verify via `{}`", probe_argv.join(" ")));
    }
    let raw = match steps.len() {
        2 => format!("Verified post-launch control: {} ({})", steps[0], steps[1]),
        _ => format!("Verified post-launch control: {}", steps[0]),
    };
    let sanitized = sanitize_memory_text_with_secrets(&raw, known_secrets);
    match sanitized.trim().is_empty() {
        true => None,
        false => Some(sanitized),
    }
}

/// Immediately enriches the launched app's `host_app_patterns.notes` entry when a turn pairs
/// `desktop_open` with a safe, verified post-launch control/verification command.
pub fn enrich_host_pattern_from_trace(
    store: &SqliteStore,
    policy: &PolicyConfig,
    trace: &TurnWorkflowTrace,
    known_secrets: &[String],
) -> Option<String> {
    let launch = trace.desktop_launch.as_ref()?;
    let followups = extract_verified_host_followups(
        store,
        policy,
        launch,
        &trace.post_launch_shell_argvs,
    );
    let note = format_followup_note(&followups, known_secrets)?;
    match store.enrich_host_app_pattern_notes(&launch.intent_key, &note) {
        Ok(true) => Some(note),
        _ => None,
    }
}

fn is_generic_open_intent(intent_key: &str) -> bool {
    intent_key.starts_with("open-")
}

fn is_substantive_operational_tool(tool_name: &str) -> bool {
    !READ_ONLY_TOOLS.contains(&tool_name) && !PLANNING_TOOLS.contains(&tool_name)
}

fn canonical_distinct_tool_chain(ordered_tools: &[String]) -> Vec<String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut chain: Vec<String> = Vec::with_capacity(WORKFLOW_MINER_MAX_CHAIN_STEPS);
    for tool in ordered_tools {
        if seen.insert(tool.as_str()) {
            chain.push(tool.clone());
            if chain.len() >= WORKFLOW_MINER_MAX_CHAIN_STEPS {
                break;
            }
        }
    }
    chain
}

fn humanize_slug(raw: &str) -> String {
    raw.split(['-', '_'])
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn select_mined_candidate(
    store: &SqliteStore,
    policy: &PolicyConfig,
    trace: &TurnWorkflowTrace,
) -> Option<MinedCandidate> {
    if trace.has_mutation
        && let Some(verify_argv) = trace.passing_verify_argv.as_ref()
        && evaluate_verify_command_safety(policy, verify_argv).is_ok()
    {
        return Some(MinedCandidate::CodeVerifyLoop {
            verify_argv: verify_argv.clone(),
        });
    }

    if let Some(launch) = trace.desktop_launch.as_ref() {
        let followups = extract_verified_host_followups(
            store,
            policy,
            launch,
            &trace.post_launch_shell_argvs,
        );
        let is_nontrivial = trace.ordered_tools.len() >= WORKFLOW_MINER_MIN_OP_TOOLS
            || followups.action_argv.is_some()
            || launch.dir_alias.is_some()
            || !is_generic_open_intent(&launch.intent_key);
        if is_nontrivial {
            return Some(MinedCandidate::HostAppRecipe {
                launch: launch.clone(),
                followups,
            });
        }
    }

    if !trace.has_mutation && trace.desktop_launch.is_none() {
        let chain = canonical_distinct_tool_chain(&trace.ordered_tools);
        let has_substantive = chain.iter().any(|t| is_substantive_operational_tool(t));
        if chain.len() >= WORKFLOW_MINER_MIN_OP_TOOLS && has_substantive {
            let workspace_scope = chain
                .iter()
                .any(|t| WORKFLOW_MINER_WORKSPACE_SCOPED_TOOLS.contains(&t.as_str()));
            return Some(MinedCandidate::OperationalChain {
                chain,
                workspace_scope,
            });
        }
    }

    None
}

fn build_code_verify_draft(
    slug: String,
    label: &str,
    canonical_cmd: &str,
    sample_count: usize,
    tool_subset: &[String],
    verify_argv: &[String],
) -> WorkflowSpec {
    let mut triggers: Vec<String> = vec![
        label.to_ascii_lowercase(),
        format!("verify {label}").to_ascii_lowercase(),
    ];
    triggers.sort();
    triggers.dedup();

    WorkflowSpec {
        slug,
        stable_id: None,
        name: format!("Auto-Mined: {label} Verify Loop"),
        description: format!(
            "Automatically induced from {sample_count} verified sessions running `{canonical_cmd}` after workspace edits."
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
                allowed_tools: tool_subset.to_vec(),
                max_iterations: Some(10),
                model_tier: Some(ModelRoutingRole::Lead),
                on_fail_stage: None,
                max_retries: 0,
            },
            WorkflowStage {
                id: "verify".into(),
                title: format!("Deterministic Gate: `{label}`"),
                kind: WorkflowStageKind::VerifyGate,
                depends_on: vec!["implement".into()],
                command: verify_argv.to_vec(),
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
    }
}

fn build_host_app_triggers(launch: &DesktopLaunchObservation) -> Vec<String> {
    let humanized_intent = humanize_slug(&launch.intent_key);
    let mut triggers: Vec<String> = Vec::new();
    if humanized_intent.split_whitespace().count() >= 2 {
        triggers.push(humanized_intent.clone());
    }
    if !humanized_intent.is_empty() {
        triggers.push(format!("{} {humanized_intent}", launch.app_id));
        if let Some(first_word) = humanized_intent.split_whitespace().next()
            && !first_word.eq_ignore_ascii_case(&launch.app_id)
        {
            triggers.push(format!("{} {first_word}", launch.app_id));
        }
    }
    triggers.sort();
    triggers.dedup();
    triggers
}

fn build_host_app_draft(
    slug: String,
    launch: &DesktopLaunchObservation,
    followups: &VerifiedHostFollowUps,
    persisted_notes: Option<&str>,
    sample_count: usize,
    tool_subset: &[String],
) -> WorkflowSpec {
    let humanized_intent = humanize_slug(&launch.intent_key);
    let dir_hint = launch
        .dir_alias
        .as_deref()
        .map(|alias| format!(" (dir bookmark `{CONTEXT_URI_SCHEME}host/dirs/{alias}`)"))
        .unwrap_or_default();
    let notes_hint = persisted_notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|n| format!(" Follow verified pattern notes: {n}."))
        .unwrap_or_default();

    let mut launch_tools: Vec<String> = tool_subset.to_vec();
    for req_tool in [TOOL_DESKTOP_OPEN, TOOL_HOST_ENV, TOOL_READ_FILE] {
        if !launch_tools.iter().any(|t| t == req_tool) {
            launch_tools.push(req_tool.to_string());
        }
    }

    let mut stages: Vec<WorkflowStage> = vec![WorkflowStage {
        id: "launch".into(),
        title: format!("Launch `{}` ({})", launch.app_id, humanized_intent),
        kind: WorkflowStageKind::AgentLoop,
        depends_on: Vec::new(),
        command: Vec::new(),
        parallel_commands: Vec::new(),
        prompt: Some(format!(
            "Inspect `{CONTEXT_URI_SCHEME}host/apps/{}` and `{CONTEXT_URI_SCHEME}host/patterns/{}`{dir_hint}, then invoke `desktop_open` with `app_id=\"{}\"` and `intent=\"{}\"` for the requested target.{notes_hint}",
            launch.app_id, launch.intent_key, launch.app_id, launch.intent_key
        )),
        skill_slug: None,
        allowed_tools: launch_tools,
        max_iterations: Some(6),
        model_tier: Some(ModelRoutingRole::Fast),
        on_fail_stage: None,
        max_retries: 0,
    }];

    let mut prev_stage_id = "launch".to_string();
    if let Some(action_argv) = followups
        .action_argv
        .as_ref()
        .filter(|argv| is_reusable_deterministic_argv(argv))
    {
        stages.push(WorkflowStage {
            id: "control".into(),
            title: format!("Post-Launch Control (`{}`)", action_argv[0]),
            kind: WorkflowStageKind::Deterministic,
            depends_on: vec![prev_stage_id],
            command: action_argv.clone(),
            parallel_commands: Vec::new(),
            prompt: None,
            skill_slug: None,
            allowed_tools: Vec::new(),
            max_iterations: None,
            model_tier: None,
            on_fail_stage: None,
            max_retries: 0,
        });
        prev_stage_id = "control".to_string();
    }

    if let Some(probe_argv) = followups
        .verify_probe_argv
        .as_ref()
        .filter(|argv| is_reusable_deterministic_argv(argv))
    {
        stages.push(WorkflowStage {
            id: "verify".into(),
            title: format!("Verify App State (`{}`)", probe_argv[0]),
            kind: WorkflowStageKind::VerifyGate,
            depends_on: vec![prev_stage_id],
            command: probe_argv.clone(),
            parallel_commands: Vec::new(),
            prompt: None,
            skill_slug: None,
            allowed_tools: Vec::new(),
            max_iterations: None,
            model_tier: None,
            on_fail_stage: Some("launch".into()),
            max_retries: 1,
        });
    }

    WorkflowSpec {
        slug,
        stable_id: None,
        name: format!("Auto-Mined: {} ({})", launch.app_id, humanized_intent),
        description: format!(
            "Automatically induced from {sample_count} sessions launching `{}` for `{}`{dir_hint}.",
            launch.app_id, humanized_intent
        ),
        triggers: build_host_app_triggers(launch),
        status: WorkflowStatus::Draft,
        source: WorkflowSource::Global,
        author: SkillAuthor::Dream,
        auto_checkpoint: false,
        rollback_on_failure: false,
        stages,
        updated_at: None,
    }
}

fn build_operational_chain_triggers(chain: &[String]) -> Vec<String> {
    let readable: Vec<String> = chain.iter().map(|t| humanize_slug(t)).collect();
    let mut triggers: Vec<String> = Vec::new();
    if readable.len() >= 2 {
        triggers.push(format!("{} {}", readable[0], readable[readable.len() - 1]));
    }
    if let Some(last) = readable.last()
        && last.split_whitespace().count() >= 2
    {
        triggers.push(last.clone());
    }
    triggers.sort();
    triggers.dedup();
    triggers
}

fn build_operational_chain_draft(
    slug: String,
    chain: &[String],
    workspace_scope: bool,
    sample_count: usize,
    tool_subset: &[String],
) -> WorkflowSpec {
    let chain_display = chain.join(" -> ");
    let gather_tools: Vec<String> = chain
        .iter()
        .filter(|t| READ_ONLY_TOOLS.contains(&t.as_str()))
        .cloned()
        .collect();
    let action_tools: Vec<String> = chain
        .iter()
        .filter(|t| is_substantive_operational_tool(t))
        .cloned()
        .collect();

    let stages = match (!gather_tools.is_empty(), !action_tools.is_empty()) {
        (true, true) => vec![
            WorkflowStage {
                id: "gather".into(),
                title: format!("Gather Inputs ({})", gather_tools.join(", ")),
                kind: WorkflowStageKind::AgentLoop,
                depends_on: Vec::new(),
                command: Vec::new(),
                parallel_commands: Vec::new(),
                prompt: Some(format!(
                    "Gather the required inputs and context using the scoped discovery tools ({}) for the user's objective.",
                    gather_tools.join(", ")
                )),
                skill_slug: None,
                allowed_tools: gather_tools,
                max_iterations: Some(6),
                model_tier: Some(ModelRoutingRole::Fast),
                on_fail_stage: None,
                max_retries: 0,
            },
            WorkflowStage {
                id: "execute".into(),
                title: format!("Execute & Deliver ({})", action_tools.join(", ")),
                kind: WorkflowStageKind::AgentLoop,
                depends_on: vec!["gather".into()],
                command: Vec::new(),
                parallel_commands: Vec::new(),
                prompt: Some(format!(
                    "Synthesize the gathered inputs and complete the task cleanly following the proven tool pipeline `{chain_display}`."
                )),
                skill_slug: None,
                allowed_tools: tool_subset.to_vec(),
                max_iterations: Some(8),
                model_tier: Some(ModelRoutingRole::Lead),
                on_fail_stage: None,
                max_retries: 0,
            },
        ],
        _ => vec![WorkflowStage {
            id: "execute".into(),
            title: format!("Run Pipeline ({chain_display})"),
            kind: WorkflowStageKind::AgentLoop,
            depends_on: Vec::new(),
            command: Vec::new(),
            parallel_commands: Vec::new(),
            prompt: Some(format!(
                "Complete the requested task cleanly using the proven tool sequence `{chain_display}`."
            )),
            skill_slug: None,
            allowed_tools: tool_subset.to_vec(),
            max_iterations: Some(8),
            model_tier: Some(ModelRoutingRole::Lead),
            on_fail_stage: None,
            max_retries: 0,
        }],
    };

    WorkflowSpec {
        slug,
        stable_id: None,
        name: format!("Auto-Mined: {chain_display}"),
        description: format!(
            "Automatically induced from {sample_count} verified sessions executing the `{chain_display}` multi-tool sequence."
        ),
        triggers: build_operational_chain_triggers(chain),
        status: WorkflowStatus::Draft,
        source: match workspace_scope {
            true => WorkflowSource::Workspace,
            false => WorkflowSource::Global,
        },
        author: SkillAuthor::Dream,
        auto_checkpoint: workspace_scope,
        rollback_on_failure: false,
        stages,
        updated_at: None,
    }
}

/// Records a clean verified turn trajectory (code verify loop, host-app recipe, or operational
/// multi-tool sequence) and, once observed across `WORKFLOW_MINER_MIN_SESSIONS` distinct sessions,
/// deterministically stages a `WorkflowStatus::Draft` DAG workflow for review.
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
    let candidate = select_mined_candidate(store, policy, trace)?;

    let (signature, scope, label, stored_verify_argv, mut tool_subset, workspace_scope) =
        match &candidate {
            MinedCandidate::CodeVerifyLoop { verify_argv } => {
                let repo_scope = project_scope_for_workspace(workspace_dir);
                let canonical_cmd = verify_argv.join(" ");
                let sig = format!("{repo_scope}::{canonical_cmd}");
                let lbl: String = verify_argv
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ");
                let mut tools: Vec<String> = trace.observed_tools.iter().cloned().collect();
                if !tools.iter().any(|t| t == TOOL_SHELL_EXEC) {
                    tools.push(TOOL_SHELL_EXEC.to_string());
                }
                (sig, repo_scope, lbl, verify_argv.clone(), tools, true)
            }
            MinedCandidate::HostAppRecipe { launch, followups } => {
                let sig = format!(
                    "{WORKFLOW_MINER_HOST_GLOBAL_SCOPE}::{}::{}",
                    launch.app_id, launch.intent_key
                );
                let intent_suffix = launch
                    .intent_key
                    .strip_prefix(&format!("{}-", launch.app_id))
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&launch.intent_key);
                let lbl = format!("host-{}-{intent_suffix}", launch.app_id);
                let stored_argv = followups
                    .action_argv
                    .clone()
                    .filter(|a| is_reusable_deterministic_argv(a))
                    .unwrap_or_default();
                let mut tools: Vec<String> = trace.observed_tools.iter().cloned().collect();
                if !tools.iter().any(|t| t == TOOL_DESKTOP_OPEN) {
                    tools.push(TOOL_DESKTOP_OPEN.to_string());
                }
                (
                    sig,
                    WORKFLOW_MINER_HOST_GLOBAL_SCOPE.to_string(),
                    lbl,
                    stored_argv,
                    tools,
                    false,
                )
            }
            MinedCandidate::OperationalChain {
                chain,
                workspace_scope,
            } => {
                let scope_key = match workspace_scope {
                    true => project_scope_for_workspace(workspace_dir),
                    false => WORKFLOW_MINER_OP_GLOBAL_SCOPE.to_string(),
                };
                let sig = format!("{scope_key}::chain::{}", chain.join(">"));
                let lbl = format!("op-{}", chain.join("-"));
                let tools: Vec<String> = chain.clone();
                (sig, scope_key, lbl, Vec::new(), tools, *workspace_scope)
            }
        };

    tool_subset.truncate(WORKFLOW_MINER_MAX_TOOL_SUBSET);

    let rec = store
        .record_workflow_trajectory(
            &signature,
            &scope,
            &label,
            &stored_verify_argv,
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

    let draft = match &candidate {
        MinedCandidate::CodeVerifyLoop { verify_argv } => {
            let effective_argv = match rec.verify_argv.is_empty() {
                true => verify_argv.as_slice(),
                false => rec.verify_argv.as_slice(),
            };
            let canonical_cmd = effective_argv.join(" ");
            build_code_verify_draft(
                slug,
                &label,
                &canonical_cmd,
                rec.sample_sessions.len(),
                &rec.tool_subset,
                effective_argv,
            )
        }
        MinedCandidate::HostAppRecipe { launch, followups } => {
            let mut merged_followups = followups.clone();
            if merged_followups.action_argv.is_none()
                && !rec.verify_argv.is_empty()
                && evaluate_verify_command_safety(policy, &rec.verify_argv).is_ok()
            {
                merged_followups.action_argv = Some(rec.verify_argv.clone());
            }
            let persisted_notes = store
                .get_host_app_pattern(&launch.intent_key)
                .ok()
                .flatten()
                .map(|p| p.notes)
                .filter(|n| !n.trim().is_empty());
            build_host_app_draft(
                slug,
                launch,
                &merged_followups,
                persisted_notes.as_deref(),
                rec.sample_sessions.len(),
                &rec.tool_subset,
            )
        }
        MinedCandidate::OperationalChain {
            chain,
            workspace_scope,
        } => build_operational_chain_draft(
            slug,
            chain,
            *workspace_scope,
            rec.sample_sessions.len(),
            &rec.tool_subset,
        ),
    };

    let saved = save_workflow(data_dir, workspace_dir, draft, workspace_scope, known_secrets).ok()?;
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
    if let MinedCandidate::HostAppRecipe { launch, .. } = &candidate {
        let _ = store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}host/apps/{}", launch.app_id),
            ContextRelationKind::AppliesTo,
            "Auto-mined host-app workflow applies to registered application",
            Some(1.0),
        );
        let _ = store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}host/patterns/{}", launch.intent_key),
            ContextRelationKind::RelatedTo,
            "Auto-mined host-app workflow linked to learned host pattern",
            Some(1.0),
        );
    }
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::{HostApp, HostAppCategory, TOOL_RESEARCH_VAULT, TOOL_WEB_FETCH, TOOL_ZSEARCH};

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

    #[test]
    fn host_pattern_enrichment_and_global_host_app_workflow_mining_work_across_workspaces() {
        let root = std::env::temp_dir().join(format!("zenko_host_miner_{}", zenko_core::new_id()));
        let data_dir = root.join("data");
        let ws_a = root.join("ws_a");
        let ws_b = root.join("ws_b");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&ws_a).expect("mkdir ws_a");
        std::fs::create_dir_all(&ws_b).expect("mkdir ws_b");
        let store = SqliteStore::open(data_dir.join("test.db")).expect("open sqlite");
        let policy = PolicyConfig::default();

        store
            .replace_probed_host_apps(&[HostApp {
                id: "demo-player".into(),
                name: "Demo Player".into(),
                category: HostAppCategory::Music,
                exec_argv: vec!["demo-player".into()],
                mime_types: Vec::new(),
                description: "Demo audio player".into(),
                keywords: Vec::new(),
                companion_clis: vec!["demo-player-ctl".into()],
                is_gui: true,
                is_default: false,
                pinned: false,
                source: "xdg-user".into(),
                use_count: 0,
                verified: true,
                verified_at: chrono::Utc::now(),
            }])
            .expect("seed host app");
        store
            .record_host_app_pattern(
                "play-demo-track",
                "Play demo track with demo-player",
                "audio",
                "demo-player",
                Some("favsongs"),
                &["demo-player".into(), "{target}".into()],
                "",
                true,
                true,
            )
            .expect("seed pattern");

        let mut trace = TurnWorkflowTrace::new();
        trace.record_tool_outcome_with_meta(
            TOOL_DESKTOP_OPEN,
            &json!({ "app_id": "demo-player", "intent": "play-demo-track", "dir_alias": "favsongs" }),
            Some(&json!({
                "launched": true,
                "resolved_app": "demo-player",
                "intent_key": "play-demo-track",
                "dir_alias": "favsongs",
                "resolved_argv": ["demo-player", "/home/user/Music/song.mp3"]
            })),
            false,
        );
        // Pre-action discovery probe should NOT be recorded as the action
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "busctl --user list" }),
            false,
        );
        // Failed command must be ignored
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "playerctl play" }),
            true,
        );
        // Unrelated shell command must be ignored
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "ls -la" }),
            false,
        );
        // Verified post-launch control action + post-action verification probe
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({
                "command": "busctl --user call org.mpris.MediaPlayer2.demo /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Play"
            }),
            false,
        );
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({
                "command": "busctl --user get-property org.mpris.MediaPlayer2.demo /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player PlaybackStatus"
            }),
            false,
        );

        let enriched = enrich_host_pattern_from_trace(&store, &policy, &trace, &[])
            .expect("should auto-enrich pattern notes on first turn");
        assert!(enriched.contains("busctl --user call"));
        assert!(enriched.contains("PlaybackStatus"));
        assert!(!enriched.contains("busctl --user list"));
        assert!(!enriched.contains("ls -la"));

        // Re-enriching with identical note must be idempotent (deduplicated)
        assert!(enrich_host_pattern_from_trace(&store, &policy, &trace, &[]).is_none());

        let pat = store
            .get_host_app_pattern("play-demo-track")
            .expect("get pattern")
            .expect("pattern exists");
        assert_eq!(pat.success_count, 1, "note enrichment must not double-count successes");
        assert!(pat.notes.contains("busctl --user call"));

        // Session 1 in workspace A: records trajectory, no draft yet
        assert!(
            mine_turn_workflow_trajectory(&store, &policy, &data_dir, &ws_a, "sess_1", &trace, &[])
                .is_none()
        );

        // Session 2 in DIFFERENT workspace B: promotes Global workflow with launch -> control -> verify
        let wf = mine_turn_workflow_trajectory(
            &store,
            &policy,
            &data_dir,
            &ws_b,
            "sess_2",
            &trace,
            &[],
        )
        .expect("second session in another workspace should mine global host workflow");
        assert_eq!(wf.status, WorkflowStatus::Draft);
        assert_eq!(wf.source, WorkflowSource::Global);
        assert_eq!(wf.stages.len(), 3);
        assert_eq!(wf.stages[0].kind, WorkflowStageKind::AgentLoop);
        assert_eq!(wf.stages[1].kind, WorkflowStageKind::Deterministic);
        assert_eq!(wf.stages[2].kind, WorkflowStageKind::VerifyGate);
        assert!(wf.triggers.iter().any(|t| t == "play demo track"));
        assert!(wf.triggers.iter().any(|t| t == "demo-player play"));
        assert!(
            !wf.triggers.iter().any(|t| t == "demo-player"),
            "must not emit bare app name trigger that causes false matches"
        );

        // Once approved, Turn-0 prompt matcher recommends the mined workflow for matching
        // requests and stays silent on unrelated coding requests mentioning the app name.
        let approved = zenko_memory::approve_workflow(&data_dir, &ws_b, &wf.slug)
            .expect("approve mined host workflow");
        assert_eq!(approved.status, WorkflowStatus::Active);
        let empty_tel = std::collections::HashMap::new();
        let matched = zenko_memory::match_relevant_workflows(
            &data_dir,
            &ws_b,
            "can you open demo-player app and play demo track for me",
            &empty_tel,
            3,
        );
        assert!(
            matched.iter().any(|(w, _)| w.slug == wf.slug),
            "approved host workflow should match natural-language repeat prompt"
        );
        let unrelated = zenko_memory::match_relevant_workflows(
            &data_dir,
            &ws_b,
            "refactor demo-player rust compiler module",
            &empty_tel,
            3,
        );
        assert!(
            unrelated.iter().all(|(w, _)| w.slug != wf.slug),
            "approved host workflow must not false-trigger on unrelated prompts"
        );

        // Verify companion CLI (discovered dynamically from host_apps) also classifies as Action
        let mut comp_trace = TurnWorkflowTrace::new();
        comp_trace.record_tool_outcome_with_meta(
            TOOL_DESKTOP_OPEN,
            &json!({ "app_id": "demo-player", "intent": "play-via-companion" }),
            Some(&json!({
                "launched": true,
                "resolved_app": "demo-player",
                "intent_key": "play-via-companion",
                "resolved_argv": ["demo-player"]
            })),
            false,
        );
        comp_trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "demo-player-ctl play" }),
            false,
        );
        let comp_followups = extract_verified_host_followups(
            &store,
            &policy,
            comp_trace.desktop_launch.as_ref().expect("launch"),
            &comp_trace.post_launch_shell_argvs,
        );
        assert_eq!(
            comp_followups.action_argv,
            Some(vec!["demo-player-ctl".into(), "play".into()])
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn operational_multi_tool_chain_mines_global_workflow_and_skips_read_only_noise() {
        let root = std::env::temp_dir().join(format!("zenko_op_miner_{}", zenko_core::new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");
        let store = SqliteStore::open(data_dir.join("test.db")).expect("open sqlite");
        let policy = PolicyConfig::default();

        // Pure read-only recon (`read_file -> list_dir`) must never mine a noisy workflow
        let mut read_only_trace = TurnWorkflowTrace::new();
        read_only_trace.record_tool_outcome(zenko_core::TOOL_READ_FILE, &json!({}), false);
        read_only_trace.record_tool_outcome(zenko_core::TOOL_LIST_DIR, &json!({}), false);
        assert!(
            mine_turn_workflow_trajectory(
                &store,
                &policy,
                &data_dir,
                &ws_dir,
                "ro_1",
                &read_only_trace,
                &[]
            )
            .is_none()
        );
        assert!(
            mine_turn_workflow_trajectory(
                &store,
                &policy,
                &data_dir,
                &ws_dir,
                "ro_2",
                &read_only_trace,
                &[]
            )
            .is_none()
        );

        // Non-code multi-tool sequence (`zsearch -> web_fetch -> research_vault`) across 2 sessions
        let mut op_trace = TurnWorkflowTrace::new();
        op_trace.record_tool_outcome(TOOL_ZSEARCH, &json!({ "query": "rust" }), false);
        op_trace.record_tool_outcome(TOOL_WEB_FETCH, &json!({ "url": "https://example.com" }), false);
        op_trace.record_tool_outcome(TOOL_RESEARCH_VAULT, &json!({ "action": "upsert" }), false);

        assert!(
            mine_turn_workflow_trajectory(&store, &policy, &data_dir, &ws_dir, "op_1", &op_trace, &[])
                .is_none()
        );
        let wf = mine_turn_workflow_trajectory(
            &store,
            &policy,
            &data_dir,
            &ws_dir,
            "op_2",
            &op_trace,
            &[],
        )
        .expect("second session should mine operational multi-tool draft workflow");
        assert_eq!(wf.status, WorkflowStatus::Draft);
        assert_eq!(wf.source, WorkflowSource::Global);
        assert_eq!(wf.stages.len(), 2);
        assert_eq!(wf.stages[0].id, "gather");
        assert_eq!(wf.stages[1].id, "execute");
        assert_eq!(wf.stages[1].depends_on, vec!["gather"]);

        let _ = std::fs::remove_dir_all(root);
    }
}
