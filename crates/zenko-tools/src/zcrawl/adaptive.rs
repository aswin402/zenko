//! Scrapling-inspired pure-Rust adaptive element fingerprinting, SQLite persistence,
//! structural similarity scoring, self-healing element relocation, and `find_similar`
//! peer element discovery — zero regex, zero external crates.

use crate::zcrawl::dom::{DomTree, looks_hashed_token};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use zenko_core::{
    ZCRAWL_ADAPTIVE_MAX_CANDIDATES, ZCRAWL_ADAPTIVE_PEER_BAND, ZCRAWL_ADAPTIVE_STABLE_ATTRS,
    ZCRAWL_ADAPTIVE_WEIGHT_ATTRS, ZCRAWL_ADAPTIVE_WEIGHT_CLASSES, ZCRAWL_ADAPTIVE_WEIGHT_PARENT,
    ZCRAWL_ADAPTIVE_WEIGHT_PATH, ZCRAWL_ADAPTIVE_WEIGHT_SIBLINGS, ZCRAWL_ADAPTIVE_WEIGHT_TAG,
    ZCRAWL_ADAPTIVE_WEIGHT_TEXT, ZCRAWL_KV_ADAPTIVE_PREFIX,
};
use zenko_memory::SqliteStore;
use zenko_memory::algorithms::tokenize_terms;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextShape {
    Empty,
    Numeric,
    Currency,
    Url,
    ShortLabel,
    Prose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElementFingerprint {
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub stable_attrs: BTreeMap<String, String>,
    pub parent_tag: Option<String>,
    pub parent_classes: Vec<String>,
    pub grandparent_tag: Option<String>,
    pub prev_sibling_tag: Option<String>,
    pub next_sibling_tag: Option<String>,
    pub path_tags: Vec<String>,
    pub text_shape: TextShape,
    pub text_tokens: Vec<String>,
    pub original_selector: String,
}

#[derive(Debug, Clone)]
pub struct RelocatedMatch {
    pub node_id: usize,
    pub score: f32,
    pub generated_selector: String,
}

impl ElementFingerprint {
    /// Captures a stable structural & contextual fingerprint for `node_id` in `dom`.
    pub fn capture(dom: &DomTree, node_id: usize, original_selector: &str) -> Option<Self> {
        let node = dom.node(node_id)?;
        if !node.is_element() {
            return None;
        }
        let id = node
            .attrs
            .get("id")
            .filter(|s| !s.is_empty() && !looks_hashed_token(s))
            .cloned();
        let classes = filter_stable_classes(&node.classes);
        let mut stable_attrs = BTreeMap::new();
        for &attr_key in ZCRAWL_ADAPTIVE_STABLE_ATTRS {
            if let Some(val) = node.attrs.get(attr_key)
                && !val.is_empty()
            {
                stable_attrs.insert(attr_key.to_string(), val.clone());
            }
        }

        let parent_node = node.parent.and_then(|pid| dom.node(pid)).filter(|p| p.is_element());
        let parent_tag = parent_node.map(|p| p.tag.clone());
        let parent_classes = parent_node
            .map(|p| filter_stable_classes(&p.classes))
            .unwrap_or_default();
        let grandparent_tag = parent_node
            .and_then(|p| p.parent)
            .and_then(|gpid| dom.node(gpid))
            .filter(|g| g.is_element())
            .map(|g| g.tag.clone());

        let prev_sibling_tag = dom
            .prev_element_sibling(node_id)
            .and_then(|sid| dom.node(sid))
            .map(|n| n.tag.clone());
        let next_sibling_tag = dom
            .next_element_sibling(node_id)
            .and_then(|sid| dom.node(sid))
            .map(|n| n.tag.clone());

        let mut path_tags = Vec::new();
        let mut cur = node.parent;
        while let Some(anc) = cur {
            let Some(anc_node) = dom.node(anc) else {
                break;
            };
            if !anc_node.is_element() || path_tags.len() >= 6 {
                break;
            }
            path_tags.push(anc_node.tag.clone());
            cur = anc_node.parent;
        }

        let text = dom.text_content(node_id);
        let text_shape = classify_text_shape(&text);
        let text_tokens: Vec<String> = tokenize_terms(&text).into_iter().take(8).collect();

        Some(Self {
            tag: node.tag.clone(),
            id,
            classes,
            stable_attrs,
            parent_tag,
            parent_classes,
            grandparent_tag,
            prev_sibling_tag,
            next_sibling_tag,
            path_tags,
            text_shape,
            text_tokens,
            original_selector: original_selector.to_string(),
        })
    }
}

/// Computes normalized multi-feature structural similarity in `[0.0, 1.0]` between a saved
/// `ElementFingerprint` and a candidate node in a redesigned DOM.
pub fn similarity_score(fp: &ElementFingerprint, dom: &DomTree, candidate_id: usize) -> f32 {
    let Some(cand) = dom.node(candidate_id) else {
        return 0.0;
    };
    if !cand.is_element() {
        return 0.0;
    }

    let mut weighted_sum = 0.0f32;
    let mut active_weight = 0.0f32;

    // 1. Tag similarity (exact = 1.0, same semantic family = 0.45)
    active_weight += ZCRAWL_ADAPTIVE_WEIGHT_TAG;
    weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_TAG * tag_similarity(&fp.tag, &cand.tag);

    // 2. Stable ID & semantic attributes (`role`, `itemprop`, `data-testid`, `aria-label`, etc.)
    if fp.id.is_some() || !fp.stable_attrs.is_empty() {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_ATTRS;
        let mut hits = 0.0f32;
        let mut total = 0.0f32;
        if let Some(ref saved_id) = fp.id {
            total += 1.5;
            if cand.attrs.get("id").map(String::as_str) == Some(saved_id.as_str()) {
                hits += 1.5;
            }
        }
        for (k, v) in &fp.stable_attrs {
            total += 1.0;
            if let Some(cv) = cand.attrs.get(k) {
                hits += match cv == v {
                    true => 1.0,
                    false => 0.35 * char_bigram_dice(v, cv),
                };
            }
        }
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_ATTRS * (hits / total.max(1.0));
    }

    // 3. Stable CSS classes Jaccard + partial stem overlap
    if !fp.classes.is_empty() {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_CLASSES;
        let cand_classes = filter_stable_classes(&cand.classes);
        let jacc = string_slice_jaccard(&fp.classes, &cand_classes);
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_CLASSES * jacc;
    }

    // 4. Parent & grandparent context
    if fp.parent_tag.is_some() {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_PARENT;
        let cand_parent = cand.parent.and_then(|p| dom.node(p)).filter(|n| n.is_element());
        let mut ctx_score = 0.0f32;
        let mut ctx_parts = 0.0f32;
        if let Some(ref ptag) = fp.parent_tag {
            ctx_parts += 1.0;
            if let Some(cp) = cand_parent {
                ctx_score += tag_similarity(ptag, &cp.tag);
            }
        }
        if !fp.parent_classes.is_empty() {
            ctx_parts += 0.7;
            if let Some(cp) = cand_parent {
                let cp_cls = filter_stable_classes(&cp.classes);
                ctx_score += 0.7 * string_slice_jaccard(&fp.parent_classes, &cp_cls);
            }
        }
        if let Some(ref gtag) = fp.grandparent_tag {
            ctx_parts += 0.6;
            if let Some(cg) = cand_parent
                .and_then(|p| p.parent)
                .and_then(|gp| dom.node(gp))
                .filter(|n| n.is_element())
            {
                ctx_score += 0.6 * tag_similarity(gtag, &cg.tag);
            }
        }
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_PARENT * (ctx_score / ctx_parts.max(1.0));
    }

    // 5. Sibling neighborhood (`prev` / `next` element tags; symmetric for repeating same-tag lists)
    if fp.prev_sibling_tag.is_some() || fp.next_sibling_tag.is_some() {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_SIBLINGS;
        let cand_prev = dom
            .prev_element_sibling(candidate_id)
            .and_then(|id| dom.node(id))
            .map(|n| n.tag.as_str());
        let cand_next = dom
            .next_element_sibling(candidate_id)
            .and_then(|id| dom.node(id))
            .map(|n| n.tag.as_str());
        let fp_is_repeating = fp.prev_sibling_tag.as_deref() == Some(fp.tag.as_str())
            || fp.next_sibling_tag.as_deref() == Some(fp.tag.as_str());
        let cand_is_repeating =
            cand_prev == Some(cand.tag.as_str()) || cand_next == Some(cand.tag.as_str());

        let sib_ratio = match fp_is_repeating && cand_is_repeating {
            true => 1.0,
            false => {
                let mut sib_score = 0.0f32;
                let mut sib_parts = 0.0f32;
                if let Some(ref prev_t) = fp.prev_sibling_tag {
                    sib_parts += 1.0;
                    if let Some(cp) = cand_prev {
                        sib_score += tag_similarity(prev_t, cp);
                    }
                }
                if let Some(ref next_t) = fp.next_sibling_tag {
                    sib_parts += 1.0;
                    if let Some(cn) = cand_next {
                        sib_score += tag_similarity(next_t, cn);
                    }
                }
                sib_score / sib_parts.max(1.0)
            }
        };
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_SIBLINGS * sib_ratio;
    }

    // 6. Ancestor path LCS similarity
    if !fp.path_tags.is_empty() {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_PATH;
        let mut cand_path = Vec::new();
        let mut cur = cand.parent;
        while let Some(anc) = cur {
            let Some(an) = dom.node(anc) else {
                break;
            };
            if !an.is_element() || cand_path.len() >= 6 {
                break;
            }
            cand_path.push(an.tag.clone());
            cur = an.parent;
        }
        let lcs = path_lcs_ratio(&fp.path_tags, &cand_path);
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_PATH * lcs;
    }

    // 7. Text shape + token overlap
    if fp.text_shape != TextShape::Empty {
        active_weight += ZCRAWL_ADAPTIVE_WEIGHT_TEXT;
        let cand_text = dom.text_content(candidate_id);
        let cand_shape = classify_text_shape(&cand_text);
        let shape_hit = match cand_shape == fp.text_shape {
            true => 0.65,
            false => 0.0,
        };
        let cand_toks: Vec<String> = tokenize_terms(&cand_text).into_iter().take(8).collect();
        let tok_hit = 0.35 * string_slice_jaccard(&fp.text_tokens, &cand_toks);
        weighted_sum += ZCRAWL_ADAPTIVE_WEIGHT_TEXT * (shape_hit + tok_hit);
    }

    match active_weight > 0.0 {
        true => (weighted_sum / active_weight).clamp(0.0, 1.0),
        false => 0.0,
    }
}

/// Relocates the single highest-scoring candidate matching `fp` inside `root_id`.
pub fn relocate_element(
    dom: &DomTree,
    root_id: usize,
    fp: &ElementFingerprint,
    min_score: f32,
) -> Option<RelocatedMatch> {
    let mut best: Option<(usize, f32)> = None;
    for nid in dom
        .subtree_elements(root_id)
        .into_iter()
        .take(ZCRAWL_ADAPTIVE_MAX_CANDIDATES)
    {
        let score = similarity_score(fp, dom, nid);
        if score >= min_score && best.is_none_or(|(_, bs)| score > bs) {
            best = Some((nid, score));
        }
    }
    best.map(|(node_id, score)| RelocatedMatch {
        node_id,
        score,
        generated_selector: dom.generate_css_selector(node_id),
    })
}

/// Relocates all repeating container elements matching a saved card/item fingerprint
/// (keeps nodes within `0.08` of the best score so lists of sibling cards relocate cleanly).
pub fn relocate_all_matching(
    dom: &DomTree,
    root_id: usize,
    fp: &ElementFingerprint,
    min_score: f32,
    limit: usize,
) -> Vec<RelocatedMatch> {
    let mut scored: Vec<(usize, f32)> = dom
        .subtree_elements(root_id)
        .into_iter()
        .take(ZCRAWL_ADAPTIVE_MAX_CANDIDATES)
        .filter_map(|nid| {
            let s = similarity_score(fp, dom, nid);
            (s >= min_score).then_some((nid, s))
        })
        .collect();
    let Some(top_score) = scored.iter().map(|&(_, s)| s).reduce(f32::max) else {
        return Vec::new();
    };
    let floor = (top_score - ZCRAWL_ADAPTIVE_PEER_BAND).max(min_score);
    scored.retain(|&(_, s)| s >= floor);
    scored
        .into_iter()
        .take(limit)
        .map(|(node_id, score)| RelocatedMatch {
            node_id,
            score,
            generated_selector: dom.generate_css_selector(node_id),
        })
        .collect()
}

/// Scrapling `find_similar`: given a seed node on a page, returns structurally similar peer elements.
pub fn find_similar_elements(
    dom: &DomTree,
    seed_node_id: usize,
    min_score: f32,
    limit: usize,
) -> Vec<RelocatedMatch> {
    let Some(fp) = ElementFingerprint::capture(dom, seed_node_id, "") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for nid in dom
        .subtree_elements(0)
        .into_iter()
        .take(ZCRAWL_ADAPTIVE_MAX_CANDIDATES)
    {
        if nid == seed_node_id {
            continue;
        }
        let score = similarity_score(&fp, dom, nid);
        if score >= min_score {
            out.push(RelocatedMatch {
                node_id: nid,
                score,
                generated_selector: dom.generate_css_selector(nid),
            });
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

pub fn adaptive_kv_key(host: &str, key: &str) -> String {
    let h = sanitize_key_part(host);
    let k = sanitize_key_part(key);
    format!("{ZCRAWL_KV_ADAPTIVE_PREFIX}{h}:{k}")
}

pub fn save_fingerprint(store: &SqliteStore, host: &str, key: &str, fp: &ElementFingerprint) {
    if let Ok(json) = serde_json::to_string(fp) {
        let _ = store.set_kv(&adaptive_kv_key(host, key), &json);
    }
}

pub fn load_fingerprint(store: &SqliteStore, host: &str, key: &str) -> Option<ElementFingerprint> {
    let raw = store.get_kv(&adaptive_kv_key(host, key)).ok()??;
    serde_json::from_str(&raw).ok()
}

fn sanitize_key_part(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
            true => c,
            false => '_',
        })
        .take(64)
        .collect()
}

fn filter_stable_classes(classes: &[String]) -> Vec<String> {
    classes
        .iter()
        .filter(|c| !c.is_empty() && !looks_hashed_token(c))
        .take(12)
        .cloned()
        .collect()
}

fn tag_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let same_family = matches!(
        (tag_family(a), tag_family(b)),
        (Some(fa), Some(fb)) if fa == fb
    );
    match same_family {
        true => 0.45,
        false => 0.0,
    }
}

fn tag_family(tag: &str) -> Option<u8> {
    match tag {
        "div" | "section" | "article" | "main" | "aside" => Some(1),
        "span" | "p" | "strong" | "em" | "small" | "label" => Some(2),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some(3),
        "ul" | "ol" | "dl" => Some(4),
        "li" | "dd" | "dt" => Some(5),
        "button" | "a" => Some(6),
        _ => None,
    }
}

fn classify_text_shape(text: &str) -> TextShape {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return TextShape::Empty;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return TextShape::Url;
    }
    let has_currency = trimmed
        .chars()
        .any(|c| matches!(c, '$' | '€' | '£' | '¥' | '₹'));
    let digit_count = trimmed.bytes().filter(|b| b.is_ascii_digit()).count();
    let alpha_count = trimmed.bytes().filter(|b| b.is_ascii_alphabetic()).count();
    if has_currency && digit_count > 0 && trimmed.len() <= 24 {
        return TextShape::Currency;
    }
    if digit_count > 0 && alpha_count == 0 && trimmed.len() <= 24 {
        return TextShape::Numeric;
    }
    match trimmed.split_ascii_whitespace().count() <= 8 {
        true => TextShape::ShortLabel,
        false => TextShape::Prose,
    }
}

fn string_slice_jaccard(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let set_a: HashSet<&str> = a.iter().map(String::as_str).collect();
    let set_b: HashSet<&str> = b.iter().map(String::as_str).collect();
    let inter = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count();
    (inter as f32) / (union.max(1) as f32)
}

fn char_bigram_dice(a: &str, b: &str) -> f32 {
    let al: Vec<char> = a.to_ascii_lowercase().chars().collect();
    let bl: Vec<char> = b.to_ascii_lowercase().chars().collect();
    if al.len() < 2 || bl.len() < 2 {
        return match a.eq_ignore_ascii_case(b) {
            true => 1.0,
            false => 0.0,
        };
    }
    let set_a: HashSet<(char, char)> = al.windows(2).map(|w| (w[0], w[1])).collect();
    let set_b: HashSet<(char, char)> = bl.windows(2).map(|w| (w[0], w[1])).collect();
    let inter = set_a.intersection(&set_b).count();
    (2.0 * inter as f32) / ((set_a.len() + set_b.len()).max(1) as f32)
}

fn path_lcs_ratio(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let m = a.len();
    let n = b.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in 0..m {
        for j in 0..n {
            dp[i + 1][j + 1] = match a[i] == b[j] {
                true => dp[i][j] + 1,
                false => dp[i + 1][j].max(dp[i][j + 1]),
            };
        }
    }
    (dp[m][n] as f32) / (m.max(n) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zcrawl::dom::CssSelectorList;

    #[test]
    fn adaptive_relocation_heals_broken_selectors_across_dom_redesign() {
        let html_v1 = r#"
        <html><body>
          <main id="store">
            <section class="grid">
              <article class="product-card sc-1a2b3c4" data-testid="book-card">
                <h3 class="title"><a href="/rust">Rust Programming</a></h3>
                <p class="old-price-badge" itemprop="price">$49.99</p>
                <button class="buy-btn">Add to cart</button>
              </article>
            </section>
          </main>
        </body></html>"#;

        let dom_v1 = DomTree::parse(html_v1);
        let sel_v1 = CssSelectorList::parse("p.old-price-badge").expect("sel");
        let orig_nodes = dom_v1.select(0, &sel_v1);
        assert_eq!(orig_nodes.len(), 1);
        let fp = ElementFingerprint::capture(&dom_v1, orig_nodes[0], "p.old-price-badge")
            .expect("fingerprint");

        // Site redesigns: class renamed, hashed CSS-in-JS added, wrapped in a new div, price updated!
        let html_v2 = r#"
        <html><body>
          <main id="store">
            <section class="grid-v2">
              <article class="card-v2 css-9z8y7x6" data-testid="book-card">
                <h3 class="heading"><a href="/rust">Rust Programming 2nd Ed</a></h3>
                <span class="amount-pill css-4k2m9p" itemprop="price">$54.99</span>
                <button class="cta">Add to cart</button>
              </article>
            </section>
          </main>
        </body></html>"#;

        let dom_v2 = DomTree::parse(html_v2);
        // Old selector now fails
        assert!(dom_v2.select(0, &sel_v1).is_empty());

        // Adaptive relocation heals it cleanly
        let relocated = relocate_element(&dom_v2, 0, &fp, 0.55).expect("relocated");
        assert_eq!(dom_v2.text_content(relocated.node_id), "$54.99");
        assert!(relocated.score >= 0.60, "score={}", relocated.score);
        assert!(
            !relocated.generated_selector.contains("css-4k2m9p"),
            "generated selector must skip hashed CSS-in-JS tokens: {}",
            relocated.generated_selector
        );
    }

    #[test]
    fn find_similar_discovers_sibling_catalog_cards_without_regex() {
        let html = r#"
        <html><body>
          <main>
            <article class="item" data-testid="card"><h2>Item A</h2><span>$10</span></article>
            <article class="item" data-testid="card"><h2>Item B</h2><span>$20</span></article>
            <article class="item" data-testid="card"><h2>Item C</h2><span>$30</span></article>
            <footer><p>Copyright 2026</p></footer>
          </main>
        </body></html>"#;

        let dom = DomTree::parse(html);
        let first = dom
            .select(0, &CssSelectorList::parse("article.item").expect("sel"))[0];
        let peers = find_similar_elements(&dom, first, 0.70, 10);
        assert_eq!(peers.len(), 2);
        assert_eq!(dom.text_content(peers[0].node_id), "Item B $20");
        assert_eq!(dom.text_content(peers[1].node_id), "Item C $30");
    }
}
