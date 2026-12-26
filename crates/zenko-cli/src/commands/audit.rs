//! Zenko Shield — Pure-Rust Zero-LLM Harness Security & Hygiene Audit CLI (`zenko audit`).

use super::*;
use std::fmt::Write as _;
use zenko_core::{
    AuditOutputFormat, AuditSeverity, EXIT_ERROR, HarnessAuditReport, IPC_METHOD_AUDIT_RUN,
    SecretVault,
};

fn render_audit_text(report: &HarnessAuditReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Zenko Shield Audit [Grade {}] · Score {}/100 · {} checks · {}ms",
        report.grade, report.score, report.checks_run, report.elapsed_ms
    );
    let _ = writeln!(
        out,
        "  Summary   : {} critical · {} high · {} medium · {} low · {} info",
        report.critical_count,
        report.high_count,
        report.medium_count,
        report.low_count,
        report.info_count
    );
    let _ = writeln!(out, "  Categories:");
    for cat in &report.categories {
        let _ = writeln!(
            out,
            "    - {:<20} {:>3}/100  ({} findings)",
            cat.label, cat.score, cat.findings_count
        );
    }
    if !report.findings.is_empty() {
        let _ = writeln!(out, "  Findings:");
        for f in &report.findings {
            let _ = writeln!(
                out,
                "    [{} | {}] {} — {}",
                f.severity.as_str().to_uppercase(),
                f.id,
                f.title,
                f.location
            );
            let _ = writeln!(out, "      Detail      : {}", f.detail);
            let _ = writeln!(out, "      Remediation : {}", f.remediation);
        }
    }
    if !report.passed_checks.is_empty() {
        let _ = writeln!(out, "  Passed ({}):", report.passed_checks.len());
        for pass in &report.passed_checks {
            let _ = writeln!(out, "    + {pass}");
        }
    }
    out
}

pub async fn run_audit(
    config_path: &Path,
    workspace: Option<PathBuf>,
    fail_on: Option<String>,
    format_raw: &str,
    output: Option<PathBuf>,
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

    let parsed_format = match AuditOutputFormat::parse_loose(format_raw) {
        Some(fmt) => fmt,
        None => anyhow::bail!(
            "invalid `--format` value `{format_raw}` (expected: text | json | sarif)"
        ),
    };
    let effective_format = match (parsed_format, json_out) {
        (AuditOutputFormat::Sarif, _) => AuditOutputFormat::Sarif,
        (AuditOutputFormat::Json, _) | (AuditOutputFormat::Text, true) => AuditOutputFormat::Json,
        (AuditOutputFormat::Text, false) => AuditOutputFormat::Text,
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

    let chain_path = cfg
        .resolved_data_dir()
        .join(zenko_core::SECURITY_AUDIT_LOG_FILENAME);
    let chain_report = zenko_core::SecurityAuditLog::verify_file(&chain_path);

    let rendered = match effective_format {
        AuditOutputFormat::Sarif => {
            let sarif = zenko_runtime::render_harness_audit_sarif(&report);
            serde_json::to_string_pretty(&sarif)?
        }
        AuditOutputFormat::Json => {
            let mut val = serde_json::to_value(&report)?;
            if let Some(map) = val.as_object_mut() {
                map.insert(
                    "security_audit_chain".into(),
                    serde_json::to_value(&chain_report)?,
                );
            }
            serde_json::to_string_pretty(&val)?
        }
        AuditOutputFormat::Text => {
            let mut txt = render_audit_text(&report);
            let chain_status = match chain_report.valid {
                true => format!(
                    "VALID ({} entries, head={})",
                    chain_report.entries_verified,
                    &chain_report.head_hash[..chain_report.head_hash.len().min(12)]
                ),
                false => format!(
                    "TAMPERED at seq {:?}: {}",
                    chain_report.first_broken_seq,
                    chain_report.error.as_deref().unwrap_or("chain broken")
                ),
            };
            txt.push_str(&format!("\nSecurity Audit Hash Chain: {chain_status}\n"));
            txt
        }
    };

    match output {
        Some(path) => {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create directory {}", parent.display()))?;
            }
            let payload = match rendered.ends_with('\n') {
                true => rendered,
                false => format!("{rendered}\n"),
            };
            std::fs::write(&path, payload)
                .with_context(|| format!("failed to write audit report to {}", path.display()))?;
            match json_out {
                true => println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "written": path.display().to_string(),
                        "format": effective_format.as_str(),
                        "grade": report.grade,
                        "score": report.score,
                        "findings": report.findings.len(),
                    }))?
                ),
                false => println!(
                    "Wrote Zenko Shield {} audit (Grade {} · {}/100 · {} finding(s)) to {}",
                    effective_format.as_str().to_uppercase(),
                    report.grade,
                    report.score,
                    report.findings.len(),
                    path.display()
                ),
            }
        }
        None => match effective_format {
            AuditOutputFormat::Text => print!("{rendered}"),
            AuditOutputFormat::Json | AuditOutputFormat::Sarif => println!("{rendered}"),
        },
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
