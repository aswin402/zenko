//! CLI commands for inspecting, approving, deleting, running, and reviewing history of
//! Zenko declarative DAG workflows (`zenko workflows list|show|run|approve|delete|history`).

use super::*;
use zenko_core::{
    IPC_METHOD_WORKFLOW_APPROVE, IPC_METHOD_WORKFLOW_DELETE, IPC_METHOD_WORKFLOW_GET,
    IPC_METHOD_WORKFLOW_RUN, IPC_METHOD_WORKFLOW_RUNS, IPC_METHOD_WORKFLOWS_LIST,
    WORKFLOW_STAGE_TIMEOUT_SECS, WorkflowRunRecord, WorkflowRunStatus, WorkflowSpec,
    WorkflowTelemetry,
};

fn resolve_ws(cfg: &ZenkoConfig, workspace: Option<PathBuf>) -> PathBuf {
    workspace.unwrap_or_else(|| cfg.resolved_workspace_dir())
}

pub async fn run_workflows_list(
    config_path: &Path,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = resolve_ws(&cfg, workspace);
    let payload = json!({ "workspace": ws.display().to_string() });

    let workflows: Vec<WorkflowSpec> =
        match ipc_call(&cfg, IPC_METHOD_WORKFLOWS_LIST, payload).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                serde_json::from_value(val["workflows"].clone())
                    .context("invalid workflows list response")?
            }
            Err(_) => zenko_memory::list_workflows(&cfg.resolved_data_dir(), &ws),
        };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&workflows)?);
        return Ok(());
    }

    if workflows.is_empty() {
        println!("No workflows available for workspace {}.", ws.display());
        return Ok(());
    }

    println!(
        "Zenko Workflows ({}) · workspace {}",
        workflows.len(),
        ws.display()
    );
    for wf in &workflows {
        println!(
            "  - {:<24} [{:<6} · {:<9}] {:>2} stage(s) — {}",
            wf.slug,
            wf.status.as_str(),
            wf.source.as_str(),
            wf.stages.len(),
            wf.description
        );
    }
    Ok(())
}

pub async fn run_workflows_show(
    config_path: &Path,
    slug: &str,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = resolve_ws(&cfg, workspace);
    let payload = json!({
        "slug": slug,
        "workspace": ws.display().to_string(),
    });

    let (wf, telemetry): (WorkflowSpec, Option<WorkflowTelemetry>) =
        match ipc_call(&cfg, IPC_METHOD_WORKFLOW_GET, payload).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                let wf: WorkflowSpec = serde_json::from_value(val["workflow"].clone())
                    .context("invalid workflow response")?;
                let telemetry: Option<WorkflowTelemetry> =
                    serde_json::from_value(val["telemetry"].clone()).ok();
                (wf, telemetry)
            }
            Err(_) => {
                let wf = zenko_memory::get_workflow(&cfg.resolved_data_dir(), &ws, slug)
                    .ok_or_else(|| anyhow::anyhow!("workflow `{slug}` not found"))?;
                let store = SqliteStore::open(cfg.db_path())?;
                let telemetry = Some(store.workflow_telemetry_for(&wf.slug));
                (wf, telemetry)
            }
        };

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "workflow": wf,
                "telemetry": telemetry,
            }))?
        );
        return Ok(());
    }

    println!(
        "{} (`{}`) · {} · {} · {} stage(s)",
        wf.name,
        wf.slug,
        wf.status.as_str(),
        wf.source.as_str(),
        wf.stages.len()
    );
    if !wf.description.is_empty() {
        println!("  {}", wf.description);
    }
    if !wf.triggers.is_empty() {
        println!("  Triggers: {}", wf.triggers.join(", "));
    }
    for st in &wf.stages {
        let deps = match st.depends_on.is_empty() {
            true => "root".to_string(),
            false => format!("after [{}]", st.depends_on.join(", ")),
        };
        let cmd_line = match st.command.is_empty() {
            true => st.prompt.as_deref().unwrap_or("(agent stage)").to_string(),
            false => st.command.join(" "),
        };
        println!(
            "  [{}: {}] ({deps}) -> {}",
            st.id,
            st.kind.as_str(),
            cmd_line
        );
    }
    if let Some(t) = telemetry
        && t.total_runs > 0
    {
        println!(
            "  Telemetry: {} run(s) · {} succeeded · avg {}ms",
            t.total_runs, t.passed_runs, t.avg_duration_ms
        );
    }
    Ok(())
}

pub async fn run_workflows_run(
    config_path: &Path,
    slug: &str,
    goal: Option<String>,
    resume_run_id: Option<String>,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<i32> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = resolve_ws(&cfg, workspace);
    let mut payload = json!({
        "slug": slug,
        "workspace": ws.display().to_string(),
    });
    if let Some(ref g) = goal {
        payload["goal"] = json!(g);
    }
    if let Some(ref rid) = resume_run_id {
        payload["resume_run_id"] = json!(rid);
    }

    let timeout = Some(Duration::from_secs(
        WORKFLOW_STAGE_TIMEOUT_SECS.saturating_mul(4),
    ));
    let record: WorkflowRunRecord =
        match ipc_call_timeout(&cfg, IPC_METHOD_WORKFLOW_RUN, payload, timeout).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                serde_json::from_value(val).context("invalid workflow run record")?
            }
            Err(err) if is_daemon_offline(&err) => {
                let (rt, _logs) = AgentRuntime::build(config_path.to_path_buf(), cfg)?;
                rt.run_workflow(
                    slug,
                    goal.as_deref(),
                    None,
                    Some(&ws),
                    resume_run_id.as_deref(),
                    CancellationToken::new(),
                )
                .await?
            }
            Err(err) => return Err(err),
        };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&record)?);
    } else {
        println!(
            "Workflow `{}` [{}] · run {} · {}ms · {} retries",
            record.workflow_slug,
            record.status.as_str(),
            record.id,
            record.duration_ms,
            record.total_retries
        );
        for st in &record.stage_outcomes {
            let mark = match st.succeeded {
                true => "OK",
                false => "FAIL",
            };
            let code_note = st
                .exit_code
                .map(|c| format!(" exit={c}"))
                .unwrap_or_default();
            println!(
                "  [{mark:<4}] {:<16} ({}) {}ms{code_note}",
                st.stage_id,
                st.kind.as_str(),
                st.duration_ms
            );
            if !st.succeeded && !st.output_excerpt.trim().is_empty() {
                println!("         {}", st.output_excerpt.trim());
            }
        }
    }

    Ok(match record.status {
        WorkflowRunStatus::Succeeded => EXIT_OK,
        _ => 1,
    })
}

pub async fn run_workflows_approve(
    config_path: &Path,
    slug: &str,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = resolve_ws(&cfg, workspace);
    let payload = json!({
        "slug": slug,
        "workspace": ws.display().to_string(),
    });

    let wf: WorkflowSpec = match ipc_call(&cfg, IPC_METHOD_WORKFLOW_APPROVE, payload).await {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid workflow approve response")?
        }
        Err(_) => zenko_memory::approve_workflow(&cfg.resolved_data_dir(), &ws, slug)?,
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&wf)?);
    } else {
        println!("Approved workflow `{}` ({}).", wf.slug, wf.status.as_str());
    }
    Ok(())
}

pub async fn run_workflows_delete(
    config_path: &Path,
    slug: &str,
    workspace: Option<PathBuf>,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = resolve_ws(&cfg, workspace);
    let payload = json!({
        "slug": slug,
        "workspace": ws.display().to_string(),
    });

    let deleted: bool = match ipc_call(&cfg, IPC_METHOD_WORKFLOW_DELETE, payload).await {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            val["deleted"].as_bool().unwrap_or(false)
        }
        Err(_) => zenko_memory::delete_workflow(&cfg.resolved_data_dir(), &ws, slug)?,
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&json!({ "slug": slug, "deleted": deleted }))?);
    } else if deleted {
        println!("Deleted workflow `{slug}`.");
    } else {
        println!("Workflow `{slug}` was not found (or is a built-in virtual workflow).");
    }
    Ok(())
}

pub async fn run_workflows_history(
    config_path: &Path,
    slug: Option<String>,
    limit: usize,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let mut payload = json!({ "limit": limit });
    if let Some(ref s) = slug {
        payload["slug"] = json!(s);
    }

    let runs: Vec<WorkflowRunRecord> =
        match ipc_call(&cfg, IPC_METHOD_WORKFLOW_RUNS, payload).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                serde_json::from_value(val["runs"].clone())
                    .context("invalid workflow runs response")?
            }
            Err(_) => {
                let store = SqliteStore::open(cfg.db_path())?;
                store.list_workflow_runs(slug.as_deref(), limit)?
            }
        };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&runs)?);
        return Ok(());
    }

    if runs.is_empty() {
        println!("No workflow runs recorded.");
        return Ok(());
    }

    println!("Recent Workflow Runs ({}):", runs.len());
    for r in &runs {
        println!(
            "  - {} · {:<22} [{:<9}] {}ms · {} stage(s) · {}",
            r.id,
            r.workflow_slug,
            r.status.as_str(),
            r.duration_ms,
            r.stage_outcomes.len(),
            r.created_at.format("%Y-%m-%d %H:%M:%S UTC")
        );
    }
    Ok(())
}
