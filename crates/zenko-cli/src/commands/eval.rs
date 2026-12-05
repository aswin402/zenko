//! Offline deterministic Self-Improvement Benchmark & Regression Eval CLI (`zenko eval`).

use super::*;
use zenko_core::{EVAL_DEFAULT_CASE_LIMIT, IPC_METHOD_EVAL_RUN, SelfImprovementEvalReport};

pub async fn run_eval(
    config_path: &Path,
    workspace: Option<PathBuf>,
    limit: usize,
    json_out: bool,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = workspace.unwrap_or_else(|| cfg.resolved_workspace_dir());
    let cap = match limit {
        0 => EVAL_DEFAULT_CASE_LIMIT,
        n => n,
    };

    let report: SelfImprovementEvalReport = match ipc_call(
        &cfg,
        IPC_METHOD_EVAL_RUN,
        json!({
            "workspace": ws.display().to_string(),
            "limit": cap,
        }),
    )
    .await
    {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid eval report from daemon")?
        }
        Err(_) => {
            let store = SqliteStore::open(cfg.db_path())?;
            let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
                .with_hub_dir(cfg.resolved_hub_dir());
            zenko_runtime::run_self_improvement_eval(&store, &snaps, &cfg.skills, &ws, cap)?
        }
    };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    println!(
        "Zenko Self-Improvement Eval [{}] · Score {:.0}% · {}ms",
        report.grade.to_uppercase(),
        report.composite_score * 100.0,
        report.elapsed_ms
    );
    println!(
        "  Case Retrieval : Recall@{} {:.0}% · MRR {:.2} ({} cases replayed)",
        report.retrieval_top_k,
        report.retrieval_recall_at_k * 100.0,
        report.retrieval_mrr,
        report.cases_evaluated
    );
    println!(
        "  Context Graph  : avg utility {:.2}x ({} URIs tracked, {} low-utility <0.90x)",
        report.avg_context_utility, report.tracked_outcome_uris, report.low_utility_uris
    );
    println!(
        "  Skills         : {} evaluated · {} regressed/high-friction",
        report.skills_evaluated,
        report.regressed_skills.len()
    );
    for sk in &report.regressed_skills {
        println!(
            "    - {} [{}] friction={:.0}% (loads={})",
            sk.slug,
            sk.health.as_str(),
            sk.friction_rate * 100.0,
            sk.loaded_count
        );
    }
    if let Some(ref ov) = report.skill_overlap {
        println!(
            "  Skill Overlap  : {} analyzed · {} overlapping pair(s) · {} intra-redundant section(s) (~{} redundant tok)",
            ov.skills_analyzed,
            ov.catalog_overlaps.len(),
            ov.intra_redundancies.len(),
            ov.estimated_redundant_tokens
        );
    }
    if !report.skill_lift_summaries.is_empty() {
        let pos = report
            .skill_lift_summaries
            .iter()
            .filter(|s| s.verdict == zenko_core::SkillLiftVerdict::PositiveLift)
            .count();
        let neg = report
            .skill_lift_summaries
            .iter()
            .filter(|s| s.verdict == zenko_core::SkillLiftVerdict::NegativeLift)
            .count();
        println!(
            "  Skill Lift (5D): {} tracked · {} positive lift · {} negative lift",
            report.skill_lift_summaries.len(),
            pos,
            neg
        );
        for s in report.skill_lift_summaries.iter().take(4) {
            println!(
                "    - {} [{} · 5D {}/100] lift {:+.0}% (C:{} D:{} Ef:{} Ey:{} S:{})",
                s.slug,
                s.verdict.as_str(),
                s.dimensions.overall,
                s.composite_lift * 100.0,
                s.dimensions.correctness,
                s.dimensions.discoverability,
                s.dimensions.effectiveness,
                s.dimensions.efficiency,
                s.dimensions.security
            );
        }
    }
    if !report.trigger_replay_reports.is_empty() {
        let passed = report
            .trigger_replay_reports
            .iter()
            .filter(|r| r.passed)
            .count();
        println!(
            "  Trigger Evals  : {}/{} `evals.json` contract(s) passed",
            passed,
            report.trigger_replay_reports.len()
        );
    }
    println!(
        "  Workflows      : {} evaluated · pass {:.0}% (recent delta {:+.0}%)",
        report.workflows_evaluated,
        report.workflow_overall_pass_rate * 100.0,
        report.workflow_pass_rate_delta * 100.0
    );
    println!(
        "  Model Booster  : {} profile(s) · avg reliability {:.0}% · {} high-friction diet active",
        report.models_tracked,
        report.avg_model_reliability * 100.0,
        report.high_friction_models
    );
    if !report.recommendations.is_empty() {
        println!("  Recommendations:");
        for rec in &report.recommendations {
            println!("    - {rec}");
        }
    }
    Ok(())
}
