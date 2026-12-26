//! Pure-Rust `VF2` Typed Subgraph Motif Isomorphism Matcher
//! (100% pure Rust, zero external crates, zero regex, zero production `.unwrap()`).
//!
//! Matches arbitrary structural motifs over Zenko's live [`KnowledgeGraphSnapshot`] with:
//! - Named vertex variables (`?svc`, `?core`, `?doc`)
//! - Vertex predicates: `domain`, `tag=...`, `title=...`, `god=true`, `min_degree>=N`
//! - Positive directed (`-[kind]->`, `-[*]->`) & undirected (`-[kind]<->`) edge constraints
//! - **Forbidden (negative) edge constraints** (`-![kind]->`, `-![*]->`) for architectural
//!   invariant & security-gap auditing (e.g., *"find code subsystems depending on storage without
//!   a linked Brain ADR or audit concept"*).

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use zenko_core::{
    KnowledgeGraphEdge, KnowledgeGraphNode, KnowledgeGraphSnapshot, KnowledgeNodeDomain,
    MOTIF_MAX_MATCHES, MOTIF_MAX_STATES, Result, ZenkoError,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotifNode {
    pub var: String,
    pub domain: Option<KnowledgeNodeDomain>,
    pub tag: Option<String>,
    pub title_contains: Option<String>,
    pub require_god: Option<bool>,
    pub min_degree: Option<usize>,
}

impl MotifNode {
    pub fn any(var: impl Into<String>) -> Self {
        Self {
            var: var.into(),
            domain: None,
            tag: None,
            title_contains: None,
            require_god: None,
            min_degree: None,
        }
    }

    pub fn matches(&self, node: &KnowledgeGraphNode) -> bool {
        if let Some(d) = self.domain
            && node.domain != d
        {
            return false;
        }
        if let Some(ref req_tag) = self.tag {
            let low = req_tag.to_ascii_lowercase();
            let hit = node.tags.iter().any(|t| t.to_ascii_lowercase() == low)
                || node.subtype.eq_ignore_ascii_case(&low);
            if !hit {
                return false;
            }
        }
        if let Some(ref needle) = self.title_contains {
            let nlow = needle.to_ascii_lowercase();
            if !node.label.to_ascii_lowercase().contains(&nlow)
                && !node.id.to_ascii_lowercase().contains(&nlow)
            {
                return false;
            }
        }
        if let Some(g) = self.require_god
            && node.is_god_node != g
        {
            return false;
        }
        if let Some(min_d) = self.min_degree
            && node.degree < min_d
        {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotifEdge {
    pub from: String,
    pub to: String,
    /// `None` matches any edge kind (`*`).
    pub kind: Option<String>,
    pub directed: bool,
    pub negated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MotifPattern {
    pub nodes: Vec<MotifNode>,
    pub edges: Vec<MotifEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MotifMatch {
    /// Deterministic injective mapping `pattern_var -> node URI`.
    pub bindings: BTreeMap<String, String>,
    pub witness_edges: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MotifSearchReport {
    pub matches: Vec<MotifMatch>,
    pub states_visited: usize,
    pub truncated: bool,
    pub rendered: String,
}

fn parse_domain_alias(raw: &str) -> Option<KnowledgeNodeDomain> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "skill" | "skills" => Some(KnowledgeNodeDomain::Skill),
        "memory" | "memories" => Some(KnowledgeNodeDomain::Memory),
        "concept" | "concepts" => Some(KnowledgeNodeDomain::Concept),
        "brain" | "brain_page" | "adr" => Some(KnowledgeNodeDomain::Brain),
        "wiki" => Some(KnowledgeNodeDomain::Wiki),
        "workflow" | "workflows" => Some(KnowledgeNodeDomain::Workflow),
        "research" | "dossier" => Some(KnowledgeNodeDomain::Research),
        "knowledge" | "okf" => Some(KnowledgeNodeDomain::Knowledge),
        "resource" | "resources" => Some(KnowledgeNodeDomain::Resource),
        "session" | "sessions" => Some(KnowledgeNodeDomain::Session),
        "host" => Some(KnowledgeNodeDomain::Host),
        "code" | "code_subsystem" | "subsystem" | "module" => {
            Some(KnowledgeNodeDomain::CodeSubsystem)
        }
        _ => None,
    }
}

fn parse_vertex_spec(raw: &str) -> Result<MotifNode> {
    let inner = raw
        .trim()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .ok_or_else(|| ZenkoError::Tool(format!("motif vertex must be parenthesized: `{raw}`")))?
        .trim();
    if inner.is_empty() {
        return Err(ZenkoError::Tool("empty motif vertex `()`".into()));
    }

    let (head, attr_str) = match inner.find('[') {
        Some(open) => {
            let close = inner.rfind(']').ok_or_else(|| {
                ZenkoError::Tool(format!("unclosed `[` in motif vertex: `{raw}`"))
            })?;
            (&inner[..open], Some(&inner[open + 1..close]))
        }
        None => (inner, None),
    };

    let (var_part, domain_part) = match head.split_once(':') {
        Some((v, d)) => (v.trim(), Some(d.trim())),
        None => (head.trim(), None),
    };
    let var = var_part.trim_start_matches('?').trim().to_string();
    if var.is_empty() {
        return Err(ZenkoError::Tool(format!(
            "motif vertex missing variable name: `{raw}`"
        )));
    }
    let mut node = MotifNode::any(var);
    if let Some(d_str) = domain_part
        && !d_str.is_empty()
        && d_str != "*"
    {
        node.domain = Some(parse_domain_alias(d_str).ok_or_else(|| {
            ZenkoError::Tool(format!("unknown motif node domain `{d_str}` in `{raw}`"))
        })?);
    }

    if let Some(attrs) = attr_str {
        for part in attrs.split(',') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            if let Some((k, v)) = p.split_once(">=") {
                if matches!(k.trim().to_ascii_lowercase().as_str(), "degree" | "min_degree") {
                    node.min_degree = v.trim().parse::<usize>().ok();
                }
                continue;
            }
            if let Some((k, v)) = p.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().trim_matches(|c| matches!(c, '"' | '\'')).to_string();
                match key.as_str() {
                    "tag" => node.tag = Some(val),
                    "title" | "label" | "name" => node.title_contains = Some(val),
                    "god" | "god_node" => node.require_god = Some(val.eq_ignore_ascii_case("true")),
                    "degree" | "min_degree" => node.min_degree = val.parse::<usize>().ok(),
                    _ => {}
                }
            }
        }
    }
    Ok(node)
}

fn parse_edge_connector(raw: &str) -> Result<(Option<String>, bool, bool)> {
    let trimmed = raw.trim();
    let (negated, rest) = match trimmed.strip_prefix("-!") {
        Some(r) => (true, r),
        None => (
            false,
            trimmed.strip_prefix('-').ok_or_else(|| {
                ZenkoError::Tool(format!("invalid motif edge connector `{trimmed}`"))
            })?,
        ),
    };
    let open = rest
        .find('[')
        .ok_or_else(|| ZenkoError::Tool(format!("motif edge missing `[`: `{trimmed}`")))?;
    let close = rest
        .find(']')
        .ok_or_else(|| ZenkoError::Tool(format!("motif edge missing `]`: `{trimmed}`")))?;
    let kind_raw = rest[open + 1..close].trim();
    let kind = match kind_raw.is_empty() || kind_raw == "*" {
        true => None,
        false => Some(kind_raw.to_ascii_lowercase()),
    };
    let tail = rest[close + 1..].trim();
    let directed = match tail {
        "->" => true,
        "<->" | "-" => false,
        _ => {
            return Err(ZenkoError::Tool(format!(
                "invalid motif edge arrow `{tail}` in `{trimmed}` (expected `->` or `<->`)"
            )));
        }
    };
    Ok((kind, directed, negated))
}

fn parse_motif_chain(clause: &str) -> Result<(Vec<MotifNode>, Vec<MotifEdge>)> {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let bytes = clause.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        // Parse `(...)` vertex
        if bytes[i] != b'(' {
            return Err(ZenkoError::Tool(format!(
                "expected `(` for motif vertex near `{}`",
                &clause[i..]
            )));
        }
        let v_start = i;
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        let vertex = parse_vertex_spec(&clause[v_start..i])?;
        nodes.push(vertex);

        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        // Parse edge connector until next `(`
        let e_start = i;
        while i < bytes.len() && bytes[i] != b'(' {
            i += 1;
        }
        let (kind, directed, negated) = parse_edge_connector(&clause[e_start..i])?;
        if i >= bytes.len() {
            return Err(ZenkoError::Tool(format!(
                "dangling motif edge without target vertex in `{clause}`"
            )));
        }
        // Peek/parse target vertex on next iteration by saving edge spec with placeholder `to`
        let from_var = nodes.last().map(|n| n.var.clone()).unwrap_or_default();
        edges.push(MotifEdge {
            from: from_var,
            to: String::new(),
            kind,
            directed,
            negated,
        });
    }

    // Bind each edge's `to` to the immediately following vertex in the chain.
    for (idx, edge) in edges.iter_mut().enumerate() {
        let Some(target) = nodes.get(idx + 1) else {
            return Err(ZenkoError::Tool(format!(
                "motif chain edge missing target vertex in `{clause}`"
            )));
        };
        edge.to = target.var.clone();
    }

    Ok((nodes, edges))
}

impl MotifPattern {
    /// Parses a structural motif DSL string such as:
    /// `"(?svc:code) -[depends_on]-> (?core:code) -![cites]-> (?doc:brain)"`
    pub fn parse_dsl(input: &str) -> Result<Self> {
        let mut nodes_map: BTreeMap<String, MotifNode> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut edges: Vec<MotifEdge> = Vec::new();

        for clause in input.split(';') {
            let trimmed = clause.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (c_nodes, c_edges) = parse_motif_chain(trimmed)?;
            for mn in c_nodes {
                match nodes_map.get_mut(&mn.var) {
                    Some(existing) => {
                        if mn.domain.is_some() {
                            existing.domain = mn.domain;
                        }
                        if mn.tag.is_some() {
                            existing.tag = mn.tag;
                        }
                        if mn.title_contains.is_some() {
                            existing.title_contains = mn.title_contains;
                        }
                        if mn.require_god.is_some() {
                            existing.require_god = mn.require_god;
                        }
                        if mn.min_degree.is_some() {
                            existing.min_degree = mn.min_degree;
                        }
                    }
                    None => {
                        order.push(mn.var.clone());
                        nodes_map.insert(mn.var.clone(), mn);
                    }
                }
            }
            edges.extend(c_edges);
        }

        if order.is_empty() {
            return Err(ZenkoError::Tool(
                "motif DSL must specify at least one vertex `(?var)`".into(),
            ));
        }
        let nodes = order
            .into_iter()
            .filter_map(|k| nodes_map.remove(&k))
            .collect();
        Ok(Self { nodes, edges })
    }
}

#[derive(Debug, Clone)]
struct IndexedEdge {
    u: usize,
    v: usize,
    kind: Option<String>,
    directed: bool,
    negated: bool,
}

struct Vf2State<'a> {
    pattern: &'a MotifPattern,
    order: &'a [usize],
    p_edges: &'a [IndexedEdge],
    candidates: &'a [Vec<usize>],
    node_ids: &'a [String],
    out_nbs: &'a [BTreeSet<usize>],
    in_nbs: &'a [BTreeSet<usize>],
    any_nbs: &'a [BTreeSet<usize>],
    edge_lookup: &'a HashMap<(usize, usize), Vec<&'a KnowledgeGraphEdge>>,
    max_matches: usize,
    states_visited: usize,
    truncated: bool,
    matches: Vec<MotifMatch>,
}

impl<'a> Vf2State<'a> {
    fn find_witness(&self, u: usize, v: usize, kind: Option<&str>, directed: bool) -> Option<String> {
        let check_dir = |a: usize, b: usize| -> Option<String> {
            self.edge_lookup.get(&(a, b))?.iter().find_map(|e| {
                let kind_ok = kind.is_none_or(|k| e.kind.eq_ignore_ascii_case(k));
                kind_ok.then(|| e.id.clone())
            })
        };
        if directed {
            check_dir(u, v)
        } else {
            check_dir(u, v).or_else(|| check_dir(v, u))
        }
    }

    fn backtrack(
        &mut self,
        depth: usize,
        assigned: &mut [Option<usize>],
        used_hosts: &mut BTreeSet<usize>,
    ) {
        if self.matches.len() >= self.max_matches {
            return;
        }
        if self.states_visited >= MOTIF_MAX_STATES {
            self.truncated = true;
            return;
        }
        self.states_visited += 1;

        if depth == self.order.len() {
            let mut witness_set: BTreeSet<String> = BTreeSet::new();
            for e in self.p_edges {
                let (Some(hu), Some(hv)) = (assigned[e.u], assigned[e.v]) else {
                    return;
                };
                let hit = self.find_witness(hu, hv, e.kind.as_deref(), e.directed);
                match (e.negated, hit) {
                    (true, Some(_)) => return,
                    (true, None) => {}
                    (false, Some(eid)) => {
                        witness_set.insert(eid);
                    }
                    (false, None) => return,
                }
            }
            let mut bindings = BTreeMap::new();
            for (i, pn) in self.pattern.nodes.iter().enumerate() {
                if let Some(h_idx) = assigned[i] {
                    bindings.insert(pn.var.clone(), self.node_ids[h_idx].clone());
                }
            }
            self.matches.push(MotifMatch {
                bindings,
                witness_edges: witness_set.into_iter().collect(),
            });
            return;
        }

        let p_var = self.order[depth];
        // Narrow candidates via already-assigned positive neighbor bindings (VF2 feasibility).
        let mut narrowed: Option<BTreeSet<usize>> = None;
        for e in self.p_edges {
            if e.negated {
                continue;
            }
            if e.u == p_var
                && let Some(hv) = assigned[e.v]
            {
                let nbs = match e.directed {
                    true => &self.in_nbs[hv],
                    false => &self.any_nbs[hv],
                };
                narrowed = Some(match narrowed {
                    Some(prev) => prev.intersection(nbs).copied().collect(),
                    None => nbs.clone(),
                });
            } else if e.v == p_var
                && let Some(hu) = assigned[e.u]
            {
                let nbs = match e.directed {
                    true => &self.out_nbs[hu],
                    false => &self.any_nbs[hu],
                };
                narrowed = Some(match narrowed {
                    Some(prev) => prev.intersection(nbs).copied().collect(),
                    None => nbs.clone(),
                });
            }
        }

        let iter_cands: Vec<usize> = match narrowed {
            Some(nset) => self.candidates[p_var]
                .iter()
                .copied()
                .filter(|id| nset.contains(id))
                .collect(),
            None => self.candidates[p_var].clone(),
        };

        for host_idx in iter_cands {
            if used_hosts.contains(&host_idx) {
                continue;
            }
            // Early feasibility check against all already-assigned endpoints (positive & negative!).
            let mut feasible = true;
            for e in self.p_edges {
                let pair = match (e.u == p_var, e.v == p_var) {
                    (true, false) => assigned[e.v].map(|hv| (host_idx, hv)),
                    (false, true) => assigned[e.u].map(|hu| (hu, host_idx)),
                    (true, true) => Some((host_idx, host_idx)),
                    (false, false) => None,
                };
                if let Some((a, b)) = pair {
                    let exists = self.find_witness(a, b, e.kind.as_deref(), e.directed).is_some();
                    if (e.negated && exists) || (!e.negated && !exists) {
                        feasible = false;
                        break;
                    }
                }
            }
            if !feasible {
                continue;
            }

            assigned[p_var] = Some(host_idx);
            used_hosts.insert(host_idx);
            self.backtrack(depth + 1, assigned, used_hosts);
            used_hosts.remove(&host_idx);
            assigned[p_var] = None;
            if self.matches.len() >= self.max_matches || self.truncated {
                return;
            }
        }
    }
}

/// Evaluates `pattern` over `snapshot` via injective VF2 subgraph isomorphism.
pub fn find_motif_matches(
    snapshot: &KnowledgeGraphSnapshot,
    pattern: &MotifPattern,
    max_matches: usize,
) -> MotifSearchReport {
    let cap = max_matches.clamp(1, MOTIF_MAX_MATCHES);
    if pattern.nodes.is_empty() || snapshot.nodes.is_empty() {
        return MotifSearchReport::default();
    }

    let var_idx: HashMap<&str, usize> = pattern
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.var.as_str(), i))
        .collect();
    let p_edges: Vec<IndexedEdge> = pattern
        .edges
        .iter()
        .filter_map(|e| {
            let &u = var_idx.get(e.from.as_str())?;
            let &v = var_idx.get(e.to.as_str())?;
            Some(IndexedEdge {
                u,
                v,
                kind: e.kind.clone(),
                directed: e.directed,
                negated: e.negated,
            })
        })
        .collect();

    let n_host = snapshot.nodes.len();
    let node_ids: Vec<String> = snapshot.nodes.iter().map(|n| n.id.clone()).collect();
    let host_idx_by_id: HashMap<&str, usize> = node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let mut out_nbs = vec![BTreeSet::new(); n_host];
    let mut in_nbs = vec![BTreeSet::new(); n_host];
    let mut any_nbs = vec![BTreeSet::new(); n_host];
    let mut edge_lookup: HashMap<(usize, usize), Vec<&KnowledgeGraphEdge>> = HashMap::new();
    for edge in &snapshot.edges {
        if let (Some(&u), Some(&v)) = (
            host_idx_by_id.get(edge.from.as_str()),
            host_idx_by_id.get(edge.to.as_str()),
        ) {
            out_nbs[u].insert(v);
            in_nbs[v].insert(u);
            any_nbs[u].insert(v);
            any_nbs[v].insert(u);
            edge_lookup.entry((u, v)).or_default().push(edge);
        }
    }

    let candidates: Vec<Vec<usize>> = pattern
        .nodes
        .iter()
        .map(|pn| {
            snapshot
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, hn)| pn.matches(hn))
                .map(|(idx, _)| idx)
                .collect()
        })
        .collect();
    if candidates.iter().any(Vec::is_empty) {
        return MotifSearchReport {
            rendered: "Motif search matched 0 subgraphs (empty vertex candidate set).".into(),
            ..MotifSearchReport::default()
        };
    }

    // MRV ordering: smallest candidate domain first, then highest positive pattern degree.
    let mut pos_deg = vec![0usize; pattern.nodes.len()];
    for e in &p_edges {
        if !e.negated {
            pos_deg[e.u] += 1;
            pos_deg[e.v] += 1;
        }
    }
    let mut order: Vec<usize> = (0..pattern.nodes.len()).collect();
    order.sort_by(|&a, &b| {
        candidates[a]
            .len()
            .cmp(&candidates[b].len())
            .then_with(|| pos_deg[b].cmp(&pos_deg[a]))
            .then_with(|| a.cmp(&b))
    });

    let mut state = Vf2State {
        pattern,
        order: &order,
        p_edges: &p_edges,
        candidates: &candidates,
        node_ids: &node_ids,
        out_nbs: &out_nbs,
        in_nbs: &in_nbs,
        any_nbs: &any_nbs,
        edge_lookup: &edge_lookup,
        max_matches: cap,
        states_visited: 0,
        truncated: false,
        matches: Vec::new(),
    };
    let mut assigned = vec![None; pattern.nodes.len()];
    let mut used_hosts = BTreeSet::new();
    state.backtrack(0, &mut assigned, &mut used_hosts);

    let mut rendered = String::new();
    let _ = writeln!(
        rendered,
        "# VF2 Motif Matches ({} match(es), {} states visited{})",
        state.matches.len(),
        state.states_visited,
        match state.truncated {
            true => ", state limit reached",
            false => "",
        }
    );
    for (idx, m) in state.matches.iter().enumerate() {
        let pairs: Vec<String> = m
            .bindings
            .iter()
            .map(|(k, v)| format!("?{k}=`{v}`"))
            .collect();
        let _ = writeln!(rendered, "{}. {}", idx + 1, pairs.join(" · "));
    }

    MotifSearchReport {
        matches: state.matches,
        states_visited: state.states_visited,
        truncated: state.truncated,
        rendered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use zenko_core::GraphEdgeConfidence;

    fn sample_snapshot() -> KnowledgeGraphSnapshot {
        let mk_node = |id: &str, label: &str, domain: KnowledgeNodeDomain, tags: &[&str]| {
            KnowledgeGraphNode {
                id: id.into(),
                label: label.into(),
                domain,
                subtype: "rust".into(),
                shape: "box".into(),
                summary_l0: label.into(),
                why_exists: None,
                parent_id: None,
                community_id: 0,
                degree: 2,
                in_degree: 1,
                out_degree: 1,
                centrality: 0.5,
                utility_score: 1.0,
                is_god_node: id == "code://storage",
                is_orphan: false,
                tags: tags.iter().map(|s| s.to_string()).collect(),
                updated_at: None,
            }
        };
        let mk_edge = |id: &str, from: &str, to: &str, kind: &str| KnowledgeGraphEdge {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            kind: kind.into(),
            confidence: GraphEdgeConfidence::Extracted,
            weight: 1.0,
            reason: "test".into(),
            is_surprising: false,
            persisted: true,
        };
        KnowledgeGraphSnapshot {
            generated_at: Utc::now(),
            node_count: 4,
            edge_count: 3,
            community_count: 1,
            orphan_count: 0,
            extracted_edges: 3,
            inferred_edges: 0,
            ambiguous_edges: 0,
            domains: Vec::new(),
            nodes: vec![
                mk_node("code://api", "api", KnowledgeNodeDomain::CodeSubsystem, &["http"]),
                mk_node("code://worker", "worker", KnowledgeNodeDomain::CodeSubsystem, &["bg"]),
                mk_node("code://storage", "storage", KnowledgeNodeDomain::CodeSubsystem, &["db"]),
                mk_node("zenko://brain/auth", "Auth Guard", KnowledgeNodeDomain::Brain, &["auth"]),
            ],
            edges: vec![
                mk_edge("e1", "code://api", "code://storage", "depends_on"),
                mk_edge("e2", "code://worker", "code://storage", "depends_on"),
                mk_edge("e3", "code://api", "zenko://brain/auth", "cites"),
            ],
            communities: Vec::new(),
            god_nodes: vec!["code://storage".into()],
            surprising_bridges: Vec::new(),
        }
    }

    #[test]
    fn vf2_motif_matcher_enforces_positive_and_forbidden_negative_edges() {
        let snap = sample_snapshot();
        // Find code subsystems depending on `storage` (god_node) that do NOT cite the Auth brain ADR!
        let pat = MotifPattern::parse_dsl(
            "(?svc:code) -[depends_on]-> (?db:code[god=true]); (?svc) -![cites]-> (?auth:brain[tag=auth])",
        )
        .expect("parse dsl");
        let rep = find_motif_matches(&snap, &pat, 10);
        assert_eq!(rep.matches.len(), 1);
        assert_eq!(
            rep.matches[0].bindings.get("svc").map(String::as_str),
            Some("code://worker")
        );
        assert_eq!(
            rep.matches[0].bindings.get("db").map(String::as_str),
            Some("code://storage")
        );
    }
}
