//! `skill_eval` — Deferred SkillOpt Evaluation, Paired A/B `evalkit` (McNemar + Bootstrap CI),
//! Full Skill Health Diagnostics, On-Demand Sleep Consolidation, and Regression Auto-Rollback Tool.
//!
//! Backed by `zenko_core::SkillOptBridge` to avoid circular dependencies with `zenko-runtime`.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    Result, RiskLevel, SkillEvalAction, SkillOptBridge, TOOL_SKILL_EVAL, Tool,
    ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, ZenkoError, is_skill_eval_args_mutating,
};

pub struct SkillEvalTool {
    bridge: Arc<dyn SkillOptBridge>,
}

impl SkillEvalTool {
    pub fn new(bridge: Arc<dyn SkillOptBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for SkillEvalTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_skill_eval_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_SKILL_EVAL.into(),
            description: "Evaluate and optimize Agent Skills with SkillOpt rigor: run `evals.json` trigger + verifier contracts (`run`), compare baseline vs candidate/proposal via paired A/B `evalkit` with exact two-sided McNemar test & bootstrap 95% CI (`compare`), inspect full 5D lift/overlap/quality/drift/rejected-edit health (`health`), run an on-demand Sleep consolidation cycle (`sleep_cycle`), or roll back regressed skills (`rollback_regressed`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["run", "compare", "health", "sleep_cycle", "rollback_regressed"],
                        "description": "Evaluation or SkillOpt action to execute."
                    },
                    "slug": { "type": "string", "description": "Optional skill slug (required for `compare`)." },
                    "proposal_id": { "type": "string", "description": "Optional pending `skill_patch_proposals` ID to compare against the active skill." },
                    "candidate_content": { "type": "string", "description": "Optional inline candidate `SKILL.md` body for `compare`." },
                    "run_verifiers": { "type": "boolean", "description": "When true in `run`, executes safe argv `verify_cmd` entries inside `evals.json` tasks (default false)." },
                    "dry_run": { "type": "boolean", "description": "When true in `sleep_cycle`, inspects stale/drifted/oversized skills without mutating SQLite or rolling back (default false)." }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action_raw = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action` for `skill_eval`".into()))?;
        let action = SkillEvalAction::parse(action_raw).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "unknown `skill_eval` action `{action_raw}` (expected run, compare, health, sleep_cycle, rollback_regressed)"
            ))
        })?;
        let slug = args
            .get("slug")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        match action {
            SkillEvalAction::Health => {
                let report = self.bridge.full_skill_health()?;
                let summary = format!(
                    "Skill Health Report: telemetry={}, lift_summaries={}, quality_reports={}, lint_findings={}, conflict_reports={}, security_reports={}, trigger_replays={}, rejected_edits={}, pending_proposals={}",
                    report.telemetry.len(),
                    report.lift_summaries.len(),
                    report.quality_reports.len(),
                    report.lint.len(),
                    report.conflict_reports.len(),
                    report.security_reports.len(),
                    report.trigger_replays.len(),
                    report.rejected_edits.len(),
                    report.patch_proposals.len()
                );
                let mut out = ToolOutput::ok(summary);
                out.metadata = serde_json::to_value(&report).ok();
                Ok(out)
            }
            SkillEvalAction::Run => {
                let run_verifiers = args
                    .get("run_verifiers")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let payload = self
                    .bridge
                    .run_skill_eval(slug, &ctx.workspace_dir, run_verifiers, cancel)
                    .await?;
                let rendered = serde_json::to_string_pretty(&payload)
                    .unwrap_or_else(|_| payload.to_string());
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(payload);
                Ok(out)
            }
            SkillEvalAction::Compare => {
                let target_slug = slug.ok_or_else(|| {
                    ZenkoError::Tool("`skill_eval(action=\"compare\")` requires `slug`".into())
                })?;
                let candidate_content = args
                    .get("candidate_content")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty());
                let proposal_id = args
                    .get("proposal_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let cmp = self
                    .bridge
                    .compare_skill_candidate(
                        target_slug,
                        candidate_content,
                        proposal_id,
                        &ctx.workspace_dir,
                        cancel,
                    )
                    .await?;
                let summary = format!(
                    "SkillOpt EvalKit (`{target_slug}`): pairs={}, baseline={:.3} -> candidate={:.3} (delta={:+.3}, 95% CI [{:+.3}, {:+.3}], McNemar p={:.4}, wins={}/losses={}, regressions={}) => {}",
                    cmp.pairs_evaluated,
                    cmp.baseline_mean,
                    cmp.candidate_mean,
                    cmp.mean_delta,
                    cmp.bootstrap_ci_low,
                    cmp.bootstrap_ci_high,
                    cmp.mcnemar_p_value,
                    cmp.b_only_wins,
                    cmp.a_only_wins,
                    cmp.regressions,
                    cmp.gate_reason
                );
                let mut out = ToolOutput::ok(summary);
                out.metadata = serde_json::to_value(&cmp).ok();
                Ok(out)
            }
            SkillEvalAction::SleepCycle => {
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let summary = self
                    .bridge
                    .run_sleep_cycle(&ctx.workspace_dir, dry_run, cancel)
                    .await?;
                let mut out = ToolOutput::ok(summary.detail.clone());
                out.metadata = serde_json::to_value(&summary).ok();
                Ok(out)
            }
            SkillEvalAction::RollbackRegressed => {
                let rolled = self.bridge.rollback_regressed_skills()?;
                let msg = match rolled.is_empty() {
                    true => "No regressed skills with linked rollback snapshots found.".into(),
                    false => format!(
                        "Rolled back {} regressed skill(s) and logged into rejected-edit buffer: {}",
                        rolled.len(),
                        rolled.join(", ")
                    ),
                };
                let mut out = ToolOutput::ok(msg);
                out.metadata = Some(json!({ "rolled_back": rolled }));
                Ok(out)
            }
        }
    }
}
