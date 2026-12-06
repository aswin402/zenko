//! SkillOpt Text-Space Optimizer & Sleep Consolidation Engine (native Rust).
//!
//! Adapts Microsoft Research's SkillOpt (`arXiv:2605.23904`) + SkillOpt-Sleep natively inside
//! Zenko's event-driven Dream & Runtime stack:
//! - `evalkit`: pure-Rust exact two-sided McNemar test, deterministic paired bootstrap 95% CI,
//!   hard/soft/mixed scoring, held-out `valid_select`/`valid_unseen` split gating, and
//!   `gate_no_regression` enforcement.
//! - `sleep`: 6-stage offline/on-demand consolidation (`Harvest -> Mine -> Contrastive Pairs ->
//!   Bounded Edit Validation Gate -> Rejected-Edit Buffer -> Linked-Snapshot Auto-Rollback`).

pub mod evalkit;
pub mod sleep;

pub use evalkit::{
    assign_eval_split, blend_eval_score, evaluate_paired_ab_gate, exact_mcnemar_two_sided_p,
    paired_bootstrap_ci, score_skill_candidate_ab,
};
pub use sleep::{
    audit_skill_freshness_and_drift, build_contrastive_episodes_block,
    check_and_rollback_regressed_skills, format_rejected_edits_prompt_block,
    harvest_and_mine_eval_tasks, run_skillopt_sleep_stage0, validate_and_gate_proposed_patch,
};
