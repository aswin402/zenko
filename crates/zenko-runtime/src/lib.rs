pub mod activity_logger;
pub mod adaptive_loop;
pub mod agents;
pub mod artifacts;
pub mod audit;
pub mod audit_sarif;
pub mod case_miner;
pub mod checkpoint;
pub mod compaction;
pub mod context_bench;
pub mod context_engine;
pub mod control_math;
pub mod dream;
pub mod economy;
pub mod erasure;
pub mod eval;
pub mod export;
pub mod file_state;
pub mod goals;
pub mod host_launch;
pub mod jobs;
pub mod local_runtime;
pub mod log_store;
pub mod orchestrator;
pub mod policy;
pub mod prefix_cache;
pub mod quality_hooks;
pub mod read_less;
pub mod runtime;
pub mod scheduler;
pub mod shunt;
pub mod skill_lift;
pub mod skill_opt;
pub mod suggest;
pub mod telemetry;
#[cfg(test)]
mod tool_lattice_bench;
pub mod tool_eval;
pub mod tool_router;
pub mod watchers;
pub mod workflow_miner;
pub mod workflows;
pub mod worktree;
pub mod zpowers;

pub use activity_logger::{
    ActivityTracker, RenderedActivity, run_activity_logger, run_activity_logger_silent,
};
pub use agents::{
    SubagentSupervisor, extract_json_payload, format_output_schema_instruction, is_nuclear_family,
    resolve_role_model, validate_json_schema,
};
pub use artifacts::{
    count_session_artifacts, format_head_tail_preview, prune_old_artifacts,
    spill_tool_output_if_oversized,
};
pub use checkpoint::CheckpointManager;
pub use compaction::{
    CheckpointPlan, CheckpointSlice, MicrocompactStats, SkiRentalCachePolicy,
    StrategicBoundaryKind, build_abandoned_branch_summary, build_compaction_prompt,
    build_deterministic_checkpoint, calibrate_bytes_per_token, compact_messages_to_budget,
    compact_messages_to_budget_calibrated, effective_compaction_window, estimate_messages_tokens,
    estimate_messages_tokens_calibrated, estimate_text_tokens, estimate_text_tokens_calibrated,
    estimate_tool_specs_tokens, estimate_tool_specs_tokens_calibrated,
    evaluate_strategic_phase_compaction, extract_compaction_file_ledger,
    is_provider_context_overflow_error, message_raw_bytes, microcompact_messages,
    microcompact_messages_at_pinned_cut, microcompact_messages_at_pinned_cut_ext,
    microcompact_messages_calibrated, microcompact_messages_guarded,
    microcompact_messages_ski_rental, plan_checkpoint_split, plan_checkpoint_split_calibrated,
    prepend_checkpoint_to_messages, sanitize_message_tool_pairs, ski_rental_roi_satisfied,
    slice_from_latest_checkpoint, tool_specs_raw_bytes, usable_input_window,
};
pub use context_bench::{
    ContextBenchReport, ContextBenchWorkloadResult, run_context_benchmark_suite,
};
pub use context_engine::{
    AssembledTailContext, TailContextBlock, TailContextBuilder, compute_context_score,
    match_relevant_skills, match_relevant_skills_with_adjustments,
    match_relevant_skills_with_session_state, retrieve_ranked_context,
};
pub use local_runtime::LocalRuntimeSupervisor;
pub use skill_lift::{
    build_turn0_lift_adjustments, compute_skill_lift_summaries,
    evaluate_all_skill_trigger_contracts, evaluate_skill_trigger_contract,
    load_skill_eval_contract,
};
pub use tool_eval::{
    CatalogDiscoveryAudit, FullCatalogAuditReport, ScopeWireBudgetReport, ToolEvalCaseResult,
    ToolEvalRunReport, ToolEvalSuite, audit_full_runtime_catalog, run_live_tool_eval,
    run_live_tool_eval_with_profile,
};
pub use skill_opt::{
    assign_eval_split, audit_skill_freshness_and_drift, blend_eval_score,
    build_contrastive_episodes_block, check_and_rollback_regressed_skills, evaluate_paired_ab_gate,
    exact_mcnemar_two_sided_p, format_rejected_edits_prompt_block, harvest_and_mine_eval_tasks,
    paired_bootstrap_ci, run_skillopt_sleep_stage0, score_skill_candidate_ab,
    validate_and_gate_proposed_patch,
};
pub use dream::{dream_status, run_dream_cycle, run_dream_worker};
pub use audit::run_harness_audit;
pub use audit_sarif::{normalize_sarif_artifact_uri, render_harness_audit_sarif};
pub use eval::run_self_improvement_eval;
pub use export::{export_batch, export_session};
pub use file_state::SessionFileTracker;
pub use goals::{apply_verify_transition, execute_goal_iteration, run_goal_loop_scheduler, run_verify_argv};
pub use host_launch::{
    ZenkoBrowserLaunchOutcome, launch_standalone_zenko_browser, validate_zenko_browser_launch_url,
};
pub use jobs::{LocalJobSupervisor, read_job_log_slice, read_job_log_slice_sync};
pub use log_store::{
    CategorizedLogSink, install_panic_hook, record_standalone_log, wire_debug_enabled,
};
pub use orchestrator::brainstorm::ClarificationHub;
pub use policy::{
    PolicyVerdict, ShellPolicyInspection, evaluate_policy, evaluate_verify_command_safety,
    inspect_shell_policy, run_hooks,
};
pub use prefix_cache::SessionPrefixTracker;
pub use quality_hooks::{
    build_hook_profile_status, check_pre_tool_secret_guard, run_post_edit_stack_check,
    run_stop_diff_hygiene, scan_post_edit_hygiene,
};
pub use runtime::{AgentRuntime, TurnOptions, TurnResult};
pub use scheduler::{ToolWave, execute_tool_waves, partition_tool_waves};
pub use suggest::{
    SuggestCandidate, SuggestResponse, SuggestStats, ZenkoSuggestIndex,
    collect_workspace_slot_targets,
};
pub use telemetry::{LogBroadcastLayer, LogBuffer, current_rss_bytes};
pub use watchers::run_workspace_watchers;
