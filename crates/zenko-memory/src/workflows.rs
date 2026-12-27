//! Declarative Executable Multi-Stage DAG Workflows (`zenko://workflows/<slug>`).
//!
//! Pure Rust, zero regex, zero `.unwrap()` in production paths:
//! - Compiled-in built-in workflows (`builtin_workflows`) overridable by global
//!   (`<data_dir>/workflows/<slug>.json`) and git-tracked workspace
//!   (`<workspace>/.zenko/workflows/<slug>.json`) definitions.
//! - Kahn's Topological Sort DAG validation rejecting cycles, unknown dependencies,
//!   or invalid stage configurations before save or execution.
//! - Automatic zero-LLM prompt matcher (`match_relevant_workflows`) so Zenko's orchestrator
//!   surfaces proven multi-stage pipelines automatically without `/commands`.

use crate::algorithms::{filter_query_terms, sanitize_memory_text_with_secrets};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use zenko_core::{
    ModelRoutingRole, Result, SKILL_SLUG_MAX_CHARS, SkillAuthor, WORKFLOW_HISTORY_DIR_NAME,
    WORKFLOW_MAX_HISTORY_SNAPSHOTS, WORKFLOW_MAX_STAGE_RETRIES, WORKFLOW_MAX_STAGES,
    WORKFLOW_OVERRIDES_FILE_NAME, WORKFLOWS_DIR_NAME, WorkflowPatchSpec, WorkflowSource,
    WorkflowSpec, WorkflowStage, WorkflowStageKind, WorkflowStatus, WorkflowTelemetry,
    WorkflowVersionSnapshot, ZenkoError, compact_preview, new_stable_context_id,
    write_owner_only_atomic,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WorkflowOverridesFile {
    #[serde(default)]
    disabled_builtins: BTreeSet<String>,
    #[serde(default)]
    approved_workspace_workflows: BTreeSet<String>,
}

/// Sanitizes a workflow slug into strict kebab-case (`[a-z0-9_-]`, zero path traversal).
pub fn sanitize_workflow_slug(raw: &str) -> Result<String> {
    let mut out = String::with_capacity(raw.len().min(SKILL_SLUG_MAX_CHARS));
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        match ch {
            'a'..='z' | '0'..='9' => {
                out.push(ch);
                prev_dash = false;
            }
            'A'..='Z' => {
                out.push(ch.to_ascii_lowercase());
                prev_dash = false;
            }
            '-' | '_' | ' ' => {
                if !out.is_empty() && !prev_dash {
                    out.push('-');
                    prev_dash = true;
                }
            }
            _ => {}
        }
        if out.len() >= SKILL_SLUG_MAX_CHARS {
            break;
        }
    }
    let clean = out.trim_matches('-').to_string();
    if clean.is_empty() {
        return Err(ZenkoError::Tool(
            "workflow slug must contain at least one ASCII alphanumeric character".into(),
        ));
    }
    Ok(clean)
}

/// Validates a `WorkflowSpec` and partitions its DAG into deterministic topological execution waves
/// (`Vec<Vec<usize>>` where every stage inside a wave has zero mutual dependencies and can execute
/// concurrently). Rejects empty DAGs, duplicate stage IDs, unknown dependencies, invalid
/// `on_fail_stage` targets, missing stage payloads, and dependency cycles.
pub fn validate_and_partition_workflow_waves(spec: &WorkflowSpec) -> Result<Vec<Vec<usize>>> {
    let _ = sanitize_workflow_slug(&spec.slug)?;
    if spec.name.trim().is_empty() {
        return Err(ZenkoError::Tool("workflow requires a non-empty `name`".into()));
    }
    if spec.stages.is_empty() || spec.stages.len() > WORKFLOW_MAX_STAGES {
        return Err(ZenkoError::Tool(format!(
            "workflow `{}` must define between 1 and {WORKFLOW_MAX_STAGES} stages",
            spec.slug
        )));
    }

    if spec.rollback_on_failure && !spec.auto_checkpoint {
        return Err(ZenkoError::Tool(format!(
            "workflow `{}` sets `rollback_on_failure=true` without `auto_checkpoint=true`",
            spec.slug
        )));
    }

    let mut id_to_idx: HashMap<String, usize> = HashMap::with_capacity(spec.stages.len());
    for (idx, st) in spec.stages.iter().enumerate() {
        let sid = st.id.trim().to_ascii_lowercase();
        if sid.is_empty() {
            return Err(ZenkoError::Tool(format!(
                "workflow `{}` stage #{idx} has empty `id`",
                spec.slug
            )));
        }
        if id_to_idx.insert(sid.clone(), idx).is_some() {
            return Err(ZenkoError::Tool(format!(
                "workflow `{}` has duplicate stage id `{sid}`",
                spec.slug
            )));
        }
        match st.kind {
            WorkflowStageKind::Deterministic | WorkflowStageKind::VerifyGate => {
                if st.command.is_empty() || st.command[0].trim().is_empty() {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` ({}) requires a non-empty argv `command`",
                        spec.slug,
                        st.id,
                        st.kind.as_str()
                    )));
                }
            }
            WorkflowStageKind::ParallelFanOut => {
                if st.parallel_commands.is_empty()
                    || st
                        .parallel_commands
                        .iter()
                        .any(|c| c.is_empty() || c[0].trim().is_empty())
                {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` (parallel_fan_out) requires non-empty `parallel_commands` argv entries",
                        spec.slug, st.id
                    )));
                }
            }
            WorkflowStageKind::AgentLoop => {
                let has_prompt = st
                    .prompt
                    .as_deref()
                    .is_some_and(|p| !p.trim().is_empty());
                if !has_prompt && st.title.trim().is_empty() {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` (agent_loop) requires a prompt or title",
                        spec.slug, st.id
                    )));
                }
            }
        }
    }

    let n = spec.stages.len();
    let mut in_degree = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];

    for (idx, st) in spec.stages.iter().enumerate() {
        let mut seen_deps: BTreeSet<usize> = BTreeSet::new();
        for dep in &st.depends_on {
            let dep_key = dep.trim().to_ascii_lowercase();
            let Some(&dep_idx) = id_to_idx.get(&dep_key) else {
                return Err(ZenkoError::Tool(format!(
                    "workflow `{}` stage `{}` depends on unknown stage `{dep}`",
                    spec.slug, st.id
                )));
            };
            if dep_idx == idx {
                return Err(ZenkoError::Tool(format!(
                    "workflow `{}` stage `{}` cannot depend on itself",
                    spec.slug, st.id
                )));
            }
            if seen_deps.insert(dep_idx) {
                adj[dep_idx].push(idx);
                in_degree[idx] += 1;
            }
        }
        if let Some(ref repair_target) = st.on_fail_stage {
            let key = repair_target.trim().to_ascii_lowercase();
            if !key.is_empty() {
                if st.kind != WorkflowStageKind::VerifyGate {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` sets `on_fail_stage` on non-`verify_gate` stage ({})",
                        spec.slug,
                        st.id,
                        st.kind.as_str()
                    )));
                }
                let Some(&repair_idx) = id_to_idx.get(&key) else {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` references unknown `on_fail_stage` `{repair_target}`",
                        spec.slug, st.id
                    )));
                };
                if repair_idx == idx {
                    return Err(ZenkoError::Tool(format!(
                        "workflow `{}` stage `{}` cannot set `on_fail_stage` to itself",
                        spec.slug, st.id
                    )));
                }
            }
        }
    }

    let mut frontier: Vec<usize> = in_degree
        .iter()
        .enumerate()
        .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
        .collect();
    let mut waves: Vec<Vec<usize>> = Vec::new();
    let mut visited: usize = 0;

    while !frontier.is_empty() {
        frontier.sort_unstable();
        visited += frontier.len();
        let mut next_frontier: Vec<usize> = Vec::new();
        for &u in &frontier {
            for &v in &adj[u] {
                in_degree[v] = in_degree[v].saturating_sub(1);
                if in_degree[v] == 0 {
                    next_frontier.push(v);
                }
            }
        }
        waves.push(frontier);
        frontier = next_frontier;
    }

    if visited != n {
        return Err(ZenkoError::Tool(format!(
            "workflow `{}` stage dependency graph contains a cycle",
            spec.slug
        )));
    }

    // Verify `on_fail_stage` back-edges strictly point to an earlier topological wave.
    let mut wave_of = vec![0usize; n];
    for (w_idx, wave) in waves.iter().enumerate() {
        for &st_idx in wave {
            wave_of[st_idx] = w_idx;
        }
    }
    for (idx, st) in spec.stages.iter().enumerate() {
        if let Some(ref repair_target) = st.on_fail_stage {
            let key = repair_target.trim().to_ascii_lowercase();
            if let Some(&repair_idx) = id_to_idx.get(&key)
                && wave_of[repair_idx] >= wave_of[idx]
            {
                return Err(ZenkoError::Tool(format!(
                    "workflow `{}` stage `{}` `on_fail_stage` `{repair_target}` must belong to an earlier wave",
                    spec.slug, st.id
                )));
            }
        }
    }
    Ok(waves)
}

/// Validates a `WorkflowSpec` and returns a flattened deterministic Kahn topological execution order.
pub fn validate_and_order_workflow(spec: &WorkflowSpec) -> Result<Vec<usize>> {
    validate_and_partition_workflow_waves(spec)
        .map(|waves| waves.into_iter().flatten().collect())
}

/// Compiled-in native Zenko starter workflows (0ms startup, overridable in `~/.zenko/workflows/`
/// or `<workspace>/.zenko/workflows/`).
pub fn builtin_workflows() -> Vec<WorkflowSpec> {
    vec![
        WorkflowSpec {
            slug: "bugfix-verify-loop".into(),
            stable_id: Some("ctx_wf_bugfix01".into()),
            name: "Bugfix & Verify-Until-Green Loop".into(),
            description: "Deterministic git recon fan-out -> focused root-cause fix loop -> deterministic verification gate with bounded auto-repair retries.".into(),
            triggers: vec![
                "fix bug".into(),
                "bugfix".into(),
                "failing test".into(),
                "regression".into(),
                "broken build".into(),
                "debug and fix".into(),
            ],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Builtin,
            author: SkillAuthor::Builtin,
            auto_checkpoint: true,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "recon".into(),
                    title: "Git Status & Diff Fan-Out".into(),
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
                    id: "fix".into(),
                    title: "Diagnose & Apply Minimal Fix".into(),
                    kind: WorkflowStageKind::AgentLoop,
                    depends_on: vec!["recon".into()],
                    command: Vec::new(),
                    parallel_commands: Vec::new(),
                    prompt: Some("Inspect the failing symptom and repository state from upstream stages, identify root cause without speculative changes, apply the smallest clean fix, and run targeted project tests.".into()),
                    skill_slug: None,
                    allowed_tools: vec![
                        "read_file".into(),
                        "code_search".into(),
                        "hash_edit".into(),
                        "apply_patch".into(),
                        "shell_exec".into(),
                    ],
                    max_iterations: Some(10),
                    model_tier: Some(ModelRoutingRole::Lead),
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "verify".into(),
                    title: "Whitespace & Diff Integrity Gate".into(),
                    kind: WorkflowStageKind::VerifyGate,
                    depends_on: vec!["fix".into()],
                    command: vec!["git".into(), "diff".into(), "--check".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: Some("fix".into()),
                    max_retries: 2,
                },
            ],
            updated_at: None,
        },
        WorkflowSpec {
            slug: "code-review-hardening".into(),
            stable_id: Some("ctx_wf_review01".into()),
            name: "Diff Review & Security Hardening".into(),
            description: "Captures current workspace diff deterministically, then runs a focused read-only code & security audit for correctness, edge cases, and bloat.".into(),
            triggers: vec![
                "code review".into(),
                "review diff".into(),
                "audit changes".into(),
                "harden code".into(),
                "pre-ship review".into(),
            ],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Builtin,
            author: SkillAuthor::Builtin,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "snapshot".into(),
                    title: "Capture Git Status & Diff Stat".into(),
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
                    id: "review".into(),
                    title: "Focused Correctness & Security Audit".into(),
                    kind: WorkflowStageKind::AgentLoop,
                    depends_on: vec!["snapshot".into()],
                    command: Vec::new(),
                    parallel_commands: Vec::new(),
                    prompt: Some("Audit the modified files for logic bugs, panics/unwraps, secret leaks, race conditions, and unnecessary complexity. Report concrete file:line findings and prioritized fixes.".into()),
                    skill_slug: Some("minimal-review".into()),
                    allowed_tools: vec![
                        "read_file".into(),
                        "code_search".into(),
                        "git_tool".into(),
                    ],
                    max_iterations: Some(6),
                    model_tier: Some(ModelRoutingRole::Advisor),
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        },
        WorkflowSpec {
            slug: "research-synthesize-vault".into(),
            stable_id: Some("ctx_wf_resrch01".into()),
            name: "Deep Research & Vault Synthesis".into(),
            description: "Two-stage grounded research pipeline: scoped evidence gathering followed by structured Research Vault dossier synthesis & cross-store linking.".into(),
            triggers: vec![
                "deep research".into(),
                "research and save".into(),
                "investigate topic".into(),
                "compare frameworks".into(),
                "build dossier".into(),
            ],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Builtin,
            author: SkillAuthor::Builtin,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "gather".into(),
                    title: "Gather Grounded Primary Sources".into(),
                    kind: WorkflowStageKind::AgentLoop,
                    depends_on: Vec::new(),
                    command: Vec::new(),
                    parallel_commands: Vec::new(),
                    prompt: Some("Research the requested topic across authoritative primary sources (docs, papers, repositories) and extract concrete verified claims with source URLs.".into()),
                    skill_slug: None,
                    allowed_tools: vec![
                        "zsearch".into(),
                        "zcrawl".into(),
                        "web_fetch".into(),
                        "research_vault".into(),
                    ],
                    max_iterations: Some(8),
                    model_tier: Some(ModelRoutingRole::Fast),
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "synthesize".into(),
                    title: "Persist Structured Dossier & Links".into(),
                    kind: WorkflowStageKind::AgentLoop,
                    depends_on: vec!["gather".into()],
                    command: Vec::new(),
                    parallel_commands: Vec::new(),
                    prompt: Some("Synthesize the gathered findings into a durable Research Vault topic dossier with explicit claims and source URLs, then link it to relevant project context if applicable.".into()),
                    skill_slug: None,
                    allowed_tools: vec!["research_vault".into(), "memory_tool".into()],
                    max_iterations: Some(4),
                    model_tier: Some(ModelRoutingRole::Lead),
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        },
        WorkflowSpec {
            slug: "release-preflight-ship".into(),
            stable_id: Some("ctx_wf_ship0001".into()),
            name: "Release Preflight & Hygiene Gate".into(),
            description: "Parallel git status + recent commit log check followed by a deterministic diff hygiene gate before version bump & release tagging.".into(),
            triggers: vec![
                "release preflight".into(),
                "prepare release".into(),
                "pre-release check".into(),
                "ship checklist".into(),
            ],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Builtin,
            author: SkillAuthor::Builtin,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "git_preflight".into(),
                    title: "Git Status & Recent Commits Fan-Out".into(),
                    kind: WorkflowStageKind::ParallelFanOut,
                    depends_on: Vec::new(),
                    command: Vec::new(),
                    parallel_commands: vec![
                        vec!["git".into(), "status".into(), "--short".into()],
                        vec!["git".into(), "log".into(), "-n".into(), "5".into(), "--oneline".into()],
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
                    id: "hygiene_gate".into(),
                    title: "Diff Conflict & Whitespace Gate".into(),
                    kind: WorkflowStageKind::VerifyGate,
                    depends_on: vec!["git_preflight".into()],
                    command: vec!["git".into(), "diff".into(), "--check".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        },
    ]
}

pub fn global_workflows_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(WORKFLOWS_DIR_NAME)
}

pub fn workflow_history_dir(data_dir: &Path) -> PathBuf {
    global_workflows_dir(data_dir).join(WORKFLOW_HISTORY_DIR_NAME)
}

fn workflow_overrides_path(data_dir: &Path) -> PathBuf {
    global_workflows_dir(data_dir).join(WORKFLOW_OVERRIDES_FILE_NAME)
}

fn read_workflow_overrides(data_dir: &Path) -> WorkflowOverridesFile {
    std::fs::read_to_string(workflow_overrides_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<WorkflowOverridesFile>(&raw).ok())
        .unwrap_or_default()
}

fn write_workflow_overrides(data_dir: &Path, overrides: &WorkflowOverridesFile) -> Result<()> {
    let dir = global_workflows_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(overrides)
        .map_err(|e| ZenkoError::Tool(format!("failed to serialize workflow overrides: {e}")))?;
    write_owner_only_atomic(&workflow_overrides_path(data_dir), &bytes)?;
    Ok(())
}

pub fn workspace_workflows_dir(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join(".zenko").join(WORKFLOWS_DIR_NAME)
}

/// Returns true when two directory paths refer to the same underlying folder (for example when
/// `workspace_dir == $HOME` and `data_dir == $HOME/.zenko`, making `.zenko/workflows` identical to
/// `<data_dir>/workflows`). Uses canonicalization with lexical fallback so symlinks and non-existent
/// paths are both handled cleanly without ever deleting a just-saved file.
fn paths_refer_to_same_dir(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    ca == cb
}

fn parse_workflow_history_filename(stem: &str, path: &Path) -> Option<WorkflowVersionSnapshot> {
    let parts: Vec<&str> = stem.split("__").collect();
    if parts.len() < 3 {
        return None;
    }
    let ts_raw = parts[0];
    let slug = parts[1].to_string();
    let reason = parts[2].to_string();
    let created_at = DateTime::parse_from_str(ts_raw, "%Y%m%dT%H%M%S%.3fZ")
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|_| {
            std::fs::metadata(path)
                .and_then(|m| m.modified())
                .map(DateTime::<Utc>::from)
        })
        .unwrap_or_else(|_| Utc::now());
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Some(WorkflowVersionSnapshot {
        id: stem.to_string(),
        slug,
        reason,
        bytes,
        created_at,
    })
}

fn snapshot_workflow_before_edit(
    data_dir: &Path,
    existing_path: &Path,
    slug: &str,
    reason: &str,
) -> Result<Option<WorkflowVersionSnapshot>> {
    if !existing_path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(existing_path)?;
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let hist_dir = workflow_history_dir(data_dir);
    std::fs::create_dir_all(&hist_dir)?;
    let now = Utc::now();
    let clean_reason: String = reason
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(24)
        .collect();
    let tag = match clean_reason.is_empty() {
        true => "edit".to_string(),
        false => clean_reason,
    };
    let id = format!(
        "{}__{}__{}__{}",
        now.format("%Y%m%dT%H%M%S%.3fZ"),
        slug,
        tag,
        zenko_core::new_random_suffix(8)
    );
    let snap_path = hist_dir.join(format!("{id}.json"));
    write_owner_only_atomic(&snap_path, raw.as_bytes())?;

    // Prune oldest snapshots strictly for `slug`
    let mut mine: Vec<(DateTime<Utc>, PathBuf)> = std::fs::read_dir(&hist_dir)?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                return None;
            }
            let stem = p.file_stem().and_then(|s| s.to_str())?;
            let meta = parse_workflow_history_filename(stem, &p)?;
            meta.slug.eq_ignore_ascii_case(slug).then_some((meta.created_at, p))
        })
        .collect();
    mine.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, stale) in mine.into_iter().skip(WORKFLOW_MAX_HISTORY_SNAPSHOTS) {
        let _ = std::fs::remove_file(stale);
    }

    Ok(Some(WorkflowVersionSnapshot {
        id,
        slug: slug.to_string(),
        reason: tag,
        bytes: raw.len() as u64,
        created_at: now,
    }))
}

pub fn list_workflow_snapshots(
    data_dir: &Path,
    slug_filter: Option<&str>,
) -> Result<Vec<WorkflowVersionSnapshot>> {
    let hist_dir = workflow_history_dir(data_dir);
    if !hist_dir.is_dir() {
        return Ok(Vec::new());
    }
    let filter = slug_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(|s| s.to_ascii_lowercase());
    let mut items = Vec::new();
    for ent in std::fs::read_dir(&hist_dir)?.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(snap) = parse_workflow_history_filename(stem, &path) else {
            continue;
        };
        if let Some(ref want) = filter
            && !snap.slug.eq_ignore_ascii_case(want)
        {
            continue;
        }
        items.push(snap);
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    Ok(items)
}

pub fn rollback_workflow(
    data_dir: &Path,
    workspace_dir: &Path,
    snapshot_id: &str,
    known_secrets: &[String],
) -> Result<WorkflowSpec> {
    let clean_id = snapshot_id.trim().trim_end_matches(".json");
    if clean_id.is_empty() || clean_id.contains('/') || clean_id.contains("..") {
        return Err(ZenkoError::PolicyDenied(format!(
            "invalid workflow snapshot id `{snapshot_id}`"
        )));
    }
    let snap_path = workflow_history_dir(data_dir).join(format!("{clean_id}.json"));
    if !snap_path.is_file() {
        return Err(ZenkoError::NotFound(format!(
            "workflow snapshot `{clean_id}` not found"
        )));
    }
    let raw = std::fs::read_to_string(&snap_path)?;
    let spec: WorkflowSpec = serde_json::from_str(&raw)
        .map_err(|e| ZenkoError::Tool(format!("corrupt workflow snapshot `{clean_id}`: {e}")))?;
    let ws_scope = spec.source == WorkflowSource::Workspace;
    save_workflow_inner(
        data_dir,
        workspace_dir,
        spec,
        ws_scope,
        known_secrets,
        Some("rollback"),
    )
}

fn load_workflows_from_dir(dir: &Path, source: WorkflowSource) -> Vec<WorkflowSpec> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(mut spec) = serde_json::from_str::<WorkflowSpec>(&raw) {
            spec.source = source;
            if let Ok(clean_slug) = sanitize_workflow_slug(&spec.slug) {
                spec.slug = clean_slug;
                if validate_and_order_workflow(&spec).is_ok() {
                    out.push(spec);
                }
            }
        }
    }
    out
}

/// Lists all workflows honoring `allow_workspace_overrides` trust policy:
/// when `allow_workspace_overrides == false`, untrusted `.zenko/workflows/` files cannot silently
/// shadow built-in/global workflows, and unapproved workspace workflows stage as `Draft`.
pub fn list_workflows_with_policy(
    data_dir: &Path,
    workspace_dir: &Path,
    allow_workspace_overrides: bool,
) -> Vec<WorkflowSpec> {
    let overrides = read_workflow_overrides(data_dir);
    let mut by_slug: BTreeMap<String, WorkflowSpec> = BTreeMap::new();
    for mut wf in builtin_workflows()
        .into_iter()
        .chain(crate::starter_packs::auto_active_starter_workflows(workspace_dir))
    {
        if overrides.disabled_builtins.contains(&wf.slug) {
            wf.status = WorkflowStatus::Archived;
        }
        by_slug.insert(wf.slug.clone(), wf);
    }
    let global_dir = global_workflows_dir(data_dir);
    let workspace_dir_path = workspace_workflows_dir(workspace_dir);
    for wf in load_workflows_from_dir(&global_dir, WorkflowSource::Global) {
        by_slug.insert(wf.slug.clone(), wf);
    }
    if !paths_refer_to_same_dir(&global_dir, &workspace_dir_path) {
        for mut wf in load_workflows_from_dir(&workspace_dir_path, WorkflowSource::Workspace) {
            if !allow_workspace_overrides && by_slug.contains_key(&wf.slug) {
                continue;
            }
            if !allow_workspace_overrides
                && wf.status == WorkflowStatus::Active
                && !overrides.approved_workspace_workflows.contains(&wf.slug)
            {
                wf.status = WorkflowStatus::Draft;
            }
            by_slug.insert(wf.slug.clone(), wf);
        }
    }
    by_slug.into_values().collect()
}

/// Lists all workflows merged with precedence: Workspace > Global > Builtin, sorted by slug.
pub fn list_workflows(data_dir: &Path, workspace_dir: &Path) -> Vec<WorkflowSpec> {
    list_workflows_with_policy(data_dir, workspace_dir, true)
}

pub fn get_workflow_with_policy(
    data_dir: &Path,
    workspace_dir: &Path,
    raw_slug: &str,
    allow_workspace_overrides: bool,
) -> Option<WorkflowSpec> {
    let slug = sanitize_workflow_slug(raw_slug).ok()?;
    list_workflows_with_policy(data_dir, workspace_dir, allow_workspace_overrides)
        .into_iter()
        .find(|w| w.slug == slug)
}

pub fn get_workflow(data_dir: &Path, workspace_dir: &Path, raw_slug: &str) -> Option<WorkflowSpec> {
    get_workflow_with_policy(data_dir, workspace_dir, raw_slug, true)
}

/// Validates, sanitizes secrets, snapshots previous version to `.history/`, mints/preserves a
/// git-portable `stable_id`, cleans up any cross-scope shadow file, and atomically persists a
/// workflow JSON file in Global (`<data_dir>/workflows/`) or Workspace (`.zenko/workflows/`).
pub fn save_workflow(
    data_dir: &Path,
    workspace_dir: &Path,
    spec: WorkflowSpec,
    workspace_scope: bool,
    known_secrets: &[String],
) -> Result<WorkflowSpec> {
    save_workflow_inner(
        data_dir,
        workspace_dir,
        spec,
        workspace_scope,
        known_secrets,
        Some("save"),
    )
}

fn save_workflow_inner(
    data_dir: &Path,
    workspace_dir: &Path,
    mut spec: WorkflowSpec,
    workspace_scope: bool,
    known_secrets: &[String],
    snapshot_reason: Option<&str>,
) -> Result<WorkflowSpec> {
    spec.slug = sanitize_workflow_slug(&spec.slug)?;
    spec.name = compact_preview(
        &sanitize_memory_text_with_secrets(spec.name.trim(), known_secrets),
        96,
    );
    spec.description = compact_preview(
        &sanitize_memory_text_with_secrets(spec.description.trim(), known_secrets),
        320,
    );
    for st in &mut spec.stages {
        st.title = compact_preview(
            &sanitize_memory_text_with_secrets(st.title.trim(), known_secrets),
            96,
        );
        if let Some(ref p) = st.prompt {
            st.prompt = Some(sanitize_memory_text_with_secrets(p.trim(), known_secrets));
        }
        st.max_retries = st.max_retries.min(WORKFLOW_MAX_STAGE_RETRIES);
    }
    let _ = validate_and_order_workflow(&spec)?;

    let global_dir = global_workflows_dir(data_dir);
    let ws_dir = workspace_workflows_dir(workspace_dir);
    let same_scope_dir = paths_refer_to_same_dir(&global_dir, &ws_dir);
    let (dir, other_dir, src) = match (workspace_scope, same_scope_dir) {
        (true, false) => (ws_dir, global_dir, WorkflowSource::Workspace),
        (true, true) => (global_dir.clone(), global_dir, WorkflowSource::Global),
        (false, _) => (global_dir, ws_dir, WorkflowSource::Global),
    };
    let target = dir.join(format!("{}.json", spec.slug));
    let other_target = other_dir.join(format!("{}.json", spec.slug));
    let preserved_sid = std::fs::read_to_string(&target)
        .or_else(|_| match same_scope_dir {
            true => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
            false => std::fs::read_to_string(&other_target),
        })
        .ok()
        .and_then(|raw| serde_json::from_str::<WorkflowSpec>(&raw).ok())
        .and_then(|old| old.stable_id)
        .filter(|s| !s.trim().is_empty());
    spec.stable_id = spec
        .stable_id
        .filter(|s| !s.trim().is_empty())
        .or(preserved_sid)
        .or_else(|| Some(new_stable_context_id()));
    spec.source = src;
    spec.updated_at = Some(Utc::now().to_rfc3339());

    if let Some(reason) = snapshot_reason {
        let _ = snapshot_workflow_before_edit(data_dir, &target, &spec.slug, reason);
    }
    std::fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(&spec)
        .map_err(|e| ZenkoError::Tool(format!("failed to serialize workflow: {e}")))?;
    write_owner_only_atomic(&target, &bytes)?;
    // Clean up shadowed copy in the other scope ONLY when Global and Workspace resolve to
    // distinct directories (never delete the file just saved when `workspace_dir == $HOME`).
    if !same_scope_dir && other_target.is_file() {
        let _ = snapshot_workflow_before_edit(data_dir, &other_target, &spec.slug, "scope_move");
        let _ = std::fs::remove_file(&other_target);
    }
    Ok(spec)
}

/// Surgical partial update over an existing workflow (metadata, triggers, status, stage upserts
/// and removals) preserving untouched fields and recording a `.history/` version snapshot.
pub fn patch_workflow(
    data_dir: &Path,
    workspace_dir: &Path,
    raw_slug: &str,
    patch: WorkflowPatchSpec,
    known_secrets: &[String],
) -> Result<(WorkflowSpec, Option<WorkflowVersionSnapshot>)> {
    let slug = sanitize_workflow_slug(raw_slug)?;
    let mut spec = get_workflow(data_dir, workspace_dir, &slug).ok_or_else(|| {
        ZenkoError::NotFound(format!("workflow `{slug}` not found"))
    })?;
    let ws_scope = spec.source == WorkflowSource::Workspace;
    let existing_path = match ws_scope {
        true => workspace_workflows_dir(workspace_dir).join(format!("{slug}.json")),
        false => global_workflows_dir(data_dir).join(format!("{slug}.json")),
    };
    let snap = snapshot_workflow_before_edit(data_dir, &existing_path, &slug, "patch")?;

    if let Some(name) = patch.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        spec.name = name.to_string();
    }
    if let Some(desc) = patch
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        spec.description = desc.to_string();
    }
    if let Some(trigs) = patch.triggers {
        spec.triggers = trigs;
    }
    for t in &patch.add_triggers {
        let clean = t.trim();
        if !clean.is_empty() && !spec.triggers.iter().any(|x| x.eq_ignore_ascii_case(clean)) {
            spec.triggers.push(clean.to_string());
        }
    }
    if !patch.remove_triggers.is_empty() {
        spec.triggers.retain(|x| {
            !patch
                .remove_triggers
                .iter()
                .any(|r| x.eq_ignore_ascii_case(r.trim()))
        });
    }
    if let Some(st) = patch.status {
        spec.status = st;
    }
    if let Some(cp) = patch.auto_checkpoint {
        spec.auto_checkpoint = cp;
    }
    if let Some(rb) = patch.rollback_on_failure {
        spec.rollback_on_failure = rb;
    }
    if !patch.remove_stage_ids.is_empty() {
        spec.stages.retain(|st| {
            !patch
                .remove_stage_ids
                .iter()
                .any(|rid| st.id.eq_ignore_ascii_case(rid.trim()))
        });
    }
    for up in patch.upsert_stages {
        if let Some(slot) = spec
            .stages
            .iter_mut()
            .find(|s| s.id.eq_ignore_ascii_case(&up.id))
        {
            *slot = up;
        } else {
            spec.stages.push(up);
        }
    }
    let saved = save_workflow_inner(
        data_dir,
        workspace_dir,
        spec,
        ws_scope,
        known_secrets,
        None,
    )?;
    Ok((saved, snap))
}

/// Sets workflow lifecycle status (`Active` | `Draft` | `Archived`) across Workspace, Global, or
/// Builtin (persisting built-in archive/restore & workspace approval cleanly in `.overrides.json`).
pub fn set_workflow_status(
    data_dir: &Path,
    workspace_dir: &Path,
    raw_slug: &str,
    status: WorkflowStatus,
) -> Result<WorkflowSpec> {
    let slug = sanitize_workflow_slug(raw_slug)?;
    let ws_dir = workspace_workflows_dir(workspace_dir);
    let gl_dir = global_workflows_dir(data_dir);
    let same_scope_dir = paths_refer_to_same_dir(&ws_dir, &gl_dir);
    let ws_path = ws_dir.join(format!("{slug}.json"));
    let gl_path = gl_dir.join(format!("{slug}.json"));
    let has_ws = !same_scope_dir && ws_path.is_file();
    let has_gl = gl_path.is_file();
    if has_ws || has_gl {
        let (target, src) = match (has_ws, has_gl) {
            (true, _) => (ws_path, WorkflowSource::Workspace),
            (false, true) => (gl_path, WorkflowSource::Global),
            (false, false) => unreachable!(),
        };
        let raw = std::fs::read_to_string(&target)?;
        let mut spec: WorkflowSpec = serde_json::from_str(&raw)
            .map_err(|e| ZenkoError::Tool(format!("corrupt workflow `{slug}`: {e}")))?;
        let _ = validate_and_order_workflow(&spec)?;
        let _ = snapshot_workflow_before_edit(data_dir, &target, &slug, status.as_str());
        spec.status = status;
        spec.source = src;
        spec.updated_at = Some(Utc::now().to_rfc3339());
        let bytes = serde_json::to_vec_pretty(&spec)
            .map_err(|e| ZenkoError::Tool(format!("failed to serialize workflow: {e}")))?;
        write_owner_only_atomic(&target, &bytes)?;
        if src == WorkflowSource::Workspace {
            let mut ov = read_workflow_overrides(data_dir);
            match status {
                WorkflowStatus::Active => {
                    ov.approved_workspace_workflows.insert(slug);
                }
                WorkflowStatus::Draft | WorkflowStatus::Archived => {
                    ov.approved_workspace_workflows.remove(&slug);
                }
            }
            let _ = write_workflow_overrides(data_dir, &ov);
        }
        return Ok(spec);
    }

    if let Some(mut builtin) = builtin_workflows()
        .into_iter()
        .chain(crate::starter_packs::auto_active_starter_workflows(workspace_dir))
        .find(|w| w.slug == slug)
    {
        let mut ov = read_workflow_overrides(data_dir);
        match status {
            WorkflowStatus::Archived => {
                ov.disabled_builtins.insert(slug);
            }
            WorkflowStatus::Active | WorkflowStatus::Draft => {
                ov.disabled_builtins.remove(&slug);
            }
        }
        write_workflow_overrides(data_dir, &ov)?;
        builtin.status = status;
        return Ok(builtin);
    }

    Err(ZenkoError::NotFound(format!(
        "workflow `{slug}` not found on disk or in built-in registry"
    )))
}

/// Activates a `Draft` workflow into `Active` status after re-validating its DAG.
pub fn approve_workflow(
    data_dir: &Path,
    workspace_dir: &Path,
    raw_slug: &str,
) -> Result<WorkflowSpec> {
    set_workflow_status(data_dir, workspace_dir, raw_slug, WorkflowStatus::Active)
}

/// Removes a custom workflow JSON file from Workspace and/or Global directory after saving a
/// `.history/` backup (built-ins cannot be deleted; use `archive` instead).
pub fn delete_workflow(data_dir: &Path, workspace_dir: &Path, raw_slug: &str) -> Result<bool> {
    let slug = sanitize_workflow_slug(raw_slug)?;
    let ws_dir = workspace_workflows_dir(workspace_dir);
    let gl_dir = global_workflows_dir(data_dir);
    let same_scope_dir = paths_refer_to_same_dir(&ws_dir, &gl_dir);
    let ws_path = ws_dir.join(format!("{slug}.json"));
    let gl_path = gl_dir.join(format!("{slug}.json"));
    let mut deleted = false;
    if !same_scope_dir && ws_path.is_file() {
        let _ = snapshot_workflow_before_edit(data_dir, &ws_path, &slug, "delete");
        std::fs::remove_file(&ws_path)?;
        deleted = true;
    }
    if gl_path.is_file() {
        let _ = snapshot_workflow_before_edit(data_dir, &gl_path, &slug, "delete");
        std::fs::remove_file(&gl_path)?;
        deleted = true;
    }
    if deleted {
        return Ok(true);
    }
    if builtin_workflows().iter().any(|w| w.slug == slug) {
        return Err(ZenkoError::PolicyDenied(format!(
            "built-in workflow `{slug}` cannot be deleted; archive it with `archive` instead"
        )));
    }
    Ok(false)
}

/// Renders a workflow into crisp structured Markdown for unified `zenko://workflows/<slug>` L0/L1/L2 viewing.
pub fn render_workflow_markdown(
    spec: &WorkflowSpec,
    telemetry: Option<&WorkflowTelemetry>,
) -> String {
    let mut out = format!(
        "# {} (`{}`)\n\n{}\n\n- **Source:** {} | **Status:** {} | **Stages:** {}\n",
        spec.name,
        spec.slug,
        spec.description,
        spec.source.as_str(),
        spec.status.as_str(),
        spec.stages.len()
    );
    if let Some(ref sid) = spec.stable_id {
        out.push_str(&format!("- **Stable ID:** `{sid}`\n"));
    }
    if !spec.triggers.is_empty() {
        out.push_str(&format!("- **Triggers:** {}\n", spec.triggers.join(", ")));
    }
    if spec.auto_checkpoint || spec.rollback_on_failure {
        out.push_str(&format!(
            "- **Safety:** auto_checkpoint={} | rollback_on_failure={}\n",
            spec.auto_checkpoint, spec.rollback_on_failure
        ));
    }
    if let Some(tel) = telemetry
        && tel.total_runs > 0
    {
        out.push_str(&format!(
            "- **Telemetry:** {} runs, {:.0}% pass rate, {} total retries, avg {}ms\n",
            tel.total_runs,
            tel.pass_rate * 100.0,
            tel.total_retries,
            tel.avg_duration_ms
        ));
    }
    out.push_str("\n## Stage DAG\n");
    let waves = validate_and_partition_workflow_waves(spec)
        .unwrap_or_else(|_| vec![(0..spec.stages.len()).collect()]);
    let mut step_num = 0usize;
    for (wave_idx, wave) in waves.into_iter().enumerate() {
        let wave_tag = match wave.len() > 1 {
            true => format!("Wave {} (parallel x{})", wave_idx + 1, wave.len()),
            false => format!("Wave {}", wave_idx + 1),
        };
        for idx in wave {
            step_num += 1;
            let st = &spec.stages[idx];
            let deps = match st.depends_on.is_empty() {
                true => "root".to_string(),
                false => format!("after {}", st.depends_on.join(", ")),
            };
            let tier_tag = st
                .model_tier
                .map(|t| format!(" · tier={}", t.as_str()))
                .unwrap_or_default();
            out.push_str(&format!(
                "{step_num}. **{}** (`{}` · `{}`{tier_tag} · {wave_tag} · {deps})\n",
                st.title,
                st.id,
                st.kind.as_str()
            ));
            match st.kind {
                WorkflowStageKind::Deterministic | WorkflowStageKind::VerifyGate => {
                    out.push_str(&format!("   - Command: `{}`\n", st.command.join(" ")));
                    if let Some(ref repair) = st.on_fail_stage {
                        out.push_str(&format!(
                            "   - On Failure: route back to `{repair}` (max {} retries)\n",
                            st.max_retries
                        ));
                    }
                }
                WorkflowStageKind::ParallelFanOut => {
                    for cmd in &st.parallel_commands {
                        out.push_str(&format!("   - Parallel: `{}`\n", cmd.join(" ")));
                    }
                }
                WorkflowStageKind::AgentLoop => {
                    if let Some(ref sk) = st.skill_slug {
                        out.push_str(&format!("   - Skill: `zenko://skills/{sk}`\n"));
                    }
                    if !st.allowed_tools.is_empty() {
                        out.push_str(&format!("   - Scoped Tools: {}\n", st.allowed_tools.join(", ")));
                    }
                    if let Some(ref p) = st.prompt {
                        out.push_str(&format!("   - Goal: {}\n", compact_preview(p, 220)));
                    }
                }
            }
        }
    }
    out
}

fn contains_phrase_word_bounded(haystack_lower: &str, needle_lower: &str) -> bool {
    let needle = needle_lower.trim();
    if needle.is_empty() || haystack_lower.len() < needle.len() {
        return false;
    }
    let bytes = haystack_lower.as_bytes();
    let mut offset = 0usize;
    while let Some(rel) = haystack_lower[offset..].find(needle) {
        let start = offset + rel;
        let end = start + needle.len();
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        offset = start.saturating_add(1);
    }
    false
}

/// Zero-LLM deterministic workflow matcher for Turn-0 automatic orchestrator recommendations.
/// Combines word-bounded exact triggers/slugs, stopword-filtered overlap, and pass-rate reliability.
pub fn match_relevant_workflows(
    data_dir: &Path,
    workspace_dir: &Path,
    prompt: &str,
    telemetry: &HashMap<String, WorkflowTelemetry>,
    limit: usize,
) -> Vec<(WorkflowSpec, f64)> {
    match_relevant_workflows_with_policy(data_dir, workspace_dir, prompt, telemetry, limit, true)
}

/// Policy-aware Turn-0 workflow matcher honoring `allow_workspace_overrides`, short prompts
/// (`>= WORKFLOW_MATCH_MIN_CHARS`), word-bounded trigger/slug matches, and observed pass rates.
pub fn match_relevant_workflows_with_policy(
    data_dir: &Path,
    workspace_dir: &Path,
    prompt: &str,
    telemetry: &HashMap<String, WorkflowTelemetry>,
    limit: usize,
    allow_workspace_overrides: bool,
) -> Vec<(WorkflowSpec, f64)> {
    let lower_prompt = prompt.trim().to_ascii_lowercase();
    if lower_prompt.len() < zenko_core::WORKFLOW_MATCH_MIN_CHARS || limit == 0 {
        return Vec::new();
    }
    let q_terms: BTreeSet<String> = filter_query_terms(prompt).into_iter().collect();
    let mut scored: Vec<(WorkflowSpec, f64)> = Vec::new();

    for wf in list_workflows_with_policy(data_dir, workspace_dir, allow_workspace_overrides) {
        if wf.status != WorkflowStatus::Active {
            continue;
        }
        let slug_hit = contains_phrase_word_bounded(&lower_prompt, &wf.slug.to_ascii_lowercase());
        let trigger_hit = slug_hit
            || wf.triggers.iter().any(|t| {
                let clean = t.trim().to_ascii_lowercase();
                !clean.is_empty() && contains_phrase_word_bounded(&lower_prompt, &clean)
            });
        let hay = format!(
            "{} {} {} {}",
            wf.slug,
            wf.name,
            wf.description,
            wf.triggers.join(" ")
        );
        let wf_terms: BTreeSet<String> = filter_query_terms(&hay).into_iter().collect();
        let overlap = match q_terms.is_empty() || wf_terms.is_empty() {
            true => 0.0,
            false => {
                let hits = q_terms.intersection(&wf_terms).count() as f64;
                hits / (q_terms.len().min(6) as f64)
            }
        };
        let mut score = match (slug_hit, trigger_hit) {
            (true, _) => 0.72 + 0.28 * overlap,
            (false, true) => 0.58 + 0.35 * overlap,
            (false, false) => 0.72 * overlap,
        };
        if let Some(tel) = telemetry.get(&wf.slug)
            && tel.total_runs >= 2
        {
            let reliability = (0.75 + 0.45 * tel.pass_rate).clamp(0.60, 1.20);
            score *= reliability;
        }
        if score >= zenko_core::WORKFLOW_MATCH_MIN_SCORE {
            scored.push((wf, score));
        }
    }

    scored.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.slug.cmp(&b.0.slug))
    });
    scored.truncate(limit);
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_dag_validator_orders_acyclic_dags_and_rejects_cycles() {
        for wf in builtin_workflows() {
            let order = validate_and_order_workflow(&wf).expect("builtin workflow valid");
            assert_eq!(order.len(), wf.stages.len());
        }

        let cyclic = WorkflowSpec {
            slug: "bad-cycle".into(),
            stable_id: None,
            name: "Cyclic".into(),
            description: "Should fail".into(),
            triggers: Vec::new(),
            status: WorkflowStatus::Active,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "a".into(),
                    title: "A".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["b".into()],
                    command: vec!["git".into(), "status".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "b".into(),
                    title: "B".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["a".into()],
                    command: vec!["git".into(), "status".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        };
        assert!(validate_and_order_workflow(&cyclic).is_err());

        // Diamond DAG partitions into parallel Wave 2 `[branch_a, branch_b]`
        let diamond = WorkflowSpec {
            slug: "diamond-waves".into(),
            stable_id: None,
            name: "Diamond".into(),
            description: "Parallel branches".into(),
            triggers: Vec::new(),
            status: WorkflowStatus::Active,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "root".into(),
                    title: "Root".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: Vec::new(),
                    command: vec!["git".into(), "status".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "branch_a".into(),
                    title: "Branch A".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["root".into()],
                    command: vec!["git".into(), "status".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "branch_b".into(),
                    title: "Branch B".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["root".into()],
                    command: vec!["git".into(), "diff".into(), "--stat".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
                WorkflowStage {
                    id: "join".into(),
                    title: "Join".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["branch_a".into(), "branch_b".into()],
                    command: vec!["git".into(), "diff".into(), "--check".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        };
        let waves = validate_and_partition_workflow_waves(&diamond).expect("diamond waves");
        assert_eq!(waves, vec![vec![0], vec![1, 2], vec![3]]);
    }

    #[test]
    fn workflow_storage_roundtrips_precedence_approval_and_matching() {
        let root = std::env::temp_dir().join(format!("zenko_wf_store_{}", zenko_core::new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");

        let draft = WorkflowSpec {
            slug: "Custom Lint Gate".into(),
            stable_id: None,
            name: "Custom Lint Gate".into(),
            description: "Runs clippy and verifies clean workspace diff.".into(),
            triggers: vec!["clippy lint".into(), "lint gate".into()],
            status: WorkflowStatus::Draft,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::Dream,
            auto_checkpoint: true,
            rollback_on_failure: false,
            stages: vec![WorkflowStage {
                id: "check".into(),
                title: "Check".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["git".into(), "status".into(), "--short".into()],
                parallel_commands: Vec::new(),
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            }],
            updated_at: None,
        };

        let saved = save_workflow(&data_dir, &ws_dir, draft, true, &[]).expect("save draft");
        assert_eq!(saved.slug, "custom-lint-gate");
        assert!(saved.stable_id.as_deref().is_some_and(|s| s.starts_with("ctx_")));
        // Draft workflows are NOT recommended until approved
        let pre = match_relevant_workflows(
            &data_dir,
            &ws_dir,
            "Please run clippy lint gate on this repo",
            &HashMap::new(),
            3,
        );
        assert!(pre.iter().all(|(w, _)| w.slug != "custom-lint-gate"));

        let approved = approve_workflow(&data_dir, &ws_dir, "custom-lint-gate").expect("approve");
        assert_eq!(approved.status, WorkflowStatus::Active);
        assert_eq!(approved.stable_id, saved.stable_id);

        let post = match_relevant_workflows(
            &data_dir,
            &ws_dir,
            "Please run clippy lint gate on this repo",
            &HashMap::new(),
            3,
        );
        assert!(post.iter().any(|(w, _)| w.slug == "custom-lint-gate"));
        assert!(delete_workflow(&data_dir, &ws_dir, "custom-lint-gate").expect("delete"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn phase2_workflow_dag_strict_validation_patch_archive_rollback_and_trust_policy() {
        let root = std::env::temp_dir().join(format!("zenko_wf_p2_{}", zenko_core::new_id()));
        let data_dir = root.join("data");
        let ws_dir = root.join("ws");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");

        // 1. Reject rollback_on_failure without auto_checkpoint
        let bad_rb = WorkflowSpec {
            slug: "bad-rb".into(),
            stable_id: None,
            name: "Bad Rollback".into(),
            description: "Invalid".into(),
            triggers: Vec::new(),
            status: WorkflowStatus::Active,
            source: WorkflowSource::Global,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: true,
            stages: vec![WorkflowStage {
                id: "s1".into(),
                title: "S1".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["git".into(), "status".into()],
                parallel_commands: Vec::new(),
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            }],
            updated_at: None,
        };
        assert!(validate_and_partition_workflow_waves(&bad_rb).is_err());

        // 2. Reject on_fail_stage targeting a non-earlier wave (same/later wave)
        let bad_backedge = WorkflowSpec {
            slug: "bad-backedge".into(),
            stable_id: None,
            name: "Bad Backedge".into(),
            description: "Invalid".into(),
            triggers: Vec::new(),
            status: WorkflowStatus::Active,
            source: WorkflowSource::Global,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![
                WorkflowStage {
                    id: "gate".into(),
                    title: "Gate".into(),
                    kind: WorkflowStageKind::VerifyGate,
                    depends_on: Vec::new(),
                    command: vec!["git".into(), "status".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: Some("later".into()),
                    max_retries: 1,
                },
                WorkflowStage {
                    id: "later".into(),
                    title: "Later".into(),
                    kind: WorkflowStageKind::Deterministic,
                    depends_on: vec!["gate".into()],
                    command: vec!["git".into(), "diff".into()],
                    parallel_commands: Vec::new(),
                    prompt: None,
                    skill_slug: None,
                    allowed_tools: Vec::new(),
                    max_iterations: None,
                    model_tier: None,
                    on_fail_stage: None,
                    max_retries: 0,
                },
            ],
            updated_at: None,
        };
        assert!(validate_and_partition_workflow_waves(&bad_backedge).is_err());

        // 3. Patch creates snapshot, rollback restores prior spec
        let base_wf = WorkflowSpec {
            slug: "release-check".into(),
            stable_id: None,
            name: "Release Check v1".into(),
            description: "v1".into(),
            triggers: vec!["release check".into()],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Global,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![WorkflowStage {
                id: "status".into(),
                title: "Status".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["git".into(), "status".into()],
                parallel_commands: Vec::new(),
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            }],
            updated_at: None,
        };
        save_workflow(&data_dir, &ws_dir, base_wf, false, &[]).expect("save v1");
        let (patched, snap) = patch_workflow(
            &data_dir,
            &ws_dir,
            "release-check",
            WorkflowPatchSpec {
                name: Some("Release Check v2".into()),
                add_triggers: vec!["ship gate".into()],
                ..WorkflowPatchSpec::default()
            },
            &[],
        )
        .expect("patch v2");
        assert_eq!(patched.name, "Release Check v2");
        assert!(patched.triggers.iter().any(|t| t == "ship gate"));
        let snap_id = snap.expect("snapshot").id;
        assert!(!list_workflow_snapshots(&data_dir, Some("release-check")).expect("snaps").is_empty());

        let restored = rollback_workflow(&data_dir, &ws_dir, &snap_id, &[]).expect("rollback");
        assert_eq!(restored.name, "Release Check v1");

        // 4. Built-in workflows archive via .overrides.json and refuse delete
        let first_builtin = builtin_workflows().into_iter().next().expect("builtin").slug;
        let archived = set_workflow_status(&data_dir, &ws_dir, &first_builtin, WorkflowStatus::Archived)
            .expect("archive builtin");
        assert_eq!(archived.status, WorkflowStatus::Archived);
        assert!(delete_workflow(&data_dir, &ws_dir, &first_builtin).is_err());

        // 5. Workspace workflow trust policy fail-closed when allow_workspace_overrides=false
        let ws_wf = WorkflowSpec {
            slug: "untrusted-ws".into(),
            stable_id: None,
            name: "Untrusted WS".into(),
            description: "Workspace workflow".into(),
            triggers: vec!["untrusted".into()],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: restored.stages.clone(),
            updated_at: None,
        };
        save_workflow(&data_dir, &ws_dir, ws_wf, true, &[]).expect("save ws wf");
        let untrusted_list = list_workflows_with_policy(&data_dir, &ws_dir, false);
        let found = untrusted_list
            .iter()
            .find(|w| w.slug == "untrusted-ws")
            .expect("ws wf listed");
        assert_eq!(found.status, WorkflowStatus::Draft);

        // 6. Phase 3: short prompts ("run ci", "fix bug") match word-bounded triggers without substring collisions
        let ci_wf = WorkflowSpec {
            slug: "run-ci".into(),
            stable_id: None,
            name: "Run CI".into(),
            description: "Quick CI verification".into(),
            triggers: vec!["ci".into(), "fix bug".into()],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Global,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: restored.stages.clone(),
            updated_at: None,
        };
        save_workflow(&data_dir, &ws_dir, ci_wf, false, &[]).expect("save ci");
        let short_hits = match_relevant_workflows_with_policy(
            &data_dir,
            &ws_dir,
            "run ci",
            &HashMap::new(),
            3,
            false,
        );
        assert!(
            short_hits.iter().any(|(w, _)| w.slug == "run-ci"),
            "short 6-char prompt 'run ci' must match active workflow"
        );
        let substr_noise = match_relevant_workflows_with_policy(
            &data_dir,
            &ws_dir,
            "explain special decisions",
            &HashMap::new(),
            3,
            false,
        );
        assert!(
            !substr_noise.iter().any(|(w, _)| w.slug == "run-ci"),
            "trigger 'ci' must not substring-match inside 'special'/'decisions'"
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn home_workspace_same_dir_never_self_deletes_saved_or_rolled_back_workflow() {
        // Reproduce `workspace_dir == $HOME` + `data_dir == $HOME/.zenko` where
        // `workspace_workflows_dir(workspace_dir)` resolves to `<data_dir>/workflows`.
        let home_dir = std::env::temp_dir().join(format!(
            "zenko_wf_home_overlap_{}",
            zenko_core::new_id()
        ));
        let data_dir = home_dir.join(".zenko");
        std::fs::create_dir_all(&data_dir).expect("mkdir .zenko");

        let make_spec = |slug: &str, desc: &str| WorkflowSpec {
            slug: slug.into(),
            stable_id: None,
            name: "Home Smoke".into(),
            description: desc.into(),
            triggers: vec!["home smoke".into()],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Global,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![WorkflowStage {
                id: "check".into(),
                title: "Check".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["echo".into(), "ok".into()],
                parallel_commands: Vec::new(),
                prompt: None,
                skill_slug: None,
                allowed_tools: Vec::new(),
                max_iterations: None,
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            }],
            updated_at: None,
        };

        // Both global (`workspace_scope=false`) and workspace (`workspace_scope=true`) saves must
        // keep the saved file on disk and remain immediately retrievable & Global-scoped.
        let saved_global =
            save_workflow(&data_dir, &home_dir, make_spec("home-global-wf", "v1"), false, &[])
                .expect("save global wf under $HOME");
        assert_eq!(saved_global.source, WorkflowSource::Global);
        let fetched = get_workflow_with_policy(&data_dir, &home_dir, "home-global-wf", false)
            .expect("saved workflow must remain retrievable immediately");
        assert_eq!(fetched.status, WorkflowStatus::Active);
        assert_eq!(fetched.source, WorkflowSource::Global);

        let saved_ws =
            save_workflow(&data_dir, &home_dir, make_spec("home-ws-wf", "v1"), true, &[])
                .expect("save workspace wf under $HOME");
        assert_eq!(saved_ws.source, WorkflowSource::Global);
        assert!(
            get_workflow_with_policy(&data_dir, &home_dir, "home-ws-wf", false).is_some(),
            "workspace_scope save under $HOME must not self-delete"
        );

        // Saving v2 + rolling back to v1 snapshot must leave workflow intact on disk.
        let _ = save_workflow(&data_dir, &home_dir, make_spec("home-global-wf", "v2"), false, &[])
            .expect("save v2");
        let snaps = list_workflow_snapshots(&data_dir, Some("home-global-wf"))
            .expect("list snapshots");
        assert!(!snaps.is_empty(), "v2 overwrite must create a rollback snapshot");
        let restored = rollback_workflow(&data_dir, &home_dir, &snaps[0].id, &[])
            .expect("rollback must succeed");
        assert_eq!(restored.description, "v1");
        assert!(
            get_workflow_with_policy(&data_dir, &home_dir, "home-global-wf", false).is_some(),
            "rolled-back workflow must remain on disk under $HOME"
        );

        let _ = std::fs::remove_dir_all(home_dir);
    }
}
