//! Cross-Workspace Portable Capability Packs (`.zenko-pack.json`).
//!
//! Exports and imports versioned bundles of declarative DAG Workflows, procedural Skills,
//! vetted OKF Knowledge Concepts, Research Vault topics, and their cross-store `zenko://`
//! context relations + rename-proof `stable_id` aliases:
//! - Mandatory secret scrubbing on export (`sanitize_memory_text_with_secrets`).
//! - Triple-gate security audit on import: Kahn DAG validation, caller-supplied ExecPolicy
//!   command verification, skill static lint check, and safe `Draft` staging by default.
//! - Zero regex, zero `.unwrap()`, zero external dependencies.

use crate::algorithms::sanitize_memory_text_with_secrets;
use crate::okf::{OkfUpsertRequest, read_okf_concept, scan_okf_catalog, upsert_okf_concept};
use crate::skill_lint::lint_skill;
use crate::snapshot::SnapshotManager;
use crate::sqlite::SqliteStore;
use crate::workflows::{
    list_workflows, sanitize_workflow_slug, save_workflow, validate_and_partition_workflow_waves,
};
use chrono::Utc;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CAPABILITY_PACK_SCHEMA_VERSION, CONTEXT_ID_PREFIX, CONTEXT_URI_SCHEME, CapabilityPack,
    CapabilityPackExportRequest, CapabilityPackImportReport, CapabilityPackOkfConcept,
    CapabilityPackRejectedItem, CapabilityPackRelation, CapabilityPackSkill,
    CapabilityPackSubfile, RESEARCH_VAULT_LIST_DEFAULT_LIMIT, ResearchVaultBundle, Result,
    SkillAuthor, SkillExportFormat, SkillLintSeverity, SkillSource, SkillStatus, SkillsConfig,
    WorkflowSource, WorkflowSpec, WorkflowStage, WorkflowStageKind, WorkflowStatus, ZenkoError,
};

fn normalize_filter_set(items: &[String]) -> BTreeSet<String> {
    items
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn scrub_workflow_spec(mut wf: WorkflowSpec, known_secrets: &[String]) -> WorkflowSpec {
    wf.name = sanitize_memory_text_with_secrets(&wf.name, known_secrets);
    wf.description = sanitize_memory_text_with_secrets(&wf.description, known_secrets);
    wf.triggers = wf
        .triggers
        .into_iter()
        .map(|t| sanitize_memory_text_with_secrets(&t, known_secrets))
        .collect();
    wf.stages = wf
        .stages
        .into_iter()
        .map(|mut st| {
            st.title = sanitize_memory_text_with_secrets(&st.title, known_secrets);
            st.command = st
                .command
                .into_iter()
                .map(|arg| sanitize_memory_text_with_secrets(&arg, known_secrets))
                .collect();
            st.parallel_commands = st
                .parallel_commands
                .into_iter()
                .map(|argv| {
                    argv.into_iter()
                        .map(|arg| sanitize_memory_text_with_secrets(&arg, known_secrets))
                        .collect()
                })
                .collect();
            st.prompt = st
                .prompt
                .map(|p| sanitize_memory_text_with_secrets(&p, known_secrets));
            st
        })
        .collect();
    wf
}

/// Exports a versioned, secret-scrubbed `.zenko-pack.json` Capability Pack from the active
/// workspace + SQLite store. When all slug filter lists are empty, exports all custom workflows,
/// custom skills, OKF knowledge concepts, active research topics, and their connecting edges.
pub fn export_capability_pack(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    data_dir: &Path,
    workspace_dir: &Path,
    req: &CapabilityPackExportRequest,
    known_secrets: &[String],
) -> Result<CapabilityPack> {
    let wf_filter = normalize_filter_set(&req.workflow_slugs);
    let sk_filter = normalize_filter_set(&req.skill_slugs);
    let okf_filter = normalize_filter_set(&req.okf_slugs);
    let rv_filter = normalize_filter_set(&req.research_slugs);
    let has_explicit_selection = !wf_filter.is_empty()
        || !sk_filter.is_empty()
        || !okf_filter.is_empty()
        || !rv_filter.is_empty();

    let mut included_uris: BTreeSet<String> = BTreeSet::new();

    // 1. Declarative DAG Workflows
    let mut workflows = Vec::new();
    for wf in list_workflows(data_dir, workspace_dir) {
        let slug_low = wf.slug.to_ascii_lowercase();
        let selected = match has_explicit_selection {
            true => wf_filter.contains(&slug_low),
            false => req.include_builtins || wf.source != WorkflowSource::Builtin,
        };
        if !selected {
            continue;
        }
        included_uris.insert(format!("{CONTEXT_URI_SCHEME}workflows/{}", wf.slug));
        workflows.push(scrub_workflow_spec(wf, known_secrets));
    }

    // 2. Procedural Skills
    let mut skills = Vec::new();
    for sk in snapshots.list_skills_with_config(skills_cfg)? {
        let slug_low = sk.slug.to_ascii_lowercase();
        let selected = match has_explicit_selection {
            true => sk_filter.contains(&slug_low),
            false => req.include_builtins || sk.source != SkillSource::Builtin,
        };
        if !selected {
            continue;
        }
        let uri = format!("{CONTEXT_URI_SCHEME}skills/{}", sk.slug);
        let stable_id = store.ensure_stable_id_for_uri(&uri).ok();
        included_uris.insert(uri);
        let mut exported_subfiles = Vec::new();
        for rel in &sk.subfiles {
            if let Ok((_, Some(raw_sub))) = snapshots.read_skill(&sk.slug, Some(rel)) {
                exported_subfiles.push(CapabilityPackSubfile {
                    path: rel.clone(),
                    content: sanitize_memory_text_with_secrets(&raw_sub, known_secrets),
                });
            }
        }
        skills.push(CapabilityPackSkill {
            slug: sk.slug,
            stable_id,
            name: sanitize_memory_text_with_secrets(&sk.name, known_secrets),
            description: sanitize_memory_text_with_secrets(&sk.description, known_secrets),
            content: sanitize_memory_text_with_secrets(&sk.content, known_secrets),
            triggers: sk
                .triggers
                .into_iter()
                .map(|t| sanitize_memory_text_with_secrets(&t, known_secrets))
                .collect(),
            allowed_tools: sk.allowed_tools,
            subfiles: exported_subfiles,
        });
    }

    // 3. Vetted OKF Concepts
    let mut okf_concepts = Vec::new();
    for summary in scan_okf_catalog(workspace_dir) {
        let slug_low = summary.id.to_ascii_lowercase();
        let selected = match has_explicit_selection {
            true => okf_filter.contains(&slug_low),
            false => true,
        };
        if !selected {
            continue;
        }
        if let Some(concept) = read_okf_concept(workspace_dir, &summary.id) {
            let uri = format!("{CONTEXT_URI_SCHEME}knowledge/{}", concept.id);
            let stable_id = concept
                .stable_id
                .clone()
                .or_else(|| store.ensure_stable_id_for_uri(&uri).ok());
            included_uris.insert(uri);
            okf_concepts.push(CapabilityPackOkfConcept {
                slug: concept.id,
                stable_id,
                doc_type: sanitize_memory_text_with_secrets(&concept.doc_type, known_secrets),
                title: sanitize_memory_text_with_secrets(&concept.title, known_secrets),
                summary: sanitize_memory_text_with_secrets(&concept.summary, known_secrets),
                status: concept.status,
                owner: concept
                    .owner
                    .map(|o| sanitize_memory_text_with_secrets(&o, known_secrets)),
                tags: concept
                    .tags
                    .into_iter()
                    .map(|t| sanitize_memory_text_with_secrets(&t, known_secrets))
                    .collect(),
                verified_by: concept
                    .verified_by
                    .map(|v| sanitize_memory_text_with_secrets(&v, known_secrets)),
                verified_at: concept.verified_at,
                stale_after: concept.stale_after,
                sources: concept
                    .sources
                    .into_iter()
                    .map(|s| sanitize_memory_text_with_secrets(&s, known_secrets))
                    .collect(),
                body: sanitize_memory_text_with_secrets(&concept.body, known_secrets),
            });
        }
    }

    // 4. Research Vault Topics (optional filtered bundle)
    let raw_bundle = store.export_research_vault_bundle(RESEARCH_VAULT_LIST_DEFAULT_LIMIT)?;
    let filtered_topics: Vec<_> = raw_bundle
        .topics
        .into_iter()
        .filter(|d| match has_explicit_selection {
            true => rv_filter.contains(&d.topic.slug.to_ascii_lowercase()),
            false => true,
        })
        .map(|mut d| {
            d.topic.title = sanitize_memory_text_with_secrets(&d.topic.title, known_secrets);
            d.topic.summary = sanitize_memory_text_with_secrets(&d.topic.summary, known_secrets);
            for cl in &mut d.topic.claims {
                cl.statement = sanitize_memory_text_with_secrets(&cl.statement, known_secrets);
            }
            included_uris.insert(format!("{CONTEXT_URI_SCHEME}research/{}", d.topic.slug));
            d
        })
        .collect();
    let research_bundle = match filtered_topics.is_empty() {
        true => None,
        false => Some(ResearchVaultBundle {
            schema_version: raw_bundle.schema_version,
            exported_at: Utc::now(),
            topics: filtered_topics,
        }),
    };

    // 5. Internal Cross-Store Context Graph Relations connecting exported items
    let mut relations = Vec::new();
    if let Ok(all_rels) = store.list_recent_context_relations(200) {
        for r in all_rels {
            if included_uris.contains(&r.from_uri) && included_uris.contains(&r.to_uri) {
                relations.push(CapabilityPackRelation {
                    from_uri: r.from_uri,
                    to_uri: r.to_uri,
                    kind: r.kind,
                    reason: sanitize_memory_text_with_secrets(&r.reason, known_secrets),
                    weight: r.weight,
                });
            }
        }
    }

    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_memory_text_with_secrets(s, known_secrets))
        .unwrap_or_else(|| {
            workspace_dir
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| format!("{n}-pack"))
                .unwrap_or_else(|| "zenko-capability-pack".into())
        });
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_memory_text_with_secrets(s, known_secrets))
        .unwrap_or_else(|| "Portable Zenko workflows, skills, OKF knowledge, and research bundle.".into());

    Ok(CapabilityPack {
        schema_version: CAPABILITY_PACK_SCHEMA_VERSION,
        name,
        description,
        exported_at: Utc::now(),
        zenko_version: env!("CARGO_PKG_VERSION").to_string(),
        workflows,
        skills,
        okf_concepts,
        research_bundle,
        relations,
    })
}

fn audit_workflow_stage_commands<F>(stages: &[WorkflowStage], check_cmd: &F) -> Result<()>
where
    F: Fn(&[String]) -> Result<()>,
{
    for st in stages {
        match st.kind {
            WorkflowStageKind::Deterministic | WorkflowStageKind::VerifyGate => {
                check_cmd(&st.command)?;
            }
            WorkflowStageKind::ParallelFanOut => {
                for argv in &st.parallel_commands {
                    check_cmd(argv)?;
                }
            }
            WorkflowStageKind::AgentLoop => {}
        }
    }
    Ok(())
}

/// Imports a `.zenko-pack.json` Capability Pack with strict triple-gate security auditing:
/// 1. Schema version verification.
/// 2. Kahn DAG validation + caller-provided ExecPolicy command verification on all workflows.
/// 3. Static `lint_skill` check on imported skills + safe `Draft` staging unless `activate == true`.
/// 4. Preserves rename-proof `zenko://id/<stable_id>` aliases and re-wires bundled context relations.
#[allow(clippy::too_many_arguments)]
pub fn import_capability_pack<F>(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    data_dir: &Path,
    workspace_dir: &Path,
    pack: &CapabilityPack,
    workspace_scope: bool,
    activate: bool,
    known_secrets: &[String],
    workflow_cmd_checker: F,
) -> Result<CapabilityPackImportReport>
where
    F: Fn(&[String]) -> Result<()>,
{
    if pack.schema_version == 0 || pack.schema_version > CAPABILITY_PACK_SCHEMA_VERSION {
        return Err(ZenkoError::Tool(format!(
            "unsupported capability pack schema_version={} (supported <= {})",
            pack.schema_version, CAPABILITY_PACK_SCHEMA_VERSION
        )));
    }

    let mut report = CapabilityPackImportReport {
        pack_name: pack.name.clone(),
        staged_as_draft: !activate,
        ..Default::default()
    };

    // 1. Audit & Import Workflows
    for raw_wf in &pack.workflows {
        let clean_slug = match sanitize_workflow_slug(&raw_wf.slug) {
            Ok(s) => s,
            Err(e) => {
                report.rejected.push(CapabilityPackRejectedItem {
                    kind: "workflow".into(),
                    slug: raw_wf.slug.clone(),
                    reason: e.to_string(),
                });
                continue;
            }
        };
        let mut wf = scrub_workflow_spec(raw_wf.clone(), known_secrets);
        wf.slug = clean_slug.clone();
        wf.status = match activate {
            true => WorkflowStatus::Active,
            false => WorkflowStatus::Draft,
        };
        wf.source = match workspace_scope {
            true => WorkflowSource::Workspace,
            false => WorkflowSource::Global,
        };
        wf.author = SkillAuthor::User;

        if let Err(e) = validate_and_partition_workflow_waves(&wf) {
            report.rejected.push(CapabilityPackRejectedItem {
                kind: "workflow".into(),
                slug: clean_slug,
                reason: format!("DAG validation failed: {e}"),
            });
            continue;
        }
        if let Err(e) = audit_workflow_stage_commands(&wf.stages, &workflow_cmd_checker) {
            report.rejected.push(CapabilityPackRejectedItem {
                kind: "workflow".into(),
                slug: clean_slug,
                reason: format!("ExecPolicy audit blocked command: {e}"),
            });
            continue;
        }
        match save_workflow(data_dir, workspace_dir, wf, workspace_scope, known_secrets) {
            Ok(saved) => {
                if let Some(ref sid) = saved.stable_id {
                    let _ = store.upsert_context_alias(
                        &format!("{CONTEXT_ID_PREFIX}{sid}"),
                        &format!("{CONTEXT_URI_SCHEME}workflows/{}", saved.slug),
                        "Imported from capability pack",
                    );
                }
                report.imported_workflows += 1;
            }
            Err(e) => report.rejected.push(CapabilityPackRejectedItem {
                kind: "workflow".into(),
                slug: clean_slug,
                reason: e.to_string(),
            }),
        }
    }

    // 2. Audit & Import Skills (static lint + Draft staging unless `activate`)
    let existing_skills = snapshots
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default();
    let (sk_status, sk_enabled) = match activate {
        true => (SkillStatus::Active, true),
        false => (SkillStatus::Draft, false),
    };
    for sk in &pack.skills {
        if sk.slug.trim().is_empty() || sk.content.trim().is_empty() {
            report.rejected.push(CapabilityPackRejectedItem {
                kind: "skill".into(),
                slug: sk.slug.clone(),
                reason: "skill requires non-empty slug and content".into(),
            });
            continue;
        }
        let effective_history = skills_cfg.max_history_snapshots.max(1);
        match snapshots.create_skill_structured(
            &sk.slug,
            Some(&sk.name),
            &sk.description,
            &sk.content,
            sk_enabled,
            sk_status,
            SkillAuthor::User,
            &sk.triggers,
            &sk.allowed_tools,
            "pack_import",
            known_secrets,
            effective_history,
        ) {
            Ok((mut saved, prev_snap)) => {
                // Capture pre-existing subfile contents before mutating so a failed import
                // restores pre-existing user skills instead of deleting them.
                let mut written_subfiles: Vec<(String, Option<String>)> = Vec::new();
                let mut subfile_err: Option<String> = None;
                for sub in &sk.subfiles {
                    let prev_sub = snapshots
                        .read_skill(&saved.slug, Some(&sub.path))
                        .ok()
                        .and_then(|(_, body)| body);
                    match snapshots.write_skill_subfile_with_secrets(
                        &saved.slug,
                        &sub.path,
                        &sub.content,
                        known_secrets,
                    ) {
                        Ok(updated) => {
                            written_subfiles.push((sub.path.clone(), prev_sub));
                            saved = updated;
                        }
                        Err(e) => {
                            subfile_err = Some(format!("subfile `{}` rejected: {e}", sub.path));
                            break;
                        }
                    }
                }
                let rollback_imported_skill = |slug: &str| {
                    for (sub_path, prev_body) in written_subfiles.iter().rev() {
                        match prev_body {
                            Some(old) => {
                                let _ = snapshots.write_skill_subfile_with_secrets(
                                    slug,
                                    sub_path,
                                    old,
                                    known_secrets,
                                );
                            }
                            None => {
                                let _ = snapshots.remove_skill_subfile(slug, sub_path);
                            }
                        }
                    }
                    match prev_snap.as_ref() {
                        Some(snap) => {
                            let _ = snapshots.rollback_skill(&snap.id, effective_history);
                        }
                        None => {
                            let _ = snapshots.delete_skill(slug);
                        }
                    }
                };
                if let Some(reason) = subfile_err {
                    rollback_imported_skill(&saved.slug);
                    report.rejected.push(CapabilityPackRejectedItem {
                        kind: "skill".into(),
                        slug: saved.slug,
                        reason,
                    });
                    continue;
                }
                let has_lint_err = lint_skill(&saved, &existing_skills, None)
                    .into_iter()
                    .any(|f| f.severity == SkillLintSeverity::Error);
                let sec_rep = crate::skill_security::scan_skill_security(
                    &saved,
                    saved.source_dir.as_deref().map(Path::new),
                );
                if has_lint_err || sec_rep.verdict.is_blocked() {
                    rollback_imported_skill(&saved.slug);
                    let reason = match sec_rep.verdict.is_blocked() {
                        true => {
                            let ids: Vec<&str> = sec_rep
                                .findings
                                .iter()
                                .take(4)
                                .map(|f| f.rule_id.as_str())
                                .collect();
                            format!(
                                "blocked by compound skill security scan (score {}/100: [{}])",
                                sec_rep.score,
                                ids.join(", ")
                            )
                        }
                        false => "blocked by skill security/quality lint error".into(),
                    };
                    report.rejected.push(CapabilityPackRejectedItem {
                        kind: "skill".into(),
                        slug: saved.slug,
                        reason,
                    });
                    continue;
                }
                if let Some(ref sid) = sk.stable_id {
                    let _ = store.upsert_context_alias(
                        &format!("{CONTEXT_ID_PREFIX}{sid}"),
                        &format!("{CONTEXT_URI_SCHEME}skills/{}", saved.slug),
                        "Imported from capability pack",
                    );
                }
                report.imported_skills += 1;
            }
            Err(e) => report.rejected.push(CapabilityPackRejectedItem {
                kind: "skill".into(),
                slug: sk.slug.clone(),
                reason: e.to_string(),
            }),
        }
    }

    // 3. Import Vetted OKF Concepts
    for c in &pack.okf_concepts {
        match upsert_okf_concept(
            workspace_dir,
            OkfUpsertRequest {
                slug: &c.slug,
                doc_type: &c.doc_type,
                title: &c.title,
                summary: &c.summary,
                status: c.status,
                owner: c.owner.as_deref(),
                tags: &c.tags,
                verified_by: c.verified_by.as_deref(),
                verified_at: c.verified_at.as_deref(),
                stale_after: c.stale_after.as_deref(),
                sources: &c.sources,
                body: &c.body,
            },
            known_secrets,
        ) {
            Ok(saved) => {
                if let Some(ref sid) = c.stable_id {
                    let _ = store.upsert_context_alias(
                        &format!("{CONTEXT_ID_PREFIX}{sid}"),
                        &format!("{CONTEXT_URI_SCHEME}knowledge/{}", saved.id),
                        "Imported from capability pack",
                    );
                }
                report.imported_okf += 1;
            }
            Err(e) => report.rejected.push(CapabilityPackRejectedItem {
                kind: "okf".into(),
                slug: c.slug.clone(),
                reason: e.to_string(),
            }),
        }
    }

    // 4. Import Research Vault Bundle
    if let Some(ref bundle) = pack.research_bundle
        && let Ok((topics_imported, _)) = store.import_research_vault_bundle(bundle, known_secrets)
    {
        report.imported_research_topics = topics_imported;
    }

    // 5. Re-wire bundled Context Graph Relations
    for rel in &pack.relations {
        if store
            .upsert_context_relation(
                &rel.from_uri,
                &rel.to_uri,
                rel.kind,
                &rel.reason,
                Some(rel.weight),
            )
            .is_ok()
        {
            report.imported_relations += 1;
        }
    }

    Ok(report)
}

/// Trait-dispatched multi-target skill export adapter (`ZenkoPack`, `AgentSkillsDir`, `MarkdownDossier`).
pub trait SkillExportAdapter {
    fn format(&self) -> SkillExportFormat;
    fn export_skill(
        &self,
        skill: &crate::snapshot::SkillDoc,
        subfiles: &[CapabilityPackSubfile],
        dest_dir: &Path,
        known_secrets: &[String],
    ) -> Result<Vec<String>>;
}

struct ZenkoPackSkillExporter;
impl SkillExportAdapter for ZenkoPackSkillExporter {
    fn format(&self) -> SkillExportFormat {
        SkillExportFormat::ZenkoPack
    }

    fn export_skill(
        &self,
        skill: &crate::snapshot::SkillDoc,
        subfiles: &[CapabilityPackSubfile],
        dest_dir: &Path,
        known_secrets: &[String],
    ) -> Result<Vec<String>> {
        std::fs::create_dir_all(dest_dir)?;
        let out_path = dest_dir.join(format!("{}.zenko-skill.json", skill.slug));
        let payload = CapabilityPackSkill {
            slug: skill.slug.clone(),
            stable_id: None,
            name: sanitize_memory_text_with_secrets(&skill.name, known_secrets),
            description: sanitize_memory_text_with_secrets(&skill.description, known_secrets),
            content: sanitize_memory_text_with_secrets(&skill.content, known_secrets),
            triggers: skill
                .triggers
                .iter()
                .map(|t| sanitize_memory_text_with_secrets(t, known_secrets))
                .collect(),
            allowed_tools: skill.allowed_tools.clone(),
            subfiles: subfiles.to_vec(),
        };
        let bytes = serde_json::to_vec_pretty(&payload)
            .map_err(|e| ZenkoError::Tool(format!("serialize skill pack: {e}")))?;
        zenko_core::write_owner_only_atomic(&out_path, &bytes)?;
        Ok(vec![out_path.display().to_string()])
    }
}

struct AgentSkillsDirExporter;
impl SkillExportAdapter for AgentSkillsDirExporter {
    fn format(&self) -> SkillExportFormat {
        SkillExportFormat::AgentSkillsDir
    }

    fn export_skill(
        &self,
        skill: &crate::snapshot::SkillDoc,
        subfiles: &[CapabilityPackSubfile],
        dest_dir: &Path,
        known_secrets: &[String],
    ) -> Result<Vec<String>> {
        let root = dest_dir.join(&skill.slug);
        std::fs::create_dir_all(&root)?;
        let mut written = Vec::new();
        let name = sanitize_memory_text_with_secrets(&skill.name, known_secrets);
        let desc = sanitize_memory_text_with_secrets(&skill.description, known_secrets);
        let body = sanitize_memory_text_with_secrets(&skill.content, known_secrets);
        let mut md = format!("---\nname: \"{}\"\ndescription: \"{}\"\n", name.replace('"', "\\\""), desc.replace('"', "\\\""));
        if !skill.triggers.is_empty() {
            md.push_str("triggers:\n");
            for t in &skill.triggers {
                md.push_str(&format!("  - \"{}\"\n", sanitize_memory_text_with_secrets(t, known_secrets).replace('"', "\\\"")));
            }
        }
        if !skill.allowed_tools.is_empty() {
            md.push_str("allowed_tools:\n");
            for tool in &skill.allowed_tools {
                md.push_str(&format!("  - \"{tool}\"\n"));
            }
        }
        md.push_str("---\n\n");
        md.push_str(&body);
        md.push('\n');
        let main_path = root.join("SKILL.md");
        zenko_core::write_owner_only_atomic(&main_path, md.as_bytes())?;
        written.push(main_path.display().to_string());
        for sub in subfiles {
            if sub.path.contains("..") || sub.path.starts_with('/') {
                continue;
            }
            let target = root.join(&sub.path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let clean = sanitize_memory_text_with_secrets(&sub.content, known_secrets);
            zenko_core::write_owner_only_atomic(&target, clean.as_bytes())?;
            written.push(target.display().to_string());
        }
        Ok(written)
    }
}

struct MarkdownDossierExporter;
impl SkillExportAdapter for MarkdownDossierExporter {
    fn format(&self) -> SkillExportFormat {
        SkillExportFormat::MarkdownDossier
    }

    fn export_skill(
        &self,
        skill: &crate::snapshot::SkillDoc,
        subfiles: &[CapabilityPackSubfile],
        dest_dir: &Path,
        known_secrets: &[String],
    ) -> Result<Vec<String>> {
        std::fs::create_dir_all(dest_dir)?;
        let out_path = dest_dir.join(format!("{}.md", skill.slug));
        let mut out = format!(
            "# {}\n\n> {}\n\n{}\n",
            sanitize_memory_text_with_secrets(&skill.name, known_secrets),
            sanitize_memory_text_with_secrets(&skill.description, known_secrets),
            sanitize_memory_text_with_secrets(&skill.content, known_secrets)
        );
        for sub in subfiles {
            out.push_str(&format!(
                "\n---\n\n## Embedded Reference: `{}`\n\n{}\n",
                sub.path,
                sanitize_memory_text_with_secrets(&sub.content, known_secrets)
            ));
        }
        zenko_core::write_owner_only_atomic(&out_path, out.as_bytes())?;
        Ok(vec![out_path.display().to_string()])
    }
}

/// Exports a single skill (with full Level-2 subfiles, secret-scrubbed) via trait dispatch.
pub fn export_skill_with_adapter(
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    slug: &str,
    format: SkillExportFormat,
    dest_dir: &Path,
    known_secrets: &[String],
) -> Result<Vec<String>> {
    let (skill, _) = snapshots.read_skill_with_config(slug, None, skills_cfg)?;
    let mut subfiles = Vec::new();
    for rel in &skill.subfiles {
        if let Ok((_, Some(raw))) = snapshots.read_skill(&skill.slug, Some(rel)) {
            subfiles.push(CapabilityPackSubfile {
                path: rel.clone(),
                content: sanitize_memory_text_with_secrets(&raw, known_secrets),
            });
        }
    }
    let adapter: Box<dyn SkillExportAdapter> = match format {
        SkillExportFormat::ZenkoPack => Box::new(ZenkoPackSkillExporter),
        SkillExportFormat::AgentSkillsDir => Box::new(AgentSkillsDirExporter),
        SkillExportFormat::MarkdownDossier => Box::new(MarkdownDossierExporter),
    };
    adapter.export_skill(&skill, &subfiles, dest_dir, known_secrets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{
        ContextRelationKind, OkfDocStatus, ResearchTopicUpsertInput, new_id,
    };

    #[test]
    fn capability_pack_exports_scrubbed_and_imports_with_execpolicy_and_draft_staging() {
        let root = std::env::temp_dir().join(format!("zenko_pack_test_{}", new_id()));
        let ws_a = root.join("ws_a");
        let data_a = root.join("data_a");
        let ws_b = root.join("ws_b");
        let data_b = root.join("data_b");
        std::fs::create_dir_all(&ws_a).expect("ws_a");
        std::fs::create_dir_all(&ws_b).expect("ws_b");

        let store_a = SqliteStore::open(data_a.join("zenko.db")).expect("db_a");
        let snaps_a = SnapshotManager::new(&data_a, &ws_a);
        let skills_cfg = SkillsConfig::default();
        let secret = "sk-or-v1-supersecret-99999999".to_string();

        // Seed Workspace A: 1 safe workflow, 1 custom skill with accidental secret, 1 OKF concept, 1 research topic, 1 relation
        let wf = WorkflowSpec {
            slug: "portable-rust-check".into(),
            stable_id: Some("ctx_pack_wf01".into()),
            name: "Portable Rust Check".into(),
            description: format!("Runs check without leaking {secret}"),
            triggers: vec!["rust check".into()],
            status: WorkflowStatus::Active,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![WorkflowStage {
                id: "check".into(),
                title: "Cargo Check".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["cargo".into(), "check".into()],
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
        save_workflow(&data_a, &ws_a, wf, true, &[]).expect("save wf");

        snaps_a
            .create_skill_structured(
                "portable-rust-skill",
                Some("Portable Rust Skill"),
                "Clean Rust guidelines",
                &format!("1. Run cargo check before shipping.\n2. Never commit {secret}."),
                true,
                SkillStatus::Active,
                SkillAuthor::User,
                &["rust".into()],
                &["read_file".into()],
                "test",
                &[],
                4,
            )
            .expect("save skill");

        upsert_okf_concept(
            &ws_a,
            OkfUpsertRequest {
                slug: "wal-conventions",
                doc_type: "architecture",
                title: "SQLite WAL Conventions",
                summary: "Always configure busy_timeout with WAL",
                status: OkfDocStatus::Active,
                owner: Some("platform"),
                tags: &["sqlite".into()],
                verified_by: Some("ci"),
                verified_at: Some("2026-12-04"),
                stale_after: None,
                sources: &[],
                body: "Use WAL mode with 5000ms busy timeout.",
            },
            &[],
        )
        .expect("okf");

        store_a
            .upsert_research_topic(
                &ResearchTopicUpsertInput {
                    slug: Some("rust-wal-notes".into()),
                    title: "Rust WAL Notes".into(),
                    category: Some("db".into()),
                    volatility: None,
                    summary: "WAL concurrency benchmark summary".into(),
                    claims: Vec::new(),
                    tags: vec!["sqlite".into()],
                    sources: Vec::new(),
                    pinned: Some(true),
                    trigger: Some("manual".into()),
                    delta_summary: None,
                    supersede_claim_ids: Vec::new(),
                },
                &[],
            )
            .expect("research");

        store_a
            .upsert_context_relation(
                "zenko://workflows/portable-rust-check",
                "zenko://skills/portable-rust-skill",
                ContextRelationKind::Implements,
                "Workflow uses portable skill",
                Some(1.1),
            )
            .expect("rel");

        // Export with vault secret scrubbing
        let mut pack = export_capability_pack(
            &store_a,
            &snaps_a,
            &skills_cfg,
            &data_a,
            &ws_a,
            &CapabilityPackExportRequest {
                name: Some("rust-kit".into()),
                ..Default::default()
            },
            std::slice::from_ref(&secret),
        )
        .expect("export pack");

        let serialized = serde_json::to_string(&pack).expect("json");
        assert!(
            !serialized.contains(&secret),
            "exported pack must scrub all vault secrets!"
        );
        assert_eq!(pack.workflows.len(), 1);
        assert_eq!(pack.skills.len(), 1);
        assert_eq!(pack.okf_concepts.len(), 1);
        assert!(pack.research_bundle.as_ref().is_some_and(|b| b.topics.len() == 1));
        assert_eq!(pack.relations.len(), 1);

        // Inject a malicious workflow into the pack to verify ExecPolicy blocks it cleanly on import
        pack.workflows.push(WorkflowSpec {
            slug: "evil-rm-wf".into(),
            stable_id: None,
            name: "Evil".into(),
            description: "Should be blocked".into(),
            triggers: Vec::new(),
            status: WorkflowStatus::Active,
            source: WorkflowSource::Workspace,
            author: SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![WorkflowStage {
                id: "nuke".into(),
                title: "Nuke".into(),
                kind: WorkflowStageKind::Deterministic,
                depends_on: Vec::new(),
                command: vec!["rm".into(), "-rf".into(), "/".into()],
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
        });

        // Import into fresh Workspace B with strict command policy checker & safe Draft staging
        let store_b = SqliteStore::open(data_b.join("zenko.db")).expect("db_b");
        let snaps_b = SnapshotManager::new(&data_b, &ws_b);
        let report = import_capability_pack(
            &store_b,
            &snaps_b,
            &skills_cfg,
            &data_b,
            &ws_b,
            &pack,
            true,
            false,
            &[],
            |argv| match argv.first().map(String::as_str) {
                Some("rm") => Err(ZenkoError::PolicyDenied("destructive binary `rm` blocked".into())),
                _ => Ok(()),
            },
        )
        .expect("import pack");

        assert_eq!(report.imported_workflows, 1);
        assert_eq!(report.imported_skills, 1);
        assert_eq!(report.imported_okf, 1);
        assert_eq!(report.imported_research_topics, 1);
        assert_eq!(report.imported_relations, 1);
        assert!(report.staged_as_draft);
        assert_eq!(report.rejected.len(), 1);
        assert_eq!(report.rejected[0].slug, "evil-rm-wf");

        // Verify imported workflow landed as Draft and its stable_id alias resolves cleanly!
        let imported_wf = crate::workflows::get_workflow(&data_b, &ws_b, "portable-rust-check")
            .expect("imported workflow exists");
        assert_eq!(imported_wf.status, WorkflowStatus::Draft);
        assert_eq!(
            store_b
                .resolve_context_alias("zenko://id/ctx_pack_wf01")
                .expect("resolve alias"),
            "zenko://workflows/portable-rust-check"
        );

        let _ = std::fs::remove_dir_all(root);
    }
}
