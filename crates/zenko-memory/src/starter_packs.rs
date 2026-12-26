//! Stack-Aware Curated Starter Capability Packs (`zenko pack recommend` / `zenko pack install`).
//!
//! Instead of loading hundreds of generic skills into every prompt, Zenko deterministically
//! detects the active repository's language/framework stack from manifest files (`Cargo.toml`,
//! `package.json`, `tsconfig.json`, `pyproject.toml`, `go.mod`, `Dockerfile`, ...) and offers
//! 5 token-lean, `skill_lint`-verified starter Capability Packs installable selectively
//! (skills-only, workflows-only, or full bundle) through the exact same triple-gate
//! `import_capability_pack` security pipeline (Kahn DAG + ExecPolicy + skill lint + Draft staging).

use crate::snapshot::{SkillDoc, SnapshotManager, estimate_tokens};
use crate::workflows::list_workflows;
use chrono::Utc;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CAPABILITY_PACK_SCHEMA_VERSION, CapabilityPack, CapabilityPackSkill, Result,
    STARTER_PACK_SCAN_SUBDIRS, SkillAuthor, SkillSource, SkillStatus, SkillsConfig,
    StarterPackRecommendationReport, StarterPackSummary, WorkflowSource, WorkflowSpec,
    WorkflowStage, WorkflowStageKind, WorkflowStatus, ZenkoError,
};

struct StarterPackMeta {
    id: &'static str,
    name: &'static str,
    stack_tag: &'static str,
    tagline: &'static str,
    description: &'static str,
    markers: &'static [&'static str],
    build_fn: fn(Option<&str>) -> CapabilityPack,
}

const STARTER_PACK_CATALOG: &[StarterPackMeta] = &[
    StarterPackMeta {
        id: "rust-core",
        name: "Rust Core Engineering",
        stack_tag: "rust",
        tagline: "Zero-unwrap safety discipline + Cargo check/test/clippy DAG",
        description: "Lean Rust engineering skill (error safety, trait/enum dispatch, low-RAM hygiene) paired with a 3-stage Cargo verification workflow.",
        markers: &["Cargo.toml"],
        build_fn: build_rust_core_pack,
    },
    StarterPackMeta {
        id: "typescript-web",
        name: "TypeScript & WebUI",
        stack_tag: "typescript",
        tagline: "Strict TS & React hook discipline + build/typecheck workflow",
        description: "Strict TypeScript/React engineering playbook (zero implicit any, stable hook deps, lean state) paired with an npm/tsc verification DAG.",
        markers: &["tsconfig.json", "package.json", "vite.config.ts", "next.config.ts", "next.config.mjs"],
        build_fn: build_typescript_web_pack,
    },
    StarterPackMeta {
        id: "python-backend",
        name: "Python Backend & Services",
        stack_tag: "python",
        tagline: "Typed Python hygiene + ruff/pytest verification DAG",
        description: "Modern Python engineering playbook (type hints, safe subprocess/async patterns, clean packaging) paired with a ruff + pytest verification workflow.",
        markers: &["pyproject.toml", "requirements.txt", "setup.py", "uv.lock"],
        build_fn: build_python_backend_pack,
    },
    StarterPackMeta {
        id: "go-service",
        name: "Go Services & Concurrency",
        stack_tag: "go",
        tagline: "Idiomatic Go error wrapping & concurrency + go vet/race-test DAG",
        description: "Idiomatic Go service playbook (context cancellation, explicit error wrapping, small interfaces) paired with a go vet + race-detector test DAG.",
        markers: &["go.mod"],
        build_fn: build_go_service_pack,
    },
    StarterPackMeta {
        id: "security-review",
        name: "Security Differential Review",
        stack_tag: "security",
        tagline: "OWASP/auth/secret/SSRF diff checklist + git hygiene gate",
        description: "Focused security differential review skill covering injection, auth boundaries, SSRF, and secret hygiene paired with a fast git-status/diff check workflow.",
        markers: &["Dockerfile", "docker-compose.yml", "zenko.toml", ".github"],
        build_fn: build_security_review_pack,
    },
];

fn make_pack(
    id: &str,
    description: &str,
    skills: Vec<CapabilityPackSkill>,
    workflows: Vec<WorkflowSpec>,
) -> CapabilityPack {
    CapabilityPack {
        schema_version: CAPABILITY_PACK_SCHEMA_VERSION,
        name: id.to_string(),
        description: description.to_string(),
        exported_at: Utc::now(),
        zenko_version: env!("CARGO_PKG_VERSION").to_string(),
        workflows,
        skills,
        okf_concepts: Vec::new(),
        research_bundle: None,
        relations: Vec::new(),
    }
}

fn make_verify_stage(
    id: &str,
    title: &str,
    command: &[&str],
    depends_on: &[&str],
) -> WorkflowStage {
    WorkflowStage {
        id: id.to_string(),
        title: title.to_string(),
        kind: WorkflowStageKind::VerifyGate,
        depends_on: depends_on.iter().map(|s| (*s).to_string()).collect(),
        command: command.iter().map(|s| (*s).to_string()).collect(),
        parallel_commands: Vec::new(),
        prompt: None,
        skill_slug: None,
        allowed_tools: Vec::new(),
        max_iterations: None,
        model_tier: None,
        on_fail_stage: None,
        max_retries: 0,
    }
}

fn make_starter_workflow(
    slug: &str,
    name: &str,
    description: &str,
    triggers: &[&str],
    auto_checkpoint: bool,
    stages: Vec<WorkflowStage>,
) -> WorkflowSpec {
    WorkflowSpec {
        slug: slug.to_string(),
        stable_id: None,
        name: name.to_string(),
        description: description.to_string(),
        triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
        status: WorkflowStatus::Draft,
        source: WorkflowSource::Workspace,
        author: SkillAuthor::Builtin,
        auto_checkpoint,
        rollback_on_failure: false,
        stages,
        updated_at: None,
    }
}

fn build_rust_core_pack(subdir: Option<&str>) -> CapabilityPack {
    let skill = CapabilityPackSkill {
        slug: "rust-safety-discipline".into(),
        stable_id: None,
        name: "Rust Safety & Idiomatic Engineering".into(),
        description: "Production Rust discipline: zero unwrap/expect in non-test code, enum/match dispatch, borrowed slices, and cargo check/test verification.".into(),
        content: "# Rust Safety & Idiomatic Engineering\n\n\
            ## Non-Negotiable Rules\n\
            - Never use `.unwrap()` or `.expect()` in production paths; propagate typed errors with `?`, `ok_or_else`, or explicit `match` fallbacks.\n\
            - Prefer exhaustive `match` dispatch, declarative lookup tables, and iterators over long `if/else` ladders.\n\
            - Borrow slices (`&str`, `&[T]`, `&Path`) in function signatures instead of unnecessary `Clone`/heap allocations.\n\
            - Keep unsafe blocks minimal, documented with a `// SAFETY:` invariant, or avoid `unsafe` entirely.\n\n\
            ## Verification Loop\n\
            1. Run `cargo check --workspace` after structural edits.\n\
            2. Run targeted `cargo test -p <crate>` for changed modules, then full workspace tests before finishing.\n".into(),
        triggers: vec![
            "rust compile error".into(),
            "cargo check workspace".into(),
            "refactor rust crate".into(),
            "fix borrow checker".into(),
        ],
        allowed_tools: Vec::new(),
        subfiles: Vec::new(),
    };
    let stages = match subdir {
        Some(dir) => {
            let manifest = format!("{dir}/Cargo.toml");
            vec![
                make_verify_stage("check", "Workspace Typecheck", &["cargo", "check", "--manifest-path", &manifest], &[]),
                make_verify_stage("test", "Workspace Unit Tests", &["cargo", "test", "--manifest-path", &manifest], &["check"]),
                make_verify_stage("clippy", "Clippy Lint Pass", &["cargo", "clippy", "--manifest-path", &manifest, "--all-targets"], &["test"]),
            ]
        }
        None => vec![
            make_verify_stage("check", "Workspace Typecheck", &["cargo", "check", "--workspace"], &[]),
            make_verify_stage("test", "Workspace Unit Tests", &["cargo", "test", "--workspace"], &["check"]),
            make_verify_stage("clippy", "Clippy Lint Pass", &["cargo", "clippy", "--workspace", "--all-targets"], &["test"]),
        ],
    };
    let wf = make_starter_workflow(
        "rust-verify-dag",
        "Rust Workspace Verify DAG",
        "Deterministic 3-stage Cargo verification pipeline (check -> test -> clippy).",
        &["verify rust workspace", "run cargo check and tests"],
        true,
        stages,
    );
    make_pack(
        "rust-core",
        "Curated Rust engineering discipline skill and Cargo verification DAG.",
        vec![skill],
        vec![wf],
    )
}

fn build_typescript_web_pack(subdir: Option<&str>) -> CapabilityPack {
    let skill = CapabilityPackSkill {
        slug: "ts-strict-engineering".into(),
        stable_id: None,
        name: "TypeScript & React Strict Engineering".into(),
        description: "Strict TypeScript & React discipline: narrow discriminated unions, stable hook dependencies, minimal re-renders, and tsc build verification.".into(),
        content: "# TypeScript & React Strict Engineering\n\n\
            ## Core Rules\n\
            - Avoid unguarded `any` and type assertions (`as Foo`) when a discriminated union or type guard narrows safely.\n\
            - Keep React `useEffect` / `useCallback` / `useMemo` dependency arrays honest and abort stale async fetches on unmount.\n\
            - Derive computed view state with `useMemo` instead of syncing duplicate `useState` copies.\n\
            - Inherit active CSS custom properties / design tokens instead of hardcoding competing hex colors.\n\n\
            ## Verification Loop\n\
            1. Run `tsc --noEmit` (or `npm run build`) to guarantee zero type or bundler errors.\n\
            2. Verify modified UI components compile cleanly without dead imports.\n".into(),
        triggers: vec![
            "typescript type error".into(),
            "react component refactor".into(),
            "vite frontend build".into(),
            "fix tsx hook".into(),
        ],
        allowed_tools: Vec::new(),
        subfiles: Vec::new(),
    };
    let stages = match subdir {
        Some(dir) => {
            let tsconfig = format!("{dir}/tsconfig.json");
            vec![
                make_verify_stage(
                    "typecheck",
                    "TypeScript Check",
                    &["npm", "--prefix", dir, "exec", "--no", "--", "tsc", "--noEmit", "-p", &tsconfig],
                    &[],
                ),
                make_verify_stage("build", "Production Build", &["npm", "--prefix", dir, "run", "build"], &["typecheck"]),
            ]
        }
        None => vec![
            make_verify_stage("typecheck", "TypeScript Check", &["npx", "--no-install", "tsc", "--noEmit"], &[]),
            make_verify_stage("build", "Production Build", &["npm", "run", "build"], &["typecheck"]),
        ],
    };
    let wf = make_starter_workflow(
        "ts-typecheck-build",
        "TypeScript Typecheck & Build",
        "Deterministic TypeScript typecheck followed by production bundle build.",
        &["verify typescript build", "run frontend typecheck"],
        true,
        stages,
    );
    make_pack(
        "typescript-web",
        "Curated strict TypeScript/React skill and typecheck/build verification workflow.",
        vec![skill],
        vec![wf],
    )
}

fn build_python_backend_pack(subdir: Option<&str>) -> CapabilityPack {
    let skill = CapabilityPackSkill {
        slug: "python-clean-backend".into(),
        stable_id: None,
        name: "Python Clean Backend Engineering".into(),
        description: "Modern Python backend discipline: explicit type hints, bounded context managers, argv-only subprocesses, and ruff + pytest verification.".into(),
        content: "# Python Clean Backend Engineering\n\n\
            ## Core Rules\n\
            - Annotate public function signatures and return types clearly using modern Python typing syntax.\n\
            - Never pass untrusted input into `shell=True`; always pass explicit `argv` lists to `subprocess.run`.\n\
            - Catch specific exception classes rather than bare `except:`; never swallow errors silently.\n\
            - Always close files, DB connections, and HTTP clients via `with` / `async with` context managers.\n\n\
            ## Verification Loop\n\
            1. Run `ruff check` for lint & import hygiene.\n\
            2. Run `pytest` on affected test modules before reporting completion.\n".into(),
        triggers: vec![
            "python pytest failure".into(),
            "refactor python module".into(),
            "fastapi backend bug".into(),
            "ruff lint error".into(),
        ],
        allowed_tools: Vec::new(),
        subfiles: Vec::new(),
    };
    let stages = match subdir {
        Some(dir) => vec![
            make_verify_stage("lint", "Ruff Static Lint", &["ruff", "check", dir], &[]),
            make_verify_stage("test", "Pytest Suite", &["pytest", "-q", dir], &["lint"]),
        ],
        None => vec![
            make_verify_stage("lint", "Ruff Static Lint", &["ruff", "check", "."], &[]),
            make_verify_stage("test", "Pytest Suite", &["pytest", "-q"], &["lint"]),
        ],
    };
    let wf = make_starter_workflow(
        "python-quality-dag",
        "Python Ruff & Pytest DAG",
        "Deterministic Python lint (ruff) followed by pytest verification.",
        &["verify python project", "run ruff and pytest"],
        true,
        stages,
    );
    make_pack(
        "python-backend",
        "Curated Python backend discipline skill and ruff/pytest verification workflow.",
        vec![skill],
        vec![wf],
    )
}

fn build_go_service_pack(subdir: Option<&str>) -> CapabilityPack {
    let skill = CapabilityPackSkill {
        slug: "go-idiomatic-service".into(),
        stable_id: None,
        name: "Go Idiomatic Service Engineering".into(),
        description: "Idiomatic Go service engineering: explicit error wrapping (%w), context propagation, race-safe concurrency, and go vet/test -race verification.".into(),
        content: "# Go Idiomatic Service Engineering\n\n\
            ## Core Rules\n\
            - Propagate `context.Context` as the first parameter on I/O and network operations and respect cancellation.\n\
            - Wrap errors with context using `fmt.Errorf(\"...: %w\", err)` instead of discarding or panicking.\n\
            - Define small consumer-side interfaces and keep goroutine lifecycles bounded (WaitGroup / errgroup).\n\n\
            ## Verification Loop\n\
            1. Run `go vet ./...` to catch static correctness issues.\n\
            2. Run `go test -race ./...` to verify concurrency safety.\n".into(),
        triggers: vec![
            "golang build error".into(),
            "go race condition".into(),
            "refactor go service".into(),
            "go test failure".into(),
        ],
        allowed_tools: Vec::new(),
        subfiles: Vec::new(),
    };
    let stages = match subdir {
        Some(dir) => vec![
            make_verify_stage("vet", "Go Static Vet", &["go", "-C", dir, "vet", "./..."], &[]),
            make_verify_stage("test", "Go Race-Detector Tests", &["go", "-C", dir, "test", "-race", "./..."], &["vet"]),
        ],
        None => vec![
            make_verify_stage("vet", "Go Static Vet", &["go", "vet", "./..."], &[]),
            make_verify_stage("test", "Go Race-Detector Tests", &["go", "test", "-race", "./..."], &["vet"]),
        ],
    };
    let wf = make_starter_workflow(
        "go-verify-dag",
        "Go Vet & Race-Test DAG",
        "Deterministic Go static vet followed by race-detector unit tests.",
        &["verify go module", "run go vet and race tests"],
        true,
        stages,
    );
    make_pack(
        "go-service",
        "Curated Go service discipline skill and go vet/race-test verification workflow.",
        vec![skill],
        vec![wf],
    )
}

fn build_security_review_pack(_subdir: Option<&str>) -> CapabilityPack {
    let skill = CapabilityPackSkill {
        slug: "security-diff-checklist".into(),
        stable_id: None,
        name: "Security Differential Review Checklist".into(),
        description: "Focused security audit checklist for diffs and PRs covering auth boundaries, injection, path traversal, SSRF, and credential exposure.".into(),
        content: "# Security Differential Review Checklist\n\n\
            ## Boundary Checklist\n\
            1. **Auth & Access Control:** Verify every new route/handler enforces auth middleware and tenant/ownership checks.\n\
            2. **Injection & Command Safety:** Ensure SQL queries are parameterized and subprocesses use explicit `argv` (never shell-interpolated untrusted input).\n\
            3. **Path & SSRF Boundaries:** Canonicalize user-supplied file paths against allowed roots; block private/metadata IP ranges on outbound fetches.\n\
            4. **Secrets & Logging:** Confirm zero hardcoded tokens, private keys, or unredacted secrets in logs, errors, or exported bundles.\n\
            5. **Error Handling:** Ensure failure paths fail closed (deny by default) without leaking stack traces or internal credentials.\n".into(),
        triggers: vec![
            "security code review".into(),
            "audit pull request diff".into(),
            "check auth vulnerability".into(),
            "review security boundaries".into(),
        ],
        allowed_tools: Vec::new(),
        subfiles: Vec::new(),
    };
    let wf = make_starter_workflow(
        "security-gate-dag",
        "Security Working-Tree Gate",
        "Fast deterministic git status and diff inspection gate before release or merge.",
        &["run security diff gate", "pre-merge hygiene check"],
        false,
        vec![
            make_verify_stage("status", "Git Working Tree Status", &["git", "status", "--short"], &[]),
            make_verify_stage("diffstat", "Git Diff Stat Summary", &["git", "diff", "--stat"], &["status"]),
        ],
    );
    make_pack(
        "security-review",
        "Curated differential security review skill and working-tree inspection workflow.",
        vec![skill],
        vec![wf],
    )
}

fn find_matched_markers(workspace: &Path, markers: &[&str]) -> Vec<String> {
    let mut matched: Vec<String> = Vec::new();
    for m in markers {
        if workspace.join(m).exists() {
            matched.push((*m).to_string());
        }
    }
    for sub in STARTER_PACK_SCAN_SUBDIRS {
        let sub_dir = workspace.join(sub);
        if !sub_dir.is_dir() {
            continue;
        }
        for m in markers {
            if sub_dir.join(m).exists() {
                let rel = format!("{sub}/{m}");
                if !matched.contains(&rel) {
                    matched.push(rel);
                }
            }
        }
    }
    matched
}

fn pack_skill_to_builtin_doc(ps: CapabilityPackSkill) -> SkillDoc {
    let token_estimate = estimate_tokens(&ps.content) + estimate_tokens(&ps.description);
    SkillDoc {
        slug: ps.slug,
        name: ps.name,
        description: ps.description,
        content: ps.content,
        enabled: true,
        status: SkillStatus::Active,
        author: SkillAuthor::Builtin,
        source: SkillSource::Builtin,
        triggers: ps.triggers,
        allowed_tools: ps.allowed_tools,
        paths: Vec::new(),
        context_mode: zenko_core::SkillContextMode::Inline,
        token_estimate,
        subfiles: Vec::new(),
        source_dir: None,
        file_path: None,
    }
}

/// Returns `Some(subdir)` when a stack's markers exist exclusively inside a monorepo
/// subdirectory (e.g. `webui/package.json`) rather than at the workspace root.
fn resolve_stack_subdir(matched: &[String]) -> Option<&str> {
    if matched.iter().any(|m| !m.contains('/')) {
        return None;
    }
    matched
        .first()
        .and_then(|m| m.split('/').next())
        .filter(|s| !s.is_empty())
}

/// Returns virtual built-in skills auto-activated strictly for stacks detected in `workspace`.
/// Zero disk writes, zero unused-stack prompt bloat — overridable/toggleable like any built-in.
pub fn auto_active_starter_skills(workspace: &Path) -> Vec<SkillDoc> {
    let mut out: Vec<SkillDoc> = Vec::new();
    for meta in STARTER_PACK_CATALOG {
        let matched = find_matched_markers(workspace, meta.markers);
        if matched.is_empty() {
            continue;
        }
        let built = (meta.build_fn)(resolve_stack_subdir(&matched));
        for ps in built.skills {
            out.push(pack_skill_to_builtin_doc(ps));
        }
    }
    out
}

/// Returns virtual built-in verification DAG workflows auto-activated strictly for detected stacks.
/// Automatically adapts verify commands when a stack lives in a monorepo subdirectory (e.g. `webui/`).
pub fn auto_active_starter_workflows(workspace: &Path) -> Vec<WorkflowSpec> {
    let mut out: Vec<WorkflowSpec> = Vec::new();
    for meta in STARTER_PACK_CATALOG {
        let matched = find_matched_markers(workspace, meta.markers);
        if matched.is_empty() {
            continue;
        }
        let built = (meta.build_fn)(resolve_stack_subdir(&matched));
        for mut wf in built.workflows {
            wf.status = WorkflowStatus::Active;
            wf.source = WorkflowSource::Builtin;
            out.push(wf);
        }
    }
    out
}

/// Looks up any starter pack skill template by slug (used for built-in toggle/patch resolution).
pub fn find_starter_pack_skill(slug: &str) -> Option<SkillDoc> {
    let want = slug.trim().to_ascii_lowercase();
    for meta in STARTER_PACK_CATALOG {
        let built = (meta.build_fn)(None);
        if let Some(ps) = built
            .skills
            .into_iter()
            .find(|s| s.slug.eq_ignore_ascii_case(&want))
        {
            return Some(pack_skill_to_builtin_doc(ps));
        }
    }
    None
}

/// Returns all starter pack built-in skill templates (used by Zenko Shield tamper verification).
pub fn all_starter_pack_skill_templates() -> Vec<SkillDoc> {
    STARTER_PACK_CATALOG
        .iter()
        .flat_map(|meta| (meta.build_fn)(None).skills.into_iter().map(pack_skill_to_builtin_doc))
        .collect()
}

/// Returns the companion starter-pack skill slug paired with `workflow_slug`, if any
/// (e.g. `rust-verify-dag` -> `rust-safety-discipline`), for declarative context-graph linking.
pub fn starter_pack_companion_skill(workflow_slug: &str) -> Option<String> {
    let want = workflow_slug.trim().to_ascii_lowercase();
    for meta in STARTER_PACK_CATALOG {
        let built = (meta.build_fn)(None);
        if built
            .workflows
            .iter()
            .any(|wf| wf.slug.eq_ignore_ascii_case(&want))
        {
            return built.skills.into_iter().next().map(|s| s.slug);
        }
    }
    None
}

/// Inspects `workspace` manifest files (root + immediate monorepo subdirs, zero heavy traversal)
/// and reports which curated Starter Capability Packs are auto-active for this workspace vs
/// customized on disk vs optional.
pub fn recommend_starter_packs(
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    data_dir: &Path,
    workspace: &Path,
) -> StarterPackRecommendationReport {
    let customized_skills: BTreeSet<String> = snapshots
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.source != SkillSource::Builtin)
        .map(|s| s.slug.to_ascii_lowercase())
        .collect();
    let customized_wfs: BTreeSet<String> = list_workflows(data_dir, workspace)
        .into_iter()
        .filter(|w| w.source != WorkflowSource::Builtin)
        .map(|w| w.slug.to_ascii_lowercase())
        .collect();

    let mut detected_stacks: Vec<String> = Vec::new();
    let mut packs: Vec<StarterPackSummary> = Vec::with_capacity(STARTER_PACK_CATALOG.len());

    for meta in STARTER_PACK_CATALOG {
        let matched = find_matched_markers(workspace, meta.markers);
        let recommended = !matched.is_empty();
        if recommended {
            detected_stacks.push(meta.stack_tag.to_string());
        }
        let built = (meta.build_fn)(resolve_stack_subdir(&matched));
        let skill_slugs: Vec<String> = built.skills.iter().map(|s| s.slug.clone()).collect();
        let workflow_slugs: Vec<String> = built.workflows.iter().map(|w| w.slug.clone()).collect();
        let all_skills_custom = skill_slugs
            .iter()
            .all(|s| customized_skills.contains(&s.to_ascii_lowercase()));
        let all_wfs_custom = workflow_slugs
            .iter()
            .all(|w| customized_wfs.contains(&w.to_ascii_lowercase()));

        packs.push(StarterPackSummary {
            id: meta.id.to_string(),
            name: meta.name.to_string(),
            stack_tag: meta.stack_tag.to_string(),
            tagline: meta.tagline.to_string(),
            description: meta.description.to_string(),
            recommended,
            auto_active: recommended,
            matched_markers: matched,
            skill_slugs,
            workflow_slugs,
            already_installed: all_skills_custom && all_wfs_custom,
        });
    }

    // Order recommended packs first, preserving deterministic catalog order within each group.
    packs.sort_by(|a, b| b.recommended.cmp(&a.recommended));

    StarterPackRecommendationReport {
        workspace_dir: workspace.display().to_string(),
        detected_stacks,
        packs,
    }
}

/// Builds a curated starter `CapabilityPack` by ID, optionally filtered to skills-only or
/// workflows-only for selective installation through `import_capability_pack`.
pub fn build_starter_pack(
    pack_id: &str,
    skills_only: bool,
    workflows_only: bool,
) -> Result<CapabilityPack> {
    build_starter_pack_for_workspace(pack_id, None, skills_only, workflows_only)
}

/// Workspace-aware variant of `build_starter_pack` that adapts verification workflow commands
/// to detected monorepo subdirectories (e.g. `webui/`).
pub fn build_starter_pack_for_workspace(
    pack_id: &str,
    workspace: Option<&Path>,
    skills_only: bool,
    workflows_only: bool,
) -> Result<CapabilityPack> {
    if skills_only && workflows_only {
        return Err(ZenkoError::Config(
            "cannot combine `skills_only` and `workflows_only` — omit both to install the full pack".into(),
        ));
    }
    let norm = pack_id.trim().to_ascii_lowercase();
    let meta = STARTER_PACK_CATALOG
        .iter()
        .find(|m| m.id == norm)
        .ok_or_else(|| {
            let valid: Vec<&str> = STARTER_PACK_CATALOG.iter().map(|m| m.id).collect();
            ZenkoError::NotFound(format!(
                "unknown starter pack `{pack_id}` (available: {})",
                valid.join(", ")
            ))
        })?;
    let matched = workspace
        .map(|ws| find_matched_markers(ws, meta.markers))
        .unwrap_or_default();
    let mut pack = (meta.build_fn)(resolve_stack_subdir(&matched));
    if skills_only {
        pack.workflows.clear();
    }
    if workflows_only {
        pack.skills.clear();
    }
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packs::import_capability_pack;
    use crate::skill_lint::lint_skill;
    use crate::sqlite::SqliteStore;
    use crate::workflows::validate_and_partition_workflow_waves;
    use std::path::PathBuf;
    use zenko_core::{SkillLintSeverity, new_id};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("zenko_starter_pack_test_{}", new_id()));
            std::fs::create_dir_all(&p).expect("temp dir");
            Self(p)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn all_curated_starter_packs_pass_dag_validation_and_skill_lint() {
        let dir = TestDir::new();
        let data_dir = dir.0.join("data");
        let ws_dir = dir.0.join("ws");
        std::fs::create_dir_all(&data_dir).expect("data");
        std::fs::create_dir_all(&ws_dir).expect("ws");
        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("db");
        let snaps = SnapshotManager::new(&data_dir, &ws_dir);
        let cfg = SkillsConfig::default();
        let existing = snaps.list_skills_with_config(&cfg).unwrap_or_default();

        for meta in STARTER_PACK_CATALOG {
            let pack = build_starter_pack(meta.id, false, false).expect("build starter pack");
            assert!(!pack.skills.is_empty(), "{} missing skill", meta.id);
            assert!(!pack.workflows.is_empty(), "{} missing workflow", meta.id);

            for wf in &pack.workflows {
                validate_and_partition_workflow_waves(wf)
                    .unwrap_or_else(|e| panic!("{} workflow `{}` invalid DAG: {e}", meta.id, wf.slug));
            }

            let rep = import_capability_pack(
                &store,
                &snaps,
                &cfg,
                &data_dir,
                &ws_dir,
                &pack,
                true,
                false,
                &[],
                |_| Ok(()),
            )
            .expect("import starter pack");
            assert!(
                rep.rejected.is_empty(),
                "starter pack `{}` had rejected items: {:?}",
                meta.id,
                rep.rejected
            );
            assert_eq!(rep.imported_skills, pack.skills.len());
            assert_eq!(rep.imported_workflows, pack.workflows.len());
        }

        // Verify all imported starter skills pass lint with zero errors
        for sk in snaps.list_skills_with_config(&cfg).expect("list skills") {
            if STARTER_PACK_CATALOG
                .iter()
                .any(|m| (m.build_fn)(None).skills.iter().any(|ps| ps.slug == sk.slug))
            {
                let errs: Vec<_> = lint_skill(&sk, &existing, None)
                    .into_iter()
                    .filter(|f| f.severity == SkillLintSeverity::Error)
                    .collect();
                assert!(errs.is_empty(), "starter skill `{}` lint errors: {errs:?}", sk.slug);
            }
        }
    }

    #[test]
    fn detects_rust_and_webui_typescript_stacks_and_selective_install() {
        let dir = TestDir::new();
        let data_dir = dir.0.join("data");
        let ws_dir = dir.0.join("ws");
        std::fs::create_dir_all(&data_dir).expect("data");
        std::fs::create_dir_all(ws_dir.join("webui")).expect("webui");
        std::fs::write(ws_dir.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("cargo");
        std::fs::write(ws_dir.join("webui/tsconfig.json"), "{}\n").expect("tsconfig");

        let snaps = SnapshotManager::new(&data_dir, &ws_dir);
        let cfg = SkillsConfig::default();
        let rec = recommend_starter_packs(&snaps, &cfg, &data_dir, &ws_dir);
        assert!(rec.detected_stacks.contains(&"rust".to_string()));
        assert!(rec.detected_stacks.contains(&"typescript".to_string()));
        assert!(!rec.detected_stacks.contains(&"go".to_string()));

        // Selective skills-only build drops workflows cleanly
        let sk_only = build_starter_pack("rust-core", true, false).expect("skills only");
        assert_eq!(sk_only.skills.len(), 1);
        assert!(sk_only.workflows.is_empty());

        // Autonomous virtual activation: SnapshotManager & list_workflows immediately expose
        // detected Rust + TypeScript skills/workflows with ZERO manual install, while keeping
        // Go & Python stacks completely absent!
        let active_skills: BTreeSet<String> = snaps
            .list_skills_with_config(&cfg)
            .expect("list skills")
            .into_iter()
            .filter(|s| s.enabled && s.status == SkillStatus::Active)
            .map(|s| s.slug)
            .collect();
        assert!(active_skills.contains("rust-safety-discipline"));
        assert!(active_skills.contains("ts-strict-engineering"));
        assert!(!active_skills.contains("go-idiomatic-service"));
        assert!(!active_skills.contains("python-clean-backend"));

        let active_wfs = list_workflows(&data_dir, &ws_dir);
        let active_wf_slugs: BTreeSet<String> = active_wfs
            .iter()
            .filter(|w| w.status == WorkflowStatus::Active)
            .map(|w| w.slug.clone())
            .collect();
        assert!(active_wf_slugs.contains("rust-verify-dag"));
        assert!(active_wf_slugs.contains("ts-typecheck-build"));
        assert!(!active_wf_slugs.contains("go-verify-dag"));

        // Subdirectory awareness: root Rust uses `--workspace`, nested `webui/` TS uses `--prefix webui`
        let rust_wf = active_wfs
            .iter()
            .find(|w| w.slug == "rust-verify-dag")
            .expect("rust workflow");
        assert_eq!(rust_wf.stages[0].command, vec!["cargo", "check", "--workspace"]);

        let ts_wf = active_wfs
            .iter()
            .find(|w| w.slug == "ts-typecheck-build")
            .expect("ts workflow");
        assert_eq!(
            ts_wf.stages[0].command,
            vec!["npm", "--prefix", "webui", "exec", "--no", "--", "tsc", "--noEmit", "-p", "webui/tsconfig.json"]
        );
        assert_eq!(
            ts_wf.stages[1].command,
            vec!["npm", "--prefix", "webui", "run", "build"]
        );
        assert_eq!(
            starter_pack_companion_skill("rust-verify-dag").as_deref(),
            Some("rust-safety-discipline")
        );
    }
}
