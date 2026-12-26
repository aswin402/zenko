//! Zero-dependency, zero-regex Hybrid Retrieval Engine for Zenko `tool_search`.
//!
//! Combines:
//! 1. Deterministic path-literal, version, and ticket-ID normalization (`src/main.rs -> file`).
//! 2. Negation-aware clause decomposition + distinguishing-negation (`E = Neg \ Pos`).
//! 3. Pre-indexed 256-D hybrid embeddings (192-D FNV-1a signed char-3/4-gram CountSketch
//!    at weight 0.78 + 64-D orthogonal domain-concept subspace at weight 0.62).
//! 4. Confidence-scaled BM25 + Cosine fusion (`alpha_eff = alpha * max_bm25 / (max_bm25 + K)`).
//! 5. Declarative action-polarity contrast (suppressing unasked destructive siblings).
//! 6. Runtime hooks for Beta-Bernoulli circuit-breaker multipliers & online jargon boosts.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use zenko_core::{
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, GOLDILOCKS_BETA_COVERAGE, GOLDILOCKS_CONFUSION_THRESHOLD,
    GOLDILOCKS_DELTA_ENTROPY, GOLDILOCKS_ENTROPY_TEMPERATURE, GOLDILOCKS_EXCESS_ENTROPY_TARGET,
    GOLDILOCKS_GAMMA_CONFUSION, GOLDILOCKS_LAMBDA_CARDINALITY, GOLDILOCKS_MAX_CANDIDATE_POOL,
    GOLDILOCKS_PER_CLAUSE_FUNNEL_SEED, GOLDILOCKS_RELATIVE_UTILITY_CLIFF,
    GOLDILOCKS_STOP_THRESHOLD, GOLDILOCKS_UNCOVERED_CLAUSE_MIN_GAIN,
    TOOL_AUDIT_BLACK_HOLE_MAX_CONCEPT_CLUSTERS, TOOL_AUDIT_BLACK_HOLE_MAX_DESC_TOKENS,
    TOOL_AUDIT_MAX_FINDINGS, TOOL_AUDIT_SIBLING_SIMILARITY_THRESHOLD, TOOL_BM25_B,
    TOOL_BM25_EXACT_NAME_BOOST, TOOL_BM25_K1, TOOL_BM25_MIN_PREFIX_LEN, TOOL_BM25_MIN_SCORE,
    TOOL_BM25_PREFIX_TF_WEIGHT, TOOL_BM25_STOPWORDS, TOOL_CLAUSE_CONJUNCTIONS,
    TOOL_CONCEPT_CLUSTERS, TOOL_FORMAT_PRESERVE_EXTENSIONS, TOOL_GENERIC_MUTATION_NEG_VERBS,
    TOOL_HYBRID_ALPHA_BM25, TOOL_HYBRID_CLAUSE_BEST_WEIGHT, TOOL_HYBRID_CLAUSE_WHOLE_WEIGHT,
    TOOL_HYBRID_CONCEPT_DIM, TOOL_HYBRID_CONCEPT_WEIGHT, TOOL_HYBRID_DESTRUCTIVE_UNASKED_MULT,
    TOOL_HYBRID_EMBED_DIM, TOOL_HYBRID_FINAL_MIN_SCORE, TOOL_HYBRID_LEX_CONF_K,
    TOOL_HYBRID_MUTATION_READONLY_MULT, TOOL_HYBRID_NAME_TOKEN_IDF_BOOST,
    TOOL_HYBRID_NEGATION_DESC_MULT, TOOL_HYBRID_NEGATION_NAME_MULT, TOOL_HYBRID_PATH_PLACEHOLDER,
    TOOL_HYBRID_SEMANTIC_FLOOR, TOOL_HYBRID_SUBSTR_IDF_BOOST, TOOL_HYBRID_SUBWORD_DIM,
    TOOL_HYBRID_SUBWORD_WEIGHT, TOOL_MUTATION_ACTION_VERBS, TOOL_NEGATION_CUES,
    TOOL_PATH_FILE_EXTENSIONS, TOOL_READONLY_INTENT_TERMS, TOOL_STRICT_DESTRUCTIVE_VERBS, ToolSpec,
};

/// Optional runtime ranking overrides supplied by Batch 2+ subsystems
/// (Beta-Bernoulli tool health circuit breaker, online OOV-IDF org-jargon aligner,
/// and Laplace-smoothed co-invocation transition graph).
#[derive(Debug, Default, Clone)]
pub struct HybridSearchOverrides {
    /// Multiplicative health penalty per tool name (e.g. `0.25` when circuit open).
    pub health_multipliers: HashMap<String, f64>,
    /// Additive semantic/alias boost per tool name learned from verified org-jargon queries.
    pub jargon_boosts: HashMap<String, f64>,
    /// Bounded additive tie-breaker boost for co-invoked follow-up tools (strictly gated on
    /// prior lexical/semantic eligibility so it never manufactures false positives).
    pub graph_boosts: HashMap<String, f64>,
}

/// Pre-indexed representation of a single registered tool cached across queries until
/// `ToolRegistry` mutates (`register` / `unregister` / `remove_prefix`).
#[derive(Debug, Clone)]
pub(crate) struct IndexedToolDoc {
    pub(crate) spec: ToolSpec,
    pub(crate) lower_name: String,
    pub(crate) lower_toolset: String,
    pub(crate) name_tokens: Vec<String>,
    pub(crate) name_stems: HashSet<String>,
    pub(crate) pos_tokens: Vec<String>,
    pub(crate) pos_stems: HashSet<String>,
    pub(crate) embedding: [f32; TOOL_HYBRID_EMBED_DIM],
    pub(crate) concept_mask: u64,
    pub(crate) strict_destructive_name_stems: Vec<String>,
    pub(crate) mutation_name_stems: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedClause {
    pub(crate) tokens: Vec<String>,
    pub(crate) stems: HashSet<String>,
    pub(crate) embedding: [f32; TOOL_HYBRID_EMBED_DIM],
    pub(crate) concept_mask: u64,
    pub(crate) wants_readonly: bool,
    pub(crate) asked_destructive_stems: HashSet<String>,
    pub(crate) asked_mutation_stems: HashSet<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedSearchQuery {
    pub(crate) whole: ParsedClause,
    pub(crate) clauses: Vec<ParsedClause>,
    pub(crate) exclusive_neg_stems: HashSet<String>,
    pub(crate) negated_any_mutation: bool,
}

/// Declarative ASCII inflection suffix rules: `(suffix, min_stem_len, disallow_trailing_double_s)`.
const STEM_SUFFIX_RULES: &[(&str, usize, bool)] = &[
    ("ations", 3, false),
    ("ation", 3, false),
    ("ing", 3, false),
    ("ied", 3, false),
    ("ies", 3, false),
    ("ed", 3, false),
    ("es", 4, false),
    ("s", 3, true),
];

/// Lightweight deterministic ASCII suffix stemmer (zero regex, zero external crates).
/// Normalizes common English verb/noun inflections (`sending -> send`, `deleting -> delet`,
/// `merging -> merg`, `pods -> pod`, `migrations -> migrat`, `refunds -> refund`).
pub(crate) fn light_stem(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    if lower.len() <= 3 {
        return lower;
    }
    let trimmed = STEM_SUFFIX_RULES
        .iter()
        .find_map(|&(suffix, min_len, no_double_s)| {
            let base = lower.strip_suffix(suffix)?;
            let valid = base.len() >= min_len && (!no_double_s || !base.ends_with('s'));
            valid.then_some(base)
        })
        .unwrap_or(lower.as_str());
    // Trim trailing 'e' on longer stems so `delete`/`deleting` and `merge`/`merging` unify cleanly.
    match trimmed.len() >= 5 && trimmed.ends_with('e') {
        true => trimmed[..trimmed.len() - 1].to_string(),
        false => trimmed.to_string(),
    }
}

/// Splits raw text into lowercase ASCII alphanumeric tokens.
pub(crate) fn tokenize_ascii_alnum(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Strips negated tails (`"without sending"`, `"not deleting"`) when indexing a tool's
/// description so safety qualifiers inside a tool's own docs never falsely match negated terms.
fn extract_positive_doc_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_neg = false;
    let mut cur = String::new();
    let mut prev_was_do = false;

    let flush = |word: &mut String, out: &mut Vec<String>, in_neg: &mut bool, prev_do: &mut bool| {
        if word.is_empty() {
            return;
        }
        let tok = std::mem::take(word);
        if *prev_do && tok == "not" {
            *in_neg = true;
            *prev_do = false;
            return;
        }
        *prev_do = tok == "do";
        if TOOL_NEGATION_CUES.contains(&tok.as_str()) {
            *in_neg = true;
            return;
        }
        if !*in_neg {
            out.push(tok);
        }
    };

    for ch in text.chars() {
        match ch {
            c if c.is_ascii_alphanumeric() => cur.push(c.to_ascii_lowercase()),
            '.' | ';' | ',' => {
                flush(&mut cur, &mut out, &mut in_neg, &mut prev_was_do);
                in_neg = false;
                prev_was_do = false;
            }
            _ => {
                flush(&mut cur, &mut out, &mut in_neg, &mut prev_was_do);
            }
        }
    }
    flush(&mut cur, &mut out, &mut in_neg, &mut prev_was_do);
    out
}

fn is_version_literal(seg: &str) -> bool {
    let s = seg.strip_prefix('v').or_else(|| seg.strip_prefix('V')).unwrap_or(seg);
    let mut has_dot = false;
    let mut has_digit = false;
    for b in s.bytes() {
        match b {
            b'0'..=b'9' => has_digit = true,
            b'.' => has_dot = true,
            _ => return false,
        }
    }
    has_dot && has_digit
}

fn is_ticket_literal(seg: &str) -> bool {
    let Some((prefix, num)) = seg.split_once('-') else {
        return false;
    };
    let valid_prefix = (2..=8).contains(&prefix.len())
        && prefix.bytes().all(|b| b.is_ascii_uppercase());
    let valid_num = (2..=8).contains(&num.len()) && num.bytes().all(|b| b.is_ascii_digit());
    valid_prefix && valid_num
}

fn extract_recognized_extension(seg: &str) -> Option<&'static str> {
    let (_, ext) = seg.rsplit_once('.')?;
    let ext_lower_ok = !ext.is_empty()
        && ext.len() <= 10
        && ext.bytes().all(|b| b.is_ascii_alphanumeric());
    if !ext_lower_ok {
        return None;
    }
    TOOL_PATH_FILE_EXTENSIONS
        .iter()
        .copied()
        .find(|known| ext.eq_ignore_ascii_case(known))
}

fn classify_path_literal(seg: &str) -> Option<Option<&'static str>> {
    // Reject URLs (`https://...`) so web fetch intent stays intact.
    if seg.contains("://") {
        return None;
    }
    let ext = extract_recognized_extension(seg);
    let has_slash = seg.contains('/') || seg.contains('\\');
    let is_path = match (has_slash, ext) {
        (_, Some(_)) => true,
        (true, None) => {
            let slash_count = seg.bytes().filter(|&b| b == b'/' || b == b'\\').count();
            let has_dot = seg.contains('.');
            let has_lower_dir = seg
                .split(['/', '\\'])
                .next()
                .is_some_and(|first| first.len() >= 3 && first.bytes().any(|b| b.is_ascii_lowercase()));
            slash_count >= 2 || has_dot || has_lower_dir
        }
        (false, None) => false,
    };
    if !is_path {
        return None;
    }
    let preserved_ext = ext.filter(|e| TOOL_FORMAT_PRESERVE_EXTENSIONS.contains(e));
    Some(preserved_ext)
}

/// Deterministically replaces file paths (`src/main.rs`, `deploy/staging.yaml`, `docker-compose.yml`),
/// semver literals (`v2.4.1`), and ticket IDs (`ORD-4821`) with `"file"` (plus optional format
/// extension like `pdf`/`html`) so literal path segments never hijack tool retrieval.
pub(crate) fn normalize_query_literals(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for raw_seg in query.split_whitespace() {
        let trim_chars = |c: char| matches!(c, '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}');
        let trimmed = raw_seg.trim_matches(trim_chars);
        let trailing_punct: String = trimmed
            .chars()
            .rev()
            .take_while(|c| matches!(c, ',' | ';' | '.' | ':' | '!' | '?'))
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let core = &trimmed[..trimmed.len().saturating_sub(trailing_punct.len())];
        if let Some(preserved_ext) = classify_path_literal(core) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(TOOL_HYBRID_PATH_PLACEHOLDER);
            if let Some(ext) = preserved_ext {
                out.push(' ');
                out.push_str(ext);
            }
            out.push_str(&trailing_punct);
        } else if is_version_literal(core) || is_ticket_literal(core) {
            if !trailing_punct.is_empty() {
                out.push_str(&trailing_punct);
            }
        } else {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(core);
            out.push_str(&trailing_punct);
        }
    }
    out
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

fn l2_normalize_slice(slice: &mut [f32]) {
    let norm_sq: f32 = slice.iter().map(|v| v * v).sum();
    if norm_sq > 1e-12 {
        let inv = norm_sq.sqrt().recip();
        for v in slice.iter_mut() {
            *v *= inv;
        }
    }
}

/// Computes Zenko's zero-dep 256-D hybrid embedding (`[192-D char-3/4-gram CountSketch | 64-D domain concepts]`)
/// plus a 64-bit `concept_mask` for O(1) concept overlap gating.
pub fn embed_tokens_256(tokens: &[String]) -> ([f32; TOOL_HYBRID_EMBED_DIM], u64) {
    let mut vec = [0.0f32; TOOL_HYBRID_EMBED_DIM];
    let mut concept_mask = 0u64;

    if tokens.is_empty() {
        return (vec, 0);
    }

    // Subspace 1: 192-D signed CountSketch over char 3-grams and 4-grams of tokens + stems.
    let mut padded = String::with_capacity(32);
    for tok in tokens {
        if tok.len() < 2 {
            continue;
        }
        padded.clear();
        padded.push('^');
        padded.push_str(tok);
        padded.push('$');
        let bytes = padded.as_bytes();
        for n in [3usize, 4usize] {
            if bytes.len() < n {
                continue;
            }
            for win in bytes.windows(n) {
                let h = fnv1a_64(win);
                let bucket = (h as usize) % TOOL_HYBRID_SUBWORD_DIM;
                let sign = match (h >> 63) & 1 {
                    0 => 1.0f32,
                    _ => -1.0f32,
                };
                vec[bucket] += sign;
            }
        }
    }

    // Subspace 2: 64-D orthogonal domain-concept cluster projection.
    let token_stems: Vec<String> = tokens.iter().map(|t| light_stem(t)).collect();
    for (cluster_idx, cluster_terms) in TOOL_CONCEPT_CLUSTERS.iter().enumerate() {
        let mut hits = 0.0f32;
        for &ct in *cluster_terms {
            let ct_stem = light_stem(ct);
            let exact = tokens.iter().any(|t| t == ct);
            let stemmed = !exact && token_stems.iter().any(|s| s == &ct_stem);
            if exact {
                hits += 1.0;
            } else if stemmed {
                hits += 0.75;
            }
        }
        if hits > 0.0 {
            let dim = TOOL_HYBRID_SUBWORD_DIM + (cluster_idx % TOOL_HYBRID_CONCEPT_DIM);
            vec[dim] += (1.0 + hits).ln();
            if cluster_idx < 64 {
                concept_mask |= 1u64 << cluster_idx;
            }
        }
    }

    // Independently L2-normalize each subspace before combining so concept geometry is never
    // drowned out by high-frequency subword n-grams (matching tool-lattice's 0.78 / 0.62 split).
    l2_normalize_slice(&mut vec[..TOOL_HYBRID_SUBWORD_DIM]);
    for v in &mut vec[..TOOL_HYBRID_SUBWORD_DIM] {
        *v *= TOOL_HYBRID_SUBWORD_WEIGHT;
    }
    l2_normalize_slice(&mut vec[TOOL_HYBRID_SUBWORD_DIM..]);
    for v in &mut vec[TOOL_HYBRID_SUBWORD_DIM..] {
        *v *= TOOL_HYBRID_CONCEPT_WEIGHT;
    }
    l2_normalize_slice(&mut vec);

    (vec, concept_mask)
}

#[inline]
fn dot_256(a: &[f32; TOOL_HYBRID_EMBED_DIM], b: &[f32; TOOL_HYBRID_EMBED_DIM]) -> f64 {
    let mut sum = 0.0f32;
    for i in 0..TOOL_HYBRID_EMBED_DIM {
        sum += a[i] * b[i];
    }
    (sum as f64).max(0.0)
}

fn build_clause(raw_tokens: &[String]) -> ParsedClause {
    let filtered: Vec<String> = raw_tokens
        .iter()
        .filter(|t| !TOOL_BM25_STOPWORDS.contains(&t.as_str()))
        .cloned()
        .collect();
    let tokens = match filtered.is_empty() {
        true => raw_tokens.to_vec(),
        false => filtered,
    };
    let stems: HashSet<String> = tokens.iter().map(|t| light_stem(t)).collect();
    let (embedding, concept_mask) = embed_tokens_256(&tokens);

    let wants_readonly = tokens.iter().any(|t| {
        TOOL_READONLY_INTENT_TERMS.contains(&t.as_str())
            || TOOL_READONLY_INTENT_TERMS
                .iter()
                .any(|ro| light_stem(ro) == light_stem(t))
    });
    let asked_destructive_stems: HashSet<String> = TOOL_STRICT_DESTRUCTIVE_VERBS
        .iter()
        .map(|v| light_stem(v))
        .filter(|vs| stems.contains(vs))
        .collect();
    let asked_mutation_stems: HashSet<String> = TOOL_MUTATION_ACTION_VERBS
        .iter()
        .map(|v| light_stem(v))
        .filter(|vs| stems.contains(vs))
        .collect();

    ParsedClause {
        tokens,
        stems,
        embedding,
        concept_mask,
        wants_readonly,
        asked_destructive_stems,
        asked_mutation_stems,
    }
}

/// Parses a normalized query into positive clauses and distinguishing-negation exclusive stems.
pub(crate) fn parse_search_query(raw_query: &str) -> ParsedSearchQuery {
    let normalized = normalize_query_literals(raw_query);

    let mut pos_stream: Vec<String> = Vec::new();
    let mut neg_tokens: Vec<String> = Vec::new();
    let mut in_neg = false;
    let mut prev_was_do = false;
    let mut cur = String::new();

    let flush = |word: &mut String,
                 pos_stream: &mut Vec<String>,
                 neg_tokens: &mut Vec<String>,
                 in_neg: &mut bool,
                 prev_do: &mut bool| {
        if word.is_empty() {
            return;
        }
        let tok = std::mem::take(word);
        if *prev_do && tok == "not" {
            // Remove the buffered `"do"` if it slipped into `pos_stream`.
            if pos_stream.last().map(String::as_str) == Some("do") {
                pos_stream.pop();
            }
            *in_neg = true;
            *prev_do = false;
            return;
        }
        *prev_do = tok == "do";
        if TOOL_NEGATION_CUES.contains(&tok.as_str()) {
            *in_neg = true;
            return;
        }
        if matches!(tok.as_str(), "but" | "instead") {
            *in_neg = false;
            return;
        }
        match *in_neg {
            true => {
                if !TOOL_BM25_STOPWORDS.contains(&tok.as_str()) {
                    neg_tokens.push(tok);
                }
            }
            false => pos_stream.push(tok),
        }
    };

    for ch in normalized.chars() {
        match ch {
            c if c.is_ascii_alphanumeric() => cur.push(c.to_ascii_lowercase()),
            '.' | ';' => {
                flush(&mut cur, &mut pos_stream, &mut neg_tokens, &mut in_neg, &mut prev_was_do);
                in_neg = false;
                prev_was_do = false;
            }
            _ => {
                flush(&mut cur, &mut pos_stream, &mut neg_tokens, &mut in_neg, &mut prev_was_do);
            }
        }
    }
    flush(&mut cur, &mut pos_stream, &mut neg_tokens, &mut in_neg, &mut prev_was_do);

    let mut whole = build_clause(&pos_stream);

    // Split positive stream into independent sub-clauses on conjunctions ("and", "then", "also", "plus")
    // when >= 2 substantial clauses exist so compound multi-tool intents never starve one half.
    let mut raw_clauses: Vec<Vec<String>> = vec![Vec::new()];
    for tok in &pos_stream {
        if TOOL_CLAUSE_CONJUNCTIONS.contains(&tok.as_str()) {
            if !raw_clauses.last().is_some_and(Vec::is_empty) {
                raw_clauses.push(Vec::new());
            }
        } else if let Some(last) = raw_clauses.last_mut() {
            last.push(tok.clone());
        }
    }
    let clauses: Vec<ParsedClause> = raw_clauses
        .into_iter()
        .map(|c| build_clause(&c))
        .filter(|c| c.tokens.len() >= 2)
        .collect();

    // Prevent Clause 1's read-only verb (e.g. "query postgres...") from contaminating Clause 2's
    // action verb (e.g. "...and notify slack") in the whole-query pass.
    if clauses.len() >= 2 {
        whole.wants_readonly = clauses.iter().all(|c| c.wants_readonly);
    }

    // Distinguishing negation: E = stems(Neg) \ stems(Pos).
    let exclusive_neg_stems: HashSet<String> = neg_tokens
        .iter()
        .map(|t| light_stem(t))
        .filter(|ns| !whole.stems.contains(ns))
        .collect();
    let negated_any_mutation = exclusive_neg_stems.iter().any(|ns| {
        TOOL_GENERIC_MUTATION_NEG_VERBS
            .iter()
            .any(|v| light_stem(v) == *ns)
    });

    ParsedSearchQuery {
        whole,
        clauses,
        exclusive_neg_stems,
        negated_any_mutation,
    }
}

/// Builds a pre-indexed document representation for a single tool.
pub(crate) fn build_indexed_tool_doc(
    spec: ToolSpec,
    toolset_slug: &str,
    toolset_label: &str,
) -> IndexedToolDoc {
    let lower_name = spec.name.to_ascii_lowercase();
    let lower_toolset = format!("{toolset_slug} {toolset_label}").to_ascii_lowercase();
    let name_tokens = tokenize_ascii_alnum(&spec.name);
    let name_stems: HashSet<String> = name_tokens.iter().map(|t| light_stem(t)).collect();

    let mut pos_tokens = Vec::with_capacity(40);
    pos_tokens.extend(name_tokens.iter().cloned());
    pos_tokens.extend(tokenize_ascii_alnum(toolset_slug));
    pos_tokens.extend(tokenize_ascii_alnum(toolset_label));
    pos_tokens.extend(extract_positive_doc_tokens(&spec.description));
    if let Some(props) = spec.parameters.get("properties").and_then(|p| p.as_object()) {
        for key in props.keys() {
            pos_tokens.extend(tokenize_ascii_alnum(key));
        }
    }

    let pos_stems: HashSet<String> = pos_tokens.iter().map(|t| light_stem(t)).collect();

    // Embed deduplicated positive tokens (with name tokens weighted 2x via inclusion) for crisp cosine geometry.
    let mut embed_input: Vec<String> = Vec::with_capacity(pos_tokens.len());
    let mut seen_non_name: BTreeSet<&str> = BTreeSet::new();
    for nt in &name_tokens {
        if !TOOL_BM25_STOPWORDS.contains(&nt.as_str()) && nt != "mcp" {
            embed_input.push(nt.clone());
        }
    }
    for tok in &pos_tokens {
        if !TOOL_BM25_STOPWORDS.contains(&tok.as_str())
            && tok != "mcp"
            && seen_non_name.insert(tok.as_str())
        {
            embed_input.push(tok.clone());
        }
    }
    let (embedding, concept_mask) = embed_tokens_256(&embed_input);

    let strict_destructive_name_stems: Vec<String> = TOOL_STRICT_DESTRUCTIVE_VERBS
        .iter()
        .map(|v| light_stem(v))
        .filter(|vs| name_stems.contains(vs))
        .collect();
    let mutation_name_stems: Vec<String> = TOOL_MUTATION_ACTION_VERBS
        .iter()
        .map(|v| light_stem(v))
        .filter(|vs| name_stems.contains(vs))
        .collect();

    IndexedToolDoc {
        spec,
        lower_name,
        lower_toolset,
        name_tokens,
        name_stems,
        pos_tokens,
        pos_stems,
        embedding,
        concept_mask,
        strict_destructive_name_stems,
        mutation_name_stems,
    }
}

fn score_clause_over_docs(
    clause: &ParsedClause,
    docs: &[&IndexedToolDoc],
    avg_dl: f64,
    exclusive_neg_stems: &HashSet<String>,
    negated_any_mutation: bool,
) -> Vec<(f64, bool)> {
    let n_docs = docs.len() as f64;
    if clause.tokens.is_empty() || docs.is_empty() {
        return vec![(0.0, false); docs.len()];
    }

    // 1. Document frequency & IDF per query token (exact + prefix >= MIN_PREFIX_LEN + stem match)
    let q_stems: Vec<String> = clause.tokens.iter().map(|t| light_stem(t)).collect();
    let mut idfs: Vec<f64> = Vec::with_capacity(clause.tokens.len());
    for (idx, qt) in clause.tokens.iter().enumerate() {
        let allow_prefix = qt.len() >= TOOL_BM25_MIN_PREFIX_LEN;
        let q_stem = &q_stems[idx];
        let count = docs
            .iter()
            .filter(|doc| {
                doc.pos_tokens
                    .iter()
                    .any(|t| t == qt || (allow_prefix && t.starts_with(qt.as_str())))
                    || doc.pos_stems.contains(q_stem)
            })
            .count() as f64;
        let idf = ((n_docs - count + 0.5) / (count + 0.5) + 1.0).ln();
        idfs.push(idf);
    }

    // 2. Raw BM25 + semantic cosine per document
    struct RawEntry {
        bm25: f64,
        sem: f64,
        concept_overlap: u32,
        meets_lex: bool,
        neg_mult: f64,
        polarity_mult: f64,
    }

    let mut raws: Vec<RawEntry> = Vec::with_capacity(docs.len());
    let mut bm25_max = 0.0f64;
    let mut best_lex_coverage = 0.0f64;

    let action_neg_stems: HashSet<String> = exclusive_neg_stems
        .iter()
        .filter(|ns| {
            TOOL_STRICT_DESTRUCTIVE_VERBS
                .iter()
                .chain(TOOL_MUTATION_ACTION_VERBS.iter())
                .any(|v| light_stem(v) == **ns)
        })
        .cloned()
        .collect();

    for doc in docs {
        let dl = doc.pos_tokens.len().max(1) as f64;
        let mut bm25 = 0.0f64;
        let mut matched_terms = 0usize;
        let mut has_identity_hit = false;

        for (idx, qt) in clause.tokens.iter().enumerate() {
            let allow_prefix = qt.len() >= TOOL_BM25_MIN_PREFIX_LEN;
            let q_stem = &q_stems[idx];
            let idf = idfs[idx];
            let tf_exact = doc.pos_tokens.iter().filter(|t| *t == qt).count() as f64;
            let tf_prefix = match allow_prefix {
                true => {
                    doc.pos_tokens
                        .iter()
                        .filter(|t| *t != qt && t.starts_with(qt.as_str()))
                        .count() as f64
                        * TOOL_BM25_PREFIX_TF_WEIGHT
                }
                false => 0.0,
            };
            let tf_stem = match tf_exact == 0.0 && tf_prefix == 0.0 && doc.pos_stems.contains(q_stem)
            {
                true => 0.75,
                false => 0.0,
            };
            let tf = tf_exact + tf_prefix + tf_stem;
            if tf > 0.0 {
                matched_terms += 1;
                bm25 += idf
                    * ((tf * (TOOL_BM25_K1 + 1.0))
                        / (tf + TOOL_BM25_K1 * (1.0 - TOOL_BM25_B + TOOL_BM25_B * (dl / avg_dl))));
            }
            let full_exact_name = doc.lower_name == *qt;
            let exact_name_token = doc.name_tokens.iter().any(|nt| nt == qt);
            let tight_prefix_name = allow_prefix
                && (doc.name_stems.contains(q_stem)
                    || doc.name_tokens.iter().any(|nt| {
                        (nt.starts_with(qt.as_str()) && qt.len() * 4 >= nt.len() * 3)
                            || (nt.len() >= TOOL_BM25_MIN_PREFIX_LEN && qt.starts_with(nt.as_str()))
                    }));
            let toolset_hit = allow_prefix && doc.lower_toolset.contains(qt.as_str());
            if full_exact_name || exact_name_token || tight_prefix_name || toolset_hit {
                has_identity_hit = true;
            }
            bm25 += match (full_exact_name, exact_name_token, tight_prefix_name) {
                (true, _, _) => TOOL_BM25_EXACT_NAME_BOOST,
                (false, true, _) => TOOL_HYBRID_NAME_TOKEN_IDF_BOOST * idf,
                (false, false, true) => TOOL_HYBRID_SUBSTR_IDF_BOOST * idf,
                (false, false, false) => 0.0,
            };
        }

        let coverage = matched_terms as f64 / clause.tokens.len().max(1) as f64;
        let meets_lex = bm25 >= TOOL_BM25_MIN_SCORE
            && (has_identity_hit && (clause.tokens.len() <= 2 || matched_terms >= 2)
                || clause.tokens.len() <= 1
                || matched_terms >= 2);
        let sem = dot_256(&clause.embedding, &doc.embedding);
        let concept_overlap = (clause.concept_mask & doc.concept_mask).count_ones();

        // Distinguishing negation penalty
        let mut neg_mult = 1.0f64;
        if !exclusive_neg_stems.is_empty() {
            let name_neg_hit = exclusive_neg_stems.iter().any(|ns| doc.name_stems.contains(ns));
            if name_neg_hit {
                neg_mult *= TOOL_HYBRID_NEGATION_NAME_MULT;
            } else if !action_neg_stems.is_empty()
                && action_neg_stems.iter().any(|ns| doc.pos_stems.contains(ns))
            {
                neg_mult *= TOOL_HYBRID_NEGATION_DESC_MULT;
            }
        }
        // Generic mutation negation ("without modifying/altering/changing") suppresses ALL
        // destructive and mutating sibling tools so only true read-only tools remain!
        if negated_any_mutation
            && (!doc.strict_destructive_name_stems.is_empty()
                || !doc.mutation_name_stems.is_empty())
        {
            neg_mult *= TOOL_HYBRID_NEGATION_NAME_MULT;
        }

        // Action-polarity tie-breaker: suppress strictly destructive tools unless asked, and
        // suppress mutating tools when this clause is explicitly read-only / inspection / draft.
        let mut polarity_mult = 1.0f64;
        let has_unasked_strict_destructive = !doc.strict_destructive_name_stems.is_empty()
            && !doc
                .strict_destructive_name_stems
                .iter()
                .any(|s| clause.asked_destructive_stems.contains(s));
        if has_unasked_strict_destructive {
            polarity_mult *= TOOL_HYBRID_DESTRUCTIVE_UNASKED_MULT;
        }
        if clause.wants_readonly {
            let has_unasked_mutation = !doc.mutation_name_stems.is_empty()
                && !doc
                    .mutation_name_stems
                    .iter()
                    .any(|s| clause.asked_mutation_stems.contains(s));
            if has_unasked_mutation {
                polarity_mult *= TOOL_HYBRID_MUTATION_READONLY_MULT;
            }
        }

        // Only count un-negated candidates into `bm25_max` and `best_lex_coverage`.
        if neg_mult > 0.5 && meets_lex {
            if bm25 > bm25_max {
                bm25_max = bm25;
            }
            if coverage > best_lex_coverage {
                best_lex_coverage = coverage;
            }
        }

        raws.push(RawEntry {
            bm25,
            sem,
            concept_overlap,
            meets_lex,
            neg_mult,
            polarity_mult,
        });
    }

    // 3. Coverage-calibrated confidence-scaled hybrid fusion:
    //    lex_conf = (bm25_max / (bm25_max + K)) * best_lex_coverage^0.75
    //    alpha_eff = ALPHA * lex_conf
    //    score = (alpha_eff * bm25_norm + (1 - alpha_eff) * sem) * neg_mult * polarity_mult
    let lex_conf = match bm25_max > 0.0 && best_lex_coverage > 0.0 {
        true => (bm25_max / (bm25_max + TOOL_HYBRID_LEX_CONF_K)) * best_lex_coverage.powf(0.75),
        false => 0.0,
    };
    let alpha_eff = TOOL_HYBRID_ALPHA_BM25 * lex_conf;

    raws.into_iter()
        .map(|r| {
            let bm25_norm = match bm25_max > 0.0 {
                true => (r.bm25 / bm25_max).min(1.0),
                false => 0.0,
            };
            let meets_sem = r.sem >= TOOL_HYBRID_SEMANTIC_FLOOR && r.concept_overlap >= 1;
            let eligible = (r.meets_lex || meets_sem) && r.neg_mult > 0.25;
            if !eligible {
                return (0.0, false);
            }
            let fused = (alpha_eff * bm25_norm + (1.0 - alpha_eff) * r.sem)
                * r.neg_mult
                * r.polarity_mult;
            (fused, fused >= TOOL_HYBRID_FINAL_MIN_SCORE)
        })
        .collect()
}

/// Ranks pre-indexed candidate tools against `raw_query` using confidence-scaled hybrid
/// BM25 + 256-D concept/subword embeddings, path normalization, distinguishing negation,
/// multi-clause fusion, and optional runtime health/jargon overrides.
#[cfg(test)]
pub(crate) fn rank_indexed_tools(
    raw_query: &str,
    docs: &[&IndexedToolDoc],
    limit: usize,
    overrides: &HybridSearchOverrides,
) -> Vec<(f64, ToolSpec)> {
    if docs.is_empty() || limit == 0 {
        return Vec::new();
    }

    let parsed = parse_search_query(raw_query);
    if parsed.whole.tokens.is_empty() && overrides.jargon_boosts.is_empty() {
        return Vec::new();
    }

    let avg_dl = (docs.iter().map(|d| d.pos_tokens.len()).sum::<usize>() as f64
        / docs.len() as f64)
        .max(1.0);

    let whole_scores = score_clause_over_docs(
        &parsed.whole,
        docs,
        avg_dl,
        &parsed.exclusive_neg_stems,
        parsed.negated_any_mutation,
    );

    let clause_score_sets: Vec<Vec<(f64, bool)>> = match parsed.clauses.len() >= 2 {
        true => parsed
            .clauses
            .iter()
            .map(|c| {
                score_clause_over_docs(
                    c,
                    docs,
                    avg_dl,
                    &parsed.exclusive_neg_stems,
                    parsed.negated_any_mutation,
                )
            })
            .collect(),
        false => Vec::new(),
    };

    let mut scored: Vec<(f64, ToolSpec)> = Vec::new();
    // Track per-clause top-1 eligible winner so multi-clause compound queries never allow one
    // crowded clause (e.g. 5 memory/wiki tools) to starve another clause's sole matching tool.
    let mut clause_winners: Vec<Option<(f64, usize)>> = vec![None; clause_score_sets.len()];

    for (idx, doc) in docs.iter().enumerate() {
        let (w_score, w_ok) = whole_scores[idx];
        let (mut combined, mut ok) = match clause_score_sets.is_empty() {
            true => (w_score, w_ok),
            false => {
                let mut best_c = 0.0f64;
                let mut any_c_ok = false;
                for (c_idx, cset) in clause_score_sets.iter().enumerate() {
                    let (cs, cok) = cset[idx];
                    if cok {
                        any_c_ok = true;
                        if cs > best_c {
                            best_c = cs;
                        }
                        let health_m = overrides
                            .health_multipliers
                            .get(&doc.spec.name)
                            .copied()
                            .unwrap_or(1.0);
                        let adj_c = cs * health_m;
                        if adj_c >= TOOL_HYBRID_FINAL_MIN_SCORE
                            && clause_winners[c_idx].is_none_or(|(prev, _)| adj_c > prev)
                        {
                            clause_winners[c_idx] = Some((adj_c, idx));
                        }
                    }
                }
                let fused = best_c * TOOL_HYBRID_CLAUSE_BEST_WEIGHT
                    + w_score * TOOL_HYBRID_CLAUSE_WHOLE_WEIGHT;
                (fused, any_c_ok || w_ok)
            }
        };

        // Apply verified online org-jargon alias boost (Batch 2).
        if let Some(&boost) = overrides.jargon_boosts.get(&doc.spec.name) {
            if boost > 0.0 {
                combined += boost;
                if combined >= TOOL_HYBRID_FINAL_MIN_SCORE {
                    ok = true;
                }
            } else if boost < 0.0 {
                combined = (combined + boost).max(0.0);
                if combined < TOOL_HYBRID_FINAL_MIN_SCORE {
                    ok = false;
                }
            }
        }

        // Apply co-invocation transition graph tie-breaker ONLY to already-eligible candidates
        // (never creates false positives on non-matching queries or negated siblings).
        if ok
            && let Some(&g_boost) = overrides.graph_boosts.get(&doc.spec.name)
            && g_boost > 0.0
        {
            combined += g_boost;
        }

        // Apply Beta-Bernoulli tool-health / 3-strike circuit-breaker multiplier (Batch 2).
        if let Some(&mult) = overrides.health_multipliers.get(&doc.spec.name) {
            combined *= mult;
        }

        if ok && combined >= TOOL_HYBRID_FINAL_MIN_SCORE {
            scored.push((combined, doc.spec.clone()));
        }
    }

    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.name.cmp(&b.1.name))
    });

    if clause_winners.len() < 2 || scored.len() <= limit {
        scored.truncate(limit);
        return scored;
    }

    // Reserve up to one slot per clause's top-1 eligible winner, then fill remaining slots by score.
    let mut selected: Vec<(f64, ToolSpec)> = Vec::with_capacity(limit);
    let mut picked: HashSet<String> = HashSet::with_capacity(limit);
    for winner in clause_winners.into_iter().flatten() {
        if selected.len() >= limit {
            break;
        }
        let target_name = &docs[winner.1].spec.name;
        if let Some(entry) = scored.iter().find(|(_, s)| &s.name == target_name)
            && picked.insert(entry.1.name.clone())
        {
            selected.push(entry.clone());
        }
    }
    for entry in scored {
        if selected.len() >= limit {
            break;
        }
        if picked.insert(entry.1.name.clone()) {
            selected.push(entry);
        }
    }
    selected.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.name.cmp(&b.1.name))
    });
    selected
}

/// Information-theoretic & submodular metrics emitted by the Jevons-invariant Goldilocks selector.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoldilocksSelectionMetrics {
    pub selected_count: usize,
    pub intent_coverage: f64,
    pub sibling_confusion: f64,
    pub shannon_entropy_nats: f64,
    pub objective_value: f64,
}

/// Computes Shannon decision entropy `H(p) = -sum p_i ln(p_i)` over softmax-normalized tool
/// utilities. Lower entropy = sharper model attention; flatter distributions cause sibling errors.
pub fn shannon_decision_entropy(utilities: &[f64], temperature: f64) -> f64 {
    if utilities.len() <= 1 {
        return 0.0;
    }
    let temp = temperature.max(0.05);
    let max_u = utilities
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = utilities
        .iter()
        .map(|&u| ((u - max_u) / temp).exp())
        .collect();
    let sum: f64 = exps.iter().sum();
    if sum <= 1e-12 {
        return (utilities.len() as f64).ln();
    }
    let mut h = 0.0f64;
    for e in exps {
        let p = e / sum;
        if p > 1e-12 {
            h -= p * p.ln();
        }
    }
    h
}

/// Information-theoretic **Bits-over-Random** retrieval efficiency metric unifying recall & conciseness:
///   `BitsOverRandom = log2(N / max(1, |S|))` when target is recalled (`0.0` on miss).
/// Dumping all `N` tools yields `0.0` bits; returning 1 exact tool out of 120 yields `6.91` bits.
pub fn compute_bits_over_random(
    selected_count: usize,
    total_catalog: usize,
    recall_hit: bool,
) -> f64 {
    if !recall_hit || selected_count == 0 || total_catalog == 0 {
        return 0.0;
    }
    let denom = selected_count.min(total_catalog).max(1) as f64;
    ((total_catalog as f64) / denom).log2().max(0.0)
}

/// Clause-Aware, Jevons-Invariant Submodular Goldilocks Selector:
/// Maximizes
///   `F(S) = sum_{t in S} u(t) + beta * C_clause(S | q) - gamma * R(S) - delta * H_excess(S) - lambda_card * |S|`
/// greedily over the pre-scored top-M hybrid funnel (`<= GOLDILOCKS_MAX_CANDIDATE_POOL`),
/// naturally stopping at 1..=2 tools on crisp single-clause queries while expanding across
/// every distinct clause on multi-step compound prompts without sibling bloat.
pub(crate) fn select_goldilocks_indexed_tools(
    raw_query: &str,
    docs: &[&IndexedToolDoc],
    limit: usize,
    overrides: &HybridSearchOverrides,
) -> (Vec<(f64, ToolSpec)>, GoldilocksSelectionMetrics) {
    if docs.is_empty() || limit == 0 {
        return (Vec::new(), GoldilocksSelectionMetrics::default());
    }
    let parsed = parse_search_query(raw_query);
    if parsed.whole.tokens.is_empty() && overrides.jargon_boosts.is_empty() {
        return (Vec::new(), GoldilocksSelectionMetrics::default());
    }

    let avg_dl = (docs.iter().map(|d| d.pos_tokens.len()).sum::<usize>() as f64
        / docs.len() as f64)
        .max(1.0);

    let whole_scores = score_clause_over_docs(
        &parsed.whole,
        docs,
        avg_dl,
        &parsed.exclusive_neg_stems,
        parsed.negated_any_mutation,
    );

    let clause_score_sets: Vec<Vec<(f64, bool)>> = match parsed.clauses.len() >= 2 {
        true => parsed
            .clauses
            .iter()
            .map(|c| {
                score_clause_over_docs(
                    c,
                    docs,
                    avg_dl,
                    &parsed.exclusive_neg_stems,
                    parsed.negated_any_mutation,
                )
            })
            .collect(),
        false => Vec::new(),
    };

    struct CandidateItem {
        doc_idx: usize,
        raw_utility: f64,
        norm_utility: f64,
        clause_covs: Vec<f64>,
    }

    let n_clauses = clause_score_sets.len().max(1);
    let mut eligible: Vec<CandidateItem> = Vec::new();
    let mut max_raw_u = 0.0f64;

    for (idx, doc) in docs.iter().enumerate() {
        let (w_score, w_ok) = whole_scores[idx];
        let health_m = overrides
            .health_multipliers
            .get(&doc.spec.name)
            .copied()
            .unwrap_or(1.0);
        let (mut combined, mut ok, clause_covs) = match clause_score_sets.is_empty() {
            true => (w_score, w_ok, vec![(w_score * health_m).clamp(0.0, 1.0)]),
            false => {
                let mut best_c = 0.0f64;
                let mut any_c_ok = false;
                let mut c_vec = Vec::with_capacity(clause_score_sets.len());
                for cset in &clause_score_sets {
                    let (cs, cok) = cset[idx];
                    if cok {
                        any_c_ok = true;
                        if cs > best_c {
                            best_c = cs;
                        }
                        c_vec.push((cs * health_m).clamp(0.0, 1.0));
                    } else {
                        c_vec.push(0.0);
                    }
                }
                let fused = best_c * TOOL_HYBRID_CLAUSE_BEST_WEIGHT
                    + w_score * TOOL_HYBRID_CLAUSE_WHOLE_WEIGHT;
                (fused, any_c_ok || w_ok, c_vec)
            }
        };

        if let Some(&boost) = overrides.jargon_boosts.get(&doc.spec.name) {
            if boost > 0.0 {
                combined += boost;
                if combined >= TOOL_HYBRID_FINAL_MIN_SCORE {
                    ok = true;
                }
            } else if boost < 0.0 {
                combined = (combined + boost).max(0.0);
                if combined < TOOL_HYBRID_FINAL_MIN_SCORE {
                    ok = false;
                }
            }
        }
        if ok
            && let Some(&g_boost) = overrides.graph_boosts.get(&doc.spec.name)
            && g_boost > 0.0
        {
            combined += g_boost;
        }
        combined *= health_m;

        if ok && combined >= TOOL_HYBRID_FINAL_MIN_SCORE {
            if combined > max_raw_u {
                max_raw_u = combined;
            }
            eligible.push(CandidateItem {
                doc_idx: idx,
                raw_utility: combined,
                norm_utility: combined,
                clause_covs,
            });
        }
    }

    if eligible.is_empty() {
        return (Vec::new(), GoldilocksSelectionMetrics::default());
    }

    // Scale utilities smoothly into [0, 1] when boosts push max_raw_u > 1.0 while keeping
    // natural low-confidence magnitudes uninflated when max_raw_u <= 1.0.
    let norm_div = max_raw_u.max(1.0);
    for c in &mut eligible {
        c.norm_utility = (c.raw_utility / norm_div).clamp(0.0, 1.0);
    }

    eligible.sort_by(|a, b| {
        b.raw_utility
            .total_cmp(&a.raw_utility)
            .then_with(|| docs[a.doc_idx].spec.name.cmp(&docs[b.doc_idx].spec.name))
    });

    // Bounded top-M funnel that guarantees every clause's top-2 winners enter the pool.
    let mut pool_indices: Vec<usize> = Vec::with_capacity(GOLDILOCKS_MAX_CANDIDATE_POOL);
    let mut in_pool: HashSet<usize> = HashSet::with_capacity(GOLDILOCKS_MAX_CANDIDATE_POOL);
    if n_clauses >= 2 {
        for c_idx in 0..n_clauses {
            let mut best_for_clause: Vec<(f64, usize)> = eligible
                .iter()
                .enumerate()
                .filter(|(_, item)| item.clause_covs[c_idx] > 0.0)
                .map(|(pos, item)| (item.clause_covs[c_idx], pos))
                .collect();
            best_for_clause.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, pos) in best_for_clause
                .into_iter()
                .take(GOLDILOCKS_PER_CLAUSE_FUNNEL_SEED)
            {
                if pool_indices.len() < GOLDILOCKS_MAX_CANDIDATE_POOL && in_pool.insert(pos) {
                    pool_indices.push(pos);
                }
            }
        }
    }
    for pos in 0..eligible.len() {
        if pool_indices.len() >= GOLDILOCKS_MAX_CANDIDATE_POOL {
            break;
        }
        if in_pool.insert(pos) {
            pool_indices.push(pos);
        }
    }

    let pool: Vec<&CandidateItem> = pool_indices.iter().map(|&p| &eligible[p]).collect();
    let m = pool.len();
    let max_norm_u = pool
        .iter()
        .map(|c| c.norm_utility)
        .fold(0.0f64, f64::max);

    // Precompute pairwise sibling confusion excess matrix over the tiny Top-M pool (O(M^2)).
    let mut conf_excess = vec![vec![0.0f64; m]; m];
    for i in 0..m {
        for j in (i + 1)..m {
            let sim = dot_256(&docs[pool[i].doc_idx].embedding, &docs[pool[j].doc_idx].embedding);
            if sim > GOLDILOCKS_CONFUSION_THRESHOLD {
                let exc = sim - GOLDILOCKS_CONFUSION_THRESHOLD;
                conf_excess[i][j] = exc;
                conf_excess[j][i] = exc;
            }
        }
    }

    let mut chosen_pool_idxs: Vec<usize> = Vec::with_capacity(limit.min(m));
    let mut chosen_mask = vec![false; m];
    let mut best_clause_cov = vec![0.0f64; n_clauses];
    let mut cur_clause_sum = 0.0f64;
    let mut cur_utility_sum = 0.0f64;
    let mut cur_confusion = 0.0f64;
    let mut cur_obj = 0.0f64;

    while chosen_pool_idxs.len() < limit {
        let mut best_next: Option<(usize, f64, f64, f64)> = None;

        for cand_i in 0..m {
            if chosen_mask[cand_i] {
                continue;
            }
            let cand = pool[cand_i];

            let mut delta_clause_sum = 0.0f64;
            for (c_idx, &cov) in cand.clause_covs.iter().enumerate() {
                if cov > best_clause_cov[c_idx] {
                    delta_clause_sum += cov - best_clause_cov[c_idx];
                }
            }
            let delta_clause_cov = delta_clause_sum / (n_clauses as f64);

            // Relative utility cliff: prune weak tail noise once we have >= 1 tool unless it
            // contributes meaningful uncovered clause coverage on a multi-clause query.
            if !chosen_pool_idxs.is_empty()
                && cand.norm_utility < max_norm_u * GOLDILOCKS_RELATIVE_UTILITY_CLIFF
                && delta_clause_cov < GOLDILOCKS_UNCOVERED_CLAUSE_MIN_GAIN
            {
                continue;
            }

            let mut delta_conf = 0.0f64;
            for &sel_i in &chosen_pool_idxs {
                delta_conf += conf_excess[cand_i][sel_i];
            }

            let mut trial_utils: Vec<f64> = chosen_pool_idxs
                .iter()
                .map(|&s| pool[s].norm_utility)
                .collect();
            trial_utils.push(cand.norm_utility);
            let trial_entropy =
                shannon_decision_entropy(&trial_utils, GOLDILOCKS_ENTROPY_TEMPERATURE);
            let excess_entropy = (trial_entropy - GOLDILOCKS_EXCESS_ENTROPY_TARGET).max(0.0);

            let new_cov = (cur_clause_sum + delta_clause_sum) / (n_clauses as f64);
            let new_card = (chosen_pool_idxs.len() + 1) as f64;
            let trial_obj = (cur_utility_sum + cand.norm_utility)
                + GOLDILOCKS_BETA_COVERAGE * new_cov
                - GOLDILOCKS_GAMMA_CONFUSION * (cur_confusion + delta_conf)
                - GOLDILOCKS_DELTA_ENTROPY * excess_entropy
                - GOLDILOCKS_LAMBDA_CARDINALITY * new_card;

            let delta_f = trial_obj - cur_obj;
            let better = match best_next {
                None => true,
                Some((_, best_df, _, _)) => delta_f > best_df,
            };
            if better {
                best_next = Some((cand_i, delta_f, delta_clause_sum, delta_conf));
            }
        }

        let Some((pick_i, delta_f, delta_clause_sum, delta_conf)) = best_next else {
            break;
        };
        if !chosen_pool_idxs.is_empty() && delta_f <= GOLDILOCKS_STOP_THRESHOLD {
            break;
        }

        chosen_mask[pick_i] = true;
        chosen_pool_idxs.push(pick_i);
        for (c_idx, &cov) in pool[pick_i].clause_covs.iter().enumerate() {
            if cov > best_clause_cov[c_idx] {
                best_clause_cov[c_idx] = cov;
            }
        }
        cur_clause_sum += delta_clause_sum;
        cur_utility_sum += pool[pick_i].norm_utility;
        cur_confusion += delta_conf;
        cur_obj += delta_f;
    }

    let final_utils: Vec<f64> = chosen_pool_idxs
        .iter()
        .map(|&i| pool[i].norm_utility)
        .collect();
    let final_entropy = shannon_decision_entropy(&final_utils, GOLDILOCKS_ENTROPY_TEMPERATURE);

    let mut out: Vec<(f64, ToolSpec)> = chosen_pool_idxs
        .iter()
        .map(|&i| {
            let item = pool[i];
            (item.raw_utility, docs[item.doc_idx].spec.clone())
        })
        .collect();
    out.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.name.cmp(&b.1.name))
    });

    let metrics = GoldilocksSelectionMetrics {
        selected_count: out.len(),
        intent_coverage: cur_clause_sum / (n_clauses as f64),
        sibling_confusion: cur_confusion,
        shannon_entropy_nats: final_entropy,
        objective_value: cur_obj,
    };
    (out, metrics)
}

// ─── Startup & Diagnostic Sibling-Collision / Black-Hole Tool Auditor ─────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCatalogHealthKind {
    SiblingCollision,
    BlackHoleTool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCatalogHealthFinding {
    pub kind: ToolCatalogHealthKind,
    pub tool_a: String,
    pub tool_b: Option<String>,
    pub score: f64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolCatalogHealthReport {
    pub inspected_tools: usize,
    pub sibling_collisions: usize,
    pub black_hole_tools: usize,
    pub findings: Vec<ToolCatalogHealthFinding>,
}

/// Deterministically audits all indexed tools for:
/// 1. **Sibling Collisions (`SiblingCollision`):** distinct tools whose 256-D hybrid embeddings
///    exceed `TOOL_AUDIT_SIBLING_SIMILARITY_THRESHOLD`, creating model selection ambiguity.
/// 2. **Retrieval Black Holes (`BlackHoleTool`):** tools whose descriptions are keyword-stuffed
///    (`>= TOOL_AUDIT_BLACK_HOLE_MAX_DESC_TOKENS`) or span `>= TOOL_AUDIT_BLACK_HOLE_MAX_CONCEPT_CLUSTERS`
///    distinct domain concept clusters, acting as gravity wells that hijack unrelated queries.
pub(crate) fn audit_indexed_tools(docs: &[&IndexedToolDoc]) -> ToolCatalogHealthReport {
    let mut collisions: Vec<ToolCatalogHealthFinding> = Vec::new();
    let mut black_holes: Vec<ToolCatalogHealthFinding> = Vec::new();

    for i in 0..docs.len() {
        let a = docs[i];
        let desc_toks = extract_positive_doc_tokens(&a.spec.description);
        let desc_tokens = desc_toks.len();
        let (_, desc_concept_mask) = embed_tokens_256(&desc_toks);
        let concept_clusters = desc_concept_mask.count_ones();
        if desc_tokens >= TOOL_AUDIT_BLACK_HOLE_MAX_DESC_TOKENS
            || concept_clusters >= TOOL_AUDIT_BLACK_HOLE_MAX_CONCEPT_CLUSTERS
        {
            black_holes.push(ToolCatalogHealthFinding {
                kind: ToolCatalogHealthKind::BlackHoleTool,
                tool_a: a.spec.name.clone(),
                tool_b: None,
                score: (concept_clusters as f64).max(desc_tokens as f64 / 10.0),
                detail: format!(
                    "`{}` spans {concept_clusters} domain concept cluster(s) and {desc_tokens} description tokens — narrow its description so it does not hijack unrelated `tool_search` queries.",
                    a.spec.name
                ),
            });
        }

        for b in docs.iter().skip(i + 1) {
            let sim = dot_256(&a.embedding, &b.embedding);
            if sim >= TOOL_AUDIT_SIBLING_SIMILARITY_THRESHOLD {
                let (first, second) = match a.spec.name <= b.spec.name {
                    true => (a.spec.name.clone(), b.spec.name.clone()),
                    false => (b.spec.name.clone(), a.spec.name.clone()),
                };
                collisions.push(ToolCatalogHealthFinding {
                    kind: ToolCatalogHealthKind::SiblingCollision,
                    tool_a: first.clone(),
                    tool_b: Some(second.clone()),
                    score: (sim * 1000.0).round() / 1000.0,
                    detail: format!(
                        "`{first}` and `{second}` have {:.1}% 256-D hybrid embedding overlap — differentiate their names/descriptions or consolidate into one action-parameter tool.",
                        sim * 100.0
                    ),
                });
            }
        }
    }

    collisions.sort_by(|x, y| {
        y.score
            .total_cmp(&x.score)
            .then_with(|| x.tool_a.cmp(&y.tool_a))
    });
    black_holes.sort_by(|x, y| {
        y.score
            .total_cmp(&x.score)
            .then_with(|| x.tool_a.cmp(&y.tool_a))
    });

    let sibling_collisions = collisions.len();
    let black_hole_tools = black_holes.len();

    let mut findings = Vec::with_capacity(TOOL_AUDIT_MAX_FINDINGS);
    for item in collisions.into_iter().chain(black_holes.into_iter()) {
        if findings.len() >= TOOL_AUDIT_MAX_FINDINGS {
            break;
        }
        findings.push(item);
    }

    ToolCatalogHealthReport {
        inspected_tools: docs.len(),
        sibling_collisions,
        black_hole_tools,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_normalizer_strips_traps_and_preserves_doc_formats() {
        assert_eq!(
            normalize_query_literals("open src/main.rs and inspect git blame"),
            "open file and inspect git blame"
        );
        assert_eq!(
            normalize_query_literals("extract tables from reports/v2.4.1/ORD-4821.pdf"),
            "extract tables from file pdf"
        );
        assert_eq!(
            normalize_query_literals("inspect docker-compose.yml in git diff"),
            "inspect file in git diff"
        );
        assert_eq!(
            normalize_query_literals("release v0.1.203 ticket ENG-9912"),
            "release ticket"
        );
    }

    #[test]
    fn distinguishing_negation_cancels_shared_nouns() {
        let q = parse_search_query("inspect kubernetes pods read only, do not delete pods");
        assert!(q.whole.stems.contains(&light_stem("pods")));
        assert!(q.exclusive_neg_stems.contains(&light_stem("delete")));
        assert!(!q.exclusive_neg_stems.contains(&light_stem("pods")));
    }
}
