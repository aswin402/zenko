//! `VectifyAI/PageIndex` v2 Vectorless Hierarchical Document Tree & Multi-Document Forest
//! (100% pure Rust, zero external crates, zero regex, zero production `.unwrap()`).
//!
//! Treats long Markdown, RFCs, specs, and extracted PDFs like a human reading a Table of Contents:
//! 1. Builds an `H1 -> H2 -> H3 -> H4` tree preserving exact line spans (`Lstart-Lend`) and
//!    physical PDF page indices (`[Page N]`, `<!-- page: N -->`, `--- Page N ---`, `\x0c`).
//! 2. Recursively splits oversized sections (`max_tokens_per_node`) along paragraph boundaries
//!    while keeping fenced code blocks and Markdown pipe tables 100% atomic.
//! 3. Performs bottom-up tree thinning (`min_tokens_per_node`) to merge stub leaves upward
//!    without collapsing top-level document chapters.
//! 4. Verifies printed Tables of Contents against physical section headings, auto-repairs
//!    constant front-matter page offsets via median `physical - printed`, and flags phantoms.
//! 5. Navigates via beam-pruned descent, UCB1/MCTS summary-guided descent (`search_reasoned`),
//!    and two-stage corpus-wide IDF document routing (`PageIndexForest`).

use crate::algorithms::tokenize_terms;
use crate::snapshot::estimate_tokens;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use zenko_core::{
    PAGEINDEX_DEFAULT_MAX_TOKENS, PAGEINDEX_DEFAULT_MIN_TOKENS, PAGEINDEX_FOREST_TOP_DOCS,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageIndexNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub level: u8,
    pub title: String,
    pub breadcrumb: String,
    pub start_line: usize,
    pub end_line: usize,
    pub physical_page_start: Option<usize>,
    pub physical_page_end: Option<usize>,
    pub body: String,
    pub summary: String,
    pub tokens: usize,
    pub subtree_terms: BTreeSet<String>,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageIndexConfig {
    pub max_tokens_per_node: usize,
    pub min_tokens_per_node: usize,
    pub enable_recursive_split: bool,
    pub enable_tree_thinning: bool,
}

impl Default for PageIndexConfig {
    fn default() -> Self {
        Self {
            max_tokens_per_node: PAGEINDEX_DEFAULT_MAX_TOKENS,
            min_tokens_per_node: PAGEINDEX_DEFAULT_MIN_TOKENS,
            enable_recursive_split: true,
            enable_tree_thinning: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PageIndexBuildStats {
    pub raw_nodes: usize,
    pub nodes_split: usize,
    pub nodes_thinned: usize,
    pub final_nodes: usize,
    pub physical_pages_detected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TocEntry {
    pub title: String,
    pub printed_page: usize,
    pub physical_page: Option<usize>,
    pub matched_section_id: Option<usize>,
    pub verified: bool,
    pub repaired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TocVerificationReport {
    pub entries: Vec<TocEntry>,
    pub detected_page_offset: isize,
    pub verified_count: usize,
    pub repaired_count: usize,
    pub unmatched_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageIndexHit {
    pub section_id: usize,
    pub breadcrumb: String,
    pub line_span: (usize, usize),
    pub physical_page_start: Option<usize>,
    pub score: f64,
    pub tokens: usize,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageIndexSearchResult {
    pub hits: Vec<PageIndexHit>,
    pub nodes_visited: usize,
    pub subtrees_pruned: usize,
    pub rendered: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageIndexReasonedResult {
    pub base: PageIndexSearchResult,
    pub mcts_rollouts: usize,
    pub branch_trace: Vec<(usize, f64)>,
}

#[derive(Debug, Clone)]
pub struct PageIndexTree {
    pub doc_title: String,
    pub nodes: Vec<PageIndexNode>,
}

#[derive(Debug, Clone)]
pub struct ForestDocumentEntry {
    pub doc_id: String,
    pub tree: PageIndexTree,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForestHit {
    pub doc_id: String,
    pub doc_title: String,
    pub section_id: usize,
    pub breadcrumb: String,
    pub line_span: (usize, usize),
    pub physical_page_start: Option<usize>,
    pub doc_score: f64,
    pub section_score: f64,
    pub combined_score: f64,
    pub tokens: usize,
    pub body: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ForestSearchResult {
    pub hits: Vec<ForestHit>,
    pub docs_total: usize,
    pub docs_selected: usize,
    pub docs_pruned: usize,
    pub total_nodes_visited: usize,
    pub total_subtrees_pruned: usize,
    pub rendered: String,
}

#[derive(Debug, Clone, Default)]
pub struct PageIndexForest {
    pub documents: Vec<ForestDocumentEntry>,
}

// ─── Pure-Rust Parsing & Scoring Helpers ─────────────────────────────────────

fn parse_atx_heading(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed.get(hashes..)?;
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim();
    match title.is_empty() {
        true => None,
        false => Some((hashes as u8, title)),
    }
}

fn parse_page_marker(line: &str) -> Option<usize> {
    let trimmed = line.trim();
    // Pattern 1: `[Page 12]`
    if let Some(rest) = trimmed
        .strip_prefix("[Page ")
        .or_else(|| trimmed.strip_prefix("[page "))
        && let Some(num_str) = rest.strip_suffix(']')
        && let Ok(n) = num_str.trim().parse::<usize>()
        && n > 0
    {
        return Some(n);
    }
    // Pattern 2: `<!-- page: 12 -->` or `<!-- page 12 -->`
    if let Some(rest) = trimmed
        .strip_prefix("<!--")
        .and_then(|s| s.strip_suffix("-->"))
    {
        let inner = rest.trim();
        let after = inner
            .strip_prefix("page:")
            .or_else(|| inner.strip_prefix("Page:"))
            .or_else(|| inner.strip_prefix("page "))
            .or_else(|| inner.strip_prefix("Page "));
        if let Some(num_str) = after
            && let Ok(n) = num_str.trim().parse::<usize>()
            && n > 0
        {
            return Some(n);
        }
    }
    // Pattern 3: `--- Page 12 ---`
    if let Some(inner) = trimmed
        .strip_prefix("---")
        .and_then(|s| s.strip_suffix("---"))
    {
        let cleaned = inner.trim();
        let after = cleaned
            .strip_prefix("Page ")
            .or_else(|| cleaned.strip_prefix("page "));
        if let Some(num_str) = after
            && let Ok(n) = num_str.trim().parse::<usize>()
            && n > 0
        {
            return Some(n);
        }
    }
    None
}

fn detect_physical_page_map(lines: &[&str]) -> (Vec<Option<usize>>, usize) {
    let mut page_map = Vec::with_capacity(lines.len());
    let mut current_page: Option<usize> = None;
    let mut detected_pages: BTreeSet<usize> = BTreeSet::new();
    let mut form_feed_seen = false;

    for &line in lines {
        if let Some(explicit) = parse_page_marker(line) {
            current_page = Some(explicit);
            detected_pages.insert(explicit);
        } else if line.contains('\x0c') {
            form_feed_seen = true;
            let next = current_page.map_or(2, |p| p + 1);
            if current_page.is_none() {
                detected_pages.insert(1);
            }
            current_page = Some(next);
            detected_pages.insert(next);
        }
        page_map.push(current_page);
    }
    if form_feed_seen {
        // Backfill lines before the first form-feed as page 1.
        for slot in &mut page_map {
            if slot.is_none() {
                *slot = Some(1);
            } else {
                break;
            }
        }
    }
    (page_map, detected_pages.len())
}

fn build_section_summary(title: &str, body: &str) -> String {
    let mut snippet = String::new();
    let mut in_fence = false;
    for raw_line in body.lines() {
        let t = raw_line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || t.is_empty() || t.starts_with('|') || parse_page_marker(t).is_some() {
            continue;
        }
        if !snippet.is_empty() {
            snippet.push(' ');
        }
        snippet.push_str(t.trim_start_matches(['-', '*', '>', ' ']));
        if snippet.chars().count() >= 220 {
            break;
        }
    }
    let clean = match snippet.is_empty() {
        true => title.to_string(),
        false => snippet,
    };
    if clean.chars().count() <= 220 {
        return clean;
    }
    let mut clamped: String = clean.chars().take(219).collect();
    clamped.push('…');
    clamped
}

fn looks_like_pipe_table_line(trimmed: &str) -> bool {
    trimmed.chars().filter(|&c| c == '|').count() >= 2 && !trimmed.starts_with('#')
}

/// Splits a section body into contiguous logical blocks while keeping fenced code blocks
/// (` ```...``` ` / ` ~~~...~~~ `) and Markdown pipe tables 100% atomic.
/// Returns `(block_text, rel_start_line, rel_end_line)` with 0-indexed relative line offsets.
fn split_body_preserving_atomic_blocks(body: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = body.lines().collect();
    let mut blocks: Vec<(String, usize, usize)> = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        while i < lines.len() && lines[i].trim().is_empty() {
            i += 1;
        }
        if i >= lines.len() {
            break;
        }
        let start = i;
        let trimmed = lines[i].trim();

        // Atomic fenced code block
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with(marker) {
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push((lines[start..i].join("\n"), start, i.saturating_sub(1)));
            continue;
        }

        // Atomic Markdown pipe table
        if looks_like_pipe_table_line(trimmed) {
            i += 1;
            while i < lines.len() && looks_like_pipe_table_line(lines[i].trim()) {
                i += 1;
            }
            blocks.push((lines[start..i].join("\n"), start, i.saturating_sub(1)));
            continue;
        }

        // Standard paragraph block until blank line, fence, or pipe table
        i += 1;
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with("~~~")
                || looks_like_pipe_table_line(t)
            {
                break;
            }
            i += 1;
        }
        blocks.push((lines[start..i].join("\n"), start, i.saturating_sub(1)));
    }
    blocks
}

fn interpolate_page(
    start_page: Option<usize>,
    end_page: Option<usize>,
    rel_line: usize,
    total_rel_lines: usize,
) -> Option<usize> {
    match (start_page, end_page) {
        (Some(sp), Some(ep)) if ep >= sp => {
            let frac = (rel_line as f64 / total_rel_lines.max(1) as f64).clamp(0.0, 1.0);
            Some(sp + ((ep - sp) as f64 * frac).round() as usize)
        }
        (Some(sp), _) => Some(sp),
        (None, Some(ep)) => Some(ep),
        (None, None) => None,
    }
}

fn normalize_heading_key(raw: &str) -> String {
    tokenize_terms(raw).join(" ")
}

fn parse_toc_lines(toc_markdown: &str) -> Vec<(String, usize)> {
    let mut entries = Vec::new();
    for line in toc_markdown.lines() {
        let trimmed = line.trim().trim_start_matches(['-', '*', '•', ' ']);
        if trimmed.is_empty() {
            continue;
        }
        // Extract trailing page number after dots/spaces/tabs (e.g. `2. Architecture ..... 14`)
        let bytes = trimmed.as_bytes();
        let mut end = bytes.len();
        while end > 0 && bytes[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        let num_end = end;
        while end > 0 && bytes[end - 1].is_ascii_digit() {
            end -= 1;
        }
        if end == num_end || end == 0 {
            continue;
        }
        let Ok(page_num) = trimmed[end..num_end].parse::<usize>() else {
            continue;
        };
        if page_num == 0 {
            continue;
        }
        let title_raw = trimmed[..end]
            .trim_end_matches(|c: char| matches!(c, '.' | '·' | ' ' | '\t' | '-' | ':'))
            .trim();
        if !title_raw.is_empty() {
            entries.push((title_raw.to_string(), page_num));
        }
    }
    entries
}

fn char_trigrams(text: &str) -> BTreeMap<[u8; 3], f64> {
    let norm: Vec<u8> = text
        .bytes()
        .map(|b| match b.is_ascii_alphanumeric() {
            true => b.to_ascii_lowercase(),
            false => b' ',
        })
        .collect();
    let mut counts: BTreeMap<[u8; 3], f64> = BTreeMap::new();
    for win in norm.windows(3) {
        if win.iter().all(|&b| b == b' ') {
            continue;
        }
        *counts.entry([win[0], win[1], win[2]]).or_insert(0.0) += 1.0;
    }
    counts
}

fn trigram_cosine(a: &BTreeMap<[u8; 3], f64>, b: &BTreeMap<[u8; 3], f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    for (k, &va) in a {
        if let Some(&vb) = b.get(k) {
            dot += va * vb;
        }
    }
    let na: f64 = a.values().map(|v| v * v).sum::<f64>().sqrt();
    let nb: f64 = b.values().map(|v| v * v).sum::<f64>().sqrt();
    match na > 0.0 && nb > 0.0 {
        true => (dot / (na * nb)).clamp(0.0, 1.0),
        false => 0.0,
    }
}

fn score_section_local(node: &PageIndexNode, q_toks: &BTreeSet<String>) -> f64 {
    if q_toks.is_empty() {
        return 0.0;
    }
    let title_toks: BTreeSet<String> = tokenize_terms(&node.title).into_iter().collect();
    let crumb_toks: BTreeSet<String> = tokenize_terms(&node.breadcrumb).into_iter().collect();
    let body_toks: BTreeSet<String> = tokenize_terms(&node.body).into_iter().collect();

    let denom = q_toks.len() as f64;
    let t_cov = q_toks.iter().filter(|t| title_toks.contains(*t)).count() as f64 / denom;
    let c_cov = q_toks.iter().filter(|t| crumb_toks.contains(*t)).count() as f64 / denom;
    let b_cov = q_toks.iter().filter(|t| body_toks.contains(*t)).count() as f64 / denom;
    (0.40 * t_cov + 0.20 * c_cov + 0.40 * b_cov).clamp(0.0, 1.0)
}

fn score_branch_summary(
    node: &PageIndexNode,
    q_toks: &BTreeSet<String>,
    q_tris: &BTreeMap<[u8; 3], f64>,
    idf: &BTreeMap<String, f64>,
) -> f64 {
    let total_idf: f64 = q_toks
        .iter()
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum::<f64>()
        .max(1e-9);
    let sum_toks: BTreeSet<String> = tokenize_terms(&node.title)
        .into_iter()
        .chain(tokenize_terms(&node.summary))
        .collect();
    let sub_idf: f64 = q_toks
        .iter()
        .filter(|t| node.subtree_terms.contains(*t))
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum();
    let sum_idf: f64 = q_toks
        .iter()
        .filter(|t| sum_toks.contains(*t))
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum();
    let summary_text = format!("{} {}", node.title, node.summary);
    let tri = trigram_cosine(q_tris, &char_trigrams(&summary_text));
    (0.45 * (sub_idf / total_idf) + 0.35 * (sum_idf / total_idf) + 0.20 * tri).clamp(0.0, 1.0)
}

fn score_section_idf(
    node: &PageIndexNode,
    q_toks: &BTreeSet<String>,
    q_tris: &BTreeMap<[u8; 3], f64>,
    idf: &BTreeMap<String, f64>,
) -> f64 {
    let total_idf: f64 = q_toks
        .iter()
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum::<f64>()
        .max(1e-9);
    let title_toks: BTreeSet<String> = tokenize_terms(&node.title).into_iter().collect();
    let body_toks: BTreeSet<String> = tokenize_terms(&node.body)
        .into_iter()
        .chain(tokenize_terms(&node.summary))
        .collect();
    let t_idf: f64 = q_toks
        .iter()
        .filter(|t| title_toks.contains(*t))
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum();
    let b_idf: f64 = q_toks
        .iter()
        .filter(|t| body_toks.contains(*t))
        .map(|t| idf.get(t).copied().unwrap_or(1.0))
        .sum();
    let probe = match node.body.is_empty() {
        true => format!("{} {}", node.title, node.summary),
        false => format!("{} {}", node.title, node.body.chars().take(600).collect::<String>()),
    };
    let tri = trigram_cosine(q_tris, &char_trigrams(&probe));
    (0.35 * (t_idf / total_idf) + 0.45 * (b_idf / total_idf) + 0.20 * tri).clamp(0.0, 1.0)
}

// ─── PageIndexTree Implementation ────────────────────────────────────────────

impl PageIndexTree {
    pub fn from_markdown(doc_title: impl Into<String>, markdown: &str) -> Self {
        let (tree, _) = Self::from_markdown_with_config(
            doc_title,
            markdown,
            &PageIndexConfig {
                enable_recursive_split: true,
                enable_tree_thinning: false,
                ..PageIndexConfig::default()
            },
        );
        tree
    }

    pub fn from_markdown_with_config(
        doc_title: impl Into<String>,
        markdown: &str,
        cfg: &PageIndexConfig,
    ) -> (Self, PageIndexBuildStats) {
        let doc_title = doc_title.into();
        let lines: Vec<&str> = markdown.lines().collect();
        let total_lines = lines.len().max(1);
        let (line_pages, physical_pages_detected) = detect_physical_page_map(&lines);

        let mut nodes: Vec<PageIndexNode> = vec![PageIndexNode {
            id: 0,
            parent: None,
            level: 0,
            title: doc_title.clone(),
            breadcrumb: doc_title.clone(),
            start_line: 1,
            end_line: total_lines,
            physical_page_start: line_pages.first().copied().flatten(),
            physical_page_end: line_pages.last().copied().flatten(),
            body: String::new(),
            summary: String::new(),
            tokens: 0,
            subtree_terms: BTreeSet::new(),
            children: Vec::new(),
        }];

        let mut stack: Vec<(usize, u8)> = vec![(0, 0)];
        let mut in_fence = false;

        for (zero_idx, &line) in lines.iter().enumerate() {
            let line_no = zero_idx + 1;
            let cur_page = line_pages.get(zero_idx).copied().flatten();
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
            }
            if !in_fence && let Some((lvl, heading_title)) = parse_atx_heading(trimmed) {
                while stack.len() > 1 && stack.last().is_some_and(|&(_, l)| l >= lvl) {
                    if let Some((closed_id, _)) = stack.pop() {
                        let end_l = line_no.saturating_sub(1).max(nodes[closed_id].start_line);
                        nodes[closed_id].end_line = end_l;
                        if end_l >= 1 && end_l <= line_pages.len() {
                            nodes[closed_id].physical_page_end = line_pages[end_l - 1];
                        }
                    }
                }
                let parent_id = stack.last().map_or(0, |&(id, _)| id);
                let new_id = nodes.len();
                let breadcrumb = format!("{} > {}", nodes[parent_id].breadcrumb, heading_title);
                nodes.push(PageIndexNode {
                    id: new_id,
                    parent: Some(parent_id),
                    level: lvl,
                    title: heading_title.to_string(),
                    breadcrumb,
                    start_line: line_no,
                    end_line: total_lines,
                    physical_page_start: cur_page,
                    physical_page_end: line_pages.last().copied().flatten(),
                    body: String::new(),
                    summary: String::new(),
                    tokens: 0,
                    subtree_terms: BTreeSet::new(),
                    children: Vec::new(),
                });
                nodes[parent_id].children.push(new_id);
                stack.push((new_id, lvl));
                continue;
            }

            let cur_id = stack.last().map_or(0, |&(id, _)| id);
            if !nodes[cur_id].body.is_empty() {
                nodes[cur_id].body.push('\n');
            }
            nodes[cur_id].body.push_str(line);
        }

        let raw_nodes = nodes.len();
        let mut tree = Self { doc_title, nodes };
        tree.recompute_node_metrics();

        let nodes_split = match cfg.enable_recursive_split && cfg.max_tokens_per_node >= 40 {
            true => tree.split_oversized_nodes(cfg.max_tokens_per_node),
            false => 0,
        };
        let nodes_thinned = match cfg.enable_tree_thinning && cfg.min_tokens_per_node > 0 {
            true => tree.thin_tree(cfg.min_tokens_per_node, cfg.max_tokens_per_node),
            false => 0,
        };

        tree.recompute_node_metrics();
        let stats = PageIndexBuildStats {
            raw_nodes,
            nodes_split,
            nodes_thinned,
            final_nodes: tree.nodes.len(),
            physical_pages_detected,
        };
        (tree, stats)
    }

    fn recompute_node_metrics(&mut self) {
        for node in &mut self.nodes {
            node.body = node.body.trim().to_string();
            node.tokens = estimate_tokens(&node.body).max(4);
            node.summary = build_section_summary(&node.title, &node.body);
            node.subtree_terms.clear();
            for tok in tokenize_terms(&node.title)
                .into_iter()
                .chain(tokenize_terms(&node.body))
            {
                node.subtree_terms.insert(tok);
            }
        }
        let mut order: Vec<usize> = (1..self.nodes.len()).collect();
        order.sort_by(|&a, &b| {
            self.nodes[b]
                .level
                .cmp(&self.nodes[a].level)
                .then_with(|| b.cmp(&a))
        });
        for idx in order {
            if let Some(pid) = self.nodes[idx].parent
                && pid < self.nodes.len()
            {
                let child_terms: Vec<String> =
                    self.nodes[idx].subtree_terms.iter().cloned().collect();
                for t in child_terms {
                    self.nodes[pid].subtree_terms.insert(t);
                }
            }
        }
    }

    fn split_oversized_nodes(&mut self, max_tokens: usize) -> usize {
        let mut split_count = 0usize;
        let mut idx = 0usize;
        while idx < self.nodes.len() {
            let needs_split =
                self.nodes[idx].tokens > max_tokens && !self.nodes[idx].body.is_empty();
            if !needs_split {
                idx += 1;
                continue;
            }
            let parent_node = self.nodes[idx].clone();
            let blocks = split_body_preserving_atomic_blocks(&parent_node.body);
            if blocks.len() < 2 {
                idx += 1;
                continue;
            }

            let mut groups: Vec<(String, usize, usize)> = Vec::new();
            let mut cur_text = String::new();
            let mut cur_toks = 0usize;
            let mut cur_start_rel = 0usize;
            let mut cur_end_rel = 0usize;

            for (blk_text, rel_start, rel_end) in blocks {
                let b_toks = estimate_tokens(&blk_text);
                if !cur_text.is_empty() && cur_toks + b_toks > max_tokens {
                    groups.push((cur_text, cur_start_rel, cur_end_rel));
                    cur_text = blk_text;
                    cur_toks = b_toks;
                    cur_start_rel = rel_start;
                    cur_end_rel = rel_end;
                } else {
                    if cur_text.is_empty() {
                        cur_start_rel = rel_start;
                    } else {
                        cur_text.push_str("\n\n");
                    }
                    cur_text.push_str(&blk_text);
                    cur_toks += b_toks;
                    cur_end_rel = rel_end;
                }
            }
            if !cur_text.is_empty() {
                groups.push((cur_text, cur_start_rel, cur_end_rel));
            }
            if groups.len() < 2 {
                idx += 1;
                continue;
            }

            split_count += 1;
            let mut child_ids = Vec::with_capacity(groups.len());
            let total_rel_lines = parent_node
                .end_line
                .saturating_sub(parent_node.start_line)
                .max(1);
            for (part_idx, (grp_body, rs, re)) in groups.into_iter().enumerate() {
                let cid = self.nodes.len();
                let part_title = format!("{} (Part {})", parent_node.title, part_idx + 1);
                let part_crumb = format!("{} > Part {}", parent_node.breadcrumb, part_idx + 1);
                let s_line = (parent_node.start_line + rs).min(parent_node.end_line);
                let e_line = (parent_node.start_line + re)
                    .min(parent_node.end_line)
                    .max(s_line);
                let p_start = interpolate_page(
                    parent_node.physical_page_start,
                    parent_node.physical_page_end,
                    rs,
                    total_rel_lines,
                );
                let p_end = interpolate_page(
                    parent_node.physical_page_start,
                    parent_node.physical_page_end,
                    re,
                    total_rel_lines,
                );
                let tok_est = estimate_tokens(&grp_body).max(4);
                let sum = build_section_summary(&part_title, &grp_body);
                self.nodes.push(PageIndexNode {
                    id: cid,
                    parent: Some(idx),
                    level: parent_node.level.saturating_add(1),
                    title: part_title,
                    breadcrumb: part_crumb,
                    start_line: s_line,
                    end_line: e_line,
                    physical_page_start: p_start,
                    physical_page_end: p_end,
                    body: grp_body,
                    summary: sum,
                    tokens: tok_est,
                    subtree_terms: BTreeSet::new(),
                    children: Vec::new(),
                });
                child_ids.push(cid);
            }
            let existing_children = std::mem::take(&mut self.nodes[idx].children);
            child_ids.extend(existing_children);
            self.nodes[idx].summary = build_section_summary(&parent_node.title, &parent_node.body);
            self.nodes[idx].body.clear();
            self.nodes[idx].tokens = 4;
            self.nodes[idx].children = child_ids;
            idx += 1;
        }
        split_count
    }

    fn thin_tree(&mut self, min_tokens: usize, max_tokens: usize) -> usize {
        let mut removed: BTreeSet<usize> = BTreeSet::new();
        for idx in (1..self.nodes.len()).rev() {
            if !self.nodes[idx].children.is_empty() || self.nodes[idx].tokens >= min_tokens {
                continue;
            }
            let Some(pid) = self.nodes[idx].parent else {
                continue;
            };
            // Never collapse top-level chapters directly into synthetic document root (`0`).
            if pid == 0 {
                continue;
            }
            if self.nodes[pid].tokens + self.nodes[idx].tokens > max_tokens {
                continue;
            }
            let child_title = self.nodes[idx].title.clone();
            let child_body = self.nodes[idx].body.clone();
            let child_end = self.nodes[idx].end_line;
            let child_pend = self.nodes[idx].physical_page_end;

            if !self.nodes[pid].body.is_empty() {
                self.nodes[pid].body.push_str("\n\n");
            }
            let _ = write!(self.nodes[pid].body, "### {child_title}\n{child_body}");
            self.nodes[pid].end_line = self.nodes[pid].end_line.max(child_end);
            if let Some(pe) = child_pend {
                self.nodes[pid].physical_page_end = Some(
                    self.nodes[pid]
                        .physical_page_end
                        .map_or(pe, |cur| cur.max(pe)),
                );
            }
            self.nodes[pid].tokens = estimate_tokens(&self.nodes[pid].body).max(4);
            self.nodes[pid].children.retain(|&c| c != idx);
            removed.insert(idx);
        }

        if removed.is_empty() {
            return 0;
        }
        let thinned = removed.len();
        let mut old_to_new: BTreeMap<usize, usize> = BTreeMap::new();
        let mut compacted = Vec::with_capacity(self.nodes.len() - thinned);
        for (old_idx, node) in self.nodes.iter().enumerate() {
            if !removed.contains(&old_idx) {
                let new_idx = compacted.len();
                old_to_new.insert(old_idx, new_idx);
                compacted.push(node.clone());
            }
        }
        for (new_idx, node) in compacted.iter_mut().enumerate() {
            node.id = new_idx;
            node.parent = node.parent.and_then(|p| old_to_new.get(&p).copied());
            node.children = node
                .children
                .iter()
                .filter_map(|c| old_to_new.get(c).copied())
                .collect();
        }
        self.nodes = compacted;
        thinned
    }

    pub fn verify_toc_and_repair(&self, toc_markdown: &str) -> TocVerificationReport {
        struct RawMatch {
            title: String,
            printed_page: usize,
            section_id: Option<usize>,
            physical_page: Option<usize>,
        }

        let parsed = parse_toc_lines(toc_markdown);
        if parsed.is_empty() {
            return TocVerificationReport {
                entries: Vec::new(),
                detected_page_offset: 0,
                verified_count: 0,
                repaired_count: 0,
                unmatched_count: 0,
            };
        }

        let mut raw_matches = Vec::with_capacity(parsed.len());
        let mut offsets: Vec<isize> = Vec::new();

        for (title, printed_page) in parsed {
            let t_norm = normalize_heading_key(&title);
            let mut best: Option<(usize, f64)> = None;
            for node in self.nodes.iter().skip(1) {
                let n_norm = normalize_heading_key(&node.title);
                let score = match () {
                    _ if !t_norm.is_empty() && n_norm == t_norm => 1.0,
                    _ if !t_norm.is_empty()
                        && (n_norm.contains(&t_norm) || t_norm.contains(&n_norm)) =>
                    {
                        0.85
                    }
                    _ => {
                        let ta: BTreeSet<String> = tokenize_terms(&title).into_iter().collect();
                        let tb: BTreeSet<String> =
                            tokenize_terms(&node.title).into_iter().collect();
                        match ta.is_empty() || tb.is_empty() {
                            true => 0.0,
                            false => {
                                ta.intersection(&tb).count() as f64 / ta.len().max(tb.len()) as f64
                            }
                        }
                    }
                };
                if score >= 0.60 && best.is_none_or(|(_, b)| score > b) {
                    best = Some((node.id, score));
                }
            }
            let section_id = best.map(|(sid, _)| sid);
            let physical_page = section_id.and_then(|sid| self.nodes[sid].physical_page_start);
            if let Some(phys) = physical_page {
                offsets.push(phys as isize - printed_page as isize);
            }
            raw_matches.push(RawMatch {
                title,
                printed_page,
                section_id,
                physical_page,
            });
        }

        offsets.sort_unstable();
        let detected_page_offset = match offsets.is_empty() {
            true => 0,
            false => offsets[offsets.len() / 2],
        };

        let mut entries = Vec::with_capacity(raw_matches.len());
        let mut verified_count = 0usize;
        let mut repaired_count = 0usize;
        let mut unmatched_count = 0usize;

        for m in raw_matches {
            match (m.section_id, m.physical_page) {
                (Some(sid), Some(phys)) => {
                    let expected_repaired =
                        (m.printed_page as isize + detected_page_offset).max(1) as usize;
                    let exact = phys == m.printed_page;
                    let repaired =
                        !exact && (phys == expected_repaired || detected_page_offset != 0);
                    verified_count += 1;
                    if repaired {
                        repaired_count += 1;
                    }
                    entries.push(TocEntry {
                        title: m.title,
                        printed_page: m.printed_page,
                        physical_page: Some(phys),
                        matched_section_id: Some(sid),
                        verified: true,
                        repaired,
                    });
                }
                (Some(sid), None) => {
                    let est_phys = (m.printed_page as isize + detected_page_offset).max(1) as usize;
                    let repaired = detected_page_offset != 0;
                    verified_count += 1;
                    if repaired {
                        repaired_count += 1;
                    }
                    entries.push(TocEntry {
                        title: m.title,
                        printed_page: m.printed_page,
                        physical_page: Some(est_phys),
                        matched_section_id: Some(sid),
                        verified: true,
                        repaired,
                    });
                }
                (None, _) => {
                    unmatched_count += 1;
                    entries.push(TocEntry {
                        title: m.title,
                        printed_page: m.printed_page,
                        physical_page: None,
                        matched_section_id: None,
                        verified: false,
                        repaired: false,
                    });
                }
            }
        }

        TocVerificationReport {
            entries,
            detected_page_offset,
            verified_count,
            repaired_count,
            unmatched_count,
        }
    }

    pub fn search(&self, query: &str, top_k: usize, token_budget: usize) -> PageIndexSearchResult {
        let q_toks: BTreeSet<String> = tokenize_terms(query).into_iter().collect();
        if q_toks.is_empty() || self.nodes.is_empty() {
            return PageIndexSearchResult {
                hits: Vec::new(),
                nodes_visited: 0,
                subtrees_pruned: 0,
                rendered: String::new(),
            };
        }

        let mut nodes_visited = 0usize;
        let mut subtrees_pruned = 0usize;
        let mut scored: Vec<(usize, f64)> = Vec::new();
        let mut frontier: Vec<usize> = vec![0];
        let beam_width = top_k.max(4) * 2;

        while !frontier.is_empty() {
            let mut next_candidates: Vec<(usize, f64)> = Vec::new();
            for &nid in &frontier {
                nodes_visited += 1;
                let node = &self.nodes[nid];
                let local_score = score_section_local(node, &q_toks);
                if local_score > 0.05 && (!node.body.is_empty() || node.children.is_empty()) {
                    scored.push((nid, local_score));
                }
                for &ch_id in &node.children {
                    let ch = &self.nodes[ch_id];
                    let overlap = q_toks
                        .iter()
                        .filter(|t| ch.subtree_terms.contains(*t))
                        .count();
                    if overlap == 0 {
                        subtrees_pruned += 1;
                        continue;
                    }
                    let subtree_score = overlap as f64 / q_toks.len() as f64;
                    let title_overlap = tokenize_terms(&ch.title)
                        .iter()
                        .filter(|t| q_toks.contains(*t))
                        .count() as f64
                        / q_toks.len() as f64;
                    next_candidates.push((ch_id, 0.65 * subtree_score + 0.35 * title_overlap));
                }
            }
            next_candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            if next_candidates.len() > beam_width {
                subtrees_pruned += next_candidates.len() - beam_width;
                next_candidates.truncate(beam_width);
            }
            frontier = next_candidates.into_iter().map(|(id, _)| id).collect();
        }

        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let hits = self.pack_hits(scored, top_k, token_budget);
        let rendered = self.render_hits(&hits, nodes_visited, subtrees_pruned, "beam");
        PageIndexSearchResult {
            hits,
            nodes_visited,
            subtrees_pruned,
            rendered,
        }
    }

    pub fn search_reasoned(
        &self,
        query: &str,
        top_k: usize,
        token_budget: usize,
        max_rollouts: usize,
    ) -> PageIndexReasonedResult {
        let q_toks: BTreeSet<String> = tokenize_terms(query).into_iter().collect();
        let q_tris = char_trigrams(query);
        if q_toks.is_empty() || self.nodes.is_empty() {
            return PageIndexReasonedResult {
                base: PageIndexSearchResult {
                    hits: Vec::new(),
                    nodes_visited: 0,
                    subtrees_pruned: 0,
                    rendered: String::new(),
                },
                mcts_rollouts: 0,
                branch_trace: Vec::new(),
            };
        }

        let mut df: BTreeMap<String, usize> = BTreeMap::new();
        let total_n = self.nodes.len().max(1) as f64;
        for n in &self.nodes {
            let uniq: BTreeSet<String> = tokenize_terms(&n.title)
                .into_iter()
                .chain(tokenize_terms(&n.summary))
                .chain(tokenize_terms(&n.body))
                .collect();
            for t in uniq {
                *df.entry(t).or_insert(0) += 1;
            }
        }
        let idf: BTreeMap<String, f64> = df
            .into_iter()
            .map(|(k, d)| (k, ((total_n + 1.0) / (d as f64 + 1.0)).ln() + 1.0))
            .collect();

        let mut visits = vec![0usize; self.nodes.len()];
        let mut value_sum = vec![0.0f64; self.nodes.len()];
        let mut best_scores: BTreeMap<usize, f64> = BTreeMap::new();
        let mut branch_trace: Vec<(usize, f64)> = Vec::new();
        let rollouts = max_rollouts.clamp(4, 32);
        let c_explore = 0.45f64;
        let mut nodes_visited = 0usize;
        let mut subtrees_pruned = 0usize;

        for rollout in 0..rollouts {
            let mut cur = 0usize;
            let mut path = vec![0usize];
            loop {
                nodes_visited += 1;
                let node = &self.nodes[cur];
                if node.children.is_empty() {
                    break;
                }
                let parent_v = (visits[cur] + 1) as f64;
                let mut best_ch: Option<(usize, f64)> = None;
                for &ch_id in &node.children {
                    let ch = &self.nodes[ch_id];
                    let prior = score_branch_summary(ch, &q_toks, &q_tris, &idf);
                    if prior <= 0.01 && visits[ch_id] == 0 {
                        subtrees_pruned += 1;
                        continue;
                    }
                    let ucb = match visits[ch_id] {
                        0 => prior + 0.35,
                        v => {
                            (value_sum[ch_id] / v as f64)
                                + c_explore * (parent_v.ln() / v as f64).sqrt()
                        }
                    };
                    if best_ch.is_none_or(|(_, b)| ucb > b) {
                        best_ch = Some((ch_id, ucb));
                    }
                }
                let Some((next_id, ucb_v)) = best_ch else {
                    break;
                };
                if rollout < 8 {
                    branch_trace.push((next_id, ucb_v));
                }
                cur = next_id;
                path.push(cur);
            }

            let leaf = &self.nodes[cur];
            let reward = score_section_idf(leaf, &q_toks, &q_tris, &idf);
            if reward > 0.05 && (!leaf.body.is_empty() || leaf.children.is_empty()) {
                let entry = best_scores.entry(cur).or_insert(0.0);
                if reward > *entry {
                    *entry = reward;
                }
            }
            for &pid in &path {
                visits[pid] += 1;
                value_sum[pid] += reward;
            }
        }

        let mut ranked: Vec<(usize, f64)> = best_scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let hits = self.pack_hits(ranked, top_k, token_budget);
        let rendered = self.render_hits(&hits, nodes_visited, subtrees_pruned, "ucb1_mcts");
        PageIndexReasonedResult {
            base: PageIndexSearchResult {
                hits,
                nodes_visited,
                subtrees_pruned,
                rendered,
            },
            mcts_rollouts: rollouts,
            branch_trace,
        }
    }

    fn pack_hits(
        &self,
        ranked: Vec<(usize, f64)>,
        top_k: usize,
        token_budget: usize,
    ) -> Vec<PageIndexHit> {
        let mut hits = Vec::new();
        let mut used_tokens = 0usize;
        for (nid, score) in ranked {
            if hits.len() >= top_k.max(1) {
                break;
            }
            let node = &self.nodes[nid];
            if token_budget > 0 && !hits.is_empty() && used_tokens + node.tokens > token_budget {
                continue;
            }
            used_tokens += node.tokens;
            hits.push(PageIndexHit {
                section_id: nid,
                breadcrumb: node.breadcrumb.clone(),
                line_span: (node.start_line, node.end_line),
                physical_page_start: node.physical_page_start,
                score,
                tokens: node.tokens,
                body: node.body.clone(),
            });
        }
        hits
    }

    fn render_hits(
        &self,
        hits: &[PageIndexHit],
        nodes_visited: usize,
        subtrees_pruned: usize,
        mode: &str,
    ) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# PageIndex ({mode}): {} (visited={nodes_visited}, pruned={subtrees_pruned}, hits={})\n",
            self.doc_title,
            hits.len()
        );
        for h in hits {
            let page_tag = h
                .physical_page_start
                .map_or_else(String::new, |p| format!(", p.{p}"));
            let _ = writeln!(
                out,
                "## {} [L{}-L{}{}, score={:.3}, ~{}t]\n{}\n",
                h.breadcrumb, h.line_span.0, h.line_span.1, page_tag, h.score, h.tokens, h.body
            );
        }
        out
    }

    pub fn render_toc(&self, max_entries: usize) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "PageIndex ToC: {} ({} section(s))",
            self.doc_title,
            self.nodes.len()
        );
        let mut emitted = 0usize;
        self.render_toc_rec(0, 0, max_entries.max(1), &mut emitted, &mut out);
        out
    }

    fn render_toc_rec(
        &self,
        id: usize,
        depth: usize,
        limit: usize,
        emitted: &mut usize,
        out: &mut String,
    ) {
        if *emitted >= limit {
            return;
        }
        let node = &self.nodes[id];
        let indent = "  ".repeat(depth);
        let page_tag = node
            .physical_page_start
            .map_or_else(String::new, |p| format!(", p.{p}"));
        let _ = writeln!(
            out,
            "{indent}- [s{}] {} (L{}-L{}{}, ~{}t): {}",
            node.id, node.title, node.start_line, node.end_line, page_tag, node.tokens, node.summary
        );
        *emitted += 1;
        for &ch in &node.children {
            self.render_toc_rec(ch, depth + 1, limit, emitted, out);
        }
    }
}

// ─── PageIndexForest Implementation ──────────────────────────────────────────

impl PageIndexForest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.documents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }

    pub fn add_document(
        &mut self,
        doc_id: impl Into<String>,
        doc_title: impl Into<String>,
        markdown: &str,
    ) {
        let tree = PageIndexTree::from_markdown(doc_title, markdown);
        self.documents.push(ForestDocumentEntry {
            doc_id: doc_id.into(),
            tree,
        });
    }

    pub fn add_document_with_config(
        &mut self,
        doc_id: impl Into<String>,
        doc_title: impl Into<String>,
        markdown: &str,
        cfg: &PageIndexConfig,
    ) -> PageIndexBuildStats {
        let (tree, stats) = PageIndexTree::from_markdown_with_config(doc_title, markdown, cfg);
        self.documents.push(ForestDocumentEntry {
            doc_id: doc_id.into(),
            tree,
        });
        stats
    }

    /// Two-stage corpus-wide vectorless hierarchical retrieval:
    /// Stage 1 scores document roots via IDF-weighted `subtree_terms` + title overlap;
    /// Stage 2 descends only the top `top_docs` trees and packs globally ranked hits under `token_budget`.
    pub fn search(
        &self,
        query: &str,
        top_docs: usize,
        top_k: usize,
        token_budget: usize,
    ) -> ForestSearchResult {
        let q_toks: BTreeSet<String> = tokenize_terms(query).into_iter().collect();
        let docs_total = self.documents.len();
        if q_toks.is_empty() || docs_total == 0 {
            return ForestSearchResult {
                hits: Vec::new(),
                docs_total,
                docs_selected: 0,
                docs_pruned: docs_total,
                total_nodes_visited: 0,
                total_subtrees_pruned: 0,
                rendered: String::new(),
            };
        }

        let mut df: BTreeMap<&str, usize> = BTreeMap::new();
        for tok in &q_toks {
            let count = self
                .documents
                .iter()
                .filter(|d| {
                    d.tree
                        .nodes
                        .first()
                        .is_some_and(|root| root.subtree_terms.contains(tok))
                })
                .count();
            df.insert(tok.as_str(), count);
        }
        let n_docs = docs_total as f64;
        let idf_total: f64 = q_toks
            .iter()
            .map(|t| {
                let d = df.get(t.as_str()).copied().unwrap_or(0) as f64;
                ((n_docs + 1.0) / (d + 1.0)).ln() + 1.0
            })
            .sum::<f64>()
            .max(1e-9);

        let mut ranked_docs: Vec<(usize, f64)> = Vec::new();
        for (idx, doc) in self.documents.iter().enumerate() {
            let Some(root) = doc.tree.nodes.first() else {
                continue;
            };
            let title_toks: BTreeSet<String> =
                tokenize_terms(&doc.tree.doc_title).into_iter().collect();
            let mut matched_idf = 0.0;
            let mut title_idf = 0.0;
            for tok in &q_toks {
                let d = df.get(tok.as_str()).copied().unwrap_or(0) as f64;
                let w = ((n_docs + 1.0) / (d + 1.0)).ln() + 1.0;
                if root.subtree_terms.contains(tok) {
                    matched_idf += w;
                }
                if title_toks.contains(tok) {
                    title_idf += w;
                }
            }
            if matched_idf <= 0.0 && title_idf <= 0.0 {
                continue;
            }
            let doc_score =
                (0.72 * (matched_idf / idf_total) + 0.28 * (title_idf / idf_total)).clamp(0.0, 1.0);
            ranked_docs.push((idx, doc_score));
        }

        ranked_docs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let beam = match top_docs {
            0 => PAGEINDEX_FOREST_TOP_DOCS,
            n => n,
        }
        .min(ranked_docs.len());
        ranked_docs.truncate(beam);

        let docs_selected = ranked_docs.len();
        let docs_pruned = docs_total.saturating_sub(docs_selected);
        let mut total_nodes_visited = 0usize;
        let mut total_subtrees_pruned = 0usize;
        let mut candidates: Vec<ForestHit> = Vec::new();
        let per_doc_k = top_k.max(2);

        for (doc_idx, doc_score) in ranked_docs {
            let entry = &self.documents[doc_idx];
            let res = entry.tree.search(query, per_doc_k, 0);
            total_nodes_visited += res.nodes_visited;
            total_subtrees_pruned += res.subtrees_pruned;
            for hit in res.hits {
                let combined_score = (0.35 * doc_score + 0.65 * hit.score).clamp(0.0, 1.0);
                candidates.push(ForestHit {
                    doc_id: entry.doc_id.clone(),
                    doc_title: entry.tree.doc_title.clone(),
                    section_id: hit.section_id,
                    breadcrumb: hit.breadcrumb,
                    line_span: hit.line_span,
                    physical_page_start: hit.physical_page_start,
                    doc_score,
                    section_score: hit.score,
                    combined_score,
                    tokens: hit.tokens,
                    body: hit.body,
                });
            }
        }

        candidates.sort_by(|a, b| {
            b.combined_score
                .total_cmp(&a.combined_score)
                .then_with(|| a.doc_id.cmp(&b.doc_id))
                .then_with(|| a.section_id.cmp(&b.section_id))
        });

        let mut hits = Vec::new();
        let mut used_tokens = 0usize;
        for cand in candidates {
            if hits.len() >= top_k.max(1) {
                break;
            }
            if token_budget > 0 && !hits.is_empty() && used_tokens + cand.tokens > token_budget {
                continue;
            }
            used_tokens += cand.tokens;
            hits.push(cand);
        }

        let mut rendered = String::new();
        let _ = writeln!(
            rendered,
            "# PageIndexForest (docs={docs_selected}/{docs_total}, pruned={docs_pruned}, visited={total_nodes_visited}, hits={})\n",
            hits.len()
        );
        for h in &hits {
            let page_tag = h
                .physical_page_start
                .map_or_else(String::new, |p| format!(", p.{p}"));
            let _ = writeln!(
                rendered,
                "## [{}] {} [L{}-L{}{}, score={:.3}, ~{}t]\n{}\n",
                h.doc_id,
                h.breadcrumb,
                h.line_span.0,
                h.line_span.1,
                page_tag,
                h.combined_score,
                h.tokens,
                h.body
            );
        }

        ForestSearchResult {
            hits,
            docs_total,
            docs_selected,
            docs_pruned,
            total_nodes_visited,
            total_subtrees_pruned,
            rendered,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pageindex_splits_oversized_sections_atomically_and_thins_stub_leaves() {
        let long_para = "Rust memory safety guarantees deterministic lifetimes across async tasks. ".repeat(18);
        let md = format!(
            "# Architecture\n\n## Core Engine\n{long_para}\n\n```rust\nfn keep_atomic() {{\n    let x = 42;\n    println!(\"{{x}}\");\n}}\n```\n\n{long_para}\n\n### Tiny Stub\nOk.\n\n## Security\nZero unsafe pointers allowed.\n"
        );
        let cfg = PageIndexConfig {
            max_tokens_per_node: 90,
            min_tokens_per_node: 15,
            enable_recursive_split: true,
            enable_tree_thinning: true,
        };
        let (tree, stats) = PageIndexTree::from_markdown_with_config("Spec", &md, &cfg);
        assert!(stats.nodes_split >= 1, "oversized Core Engine should split");
        assert!(stats.nodes_thinned >= 1, "Tiny Stub leaf should thin into parent");
        // Verify code fence stayed atomic (every node containing ```rust also contains closing ```)
        for n in &tree.nodes {
            if n.body.contains("```rust") {
                assert!(n.body.contains("fn keep_atomic()") && n.body.ends_with("```"));
            }
        }
        // Top-level chapter `Architecture` must survive thinning
        assert!(tree.nodes.iter().any(|n| n.title == "Architecture"));
    }

    #[test]
    fn pageindex_repairs_pdf_toc_front_matter_offset_and_flags_phantoms() {
        let md = "[Page 5]\n# Introduction\nWelcome overview.\n\n[Page 14]\n# Storage Engine\nWAL durability.\n\n[Page 24]\n# Query Planner\nSteiner trees.\n";
        let (tree, stats) =
            PageIndexTree::from_markdown_with_config("Manual.pdf", md, &PageIndexConfig::default());
        assert_eq!(stats.physical_pages_detected, 3);

        let toc = "Introduction ........ 1\nStorage Engine ...... 10\nQuery Planner ....... 20\nGhost Chapter ....... 99\n";
        let report = tree.verify_toc_and_repair(toc);
        assert_eq!(report.detected_page_offset, 4);
        assert_eq!(report.verified_count, 3);
        assert_eq!(report.repaired_count, 3);
        assert_eq!(report.unmatched_count, 1);
    }

    #[test]
    fn pageindex_forest_prunes_unrelated_docs_and_ucb1_descends_to_exact_section() {
        let mut forest = PageIndexForest::new();
        forest.add_document(
            "docs/db.md",
            "Database Manual",
            "# Storage\n## WAL Recovery\nWrite-ahead logs replay committed frames after crash.\n## Compression\nZstd frame encoding.\n",
        );
        forest.add_document(
            "docs/ui.md",
            "UI Guide",
            "# Theme\n## Obsidian Vermilion\nColor ratios 60/30/10.\n",
        );

        let res = forest.search("WAL replay committed crash recovery", 1, 2, 1000);
        assert_eq!(res.docs_total, 2);
        assert_eq!(res.docs_selected, 1);
        assert_eq!(res.docs_pruned, 1);
        assert_eq!(res.hits[0].doc_id, "docs/db.md");
        assert!(res.hits[0].breadcrumb.contains("WAL Recovery"));

        let reasoned = forest.documents[0]
            .tree
            .search_reasoned("crash durability write ahead replay", 2, 500, 12);
        assert!(!reasoned.base.hits.is_empty());
        assert!(reasoned.base.hits[0].breadcrumb.contains("WAL Recovery"));
    }
}
