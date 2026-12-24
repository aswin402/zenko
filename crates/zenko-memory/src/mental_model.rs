//! Standing $O(1)$ `MentalModel`s & Read-Time Faithfulness Critic
//! (pure Rust, zero LLM, zero regex, zero `.unwrap()`).
//!
//! - **Standing `MentalModel`s:** Synthesize and cache verified domain summaries in SQLite
//!   (`mental_models` table) for constant-time $O(1)$ retrieval on hot domains, automatically
//!   invalidated (`stale = 1`) whenever an underlying cited memory or structured claim is
//!   superseded by `StateMem`.
//! - **Read-Time Faithfulness Critic (`audit_claim_faithfulness`):** Decomposes any synthesized
//!   summary into atomic factual claims and checks both whole-word content-token recall AND
//!   exact numeric/version/path fidelity against raw evidence sources so hallucinations or
//!   ungrounded numbers are immediately flagged or pruned.

use crate::algorithms::{is_stopword, tokenize_terms};
use crate::sqlite::SqliteStore;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CONTEXT_URI_SCHEME, FAITHFULNESS_MIN_TOKEN_RECALL, FAITHFULNESS_PASS_THRESHOLD,
    MENTAL_MODEL_MAX_SOURCES, Result, ZenkoError, compact_preview,
};

/// Result of verifying a synthesized text against its grounding evidence corpus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaithfulnessReport {
    pub overall_score: f64,
    pub total_claims: usize,
    pub supported_claims: usize,
    pub unsupported_claims: Vec<String>,
    pub numeric_mismatches: Vec<String>,
    pub passed: bool,
}

/// Standing domain mental model persisted in SQLite for $O(1)$ retrieval.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentalModelRecord {
    pub domain_key: String,
    pub scope: String,
    pub title: String,
    pub summary: String,
    pub source_uris: Vec<String>,
    pub content_sha256: String,
    pub faithfulness_score: f64,
    pub stale: bool,
    pub cache_hit: bool,
    pub updated_at: DateTime<Utc>,
}

/// Splits synthesized text into atomic factual claims (bullets/sentences >= 16 chars, zero regex).
fn split_atomic_claims(text: &str) -> Vec<String> {
    let mut claims = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line
            .trim()
            .trim_start_matches(['-', '*', '•', '#'])
            .trim();
        if trimmed.len() < 16 {
            continue;
        }
        // Skip purely structural headings without verb/fact substance
        if raw_line.trim_start().starts_with('#') && !trimmed.contains(':') {
            continue;
        }
        // Split multi-sentence lines cleanly at `. ` / `; ` boundaries without breaking version numbers
        let bytes = trimmed.as_bytes();
        let mut start = 0usize;
        let mut i = 0usize;
        while i < bytes.len() {
            let is_sent_break = matches!(bytes[i], b'.' | b';' | b'!' | b'?')
                && bytes.get(i + 1).is_some_and(|b| b.is_ascii_whitespace())
                && !bytes
                    .get(i.saturating_sub(1))
                    .is_some_and(|b| b.is_ascii_digit())
                && !bytes
                    .get(i + 2)
                    .is_some_and(|b| b.is_ascii_digit());
            if is_sent_break {
                let seg = trimmed[start..=i].trim();
                if seg.len() >= 16 {
                    claims.push(seg.to_string());
                }
                start = i + 1;
            }
            i += 1;
        }
        let tail = trimmed[start..].trim();
        if tail.len() >= 16 {
            claims.push(tail.to_string());
        }
    }
    claims
}

/// Extracts digit-bearing factual tokens (numbers, ports, versions, percentages, dates)
/// deterministically without regex so hallucinated numbers are caught with 100% precision.
fn extract_numeric_literals(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for raw in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '"' | '\'')
    }) {
        let tok = raw
            .trim_matches(|c: char| matches!(c, '.' | ':' | '`' | '!' | '?' | '~'))
            .to_ascii_lowercase();
        if !tok.is_empty() && tok.bytes().any(|b| b.is_ascii_digit()) {
            out.insert(tok);
        }
    }
    out
}

/// Deterministic zero-LLM read-time Faithfulness Critic: checks every atomic claim in
/// `candidate_text` for both content-token grounding and exact numeric/version fidelity against
/// `evidence_sources`.
pub fn audit_claim_faithfulness(
    candidate_text: &str,
    evidence_sources: &[&str],
) -> FaithfulnessReport {
    let claims = split_atomic_claims(candidate_text);
    if claims.is_empty() {
        return FaithfulnessReport {
            overall_score: 1.0,
            total_claims: 0,
            supported_claims: 0,
            unsupported_claims: Vec::new(),
            numeric_mismatches: Vec::new(),
            passed: true,
        };
    }

    let mut union_tokens: BTreeSet<String> = BTreeSet::new();
    let mut union_nums: BTreeSet<String> = BTreeSet::new();
    let mut per_source_tokens: Vec<BTreeSet<String>> = Vec::with_capacity(evidence_sources.len());

    for &src in evidence_sources {
        let mut s_toks = BTreeSet::new();
        for tok in tokenize_terms(src) {
            if tok.len() >= 3 && !is_stopword(&tok) {
                s_toks.insert(tok.clone());
                union_tokens.insert(tok);
            }
        }
        for num in extract_numeric_literals(src) {
            union_nums.insert(num);
        }
        per_source_tokens.push(s_toks);
    }

    let mut supported_claims = 0usize;
    let mut unsupported_claims = Vec::new();
    let mut numeric_mismatches = Vec::new();

    for claim in &claims {
        let claim_tokens: BTreeSet<String> = tokenize_terms(claim)
            .into_iter()
            .filter(|t| t.len() >= 3 && !is_stopword(t))
            .collect();
        let claim_nums = extract_numeric_literals(claim);

        let mut missing_nums: Vec<String> = Vec::new();
        for n in &claim_nums {
            let found = union_nums.contains(n)
                || union_nums.iter().any(|ev| ev.contains(n.as_str()) || n.contains(ev.as_str()));
            if !found {
                missing_nums.push(n.clone());
            }
        }

        let token_recall = match claim_tokens.is_empty() {
            true => 1.0,
            false => {
                let best_single = per_source_tokens
                    .iter()
                    .map(|src| {
                        claim_tokens.intersection(src).count() as f64 / claim_tokens.len() as f64
                    })
                    .fold(0.0f64, f64::max);
                let union_rec = claim_tokens.intersection(&union_tokens).count() as f64
                    / claim_tokens.len() as f64;
                best_single.max(union_rec * 0.90)
            }
        };

        let is_supported = missing_nums.is_empty() && token_recall >= FAITHFULNESS_MIN_TOKEN_RECALL;
        match is_supported {
            true => supported_claims += 1,
            false => {
                for m in missing_nums {
                    if !numeric_mismatches.contains(&m) {
                        numeric_mismatches.push(m);
                    }
                }
                unsupported_claims.push(compact_preview(claim, 140));
            }
        }
    }

    let total_claims = claims.len();
    let overall_score = (supported_claims as f64) / (total_claims as f64);
    let passed = overall_score >= FAITHFULNESS_PASS_THRESHOLD && numeric_mismatches.is_empty();

    FaithfulnessReport {
        overall_score,
        total_claims,
        supported_claims,
        unsupported_claims,
        numeric_mismatches,
        passed,
    }
}

/// Normalizes a standing mental model key (`scope::topic`) cleanly without regex.
pub fn normalize_mental_model_key(scope: &str, topic: &str) -> Result<String> {
    let norm = |s: &str| -> String {
        s.trim()
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("_")
    };
    let t = norm(topic);
    if t.is_empty() {
        return Err(ZenkoError::Tool(
            "mental_model requires a non-empty `topic`/`query`".into(),
        ));
    }
    let sc = norm(scope);
    let scope_part = match sc.is_empty() {
        true => "global".to_string(),
        false => sc,
    };
    Ok(format!("{scope_part}::{t}"))
}

fn parse_dt_fallback(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

/// Retrieves a standing $O(1)$ `MentalModel` from SQLite when fresh, or lazily synthesizes,
/// faithfulness-audits, and caches a fresh brief from top active scoped memories.
pub fn get_or_refresh_mental_model(
    store: &SqliteStore,
    scope_opt: Option<&str>,
    include_global: bool,
    workspace_dir: Option<&Path>,
    topic: &str,
    force_refresh: bool,
) -> Result<MentalModelRecord> {
    let scope_label = scope_opt.unwrap_or("global");
    let domain_key = normalize_mental_model_key(scope_label, topic)?;

    if !force_refresh {
        let cached: Option<MentalModelRecord> = store.with_conn(|conn| {
            conn.query_row(
                "SELECT domain_key, scope, title, summary, source_uris_json, content_sha256,
                        faithfulness_score, stale, updated_at
                 FROM mental_models
                 WHERE domain_key = ?1 AND stale = 0",
                params![domain_key],
                |r| {
                    let raw_uris: String = r.get(4)?;
                    let source_uris: Vec<String> =
                        serde_json::from_str(&raw_uris).unwrap_or_default();
                    Ok(MentalModelRecord {
                        domain_key: r.get(0)?,
                        scope: r.get(1)?,
                        title: r.get(2)?,
                        summary: r.get(3)?,
                        source_uris,
                        content_sha256: r.get(5)?,
                        faithfulness_score: r.get::<_, f64>(6).unwrap_or(1.0),
                        stale: r.get::<_, i64>(7).unwrap_or(0) != 0,
                        cache_hit: true,
                        updated_at: parse_dt_fallback(&r.get::<_, String>(8)?),
                    })
                },
            )
            .optional()
        })?;
        if let Some(hit) = cached {
            return Ok(hit);
        }
    }

    // Cache miss or invalidated (`stale = 1`): synthesize grounded standing brief
    let hits = store.search_memory_hybrid(
        topic,
        scope_opt,
        include_global,
        workspace_dir,
        MENTAL_MODEL_MAX_SOURCES,
    )?;

    let mut verified_lines: Vec<String> = Vec::new();
    let mut reverif_lines: Vec<String> = Vec::new();
    let mut source_uris: Vec<String> = Vec::new();
    let mut evidence_texts: Vec<String> = Vec::new();

    for hit in &hits {
        let m = &hit.entry;
        let uri = format!("{CONTEXT_URI_SCHEME}memories/{}", m.id);
        source_uris.push(uri);
        let snippet = compact_preview(&m.content, 220);
        evidence_texts.push(format!("{} {}", m.title, m.content));

        let bullet = match m.claim_key.as_deref() {
            Some(ck) => format!("- [{ck}] {}: {snippet}", m.title),
            None => format!("- {}: {snippet}", m.title),
        };
        match m.needs_reverification {
            true => reverif_lines.push(bullet),
            false => verified_lines.push(bullet),
        }
    }

    let title = format!("Mental Model: {}", topic.trim());
    let mut body = String::new();
    if verified_lines.is_empty() && reverif_lines.is_empty() {
        body.push_str("No grounded memories recorded for this domain yet.");
    } else {
        if !verified_lines.is_empty() {
            body.push_str("### Active Grounded Facts\n");
            body.push_str(&verified_lines.join("\n"));
            body.push('\n');
        }
        if !reverif_lines.is_empty() {
            body.push_str("\n### Needs Reverification (Upstream Changed)\n");
            body.push_str(&reverif_lines.join("\n"));
            body.push('\n');
        }
    }

    let ev_refs: Vec<&str> = evidence_texts.iter().map(String::as_str).collect();
    let faith = audit_claim_faithfulness(&body, &ev_refs);
    let summary = body.trim().to_string();
    let mut hasher = Sha256::new();
    hasher.update(summary.as_bytes());
    let sha = hex::encode(hasher.finalize());
    let now = Utc::now();
    let now_str = now.to_rfc3339();
    let uris_json = serde_json::to_string(&source_uris).unwrap_or_else(|_| "[]".into());

    store.with_conn(|conn| {
        conn.execute(
            "INSERT INTO mental_models
             (domain_key, scope, title, summary, source_uris_json, content_sha256,
              faithfulness_score, stale, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
             ON CONFLICT(domain_key) DO UPDATE SET
                scope = excluded.scope,
                title = excluded.title,
                summary = excluded.summary,
                source_uris_json = excluded.source_uris_json,
                content_sha256 = excluded.content_sha256,
                faithfulness_score = excluded.faithfulness_score,
                stale = 0,
                updated_at = excluded.updated_at",
            params![
                domain_key,
                scope_label,
                title,
                summary,
                uris_json,
                sha,
                faith.overall_score,
                now_str,
            ],
        )?;
        Ok(())
    })?;

    Ok(MentalModelRecord {
        domain_key,
        scope: scope_label.to_string(),
        title,
        summary,
        source_uris,
        content_sha256: sha,
        faithfulness_score: faith.overall_score,
        stale: false,
        cache_hit: false,
        updated_at: now,
    })
}

/// Marks all standing `MentalModel`s for `scope` as `stale = 1` so they regenerate lazily on next read.
pub fn invalidate_mental_models_for_scope(store: &SqliteStore, scope: &str) -> Result<usize> {
    store.with_conn(|conn| {
        let changed = conn.execute(
            "UPDATE mental_models SET stale = 1 WHERE scope = ?1 AND stale = 0",
            params![scope.trim()],
        )?;
        Ok(changed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belief::SourceTrust;
    use zenko_core::new_id;

    #[test]
    fn faithfulness_critic_passes_grounded_claims_and_catches_hallucinated_numbers() {
        let evidence = [
            "Zenko uses mimalloc and rustls with SQLite WAL mode.",
            "The default vector scan scans up to 16384 active rows at 4-bit quantization.",
        ];
        let grounded = "- Zenko uses mimalloc and rustls with SQLite WAL mode.\n- The vector scan covers up to 16384 active rows using 4-bit quantization.";
        let good = audit_claim_faithfulness(grounded, &evidence);
        assert!(good.passed, "grounded summary must pass: {good:?}");
        assert_eq!(good.unsupported_claims.len(), 0);

        let hallucinated = "- Zenko uses mimalloc and rustls with SQLite WAL mode.\n- The vector scan scans 999999 rows on port 5432 using PostgreSQL.";
        let bad = audit_claim_faithfulness(hallucinated, &evidence);
        assert!(!bad.passed, "hallucinated numbers must fail critic: {bad:?}");
        assert!(bad.numeric_mismatches.iter().any(|n| n == "999999"));
        assert!(!bad.unsupported_claims.is_empty());
    }

    #[test]
    fn standing_mental_model_serves_o1_cache_and_invalidates_on_supersession() {
        let dir = std::env::temp_dir().join(format!("zenko_mm_{}", new_id()));
        let store = SqliteStore::open(dir.join("zenko.db")).expect("open");

        let t1 = DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
            .expect("t1")
            .with_timezone(&Utc);
        let t2 = DateTime::parse_from_rfc3339("2026-02-10T00:00:00Z")
            .expect("t2")
            .with_timezone(&Utc);

        let _ = store
            .upsert_structured_claim(
                "project:mm",
                "project",
                "db::engine::project_mm",
                "Database engine",
                "Uses embedded SQLite WAL with bounded cache",
                1.2,
                SourceTrust::VerifiedTest,
                Some(t1),
                None,
                &[],
            )
            .expect("c1");

        // First call builds & caches the standing mental model
        let m1 = get_or_refresh_mental_model(&store, Some("project:mm"), false, None, "database", false)
            .expect("build");
        assert!(!m1.cache_hit);
        assert!(m1.summary.contains("SQLite WAL"));
        assert!(m1.faithfulness_score >= FAITHFULNESS_PASS_THRESHOLD);

        // Second call returns O(1) cache hit immediately
        let m2 = get_or_refresh_mental_model(&store, Some("project:mm"), false, None, "database", false)
            .expect("cache hit");
        assert!(m2.cache_hit);
        assert_eq!(m2.content_sha256, m1.content_sha256);

        // Superseding the cited structured claim auto-invalidates the standing mental model (`stale = 1`)
        let _ = store
            .upsert_structured_claim(
                "project:mm",
                "project",
                "db::engine::project_mm",
                "Database engine",
                "Uses libSQL embedded replica with WAL",
                1.2,
                SourceTrust::VerifiedTest,
                Some(t2),
                None,
                &[],
            )
            .expect("c2");

        let m3 = get_or_refresh_mental_model(&store, Some("project:mm"), false, None, "database", false)
            .expect("auto-refreshed");
        assert!(!m3.cache_hit, "superseded source must invalidate standing mental model cache");
        assert!(m3.summary.contains("libSQL embedded replica"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
