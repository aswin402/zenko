//! Zero-Embedding Union-Find `GlossaryGraph` for Domain Acronym & Synonym Canonicalization.
//!
//! Bridges zero-lexical-overlap domain terminology (`k8s <-> kubernetes`, org codenames,
//! `[[wikilink]]` aliases) across memory search, ranked context retrieval, and tool discovery
//! with zero neural embeddings, zero regex, zero `.unwrap()` in production, and lightweight
//! JSON persistence in SQLite `kv_state` (`glossary_graph_v1`).

use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{GLOSSARY_MAX_EXPANSIONS, GLOSSARY_MAX_LINKS, GlossaryLink, GlossaryLinkKind};

#[derive(Debug, Clone, Default)]
pub struct GlossaryGraph {
    links: Vec<GlossaryLink>,
    parent: BTreeMap<String, String>,
    related: BTreeMap<String, BTreeSet<String>>,
}

impl GlossaryGraph {
    pub fn new() -> Self {
        Self::default()
    }

    fn normalize_term(raw: &str) -> String {
        raw.trim().to_ascii_lowercase()
    }

    pub fn add_link(&mut self, source: &str, target: &str, kind: GlossaryLinkKind) -> Option<GlossaryLink> {
        let s = Self::normalize_term(source);
        let t = Self::normalize_term(target);
        if s.is_empty() || t.is_empty() || s == t {
            return None;
        }
        if let Some(existing) = self
            .links
            .iter()
            .find(|l| l.source == s && l.target == t && l.kind == kind)
        {
            return Some(existing.clone());
        }
        if self.links.len() >= GLOSSARY_MAX_LINKS {
            self.links.remove(0);
        }
        let link = GlossaryLink {
            source: s,
            target: t,
            kind,
        };
        self.links.push(link.clone());
        self.rebuild_indices();
        Some(link)
    }

    pub fn links(&self) -> Vec<GlossaryLink> {
        self.links.clone()
    }

    /// Removes all glossary edges whose source or target contains `needle` (case-insensitive)
    /// for 10-layer semantic erasure hygiene.
    pub fn remove_matching(&mut self, needle: &str) -> usize {
        let q = Self::normalize_term(needle);
        if q.is_empty() {
            return 0;
        }
        let before = self.links.len();
        self.links
            .retain(|l| !l.source.contains(&q) && !l.target.contains(&q));
        let removed = before.saturating_sub(self.links.len());
        if removed > 0 {
            self.rebuild_indices();
        }
        removed
    }

    pub fn to_json(&self) -> Option<String> {
        serde_json::to_string(&self.links).ok()
    }

    pub fn from_json(raw: &str) -> Self {
        let links = serde_json::from_str::<Vec<GlossaryLink>>(raw).unwrap_or_default();
        let mut g = Self {
            links,
            parent: BTreeMap::new(),
            related: BTreeMap::new(),
        };
        g.rebuild_indices();
        g
    }

    fn find_root_immutable(&self, term: &str) -> String {
        let mut cur = term.to_string();
        for _ in 0..32 {
            match self.parent.get(&cur) {
                Some(p) if p != &cur => cur = p.clone(),
                _ => break,
            }
        }
        cur
    }

    fn find_root_mut(&mut self, term: &str) -> String {
        let root = self.find_root_immutable(term);
        let mut cur = term.to_string();
        for _ in 0..32 {
            let next = self.parent.get(&cur).cloned();
            if let Some(p) = next
                && p != cur
            {
                self.parent.insert(cur, root.clone());
                cur = p;
                continue;
            }
            break;
        }
        root
    }

    fn union(&mut self, a: &str, b: &str) {
        self.parent
            .entry(a.to_string())
            .or_insert_with(|| a.to_string());
        self.parent
            .entry(b.to_string())
            .or_insert_with(|| b.to_string());
        let ra = self.find_root_mut(a);
        let rb = self.find_root_mut(b);
        if ra == rb {
            return;
        }
        // Deterministically elect lexicographically smallest root.
        match ra < rb {
            true => {
                self.parent.insert(rb, ra);
            }
            false => {
                self.parent.insert(ra, rb);
            }
        }
    }

    fn rebuild_indices(&mut self) {
        self.parent.clear();
        self.related.clear();
        let snapshot = self.links.clone();
        for link in snapshot {
            match link.kind {
                GlossaryLinkKind::SynonymOf => {
                    self.union(&link.source, &link.target);
                }
                GlossaryLinkKind::Defines | GlossaryLinkKind::RelatedTo => {
                    self.related
                        .entry(link.source.clone())
                        .or_default()
                        .insert(link.target.clone());
                    self.related
                        .entry(link.target)
                        .or_default()
                        .insert(link.source);
                }
            }
        }
        // Path-compress every registered node to its canonical root.
        let keys: Vec<String> = self.parent.keys().cloned().collect();
        for k in keys {
            let _ = self.find_root_mut(&k);
        }
    }

    /// Returns weighted synonym & related query expansion terms (`(term, weight)`) up to `limit`,
    /// excluding tokens already verbatim inside `query`.
    pub fn expand_query_terms(&self, query: &str, limit: usize) -> Vec<(String, f64)> {
        if self.links.is_empty() || limit == 0 {
            return Vec::new();
        }
        let cap = limit.min(GLOSSARY_MAX_EXPANSIONS);
        let query_tokens: BTreeSet<String> = query
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .map(str::trim)
            .filter(|t| t.len() >= 2)
            .map(str::to_ascii_lowercase)
            .collect();
        if query_tokens.is_empty() {
            return Vec::new();
        }

        let mut scored: BTreeMap<String, f64> = BTreeMap::new();
        for tok in &query_tokens {
            // 1. SynonymOf equivalence class (weight 0.90; underscore sub-parts 0.72)
            if self.parent.contains_key(tok) {
                let root = self.find_root_immutable(tok);
                for member in self.parent.keys() {
                    if member != tok
                        && !query_tokens.contains(member)
                        && self.find_root_immutable(member) == root
                    {
                        let entry = scored.entry(member.clone()).or_insert(0.0);
                        *entry = entry.max(0.90);
                        for part in member.split(['_', '-']).filter(|p| p.len() >= 3) {
                            if !query_tokens.contains(part) {
                                let pe = scored.entry(part.to_string()).or_insert(0.0);
                                *pe = pe.max(0.72);
                            }
                        }
                    }
                }
            }
            // 2. Defines / RelatedTo direct 1-hop neighbors (weight 0.55)
            if let Some(neighbors) = self.related.get(tok) {
                for nb in neighbors {
                    if !query_tokens.contains(nb) {
                        let entry = scored.entry(nb.clone()).or_insert(0.0);
                        *entry = entry.max(0.55);
                    }
                }
            }
        }

        let mut ranked: Vec<(String, f64)> = scored.into_iter().collect();
        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| a.0.cmp(&b.0))
        });
        ranked.truncate(cap);
        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossary_union_find_expands_transitive_synonyms_and_supports_erasure() {
        let mut g = GlossaryGraph::new();
        g.add_link("k8s", "kubernetes", GlossaryLinkKind::SynonymOf);
        g.add_link("kube", "k8s", GlossaryLinkKind::SynonymOf);
        g.add_link("kubernetes", "pod_autoscaler", GlossaryLinkKind::RelatedTo);

        let exp = g.expand_query_terms("deploy k8s cluster", 6);
        let terms: Vec<&str> = exp.iter().map(|(t, _)| t.as_str()).collect();
        assert!(terms.contains(&"kubernetes"), "terms={terms:?}");
        assert!(terms.contains(&"kube"), "terms={terms:?}");

        let roundtrip = GlossaryGraph::from_json(&g.to_json().expect("json"));
        assert_eq!(roundtrip.links().len(), 3);

        let mut mutable = roundtrip;
        assert_eq!(mutable.remove_matching("pod_autoscaler"), 1);
        assert_eq!(mutable.links().len(), 2);
    }
}
