//! Pure-Rust, zero-regex flat-arena HTML DOM tree, CSS selector engine, and Crawl4AI-style
//! declarative `JsonCssExtractionStrategy` (`extract_by_schema`) + `rust-webscraper` quick
//! selector extractor (`extract_by_selector`). Zero external DOM parser crates.

use crate::html_md::{decode_html_entities, resolve_href};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use zenko_core::{
    CssExtractField, CssExtractFieldKind, CssExtractSchema, Result, ZCRAWL_MAX_DOM_NODES,
    ZCRAWL_RAW_TEXT_TAGS, ZCRAWL_SCHEMA_MAX_FIELDS, ZCRAWL_SCHEMA_MAX_RECORDS,
    ZCRAWL_VOID_HTML_TAGS, ZCRAWL_VOLATILE_TOKEN_PREFIXES, ZenkoError,
};

#[derive(Debug, Clone)]
pub struct DomNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub tag: String,
    pub attrs: BTreeMap<String, String>,
    pub classes: Vec<String>,
    pub text: String,
}

impl DomNode {
    pub fn is_element(&self) -> bool {
        !self.tag.is_empty() && self.tag != "#text"
    }

    pub fn is_text(&self) -> bool {
        self.tag == "#text"
    }
}

/// Flat arena-allocated HTML DOM tree parsed in a single linear pass (bounded by `ZCRAWL_MAX_DOM_NODES`).
#[derive(Debug, Clone)]
pub struct DomTree {
    pub nodes: Vec<DomNode>,
}

impl DomTree {
    pub fn parse(html: &str) -> Self {
        let mut nodes = Vec::with_capacity(256);
        nodes.push(DomNode {
            id: 0,
            parent: None,
            children: Vec::new(),
            tag: String::new(),
            attrs: BTreeMap::new(),
            classes: Vec::new(),
            text: String::new(),
        });

        let mut open_stack: Vec<usize> = vec![0];
        let bytes = html.as_bytes();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;

        while pos < bytes.len() && nodes.len() < ZCRAWL_MAX_DOM_NODES {
            let Some(rel_lt) = html[pos..].find('<') else {
                push_text_node(&mut nodes, *open_stack.last().unwrap_or(&0), &html[pos..]);
                break;
            };
            let lt = pos + rel_lt;
            if lt > pos {
                push_text_node(&mut nodes, *open_stack.last().unwrap_or(&0), &html[pos..lt]);
                if nodes.len() >= ZCRAWL_MAX_DOM_NODES {
                    break;
                }
            }

            // HTML comment: <!-- ... -->
            if html[lt..].starts_with("<!--") {
                pos = match html[lt + 4..].find("-->") {
                    Some(end) => lt + 4 + end + 3,
                    None => bytes.len(),
                };
                continue;
            }

            let Some(gt) = find_tag_close(bytes, lt) else {
                break;
            };
            let raw_inner = html[lt + 1..gt].trim();
            if raw_inner.is_empty() || raw_inner.starts_with('!') || raw_inner.starts_with('?') {
                pos = gt + 1;
                continue;
            }

            // Closing tag
            if let Some(after_slash) = raw_inner.strip_prefix('/') {
                let close_name = extract_tag_name(after_slash);
                if !close_name.is_empty() {
                    let search_floor = open_stack.len().saturating_sub(24).max(1);
                    if let Some(rel_idx) = open_stack[search_floor..]
                        .iter()
                        .rposition(|&nid| nodes[nid].tag == close_name)
                    {
                        open_stack.truncate(search_floor + rel_idx);
                    }
                }
                pos = gt + 1;
                continue;
            }

            let self_closing = raw_inner.ends_with('/');
            let tag_body = raw_inner.trim_end_matches('/').trim();
            let name_end = tag_body
                .bytes()
                .position(|b| b.is_ascii_whitespace() || b == b'/')
                .unwrap_or(tag_body.len());
            let tag_name = tag_body[..name_end].to_ascii_lowercase();
            if tag_name.is_empty() || !tag_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b':') {
                pos = gt + 1;
                continue;
            }

            // Skip raw text blocks completely so script/style never pollute DOM text
            if ZCRAWL_RAW_TEXT_TAGS.contains(&tag_name.as_str()) && !self_closing {
                let close_needle = format!("</{tag_name}");
                pos = match lower[gt + 1..].find(&close_needle) {
                    Some(rel_close) => {
                        let close_lt = gt + 1 + rel_close;
                        find_tag_close(bytes, close_lt).map(|c| c + 1).unwrap_or(bytes.len())
                    }
                    None => bytes.len(),
                };
                continue;
            }

            let attrs = parse_attrs(&tag_body[name_end..]);
            let classes: Vec<String> = attrs
                .get("class")
                .map(|c| c.split_ascii_whitespace().map(String::from).collect())
                .unwrap_or_default();

            let parent_id = *open_stack.last().unwrap_or(&0);
            let new_id = nodes.len();
            nodes.push(DomNode {
                id: new_id,
                parent: Some(parent_id),
                children: Vec::new(),
                tag: tag_name.clone(),
                attrs,
                classes,
                text: String::new(),
            });
            nodes[parent_id].children.push(new_id);

            if !self_closing && !ZCRAWL_VOID_HTML_TAGS.contains(&tag_name.as_str()) {
                open_stack.push(new_id);
            }
            pos = gt + 1;
        }

        Self { nodes }
    }

    pub fn node(&self, id: usize) -> Option<&DomNode> {
        self.nodes.get(id)
    }

    pub fn is_element(&self, id: usize) -> bool {
        self.nodes.get(id).is_some_and(DomNode::is_element)
    }

    pub fn attr(&self, id: usize, key: &str) -> Option<&str> {
        self.nodes
            .get(id)?
            .attrs
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
    }

    pub fn has_class(&self, id: usize, cls: &str) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| n.classes.iter().any(|c| c == cls))
    }

    pub fn element_children(&self, id: usize) -> Vec<usize> {
        self.nodes
            .get(id)
            .map(|n| {
                n.children
                    .iter()
                    .copied()
                    .filter(|&cid| self.is_element(cid))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn prev_element_sibling(&self, id: usize) -> Option<usize> {
        let parent_id = self.nodes.get(id)?.parent?;
        let siblings = &self.nodes.get(parent_id)?.children;
        let idx = siblings.iter().position(|&c| c == id)?;
        siblings[..idx].iter().rev().copied().find(|&c| self.is_element(c))
    }

    pub fn next_element_sibling(&self, id: usize) -> Option<usize> {
        let parent_id = self.nodes.get(id)?.parent?;
        let siblings = &self.nodes.get(parent_id)?.children;
        let idx = siblings.iter().position(|&c| c == id)?;
        siblings[idx + 1..].iter().copied().find(|&c| self.is_element(c))
    }

    /// Returns 1-based position among element siblings of the same parent (`:nth-child(n)`).
    pub fn element_sibling_index(&self, id: usize) -> Option<(usize, usize)> {
        let parent_id = self.nodes.get(id)?.parent?;
        let siblings = &self.nodes.get(parent_id)?.children;
        let mut pos = 0usize;
        let mut total = 0usize;
        for &cid in siblings {
            if self.is_element(cid) {
                total += 1;
                if cid == id {
                    pos = total;
                }
            }
        }
        match pos > 0 {
            true => Some((pos, total)),
            false => None,
        }
    }

    /// Collects collapsed inner text of a node iteratively (zero recursion stack overflow).
    pub fn text_content(&self, root_id: usize) -> String {
        let mut stack = vec![root_id];
        let mut raw = String::new();
        while let Some(nid) = stack.pop() {
            let Some(node) = self.nodes.get(nid) else {
                continue;
            };
            if node.is_text() {
                if !raw.is_empty() && !raw.ends_with(' ') && !node.text.starts_with(' ') {
                    raw.push(' ');
                }
                raw.push_str(&node.text);
            } else {
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        collapse_ws(&raw)
    }

    /// Iterative pre-order list of element descendants under `root_id` (excluding `root_id`).
    pub fn subtree_elements(&self, root_id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(root) = self.nodes.get(root_id) else {
            return out;
        };
        let mut stack: Vec<usize> = root.children.iter().rev().copied().collect();
        while let Some(nid) = stack.pop() {
            let Some(node) = self.nodes.get(nid) else {
                continue;
            };
            if node.is_element() {
                out.push(nid);
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        out
    }

    /// Matches a compiled `CssSelectorList` within `root_id` in document order.
    pub fn select(&self, root_id: usize, selector: &CssSelectorList) -> Vec<usize> {
        let candidates = self.subtree_elements(root_id);
        let mut matched = Vec::new();
        let mut seen = HashSet::new();
        for nid in candidates {
            if selector
                .selectors
                .iter()
                .any(|complex| self.matches_complex(nid, root_id, complex))
                && seen.insert(nid)
            {
                matched.push(nid);
            }
        }
        matched
    }

    fn matches_complex(&self, node_id: usize, scope_root: usize, complex: &ComplexSelector) -> bool {
        let Some(last) = complex.parts.last() else {
            return false;
        };
        if !self.matches_compound(node_id, &last.compound) {
            return false;
        }
        self.matches_complex_prefix(node_id, scope_root, &complex.parts[..complex.parts.len() - 1], last.combinator_from_prev)
    }

    fn matches_complex_prefix(
        &self,
        current_id: usize,
        scope_root: usize,
        prefix: &[SelectorStep],
        combinator: Option<Combinator>,
    ) -> bool {
        let Some(prev_step) = prefix.last() else {
            return true;
        };
        let rest = &prefix[..prefix.len() - 1];
        match combinator {
            None => true,
            Some(Combinator::Child) => {
                let Some(parent_id) = self.nodes.get(current_id).and_then(|n| n.parent) else {
                    return false;
                };
                if parent_id == scope_root && scope_root != 0 {
                    return false;
                }
                self.is_element(parent_id)
                    && self.matches_compound(parent_id, &prev_step.compound)
                    && self.matches_complex_prefix(parent_id, scope_root, rest, prev_step.combinator_from_prev)
            }
            Some(Combinator::Descendant) => {
                let mut cur = self.nodes.get(current_id).and_then(|n| n.parent);
                while let Some(anc) = cur {
                    if anc == scope_root {
                        break;
                    }
                    if self.is_element(anc)
                        && self.matches_compound(anc, &prev_step.compound)
                        && self.matches_complex_prefix(anc, scope_root, rest, prev_step.combinator_from_prev)
                    {
                        return true;
                    }
                    cur = self.nodes.get(anc).and_then(|n| n.parent);
                }
                false
            }
            Some(Combinator::AdjacentSibling) => {
                let Some(prev_sib) = self.prev_element_sibling(current_id) else {
                    return false;
                };
                self.matches_compound(prev_sib, &prev_step.compound)
                    && self.matches_complex_prefix(prev_sib, scope_root, rest, prev_step.combinator_from_prev)
            }
            Some(Combinator::GeneralSibling) => {
                let mut cur = self.prev_element_sibling(current_id);
                while let Some(sib) = cur {
                    if self.matches_compound(sib, &prev_step.compound)
                        && self.matches_complex_prefix(sib, scope_root, rest, prev_step.combinator_from_prev)
                    {
                        return true;
                    }
                    cur = self.prev_element_sibling(sib);
                }
                false
            }
        }
    }

    fn matches_compound(&self, node_id: usize, compound: &CompoundSelector) -> bool {
        let Some(node) = self.nodes.get(node_id) else {
            return false;
        };
        if !node.is_element() {
            return false;
        }
        if let Some(ref tag) = compound.tag
            && node.tag != *tag
        {
            return false;
        }
        if let Some(ref id) = compound.id
            && node.attrs.get("id").map(String::as_str) != Some(id.as_str())
        {
            return false;
        }
        for cls in &compound.classes {
            if !node.classes.iter().any(|c| c == cls) {
                return false;
            }
        }
        for attr in &compound.attrs {
            let Some(val) = node.attrs.get(&attr.name) else {
                return false;
            };
            let matched = match (&attr.op, &attr.value) {
                (AttrOp::Exists, _) => true,
                (AttrOp::Equals, Some(v)) => val == v,
                (AttrOp::Prefix, Some(v)) => !v.is_empty() && val.starts_with(v.as_str()),
                (AttrOp::Suffix, Some(v)) => !v.is_empty() && val.ends_with(v.as_str()),
                (AttrOp::Contains, Some(v)) => !v.is_empty() && val.contains(v.as_str()),
                (AttrOp::Word, Some(v)) => val.split_ascii_whitespace().any(|w| w == v),
                _ => false,
            };
            if !matched {
                return false;
            }
        }
        for pseudo in &compound.pseudos {
            let ok = match pseudo {
                PseudoMatcher::FirstChild => self
                    .element_sibling_index(node_id)
                    .is_some_and(|(pos, _)| pos == 1),
                PseudoMatcher::LastChild => self
                    .element_sibling_index(node_id)
                    .is_some_and(|(pos, total)| pos == total),
                PseudoMatcher::NthChild(n) => self
                    .element_sibling_index(node_id)
                    .is_some_and(|(pos, _)| pos == *n),
                PseudoMatcher::FirstOfType => self
                    .element_of_type_index(node_id)
                    .is_some_and(|(pos, _)| pos == 1),
                PseudoMatcher::LastOfType => self
                    .element_of_type_index(node_id)
                    .is_some_and(|(pos, total)| pos == total),
                PseudoMatcher::NthOfType(n) => self
                    .element_of_type_index(node_id)
                    .is_some_and(|(pos, _)| pos == *n),
                PseudoMatcher::Empty => self.is_empty_element(node_id),
                PseudoMatcher::Contains(needle) => self
                    .text_content(node_id)
                    .to_ascii_lowercase()
                    .contains(needle.as_str()),
                PseudoMatcher::Not(inner) => !inner
                    .selectors
                    .iter()
                    .any(|c| self.matches_complex(node_id, 0, c)),
                PseudoMatcher::Has(inner) => !self.select(node_id, inner).is_empty(),
                PseudoMatcher::HasChild(inner) => self.element_children(node_id).into_iter().any(|cid| {
                    inner
                        .selectors
                        .iter()
                        .any(|c| self.matches_complex(cid, node_id, c))
                }),
            };
            if !ok {
                return false;
            }
        }
        true
    }

    pub fn element_of_type_index(&self, id: usize) -> Option<(usize, usize)> {
        let tag = self.nodes.get(id)?.tag.as_str();
        let parent = self.nodes.get(id)?.parent?;
        let mut index = 0usize;
        let mut total = 0usize;
        for &cid in &self.nodes.get(parent)?.children {
            if let Some(child) = self.nodes.get(cid)
                && child.is_element()
                && child.tag == tag
            {
                total += 1;
                if cid == id {
                    index = total;
                }
            }
        }
        match index > 0 {
            true => Some((index, total)),
            false => None,
        }
    }

    pub fn is_empty_element(&self, id: usize) -> bool {
        let Some(node) = self.nodes.get(id) else {
            return false;
        };
        node.children.iter().all(|&cid| {
            self.nodes
                .get(cid)
                .is_some_and(|c| c.is_text() && c.text.trim().is_empty())
        })
    }

    /// Synthesizes a concise, resilient CSS selector for `node_id` (used after adaptive relocation).
    pub fn generate_css_selector(&self, node_id: usize) -> String {
        let mut segments: Vec<String> = Vec::new();
        let mut cur = Some(node_id);
        let mut depth = 0usize;
        while let Some(nid) = cur {
            let Some(node) = self.nodes.get(nid) else {
                break;
            };
            if !node.is_element() || depth >= 4 {
                break;
            }
            if let Some(id_val) = node.attrs.get("id").filter(|s| !s.is_empty() && !looks_hashed_token(s)) {
                segments.push(format!("#{id_val}"));
                break;
            }
            let mut seg = node.tag.clone();
            let stable_classes: Vec<&str> = node
                .classes
                .iter()
                .map(String::as_str)
                .filter(|c| !c.is_empty() && !looks_hashed_token(c))
                .take(2)
                .collect();
            for cls in &stable_classes {
                seg.push('.');
                seg.push_str(cls);
            }
            if stable_classes.is_empty()
                && let Some((pos, total)) = self.element_sibling_index(nid)
                && total > 1
            {
                seg.push_str(&format!(":nth-child({pos})"));
            }
            segments.push(seg);
            cur = node.parent;
            depth += 1;
        }
        segments.reverse();
        segments.join(" > ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttrOp {
    Exists,
    Equals,
    Prefix,
    Suffix,
    Contains,
    Word,
}

#[derive(Debug, Clone)]
struct AttrMatcher {
    name: String,
    op: AttrOp,
    value: Option<String>,
}

#[derive(Debug, Clone)]
enum PseudoMatcher {
    FirstChild,
    LastChild,
    NthChild(usize),
    FirstOfType,
    LastOfType,
    NthOfType(usize),
    Empty,
    Contains(String),
    Not(CssSelectorList),
    Has(CssSelectorList),
    HasChild(CssSelectorList),
}

#[derive(Debug, Clone, Default)]
struct CompoundSelector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<AttrMatcher>,
    pseudos: Vec<PseudoMatcher>,
}

#[derive(Debug, Clone)]
struct SelectorStep {
    combinator_from_prev: Option<Combinator>,
    compound: CompoundSelector,
}

#[derive(Debug, Clone)]
struct ComplexSelector {
    parts: Vec<SelectorStep>,
}

/// Compiled zero-regex CSS selector list (`h1, article.card > h2[data-id^="x"]`).
#[derive(Debug, Clone)]
pub struct CssSelectorList {
    selectors: Vec<ComplexSelector>,
}

impl CssSelectorList {
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ZenkoError::Tool("CSS selector cannot be empty".into()));
        }
        let groups = split_selector_list(trimmed);
        let mut selectors = Vec::with_capacity(groups.len());
        for group in groups {
            let complex = parse_complex_selector(&group)?;
            selectors.push(complex);
        }
        if selectors.is_empty() {
            return Err(ZenkoError::Tool(format!("invalid CSS selector `{trimmed}`")));
        }
        Ok(Self { selectors })
    }
}

fn split_selector_list(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut quote: Option<u8> = None;
    let bytes = input.as_bytes();

    for (i, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'[' => bracket_depth += 1,
                b']' => bracket_depth = bracket_depth.saturating_sub(1),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                b',' if bracket_depth == 0 && paren_depth == 0 => {
                    let seg = input[start..i].trim();
                    if !seg.is_empty() {
                        parts.push(seg.to_string());
                    }
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn parse_complex_selector(src: &str) -> Result<ComplexSelector> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut parts: Vec<SelectorStep> = Vec::new();
    let mut pending_comb: Option<Combinator> = None;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let (compound, next_i) = parse_compound_selector(src, i)?;
        parts.push(SelectorStep {
            combinator_from_prev: pending_comb,
            compound,
        });
        i = next_i;

        // Parse combinator to next compound selector (if any)
        let mut saw_ws = false;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            saw_ws = true;
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        pending_comb = match bytes[i] {
            b'>' => {
                i += 1;
                Some(Combinator::Child)
            }
            b'+' => {
                i += 1;
                Some(Combinator::AdjacentSibling)
            }
            b'~' => {
                i += 1;
                Some(Combinator::GeneralSibling)
            }
            _ if saw_ws => Some(Combinator::Descendant),
            other => {
                return Err(ZenkoError::Tool(format!(
                    "unexpected character `{}` in CSS selector `{src}`",
                    other as char
                )));
            }
        };
    }

    if parts.is_empty() {
        return Err(ZenkoError::Tool(format!("empty CSS selector `{src}`")));
    }
    Ok(ComplexSelector { parts })
}

fn parse_compound_selector(src: &str, mut i: usize) -> Result<(CompoundSelector, usize)> {
    let bytes = src.as_bytes();
    let mut comp = CompoundSelector::default();
    let start_i = i;

    // Optional leading tag or `*`
    match bytes.get(i).copied() {
        Some(b'*') => i += 1,
        Some(b) if is_ident_start(b) => {
            let t_start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            comp.tag = Some(src[t_start..i].to_ascii_lowercase());
        }
        _ => {}
    }

    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                i += 1;
                let id_start = i;
                while i < bytes.len() && is_ident_char(bytes[i]) {
                    i += 1;
                }
                if i == id_start {
                    return Err(ZenkoError::Tool(format!("empty `#id` in CSS selector `{src}`")));
                }
                comp.id = Some(src[id_start..i].to_string());
            }
            b'.' => {
                i += 1;
                let cls_start = i;
                while i < bytes.len() && is_ident_char(bytes[i]) {
                    i += 1;
                }
                if i == cls_start {
                    return Err(ZenkoError::Tool(format!("empty `.class` in CSS selector `{src}`")));
                }
                comp.classes.push(src[cls_start..i].to_string());
            }
            b'[' => {
                let (matcher, next_i) = parse_attr_selector(src, i)?;
                comp.attrs.push(matcher);
                i = next_i;
            }
            b':' => {
                let (pseudo, next_i) = parse_pseudo_selector(src, i)?;
                if let Some(p) = pseudo {
                    comp.pseudos.push(p);
                }
                i = next_i;
            }
            b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'+' | b'~' => break,
            other => {
                return Err(ZenkoError::Tool(format!(
                    "unsupported selector token `{}` in `{src}`",
                    other as char
                )));
            }
        }
    }

    if i == start_i {
        return Err(ZenkoError::Tool(format!(
            "invalid compound CSS selector at `{}`",
            &src[i..]
        )));
    }
    Ok((comp, i))
}

fn parse_attr_selector(src: &str, start: usize) -> Result<(AttrMatcher, usize)> {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let name_start = i;
    while i < bytes.len() && (is_ident_char(bytes[i]) || bytes[i] == b':') {
        i += 1;
    }
    if i == name_start {
        return Err(ZenkoError::Tool(format!("empty attribute selector in `{src}`")));
    }
    let name = src[name_start..i].to_ascii_lowercase();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b']' {
        return Ok((
            AttrMatcher {
                name,
                op: AttrOp::Exists,
                value: None,
            },
            i + 1,
        ));
    }

    let op = match (bytes.get(i).copied(), bytes.get(i + 1).copied()) {
        (Some(b'^'), Some(b'=')) => {
            i += 2;
            AttrOp::Prefix
        }
        (Some(b'$'), Some(b'=')) => {
            i += 2;
            AttrOp::Suffix
        }
        (Some(b'*'), Some(b'=')) => {
            i += 2;
            AttrOp::Contains
        }
        (Some(b'~'), Some(b'=')) => {
            i += 2;
            AttrOp::Word
        }
        (Some(b'='), _) => {
            i += 1;
            AttrOp::Equals
        }
        (Some(_), Some(b'=')) => {
            return Err(ZenkoError::Tool(format!(
                "unsupported attribute operator in `{src}`"
            )));
        }
        _ => {
            return Err(ZenkoError::Tool(format!(
                "unclosed attribute selector in `{src}`"
            )));
        }
    };

    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
        let q = bytes[i];
        i += 1;
        let v_start = i;
        while i < bytes.len() && bytes[i] != q {
            i += 1;
        }
        let val = src[v_start..i].to_string();
        if i < bytes.len() {
            i += 1;
        }
        val
    } else {
        let v_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b']' {
            i += 1;
        }
        src[v_start..i].to_string()
    };

    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b']' {
        return Err(ZenkoError::Tool(format!(
            "missing closing `]` in CSS selector `{src}`"
        )));
    }
    Ok((
        AttrMatcher {
            name,
            op,
            value: Some(value),
        },
        i + 1,
    ))
}

fn parse_pseudo_selector(src: &str, start: usize) -> Result<(Option<PseudoMatcher>, usize)> {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    // Allow CSS3 double-colon syntax (ignore pseudo-elements gracefully).
    if i < bytes.len() && bytes[i] == b':' {
        i += 1;
    }
    let name_start = i;
    while i < bytes.len() && is_ident_char(bytes[i]) {
        i += 1;
    }
    let name = src[name_start..i].to_ascii_lowercase();
    let arg = if i < bytes.len() && bytes[i] == b'(' {
        i += 1;
        let a_start = i;
        let mut depth = 1usize;
        let mut quote: Option<u8> = None;
        while i < bytes.len() && depth > 0 {
            let b = bytes[i];
            match quote {
                Some(_) if b == b'\\' && i + 1 < bytes.len() => {
                    i += 2;
                    continue;
                }
                Some(q) if b == q => quote = None,
                Some(_) => {}
                None => match b {
                    b'"' | b'\'' => quote = Some(b),
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                },
            }
            i += 1;
        }
        let s = src[a_start..i].trim().to_string();
        if i < bytes.len() && bytes[i] == b')' {
            i += 1;
        }
        Some(s)
    } else {
        None
    };

    let matcher = match name.as_str() {
        "first-child" => Some(PseudoMatcher::FirstChild),
        "last-child" => Some(PseudoMatcher::LastChild),
        "nth-child" => arg
            .as_deref()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .map(PseudoMatcher::NthChild),
        "first-of-type" => Some(PseudoMatcher::FirstOfType),
        "last-of-type" => Some(PseudoMatcher::LastOfType),
        "nth-of-type" => arg
            .as_deref()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .map(PseudoMatcher::NthOfType),
        "empty" => Some(PseudoMatcher::Empty),
        "contains" => arg
            .as_deref()
            .map(unquote_pseudo_arg)
            .filter(|s| !s.is_empty())
            .map(|s| PseudoMatcher::Contains(s.to_ascii_lowercase())),
        "not" => match arg.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(inner) => Some(PseudoMatcher::Not(CssSelectorList::parse(inner)?)),
            None => None,
        },
        "has" => match arg.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(inner) => match inner.strip_prefix('>') {
                Some(child_sel) => Some(PseudoMatcher::HasChild(CssSelectorList::parse(
                    child_sel.trim(),
                )?)),
                None => Some(PseudoMatcher::Has(CssSelectorList::parse(inner)?)),
            },
            None => None,
        },
        _ => None,
    };
    Ok((matcher, i))
}

fn unquote_pseudo_arg(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(trimmed);
    stripped.replace("\\\"", "\"").replace("\\'", "'")
}

/// Quick one-shot selector extractor (`jethronap/rust-webscraper` inspired).
pub fn extract_by_selector(
    dom: &DomTree,
    selector_str: &str,
    origin: Option<&str>,
    base_dir: Option<&str>,
    limit: usize,
) -> Result<(Vec<usize>, Vec<Value>)> {
    let compiled = CssSelectorList::parse(selector_str)?;
    let matched = dom.select(0, &compiled);
    let cap = limit.clamp(1, ZCRAWL_SCHEMA_MAX_RECORDS);
    let nodes: Vec<usize> = matched.into_iter().take(cap).collect();
    let items = format_matched_nodes(dom, &nodes, origin, base_dir);
    Ok((nodes, items))
}

pub fn format_matched_nodes(
    dom: &DomTree,
    node_ids: &[usize],
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> Vec<Value> {
    node_ids
        .iter()
        .filter_map(|&nid| {
            let node = dom.node(nid)?;
            let mut attrs_obj = Map::new();
            for (k, v) in &node.attrs {
                let resolved = match k.as_str() {
                    "href" | "src" => resolve_href(origin, base_dir, v).unwrap_or_else(|| v.clone()),
                    _ => v.clone(),
                };
                attrs_obj.insert(k.clone(), Value::String(resolved));
            }
            Some(json!({
                "tag": node.tag,
                "text": dom.text_content(nid),
                "attrs": Value::Object(attrs_obj),
            }))
        })
        .collect()
}

/// Evaluates a Crawl4AI-style `CssExtractSchema` against a slice of matched base container nodes.
pub fn extract_records_from_base_nodes(
    dom: &DomTree,
    base_nodes: &[usize],
    fields: &[CssExtractField],
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> Result<Vec<Value>> {
    let capped_fields = &fields[..fields.len().min(ZCRAWL_SCHEMA_MAX_FIELDS)];
    let mut records = Vec::with_capacity(base_nodes.len().min(ZCRAWL_SCHEMA_MAX_RECORDS));
    for &base_id in base_nodes.iter().take(ZCRAWL_SCHEMA_MAX_RECORDS) {
        let mut rec = Map::new();
        for field in capped_fields {
            if field.name.trim().is_empty() {
                continue;
            }
            let val = extract_field_value(dom, base_id, field, origin, base_dir)?;
            rec.insert(field.name.clone(), val);
        }
        if !rec.is_empty() {
            records.push(Value::Object(rec));
        }
    }
    Ok(records)
}

/// Evaluates `CssExtractSchema` (`base_selector` + typed `fields`) directly on a parsed `DomTree`.
pub fn extract_by_schema(
    dom: &DomTree,
    schema: &CssExtractSchema,
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> Result<(Vec<usize>, Vec<Value>)> {
    let compiled = CssSelectorList::parse(&schema.base_selector)?;
    let base_nodes = dom.select(0, &compiled);
    let records = extract_records_from_base_nodes(dom, &base_nodes, &schema.fields, origin, base_dir)?;
    Ok((base_nodes, records))
}

fn extract_field_value(
    dom: &DomTree,
    scope_id: usize,
    field: &CssExtractField,
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> Result<Value> {
    let target_nodes = match field.selector.trim() {
        "" | "." | ":scope" => vec![scope_id],
        sel => {
            let compiled = CssSelectorList::parse(sel)?;
            dom.select(scope_id, &compiled)
        }
    };

    match field.kind {
        CssExtractFieldKind::Text => {
            let txt = target_nodes
                .first()
                .map(|&nid| dom.text_content(nid))
                .unwrap_or_default();
            Ok(Value::String(txt))
        }
        CssExtractFieldKind::Attribute => {
            let attr_name = field.attribute.as_deref().unwrap_or("href").trim();
            let val = target_nodes
                .first()
                .and_then(|&nid| dom.attr(nid, attr_name))
                .map(|raw| resolve_attr_if_url(attr_name, raw, origin, base_dir))
                .unwrap_or_default();
            Ok(Value::String(val))
        }
        CssExtractFieldKind::List => {
            let items: Vec<Value> = target_nodes
                .iter()
                .map(|&nid| dom.text_content(nid))
                .filter(|s| !s.is_empty())
                .take(40)
                .map(Value::String)
                .collect();
            Ok(Value::Array(items))
        }
        CssExtractFieldKind::AttrList => {
            let attr_name = field.attribute.as_deref().unwrap_or("href").trim();
            let items: Vec<Value> = target_nodes
                .iter()
                .filter_map(|&nid| dom.attr(nid, attr_name))
                .map(|raw| resolve_attr_if_url(attr_name, raw, origin, base_dir))
                .filter(|s| !s.is_empty())
                .take(40)
                .map(Value::String)
                .collect();
            Ok(Value::Array(items))
        }
        CssExtractFieldKind::Nested => {
            let sub = extract_records_from_base_nodes(dom, &target_nodes, &field.fields, origin, base_dir)?;
            Ok(Value::Array(sub))
        }
    }
}

fn resolve_attr_if_url(
    attr_name: &str,
    raw: &str,
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> String {
    match attr_name.to_ascii_lowercase().as_str() {
        "href" | "src" | "action" => resolve_href(origin, base_dir, raw).unwrap_or_else(|| raw.to_string()),
        _ => raw.to_string(),
    }
}

fn push_text_node(nodes: &mut Vec<DomNode>, parent_id: usize, raw: &str) {
    let decoded = decode_html_entities(raw);
    let collapsed = collapse_ws(&decoded);
    if collapsed.is_empty() || nodes.len() >= ZCRAWL_MAX_DOM_NODES {
        return;
    }
    let id = nodes.len();
    nodes.push(DomNode {
        id,
        parent: Some(parent_id),
        children: Vec::new(),
        tag: "#text".into(),
        attrs: BTreeMap::new(),
        classes: Vec::new(),
        text: collapsed,
    });
    if let Some(parent) = nodes.get_mut(parent_id) {
        parent.children.push(id);
    }
}

fn extract_tag_name(src: &str) -> String {
    let trimmed = src.trim_start();
    let end = trimmed
        .bytes()
        .position(|b| b.is_ascii_whitespace() || b == b'/')
        .unwrap_or(trimmed.len());
    trimmed[..end].to_ascii_lowercase()
}

fn find_tag_close(bytes: &[u8], lt: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut i = lt + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) if b == q => quote = None,
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_attrs(src: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = src[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let raw_val = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let s = &src[v_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                s
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                &src[v_start..i]
            };
            map.insert(name, decode_html_entities(raw_val.trim()));
        } else {
            map.insert(name, String::new());
        }
    }
    map
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'-'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

pub(crate) fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Deterministic zero-regex detector for hashed/volatile bundler tokens (e.g. `sc-1a2b3c`, `css-9k8p2q`).
pub(crate) fn looks_hashed_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    for prefix in ZCRAWL_VOLATILE_TOKEN_PREFIXES {
        if let Some(rest) = lower.strip_prefix(prefix)
            && rest.len() >= 5
            && rest.bytes().any(|b| b.is_ascii_digit())
        {
            return true;
        }
    }
    if let Some((_, suffix)) = token.rsplit_once("__")
        && suffix.len() >= 5
        && suffix.bytes().any(|b| b.is_ascii_digit())
        && suffix.bytes().any(|b| b.is_ascii_alphabetic())
    {
        return true;
    }
    let digits = token.bytes().filter(|b| b.is_ascii_digit()).count();
    let uppers = token.bytes().filter(|b| b.is_ascii_uppercase()).count();
    let lowers = token.bytes().filter(|b| b.is_ascii_lowercase()).count();
    let all_hex = token.len() >= 6 && token.bytes().all(|b| b.is_ascii_hexdigit());
    all_hex || (digits >= 4 && (uppers + lowers) >= 3) || (token.len() >= 18 && digits >= 2 && !token.contains('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_and_css_selector_engine_supports_combinators_attrs_pseudos_and_schema_extraction() {
        let html = r#"
        <!doctype html>
        <html>
          <head><style>.price { color: red; }</style></head>
          <body>
            <main id="catalog">
              <article class="product_pod featured" data-sku="bk-101">
                <h3><a href="/books/rust-atomics">Rust Atomics &amp; Locks</a></h3>
                <p class="price_color">$44.00</p>
                <ul class="tags"><li>rust</li><li>concurrency</li></ul>
              </article>
              <article class="product_pod" data-sku="bk-102">
                <h3><a href="/books/zero-to-prod">Zero To Production</a></h3>
                <p class="price_color">$39.00</p>
                <ul class="tags"><li>rust</li><li>backend</li></ul>
              </article>
            </main>
            <script>var ignored = "<article class='product_pod'></article>";</script>
          </body>
        </html>"#;

        let dom = DomTree::parse(html);
        let sel = CssSelectorList::parse("#catalog > article.product_pod[data-sku^=\"bk-\"]").expect("sel");
        let matched = dom.select(0, &sel);
        assert_eq!(matched.len(), 2);

        let first_tag_sel = CssSelectorList::parse("ul.tags > li:first-child").expect("first");
        let first_tags = dom.select(0, &first_tag_sel);
        assert_eq!(first_tags.len(), 2);
        assert_eq!(dom.text_content(first_tags[0]), "rust");

        let schema = CssExtractSchema {
            name: "books".into(),
            base_selector: "article.product_pod".into(),
            adaptive_key: None,
            fields: vec![
                CssExtractField {
                    name: "title".into(),
                    selector: "h3 a".into(),
                    kind: CssExtractFieldKind::Text,
                    attribute: None,
                    fields: vec![],
                },
                CssExtractField {
                    name: "url".into(),
                    selector: "h3 a".into(),
                    kind: CssExtractFieldKind::Attribute,
                    attribute: Some("href".into()),
                    fields: vec![],
                },
                CssExtractField {
                    name: "price".into(),
                    selector: "p.price_color".into(),
                    kind: CssExtractFieldKind::Text,
                    attribute: None,
                    fields: vec![],
                },
                CssExtractField {
                    name: "tags".into(),
                    selector: "ul.tags li".into(),
                    kind: CssExtractFieldKind::List,
                    attribute: None,
                    fields: vec![],
                },
            ],
        };

        let (bases, records) =
            extract_by_schema(&dom, &schema, Some("https://books.example"), Some("/")).expect("extract");
        assert_eq!(bases.len(), 2);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["title"], "Rust Atomics & Locks");
        assert_eq!(records[0]["url"], "https://books.example/books/rust-atomics");
        assert_eq!(records[0]["price"], "$44.00");
        assert_eq!(records[0]["tags"], json!(["rust", "concurrency"]));
        assert_eq!(records[1]["title"], "Zero To Production");
    }

    #[test]
    fn extended_css_pseudos_not_has_contains_of_type_and_empty_match_deterministically() {
        let html = r#"
        <html><body>
          <section id="feed">
            <article class="card promo"><h2>Sponsored Deal</h2><span class="badge">Ad</span></article>
            <article class="card"><h2>Native Rust Browser</h2><span class="tag">Rust</span></article>
            <article class="card"><h2>Zero-Regex DOM Engine</h2><span class="tag">Scraper</span></article>
            <article class="card empty-card"></article>
            <div class="divider"></div>
          </section>
        </body></html>"#;
        let dom = DomTree::parse(html);

        // :not(.promo, .empty-card) excludes sponsored & empty cards
        let not_promo = CssSelectorList::parse("article.card:not(.promo, .empty-card)").expect("not");
        assert_eq!(dom.select(0, &not_promo).len(), 2);

        // :has(span.tag) selects only cards containing a .tag descendant
        let has_tag = CssSelectorList::parse("article.card:has(span.tag)").expect("has");
        assert_eq!(dom.select(0, &has_tag).len(), 2);

        // :has(> span.badge) selects direct child badge
        let has_child_badge = CssSelectorList::parse("article:has(> span.badge)").expect("has child");
        let badge_cards = dom.select(0, &has_child_badge);
        assert_eq!(badge_cards.len(), 1);
        assert!(dom.text_content(badge_cards[0]).contains("Sponsored Deal"));

        // :contains("zero-regex") matches text case-insensitively
        let contains_sel = CssSelectorList::parse("article.card:contains(\"zero-regex\")").expect("contains");
        let matched_text = dom.select(0, &contains_sel);
        assert_eq!(matched_text.len(), 1);
        assert!(dom.text_content(matched_text[0]).contains("Zero-Regex DOM Engine"));

        // :nth-of-type(2) & :empty
        let second_article = CssSelectorList::parse("#feed > article:nth-of-type(2)").expect("nth-of-type");
        let second = dom.select(0, &second_article);
        assert_eq!(second.len(), 1);
        assert!(dom.text_content(second[0]).contains("Native Rust Browser"));

        let empty_sel = CssSelectorList::parse("article.card:empty").expect("empty");
        assert_eq!(dom.select(0, &empty_sel).len(), 1);
    }
}
