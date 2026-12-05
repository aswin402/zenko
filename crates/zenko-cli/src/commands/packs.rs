//! CLI subcommands for Cross-Workspace Portable Capability Packs (`zenko pack export|import`).

use super::*;
use zenko_core::{
    CAPABILITY_PACK_FILE_EXT, CAPABILITY_PACK_MAX_BYTES, CapabilityPack,
    CapabilityPackExportRequest, CapabilityPackImportReport, IPC_METHOD_PACK_EXPORT,
    IPC_METHOD_PACK_IMPORT,
};

pub struct PackExportCliParams {
    pub name: Option<String>,
    pub description: Option<String>,
    pub workflows: Vec<String>,
    pub skills: Vec<String>,
    pub okf: Vec<String>,
    pub research: Vec<String>,
    pub include_builtins: bool,
    pub workspace: Option<PathBuf>,
    pub output: Option<PathBuf>,
}

pub async fn run_pack_export(
    config_path: &Path,
    params: PackExportCliParams,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = params
        .workspace
        .unwrap_or_else(|| cfg.resolved_workspace_dir());
    let req = CapabilityPackExportRequest {
        name: params.name,
        description: params.description,
        workflow_slugs: params.workflows,
        skill_slugs: params.skills,
        okf_slugs: params.okf,
        research_slugs: params.research,
        include_builtins: params.include_builtins,
    };

    let mut ipc_payload = serde_json::to_value(&req)?;
    if let Some(obj) = ipc_payload.as_object_mut() {
        obj.insert("workspace".into(), json!(ws.display().to_string()));
    }
    let pack: CapabilityPack = match ipc_call(&cfg, IPC_METHOD_PACK_EXPORT, ipc_payload).await {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid capability pack from daemon")?
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let data_dir = cfg.resolved_data_dir();
            let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
            let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
            let secrets = vault.all_values();
            zenko_memory::export_capability_pack(
                &store,
                &snaps,
                &cfg.skills,
                &data_dir,
                &ws,
                &req,
                &secrets,
            )?
        }
    };

    let pretty = serde_json::to_string_pretty(&pack)?;
    if let Some(out_path) = params.output {
        if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&out_path, pretty.as_bytes())?;
        if json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "exported": true,
                    "path": out_path.display().to_string(),
                    "name": pack.name,
                    "workflows": pack.workflows.len(),
                    "skills": pack.skills.len(),
                    "okf_concepts": pack.okf_concepts.len(),
                    "research_topics": pack.research_bundle.as_ref().map(|b| b.topics.len()).unwrap_or(0),
                    "relations": pack.relations.len(),
                }))?
            );
        } else {
            println!(
                "Exported Capability Pack `{}` -> {} ({} workflow(s), {} skill(s), {} OKF concept(s), {} research topic(s), {} link(s))",
                pack.name,
                out_path.display(),
                pack.workflows.len(),
                pack.skills.len(),
                pack.okf_concepts.len(),
                pack.research_bundle
                    .as_ref()
                    .map(|b| b.topics.len())
                    .unwrap_or(0),
                pack.relations.len(),
            );
        }
        return Ok(());
    }

    if json_out {
        println!("{pretty}");
    } else {
        let default_file = format!(
            "{}{CAPABILITY_PACK_FILE_EXT}",
            zenko_memory::sanitize_workflow_slug(&pack.name)
                .unwrap_or_else(|_| "zenko-pack".into())
        );
        std::fs::write(&default_file, pretty.as_bytes())?;
        println!(
            "Exported Capability Pack `{}` -> {default_file} ({} workflow(s), {} skill(s), {} OKF concept(s), {} research topic(s), {} link(s))",
            pack.name,
            pack.workflows.len(),
            pack.skills.len(),
            pack.okf_concepts.len(),
            pack.research_bundle
                .as_ref()
                .map(|b| b.topics.len())
                .unwrap_or(0),
            pack.relations.len(),
        );
    }
    Ok(())
}

pub async fn run_pack_import(
    config_path: &Path,
    file_path: &Path,
    workspace: Option<PathBuf>,
    workspace_scope: bool,
    activate: bool,
    json_out: bool,
) -> Result<()> {
    let raw = std::fs::read(file_path)
        .with_context(|| format!("failed to read capability pack `{}`", file_path.display()))?;
    if raw.len() > CAPABILITY_PACK_MAX_BYTES {
        anyhow::bail!(
            "capability pack exceeds {} byte safety ceiling",
            CAPABILITY_PACK_MAX_BYTES
        );
    }
    let pack: CapabilityPack = serde_json::from_slice(&raw)
        .with_context(|| format!("invalid `.zenko-pack.json` in `{}`", file_path.display()))?;

    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = workspace.unwrap_or_else(|| cfg.resolved_workspace_dir());
    let report: CapabilityPackImportReport = match ipc_call(
        &cfg,
        IPC_METHOD_PACK_IMPORT,
        json!({
            "workspace": ws.display().to_string(),
            "pack": pack,
            "workspace_scope": workspace_scope,
            "activate": activate,
        }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid import report from daemon")?
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let data_dir = cfg.resolved_data_dir();
            let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
            let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
            let secrets = vault.all_values();
            zenko_memory::import_capability_pack(
                &store,
                &snaps,
                &cfg.skills,
                &data_dir,
                &ws,
                &pack,
                workspace_scope,
                activate,
                &secrets,
                |argv| {
                    zenko_runtime::policy::evaluate_verify_command_safety(&cfg.policy, argv)
                        .map_err(zenko_core::ZenkoError::PolicyDenied)
                },
            )?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let mode = match report.staged_as_draft {
        true => "staged as DRAFT (review & approve before running)",
        false => "ACTIVATED",
    };
    println!(
        "Imported Capability Pack `{}` [{mode}]: {} workflow(s), {} skill(s), {} OKF concept(s), {} research topic(s), {} link(s)",
        report.pack_name,
        report.imported_workflows,
        report.imported_skills,
        report.imported_okf,
        report.imported_research_topics,
        report.imported_relations,
    );
    if !report.rejected.is_empty() {
        println!("  Blocked by Security/DAG Audit ({}):", report.rejected.len());
        for r in &report.rejected {
            println!("    - [{}] {}: {}", r.kind, r.slug, r.reason);
        }
    }
    Ok(())
}

pub async fn run_pack_recommend(
    config_path: &Path,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = workspace.unwrap_or_else(|| cfg.resolved_workspace_dir());

    let report: zenko_core::StarterPackRecommendationReport = match ipc_call(
        &cfg,
        zenko_core::IPC_METHOD_PACK_RECOMMEND,
        json!({ "workspace": ws.display().to_string() }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid starter pack recommendation from daemon")?
        }
        Err(_) => {
            let data_dir = cfg.resolved_data_dir();
            let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
            zenko_memory::recommend_starter_packs(&snaps, &cfg.skills, &data_dir, &ws)
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let stacks = match report.detected_stacks.is_empty() {
        true => "none detected".to_string(),
        false => report.detected_stacks.join(", "),
    };
    println!(
        "Zenko Curated Starter Packs ({}) · Detected stack(s): {stacks}",
        report.workspace_dir
    );
    for p in &report.packs {
        let badge = match (p.already_installed, p.auto_active) {
            (true, _) => "CUSTOMIZED ",
            (false, true) => "AUTO-ACTIVE",
            (false, false) => "OPTIONAL   ",
        };
        println!("  [{badge}] {:<16} — {}", p.id, p.tagline);
        if !p.matched_markers.is_empty() {
            println!("               matched: {}", p.matched_markers.join(", "));
        }
        println!(
            "               contents: skills=[{}] workflows=[{}]",
            p.skill_slugs.join(", "),
            p.workflow_slugs.join(", ")
        );
    }
    println!(
        "Detected packs are ALREADY active automatically in the orchestrator (zero install needed)."
    );
    println!(
        "Optional customize/fork to disk: `zenko pack install <id> [--skills-only|--workflows-only] [--workspace-scope] [--activate]`"
    );
    Ok(())
}

pub async fn run_pack_install(
    config_path: &Path,
    req: zenko_core::StarterPackInstallRequest,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = workspace.unwrap_or_else(|| cfg.resolved_workspace_dir());

    let mut payload = serde_json::to_value(&req)?;
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("workspace".into(), json!(ws.display().to_string()));
    }

    let report: CapabilityPackImportReport =
        match ipc_call(&cfg, zenko_core::IPC_METHOD_PACK_INSTALL, payload).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                serde_json::from_value(val).context("invalid starter pack install report")?
            }
            Err(_) => {
                let pack = zenko_memory::build_starter_pack_for_workspace(
                    &req.pack_id,
                    Some(&ws),
                    req.skills_only,
                    req.workflows_only,
                )?;
                let store = SqliteStore::open(cfg.db_path())?;
                let data_dir = cfg.resolved_data_dir();
                let snaps =
                    SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
                let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                let secrets = vault.all_values();
                zenko_memory::import_capability_pack(
                    &store,
                    &snaps,
                    &cfg.skills,
                    &data_dir,
                    &ws,
                    &pack,
                    req.workspace_scope,
                    req.activate,
                    &secrets,
                    |argv| {
                        zenko_runtime::policy::evaluate_verify_command_safety(&cfg.policy, argv)
                            .map_err(zenko_core::ZenkoError::PolicyDenied)
                    },
                )?
            }
        };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let mode = match report.staged_as_draft {
        true => "staged as DRAFT",
        false => "ACTIVATED",
    };
    println!(
        "Installed Starter Pack `{}` [{mode}]: {} skill(s), {} workflow(s)",
        report.pack_name, report.imported_skills, report.imported_workflows
    );
    if !report.rejected.is_empty() {
        println!("  Blocked by Security/DAG Audit ({}):", report.rejected.len());
        for r in &report.rejected {
            println!("    - [{}] {}: {}", r.kind, r.slug, r.reason);
        }
    }
    Ok(())
}
