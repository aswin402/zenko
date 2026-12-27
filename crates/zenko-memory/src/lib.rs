pub mod algorithms;
pub mod belief;
pub mod brain;
pub mod branch;
pub mod builtin_skills;
pub mod compress;
pub mod context_fs;
pub mod context_tiers;
pub mod datalog;
pub mod episode;
pub mod glossary;
pub mod greeting;
pub mod host_probe;
pub mod knowledge_graph;
pub mod mental_model;
pub mod modal_extract;
pub mod model2vec;
pub mod motif;
pub mod okf;
pub mod packer;
pub mod packs;
pub mod pageindex;
pub mod profile;
pub mod query_intelligence;
pub mod research_dossier;
pub mod resources;
pub mod skill_conflict;
pub mod skill_lint;
pub mod skill_overlap;
pub mod skill_security;
pub mod skill_splitter;
pub mod snapshot;
pub mod sqlite;
pub mod starter_packs;
pub mod temporal_anchor;
pub mod turboquant;
pub mod workflows;

pub use algorithms::{
    ConsolidationGuardVerdict, FtsQueryPlan, ProvenanceVerdict, build_fts5_queries,
    build_fts5_query_plan, check_chronological_supersede_freshness, check_lossless_merge_literals,
    compute_simhash64, evaluate_consolidation_guard, extract_consolidation_depth,
    extract_consolidation_provenance, extract_hard_literals, extract_memory_file_paths,
    extract_normative_tokens, extract_searchable_event_text, filter_query_terms,
    find_missing_workspace_paths, hamming_distance, hybrid_memory_score,
    hybrid_memory_score_with_vector, is_generic_code_term, is_stopword, parse_since_window,
    project_scope_for_workspace, relaxed_term_overlap, resolve_git_root, sanitize_memory_text,
    sanitize_memory_text_with_secrets, shingle_jaccard, stamp_consolidation_metadata,
    tokenize_terms, verify_hard_literal_provenance,
};
pub use belief::{
    BeliefRevisionDecision, MemoryAuthorityTier, Opinion, SourceTrust, can_supersede_memory,
    canonical_claim_key, evaluate_structured_claim_revision,
};
pub use branch::{
    BranchDiffDelta, BranchDiffReport, BranchInfo, BranchMemoryRecord, BranchMergeAction,
    BranchMergeReport, CherryPickReport, MemoryBranchRegistry, MemoryBranchSnapshot, MergeStrategy,
    ShadowCanaryVerdict,
};
pub use builtin_skills::builtin_skills;
pub use compress::{MarkdownCompressionOutcome, compress_markdown_doc};
pub use context_fs::{
    build_context_manifest, format_context_uri, hierarchical_retrieve,
    hierarchical_retrieve_for_session, is_context_uri, parse_context_uri, resolve_context_uri,
    sync_frontmatter_stable_ids,
};
pub use context_tiers::{
    extract_context_links, render_context_tier, synthesize_l0_abstract, synthesize_l1_overview,
};
pub use datalog::{
    DatalogAtom, DatalogEvalReport, DatalogFact, DatalogLiteral, DatalogRule, DatalogTerm,
    DerivationStep, evaluate_datalog, parse_datalog_rules, project_knowledge_graph_to_edb,
};
pub use episode::{
    CausalDataflowEdge, CausalPhase, CausalRootCauseHop, CausalStep, EpisodeSegment,
    EpisodeTurnInput, FailureRootCauseReport, StateDataflowGraph, StateTrajectoryStep,
    build_state_dataflow_graph, extract_causal_trajectory, extract_step_state_keys,
    format_episodes_overview, segment_turns_by_surprise, trace_failure_root_cause,
};
pub use greeting::{PersonaGreetingSnapshot, clean_greeting_line, derive_persona_greeting};
pub use glossary::GlossaryGraph;
pub use host_probe::{
    find_binary_on_path, format_compact_machine_fingerprint, parse_desktop_exec_argv,
    parse_mimeapps_defaults, parse_xdg_user_dirs, probe_host_apps, probe_host_dirs,
    probe_host_profile, sync_host_environment,
};
pub use knowledge_graph::{CsrKnowledgeGraph, KnowledgeGraphSearchIndex};
pub use mental_model::{
    FaithfulnessReport, MentalModelRecord, audit_claim_faithfulness, get_or_refresh_mental_model,
    invalidate_mental_models_for_scope, normalize_mental_model_key,
};
pub use modal_extract::{
    ColumnNumericStats, ContentModality, DocumentModalSummary, ParsedDiagram, ParsedEquation,
    ParsedTable, extract_all_modalities, extract_markdown_diagrams, extract_markdown_equations,
    extract_markdown_tables,
};
pub use model2vec::{Model2VecModel, discover_local_model2vec, global_model2vec};
pub use motif::{
    MotifEdge, MotifMatch, MotifNode, MotifPattern, MotifSearchReport, find_motif_matches,
};
pub use packs::{
    export_capability_pack, export_skill_with_adapter, import_capability_pack,
};
pub use packer::{
    DedupAction, PackCandidate, PackTier, PackedItem, SessionContextDedupWindow,
    apply_long_context_reorder, pack_submodular_celf,
};
pub use pageindex::{
    ForestDocumentEntry, ForestHit, ForestSearchResult, PageIndexBuildStats, PageIndexConfig,
    PageIndexForest, PageIndexHit, PageIndexNode, PageIndexReasonedResult, PageIndexSearchResult,
    PageIndexTree, TocEntry, TocVerificationReport,
};
pub use profile::build_static_dynamic_profile;
pub use query_intelligence::{
    SemanticQueryCache, assess_cousin_entity_abstention, is_faq_candidate_hit, is_faq_direct_hit,
    rewrite_followup_query, score_faq_candidate,
};
pub use resources::{commit_session_window, mount_resource_tree, sanitize_resource_slug};
pub use skill_conflict::{
    CodeSymbolDef, detect_skill_code_conflicts, extract_workspace_code_symbols,
};
pub use skill_lint::{
    lint_all_skills, lint_all_skills_with_overlap, lint_skill, score_skill_quality,
    score_skill_quality_with_precomputed,
};
pub use skill_overlap::{
    analyze_skill_catalog_overlap, are_skills_semantically_redundant, detect_intra_skill_redundancy,
    find_overlapping_skills_for,
};
pub use skill_security::scan_skill_security;
pub use skill_splitter::{
    AppliedSkillOpsOutcome, apply_bounded_skill_edit_ops, parse_h2_sections,
    plan_hub_and_spoke_split, upsert_protected_learned_block,
};
pub use snapshot::{
    SkillDoc, SnapshotManager, SnapshotPolicyFlags, WorkspaceSnapshot, estimate_tokens,
    parse_skill_doc_from_markdown,
};
pub use sqlite::{SqliteDashboardMetrics, SqliteStore};
pub use starter_packs::{
    all_starter_pack_skill_templates, auto_active_starter_skills, auto_active_starter_workflows,
    build_starter_pack, build_starter_pack_for_workspace, find_starter_pack_skill,
    recommend_starter_packs, starter_pack_companion_skill,
};
pub use temporal_anchor::{
    CalendarDate, append_temporal_anchor_if_needed, extract_embedded_date, resolve_relative_dates,
};
pub use turboquant::{
    PreparedTurboQuery, TurboQuantCodec, TurboQuantVector, fwht_inplace, normalize_turboquant_dim,
};
pub use workflows::{
    approve_workflow, builtin_workflows, delete_workflow, get_workflow, get_workflow_with_policy,
    list_workflow_snapshots, list_workflows, list_workflows_with_policy, match_relevant_workflows,
    match_relevant_workflows_with_policy, patch_workflow, render_workflow_markdown,
    rollback_workflow, sanitize_workflow_slug, save_workflow, set_workflow_status,
    validate_and_order_workflow, validate_and_partition_workflow_waves,
};
