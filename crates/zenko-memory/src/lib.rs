pub mod algorithms;
pub mod brain;
pub mod builtin_skills;
pub mod compress;
pub mod okf;
pub mod research_dossier;
pub mod skill_lint;
pub mod snapshot;
pub mod sqlite;
pub mod turboquant;

pub use algorithms::{
    FtsQueryPlan, build_fts5_queries, build_fts5_query_plan, compute_simhash64,
    extract_memory_file_paths, extract_searchable_event_text, filter_query_terms,
    find_missing_workspace_paths, hamming_distance, hybrid_memory_score,
    hybrid_memory_score_with_vector, is_generic_code_term, parse_since_window,
    project_scope_for_workspace, relaxed_term_overlap, resolve_git_root, sanitize_memory_text,
    sanitize_memory_text_with_secrets, shingle_jaccard, tokenize_terms,
};
pub use builtin_skills::builtin_skills;
pub use compress::{MarkdownCompressionOutcome, compress_markdown_doc};
pub use skill_lint::{lint_all_skills, lint_skill};
pub use snapshot::{SkillDoc, SnapshotManager, WorkspaceSnapshot, estimate_tokens};
pub use sqlite::{SqliteDashboardMetrics, SqliteStore};
pub use turboquant::{
    PreparedTurboQuery, TurboQuantCodec, TurboQuantVector, fwht_inplace, normalize_turboquant_dim,
};
