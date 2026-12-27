//! Zenko Unified Knowledge Graph Engine (MegaMemory + Graphify + Obsidian Synthesis).
//!
//! Pure Rust, zero regex, zero external graph libraries, zero duplicated databases:
//! - Harvests every live entity across all 10 `zenko://` context roots (skills, memories,
//!   MegaMemory-style concepts, Project Brain ADRs, Hub Wiki, workflows, research dossiers,
//!   OKF concepts, mounted resources, chats, host patterns) + optional live code subsystems.
//! - Tags every edge with Graphify epistemic provenance (`EXTRACTED`, `INFERRED`, `AMBIGUOUS`).
//! - Runs deterministic Newman-Girvan modularity community detection (Louvain/Leiden local-move),
//!   God-Node centrality ranking, Surprising Cross-Community Bridge detection, BFS shortest path,
//!   TurboQuant hybrid semantic querying (`understand`), and `GRAPH_REPORT.md` synthesis.

use crate::algorithms::{is_stopword, project_scope_for_workspace, tokenize_terms};
use crate::brain::{
    has_hub_wiki, has_project_brain, list_brain_pages_scoped, read_brain_page_scoped,
};
use crate::context_fs::resolve_context_uri;
use crate::context_tiers::{extract_context_links, synthesize_l0_abstract};
use crate::okf::scan_okf_catalog;
use crate::snapshot::SnapshotManager;
use crate::sqlite::SqliteStore;
use crate::turboquant::{TurboQuantCodec, TurboQuantVector};
use crate::workflows::list_workflows;
use chrono::Utc;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use zenko_core::{
    BrainScope, CONTEXT_URI_SCHEME, ContextRelationKind, ContextTier, GraphEdgeConfidence,
    KG_COACCESS_MAX_EDGES, KG_COACCESS_MIN_COUNT, KG_COACCESS_MIN_PMI, KG_PPR_ALPHA,
    KG_PPR_BOOST_WEIGHT, KG_PPR_EPSILON, KG_PPR_LAZY_RETAIN, KG_PPR_MAX_ITERS,
    KNOWLEDGE_GRAPH_AMBIGUOUS_MIN_COSINE, KNOWLEDGE_GRAPH_COMMUNITY_MAX_ITERS,
    KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES, KNOWLEDGE_GRAPH_GOD_NODES_LIMIT,
    KNOWLEDGE_GRAPH_INFERRED_MIN_COSINE, KNOWLEDGE_GRAPH_MAX_INFERRED_PER_NODE,
    KNOWLEDGE_GRAPH_MAX_NODES, KNOWLEDGE_GRAPH_SURPRISING_LIMIT, KNOWLEDGE_GRAPH_DOMAIN_TABLE,
    KnowledgeGraphCommunity, KnowledgeGraphDomainCount, KnowledgeGraphEdge,
    KnowledgeGraphExplainResult, KnowledgeGraphNode, KnowledgeGraphPathResult,
    KnowledgeGraphQueryResult, KnowledgeGraphSnapshot, KnowledgeGraphSurprisingBridge,
    KnowledgeNodeDomain, Result, SkillStatus, SkillsConfig, TURBOQUANT_MIN_COSINE, ZenkoError,
    compact_preview, find_knowledge_domain_descriptor,
};

const CSR_MAGIC: &[u8; 4] = b"ZCSR";

/// Compact Compressed Sparse Row (CSR) adjacency graph enabling zero-allocation Lazy-Retention
/// Personalized PageRank (`PPR`) and deterministic binary snapshot caching.
#[derive(Debug, Clone)]
pub struct CsrKnowledgeGraph {
    pub node_ids: Vec<String>,
    pub row_ptr: Vec<usize>,
    pub col_idx: Vec<usize>,
    pub edge_weights: Vec<f64>,
    pub out_weight_sum: Vec<f64>,
}

impl CsrKnowledgeGraph {
    /// Compiles an undirected weighted CSR graph directly from a `KnowledgeGraphSnapshot`.
    pub fn from_snapshot(snapshot: &KnowledgeGraphSnapshot) -> Self {
        let n = snapshot.nodes.len();
        let node_ids: Vec<String> = snapshot.nodes.iter().map(|node| node.id.clone()).collect();
        let idx_by_id: HashMap<&str, usize> = node_ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();

        let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for e in &snapshot.edges {
            if let (Some(&u), Some(&v)) = (idx_by_id.get(e.from.as_str()), idx_by_id.get(e.to.as_str()))
                && u != v
            {
                let w = e.weight.max(0.05);
                adj[u].push((v, w));
                adj[v].push((u, w));
            }
        }

        let mut row_ptr = Vec::with_capacity(n + 1);
        let mut col_idx = Vec::new();
        let mut edge_weights = Vec::new();
        let mut out_weight_sum = Vec::with_capacity(n);
        row_ptr.push(0);

        for neighbors in adj.iter_mut() {
            neighbors.sort_by_key(|(dst, _)| *dst);
            let mut sum = 0.0f64;
            for &(dst, w) in neighbors.iter() {
                col_idx.push(dst);
                edge_weights.push(w);
                sum += w;
            }
            out_weight_sum.push(sum);
            row_ptr.push(col_idx.len());
        }

        Self {
            node_ids,
            row_ptr,
            col_idx,
            edge_weights,
            out_weight_sum,
        }
    }

    pub fn node_count(&self) -> usize {
        self.node_ids.len()
    }

    /// Runs Lazy-Retention Personalized PageRank (`PPR`) from weighted seed nodes:
    /// `next[u] = alpha * seed[u] + (1 - alpha) * (lazy * cur[u] + (1 - lazy) * sum_{v->u} cur[v] * w(v,u) / deg(v))`.
    /// Prevents hub washout while surfacing strongly connected 2–3 hop neighbors.
    pub fn personalized_pagerank(&self, seeds: &[(usize, f64)]) -> Vec<f64> {
        let n = self.node_ids.len();
        if n == 0 || seeds.is_empty() {
            return vec![0.0; n];
        }
        let mut restart = vec![0.0f64; n];
        let mut seed_sum = 0.0f64;
        for &(idx, w) in seeds {
            if idx < n && w.is_finite() && w > 0.0 {
                restart[idx] += w;
                seed_sum += w;
            }
        }
        if seed_sum <= f64::EPSILON {
            return vec![0.0; n];
        }
        for v in &mut restart {
            *v /= seed_sum;
        }

        let alpha = KG_PPR_ALPHA;
        let lazy = KG_PPR_LAZY_RETAIN;
        let mut cur = restart.clone();
        let mut next = vec![0.0f64; n];

        for _ in 0..KG_PPR_MAX_ITERS {
            for (slot, &r) in next.iter_mut().zip(restart.iter()) {
                *slot = alpha * r;
            }
            for u in 0..n {
                let mass = cur[u];
                if mass <= 1e-12 {
                    continue;
                }
                let row_start = self.row_ptr[u];
                let row_end = self.row_ptr[u + 1];
                let deg = self.out_weight_sum[u];
                if deg <= f64::EPSILON || row_start == row_end {
                    next[u] += (1.0 - alpha) * mass;
                    continue;
                }
                next[u] += (1.0 - alpha) * lazy * mass;
                let spread = (1.0 - alpha) * (1.0 - lazy) * mass / deg;
                for edge_i in row_start..row_end {
                    let v = self.col_idx[edge_i];
                    next[v] += spread * self.edge_weights[edge_i];
                }
            }
            let diff: f64 = cur
                .iter()
                .zip(next.iter())
                .map(|(a, b)| (a - b).abs())
                .sum();
            std::mem::swap(&mut cur, &mut next);
            if diff < KG_PPR_EPSILON {
                break;
            }
        }
        cur
    }

    /// Deterministic compact binary encoding (`ZCSR`) for SQLite `kv_state` persistence.
    pub fn to_compact_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(CSR_MAGIC);
        out.extend_from_slice(&(self.node_ids.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.col_idx.len() as u32).to_le_bytes());
        for id in &self.node_ids {
            let b = id.as_bytes();
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
        for &rp in &self.row_ptr {
            out.extend_from_slice(&(rp as u32).to_le_bytes());
        }
        for &ci in &self.col_idx {
            out.extend_from_slice(&(ci as u32).to_le_bytes());
        }
        for &w in &self.edge_weights {
            out.extend_from_slice(&(w as f32).to_le_bytes());
        }
        out
    }

    /// Zero-panic decoder for `ZCSR` compact binary CSR graphs.
    pub fn from_compact_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 12 || &bytes[..4] != CSR_MAGIC {
            return None;
        }
        let mut pos = 4usize;
        let read_u32 = |buf: &[u8], p: &mut usize| -> Option<u32> {
            let slice = buf.get(*p..*p + 4)?;
            *p += 4;
            Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        };
        let n = read_u32(bytes, &mut pos)? as usize;
        let m = read_u32(bytes, &mut pos)? as usize;
        if n > KNOWLEDGE_GRAPH_MAX_NODES * 2 || m > 500_000 {
            return None;
        }
        let mut node_ids = Vec::with_capacity(n);
        for _ in 0..n {
            let len = read_u32(bytes, &mut pos)? as usize;
            let raw = bytes.get(pos..pos + len)?;
            pos += len;
            node_ids.push(std::str::from_utf8(raw).ok()?.to_string());
        }
        let mut row_ptr = Vec::with_capacity(n + 1);
        for _ in 0..=n {
            row_ptr.push(read_u32(bytes, &mut pos)? as usize);
        }
        if *row_ptr.last()? != m {
            return None;
        }
        let mut col_idx = Vec::with_capacity(m);
        for _ in 0..m {
            let ci = read_u32(bytes, &mut pos)? as usize;
            if ci >= n {
                return None;
            }
            col_idx.push(ci);
        }
        let mut edge_weights = Vec::with_capacity(m);
        for _ in 0..m {
            let raw = bytes.get(pos..pos + 4)?;
            pos += 4;
            let w = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as f64;
            if !w.is_finite() {
                return None;
            }
            edge_weights.push(w);
        }
        let mut out_weight_sum = Vec::with_capacity(n);
        for u in 0..n {
            let start = row_ptr[u];
            let end = row_ptr[u + 1];
            if start > end || end > m {
                return None;
            }
            let sum: f64 = edge_weights[start..end].iter().sum();
            out_weight_sum.push(sum);
        }
        Some(Self {
            node_ids,
            row_ptr,
            col_idx,
            edge_weights,
            out_weight_sum,
        })
    }
}

#[derive(Debug, Clone)]
pub struct KnowledgeGraphBuildOptions {
    pub max_nodes: usize,
    pub domains: Option<BTreeSet<KnowledgeNodeDomain>>,
    pub include_inferred: bool,
    pub include_orphans: bool,
    pub extra_nodes: Vec<KnowledgeGraphNode>,
    pub extra_edges: Vec<KnowledgeGraphEdge>,
}

impl Default for KnowledgeGraphBuildOptions {
    fn default() -> Self {
        Self {
            max_nodes: KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES,
            domains: None,
            include_inferred: true,
            include_orphans: true,
            extra_nodes: Vec::new(),
            extra_edges: Vec::new(),
        }
    }
}

fn domain_allowed(domains: &Option<BTreeSet<KnowledgeNodeDomain>>, d: KnowledgeNodeDomain) -> bool {
    match domains {
        Some(set) => set.contains(&d),
        None => true,
    }
}

fn uri_domain(uri: &str) -> KnowledgeNodeDomain {
    if uri.starts_with("code://") {
        return KnowledgeNodeDomain::CodeSubsystem;
    }
    let rest = uri
        .strip_prefix(CONTEXT_URI_SCHEME)
        .unwrap_or(uri);
    let head = rest.split('/').next().unwrap_or("");
    match head.to_ascii_lowercase().as_str() {
        "skills" => KnowledgeNodeDomain::Skill,
        "memories" => KnowledgeNodeDomain::Memory,
        "brain" => KnowledgeNodeDomain::Brain,
        "wiki" => KnowledgeNodeDomain::Wiki,
        "workflows" => KnowledgeNodeDomain::Workflow,
        "research" => KnowledgeNodeDomain::Research,
        "knowledge" => KnowledgeNodeDomain::Knowledge,
        "resources" => KnowledgeNodeDomain::Resource,
        "sessions" => KnowledgeNodeDomain::Session,
        "host" => KnowledgeNodeDomain::Host,
        _ => KnowledgeNodeDomain::Concept,
    }
}

/// Parses optional MegaMemory concept fields stored in structured memory lines (`concept_kind:`, `why_exists:`).
fn parse_concept_metadata(content: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut concept_kind = None;
    let mut why_exists = None;
    let mut parent_id = None;
    for line in content.lines().take(8) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("concept_kind:") {
            let v = rest.trim();
            if !v.is_empty() {
                concept_kind = Some(v.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("why_exists:") {
            let v = rest.trim();
            if !v.is_empty() {
                why_exists = Some(v.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("parent_uri:") {
            let v = rest.trim();
            if !v.is_empty() {
                parent_id = Some(v.to_string());
            }
        }
    }
    (concept_kind, why_exists, parent_id)
}

fn make_node(
    id: String,
    label: String,
    domain: KnowledgeNodeDomain,
    subtype: String,
    summary_l0: String,
    tags: Vec<String>,
    utility_score: f64,
    updated_at: Option<chrono::DateTime<Utc>>,
) -> KnowledgeGraphNode {
    let desc = find_knowledge_domain_descriptor(domain);
    KnowledgeGraphNode {
        id,
        label,
        domain,
        subtype,
        shape: desc.shape.to_string(),
        summary_l0,
        why_exists: None,
        parent_id: None,
        community_id: 0,
        degree: 0,
        in_degree: 0,
        out_degree: 0,
        centrality: 0.0,
        utility_score,
        is_god_node: false,
        is_orphan: true,
        tags,
        updated_at,
    }
}

/// Builds the complete unified Zenko Knowledge Graph across all stores, runs modularity
/// community detection, God-Node centrality, and Surprising Cross-Community Bridge discovery.
pub fn build_unified_knowledge_graph(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    opts: KnowledgeGraphBuildOptions,
) -> Result<KnowledgeGraphSnapshot> {
    let max_nodes = opts.max_nodes.clamp(16, KNOWLEDGE_GRAPH_MAX_NODES);
    let ws = snapshots.workspace_dir();
    let hub = snapshots.hub_dir();
    let data_dir = snapshots.data_dir();
    let proj_scope = project_scope_for_workspace(&ws);

    let outcome_map: HashMap<String, f64> = store
        .list_context_outcomes(256)
        .unwrap_or_default()
        .into_iter()
        .map(|o| (o.uri.to_ascii_lowercase(), o.utility_score))
        .collect();
    let util_for = |uri: &str| -> f64 {
        outcome_map
            .get(&uri.to_ascii_lowercase())
            .copied()
            .unwrap_or(1.0)
    };

    let mut nodes_map: BTreeMap<String, KnowledgeGraphNode> = BTreeMap::new();
    let mut raw_edges: Vec<KnowledgeGraphEdge> = Vec::new();
    let mut skill_slugs: Vec<String> = Vec::new();

    // 1. Skills (`zenko://skills/<slug>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Skill)
        && let Ok(skills) = snapshots.list_skills_with_config(skills_cfg)
    {
        for sk in skills
            .into_iter()
            .filter(|s| s.enabled && s.status == SkillStatus::Active)
            .take(64)
        {
            let uri = format!("{CONTEXT_URI_SCHEME}skills/{}", sk.slug);
            skill_slugs.push(sk.slug.clone());
            let mut tags = sk.triggers.clone();
            for tool in sk.allowed_tools.iter().take(6) {
                tags.push(format!("tool:{tool}"));
            }
            let summary = match sk.description.trim().is_empty() {
                true => synthesize_l0_abstract(&sk.name, &sk.content, sk.subfiles.len()),
                false => compact_preview(&sk.description, 220),
            };
            let subtype = format!("{:?}", sk.source).to_ascii_lowercase();
            let node = make_node(
                uri.clone(),
                sk.name.clone(),
                KnowledgeNodeDomain::Skill,
                subtype,
                summary,
                tags,
                util_for(&uri),
                None,
            );
            nodes_map.insert(uri.clone(), node);

            for link in extract_context_links(&sk.content, 12) {
                if link.starts_with(CONTEXT_URI_SCHEME) && link != uri {
                    raw_edges.push(KnowledgeGraphEdge {
                        id: format!("ext:{uri}->{link}"),
                        from: uri.clone(),
                        to: link,
                        kind: "cites".into(),
                        confidence: GraphEdgeConfidence::Extracted,
                        weight: 0.95,
                        reason: "Explicit reference inside SKILL.md".into(),
                        is_surprising: false,
                        persisted: false,
                    });
                }
            }
        }
    }

    // 2. Memories & MegaMemory Typed Concepts (`zenko://memories/<id>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Memory)
        || domain_allowed(&opts.domains, KnowledgeNodeDomain::Concept)
    {
        for m in store
            .list_memories_scoped(Some(&proj_scope), true, false, 96)
            .unwrap_or_default()
        {
            let uri = format!("{CONTEXT_URI_SCHEME}memories/{}", m.id);
            let (concept_kind, why_exists, parent_uri) = parse_concept_metadata(&m.content);
            let is_concept = concept_kind.is_some();
            let domain = match is_concept {
                true => KnowledgeNodeDomain::Concept,
                false => KnowledgeNodeDomain::Memory,
            };
            if !domain_allowed(&opts.domains, domain) {
                continue;
            }
            let subtype = concept_kind
                .or(m.category.clone())
                .unwrap_or_else(|| m.kind.clone());
            let mut node = make_node(
                uri.clone(),
                compact_preview(&m.title, 64),
                domain,
                subtype.clone(),
                synthesize_l0_abstract(&m.title, &m.content, 0),
                vec![m.scope.clone(), subtype],
                util_for(&uri),
                m.updated_at.or(Some(m.created_at)),
            );
            node.why_exists = why_exists;
            node.parent_id = parent_uri.clone();
            nodes_map.insert(uri.clone(), node);

            if let Some(p_uri) = parent_uri {
                raw_edges.push(KnowledgeGraphEdge {
                    id: format!("parent:{uri}->{p_uri}"),
                    from: uri.clone(),
                    to: p_uri,
                    kind: "belongs_to".into(),
                    confidence: GraphEdgeConfidence::Extracted,
                    weight: 1.0,
                    reason: "Hierarchical parent concept link".into(),
                    is_surprising: false,
                    persisted: false,
                });
            }
            if let Some(sid) = m.source_session_id
                && domain_allowed(&opts.domains, KnowledgeNodeDomain::Session)
            {
                let sess_uri = format!("{CONTEXT_URI_SCHEME}sessions/{sid}");
                raw_edges.push(KnowledgeGraphEdge {
                    id: format!("src:{uri}->{sess_uri}"),
                    from: uri.clone(),
                    to: sess_uri,
                    kind: "derived_from".into(),
                    confidence: GraphEdgeConfidence::Extracted,
                    weight: 0.85,
                    reason: "Extracted from session".into(),
                    is_surprising: false,
                    persisted: false,
                });
            }
            for link in extract_context_links(&m.content, 8) {
                if link.starts_with(CONTEXT_URI_SCHEME) && link != uri {
                    raw_edges.push(KnowledgeGraphEdge {
                        id: format!("memlink:{uri}->{link}"),
                        from: uri.clone(),
                        to: link,
                        kind: "cites".into(),
                        confidence: GraphEdgeConfidence::Extracted,
                        weight: 0.9,
                        reason: "Explicit zenko:// citation in memory".into(),
                        is_surprising: false,
                        persisted: false,
                    });
                }
            }
        }
    }

    // 3. Declarative Workflows (`zenko://workflows/<slug>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Workflow) {
        for wf in list_workflows(&data_dir, &ws).into_iter().take(40) {
            let uri = format!("{CONTEXT_URI_SCHEME}workflows/{}", wf.slug);
            let wf_text = format!("{} {} {}", wf.name, wf.description, wf.triggers.join(" "));
            let node = make_node(
                uri.clone(),
                wf.name.clone(),
                KnowledgeNodeDomain::Workflow,
                format!("{} stages", wf.stages.len()),
                compact_preview(&wf.description, 220),
                wf.triggers.clone(),
                util_for(&uri),
                None,
            );
            nodes_map.insert(uri.clone(), node);

            // Connect workflow -> explicitly attached stage `skill_slug`s (structural `depends_on`)
            let mut stage_linked: BTreeSet<String> = BTreeSet::new();
            for st in &wf.stages {
                if let Some(sk_slug) = st
                    .skill_slug
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let sk_low = sk_slug.to_ascii_lowercase();
                    if stage_linked.insert(sk_low.clone()) {
                        let sk_uri = format!("{CONTEXT_URI_SCHEME}skills/{sk_low}");
                        raw_edges.push(KnowledgeGraphEdge {
                            id: format!("wf_stage_sk:{uri}->{sk_uri}"),
                            from: uri.clone(),
                            to: sk_uri,
                            kind: ContextRelationKind::Implements.as_str().into(),
                            confidence: GraphEdgeConfidence::Extracted,
                            weight: 1.0,
                            reason: format!(
                                "Workflow stage `{}` executes skill `{sk_low}`",
                                st.id
                            ),
                            is_surprising: false,
                            persisted: false,
                        });
                    }
                }
            }

            // Connect workflow -> any skill slug explicitly mentioned in description/triggers
            let wf_low = wf_text.to_ascii_lowercase();
            for sk_slug in &skill_slugs {
                let sk_low = sk_slug.to_ascii_lowercase();
                if !stage_linked.contains(&sk_low) && wf_low.contains(&sk_low) {
                    let sk_uri = format!("{CONTEXT_URI_SCHEME}skills/{sk_slug}");
                    raw_edges.push(KnowledgeGraphEdge {
                        id: format!("wf_sk:{uri}->{sk_uri}"),
                        from: uri.clone(),
                        to: sk_uri,
                        kind: "implements".into(),
                        confidence: GraphEdgeConfidence::Extracted,
                        weight: 0.95,
                        reason: "Workflow references skill playbook".into(),
                        is_surprising: false,
                        persisted: false,
                    });
                }
            }
        }
    }

    // 4. Project Brain & Hub Wiki (`zenko://brain/<id>`, `zenko://wiki/<id>`)
    for (scope, domain, present) in [
        (
            BrainScope::Workspace,
            KnowledgeNodeDomain::Brain,
            has_project_brain(&ws),
        ),
        (BrainScope::Hub, KnowledgeNodeDomain::Wiki, has_hub_wiki(&hub)),
    ] {
        if !present || !domain_allowed(&opts.domains, domain) {
            continue;
        }
        let root_seg = match scope {
            BrainScope::Workspace => "brain",
            BrainScope::Hub => "wiki",
        };
        for p in list_brain_pages_scoped(&ws, &hub, scope, None, None)
            .into_iter()
            .take(48)
        {
            let uri = format!("{CONTEXT_URI_SCHEME}{root_seg}/{}", p.id);
            let node = make_node(
                uri.clone(),
                p.title.clone(),
                domain,
                p.category.as_str().to_string(),
                compact_preview(&p.truth_preview, 220),
                p.tags.clone(),
                util_for(&uri),
                None,
            );
            nodes_map.insert(uri.clone(), node);

            if let Ok(full) = read_brain_page_scoped(&ws, &hub, scope, &p.id) {
                for raw_link in extract_context_links(&full.compiled_truth, 14) {
                    let trimmed_link = raw_link.trim();
                    let unwrapped = trimmed_link
                        .strip_prefix("[[")
                        .and_then(|s| s.strip_suffix("]]"))
                        .unwrap_or(trimmed_link)
                        .split('|')
                        .next()
                        .unwrap_or("")
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if unwrapped.is_empty() {
                        continue;
                    }
                    let target = match unwrapped.starts_with(CONTEXT_URI_SCHEME) {
                        true => unwrapped.to_string(),
                        false => format!("{CONTEXT_URI_SCHEME}{root_seg}/{unwrapped}"),
                    };
                    if target != uri {
                        raw_edges.push(KnowledgeGraphEdge {
                            id: format!("brainlink:{uri}->{target}"),
                            from: uri.clone(),
                            to: target,
                            kind: "cites".into(),
                            confidence: GraphEdgeConfidence::Extracted,
                            weight: 0.95,
                            reason: "Explicit [[wikilink]] / URI in Brain truth".into(),
                            is_surprising: false,
                            persisted: false,
                        });
                    }
                }
                // Structural Brain `timeline.affects` impact edges
                let mut seen_affects: BTreeSet<String> = BTreeSet::new();
                for ev in &full.timeline {
                    for aff in &ev.affects {
                        let clean = aff.trim();
                        if clean.is_empty() {
                            continue;
                        }
                        let target = match clean.starts_with(CONTEXT_URI_SCHEME) {
                            true => clean.to_string(),
                            false => format!("{CONTEXT_URI_SCHEME}{root_seg}/{clean}"),
                        };
                        if target != uri && seen_affects.insert(target.clone()) {
                            raw_edges.push(KnowledgeGraphEdge {
                                id: format!("brain_aff:{uri}->{target}"),
                                from: uri.clone(),
                                to: target,
                                kind: ContextRelationKind::AppliesTo.as_str().into(),
                                confidence: GraphEdgeConfidence::Extracted,
                                weight: 0.92,
                                reason: format!("Brain timeline ({}) affects target", ev.kind.as_str()),
                                is_surprising: false,
                                persisted: false,
                            });
                        }
                    }
                }
            }
        }
    }

    // 5. Research Vault Dossiers (`zenko://research/<slug>`) + shared-source / shared-domain edges
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Research) {
        let mut topic_uris: BTreeSet<String> = BTreeSet::new();
        for t in store
            .list_research_topics(false, false, None, None, 40)
            .unwrap_or_default()
        {
            let uri = format!("{CONTEXT_URI_SCHEME}research/{}", t.slug);
            let node = make_node(
                uri.clone(),
                t.title.clone(),
                KnowledgeNodeDomain::Research,
                t.category.clone(),
                compact_preview(&t.summary, 220),
                t.tags.clone(),
                util_for(&uri),
                Some(t.updated_at),
            );
            topic_uris.insert(uri.clone());
            nodes_map.insert(uri, node);
        }
        if topic_uris.len() >= 2
            && let Ok(links) = store.list_research_topic_source_links(400)
        {
            let mut by_url: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let mut by_domain: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for (slug, url, dom) in links {
                let u = format!("{CONTEXT_URI_SCHEME}research/{slug}");
                if !topic_uris.contains(&u) {
                    continue;
                }
                by_url.entry(url).or_default().insert(u.clone());
                let dom_clean = dom.trim().to_ascii_lowercase();
                if !dom_clean.is_empty() {
                    by_domain.entry(dom_clean).or_default().insert(u);
                }
            }
            for (url, topics) in by_url {
                if topics.len() < 2 {
                    continue;
                }
                let list: Vec<&String> = topics.iter().take(6).collect();
                for i in 0..list.len() {
                    for j in (i + 1)..list.len() {
                        raw_edges.push(KnowledgeGraphEdge {
                            id: format!("rv_src:{}->{}", list[i], list[j]),
                            from: list[i].clone(),
                            to: list[j].clone(),
                            kind: ContextRelationKind::RelatedTo.as_str().into(),
                            confidence: GraphEdgeConfidence::Extracted,
                            weight: 0.90,
                            reason: format!("Shared primary source `{}`", compact_preview(&url, 64)),
                            is_surprising: false,
                            persisted: false,
                        });
                    }
                }
            }
            for (dom, topics) in by_domain {
                if topics.len() < 2 || topics.len() > zenko_core::KG_SHARED_DOMAIN_MAX_TOPICS {
                    continue;
                }
                let list: Vec<&String> = topics.iter().collect();
                for i in 0..list.len() {
                    for j in (i + 1)..list.len() {
                        raw_edges.push(KnowledgeGraphEdge {
                            id: format!("rv_dom:{}->{}", list[i], list[j]),
                            from: list[i].clone(),
                            to: list[j].clone(),
                            kind: ContextRelationKind::RelatedTo.as_str().into(),
                            confidence: GraphEdgeConfidence::Inferred,
                            weight: 0.72,
                            reason: format!("Shared research domain `{dom}`"),
                            is_surprising: false,
                            persisted: false,
                        });
                    }
                }
            }
        }
    }

    // 6. OKF Knowledge Catalog (`zenko://knowledge/<id>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Knowledge) {
        for c in scan_okf_catalog(&ws).into_iter().take(40) {
            let uri = format!("{CONTEXT_URI_SCHEME}knowledge/{}", c.id);
            let summary = match c.summary.trim().is_empty() {
                true => synthesize_l0_abstract(&c.title, &c.body, c.outbound_links.len()),
                false => compact_preview(&c.summary, 220),
            };
            let node = make_node(
                uri.clone(),
                c.title.clone(),
                KnowledgeNodeDomain::Knowledge,
                c.doc_type.clone(),
                summary,
                c.tags.clone(),
                util_for(&uri),
                None,
            );
            nodes_map.insert(uri.clone(), node);

            for target_id in &c.outbound_links {
                let target_uri = match target_id.starts_with(CONTEXT_URI_SCHEME) {
                    true => target_id.clone(),
                    false => format!("{CONTEXT_URI_SCHEME}knowledge/{target_id}"),
                };
                if target_uri != uri {
                    raw_edges.push(KnowledgeGraphEdge {
                        id: format!("okf:{uri}->{target_uri}"),
                        from: uri.clone(),
                        to: target_uri,
                        kind: "cites".into(),
                        confidence: GraphEdgeConfidence::Extracted,
                        weight: 0.95,
                        reason: "Explicit OKF concept link".into(),
                        is_surprising: false,
                        persisted: false,
                    });
                }
            }
        }
    }

    // 7. Mounted Resources (`zenko://resources/<slug>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Resource) {
        for r in store.list_mounted_resources().unwrap_or_default().into_iter().take(24) {
            let uri = format!("{CONTEXT_URI_SCHEME}resources/{}", r.slug);
            let node = make_node(
                uri.clone(),
                r.title.clone(),
                KnowledgeNodeDomain::Resource,
                format!("{} ({} files)", r.kind, r.file_count),
                compact_preview(&r.l0_abstract, 220),
                vec![r.slug.clone()],
                util_for(&uri),
                Some(r.updated_at),
            );
            nodes_map.insert(uri, node);
        }
    }

    // 8. Sessions (`zenko://sessions/<id>`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Session) {
        for s in store.list_root_sessions(20).unwrap_or_default() {
            let uri = format!("{CONTEXT_URI_SCHEME}sessions/{}", s.id);
            let node = make_node(
                uri.clone(),
                compact_preview(&s.title, 56),
                KnowledgeNodeDomain::Session,
                s.channel.clone(),
                format!("{} chat ({} tokens)", s.channel, s.total_tokens),
                vec![s.channel.clone()],
                util_for(&uri),
                Some(s.updated_at),
            );
            nodes_map.insert(uri, node);
        }
    }

    // 9. Host Environment Apps, Directory Bookmarks & Learned Patterns (`zenko://host/...`)
    if domain_allowed(&opts.domains, KnowledgeNodeDomain::Host)
        && let Ok(snap) = store.host_snapshot(24)
    {
        for app in snap.apps.into_iter().take(16) {
            let uri = format!("{CONTEXT_URI_SCHEME}host/apps/{}", app.id);
            let mut tags = vec![app.category.as_str().to_string()];
            tags.extend(app.companion_clis.iter().take(3).cloned());
            let summary = match app.description.trim().is_empty() {
                true => format!("{} ({})", app.name, app.exec_argv.join(" ")),
                false => compact_preview(&app.description, 180),
            };
            let node = make_node(
                uri.clone(),
                app.name,
                KnowledgeNodeDomain::Host,
                format!("app:{}", app.category.as_str()),
                summary,
                tags,
                util_for(&uri),
                Some(app.verified_at),
            );
            nodes_map.insert(uri, node);
        }
        for dir in snap.dirs.into_iter().take(12) {
            let uri = format!("{CONTEXT_URI_SCHEME}host/dirs/{}", dir.alias);
            let mut tags = vec![dir.category.clone()];
            tags.extend(dir.tags.into_iter().take(3));
            let node = make_node(
                uri.clone(),
                format!("dir:{}", dir.alias),
                KnowledgeNodeDomain::Host,
                "directory".into(),
                format!("{} ({})", dir.path, dir.trust_tier.as_str()),
                tags,
                util_for(&uri),
                Some(dir.verified_at),
            );
            nodes_map.insert(uri, node);
        }
        for p in snap.patterns.into_iter().take(12) {
            let uri = format!("{CONTEXT_URI_SCHEME}host/patterns/{}", p.intent_key);
            let app_uri = format!("{CONTEXT_URI_SCHEME}host/apps/{}", p.app_id);
            let dir_uri = p
                .dir_alias
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|alias| format!("{CONTEXT_URI_SCHEME}host/dirs/{alias}"));
            let node = make_node(
                uri.clone(),
                p.label.clone(),
                KnowledgeNodeDomain::Host,
                format!("pattern:{}", p.app_id),
                format!(
                    "app `{}` -> `{}` ({} ok)",
                    p.app_id,
                    p.command_template.join(" "),
                    p.success_count
                ),
                vec![p.app_id.clone(), p.target_kind.clone()],
                util_for(&uri),
                None,
            );
            nodes_map.insert(uri.clone(), node);
            raw_edges.push(KnowledgeGraphEdge {
                id: format!("host_pat_app:{uri}->{app_uri}"),
                from: uri.clone(),
                to: app_uri,
                kind: ContextRelationKind::AppliesTo.as_str().into(),
                confidence: GraphEdgeConfidence::Extracted,
                weight: 0.96,
                reason: format!("Host pattern launches `{}`", p.app_id),
                is_surprising: false,
                persisted: false,
            });
            if let Some(d_uri) = dir_uri {
                raw_edges.push(KnowledgeGraphEdge {
                    id: format!("host_pat_dir:{uri}->{d_uri}"),
                    from: uri,
                    to: d_uri,
                    kind: ContextRelationKind::AppliesTo.as_str().into(),
                    confidence: GraphEdgeConfidence::Extracted,
                    weight: 0.90,
                    reason: "Host pattern targets bookmarked directory".into(),
                    is_surprising: false,
                    persisted: false,
                });
            }
        }
    }

    // 10. Optional caller-supplied nodes & edges (e.g. live Codebase Subsystems from `arch_graph`)
    for extra in opts.extra_nodes {
        if domain_allowed(&opts.domains, extra.domain) {
            nodes_map.entry(extra.id.clone()).or_insert(extra);
        }
    }
    raw_edges.extend(opts.extra_edges);

    // 11. Persisted `context_relations` (always `EXTRACTED`, `persisted = true`)
    for rel in store
        .list_recent_context_relations(zenko_core::CONTEXT_RELATIONS_MAX_LIST_LIMIT)
        .unwrap_or_default()
    {
        let from_dom = uri_domain(&rel.from_uri);
        let to_dom = uri_domain(&rel.to_uri);
        if !domain_allowed(&opts.domains, from_dom) || !domain_allowed(&opts.domains, to_dom) {
            continue;
        }
        for (u, d) in [(&rel.from_uri, from_dom), (&rel.to_uri, to_dom)] {
            nodes_map.entry(u.clone()).or_insert_with(|| {
                let short = u
                    .strip_prefix(CONTEXT_URI_SCHEME)
                    .unwrap_or(u)
                    .rsplit('/')
                    .next()
                    .unwrap_or(u);
                make_node(
                    u.clone(),
                    compact_preview(short, 52),
                    d,
                    d.as_str().to_string(),
                    format!("Referenced context node `{u}`"),
                    Vec::new(),
                    util_for(u),
                    None,
                )
            });
        }
        raw_edges.push(KnowledgeGraphEdge {
            id: rel.id,
            from: rel.from_uri,
            to: rel.to_uri,
            kind: rel.kind.as_str().to_string(),
            confidence: GraphEdgeConfidence::Extracted,
            weight: rel.weight.clamp(0.1, 2.0),
            reason: rel.reason,
            is_surprising: false,
            persisted: true,
        });
    }

    // 11.5 Automatic `CoAccessed` PMI edges discovered organically from multi-turn recall stats
    for pmi_edge in store
        .discover_coaccessed_pmi_edges(
            KG_COACCESS_MIN_COUNT,
            KG_COACCESS_MIN_PMI,
            KG_COACCESS_MAX_EDGES,
        )
        .unwrap_or_default()
    {
        if domain_allowed(&opts.domains, uri_domain(&pmi_edge.from))
            && domain_allowed(&opts.domains, uri_domain(&pmi_edge.to))
        {
            raw_edges.push(pmi_edge);
        }
    }

    // Trim node budget cleanly if exceeding `max_nodes` (keeping highest-utility & non-session nodes first)
    if nodes_map.len() > max_nodes {
        let mut ranked: Vec<KnowledgeGraphNode> = nodes_map.into_values().collect();
        ranked.sort_by(|a, b| {
            let prio = |d: KnowledgeNodeDomain| -> u8 {
                match d {
                    KnowledgeNodeDomain::Concept
                    | KnowledgeNodeDomain::Brain
                    | KnowledgeNodeDomain::Skill
                    | KnowledgeNodeDomain::CodeSubsystem => 3,
                    KnowledgeNodeDomain::Memory
                    | KnowledgeNodeDomain::Workflow
                    | KnowledgeNodeDomain::Research
                    | KnowledgeNodeDomain::Knowledge
                    | KnowledgeNodeDomain::Resource => 2,
                    _ => 1,
                }
            };
            prio(b.domain)
                .cmp(&prio(a.domain))
                .then_with(|| b.utility_score.total_cmp(&a.utility_score))
                .then_with(|| a.id.cmp(&b.id))
        });
        ranked.truncate(max_nodes);
        nodes_map = ranked.into_iter().map(|n| (n.id.clone(), n)).collect();
    }

    // 12. Deduplicate explicit edges by `(from, to, kind)` so distinct typed relations
    //     (e.g., `Implements` + `Cites`) between the same pair are preserved cleanly, while
    //     collapsing synthesized `belongs_to` parent links whenever a persisted `applies_to`
    //     parent link already exists between the same endpoints.
    let mut persisted_applies_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for e in &raw_edges {
        if e.persisted && e.kind == ContextRelationKind::AppliesTo.as_str() {
            persisted_applies_pairs.insert((e.from.clone(), e.to.clone()));
        }
    }
    let mut edge_map: BTreeMap<(String, String, String), KnowledgeGraphEdge> = BTreeMap::new();
    for e in raw_edges {
        if e.from == e.to || !nodes_map.contains_key(&e.from) || !nodes_map.contains_key(&e.to) {
            continue;
        }
        if !e.persisted
            && e.kind == "belongs_to"
            && persisted_applies_pairs.contains(&(e.from.clone(), e.to.clone()))
        {
            continue;
        }
        let key = (e.from.clone(), e.to.clone(), e.kind.clone());
        edge_map
            .entry(key)
            .and_modify(|existing| {
                if e.persisted && !existing.persisted {
                    *existing = e.clone();
                } else if e.weight > existing.weight {
                    existing.weight = e.weight;
                }
            })
            .or_insert(e);
    }

    // 13. Cross-domain exact mentions + TurboQuant semantic bridge inference (`INFERRED` / `AMBIGUOUS`)
    let node_list: Vec<KnowledgeGraphNode> = nodes_map.values().cloned().collect();
    if opts.include_inferred && node_list.len() >= 2 {
        infer_cross_domain_semantic_bridges(&node_list, &mut edge_map);
    }

    // 14. Assemble final node/edge vectors, filter orphans if requested, compute degrees & centrality
    let mut edges: Vec<KnowledgeGraphEdge> = edge_map.into_values().collect();
    let mut in_deg: HashMap<String, usize> = HashMap::new();
    let mut out_deg: HashMap<String, usize> = HashMap::new();
    let mut weighted_deg: HashMap<String, f64> = HashMap::new();

    for e in &edges {
        *out_deg.entry(e.from.clone()).or_insert(0) += 1;
        *in_deg.entry(e.to.clone()).or_insert(0) += 1;
        *weighted_deg.entry(e.from.clone()).or_insert(0.0) += e.weight;
        *weighted_deg.entry(e.to.clone()).or_insert(0.0) += e.weight;
    }

    let mut nodes: Vec<KnowledgeGraphNode> = nodes_map
        .into_values()
        .map(|mut n| {
            let i = in_deg.get(&n.id).copied().unwrap_or(0);
            let o = out_deg.get(&n.id).copied().unwrap_or(0);
            let deg = i + o;
            let w_deg = weighted_deg.get(&n.id).copied().unwrap_or(0.0);
            n.in_degree = i;
            n.out_degree = o;
            n.degree = deg;
            n.is_orphan = deg == 0;
            n.centrality = (deg as f64) + w_deg * 0.65 + (n.utility_score - 1.0).max(0.0) * 1.4;
            n
        })
        .collect();

    let total_orphans = nodes.iter().filter(|n| n.is_orphan).count();
    if !opts.include_orphans {
        nodes.retain(|n| !n.is_orphan);
    }

    // 15. Louvain / Leiden-inspired Modularity Community Detection
    let communities = assign_modularity_communities(&mut nodes, &edges);

    // 16. Rank God Nodes (top structural hubs with degree >= 2)
    let mut hub_indices: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.degree >= 2)
        .map(|(i, _)| i)
        .collect();
    hub_indices.sort_by(|&a, &b| {
        nodes[b]
            .centrality
            .total_cmp(&nodes[a].centrality)
            .then_with(|| nodes[a].id.cmp(&nodes[b].id))
    });
    let mut god_nodes = Vec::new();
    for &idx in hub_indices.iter().take(KNOWLEDGE_GRAPH_GOD_NODES_LIMIT) {
        nodes[idx].is_god_node = true;
        god_nodes.push(nodes[idx].id.clone());
    }

    // 17. Detect Surprising Cross-Community / Cross-Domain Bridges (Graphify insight!)
    let node_by_id: HashMap<&str, &KnowledgeGraphNode> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut bridges: Vec<(usize, KnowledgeGraphSurprisingBridge)> = Vec::new();
    for (ei, e) in edges.iter().enumerate() {
        let (Some(a), Some(b)) = (node_by_id.get(e.from.as_str()), node_by_id.get(e.to.as_str()))
        else {
            continue;
        };
        let cross_comm = a.community_id != b.community_id;
        let cross_dom = a.domain != b.domain;
        if !cross_comm && !cross_dom {
            continue;
        }
        let conf_w = match e.confidence {
            GraphEdgeConfidence::Extracted => 1.25,
            GraphEdgeConfidence::Inferred => 1.0,
            GraphEdgeConfidence::Ambiguous => 0.72,
        };
        let score = e.weight
            * conf_w
            * (if cross_comm { 1.45 } else { 1.0 })
            * (if cross_dom { 1.35 } else { 1.0 });
        bridges.push((
            ei,
            KnowledgeGraphSurprisingBridge {
                from: a.id.clone(),
                to: b.id.clone(),
                from_label: a.label.clone(),
                to_label: b.label.clone(),
                from_domain: a.domain.as_str().to_string(),
                to_domain: b.domain.as_str().to_string(),
                from_community: a.community_id,
                to_community: b.community_id,
                kind: e.kind.clone(),
                confidence: e.confidence,
                reason: e.reason.clone(),
                score,
            },
        ));
    }
    bridges.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then_with(|| a.1.from.cmp(&b.1.from))
    });
    bridges.truncate(KNOWLEDGE_GRAPH_SURPRISING_LIMIT);
    let mut surprising_bridges = Vec::with_capacity(bridges.len());
    for (ei, br) in bridges {
        if let Some(edge) = edges.get_mut(ei) {
            edge.is_surprising = true;
        }
        surprising_bridges.push(br);
    }

    // 18. Tally edge provenance & per-domain counts cleanly via declarative table
    let mut extracted_edges = 0usize;
    let mut inferred_edges = 0usize;
    let mut ambiguous_edges = 0usize;
    for e in &edges {
        match e.confidence {
            GraphEdgeConfidence::Extracted => extracted_edges += 1,
            GraphEdgeConfidence::Inferred => inferred_edges += 1,
            GraphEdgeConfidence::Ambiguous => ambiguous_edges += 1,
        }
    }

    let mut dom_counts: BTreeMap<KnowledgeNodeDomain, usize> = BTreeMap::new();
    for n in &nodes {
        *dom_counts.entry(n.domain).or_insert(0) += 1;
    }
    let domains: Vec<KnowledgeGraphDomainCount> = KNOWLEDGE_GRAPH_DOMAIN_TABLE
        .iter()
        .map(|d| KnowledgeGraphDomainCount {
            id: d.id.to_string(),
            label: d.label.to_string(),
            shape: d.shape.to_string(),
            count: dom_counts.get(&d.domain).copied().unwrap_or(0),
        })
        .collect();

    Ok(KnowledgeGraphSnapshot {
        generated_at: Utc::now(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        community_count: communities.len(),
        orphan_count: total_orphans,
        extracted_edges,
        inferred_edges,
        ambiguous_edges,
        domains,
        nodes,
        edges,
        communities,
        god_nodes,
        surprising_bridges,
    })
}

/// Deterministic zero-LLM cross-domain semantic bridge builder using TurboQuant cosine + shared terms.
fn infer_cross_domain_semantic_bridges(
    nodes: &[KnowledgeGraphNode],
    edge_map: &mut BTreeMap<(String, String, String), KnowledgeGraphEdge>,
) {
    let mut linked_pairs: BTreeSet<(String, String)> = edge_map
        .keys()
        .map(|(from, to, _)| (from.clone(), to.clone()))
        .collect();
    let codec = TurboQuantCodec::default_memory_codec();
    let encoded: Vec<_> = nodes
        .iter()
        .map(|n| {
            let text = format!("{} {} {} {}", n.label, n.subtype, n.summary_l0, n.tags.join(" "));
            let query = codec.prepare_text_query(&text);
            let vec = codec.encode_text(&text);
            let terms: BTreeSet<String> = tokenize_terms(&text)
                .into_iter()
                .filter(|t| t.len() >= 4 && !is_stopword(t))
                .collect();
            (query, vec, terms, text.to_ascii_lowercase())
        })
        .collect();

    // Limit pairwise work deterministically for large graphs (`O(n^2)` over <= 250 nodes is <3ms)
    let limit = nodes.len().min(220);
    for i in 0..limit {
        let mut best: Vec<(usize, f32, GraphEdgeConfidence, String)> = Vec::new();
        for j in 0..limit {
            if i == j {
                continue;
            }
            let a = &nodes[i];
            let b = &nodes[j];
            // Avoid cluttering with session-to-session or already-linked edges
            if a.domain == KnowledgeNodeDomain::Session && b.domain == KnowledgeNodeDomain::Session
            {
                continue;
            }
            if linked_pairs.contains(&(a.id.clone(), b.id.clone()))
                || linked_pairs.contains(&(b.id.clone(), a.id.clone()))
            {
                continue;
            }

            // 1. Exact cross-domain name mention (e.g., Memory/Brain/Skill mentions a CodeSubsystem or Skill label)
            let b_label_low = b.label.to_ascii_lowercase();
            let direct_mention = a.domain != b.domain
                && b_label_low.len() >= 5
                && !matches!(
                    b.domain,
                    KnowledgeNodeDomain::Session | KnowledgeNodeDomain::Memory
                )
                && encoded[i].3.contains(&b_label_low);
            if direct_mention {
                best.push((
                    j,
                    0.92,
                    GraphEdgeConfidence::Extracted,
                    format!("Mentions `{}` across {}", b.label, b.domain.as_str()),
                ));
                continue;
            }

            // 2. Semantic TurboQuant + shared-token bridge across distinct domains (or skill/concept peers)
            let shared_terms: Vec<&String> = encoded[i].2.intersection(&encoded[j].2).take(3).collect();
            if shared_terms.is_empty() {
                continue;
            }
            let cos = encoded[i].0.cosine(&encoded[j].1);
            let lex_bonus = ((shared_terms.len() as f32) * 0.08).min(0.24);
            let combined = (cos + lex_bonus).min(0.98);
            if a.domain != b.domain && combined >= KNOWLEDGE_GRAPH_INFERRED_MIN_COSINE {
                let sample: Vec<&str> = shared_terms.iter().map(|s| s.as_str()).collect();
                best.push((
                    j,
                    combined,
                    GraphEdgeConfidence::Inferred,
                    format!("Semantic bridge via shared concepts: {}", sample.join(", ")),
                ));
            } else if a.domain != b.domain
                && shared_terms.len() >= 2
                && combined >= KNOWLEDGE_GRAPH_AMBIGUOUS_MIN_COSINE
            {
                let sample: Vec<&str> = shared_terms.iter().map(|s| s.as_str()).collect();
                best.push((
                    j,
                    combined,
                    GraphEdgeConfidence::Ambiguous,
                    format!("Tentative cross-domain link: {}", sample.join(", ")),
                ));
            }
        }

        best.sort_by(|x, y| y.1.total_cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
        for (j, score, conf, reason) in best.into_iter().take(KNOWLEDGE_GRAPH_MAX_INFERRED_PER_NODE)
        {
            let from = nodes[i].id.clone();
            let to = nodes[j].id.clone();
            if linked_pairs.contains(&(to.clone(), from.clone()))
                || linked_pairs.contains(&(from.clone(), to.clone()))
            {
                continue;
            }
            let kind = match conf {
                GraphEdgeConfidence::Extracted => "mentions",
                GraphEdgeConfidence::Inferred => "semantic_bridge",
                GraphEdgeConfidence::Ambiguous => "tentative_bridge",
            };
            linked_pairs.insert((from.clone(), to.clone()));
            edge_map
                .entry((from.clone(), to.clone(), kind.to_string()))
                .or_insert(KnowledgeGraphEdge {
                    id: format!("inf:{from}->{to}"),
                    from,
                    to,
                    kind: kind.into(),
                    confidence: conf,
                    weight: (score as f64).clamp(0.35, 1.0),
                    reason,
                    is_surprising: false,
                    persisted: false,
                });
        }
    }
}

/// Deterministic Louvain / Leiden-inspired modularity optimization in pure Rust (zero randomness).
fn assign_modularity_communities(
    nodes: &mut [KnowledgeGraphNode],
    edges: &[KnowledgeGraphEdge],
) -> Vec<KnowledgeGraphCommunity> {
    let n = nodes.len();
    if n == 0 {
        return Vec::new();
    }
    let idx_by_id: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();

    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut node_w = vec![0.0f64; n];
    let mut total_m = 0.0f64;

    for e in edges {
        if let (Some(&u), Some(&v)) = (idx_by_id.get(e.from.as_str()), idx_by_id.get(e.to.as_str()))
            && u != v
        {
            let w = e.weight.max(0.1);
            adj[u].push((v, w));
            adj[v].push((u, w));
            node_w[u] += w;
            node_w[v] += w;
            total_m += w;
        }
    }

    let mut comm: Vec<usize> = (0..n).collect();
    if total_m > 0.0 {
        let two_m = 2.0 * total_m;
        let mut comm_tot: Vec<f64> = node_w.clone();

        for _iter in 0..KNOWLEDGE_GRAPH_COMMUNITY_MAX_ITERS {
            let mut moved = false;
            for i in 0..n {
                if adj[i].is_empty() {
                    continue;
                }
                let cur_c = comm[i];
                let ki = node_w[i];
                comm_tot[cur_c] = (comm_tot[cur_c] - ki).max(0.0);

                let mut weight_to_comm: BTreeMap<usize, f64> = BTreeMap::new();
                for &(nbr, w) in &adj[i] {
                    *weight_to_comm.entry(comm[nbr]).or_insert(0.0) += w;
                }

                let mut best_c = cur_c;
                let mut best_gain = 0.0f64;
                for (cand_c, k_i_in) in weight_to_comm {
                    let gain = k_i_in - (comm_tot[cand_c] * ki) / two_m;
                    if gain > best_gain + 1e-6 {
                        best_gain = gain;
                        best_c = cand_c;
                    }
                }
                comm[i] = best_c;
                comm_tot[best_c] += ki;
                if best_c != cur_c {
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    } else {
        // Fallback when graph has 0 edges: group cleanly by domain
        for (i, node) in nodes.iter().enumerate() {
            comm[i] = node.domain as usize;
        }
    }

    // Group members by raw community, merge isolated singletons into their domain cluster so the UI stays crisp
    let mut raw_members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &c) in comm.iter().enumerate() {
        raw_members.entry(c).or_default().push(i);
    }

    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut orphan_by_domain: BTreeMap<KnowledgeNodeDomain, Vec<usize>> = BTreeMap::new();
    for (_, members) in raw_members {
        if members.len() == 1 && nodes[members[0]].degree == 0 {
            orphan_by_domain
                .entry(nodes[members[0]].domain)
                .or_default()
                .push(members[0]);
        } else {
            groups.push(members);
        }
    }
    for (_, members) in orphan_by_domain {
        groups.push(members);
    }

    groups.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a[0].cmp(&b[0])));

    let mut summaries = Vec::with_capacity(groups.len());
    for (cid, mut members) in groups.into_iter().enumerate() {
        for &mi in &members {
            nodes[mi].community_id = cid;
        }
        members.sort_by(|&a, &b| {
            nodes[b]
                .centrality
                .total_cmp(&nodes[a].centrality)
                .then_with(|| nodes[a].id.cmp(&nodes[b].id))
        });

        let member_set: BTreeSet<usize> = members.iter().copied().collect();
        let mut internal_edges = 0usize;
        let mut boundary_edges = 0usize;
        for &u in &members {
            for &(v, _) in &adj[u] {
                if member_set.contains(&v) {
                    if u < v {
                        internal_edges += 1;
                    }
                } else {
                    boundary_edges += 1;
                }
            }
        }
        let cohesion = match internal_edges + boundary_edges {
            0 => 1.0,
            d => (internal_edges as f64) / (d as f64),
        };

        let mut dom_freq: BTreeMap<KnowledgeNodeDomain, usize> = BTreeMap::new();
        for &mi in &members {
            *dom_freq.entry(nodes[mi].domain).or_insert(0) += 1;
        }
        let dominant = dom_freq
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(d, _)| d)
            .unwrap_or(KnowledgeNodeDomain::Memory);
        let dom_label = find_knowledge_domain_descriptor(dominant).label;

        let top_labels: Vec<String> = members
            .iter()
            .take(2)
            .map(|&mi| compact_preview(&nodes[mi].label, 24))
            .collect();
        let label = match top_labels.is_empty() {
            true => format!("{dom_label} Cluster"),
            false => format!("{dom_label}: {}", top_labels.join(" · ")),
        };

        summaries.push(KnowledgeGraphCommunity {
            id: cid,
            label,
            node_count: members.len(),
            internal_edges,
            cohesion,
            dominant_domain: dominant.as_str().to_string(),
            top_nodes: members.iter().take(5).map(|&mi| nodes[mi].id.clone()).collect(),
        });
    }
    summaries
}

/// Pre-indexed lexical + TurboQuant node representations for sub-millisecond repeated graph
/// queries (`query_knowledge_graph_indexed`) against a cached `KnowledgeGraphSnapshot`.
#[derive(Debug, Clone)]
pub struct KnowledgeGraphSearchIndex {
    entries: Vec<KnowledgeGraphSearchEntry>,
}

#[derive(Debug, Clone)]
struct KnowledgeGraphSearchEntry {
    hay_low: String,
    doc_terms: BTreeSet<String>,
    tq_vec: TurboQuantVector,
}

impl KnowledgeGraphSearchIndex {
    /// Builds the pre-encoded lexical + TurboQuant search index once per graph snapshot.
    pub fn build(snapshot: &KnowledgeGraphSnapshot) -> Self {
        let codec = TurboQuantCodec::default_memory_codec();
        let entries = snapshot
            .nodes
            .iter()
            .map(|n| {
                let hay = format!(
                    "{} {} {} {} {} {}",
                    n.id,
                    n.label,
                    n.subtype,
                    n.summary_l0,
                    n.why_exists.as_deref().unwrap_or(""),
                    n.tags.join(" ")
                );
                let hay_low = hay.to_ascii_lowercase();
                let doc_terms: BTreeSet<String> = tokenize_terms(&hay)
                    .into_iter()
                    .filter(|t| !is_stopword(t))
                    .collect();
                let tq_vec = codec.encode_text(&hay);
                KnowledgeGraphSearchEntry {
                    hay_low,
                    doc_terms,
                    tq_vec,
                }
            })
            .collect();
        Self { entries }
    }
}

/// MegaMemory-style `understand` / Graphify `query_graph`: hybrid TurboQuant + lexical search
/// returning matched nodes along with their connecting edges.
pub fn query_knowledge_graph(
    snapshot: &KnowledgeGraphSnapshot,
    query: &str,
    domain_filter: Option<KnowledgeNodeDomain>,
    limit: usize,
) -> KnowledgeGraphQueryResult {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let cap = limit.clamp(1, 32);
        let top: Vec<KnowledgeGraphNode> = snapshot
            .nodes
            .iter()
            .filter(|n| domain_filter.is_none_or(|d| n.domain == d))
            .take(cap)
            .cloned()
            .collect();
        let ids: BTreeSet<&str> = top.iter().map(|n| n.id.as_str()).collect();
        let related_edges = snapshot
            .edges
            .iter()
            .filter(|e| ids.contains(e.from.as_str()) || ids.contains(e.to.as_str()))
            .take(40)
            .cloned()
            .collect();
        return KnowledgeGraphQueryResult {
            query: String::new(),
            total_matches: top.len(),
            matches: top,
            related_edges,
        };
    }
    let index = KnowledgeGraphSearchIndex::build(snapshot);
    let csr = CsrKnowledgeGraph::from_snapshot(snapshot);
    query_knowledge_graph_indexed(snapshot, &csr, &index, trimmed, domain_filter, limit)
}

/// Pre-indexed hybrid TurboQuant + lexical + CSR Personalized PageRank graph query.
/// Reuses the cached `CsrKnowledgeGraph` and pre-encoded `KnowledgeGraphSearchIndex` with zero
/// per-query node re-encoding or CSR reconstruction.
pub fn query_knowledge_graph_indexed(
    snapshot: &KnowledgeGraphSnapshot,
    csr: &CsrKnowledgeGraph,
    index: &KnowledgeGraphSearchIndex,
    query: &str,
    domain_filter: Option<KnowledgeNodeDomain>,
    limit: usize,
) -> KnowledgeGraphQueryResult {
    let trimmed = query.trim();
    let cap = limit.clamp(1, 32);
    if trimmed.is_empty() {
        let top: Vec<KnowledgeGraphNode> = snapshot
            .nodes
            .iter()
            .filter(|n| domain_filter.is_none_or(|d| n.domain == d))
            .take(cap)
            .cloned()
            .collect();
        let ids: BTreeSet<&str> = top.iter().map(|n| n.id.as_str()).collect();
        let related_edges = snapshot
            .edges
            .iter()
            .filter(|e| ids.contains(e.from.as_str()) || ids.contains(e.to.as_str()))
            .take(40)
            .cloned()
            .collect();
        return KnowledgeGraphQueryResult {
            query: String::new(),
            total_matches: top.len(),
            matches: top,
            related_edges,
        };
    }

    let q_low = trimmed.to_ascii_lowercase();
    let q_terms: BTreeSet<String> = tokenize_terms(trimmed)
        .into_iter()
        .filter(|t| !is_stopword(t))
        .collect();
    let codec = TurboQuantCodec::default_memory_codec();
    let tq_query = codec.prepare_text_query(trimmed);

    let mut base_scores: Vec<f64> = vec![0.0; snapshot.nodes.len()];
    let mut seeds: Vec<(usize, f64)> = Vec::new();
    for (idx, (n, entry)) in snapshot
        .nodes
        .iter()
        .zip(index.entries.iter())
        .enumerate()
    {
        let exact_boost = match entry.hay_low.contains(&q_low) {
            true => 0.45,
            false => 0.0,
        };
        let lex = match q_terms.is_empty() {
            true => 0.0,
            false => q_terms.intersection(&entry.doc_terms).count() as f64 / q_terms.len() as f64,
        };
        let vec_sim = {
            let c = tq_query.cosine(&entry.tq_vec);
            match c >= TURBOQUANT_MIN_COSINE {
                true => c as f64,
                false => 0.0,
            }
        };
        let total = exact_boost + lex * 0.55 + vec_sim * 0.35 + (n.centrality * 0.015).min(0.15);
        if exact_boost > 0.0 || lex >= 0.25 || vec_sim >= 0.30 {
            base_scores[idx] = total;
            seeds.push((idx, total));
        }
    }

    // Fuse Lazy-Retention CSR Personalized PageRank using the prebuilt CSR adjacency structure
    let ppr = match seeds.is_empty() {
        true => vec![0.0; snapshot.nodes.len()],
        false => csr.personalized_pagerank(&seeds),
    };
    let max_ppr = ppr.iter().copied().fold(0.0f64, f64::max);

    let mut scored: Vec<(f64, &KnowledgeGraphNode)> = Vec::new();
    for (idx, n) in snapshot.nodes.iter().enumerate() {
        if let Some(d) = domain_filter
            && n.domain != d
        {
            continue;
        }
        let norm_ppr = match max_ppr > f64::EPSILON {
            true => ppr[idx] / max_ppr,
            false => 0.0,
        };
        let combined = base_scores[idx] + KG_PPR_BOOST_WEIGHT * norm_ppr;
        if base_scores[idx] > 0.0 || norm_ppr >= 0.12 {
            scored.push((combined, n));
        }
    }

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let total_matches = scored.len();
    let matches: Vec<KnowledgeGraphNode> =
        scored.into_iter().take(cap).map(|(_, n)| n.clone()).collect();
    let match_ids: BTreeSet<&str> = matches.iter().map(|n| n.id.as_str()).collect();
    let related_edges = snapshot
        .edges
        .iter()
        .filter(|e| match_ids.contains(e.from.as_str()) || match_ids.contains(e.to.as_str()))
        .take(48)
        .cloned()
        .collect();

    KnowledgeGraphQueryResult {
        query: trimmed.to_string(),
        total_matches,
        matches,
        related_edges,
    }
}

/// Deterministic unweighted BFS shortest path between any two entities in the unified graph
/// using zero-string-allocation integer indices over `snapshot.nodes` and `snapshot.edges`.
pub fn shortest_knowledge_path(
    snapshot: &KnowledgeGraphSnapshot,
    from_uri: &str,
    to_uri: &str,
) -> KnowledgeGraphPathResult {
    let from = from_uri.trim();
    let to = to_uri.trim();
    if from.eq_ignore_ascii_case(to) {
        return KnowledgeGraphPathResult {
            from: from.to_string(),
            to: to.to_string(),
            found: snapshot.nodes.iter().any(|n| n.id.eq_ignore_ascii_case(from)),
            hops: 0,
            node_ids: vec![from.to_string()],
            edges: Vec::new(),
        };
    }

    let n = snapshot.nodes.len();
    let idx_by_id: HashMap<&str, usize> = snapshot
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();

    let start_idx = snapshot
        .nodes
        .iter()
        .position(|node| node.id.eq_ignore_ascii_case(from));
    let goal_idx = snapshot
        .nodes
        .iter()
        .position(|node| node.id.eq_ignore_ascii_case(to));

    let (Some(start_i), Some(goal_i)) = (start_idx, goal_idx) else {
        return KnowledgeGraphPathResult {
            from: start_idx
                .and_then(|i| snapshot.nodes.get(i))
                .map(|node| node.id.clone())
                .unwrap_or_else(|| from.to_string()),
            to: goal_idx
                .and_then(|i| snapshot.nodes.get(i))
                .map(|node| node.id.clone())
                .unwrap_or_else(|| to.to_string()),
            found: false,
            hops: 0,
            node_ids: Vec::new(),
            edges: Vec::new(),
        };
    };

    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (ei, e) in snapshot.edges.iter().enumerate() {
        if let (Some(&u), Some(&v)) = (idx_by_id.get(e.from.as_str()), idx_by_id.get(e.to.as_str()))
        {
            adj[u].push((v, ei));
            adj[v].push((u, ei));
        }
    }

    let mut visited = vec![false; n];
    let mut parent: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut queue: VecDeque<usize> = VecDeque::new();
    visited[start_i] = true;
    queue.push_back(start_i);

    let mut found = false;
    while let Some(cur) = queue.pop_front() {
        if cur == goal_i {
            found = true;
            break;
        }
        for &(next, ei) in &adj[cur] {
            if !visited[next] {
                visited[next] = true;
                parent[next] = Some((cur, ei));
                queue.push_back(next);
            }
        }
    }

    let start = snapshot.nodes[start_i].id.clone();
    let goal = snapshot.nodes[goal_i].id.clone();
    if !found {
        return KnowledgeGraphPathResult {
            from: start,
            to: goal,
            found: false,
            hops: 0,
            node_ids: Vec::new(),
            edges: Vec::new(),
        };
    }

    let mut path_nodes = vec![goal.clone()];
    let mut path_edges = Vec::new();
    let mut cur = goal_i;
    while let Some((prev, ei)) = parent[cur] {
        if let Some(edge) = snapshot.edges.get(ei) {
            path_edges.push(edge.clone());
        }
        path_nodes.push(snapshot.nodes[prev].id.clone());
        cur = prev;
        if cur == start_i {
            break;
        }
    }
    path_nodes.reverse();
    path_edges.reverse();

    KnowledgeGraphPathResult {
        from: start,
        to: goal,
        found: true,
        hops: path_edges.len(),
        node_ids: path_nodes,
        edges: path_edges,
    }
}

/// Graphify-style `explain` for any node: L1 preview + community + inbound/outbound edges + neighbors.
pub fn explain_knowledge_node(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    snapshot: &KnowledgeGraphSnapshot,
    uri: &str,
) -> Result<KnowledgeGraphExplainResult> {
    let needle = uri.trim();
    let Some(node) = snapshot
        .nodes
        .iter()
        .find(|n| n.id.eq_ignore_ascii_case(needle))
        .cloned()
    else {
        return Err(ZenkoError::NotFound(format!(
            "knowledge graph node `{needle}` not found"
        )));
    };

    let community = snapshot
        .communities
        .iter()
        .find(|c| c.id == node.community_id)
        .cloned();

    let body_l1 = match node.id.starts_with(CONTEXT_URI_SCHEME) {
        true => resolve_context_uri(store, snapshots, skills_cfg, &node.id, ContextTier::L1)
            .map(|v| v.body)
            .unwrap_or_else(|_| node.summary_l0.clone()),
        false => node.summary_l0.clone(),
    };

    let inbound: Vec<KnowledgeGraphEdge> = snapshot
        .edges
        .iter()
        .filter(|e| e.to == node.id)
        .cloned()
        .collect();
    let outbound: Vec<KnowledgeGraphEdge> = snapshot
        .edges
        .iter()
        .filter(|e| e.from == node.id)
        .cloned()
        .collect();
    let nbr_ids: BTreeSet<&str> = inbound
        .iter()
        .map(|e| e.from.as_str())
        .chain(outbound.iter().map(|e| e.to.as_str()))
        .collect();
    let neighbors: Vec<KnowledgeGraphNode> = snapshot
        .nodes
        .iter()
        .filter(|n| nbr_ids.contains(n.id.as_str()))
        .cloned()
        .collect();

    Ok(KnowledgeGraphExplainResult {
        node,
        community,
        body_l1,
        inbound,
        outbound,
        neighbors,
    })
}

fn render_concept_body(
    concept_kind: &str,
    why_exists: Option<&str>,
    parent_uri: Option<&str>,
    summary: &str,
) -> String {
    let clean_kind = concept_kind.trim().to_ascii_lowercase();
    let mut body = format!("concept_kind: {clean_kind}\n");
    if let Some(why) = why_exists.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str(&format!("why_exists: {why}\n"));
    }
    if let Some(parent) = parent_uri.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str(&format!("parent_uri: {parent}\n"));
    }
    body.push('\n');
    body.push_str(summary.trim());
    body
}

fn strip_concept_header(content: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut in_header = true;
    for line in content.lines() {
        let trimmed = line.trim();
        if in_header
            && (trimmed.starts_with("concept_kind:")
                || trimmed.starts_with("why_exists:")
                || trimmed.starts_with("parent_uri:")
                || trimmed.is_empty())
        {
            continue;
        }
        in_header = false;
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

fn resolve_concept_memory_id(store: &SqliteStore, uri_or_id: &str) -> Option<String> {
    let trimmed = uri_or_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    let resolved = store
        .resolve_context_alias(trimmed)
        .unwrap_or_else(|_| trimmed.to_string());
    let mem_prefix = format!("{CONTEXT_URI_SCHEME}memories/");
    resolved
        .strip_prefix(&mem_prefix)
        .map(|s| s.trim_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| Some(resolved))
}

/// MegaMemory-style typed concept creation/update stored cleanly in Zenko's SQLite memory &
/// relation graph (in-place structured header replacement so updates never duplicate metadata
/// headers or leave stale parent edges).
#[allow(clippy::too_many_arguments)]
pub fn upsert_knowledge_concept(
    store: &SqliteStore,
    scope: &str,
    title: &str,
    concept_kind: &str,
    summary: &str,
    why_exists: Option<&str>,
    parent_uri: Option<&str>,
    links: &[(String, ContextRelationKind, String)],
    session_id: Option<&str>,
    known_secrets: &[String],
) -> Result<String> {
    let clean_title = title.trim();
    let clean_parent = parent_uri.map(str::trim).filter(|s| !s.is_empty());
    let body = render_concept_body(concept_kind, why_exists, clean_parent, summary);

    // Check for an existing concept with matching title in this scope and replace cleanly in place
    // rather than letting `AdditiveMerge` append duplicate `concept_kind:`/`parent_uri:` headers.
    let existing = store
        .list_memories_scoped(Some(scope), false, false, 256)
        .unwrap_or_default()
        .into_iter()
        .find(|m| {
            m.title.trim().eq_ignore_ascii_case(clean_title)
                && (m.kind == "entity" || parse_concept_metadata(&m.content).0.is_some())
        });

    let (entry_id, old_parent) = match existing {
        Some(prev) => {
            let (_, _, prev_parent) = parse_concept_metadata(&prev.content);
            store.update_memory_with_secrets(
                &prev.id,
                Some(clean_title),
                Some(&body),
                None,
                None,
                None,
                known_secrets,
            )?;
            (prev.id, prev_parent)
        }
        None => {
            let res = store.upsert_memory_dedup_with_secrets(
                scope,
                "entity",
                clean_title,
                &body,
                1.25,
                session_id,
                None,
                true,
                known_secrets,
            )?;
            (res.entry.id, None)
        }
    };

    let uri = format!("{CONTEXT_URI_SCHEME}memories/{entry_id}");
    let _ = store.ensure_stable_id_for_uri(&uri);

    if let Some(prev_p) = old_parent.as_deref()
        && clean_parent != Some(prev_p)
    {
        let _ = store.delete_context_relation(&uri, prev_p, Some(ContextRelationKind::AppliesTo));
    }
    if let Some(parent) = clean_parent {
        let _ = store.upsert_context_relation(
            &uri,
            parent,
            ContextRelationKind::AppliesTo,
            "Parent concept hierarchy",
            Some(1.0),
        );
    }
    for (target, rel_kind, reason) in links {
        let clean_target = target.trim();
        if !clean_target.is_empty() && clean_target != uri {
            let _ = store.upsert_context_relation(&uri, clean_target, *rel_kind, reason, Some(1.0));
        }
    }
    Ok(uri)
}

/// Surgical in-place concept update by `uri` (or memory ID) preserving unspecified fields and
/// cleaning up stale parent edges when `parent_uri` changes.
#[allow(clippy::too_many_arguments)]
pub fn update_knowledge_concept(
    store: &SqliteStore,
    uri_or_id: &str,
    title: Option<&str>,
    concept_kind: Option<&str>,
    summary: Option<&str>,
    why_exists: Option<Option<&str>>,
    parent_uri: Option<Option<&str>>,
    known_secrets: &[String],
) -> Result<String> {
    let mem_id = resolve_concept_memory_id(store, uri_or_id)
        .ok_or_else(|| ZenkoError::NotFound(format!("concept `{uri_or_id}` not found")))?;
    let prev = store
        .get_memory(&mem_id)?
        .ok_or_else(|| ZenkoError::NotFound(format!("concept `{uri_or_id}` not found")))?;
    let (prev_kind, prev_why, prev_parent) = parse_concept_metadata(&prev.content);
    let prev_summary = strip_concept_header(&prev.content);

    let next_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&prev.title);
    let next_kind = concept_kind
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| prev_kind.as_deref().unwrap_or("module"));
    let next_summary = summary
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&prev_summary);
    let next_why: Option<&str> = match why_exists {
        Some(opt) => opt.map(str::trim).filter(|s| !s.is_empty()),
        None => prev_why.as_deref(),
    };
    let next_parent: Option<&str> = match parent_uri {
        Some(opt) => opt.map(str::trim).filter(|s| !s.is_empty()),
        None => prev_parent.as_deref(),
    };

    let body = render_concept_body(next_kind, next_why, next_parent, next_summary);
    store.update_memory_with_secrets(
        &prev.id,
        Some(next_title),
        Some(&body),
        None,
        None,
        None,
        known_secrets,
    )?;

    let uri = format!("{CONTEXT_URI_SCHEME}memories/{}", prev.id);
    if let Some(old_p) = prev_parent.as_deref()
        && next_parent != Some(old_p)
    {
        let _ = store.delete_context_relation(&uri, old_p, Some(ContextRelationKind::AppliesTo));
    }
    if let Some(new_p) = next_parent
        && prev_parent.as_deref() != Some(new_p)
    {
        let _ = store.upsert_context_relation(
            &uri,
            new_p,
            ContextRelationKind::AppliesTo,
            "Parent concept hierarchy",
            Some(1.0),
        );
    }
    let _ = store.invalidate_context_uri_caches(&uri);
    Ok(uri)
}

/// Deletes a concept cleanly with full graph/alias/telemetry cascade cleanup via `delete_memory`.
pub fn delete_knowledge_concept(store: &SqliteStore, uri_or_id: &str) -> Result<bool> {
    let Some(mem_id) = resolve_concept_memory_id(store, uri_or_id) else {
        return Ok(false);
    };
    store.delete_memory(&mem_id)
}

/// Merges `source_uri` into `target_uri`: combines non-duplicate summary text into target,
/// repoints all incoming/outgoing `context_relations` + registers a rename-proof alias, and
/// removes the merged source entry without leaving orphan edges.
pub fn merge_knowledge_concepts(
    store: &SqliteStore,
    source_uri_or_id: &str,
    target_uri_or_id: &str,
    known_secrets: &[String],
) -> Result<(String, usize)> {
    let src_id = resolve_concept_memory_id(store, source_uri_or_id)
        .ok_or_else(|| ZenkoError::NotFound(format!("source concept `{source_uri_or_id}` not found")))?;
    let dst_id = resolve_concept_memory_id(store, target_uri_or_id)
        .ok_or_else(|| ZenkoError::NotFound(format!("target concept `{target_uri_or_id}` not found")))?;
    if src_id == dst_id {
        return Err(ZenkoError::Tool(
            "cannot merge a concept into itself".into(),
        ));
    }
    let src = store
        .get_memory(&src_id)?
        .ok_or_else(|| ZenkoError::NotFound(format!("source concept `{source_uri_or_id}` not found")))?;
    let dst = store
        .get_memory(&dst_id)?
        .ok_or_else(|| ZenkoError::NotFound(format!("target concept `{target_uri_or_id}` not found")))?;

    let (src_kind, src_why, _) = parse_concept_metadata(&src.content);
    let (dst_kind, dst_why, dst_parent) = parse_concept_metadata(&dst.content);
    let src_body = strip_concept_header(&src.content);
    let dst_body = strip_concept_header(&dst.content);

    let merged_summary = match (dst_body.is_empty(), src_body.is_empty()) {
        (false, false)
            if !dst_body
                .to_ascii_lowercase()
                .contains(&src_body.to_ascii_lowercase()) =>
        {
            format!("{dst_body}\n\nMerged from `{}`:\n{src_body}", src.title)
        }
        (true, false) => src_body,
        _ => dst_body,
    };
    let merged_kind = dst_kind
        .or(src_kind)
        .unwrap_or_else(|| "module".to_string());
    let merged_why = dst_why.or(src_why);
    let body = render_concept_body(
        &merged_kind,
        merged_why.as_deref(),
        dst_parent.as_deref(),
        &merged_summary,
    );
    store.update_memory_with_secrets(
        &dst.id,
        None,
        Some(&body),
        None,
        None,
        None,
        known_secrets,
    )?;

    let src_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", src.id);
    let dst_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", dst.id);
    let moved_edges = store.repoint_context_uri(&src_uri, &dst_uri, "Merged knowledge concepts")?;
    let _ = store.delete_memory(&src.id)?;
    // Re-register alias after `delete_memory` cascade purge so historical refs resolve to target
    let _ = store.upsert_context_alias(&src_uri, &dst_uri, "Merged knowledge concepts");
    Ok((dst_uri, moved_edges))
}

/// Renders a Graphify-style `GRAPH_REPORT.md` briefing (Communities, God Nodes, Surprising Bridges).
pub fn render_graph_report_markdown(snapshot: &KnowledgeGraphSnapshot) -> String {
    let mut out = format!(
        "# Zenko Unified Knowledge Graph Report\n\nNodes: **{}** | Edges: **{}** (EXTRACTED: {}, INFERRED: {}, AMBIGUOUS: {}) | Communities: **{}** | Orphans: **{}**\n",
        snapshot.node_count,
        snapshot.edge_count,
        snapshot.extracted_edges,
        snapshot.inferred_edges,
        snapshot.ambiguous_edges,
        snapshot.community_count,
        snapshot.orphan_count,
    );

    let active_doms: Vec<String> = snapshot
        .domains
        .iter()
        .filter(|d| d.count > 0)
        .map(|d| format!("{}: {}", d.label, d.count))
        .collect();
    if !active_doms.is_empty() {
        out.push_str(&format!("Domains: {}\n", active_doms.join(" · ")));
    }

    if !snapshot.god_nodes.is_empty() {
        out.push_str("\n## God Nodes (Structural Hubs)\n");
        for uri in &snapshot.god_nodes {
            if let Some(n) = snapshot.nodes.iter().find(|n| &n.id == uri) {
                out.push_str(&format!(
                    "- **{}** (`{}`) [{}] — degree={} (in:{} out:{}) · utility={:.2}x · community #{}\n",
                    n.label,
                    n.id,
                    n.domain.as_str(),
                    n.degree,
                    n.in_degree,
                    n.out_degree,
                    n.utility_score,
                    n.community_id
                ));
            }
        }
    }

    if !snapshot.communities.is_empty() {
        out.push_str("\n## Modularity Communities\n");
        for c in snapshot.communities.iter().take(12) {
            out.push_str(&format!(
                "- **#{} {}** — {} nodes, {} internal edges, cohesion={:.2}\n",
                c.id, c.label, c.node_count, c.internal_edges, c.cohesion
            ));
        }
    }

    if !snapshot.surprising_bridges.is_empty() {
        out.push_str("\n## Surprising Cross-Domain & Cross-Community Connections\n");
        for br in snapshot.surprising_bridges.iter().take(10) {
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
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{BrainPageCategory, BrainPageStatus, new_id};

    #[test]
    fn builds_unified_graph_with_communities_god_nodes_surprising_bridges_and_shortest_path() {
        let root = std::env::temp_dir().join(format!("zenko_kg_test_{}", new_id()));
        let data = root.join("data");
        let ws = root.join("ws");
        let hub = root.join("hub");
        std::fs::create_dir_all(&data).expect("data");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&hub).expect("hub");

        let store = SqliteStore::open(data.join("zenko.db")).expect("db");
        let snapshots = SnapshotManager::new(&data, &ws).with_hub_dir(&hub);
        snapshots.ensure_defaults().expect("defaults");

        // Create a Project Brain ADR and two MegaMemory-style linked concepts
        let bp = crate::brain::create_brain_page_scoped(
            &ws,
            &hub,
            BrainScope::Workspace,
            "auth-architecture",
            "Auth Architecture",
            BrainPageCategory::Decision,
            BrainPageStatus::Active,
            &["auth".into(), "oauth".into()],
            "All API tokens verify S256 PKCE via `zenko://skills/context-navigator`.",
            "Recorded auth truth",
            "test",
            &[],
            &[],
        )
        .expect("brain page");
        let brain_uri = format!("zenko://brain/{}", bp.id);

        let c1 = upsert_knowledge_concept(
            &store,
            "global",
            "PKCE Token Validator",
            "module",
            "Validates OAuth2 S256 verifier signatures cleanly.",
            Some("Prevents code interception attacks."),
            Some(&brain_uri),
            &[(
                "zenko://skills/context-navigator".into(),
                ContextRelationKind::Implements,
                "Uses progressive context navigator".into(),
            )],
            None,
            &[],
        )
        .expect("concept 1");

        let c2 = upsert_knowledge_concept(
            &store,
            "global",
            "Session Rotation Policy",
            "decision",
            "Rotates refresh tokens on every use.",
            Some("Limits blast radius of leaked cookies."),
            Some(&c1),
            &[],
            None,
            &[],
        )
        .expect("concept 2");

        let snap = build_unified_knowledge_graph(
            &store,
            &snapshots,
            &SkillsConfig::default(),
            KnowledgeGraphBuildOptions::default(),
        )
        .expect("build graph");

        assert!(snap.node_count >= 14, "should harvest builtin skills + brain + concepts");
        assert!(snap.extracted_edges >= 3);
        assert!(!snap.communities.is_empty());
        assert!(snap.nodes.iter().any(|n| n.id == c1 && n.domain == KnowledgeNodeDomain::Concept));
        assert!(snap.nodes.iter().any(|n| n.id == c1 && n.why_exists.is_some()));

        // Shortest path across domains: c2 -> c1 -> brain_uri
        let path = shortest_knowledge_path(&snap, &c2, &brain_uri);
        assert!(path.found, "path between concept and brain ADR must exist");
        assert!(path.hops >= 1 && path.hops <= 2);

        // Semantic query (`understand`) finds PKCE concept
        let qr = query_knowledge_graph(&snap, "PKCE verifier OAuth2", None, 8);
        assert!(qr.matches.iter().any(|m| m.id == c1));

        // Explain returns L1 body and neighbors
        let ex = explain_knowledge_node(&store, &snapshots, &SkillsConfig::default(), &snap, &c1)
            .expect("explain");
        assert!(!ex.neighbors.is_empty());

        let report = render_graph_report_markdown(&snap);
        assert!(report.contains("Modularity Communities"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn knowledge_graph_resolves_brain_wikilinks_without_brackets() {
        let root = std::env::temp_dir().join(format!("zenko_kg_wiki_{}", new_id()));
        let ws = root.join("ws");
        let data = root.join("data");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&data).expect("data");

        let store = SqliteStore::open(data.join("zenko.db")).expect("open");
        let snapshots = SnapshotManager::new(data.clone(), ws.clone());

        let _ = crate::brain::create_brain_page(
            &ws,
            "page-b",
            "Target Page B",
            BrainPageCategory::Concept,
            BrainPageStatus::Active,
            &[],
            "Target concept content.",
            "init",
            "test",
            &[],
            &[],
        )
        .expect("page b");
        let _ = crate::brain::create_brain_page(
            &ws,
            "page-a",
            "Source Page A",
            BrainPageCategory::Concept,
            BrainPageStatus::Active,
            &[],
            "See [[page-b|Page B]] for full details.",
            "init",
            "test",
            &[],
            &[],
        )
        .expect("page a");

        let snap = build_unified_knowledge_graph(
            &store,
            &snapshots,
            &SkillsConfig::default(),
            KnowledgeGraphBuildOptions {
                domains: Some(BTreeSet::from([KnowledgeNodeDomain::Brain])),
                ..KnowledgeGraphBuildOptions::default()
            },
        )
        .expect("graph");

        assert!(
            snap.edges
                .iter()
                .any(|e| e.from == "zenko://brain/page-a" && e.to == "zenko://brain/page-b"),
            "expected resolved wikilink edge zenko://brain/page-a -> zenko://brain/page-b, got: {:?}",
            snap.edges
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn csr_ppr_surfaces_multihop_neighbors_and_coaccessed_pmi_discovers_edges() {
        let root = std::env::temp_dir().join(format!("zenko_kg_w3_{}", zenko_core::new_id()));
        let ws = root.join("ws");
        let data = root.join("data");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&data).expect("data");
        let store = SqliteStore::open(data.join("zenko.db")).expect("db");
        let snapshots = SnapshotManager::new(&data, &ws);

        let m_seed = store
            .add_memory("global", "project", "OAuth PKCE", "PKCE verifier flow", 1.2)
            .expect("m1");
        let m_hop1 = store
            .add_memory("global", "project", "Token Vault", "Encrypted keystore refresh", 1.1)
            .expect("m2");
        let m_co = store
            .add_memory("global", "project", "Audit Sink", "Append-only login audit", 1.0)
            .expect("m3");
        let m_noise = store
            .add_memory("global", "project", "Weather Widget", "Unrelated UI forecast", 1.0)
            .expect("m4");

        let u_seed = format!("zenko://memories/{}", m_seed.id);
        let u_hop1 = format!("zenko://memories/{}", m_hop1.id);
        let u_co = format!("zenko://memories/{}", m_co.id);
        let u_noise = format!("zenko://memories/{}", m_noise.id);

        store
            .upsert_context_relation(
                &u_seed,
                &u_hop1,
                ContextRelationKind::RelatedTo,
                "PKCE feeds encrypted token storage",
                Some(1.4),
            )
            .expect("rel");

        // Co-access (u_seed, u_co) together across 3 turns, plus 6 background turns on u_noise
        let co_set = BTreeSet::from([u_seed.clone(), u_co.clone()]);
        let noise_set = BTreeSet::from([u_noise.clone()]);
        for _ in 0..3 {
            store.record_turn_context_outcomes(&co_set, true, 0).expect("co");
        }
        for _ in 0..6 {
            store.record_turn_context_outcomes(&noise_set, true, 0).expect("noise");
        }

        let snap = build_unified_knowledge_graph(
            &store,
            &snapshots,
            &SkillsConfig::default(),
            KnowledgeGraphBuildOptions {
                include_inferred: false,
                ..KnowledgeGraphBuildOptions::default()
            },
        )
        .expect("snap");

        // 1. CoAccessed PMI edge must be organically discovered & fused into snapshot!
        assert!(
            snap.edges.iter().any(|e| e.kind == "co_accessed"
                && ((e.from == u_seed && e.to == u_co) || (e.from == u_co && e.to == u_seed))),
            "expected organic co_accessed PMI edge between {u_seed} and {u_co}, got: {:?}",
            snap.edges
        );

        // 2. CSR compact binary roundtrip preserves exact topology & PPR scores
        let csr = CsrKnowledgeGraph::from_snapshot(&snap);
        let encoded = csr.to_compact_bytes();
        let decoded = CsrKnowledgeGraph::from_compact_bytes(&encoded).expect("decode ZCSR");
        assert_eq!(csr.node_ids, decoded.node_ids);
        assert_eq!(csr.row_ptr, decoded.row_ptr);
        assert_eq!(csr.col_idx, decoded.col_idx);

        // 3. Querying for "PKCE" surfaces both direct hit AND connected neighbors via Lazy-Retention PPR!
        let q = query_knowledge_graph(&snap, "PKCE", None, 6);
        let ids: Vec<&str> = q.matches.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains(&u_seed.as_str()), "seed must match: {ids:?}");
        assert!(
            ids.contains(&u_hop1.as_str()) || ids.contains(&u_co.as_str()),
            "PPR must surface graph-connected neighbors of PKCE: {ids:?}"
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn phase1_data_integrity_cascade_purge_concept_crud_multi_edge_and_workflow_isolation() {
        let root = std::env::temp_dir().join(format!("zenko_phase1_{}", zenko_core::new_id()));
        let data = root.join("data");
        let ws = root.join("ws");
        std::fs::create_dir_all(&data).expect("mkdir data");
        std::fs::create_dir_all(&ws).expect("mkdir ws");
        let store = SqliteStore::open(data.join("test.db")).expect("open");
        let snapshots = SnapshotManager::new(&data, &ws);
        let scope = project_scope_for_workspace(&ws);

        // 1. Wave 4 `extend_memory` writes canonical `zenko://memories/<id>` (NOT `memories/entry/<id>`)
        //    and `propagate_supersession_staleness` traverses `Extends`!
        let base = store
            .upsert_memory_dedup_with_secrets(
                &scope,
                "fact",
                "Base Auth Rule",
                "Uses Ed25519 tokens.",
                1.2,
                None,
                None,
                false,
                &[],
            )
            .expect("base")
            .entry;
        let ext = store
            .extend_memory(&base.id, Some("Auth Extension"), "Rotate every 30d.", 1.1, &[])
            .expect("extend");
        let base_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", base.id);
        let ext_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", ext.id);
        let ext_rels = store
            .list_context_relations_for_uri(&base_uri, 10)
            .expect("ext rels");
        assert!(
            ext_rels
                .iter()
                .any(|r| r.from_uri == ext_uri && r.to_uri == base_uri && r.kind == ContextRelationKind::Extends),
            "Extends must use canonical zenko://memories/<id>: {ext_rels:?}"
        );
        let stale_count = store
            .propagate_supersession_staleness(&base_uri, 2)
            .expect("staleness");
        assert_eq!(stale_count, 1, "Extends dependent must be flagged stale");

        // 2. Concept in-place upsert/update/merge/delete + multi-edge preservation + PMI unlink
        let parent_a = upsert_knowledge_concept(
            &store,
            &scope,
            "Gateway Layer",
            "module",
            "Handles ingress.",
            Some("Central boundary"),
            None,
            &[],
            None,
            &[],
        )
        .expect("parent_a");
        let parent_b = upsert_knowledge_concept(
            &store,
            &scope,
            "Runtime Kernel",
            "module",
            "Core turn engine.",
            None,
            None,
            &[],
            None,
            &[],
        )
        .expect("parent_b");
        let c1 = upsert_knowledge_concept(
            &store,
            &scope,
            "Token Verifier",
            "component",
            "Validates JWT.",
            Some("Security"),
            Some(&parent_a),
            &[],
            None,
            &[],
        )
        .expect("c1");
        // Re-upserting same title updates in place (no duplicate header lines!) and swaps parent edge
        let c1_re = upsert_knowledge_concept(
            &store,
            &scope,
            "Token Verifier",
            "pattern",
            "Validates Ed25519.",
            Some("Zero-RSA security"),
            Some(&parent_b),
            &[],
            None,
            &[],
        )
        .expect("c1_re");
        assert_eq!(c1, c1_re);
        let c1_id = c1.strip_prefix("zenko://memories/").expect("mem id");
        let c1_entry = store.get_memory(c1_id).expect("get").expect("some");
        assert_eq!(
            c1_entry.content.matches("concept_kind:").count(),
            1,
            "must replace structured header cleanly: {}",
            c1_entry.content
        );
        assert_eq!(parse_concept_metadata(&c1_entry.content).0.as_deref(), Some("pattern"));
        assert_eq!(
            parse_concept_metadata(&c1_entry.content).2.as_deref(),
            Some(parent_b.as_str())
        );

        // Two distinct typed relations between same pair must BOTH survive in graph snapshot!
        store
            .upsert_context_relation(&c1, &parent_a, ContextRelationKind::Implements, "impl", Some(1.0))
            .expect("impl");
        store
            .upsert_context_relation(&c1, &parent_a, ContextRelationKind::Cites, "cites", Some(0.9))
            .expect("cites");

        // Also seed 110 noisy session provenance edges: structural edges must NOT be evicted!
        for i in 0..110 {
            let _ = store.upsert_context_relation(
                &c1,
                &format!("zenko://sessions/noisy_{i}"),
                ContextRelationKind::DerivedFrom,
                "session chatter",
                Some(0.8),
            );
        }

        let snap = build_unified_knowledge_graph(
            &store,
            &snapshots,
            &SkillsConfig::default(),
            KnowledgeGraphBuildOptions {
                include_inferred: false,
                ..KnowledgeGraphBuildOptions::default()
            },
        )
        .expect("snap");
        assert!(
            snap.edges
                .iter()
                .any(|e| e.from == c1 && e.to == parent_a && e.kind == "implements")
                && snap
                    .edges
                    .iter()
                    .any(|e| e.from == c1 && e.to == parent_a && e.kind == "cites"),
            "both typed multi-edges must survive alongside >100 session edges"
        );

        // Deleting a `co_accessed` PMI pair must NOT touch persisted `related_to` edges
        store
            .upsert_context_relation(&parent_a, &parent_b, ContextRelationKind::RelatedTo, "keep", Some(0.8))
            .expect("rel");
        let pair = BTreeSet::from([parent_a.clone(), parent_b.clone()]);
        store.record_turn_context_outcomes(&pair, true, 0).expect("co");
        assert!(
            store
                .delete_context_coaccess_pair(&parent_a, &parent_b)
                .expect("del pmi")
        );
        assert!(
            store
                .list_context_relations_for_uri(&parent_a, 20)
                .expect("rels")
                .iter()
                .any(|r| r.to_uri == parent_b && r.kind == ContextRelationKind::RelatedTo),
            "deleting co_accessed must leave related_to intact"
        );

        // Merge concept `c1` into `parent_b`, then delete `parent_a` and verify cascade purge
        let (merged_target, _moved) =
            merge_knowledge_concepts(&store, &c1, &parent_b, &[]).expect("merge");
        assert_eq!(merged_target, parent_b);
        assert!(store.get_memory(c1_id).expect("get").is_none());
        assert_eq!(
            store.resolve_context_alias(&c1).expect("alias"),
            parent_b,
            "merged source URI must alias to target"
        );
        assert!(delete_knowledge_concept(&store, &parent_a).expect("delete parent_a"));
        assert!(
            store
                .list_context_relations_for_uri(&parent_a, 10)
                .expect("after purge")
                .is_empty(),
            "cascade purge must remove all touching relations"
        );

        // 3. Workflow stage sessions must be excluded from user root chats & Dream scans
        let wf_sess = store
            .create_workflow_stage_session(
                "Workflow `demo` · step1",
                None,
                &ws.display().to_string(),
                zenko_core::PermissionMode::Autonomous,
            )
            .expect("wf sess");
        assert!(
            store
                .list_root_sessions(50)
                .expect("roots")
                .iter()
                .all(|s| s.id != wf_sess.id),
            "workflow session must not appear in user root chat list"
        );
        assert!(
            store
                .list_sessions_for_dream(None, 0, 50)
                .expect("dream")
                .iter()
                .all(|s| s.id != wf_sess.id),
            "workflow session must not be scanned by Dream"
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn phase4_graph_covers_host_apps_dirs_workflow_skills_brain_affects_and_shared_research_sources() {
        let root = std::env::temp_dir().join(format!("zenko_kg_p4_{}", zenko_core::new_id()));
        let ws = root.join("ws");
        let data = root.join("data");
        std::fs::create_dir_all(&ws).expect("mkdir ws");
        std::fs::create_dir_all(&data).expect("mkdir data");
        let store = SqliteStore::open(data.join("zenko.db")).expect("open");
        let snaps = SnapshotManager::new(&data, &ws);
        let skills_cfg = SkillsConfig::default();

        // 1. Host app + dir + pattern with structural `applies_to` links
        store
            .replace_probed_host_apps(&[zenko_core::HostApp {
                id: "zuno".into(),
                name: "Zuno Player".into(),
                category: zenko_core::HostAppCategory::Music,
                exec_argv: vec!["/usr/local/bin/zuno".into()],
                mime_types: Vec::new(),
                description: "Offline player".into(),
                keywords: vec!["music".into()],
                companion_clis: vec!["zuno-ctl".into()],
                is_gui: true,
                is_default: false,
                pinned: true,
                source: "xdg".into(),
                use_count: 3,
                verified: true,
                verified_at: Utc::now(),
            }])
            .expect("host app");
        store
            .upsert_host_dir(&zenko_core::HostDirBookmark {
                alias: "tracks".into(),
                path: ws.display().to_string(),
                category: "music".into(),
                tags: vec!["audio".into()],
                trust_tier: zenko_core::HostDirTrustTier::ReadWrite,
                source: zenko_core::HostDirSource::User,
                description: "Tracks dir".into(),
                use_count: 1,
                exists: true,
                verified_at: Utc::now(),
            })
            .expect("host dir");
        store
            .record_host_app_pattern(
                "play-tracks",
                "Play Tracks",
                "audio",
                "zuno",
                Some("tracks"),
                &["/usr/local/bin/zuno".into()],
                "Launch and play",
                true,
                true,
            )
            .expect("host pattern");

        // 2. Workflow with `stage.skill_slug` pointing to a built-in skill
        let wf_skill = crate::builtin_skills::builtin_skills()
            .into_iter()
            .next()
            .expect("builtin")
            .slug;
        let wf = zenko_core::WorkflowSpec {
            slug: "skill-wired-wf".into(),
            stable_id: None,
            name: "Skill Wired WF".into(),
            description: "Uses stage skill".into(),
            triggers: vec!["wired wf".into()],
            status: zenko_core::WorkflowStatus::Active,
            source: zenko_core::WorkflowSource::Global,
            author: zenko_core::SkillAuthor::User,
            auto_checkpoint: false,
            rollback_on_failure: false,
            stages: vec![zenko_core::WorkflowStage {
                id: "exec".into(),
                title: "Exec".into(),
                kind: zenko_core::WorkflowStageKind::AgentLoop,
                depends_on: Vec::new(),
                command: Vec::new(),
                parallel_commands: Vec::new(),
                prompt: Some("Execute".into()),
                skill_slug: Some(wf_skill.clone()),
                allowed_tools: Vec::new(),
                max_iterations: Some(3),
                model_tier: None,
                on_fail_stage: None,
                max_retries: 0,
            }],
            updated_at: None,
        };
        crate::workflows::save_workflow(&data, &ws, wf, false, &[]).expect("save wf");

        // 3. Project Brain page with `timeline.affects` pointing to another page
        crate::brain::create_brain_page_scoped(
            &ws,
            &snaps.hub_dir(),
            BrainScope::Workspace,
            "auth-service",
            "Auth Service",
            zenko_core::BrainPageCategory::Concept,
            zenko_core::BrainPageStatus::Active,
            &["auth".into()],
            "Handles JWT tokens.",
            "Created auth service",
            "test",
            &[],
            &[],
        )
        .expect("page a");
        crate::brain::create_brain_page_scoped(
            &ws,
            &snaps.hub_dir(),
            BrainScope::Workspace,
            "api-gateway",
            "API Gateway",
            zenko_core::BrainPageCategory::Decision,
            zenko_core::BrainPageStatus::Active,
            &["api".into()],
            "Routes external traffic.",
            "Updated gateway policy",
            "test",
            &["auth-service".into()],
            &[],
        )
        .expect("page b");

        // 4. Two Research Vault topics sharing one canonical source URL
        let shared_source = zenko_core::ResearchSourceInput {
            url: "https://docs.example.org/shared-paper".into(),
            title: Some("Shared Paper".into()),
            source_tier: None,
            role: zenko_core::ResearchSourceRole::Primary,
            pinned: false,
            etag: None,
            last_modified: None,
            content_sha256: None,
            http_status: Some(200),
            engine_consensus: None,
            text_density: None,
            chunks: Vec::new(),
        };
        store
            .upsert_research_topic(
                &zenko_core::ResearchTopicUpsertInput {
                    slug: Some("topic-alpha".into()),
                    title: "Topic Alpha".into(),
                    category: Some("ai".into()),
                    volatility: Some(zenko_core::ResearchVolatility::Evergreen),
                    summary: "Alpha summary".into(),
                    claims: Vec::new(),
                    tags: Vec::new(),
                    sources: vec![shared_source.clone()],
                    pinned: Some(false),
                    trigger: Some("test".into()),
                    delta_summary: None,
                    supersede_claim_ids: Vec::new(),
                },
                &[],
            )
            .expect("t1");
        store
            .upsert_research_topic(
                &zenko_core::ResearchTopicUpsertInput {
                    slug: Some("topic-beta".into()),
                    title: "Topic Beta".into(),
                    category: Some("ai".into()),
                    volatility: Some(zenko_core::ResearchVolatility::Evergreen),
                    summary: "Beta summary".into(),
                    claims: Vec::new(),
                    tags: Vec::new(),
                    sources: vec![shared_source],
                    pinned: Some(false),
                    trigger: Some("test".into()),
                    delta_summary: None,
                    supersede_claim_ids: Vec::new(),
                },
                &[],
            )
            .expect("t2");

        let kg = build_unified_knowledge_graph(
            &store,
            &snaps,
            &skills_cfg,
            KnowledgeGraphBuildOptions {
                include_inferred: false,
                include_orphans: true,
                ..KnowledgeGraphBuildOptions::default()
            },
        )
        .expect("build kg");

        assert!(kg.nodes.iter().any(|n| n.id == "zenko://host/apps/zuno"));
        assert!(kg.nodes.iter().any(|n| n.id == "zenko://host/dirs/tracks"));
        assert!(kg.edges.iter().any(|e| {
            e.from == "zenko://host/patterns/play-tracks"
                && e.to == "zenko://host/apps/zuno"
                && e.kind == "applies_to"
        }));
        assert!(kg.edges.iter().any(|e| {
            e.from == "zenko://host/patterns/play-tracks"
                && e.to == "zenko://host/dirs/tracks"
                && e.kind == "applies_to"
        }));
        assert!(kg.edges.iter().any(|e| {
            e.from == "zenko://workflows/skill-wired-wf"
                && e.to == format!("zenko://skills/{wf_skill}")
                && e.kind == "implements"
        }));
        assert!(kg.edges.iter().any(|e| {
            e.from == "zenko://brain/api-gateway"
                && e.to == "zenko://brain/auth-service"
                && e.kind == "applies_to"
        }));
        assert!(kg.edges.iter().any(|e| {
            ((e.from == "zenko://research/topic-alpha" && e.to == "zenko://research/topic-beta")
                || (e.from == "zenko://research/topic-beta"
                    && e.to == "zenko://research/topic-alpha"))
                && e.kind == "related_to"
        }));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn indexed_query_matches_unindexed_query_and_integer_bfs_finds_path() {
        let root = std::env::temp_dir().join(format!("zenko_kg_idx_{}", zenko_core::new_id()));
        let ws = root.join("ws");
        let data = root.join("data");
        std::fs::create_dir_all(&ws).expect("ws");
        std::fs::create_dir_all(&data).expect("data");
        let store = SqliteStore::open(data.join("zenko.db")).expect("open db");
        let snaps = SnapshotManager::new(&data, &ws);
        let skills_cfg = SkillsConfig::default();

        let m1 = store
            .upsert_memory_dedup_with_secrets(
                "fact",
                "Database connection pool limit v1",
                "Production database max_connections is 16.",
                "global",
                0.8,
                None,
                None,
                false,
                &[],
            )
            .expect("m1");
        let m2 = store
            .upsert_memory_dedup_with_secrets(
                "fact",
                "Database connection pool limit v2",
                "Production database max_connections raised to 64.",
                "global",
                0.9,
                None,
                None,
                false,
                &[],
            )
            .expect("m2");
        store
            .upsert_context_relation(
                &format!("zenko://memories/{}", m2.entry.id),
                &format!("zenko://memories/{}", m1.entry.id),
                ContextRelationKind::Supersedes,
                "v2 supersedes v1",
                Some(0.99),
            )
            .expect("link");

        let kg = build_unified_knowledge_graph(
            &store,
            &snaps,
            &skills_cfg,
            KnowledgeGraphBuildOptions {
                include_inferred: false,
                include_orphans: true,
                ..KnowledgeGraphBuildOptions::default()
            },
        )
        .expect("build kg");

        let index = KnowledgeGraphSearchIndex::build(&kg);
        let csr = CsrKnowledgeGraph::from_snapshot(&kg);
        let q_direct = query_knowledge_graph(&kg, "database pool", None, 10);
        let q_indexed = query_knowledge_graph_indexed(&kg, &csr, &index, "database pool", None, 10);
        assert_eq!(q_direct.total_matches, q_indexed.total_matches);
        assert_eq!(
            q_direct.matches.iter().map(|n| &n.id).collect::<Vec<_>>(),
            q_indexed.matches.iter().map(|n| &n.id).collect::<Vec<_>>()
        );

        let path = shortest_knowledge_path(
            &kg,
            &format!("zenko://memories/{}", m2.entry.id),
            &format!("zenko://memories/{}", m1.entry.id),
        );
        assert!(path.found);
        assert_eq!(path.hops, 1);

        let _ = std::fs::remove_dir_all(root);
    }
}
