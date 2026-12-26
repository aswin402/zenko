//! Pure-Rust, zero-LLM, zero-regex Tier-2 Semantic Overlap & Intra-Skill Redundancy Engine.
//!
//! Combines IDF-weighted unigram/bigram TF-IDF cosine similarity, shingle Jaccard overlap,
//! and baseline-calibrated 64-bit FNV-1a SimHash similarity to detect:
//! 1. Inter-skill semantic duplication across the active catalog (even when `triggers[]` differ)
//! 2. Intra-skill redundant sections/paragraphs within a single skill
//! 3. Turn-0 pairwise redundancy suppression so duplicate skills never double-load on one turn

use crate::algorithms::{
    compute_simhash64, hamming_distance, is_stopword, shingle_jaccard, tokenize_terms,
};
use crate::snapshot::SkillDoc;
use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{
    SKILL_INTRA_REDUNDANCY_THRESHOLD, SKILL_INTRA_SECTION_MIN_TOKENS,
    SKILL_OVERLAP_BIGRAM_WEIGHT, SKILL_OVERLAP_CATALOG_WARN_THRESHOLD,
    SKILL_OVERLAP_COSINE_WEIGHT, SKILL_OVERLAP_MAX_REPORT_PAIRS,
    SKILL_OVERLAP_MERGE_SUGGEST_THRESHOLD, SKILL_OVERLAP_MIN_TOKENS,
    SKILL_OVERLAP_PARAPHRASE_COSINE_FACTOR, SKILL_OVERLAP_SHINGLE_WEIGHT,
    SKILL_OVERLAP_SIMHASH_WEIGHT, SkillCatalogOverlapPair, SkillIntraRedundancyHit,
    SkillOverlapRecommendation, SkillOverlapReport, SkillStatus,
};

struct SkillFingerprint {
    slug: String,
    token_estimate: usize,
    combined_text: String,
    simhash: u64,
    term_counts: BTreeMap<String, u32>,
    unigram_count: usize,
}

fn extract_semantic_terms(text: &str) -> (BTreeMap<String, u32>, usize) {
    let unigrams: Vec<String> = tokenize_terms(text)
        .into_iter()
        .filter(|t| t.len() >= 3 && !is_stopword(t))
        .collect();
    let count = unigrams.len();
    let mut freqs: BTreeMap<String, u32> = BTreeMap::new();
    for t in &unigrams {
        *freqs.entry(t.clone()).or_insert(0) += 1;
    }
    for win in unigrams.windows(2) {
        if win[0] != win[1] {
            let bigram = format!("{}_{}", win[0], win[1]);
            *freqs.entry(bigram).or_insert(0) += 1;
        }
    }
    (freqs, count)
}

fn build_skill_fingerprint(skill: &SkillDoc) -> SkillFingerprint {
    let combined_text = format!("{}\n{}", skill.description.trim(), skill.content.trim());
    let (term_counts, unigram_count) = extract_semantic_terms(&combined_text);
    let simhash = compute_simhash64(&combined_text);
    SkillFingerprint {
        slug: skill.slug.clone(),
        token_estimate: skill.token_estimate,
        combined_text,
        simhash,
        term_counts,
        unigram_count,
    }
}

fn build_idf_map(fps: &[SkillFingerprint]) -> Option<BTreeMap<String, f64>> {
    // On very small catalogs (< 5 docs), IDF artificially downweights a true duplicate pair
    // because a single pair accounts for >= 50% of document frequency; use uniform TF weights.
    if fps.len() < 5 {
        return None;
    }
    let n = fps.len() as f64;
    let mut df: BTreeMap<String, usize> = BTreeMap::new();
    for fp in fps {
        for term in fp.term_counts.keys() {
            *df.entry(term.clone()).or_insert(0) += 1;
        }
    }
    Some(
        df.into_iter()
            .map(|(term, d)| {
                let idf = ((n + 1.0) / (d as f64 + 1.0)).ln() + 1.0;
                (term, idf)
            })
            .collect(),
    )
}

fn tfidf_vector(
    term_counts: &BTreeMap<String, u32>,
    idf: Option<&BTreeMap<String, f64>>,
) -> (BTreeMap<String, f64>, f64) {
    let mut vec_map: BTreeMap<String, f64> = BTreeMap::new();
    let mut norm_sq = 0.0f64;
    for (term, &cnt) in term_counts {
        let tf = 1.0 + (f64::from(cnt)).ln();
        let kind_weight = match term.contains('_') {
            true => SKILL_OVERLAP_BIGRAM_WEIGHT,
            false => 1.0,
        };
        let w = tf * kind_weight * idf.and_then(|m| m.get(term).copied()).unwrap_or(1.0);
        norm_sq += w * w;
        vec_map.insert(term.clone(), w);
    }
    (vec_map, norm_sq.sqrt())
}

fn cosine_and_shared_terms(
    a_vec: &BTreeMap<String, f64>,
    a_norm: f64,
    b_vec: &BTreeMap<String, f64>,
    b_norm: f64,
) -> (f64, Vec<String>) {
    if a_norm <= 0.0 || b_norm <= 0.0 {
        return (0.0, Vec::new());
    }
    let mut dot = 0.0f64;
    let mut shared: Vec<(f64, &str)> = Vec::new();
    let (smaller, larger) = match a_vec.len() <= b_vec.len() {
        true => (a_vec, b_vec),
        false => (b_vec, a_vec),
    };
    for (term, &wa) in smaller {
        if let Some(&wb) = larger.get(term) {
            let prod = wa * wb;
            dot += prod;
            if !term.contains('_') {
                shared.push((prod, term.as_str()));
            }
        }
    }
    shared.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1.cmp(y.1)));
    let top_shared: Vec<String> = shared
        .into_iter()
        .take(6)
        .map(|(_, t)| t.to_string())
        .collect();
    ((dot / (a_norm * b_norm)).clamp(0.0, 1.0), top_shared)
}

/// Converts 64-bit SimHash Hamming distance into a `[0.0, 1.0]` similarity strictly above the
/// random 32-bit half-space baseline so unrelated documents contribute `0.0`.
fn calibrated_simhash_similarity(hamming: u32) -> f64 {
    f64::from(32u32.saturating_sub(hamming)) / 32.0
}

fn hybrid_similarity_metrics(
    a: &SkillFingerprint,
    a_vec: &BTreeMap<String, f64>,
    a_norm: f64,
    b: &SkillFingerprint,
    b_vec: &BTreeMap<String, f64>,
    b_norm: f64,
) -> (f64, f64, f64, u32, Vec<String>) {
    let (cosine, shared) = cosine_and_shared_terms(a_vec, a_norm, b_vec, b_norm);
    let shingle = shingle_jaccard(&a.combined_text, &b.combined_text);
    let ham = hamming_distance(a.simhash, b.simhash);
    let simhash_sim = calibrated_simhash_similarity(ham);
    let blended = SKILL_OVERLAP_COSINE_WEIGHT * cosine
        + SKILL_OVERLAP_SHINGLE_WEIGHT * shingle
        + SKILL_OVERLAP_SIMHASH_WEIGHT * simhash_sim;
    let paraphrase_floor = cosine * SKILL_OVERLAP_PARAPHRASE_COSINE_FACTOR;
    let score = blended.max(paraphrase_floor).clamp(0.0, 1.0);
    (round3(score), round3(cosine), round3(shingle), ham, shared)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn classify_recommendation(similarity: f64) -> SkillOverlapRecommendation {
    match similarity {
        s if s >= SKILL_OVERLAP_MERGE_SUGGEST_THRESHOLD => {
            SkillOverlapRecommendation::MergeIntoExisting
        }
        s if s >= SKILL_OVERLAP_CATALOG_WARN_THRESHOLD => {
            SkillOverlapRecommendation::ReviewOverlap
        }
        _ => SkillOverlapRecommendation::Distinct,
    }
}

/// Fast pairwise semantic redundancy predicate used by Turn-0 `<recommended_skills>` to prevent
/// co-injecting duplicate skills on the same turn.
pub fn are_skills_semantically_redundant(a: &SkillDoc, b: &SkillDoc, threshold: f64) -> bool {
    if a.slug.eq_ignore_ascii_case(&b.slug) {
        return true;
    }
    let fp_a = build_skill_fingerprint(a);
    let fp_b = build_skill_fingerprint(b);
    if fp_a.unigram_count < SKILL_OVERLAP_MIN_TOKENS
        || fp_b.unigram_count < SKILL_OVERLAP_MIN_TOKENS
    {
        return false;
    }
    let (va, na) = tfidf_vector(&fp_a.term_counts, None);
    let (vb, nb) = tfidf_vector(&fp_b.term_counts, None);
    let (sim, _, _, _, _) = hybrid_similarity_metrics(&fp_a, &va, na, &fp_b, &vb, nb);
    sim >= threshold
}

/// Finds existing active skills in `catalog` that semantically overlap `candidate` at or above
/// `min_similarity`, sorted by descending similarity.
pub fn find_overlapping_skills_for(
    candidate: &SkillDoc,
    catalog: &[SkillDoc],
    min_similarity: f64,
) -> Vec<SkillCatalogOverlapPair> {
    let cand_fp = build_skill_fingerprint(candidate);
    if cand_fp.unigram_count < SKILL_OVERLAP_MIN_TOKENS {
        return Vec::new();
    }
    let mut fps: Vec<SkillFingerprint> = Vec::with_capacity(catalog.len() + 1);
    fps.push(cand_fp);
    for other in catalog.iter().filter(|s| {
        s.enabled
            && s.status == SkillStatus::Active
            && !s.slug.eq_ignore_ascii_case(&candidate.slug)
    }) {
        let fp = build_skill_fingerprint(other);
        if fp.unigram_count >= SKILL_OVERLAP_MIN_TOKENS {
            fps.push(fp);
        }
    }
    if fps.len() <= 1 {
        return Vec::new();
    }
    let idf = build_idf_map(&fps);
    let (cand_vec, cand_norm) = tfidf_vector(&fps[0].term_counts, idf.as_ref());
    let mut hits: Vec<SkillCatalogOverlapPair> = Vec::new();

    for other_fp in &fps[1..] {
        let (other_vec, other_norm) = tfidf_vector(&other_fp.term_counts, idf.as_ref());
        let (sim, cosine, shingle, ham, shared) = hybrid_similarity_metrics(
            &fps[0],
            &cand_vec,
            cand_norm,
            other_fp,
            &other_vec,
            other_norm,
        );
        if sim >= min_similarity {
            hits.push(SkillCatalogOverlapPair {
                slug_a: candidate.slug.clone(),
                slug_b: other_fp.slug.clone(),
                similarity: sim,
                cosine_score: cosine,
                shingle_score: shingle,
                simhash_distance: ham,
                shared_terms: shared,
                recommendation: classify_recommendation(sim),
            });
        }
    }
    hits.sort_by(|a, b| {
        b.similarity
            .total_cmp(&a.similarity)
            .then_with(|| a.slug_b.cmp(&b.slug_b))
    });
    hits.truncate(SKILL_OVERLAP_MAX_REPORT_PAIRS);
    hits
}

struct SkillSectionBlock {
    label: String,
    text: String,
    term_counts: BTreeMap<String, u32>,
    unigram_count: usize,
    token_estimate: usize,
}

fn split_skill_sections(content: &str) -> Vec<SkillSectionBlock> {
    let mut raw_blocks: Vec<(String, String)> = Vec::new();
    let mut cur_heading = String::from("Intro");
    let mut cur_buf = String::new();
    let mut in_fence = false;
    let mut para_idx = 0usize;

    let flush = |heading: &str, buf: &mut String, idx: &mut usize, out: &mut Vec<(String, String)>| {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            *idx += 1;
            let label = match heading.is_empty() {
                true => format!("Section #{idx}"),
                false => format!("{heading} (#{idx})"),
            };
            out.push((label, trimmed.to_string()));
        }
        buf.clear();
    };

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(h) = trimmed.strip_prefix('#') {
            flush(&cur_heading, &mut cur_buf, &mut para_idx, &mut raw_blocks);
            cur_heading = h.trim_start_matches('#').trim().to_string();
            continue;
        }
        if trimmed.is_empty() {
            flush(&cur_heading, &mut cur_buf, &mut para_idx, &mut raw_blocks);
            continue;
        }
        cur_buf.push_str(trimmed);
        cur_buf.push('\n');
    }
    flush(&cur_heading, &mut cur_buf, &mut para_idx, &mut raw_blocks);

    raw_blocks
        .into_iter()
        .filter_map(|(label, text)| {
            let (term_counts, unigram_count) = extract_semantic_terms(&text);
            let token_estimate = (text.len() / 4).max(1);
            match unigram_count >= SKILL_INTRA_SECTION_MIN_TOKENS {
                true => Some(SkillSectionBlock {
                    label,
                    text,
                    term_counts,
                    unigram_count,
                    token_estimate,
                }),
                false => None,
            }
        })
        .collect()
}

fn detect_intra_skill_redundancy_with_tokens(
    skill: &SkillDoc,
) -> (Vec<SkillIntraRedundancyHit>, usize) {
    let sections = split_skill_sections(&skill.content);
    if sections.len() < 2 {
        return (Vec::new(), 0);
    }
    let vecs: Vec<(BTreeMap<String, f64>, f64)> = sections
        .iter()
        .map(|s| tfidf_vector(&s.term_counts, None))
        .collect();

    let mut hits: Vec<SkillIntraRedundancyHit> = Vec::new();
    let mut counted_sections: BTreeSet<usize> = BTreeSet::new();
    let mut redundant_tokens: usize = 0;

    for i in 0..sections.len() {
        for j in (i + 1)..sections.len() {
            let (cos, shared) = cosine_and_shared_terms(&vecs[i].0, vecs[i].1, &vecs[j].0, vecs[j].1);
            let sh = shingle_jaccard(&sections[i].text, &sections[j].text);
            let sim = round3((0.65 * cos + 0.35 * sh).clamp(0.0, 1.0));
            if sim >= SKILL_INTRA_REDUNDANCY_THRESHOLD
                && sections[i].unigram_count >= SKILL_INTRA_SECTION_MIN_TOKENS
                && sections[j].unigram_count >= SKILL_INTRA_SECTION_MIN_TOKENS
            {
                if counted_sections.insert(j) {
                    redundant_tokens = redundant_tokens
                        .saturating_add(sections[i].token_estimate.min(sections[j].token_estimate));
                }
                hits.push(SkillIntraRedundancyHit {
                    slug: skill.slug.clone(),
                    section_a: sections[i].label.clone(),
                    section_b: sections[j].label.clone(),
                    similarity: sim,
                    shared_terms: shared,
                });
            }
        }
    }
    hits.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    hits.truncate(6);
    (hits, redundant_tokens)
}

/// Detects near-duplicate sections or paragraphs repeated within a single skill body.
pub fn detect_intra_skill_redundancy(skill: &SkillDoc) -> Vec<SkillIntraRedundancyHit> {
    detect_intra_skill_redundancy_with_tokens(skill).0
}

/// Runs full Tier-2 semantic overlap and intra-skill redundancy analysis over `skills`.
pub fn analyze_skill_catalog_overlap(skills: &[SkillDoc]) -> SkillOverlapReport {
    let active: Vec<&SkillDoc> = skills
        .iter()
        .filter(|s| s.enabled && s.status == SkillStatus::Active)
        .collect();
    let fps: Vec<SkillFingerprint> = active
        .iter()
        .map(|s| build_skill_fingerprint(s))
        .filter(|fp| fp.unigram_count >= SKILL_OVERLAP_MIN_TOKENS)
        .collect();
    let idf = build_idf_map(&fps);
    let vecs: Vec<(BTreeMap<String, f64>, f64)> = fps
        .iter()
        .map(|fp| tfidf_vector(&fp.term_counts, idf.as_ref()))
        .collect();

    let mut catalog_overlaps: Vec<SkillCatalogOverlapPair> = Vec::new();
    let mut redundant_slugs: BTreeSet<String> = BTreeSet::new();
    let mut estimated_redundant_tokens: usize = 0;

    for i in 0..fps.len() {
        for j in (i + 1)..fps.len() {
            let (sim, cosine, shingle, ham, shared) = hybrid_similarity_metrics(
                &fps[i],
                &vecs[i].0,
                vecs[i].1,
                &fps[j],
                &vecs[j].0,
                vecs[j].1,
            );
            if sim >= SKILL_OVERLAP_CATALOG_WARN_THRESHOLD {
                let smaller_toks = fps[i].token_estimate.min(fps[j].token_estimate);
                if redundant_slugs.insert(fps[j].slug.clone()) {
                    estimated_redundant_tokens =
                        estimated_redundant_tokens.saturating_add(smaller_toks);
                }
                catalog_overlaps.push(SkillCatalogOverlapPair {
                    slug_a: fps[i].slug.clone(),
                    slug_b: fps[j].slug.clone(),
                    similarity: sim,
                    cosine_score: cosine,
                    shingle_score: shingle,
                    simhash_distance: ham,
                    shared_terms: shared,
                    recommendation: classify_recommendation(sim),
                });
            }
        }
    }
    catalog_overlaps.sort_by(|a, b| {
        b.similarity
            .total_cmp(&a.similarity)
            .then_with(|| a.slug_a.cmp(&b.slug_a))
    });
    catalog_overlaps.truncate(SKILL_OVERLAP_MAX_REPORT_PAIRS);

    let mut intra_redundancies: Vec<SkillIntraRedundancyHit> = Vec::new();
    for sk in &active {
        let (hits, intra_toks) = detect_intra_skill_redundancy_with_tokens(sk);
        if !redundant_slugs.contains(&sk.slug) {
            estimated_redundant_tokens = estimated_redundant_tokens.saturating_add(intra_toks);
        }
        intra_redundancies.extend(hits);
    }
    intra_redundancies.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    intra_redundancies.truncate(SKILL_OVERLAP_MAX_REPORT_PAIRS);

    SkillOverlapReport {
        skills_analyzed: active.len(),
        catalog_overlaps,
        intra_redundancies,
        estimated_redundant_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_skills::builtin_skills;
    use crate::starter_packs::all_starter_pack_skill_templates;
    use zenko_core::{SkillAuthor, SkillSource};

    fn make_doc(slug: &str, desc: &str, triggers: &[&str], content: &str) -> SkillDoc {
        SkillDoc {
            slug: slug.into(),
            name: slug.into(),
            description: desc.into(),
            content: content.into(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::User,
            source: SkillSource::Global,
            triggers: triggers.iter().map(|s| (*s).to_string()).collect(),
            allowed_tools: Vec::new(),
            paths: Vec::new(),
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 120,
            subfiles: Vec::new(),
            source_dir: None,
            file_path: None,
        }
    }

    #[test]
    fn detects_inter_skill_semantic_duplicates_even_with_disjoint_triggers() {
        let rust_a = make_doc(
            "rust-error-discipline",
            "Production Rust error safety: never unwrap or expect in production paths, prefer enum match dispatch and borrowed slices.",
            &["cargo compile error"],
            "Never call unwrap or expect in production Rust code. Propagate typed errors with the question mark operator, ok_or_else, or explicit match fallbacks. Borrow slices instead of cloning strings unnecessarily, and run cargo check and cargo test after edits.",
        );
        let rust_b = make_doc(
            "cargo-safety-playbook",
            "Rust production discipline: avoid unwrap and expect in runtime paths, use enum match dispatch and borrowed slices.",
            &["fix panic crash"],
            "Do not use unwrap or expect in production Rust code. Propagate typed errors using question mark, ok_or_else, or explicit match fallbacks. Borrow slices instead of unnecessary clones, and run cargo check and cargo test after edits.",
        );
        let py_other = make_doc(
            "python-fastapi-async",
            "Async Python FastAPI SQLAlchemy patterns with Pydantic v2 validation and pytest fixtures.",
            &["fastapi route"],
            "Annotate FastAPI endpoint handlers with Pydantic v2 response models. Close SQLAlchemy async sessions using async context managers and run pytest with httpx AsyncClient before finishing.",
        );

        let rep = analyze_skill_catalog_overlap(&[rust_a.clone(), rust_b.clone(), py_other.clone()]);
        assert_eq!(rep.catalog_overlaps.len(), 1);
        let pair = &rep.catalog_overlaps[0];
        assert_eq!(pair.slug_a, "rust-error-discipline");
        assert_eq!(pair.slug_b, "cargo-safety-playbook");
        assert!(pair.similarity >= SKILL_OVERLAP_MERGE_SUGGEST_THRESHOLD, "sim={}", pair.similarity);
        assert_eq!(pair.recommendation, SkillOverlapRecommendation::MergeIntoExisting);
        assert!(are_skills_semantically_redundant(&rust_a, &rust_b, SKILL_OVERLAP_CATALOG_WARN_THRESHOLD));
        assert!(!are_skills_semantically_redundant(&rust_a, &py_other, SKILL_OVERLAP_CATALOG_WARN_THRESHOLD));
    }

    #[test]
    fn detects_intra_skill_redundant_sections_and_keeps_builtins_clean() {
        let dup_skill = make_doc(
            "bloated-guide",
            "Deployment checklist with repeated sections.",
            &["deploy release"],
            "## Pre-Flight Checks\nRun cargo check across the workspace, execute full unit tests, verify database migrations cleanly, and confirm zero untracked secrets remain before tagging.\n\n## Final Release Gate\nRun cargo check across the workspace, execute full unit tests, verify database migrations cleanly, and confirm zero untracked secrets remain before tagging.\n",
        );
        let intra = detect_intra_skill_redundancy(&dup_skill);
        assert_eq!(intra.len(), 1, "expected 1 duplicate section hit: {intra:?}");
        assert!(intra[0].similarity >= SKILL_INTRA_REDUNDANCY_THRESHOLD);

        // Built-in & starter-pack catalog must have ZERO false-positive MergeIntoExisting pairs!
        let mut builtins = builtin_skills();
        builtins.extend(all_starter_pack_skill_templates());
        let rep = analyze_skill_catalog_overlap(&builtins);
        let merge_fps: Vec<_> = rep
            .catalog_overlaps
            .iter()
            .filter(|p| p.recommendation == SkillOverlapRecommendation::MergeIntoExisting)
            .collect();
        assert!(
            merge_fps.is_empty(),
            "built-in skills should not trigger false MergeIntoExisting pairs: {merge_fps:?}"
        );
    }

    #[test]
    fn detects_paraphrased_duplicates_inside_full_catalog_and_counts_intra_tokens() {
        let mut catalog = builtin_skills();
        catalog.extend(all_starter_pack_skill_templates());
        let skill_a = make_doc(
            "rust-release-guard",
            "Deterministic Rust workspace release checklist (rust-release-guard)",
            &["cargo-ship", "release-rust"],
            "## Release Workflow\nBefore publishing or tagging a Rust workspace release, run cargo check across the workspace, execute cargo test for every crate, synchronize Cargo.lock after incrementing the workspace semver patch version, document all changes in CHANGELOG.md, verify clean git status, create a version git tag, and push both main and the new tag to origin.\n\n## Artifact Hygiene\nAlways prune stale test executables and sweep older cargo target artifacts so disk usage remains compact across repeated release bumps.",
        );
        let skill_b = make_doc(
            "crate-publish-guide",
            "Deterministic Rust workspace release checklist (crate-publish-guide)",
            &["semver-tag", "publish-crate"],
            "## Release Steps\nBefore tagging or publishing a Rust workspace release, run cargo check across all crates, execute cargo test for the workspace, update Cargo.lock after bumping the semver patch version, record release notes in CHANGELOG.md, check clean git status, tag the release commit, and push main plus the release tag to origin.\n\n## Pre-Push Checklist\nBefore tagging or publishing a Rust workspace release, run cargo check across all crates, execute cargo test for the workspace, update Cargo.lock after bumping the semver patch version, record release notes in CHANGELOG.md, check clean git status, tag the release commit, and push main plus the release tag to origin.",
        );
        catalog.push(skill_a);
        catalog.push(skill_b.clone());

        let rep = analyze_skill_catalog_overlap(&catalog);
        assert!(
            rep.catalog_overlaps.iter().any(|p| {
                (p.slug_a == "rust-release-guard" && p.slug_b == "crate-publish-guide")
                    || (p.slug_a == "crate-publish-guide" && p.slug_b == "rust-release-guard")
            }),
            "expected paraphrased pair to be detected in full 39-skill catalog: {:?}",
            rep.catalog_overlaps
        );
        assert!(rep.estimated_redundant_tokens > 0);

        // Standalone intra-skill duplicate also contributes > 0 estimated redundant tokens
        let intra_only = analyze_skill_catalog_overlap(&[skill_b]);
        assert_eq!(intra_only.intra_redundancies.len(), 1);
        assert!(
            intra_only.estimated_redundant_tokens > 0,
            "intra-skill redundancy must contribute to estimated_redundant_tokens"
        );
    }
}
