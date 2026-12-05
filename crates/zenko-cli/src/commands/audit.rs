//! Zenko Shield — Pure-Rust Zero-LLM Harness Security & Hygiene Audit CLI (`zenko audit`).

use super::*;
use zenko_core::{
    AuditSeverity, EXIT_ERROR, HarnessAuditReport, IPC_METHOD_AUDIT_RUN, SecretVault,
};

pub async fn run_audit(
    config_path: &Path,
    workspace: Option<PathBuf>,
    fail_on: Option<String>,
    json_out: bool,
) -> Result<i32> {
    let threshold = match fail_on.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match AuditSeverity::parse_loose(raw) {
            Some(sev) => Some(sev),
            None => anyhow::bail!(
                "invalid `--fail-on` severity `{raw}` (expected: critical | high | medium | low | info)"
            ),
        },
        None => None,
    };

    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = workspace.unwrap_or_else(|| cfg.resolved_workspace_dir());

    let report: HarnessAuditReport = match ipc_call(
        &cfg,
        IPC_METHOD_AUDIT_RUN,
        json!({ "workspace": ws.display().to_string() }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid audit report from daemon")?
        }
        Err(_) => {
            let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
            let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
                .with_hub_dir(cfg.resolved_hub_dir());
            zenko_runtime::run_harness_audit(&cfg, config_path, &vault, &snaps, &ws, None)?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Zenko Shield Audit [Grade {}] · Score {}/100 · {} checks · {}ms",
            report.grade, report.score, report.checks_run, report.elapsed_ms
        );
        println!(
            "  Summary   : {} critical · {} high · {} medium · {} low · {} info",
            report.critical_count,
            report.high_count,
            report.medium_count,
            report.low_count,
            report.info_count
        );
        println!("  Categories:");
        for cat in &report.categories {
            println!(
                "    - {:<20} {:>3}/100  ({} findings)",
                cat.label, cat.score, cat.findings_count
            );
        }
        if !report.findings.is_empty() {
            println!("  Findings:");
            for f in &report.findings {
                println!(
                    "    [{} | {}] {} — {}",
                    f.severity.as_str().to_uppercase(),
                    f.id,
                    f.title,
                    f.location
                );
                println!("      Detail      : {}", f.detail);
                println!("      Remediation : {}", f.remediation);
            }
        }
        if !report.passed_checks.is_empty() {
            println!("  Passed ({}):", report.passed_checks.len());
            for pass in &report.passed_checks {
                println!("    + {pass}");
            }
        }
    }

    let failed = threshold.is_some_and(|min_sev| {
        report
            .findings
            .iter()
            .any(|f| f.severity.rank() >= min_sev.rank())
    });

    Ok(match failed {
        true => EXIT_ERROR,
        false => EXIT_OK,
    })
}
