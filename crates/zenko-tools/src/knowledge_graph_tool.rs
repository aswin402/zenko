//! Deferred `knowledge_graph` Tool (MegaMemory + Graphify + Obsidian Unified Engine)
//! & Live Codebase Subsystem Graph Fusion Helper.

use crate::arch_graph::analyze_workspace_architecture;
use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, RwLock};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    CONTEXT_RELATION_KINDS_ALL, ContextRelationKind, DATALOG_MAX_DERIVED_FACTS,
    GraphEdgeConfidence, KG_EDGE_KIND_CO_ACCESSED, KNOWLEDGE_GRAPH_ACTIONS,
    KNOWLEDGE_GRAPH_CONCEPT_KINDS, KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES,
    KNOWLEDGE_GRAPH_DOMAIN_TABLE, KNOWLEDGE_GRAPH_MAX_NODES, KnowledgeGraphAction,
    KnowledgeGraphEdge, KnowledgeGraphNode, KnowledgeNodeDomain, MEMORY_SCOPE_GLOBAL,
    MOTIF_MAX_MATCHES, Result, RiskLevel, SecretVault, SkillsConfig, TOOL_KNOWLEDGE_GRAPH, Tool,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZenkoError,
    find_knowledge_domain_descriptor, is_knowledge_graph_args_mutating,
};
use zenko_memory::knowledge_graph::{
    KnowledgeGraphBuildOptions, build_unified_knowledge_graph, delete_knowledge_concept,
    explain_knowledge_node, merge_knowledge_concepts, query_knowledge_graph,
    render_graph_report_markdown, shortest_knowledge_path, update_knowledge_concept,
    upsert_knowledge_concept,
};
use zenko_memory::{
    MotifPattern, SnapshotManager, SqliteStore, evaluate_datalog, find_motif_matches,
    parse_datalog_rules, project_knowledge_graph_to_edb, project_scope_for_workspace,
};

/// Extracts live codebase subsystem nodes (`code://<subsystem>`) and cross-subsystem dependency
/// edges from Phase 2's pure-Rust `arch_graph` scanner so code topology unifies seamlessly with
/// Skills, Memories, Concepts, Project Brain ADRs, Workflows, and Research Dossiers.
pub fn extract_code_subsystem_graph_extras(
    workspace_dir: &Path,
    max_files: usize,
) -> (Vec<KnowledgeGraphNode>, Vec<KnowledgeGraphEdge>) {
    let Ok(report) = analyze_workspace_architecture(workspace_dir, None, max_files.clamp(40, 280))
    else {
        return (Vec::new(), Vec::new());
    };
    let desc = find_knowledge_domain_descriptor(KnowledgeNodeDomain::CodeSubsystem);
    let mut nodes: Vec<KnowledgeGraphNode> = Vec::new();
    let mut sub_ids: BTreeSet<String> = BTreeSet::new();

    for sub in report.subsystems.iter().take(28) {
        let uri = format!("code://{}", sub.name);
        sub_ids.insert(sub.name.clone());
        nodes.push(KnowledgeGraphNode {
            id: uri,
            label: sub.name.clone(),
            domain: KnowledgeNodeDomain::CodeSubsystem,
            subtype: sub.primary_language.clone(),
            shape: desc.shape.to_string(),
            summary_l0: format!(
                "{} subsystem: {} files, {} LOC (in:{} out:{} I:{:.2})",
                sub.primary_language,
                sub.file_count,
                sub.total_loc,
                sub.inbound_edges,
                sub.outbound_edges,
                sub.instability
            ),
            why_exists: None,
            parent_id: None,
            community_id: 0,
            degree: 0,
            in_degree: 0,
            out_degree: 0,
            centrality: 0.0,
            utility_score: 1.0,
            is_god_node: false,
            is_orphan: true,
            tags: vec![sub.primary_language.clone(), sub.name.clone()],
            updated_at: None,
        });
    }

    let node_to_sub: BTreeMap<&str, &str> = report
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.subsystem.as_str()))
        .collect();
    let mut pair_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for e in &report.edges {
        if let (Some(&s_from), Some(&s_to)) = (
            node_to_sub.get(e.from.as_str()),
            node_to_sub.get(e.to.as_str()),
        ) && s_from != s_to
            && sub_ids.contains(s_from)
            && sub_ids.contains(s_to)
        {
            *pair_counts.entry((s_from, s_to)).or_insert(0) += 1;
        }
    }

    let edges: Vec<KnowledgeGraphEdge> = pair_counts
        .into_iter()
        .map(|((from_sub, to_sub), count)| KnowledgeGraphEdge {
            id: format!("code:{from_sub}->{to_sub}"),
            from: format!("code://{from_sub}"),
            to: format!("code://{to_sub}"),
            kind: "depends_on".into(),
            confidence: GraphEdgeConfidence::Extracted,
            weight: (0.85 + (count as f64).ln_1p() * 0.2).clamp(0.85, 1.5),
            reason: format!("{count} extracted source import(s)"),
            is_surprising: false,
            persisted: false,
        })
        .collect();

    (nodes, edges)
}

pub struct KnowledgeGraphTool {
    store: SqliteStore,
    snapshots: Arc<SnapshotManager>,
    vault: Option<Arc<SecretVault>>,
    skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
}

impl KnowledgeGraphTool {
    pub fn new(store: SqliteStore, snapshots: Arc<SnapshotManager>) -> Self {
        Self {
            store,
            snapshots,
            vault: None,
            skills_cfg: None,
        }
    }

    pub fn with_vault(mut self, vault: Arc<SecretVault>) -> Self {
        self.vault = Some(vault);
        self
    }

    pub fn with_skills_cfg(mut self, skills_cfg: Arc<RwLock<SkillsConfig>>) -> Self {
        self.skills_cfg = Some(skills_cfg);
        self
    }

    fn skills_config_snapshot(&self) -> SkillsConfig {
        self.skills_cfg
            .as_ref()
            .and_then(|lock| lock.read().ok().map(|g| g.clone()))
            .unwrap_or_default()
    }

    fn known_secrets(&self) -> Vec<String> {
        self.vault
            .as_ref()
            .map(|v| v.all_values())
            .unwrap_or_default()
    }

    fn scoped_snapshots(&self, ctx: &ToolContext) -> SnapshotManager {
        let _ = &self.snapshots;
        SnapshotManager::new(&ctx.data_dir, &ctx.workspace_dir).with_hub_dir(&ctx.hub_dir)
    }
}

#[async_trait]
impl Tool for KnowledgeGraphTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_knowledge_graph_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        let domains: Vec<&str> = KNOWLEDGE_GRAPH_DOMAIN_TABLE.iter().map(|d| d.id).collect();
        ToolSpec {
            name: TOOL_KNOWLEDGE_GRAPH.into(),
            description: "Query and evolve Zenko's semantic Knowledge Graph (`overview`, `query`, `explain`, `neighbors`, `shortest_path`, `god_nodes`, `communities`, `surprising`, `report`, `datalog` stratified recursive Horn-clause reasoning with proof trees, `motif` VF2 subgraph pattern matching with positive & forbidden edges, `upsert_concept`, `link`, `unlink`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": KNOWLEDGE_GRAPH_ACTIONS,
                        "description": "Graph operation to perform"
                    },
                    "query": {
                        "type": "string",
                        "description": "Semantic & lexical search query (for `query`)"
                    },
                    "uri": {
                        "type": "string",
                        "description": "Target entity URI (e.g. `zenko://skills/context-navigator`, `zenko://brain/auth`, `code://zenko-core`) for `explain` or `neighbors`"
                    },
                    "from_uri": {
                        "type": "string",
                        "description": "Source URI (for `shortest_path`, `link`, `unlink`)"
                    },
                    "to_uri": {
                        "type": "string",
                        "description": "Target URI (for `shortest_path`, `link`, `unlink`)"
                    },
                    "domain": {
                        "type": "string",
                        "enum": domains,
                        "description": "Optional domain filter (for `query` or `overview`)"
                    },
                    "include_code": {
                        "type": "boolean",
                        "description": "Include live workspace code subsystems from `arch_graph` (default true)"
                    },
                    "include_inferred": {
                        "type": "boolean",
                        "description": "Include TurboQuant cross-domain INFERRED/AMBIGUOUS bridges (default true)"
                    },
                    "title": {
                        "type": "string",
                        "description": "Concept title (for `upsert_concept`)"
                    },
                    "concept_kind": {
                        "type": "string",
                        "enum": KNOWLEDGE_GRAPH_CONCEPT_KINDS,
                        "description": "MegaMemory concept kind (for `upsert_concept`)"
                    },
                    "summary": {
                        "type": "string",
                        "description": "Concept architectural summary (for `upsert_concept`)"
                    },
                    "why_exists": {
                        "type": "string",
                        "description": "Rationale explaining why this concept/decision exists (for `upsert_concept`)"
                    },
                    "parent_uri": {
                        "type": "string",
                        "description": "Optional parent entity URI for hierarchical concept grouping (for `upsert_concept`)"
                    },
                    "relation_kind": {
                        "type": "string",
                        "enum": CONTEXT_RELATION_KINDS_ALL,
                        "description": "Typed relation edge kind (for `link`, `update_link`, or `unlink`; `unlink` also accepts `co_accessed` for PMI edges)"
                    },
                    "new_relation_kind": {
                        "type": "string",
                        "enum": CONTEXT_RELATION_KINDS_ALL,
                        "description": "Replacement edge kind (for `update_link`)"
                    },
                    "weight": {
                        "type": "number",
                        "description": "Optional relation edge weight in [0.1, 2.0] (for `link` / `update_link`)"
                    },
                    "source_uri": {
                        "type": "string",
                        "description": "Source concept URI to merge from (for `merge_concepts`)"
                    },
                    "target_uri": {
                        "type": "string",
                        "description": "Target concept URI to merge into (for `merge_concepts`)"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Concise explanation of why the relation exists (for `link`)"
                    },
                    "scope": {
                        "type": "string",
                        "enum": zenko_core::KNOWLEDGE_GRAPH_SCOPES,
                        "description": "Storage scope for `upsert_concept` (default `project`)"
                    },
                    "rules": {
                        "type": "string",
                        "description": "Stratified Datalog Horn-clause rules separated by `.` (for `datalog`, e.g. `reaches(X, Y) :- depends_on(X, Y). reaches(X, Z) :- reaches(X, Y), depends_on(Y, Z).`)"
                    },
                    "query_predicate": {
                        "type": "string",
                        "description": "Optional predicate name to filter & explain in `datalog`"
                    },
                    "explain_limit": {
                        "type": "integer",
                        "description": "Max derivation proof trees to render in `datalog` (default 5)"
                    },
                    "pattern": {
                        "type": "string",
                        "description": "VF2 subgraph motif DSL (for `motif`, e.g. `(?svc:code) -[depends_on]-> (?db:code[god=true]); (?svc) -![cites]-> (?doc:brain)`)"
                    },
                    "max_matches": {
                        "type": "integer",
                        "description": format!("Max matches for `motif` (default 20, cap {MOTIF_MAX_MATCHES})")
                    },
                    "limit": {
                        "type": "integer",
                        "description": format!("Max nodes or results (default {KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES}, max {KNOWLEDGE_GRAPH_MAX_NODES})")
                    }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("`knowledge_graph` requires `action`".into()))?;
        let Some(action) = KnowledgeGraphAction::parse(raw_action) else {
            return Ok(ToolOutput::err(format!(
                "Unknown `knowledge_graph` action `{raw_action}`. Valid: {}.",
                KNOWLEDGE_GRAPH_ACTIONS.join(", ")
            )));
        };

        // Handle mutating actions directly (no full graph scan needed first!)
        match action {
            KnowledgeGraphAction::UpsertConcept => {
                let title = args
                    .get("title")
                    .or_else(|| args.get("name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`upsert_concept` requires `title`".into()))?;
                let summary = args
                    .get("summary")
                    .or_else(|| args.get("description"))
                    .or_else(|| args.get("why_exists"))
                    .or_else(|| args.get("content"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`upsert_concept` requires `summary`".into()))?;
                let concept_kind = args
                    .get("concept_kind")
                    .and_then(Value::as_str)
                    .unwrap_or("module");
                let why_exists = args.get("why_exists").and_then(Value::as_str);
                let parent_uri = args.get("parent_uri").and_then(Value::as_str);
                let proj_scope = project_scope_for_workspace(&ctx.workspace_dir);
                let scope = match args.get("scope").and_then(Value::as_str).map(str::trim) {
                    Some("global") => MEMORY_SCOPE_GLOBAL.to_string(),
                    Some("project") | None | Some("") => proj_scope,
                    Some(custom) => custom.to_string(),
                };
                let secrets = self.known_secrets();
                let uri = upsert_knowledge_concept(
                    &self.store,
                    &scope,
                    title,
                    concept_kind,
                    summary,
                    why_exists,
                    parent_uri,
                    &[],
                    Some(&ctx.session_id),
                    &secrets,
                )?;
                return Ok(ToolOutput {
                    content: format!(
                        "Upserted concept `{title}` [{concept_kind}] at `{uri}` (immediately visible in Knowledge Graph & `zenko://memories/`)."
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "uri": uri, "title": title, "concept_kind": concept_kind })),
                });
            }
            KnowledgeGraphAction::UpdateConcept => {
                let uri = args
                    .get("uri")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`update_concept` requires `uri`".into()))?;
                let title = args.get("title").and_then(Value::as_str);
                let concept_kind = args.get("concept_kind").and_then(Value::as_str);
                let summary = args.get("summary").and_then(Value::as_str);
                let why_exists = args.get("why_exists").map(Value::as_str);
                let parent_uri = args.get("parent_uri").map(Value::as_str);
                let secrets = self.known_secrets();
                let updated_uri = update_knowledge_concept(
                    &self.store,
                    uri,
                    title,
                    concept_kind,
                    summary,
                    why_exists,
                    parent_uri,
                    &secrets,
                )?;
                return Ok(ToolOutput {
                    content: format!("Updated concept `{updated_uri}` in place."),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "uri": updated_uri })),
                });
            }
            KnowledgeGraphAction::DeleteConcept => {
                let uri = args
                    .get("uri")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`delete_concept` requires `uri`".into()))?;
                let deleted = delete_knowledge_concept(&self.store, uri)?;
                return Ok(ToolOutput {
                    content: match deleted {
                        true => format!("Deleted concept `{uri}` and purged its graph edges/aliases."),
                        false => format!("Concept `{uri}` not found."),
                    },
                    is_error: !deleted,
                    diff: None,
                    metadata: Some(json!({ "uri": uri, "deleted": deleted })),
                });
            }
            KnowledgeGraphAction::MergeConcepts => {
                let source_uri = args
                    .get("source_uri")
                    .or_else(|| args.get("from_uri"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`merge_concepts` requires `source_uri` (or `from_uri`)".into())
                    })?;
                let target_uri = args
                    .get("target_uri")
                    .or_else(|| args.get("to_uri"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`merge_concepts` requires `target_uri` (or `to_uri`)".into())
                    })?;
                let secrets = self.known_secrets();
                let (merged_uri, moved_edges) =
                    merge_knowledge_concepts(&self.store, source_uri, target_uri, &secrets)?;
                return Ok(ToolOutput {
                    content: format!(
                        "Merged `{source_uri}` into `{merged_uri}` ({moved_edges} relation(s) repointed, rename alias registered)."
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "source_uri": source_uri,
                        "target_uri": merged_uri,
                        "moved_edges": moved_edges,
                    })),
                });
            }
            KnowledgeGraphAction::Link => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`link` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`link` requires `to_uri`".into()))?;
                let kind = match args.get("relation_kind").and_then(Value::as_str) {
                    Some(raw) => ContextRelationKind::parse_strict(raw).ok_or_else(|| {
                        ZenkoError::Tool(format!(
                            "Unknown `relation_kind` `{raw}`. Valid: {}.",
                            CONTEXT_RELATION_KINDS_ALL.join(", ")
                        ))
                    })?,
                    None => ContextRelationKind::RelatedTo,
                };
                let reason = args.get("reason").and_then(Value::as_str).unwrap_or("");
                let weight = args.get("weight").and_then(Value::as_f64);
                let rel = self
                    .store
                    .upsert_context_relation(from_uri, to_uri, kind, reason, weight)?;
                return Ok(ToolOutput {
                    content: format!(
                        "Linked `{}` --[{}|EXTRACTED]--> `{}`.",
                        rel.from_uri,
                        rel.kind.as_str(),
                        rel.to_uri
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&rel).ok(),
                });
            }
            KnowledgeGraphAction::UpdateLink => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`update_link` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`update_link` requires `to_uri`".into()))?;
                let raw_kind = args
                    .get("relation_kind")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ZenkoError::Tool("`update_link` requires `relation_kind`".into())
                    })?;
                let kind = ContextRelationKind::parse_strict(raw_kind).ok_or_else(|| {
                    ZenkoError::Tool(format!(
                        "Unknown `relation_kind` `{raw_kind}`. Valid: {}.",
                        CONTEXT_RELATION_KINDS_ALL.join(", ")
                    ))
                })?;
                let new_kind = match args.get("new_relation_kind").and_then(Value::as_str) {
                    Some(raw) => Some(ContextRelationKind::parse_strict(raw).ok_or_else(|| {
                        ZenkoError::Tool(format!(
                            "Unknown `new_relation_kind` `{raw}`. Valid: {}.",
                            CONTEXT_RELATION_KINDS_ALL.join(", ")
                        ))
                    })?),
                    None => None,
                };
                let reason = args.get("reason").and_then(Value::as_str);
                let weight = args.get("weight").and_then(Value::as_f64);
                let updated = self.store.update_context_relation(
                    from_uri, to_uri, kind, new_kind, reason, weight,
                )?;
                return Ok(match updated {
                    Some(rel) => ToolOutput {
                        content: format!(
                            "Updated relation `{}` --[{}|w={:.2}]--> `{}`.",
                            rel.from_uri,
                            rel.kind.as_str(),
                            rel.weight,
                            rel.to_uri
                        ),
                        is_error: false,
                        diff: None,
                        metadata: serde_json::to_value(&rel).ok(),
                    },
                    None => ToolOutput::err(format!(
                        "No persisted `{}` relation found for `{from_uri}` -> `{to_uri}`.",
                        kind.as_str()
                    )),
                });
            }
            KnowledgeGraphAction::Unlink => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`unlink` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`unlink` requires `to_uri`".into()))?;
                let removed = match args.get("relation_kind").and_then(Value::as_str).map(str::trim) {
                    Some(raw) if raw.eq_ignore_ascii_case(KG_EDGE_KIND_CO_ACCESSED) => {
                        self.store.delete_context_coaccess_pair(from_uri, to_uri)?
                    }
                    Some(raw) if !raw.is_empty() => {
                        let kind = ContextRelationKind::parse_strict(raw).ok_or_else(|| {
                            ZenkoError::Tool(format!(
                                "Unknown `relation_kind` `{raw}`. Valid: {}, {KG_EDGE_KIND_CO_ACCESSED}.",
                                CONTEXT_RELATION_KINDS_ALL.join(", ")
                            ))
                        })?;
                        self.store
                            .delete_context_relation(from_uri, to_uri, Some(kind))?
                    }
                    _ => self.store.delete_context_relation(from_uri, to_uri, None)?,
                };
                return Ok(ToolOutput::ok(match removed {
                    true => format!("Removed relation `{from_uri}` -> `{to_uri}`."),
                    false => format!("No persisted relation found for `{from_uri}` -> `{to_uri}`."),
                }));
            }
            _ => {}
        }

        let include_code = args
            .get("include_code")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let include_inferred = args
            .get("include_inferred")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES as u64) as usize;
        let domain_filter = args
            .get("domain")
            .and_then(Value::as_str)
            .and_then(KnowledgeNodeDomain::parse);

        let store = self.store.clone();
        let mgr = self.scoped_snapshots(ctx);
        let skills_cfg = self.skills_config_snapshot();
        let ws = ctx.workspace_dir.clone();

        let snap = tokio::task::spawn_blocking(move || {
            let (extra_nodes, extra_edges) = match include_code {
                true => extract_code_subsystem_graph_extras(&ws, 220),
                false => (Vec::new(), Vec::new()),
            };
            build_unified_knowledge_graph(
                &store,
                &mgr,
                &skills_cfg,
                KnowledgeGraphBuildOptions {
                    max_nodes: limit,
                    domains: None,
                    include_inferred,
                    include_orphans: true,
                    extra_nodes,
                    extra_edges,
                },
            )
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("knowledge_graph build failed: {e}")))??;

        match action {
            KnowledgeGraphAction::Overview | KnowledgeGraphAction::Report => {
                let md = render_graph_report_markdown(&snap);
                Ok(ToolOutput {
                    content: md,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&snap).ok(),
                })
            }
            KnowledgeGraphAction::Query => {
                let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                let res = query_knowledge_graph(&snap, q, domain_filter, limit.min(20));
                let mut out = format!(
                    "Knowledge Graph query `{}` — {} match(es), {} connected edge(s):\n",
                    res.query, res.total_matches, res.related_edges.len()
                );
                for n in &res.matches {
                    out.push_str(&format!(
                        "- `{}` [{}|C#{}|deg={}] **{}**: {}\n",
                        n.id,
                        n.domain.as_str(),
                        n.community_id,
                        n.degree,
                        n.label,
                        n.summary_l0
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&res).ok(),
                })
            }
            KnowledgeGraphAction::Explain | KnowledgeGraphAction::Neighbors => {
                let uri = args
                    .get("uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`explain`/`neighbors` requires `uri`".into()))?;
                let mgr2 = self.scoped_snapshots(ctx);
                let cfg2 = self.skills_config_snapshot();
                let ex = explain_knowledge_node(&self.store, &mgr2, &cfg2, &snap, uri)?;
                let comm_note = ex
                    .community
                    .as_ref()
                    .map(|c| format!("Community #{} ({})", c.id, c.label))
                    .unwrap_or_else(|| "Unclustered".into());
                let mut out = format!(
                    "# {} (`{}`)\nDomain: {} ({}) | {} | Degree: {} (in:{} out:{}) | Utility: {:.2}x{}\n",
                    ex.node.label,
                    ex.node.id,
                    ex.node.domain.as_str(),
                    ex.node.subtype,
                    comm_note,
                    ex.node.degree,
                    ex.node.in_degree,
                    ex.node.out_degree,
                    ex.node.utility_score,
                    if ex.node.is_god_node { " [GOD NODE]" } else { "" },
                );
                if let Some(ref why) = ex.node.why_exists {
                    out.push_str(&format!("Why it exists: {why}\n"));
                }
                if !ex.outbound.is_empty() {
                    out.push_str("\n## Outbound Edges\n");
                    for e in &ex.outbound {
                        out.push_str(&format!(
                            "- --[{}|{}]--> `{}` ({})\n",
                            e.kind,
                            e.confidence.as_str().to_ascii_uppercase(),
                            e.to,
                            e.reason
                        ));
                    }
                }
                if !ex.inbound.is_empty() {
                    out.push_str("\n## Inbound Edges\n");
                    for e in &ex.inbound {
                        out.push_str(&format!(
                            "- `{}` --[{}|{}]--> ({})\n",
                            e.from,
                            e.kind,
                            e.confidence.as_str().to_ascii_uppercase(),
                            e.reason
                        ));
                    }
                }
                if action == KnowledgeGraphAction::Explain {
                    out.push_str("\n## L1 Overview\n");
                    out.push_str(&ex.body_l1);
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&ex).ok(),
                })
            }
            KnowledgeGraphAction::ShortestPath => {
                let from_uri = args
                    .get("from_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`shortest_path` requires `from_uri`".into()))?;
                let to_uri = args
                    .get("to_uri")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`shortest_path` requires `to_uri`".into()))?;
                let path = shortest_knowledge_path(&snap, from_uri, to_uri);
                let out = match path.found {
                    true => format!(
                        "Shortest path ({} hop(s)): {}",
                        path.hops,
                        path.node_ids.join(" -> ")
                    ),
                    false => format!("No path found between `{from_uri}` and `{to_uri}`."),
                };
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&path).ok(),
                })
            }
            KnowledgeGraphAction::GodNodes => {
                let mut out = format!("God Nodes ({}):\n", snap.god_nodes.len());
                for uri in &snap.god_nodes {
                    if let Some(n) = snap.nodes.iter().find(|n| &n.id == uri) {
                        out.push_str(&format!(
                            "- `{}` [{}] **{}** — degree={} centrality={:.2} utility={:.2}x\n",
                            n.id,
                            n.domain.as_str(),
                            n.label,
                            n.degree,
                            n.centrality,
                            n.utility_score
                        ));
                    }
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "god_nodes": snap.god_nodes })),
                })
            }
            KnowledgeGraphAction::Communities => {
                let mut out = format!("Modularity Communities ({}):\n", snap.communities.len());
                for c in &snap.communities {
                    out.push_str(&format!(
                        "- #{} **{}**: {} nodes, {} internal edges, cohesion={:.2}\n",
                        c.id, c.label, c.node_count, c.internal_edges, c.cohesion
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&snap.communities).ok(),
                })
            }
            KnowledgeGraphAction::Surprising => {
                let mut out = format!(
                    "Surprising Cross-Domain / Cross-Community Bridges ({}):\n",
                    snap.surprising_bridges.len()
                );
                for br in &snap.surprising_bridges {
                    out.push_str(&format!(
                        "- **{}** [{}] --[{}|{}]--> **{}** [{}] (C#{} ↔ C#{}): {}\n",
                        br.from_label,
                        br.from_domain,
                        br.kind,
                        br.confidence.as_str().to_ascii_uppercase(),
                        br.to_label,
                        br.to_domain,
                        br.from_community,
                        br.to_community,
                        br.reason
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&snap.surprising_bridges).ok(),
                })
            }
            KnowledgeGraphAction::Datalog => {
                let rules_src = args
                    .get("rules")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`knowledge_graph(action=\"datalog\")` requires `rules`".into())
                    })?;
                let query_pred = args
                    .get("query_predicate")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let explain_limit = args
                    .get("explain_limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(5)
                    .clamp(0, 25) as usize;
                let parsed = parse_datalog_rules(rules_src)?;
                let edb = project_knowledge_graph_to_edb(&snap);
                let report = evaluate_datalog(edb, &parsed, DATALOG_MAX_DERIVED_FACTS)?;

                let selected = match query_pred {
                    Some(pred) => report.query_predicate(pred),
                    None => report.derived_facts.clone(),
                };
                let mut out = format!(
                    "# Datalog Evaluation (EDB={} | derived={} | strata={} | iterations={}{})\n",
                    report.edb_fact_count,
                    report.derived_facts.len(),
                    report.strata_count,
                    report.iterations,
                    match report.truncated {
                        true => " | truncated",
                        false => "",
                    }
                );
                if selected.is_empty() {
                    out.push_str("Matched 0 facts.\n");
                } else {
                    for f in selected.iter().take(40) {
                        out.push_str(&format!("- {}\n", f.display()));
                    }
                    if explain_limit > 0 {
                        out.push_str("\n## Derivation Proofs\n");
                        for f in selected.iter().take(explain_limit) {
                            out.push_str(&report.explain_fact(f, 5));
                        }
                    }
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            KnowledgeGraphAction::Motif => {
                let dsl = args
                    .get("pattern")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`knowledge_graph(action=\"motif\")` requires `pattern`".into())
                    })?;
                let max_matches = args
                    .get("max_matches")
                    .and_then(Value::as_u64)
                    .unwrap_or(20)
                    .clamp(1, MOTIF_MAX_MATCHES as u64) as usize;
                let pat = MotifPattern::parse_dsl(dsl)?;
                let report = find_motif_matches(&snap, &pat, max_matches);
                Ok(ToolOutput {
                    content: report.rendered.clone(),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&report).ok(),
                })
            }
            KnowledgeGraphAction::UpsertConcept
            | KnowledgeGraphAction::UpdateConcept
            | KnowledgeGraphAction::DeleteConcept
            | KnowledgeGraphAction::MergeConcepts
            | KnowledgeGraphAction::Link
            | KnowledgeGraphAction::UpdateLink
            | KnowledgeGraphAction::Unlink => Ok(ToolOutput::err(
                "Mutating knowledge_graph action already dispatched",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tokio::sync::Notify;

    struct TempDirGuard(PathBuf);
    impl TempDirGuard {
        fn new() -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let p = std::env::temp_dir().join(format!(
                "zenko-kg-tool-test-{}-{nanos}",
                std::process::id()
            ));
            let _ = std::fs::create_dir_all(&p);
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_ctx(root: &Path) -> ToolContext {
        ToolContext {
            session_id: "kg-test-session".into(),
            workspace_dir: root.to_path_buf(),
            data_dir: root.join("data"),
            hub_dir: root.join("hub"),
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        }
    }

    #[tokio::test]
    async fn knowledge_graph_tool_end_to_end_and_plan_mode_guard() {
        let dir = TempDirGuard::new();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).expect("mkdir data");
        let db_path = data_dir.join("zenko.db");
        let store = SqliteStore::open(&db_path).expect("open sqlite");
        let snaps = Arc::new(SnapshotManager::new(&data_dir, dir.path()));
        let tool = KnowledgeGraphTool::new(store, snaps);
        let ctx = test_ctx(dir.path());
        let cancel = CancellationToken::new();

        // Read-only actions are non-mutating and Shared; write actions are Global + mutating.
        assert!(!is_knowledge_graph_args_mutating(&json!({ "action": "overview" })));
        assert!(!is_knowledge_graph_args_mutating(&json!({ "action": "query", "query": "auth" })));
        assert!(is_knowledge_graph_args_mutating(&json!({ "action": "upsert_concept" })));
        assert!(is_knowledge_graph_args_mutating(&json!({ "action": "link" })));
        assert!(is_knowledge_graph_args_mutating(&json!({ "action": "unlink" })));
        assert_eq!(
            tool.concurrency_for_args(&json!({ "action": "overview" })),
            ToolConcurrency::Shared
        );
        assert_eq!(
            tool.concurrency_for_args(&json!({ "action": "upsert_concept" })),
            ToolConcurrency::Global
        );

        // 1. Upsert two MegaMemory concepts with why_exists & hierarchy.
        let c1 = tool
            .execute(
                &ctx,
                json!({
                    "action": "upsert_concept",
                    "title": "Token Bucket Limiter",
                    "concept_kind": "pattern",
                    "summary": "Per-tenant rate limiting in Rust gateway.",
                    "why_exists": "Prevents noisy-neighbor bursts from starving interactive chat."
                }),
                cancel.clone(),
            )
            .await
            .expect("upsert c1");
        assert!(!c1.is_error);
        let uri1 = c1
            .metadata
            .as_ref()
            .and_then(|m| m.get("uri"))
            .and_then(Value::as_str)
            .expect("uri1")
            .to_string();

        let c2 = tool
            .execute(
                &ctx,
                json!({
                    "action": "upsert_concept",
                    "title": "Gateway Backpressure Policy",
                    "concept_kind": "decision",
                    "summary": "Sheds webhook traffic before WebUI SSE.",
                    "why_exists": "Keeps local WebUI responsive under heavy webhook load.",
                    "parent_uri": uri1
                }),
                cancel.clone(),
            )
            .await
            .expect("upsert c2");
        assert!(!c2.is_error);
        let uri2 = c2
            .metadata
            .as_ref()
            .and_then(|m| m.get("uri"))
            .and_then(Value::as_str)
            .expect("uri2")
            .to_string();

        // 2. Link explicitly and verify shortest_path & explain.
        let linked = tool
            .execute(
                &ctx,
                json!({
                    "action": "link",
                    "from_uri": uri2,
                    "to_uri": uri1,
                    "relation_kind": "implements",
                    "reason": "Backpressure relies on token bucket limits"
                }),
                cancel.clone(),
            )
            .await
            .expect("link");
        assert!(!linked.is_error);
        assert!(linked.content.contains("EXTRACTED"));

        let path = tool
            .execute(
                &ctx,
                json!({
                    "action": "shortest_path",
                    "from_uri": uri2,
                    "to_uri": uri1,
                    "include_code": false
                }),
                cancel.clone(),
            )
            .await
            .expect("shortest_path");
        assert!(!path.is_error);
        assert!(path.content.contains("1 hop(s)"));

        let explained = tool
            .execute(
                &ctx,
                json!({
                    "action": "explain",
                    "uri": uri1,
                    "include_code": false
                }),
                cancel.clone(),
            )
            .await
            .expect("explain");
        assert!(!explained.is_error);
        assert!(explained.content.contains("Why it exists:"));

        let queried = tool
            .execute(
                &ctx,
                json!({
                    "action": "query",
                    "query": "backpressure webhook",
                    "include_code": false
                }),
                cancel.clone(),
            )
            .await
            .expect("query");
        assert!(!queried.is_error);
        assert!(queried.content.contains("Gateway Backpressure Policy"));

        let report = tool
            .execute(
                &ctx,
                json!({ "action": "report", "include_code": false }),
                cancel.clone(),
            )
            .await
            .expect("report");
        assert!(!report.is_error);
        assert!(report.content.contains("# Zenko Unified Knowledge Graph Report"));

        // Wave 6: Datalog recursive reasoning + proof tree & VF2 Motif matcher (both read-only)
        assert!(!is_knowledge_graph_args_mutating(&json!({ "action": "datalog", "rules": "r(X,Y) :- implements(X,Y)." })));
        assert!(!is_knowledge_graph_args_mutating(&json!({ "action": "motif", "pattern": "(?a) -[implements]-> (?b)" })));

        let dl = tool
            .execute(
                &ctx,
                json!({
                    "action": "datalog",
                    "rules": "impl_chain(X, Y) :- implements(X, Y). impl_chain(X, Z) :- impl_chain(X, Y), implements(Y, Z).",
                    "query_predicate": "impl_chain",
                    "include_code": false
                }),
                cancel.clone(),
            )
            .await
            .expect("datalog");
        assert!(!dl.is_error, "{}", dl.content);
        assert!(dl.content.contains("impl_chain("));
        assert!(dl.content.contains("## Derivation Proofs"));

        let mf = tool
            .execute(
                &ctx,
                json!({
                    "action": "motif",
                    "pattern": "(?impl:concept) -[implements]-> (?policy:concept)",
                    "include_code": false
                }),
                cancel.clone(),
            )
            .await
            .expect("motif");
        assert!(!mf.is_error, "{}", mf.content);
        assert!(mf.content.contains("VF2 Motif Matches (1 match(es)"));

        // 3. Unlink cleanly.
        let unlinked = tool
            .execute(
                &ctx,
                json!({
                    "action": "unlink",
                    "from_uri": uri2,
                    "to_uri": uri1,
                    "relation_kind": "implements"
                }),
                cancel,
            )
            .await
            .expect("unlink");
        assert!(!unlinked.is_error);
        assert!(unlinked.content.contains("Removed relation"));
    }
}
