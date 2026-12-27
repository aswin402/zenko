//! Wave 4 Query Intelligence: Zero-LLM Multi-Turn Coreference Rewriting (`QAnything`),
//! Numeric-Guarded FAQ Matching, `MemR3` Cousin-Entity Abstention Gate & Revision-Guarded
//! `SemanticQueryCache`.
//!
//! 100% pure Rust, zero regex, zero external crates, zero `.unwrap()`/`.expect()` in production.

use crate::algorithms::{is_generic_code_term, is_stopword, tokenize_terms};
use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};
use zenko_core::{
    AbstentionAssessment, FAQ_DIRECT_HIT_MIN_SCORE, FAQ_MATCH_MIN_SCORE, MEMR3_MIN_ENTITY_COVERAGE,
    MEMR3_MIN_ENTITY_LEN, QUERY_REWRITE_MAX_HISTORY_TURNS, QueryRewriteResult,
    SEMANTIC_QUERY_CACHE_MAX_ENTRIES, SEMANTIC_QUERY_CACHE_MIN_JACCARD,
    SEMANTIC_QUERY_CACHE_TTL_SECS, ScoredMemoryHit,
};

const COREF_PRONOUNS: &[&str] = &[
    "it", "its", "itself", "they", "them", "their", "theirs", "that", "this", "these", "those",
];
const COREF_ORDINALS_FIRST: &[&str] = &["first", "former"];
const COREF_ORDINALS_SECOND: &[&str] = &["second", "latter"];
const COREF_ORDINALS_LAST: &[&str] = &["last", "final", "previous"];
const COREF_LOCATIVES: &[&str] = &["there", "here"];
const ELLIPSIS_STARTERS: &[&str] = &[
    "and", "what", "how", "also", "plus", "check", "any", "still", "why",
];

fn extract_ascii_digits(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.insert(cur);
    }
    out
}

fn is_path_like(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| matches!(c, '`' | '\'' | '"' | ',' | ';' | ':' | '(' | ')' | '[' | ']'));
    (trimmed.contains('/') || trimmed.ends_with(".rs") || trimmed.ends_with(".ts") || trimmed.ends_with(".tsx") || trimmed.ends_with(".py") || trimmed.ends_with(".md") || trimmed.ends_with(".toml") || trimmed.ends_with(".json") || trimmed.ends_with(".sql"))
        && trimmed.len() >= 4
        && trimmed.chars().any(|c| c.is_ascii_alphabetic())
}

fn is_salient_entity_token(raw: &str, idx_in_sentence: usize) -> bool {
    let trimmed = raw.trim_matches(|c: char| {
        !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '/' | '.' | ':')
    });
    if trimmed.len() < MEMR3_MIN_ENTITY_LEN {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if is_stopword(&lower) || is_generic_code_term(&lower) {
        return false;
    }
    // Strong code/path/symbol shapes: snake_case, kebab-case, ::path, file.ext, CamelCase, ALL_CAPS
    let has_code_sep = trimmed.contains('_')
        || trimmed.contains("::")
        || trimmed.contains('/')
        || (trimmed.contains('.') && trimmed.chars().any(|c| c.is_ascii_alphabetic()))
        || (trimmed.contains('-') && trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 3);
    if has_code_sep {
        return true;
    }
    let has_internal_upper = trimmed
        .chars()
        .skip(1)
        .any(|c| c.is_ascii_uppercase());
    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let starts_upper = trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase());
    has_internal_upper || has_digit || (starts_upper && idx_in_sentence > 0)
}

fn extract_entities_and_paths_from_text(
    text: &str,
    corpus_entities: &[String],
) -> (Vec<String>, Vec<String>) {
    let mut entities: Vec<String> = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    let mut seen_e: BTreeSet<String> = BTreeSet::new();
    let mut seen_p: BTreeSet<String> = BTreeSet::new();

    // 1. Corpus-grounded entity matches (highest precision)
    let lower_text = text.to_ascii_lowercase();
    for ce in corpus_entities {
        let trimmed = ce.trim();
        if trimmed.len() < MEMR3_MIN_ENTITY_LEN {
            continue;
        }
        let ce_low = trimmed.to_ascii_lowercase();
        if lower_text.contains(&ce_low) && seen_e.insert(ce_low) {
            entities.push(trimmed.to_string());
        }
    }

    // 2. Quoted / backtick-delimited identifiers & file paths
    let mut sentence_pos = 0usize;
    for raw in text.split_whitespace() {
        let cleaned = raw.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '\'' | '"' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '?' | '!'
            )
        });
        let cleaned = cleaned.trim_end_matches('.');
        if is_path_like(cleaned) {
            let key = cleaned.to_ascii_lowercase();
            if seen_p.insert(key.clone()) {
                paths.push(cleaned.to_string());
            }
            if seen_e.insert(key) {
                entities.push(cleaned.to_string());
            }
        } else if is_salient_entity_token(cleaned, sentence_pos) {
            let key = cleaned.to_ascii_lowercase();
            if seen_e.insert(key) {
                entities.push(cleaned.to_string());
            }
        }
        if raw.ends_with(['.', '?', '!']) {
            sentence_pos = 0;
        } else {
            sentence_pos = sentence_pos.saturating_add(1);
        }
    }

    // 3. Fallback: longest non-stopword content tokens if no structured entity appeared
    if entities.is_empty() {
        let mut fallback: Vec<String> = tokenize_terms(text)
            .into_iter()
            .filter(|t| t.len() >= 4 && !is_stopword(t) && !is_generic_code_term(t))
            .collect();
        fallback.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        for tok in fallback.into_iter().take(2) {
            if seen_e.insert(tok.clone()) {
                entities.push(tok);
            }
        }
    }

    (entities, paths)
}

/// Deterministic zero-LLM follow-up query rewriter (`QAnything`-inspired).
/// Resolves pronouns (`it`/`its`/`they`/`that`), ordinals (`first`/`second`/`former`/`latter`),
/// locatives (`there`/`in that file`), and short elliptical follow-ups (`"And timeout?"`)
/// using salience-ordered entities from recent conversation turns + corpus entities.
/// Leaves self-contained queries byte-identical (`was_rewritten = false`).
pub fn rewrite_followup_query(
    query: &str,
    recent_turns: &[String],
    corpus_entities: &[String],
) -> QueryRewriteResult {
    let trimmed = query.trim();
    if trimmed.is_empty() || recent_turns.is_empty() {
        return QueryRewriteResult {
            original_query: trimmed.to_string(),
            rewritten_query: trimmed.to_string(),
            was_rewritten: false,
            resolved_references: Vec::new(),
        };
    }

    let lower = trimmed.to_ascii_lowercase();
    let raw_words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let content_words: Vec<String> = tokenize_terms(trimmed)
        .into_iter()
        .filter(|w| !is_stopword(w))
        .collect();

    let has_pronoun = raw_words.iter().any(|w| COREF_PRONOUNS.contains(w));
    let has_ordinal = raw_words.iter().any(|w| {
        COREF_ORDINALS_FIRST.contains(w)
            || COREF_ORDINALS_SECOND.contains(w)
            || COREF_ORDINALS_LAST.contains(w)
    });
    let has_file_locative = lower.contains("that file")
        || lower.contains("this file")
        || lower.contains("that module")
        || raw_words.iter().any(|w| COREF_LOCATIVES.contains(w));
    let is_ellipsis = content_words.len() <= 3
        && raw_words
            .first()
            .is_some_and(|first| ELLIPSIS_STARTERS.contains(first));

    // Self-contained guard: if no coreference cue and not elliptical, leave untouched.
    if !has_pronoun && !has_ordinal && !has_file_locative && !is_ellipsis {
        return QueryRewriteResult {
            original_query: trimmed.to_string(),
            rewritten_query: trimmed.to_string(),
            was_rewritten: false,
            resolved_references: Vec::new(),
        };
    }

    // Build recency-ordered entity and path stacks from the latest turns.
    let mut entity_stack: Vec<String> = Vec::new();
    let mut path_stack: Vec<String> = Vec::new();
    let mut seen_e: BTreeSet<String> = BTreeSet::new();
    let mut seen_p: BTreeSet<String> = BTreeSet::new();
    let mut latest_turn_entities: Vec<String> = Vec::new();

    for (idx, turn) in recent_turns
        .iter()
        .rev()
        .take(QUERY_REWRITE_MAX_HISTORY_TURNS)
        .enumerate()
    {
        let (ents, paths) = extract_entities_and_paths_from_text(turn, corpus_entities);
        if idx == 0 {
            latest_turn_entities = ents.clone();
        }
        for e in ents {
            if seen_e.insert(e.to_ascii_lowercase()) {
                entity_stack.push(e);
            }
        }
        for p in paths {
            if seen_p.insert(p.to_ascii_lowercase()) {
                path_stack.push(p);
            }
        }
    }

    if entity_stack.is_empty() && path_stack.is_empty() {
        return QueryRewriteResult {
            original_query: trimmed.to_string(),
            rewritten_query: trimmed.to_string(),
            was_rewritten: false,
            resolved_references: Vec::new(),
        };
    }

    let mut chosen: Vec<String> = Vec::new();
    let push_chosen = |dst: &mut Vec<String>, val: &str| {
        let key = val.to_ascii_lowercase();
        if !lower.contains(&key) && !dst.iter().any(|c| c.eq_ignore_ascii_case(val)) {
            dst.push(val.to_string());
        }
    };

    if has_file_locative
        && let Some(p) = path_stack.first()
    {
        push_chosen(&mut chosen, p);
    }

    let ordinal_pool = match latest_turn_entities.is_empty() {
        true => &entity_stack,
        false => &latest_turn_entities,
    };
    if raw_words.iter().any(|w| COREF_ORDINALS_FIRST.contains(w))
        && let Some(first_e) = ordinal_pool.first()
    {
        push_chosen(&mut chosen, first_e);
    }
    if raw_words.iter().any(|w| COREF_ORDINALS_SECOND.contains(w))
        && let Some(second_e) = ordinal_pool.get(1)
    {
        push_chosen(&mut chosen, second_e);
    }
    if raw_words.iter().any(|w| COREF_ORDINALS_LAST.contains(w))
        && let Some(last_e) = ordinal_pool.last()
    {
        push_chosen(&mut chosen, last_e);
    }

    if chosen.is_empty() {
        for e in entity_stack.iter().take(2) {
            push_chosen(&mut chosen, e);
        }
    }

    if chosen.is_empty() {
        return QueryRewriteResult {
            original_query: trimmed.to_string(),
            rewritten_query: trimmed.to_string(),
            was_rewritten: false,
            resolved_references: Vec::new(),
        };
    }

    let rewritten = format!("{trimmed} ({})", chosen.join(", "));
    QueryRewriteResult {
        original_query: trimmed.to_string(),
        rewritten_query: rewritten,
        was_rewritten: true,
        resolved_references: chosen,
    }
}

/// Scores a query against an FAQ's canonical question and variants with a strict numeric-token
/// conflict guard (`"port 8080"` NEVER collides with `"port 8081"`).
pub fn score_faq_candidate(query: &str, question: &str, variants: &[String]) -> f64 {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return 0.0;
    }
    let q_digits = extract_ascii_digits(q_trimmed);
    let q_terms: BTreeSet<String> = tokenize_terms(q_trimmed)
        .into_iter()
        .filter(|t| !is_stopword(t))
        .collect();
    if q_terms.is_empty() {
        return 0.0;
    }

    let mut best = 0.0f64;
    let candidates = std::iter::once(question).chain(variants.iter().map(String::as_str));
    for cand in candidates {
        let c_trimmed = cand.trim();
        if c_trimmed.is_empty() {
            continue;
        }
        // Strict numeric conflict guard
        let c_digits = extract_ascii_digits(c_trimmed);
        if !q_digits.is_empty() && !c_digits.is_empty() && q_digits != c_digits {
            continue;
        }
        if q_trimmed.eq_ignore_ascii_case(c_trimmed) {
            return 1.0;
        }
        let c_terms: BTreeSet<String> = tokenize_terms(c_trimmed)
            .into_iter()
            .filter(|t| !is_stopword(t))
            .collect();
        if c_terms.is_empty() {
            continue;
        }
        let inter = q_terms.intersection(&c_terms).count() as f64;
        if inter <= 0.0 {
            continue;
        }
        let union = q_terms.union(&c_terms).count().max(1) as f64;
        let jaccard = inter / union;
        let q_recall = inter / (q_terms.len() as f64);
        let c_recall = inter / (c_terms.len() as f64);
        let f1 = (2.0 * q_recall * c_recall) / (q_recall + c_recall).max(1e-9);
        let score = (0.55 * f1 + 0.45 * jaccard).clamp(0.0, 1.0);
        if score > best {
            best = score;
        }
    }

    best
}

pub fn is_faq_direct_hit(score: f64) -> bool {
    score >= FAQ_DIRECT_HIT_MIN_SCORE
}

pub fn is_faq_candidate_hit(score: f64) -> bool {
    score >= FAQ_MATCH_MIN_SCORE
}

/// `MemR3` In-Domain Cousin-Entity Abstention Gate.
/// Detects when the query asks about specific decisive entities (code identifiers, CamelCase names,
/// file paths, or version/numeric tokens) that are ABSENT from retrieved evidence — preventing
/// misleading "cousin" memories (e.g. `SqliteCache` when the user asked about `RedisCache`) from
/// causing hallucinated recall.
pub fn assess_cousin_entity_abstention(
    query: &str,
    hits: &[ScoredMemoryHit],
) -> AbstentionAssessment {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return AbstentionAssessment {
            should_abstain: false,
            entity_coverage: 1.0,
            missing_entities: Vec::new(),
            reason: None,
        };
    }

    let mut decisive: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut sentence_pos = 0usize;
    for raw in trimmed.split_whitespace() {
        let cleaned = raw.trim_matches(|c: char| {
            !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '/' | '.' | ':')
        });
        if is_salient_entity_token(cleaned, sentence_pos) {
            let key = cleaned.to_ascii_lowercase();
            if seen.insert(key) {
                decisive.push(cleaned.to_string());
            }
        }
        if raw.ends_with(['.', '?', '!']) {
            sentence_pos = 0;
        } else {
            sentence_pos = sentence_pos.saturating_add(1);
        }
    }

    if decisive.is_empty() {
        return AbstentionAssessment {
            should_abstain: false,
            entity_coverage: 1.0,
            missing_entities: Vec::new(),
            reason: None,
        };
    }

    if hits.is_empty() {
        return AbstentionAssessment {
            should_abstain: true,
            entity_coverage: 0.0,
            missing_entities: decisive.clone(),
            reason: Some(format!(
                "MemR3 abstained: zero candidate memories for decisive entity/entities [{}]",
                decisive.join(", ")
            )),
        };
    }

    let mut evidence_blob = String::new();
    for hit in hits {
        evidence_blob.push_str(&hit.entry.title.to_ascii_lowercase());
        evidence_blob.push(' ');
        evidence_blob.push_str(&hit.entry.content.to_ascii_lowercase());
        evidence_blob.push(' ');
    }
    let evidence_terms: BTreeSet<String> = tokenize_terms(&evidence_blob).into_iter().collect();

    let mut matched = 0usize;
    let mut missing = Vec::new();
    for entity in &decisive {
        let low = entity.to_ascii_lowercase();
        let entity_parts: Vec<String> = tokenize_terms(&low)
            .into_iter()
            .filter(|t| t.len() >= 2 && !is_stopword(t))
            .collect();
        let exact_sub = evidence_blob.contains(&low);
        let parts_match = !entity_parts.is_empty()
            && entity_parts.iter().all(|part| evidence_terms.contains(part));
        if exact_sub || parts_match {
            matched = matched.saturating_add(1);
        } else {
            missing.push(entity.clone());
        }
    }

    let coverage = (matched as f64) / (decisive.len() as f64);
    let should_abstain = coverage < MEMR3_MIN_ENTITY_COVERAGE;
    let reason = match should_abstain {
        true => Some(format!(
            "MemR3 cousin-entity abstention: decisive query entity/entities [{}] missing from retrieved hits (coverage {:.0}%)",
            missing.join(", "),
            coverage * 100.0
        )),
        false => None,
    };

    AbstentionAssessment {
        should_abstain,
        entity_coverage: coverage,
        missing_entities: missing,
        reason,
    }
}

/// Revision-, scope-, TTL-, and digit-guarded LRU `SemanticQueryCache` for sub-20µs repeat
/// and high-overlap paraphrase memory lookups.
#[derive(Debug, Clone)]
struct CachedQueryEntry {
    revision: u64,
    scope_key: String,
    include_global: bool,
    show_forgotten: bool,
    min_score_bits: u64,
    limit: usize,
    normalized_query: String,
    terms: BTreeSet<String>,
    digits: BTreeSet<String>,
    hits: Vec<ScoredMemoryHit>,
    inserted_at: Instant,
}

#[derive(Debug, Default)]
pub struct SemanticQueryCache {
    entries: VecDeque<CachedQueryEntry>,
}

impl SemanticQueryCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn get(
        &mut self,
        revision: u64,
        scope_key: &str,
        include_global: bool,
        show_forgotten: bool,
        min_score: f64,
        limit: usize,
        query: &str,
    ) -> Option<Vec<ScoredMemoryHit>> {
        let now = Instant::now();
        let ttl = Duration::from_secs(SEMANTIC_QUERY_CACHE_TTL_SECS);
        let norm = query.trim().to_ascii_lowercase();
        let q_terms: BTreeSet<String> = tokenize_terms(&norm)
            .into_iter()
            .filter(|t| !is_stopword(t))
            .collect();
        let q_digits = extract_ascii_digits(&norm);
        let min_score_bits = min_score.to_bits();

        // Purge stale revisions or expired TTL entries lazily.
        self.entries
            .retain(|e| e.revision == revision && now.duration_since(e.inserted_at) <= ttl);

        let mut hit_idx: Option<usize> = None;
        let mut best_sim = 0.0f64;

        for (idx, entry) in self.entries.iter().enumerate() {
            if entry.scope_key != scope_key
                || entry.include_global != include_global
                || entry.show_forgotten != show_forgotten
                || entry.min_score_bits != min_score_bits
                || entry.limit < limit
            {
                continue;
            }
            if entry.normalized_query == norm {
                hit_idx = Some(idx);
                break;
            }
            // Strict numeric lock: paraphrases with differing numbers MUST miss.
            if entry.digits != q_digits || q_terms.is_empty() || entry.terms.is_empty() {
                continue;
            }
            let inter = q_terms.intersection(&entry.terms).count() as f64;
            let union = q_terms.union(&entry.terms).count().max(1) as f64;
            let sim = inter / union;
            if sim >= SEMANTIC_QUERY_CACHE_MIN_JACCARD && sim > best_sim {
                best_sim = sim;
                hit_idx = Some(idx);
            }
        }

        let idx = hit_idx?;
        let entry = self.entries.remove(idx)?;
        let mut hits = entry.hits.clone();
        hits.truncate(limit);
        self.entries.push_back(entry);
        Some(hits)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &mut self,
        revision: u64,
        scope_key: &str,
        include_global: bool,
        show_forgotten: bool,
        min_score: f64,
        limit: usize,
        query: &str,
        hits: Vec<ScoredMemoryHit>,
    ) {
        let norm = query.trim().to_ascii_lowercase();
        let terms: BTreeSet<String> = tokenize_terms(&norm)
            .into_iter()
            .filter(|t| !is_stopword(t))
            .collect();
        let digits = extract_ascii_digits(&norm);
        let min_score_bits = min_score.to_bits();

        // Replace existing exact slot if present
        if let Some(pos) = self.entries.iter().position(|e| {
            e.revision == revision
                && e.scope_key == scope_key
                && e.include_global == include_global
                && e.show_forgotten == show_forgotten
                && e.min_score_bits == min_score_bits
                && e.normalized_query == norm
        }) {
            self.entries.remove(pos);
        }

        while self.entries.len() >= SEMANTIC_QUERY_CACHE_MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(CachedQueryEntry {
            revision,
            scope_key: scope_key.to_string(),
            include_global,
            show_forgotten,
            min_score_bits,
            limit,
            normalized_query: norm,
            terms,
            digits,
            hits,
            inserted_at: Instant::now(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use zenko_core::MemoryEntry;

    fn sample_hit(title: &str, content: &str) -> ScoredMemoryHit {
        ScoredMemoryHit {
            entry: MemoryEntry {
                id: "m1".into(),
                scope: "global".into(),
                kind: "fact".into(),
                category: None,
                owner_scope: None,
                title: title.into(),
                content: content.into(),
                salience: 1.0,
                access_count: 1,
                last_accessed_at: None,
                updated_at: None,
                content_simhash: 0,
                source_session_id: None,
                source_event_id: None,
                archived: false,
                created_at: Utc::now(),
                valid_from: None,
                valid_until: None,
                claim_key: None,
                belief: 0.8,
                uncertainty: 0.2,
                needs_reverification: false,
                immutable: false,
                forget_after: None,
                forgotten_at: None,
                forget_reason: None,
                source_trust: "agent_inferred".into(),
            },
            score: 0.85,
            stale_paths: Vec::new(),
        }
    }

    #[test]
    fn rewrites_pronouns_ordinals_and_locatives_while_leaving_standalone_intact() {
        let turns = vec![
            "Compare SqliteStore and TurboQuantCodec inside crates/zenko-memory/src/turboquant.rs".to_string(),
        ];
        let corpus = vec!["SqliteStore".to_string(), "TurboQuantCodec".to_string()];

        let r1 = rewrite_followup_query("How fast is the second one?", &turns, &corpus);
        assert!(r1.was_rewritten);
        assert!(r1.rewritten_query.contains("TurboQuantCodec"));

        let r2 = rewrite_followup_query("Check its timeout in that file", &turns, &corpus);
        assert!(r2.was_rewritten);
        assert!(r2.rewritten_query.contains("crates/zenko-memory/src/turboquant.rs"));

        let standalone =
            rewrite_followup_query("Show SQLite journal_mode setting", &turns, &corpus);
        assert!(!standalone.was_rewritten);
        assert_eq!(standalone.rewritten_query, "Show SQLite journal_mode setting");
    }

    #[test]
    fn faq_numeric_conflict_guard_blocks_wrong_port_collision() {
        let s_same = score_faq_candidate(
            "which port does daemon use 8080",
            "Which port does daemon use 8080?",
            &[],
        );
        let s_diff = score_faq_candidate(
            "which port does daemon use 8081",
            "Which port does daemon use 8080?",
            &[],
        );
        assert!(s_same >= FAQ_DIRECT_HIT_MIN_SCORE);
        assert_eq!(s_diff, 0.0);
    }

    #[test]
    fn memr3_cousin_entity_abstention_catches_missing_decisive_identifier() {
        let hits = vec![sample_hit(
            "SqliteCache configuration",
            "SqliteCache uses WAL mode with 2MB page cache.",
        )];
        let cousin = assess_cousin_entity_abstention("How is RedisClusterCache configured?", &hits);
        assert!(cousin.should_abstain);
        assert!(cousin.missing_entities.iter().any(|e| e == "RedisClusterCache"));

        let grounded = assess_cousin_entity_abstention("How is SqliteCache configured?", &hits);
        assert!(!grounded.should_abstain);
    }

    #[test]
    fn semantic_query_cache_enforces_revision_and_digit_lock() {
        let mut cache = SemanticQueryCache::new();
        let hits = vec![sample_hit("Port", "Daemon uses 8080")];
        cache.put(1, "global", true, false, 0.0, 10, "daemon port 8080", hits.clone());
        assert!(cache.get(1, "global", true, false, 0.0, 10, "daemon port 8080").is_some());
        // Different digit must miss
        assert!(cache.get(1, "global", true, false, 0.0, 10, "daemon port 8081").is_none());
        // Bumped revision must invalidate
        assert!(cache.get(2, "global", true, false, 0.0, 10, "daemon port 8080").is_none());
    }
}
