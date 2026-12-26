//! 10-Layer Semantic `ErasureCoordinator` with Vault-HMAC Signed `ErasureReceipt`.
//!
//! Guarantees (zero hardcoding, zero regex, zero `.unwrap()` in production):
//! - Coordinates semantic erasure across all 10 Zenko persistence & cache layers:
//!   1. `sqlite_memory_entries` (`memory_entries` + `memory_fts` + `memory_vectors`)
//!   2. `sqlite_memory_faqs` (`memory_faqs`)
//!   3. `sqlite_session_vars` (`session_vars`)
//!   4. `sqlite_session_events` (in-place DAG-safe redaction + `session_events_fts` + `session_archives`)
//!   5. `sqlite_context_graph` (`context_relations`, `context_aliases`, `context_tier_cache`, `tool_jargon_aliases`)
//!   6. `disk_artifacts_ccr` (`<data_dir>/artifacts/` & `<data_dir>/ccr/` zero-overwrite + unlink)
//!   7. `disk_brain_wiki` (`<data_dir>/{MEMORY,USER,SOUL}.md`, `<workspace>/.zenko/brain/`, `<hub>/wiki/`)
//!   8. `disk_okf_knowledge` (`<workspace>/.zenko/knowledge/`, `<workspace>/knowledge/`, `<hub>/knowledge/`)
//!   9. `memory_caches` (`prefix_cache`, `read_cache`, `output_dedup`, `jargon_aligner`, `glossary`)
//!  10. `security_audit_log` (hash-chained `SecurityAuditEventKind::SemanticErased` storing query SHA-256 only)
//! - Performs post-scrub zero-residue verification across SQLite and disk layers.
//! - Signs every `ErasureReceipt` with RFC 2104 HMAC-SHA256 using the runtime's persisted signing key.

use chrono::Utc;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use zenko_core::{
    ARTIFACTS_DIR_NAME, CCR_DIR_NAME, ERASURE_MARKER_PREFIX, ERASURE_MAX_DISK_FILES,
    ErasureLayerSummary, ErasureReceipt, Result, SecurityAuditEvent, SecurityAuditEventKind,
    SecurityAuditLog, ZenkoError, new_id, security::hmac_sha256_bytes,
};
use zenko_memory::SqliteStore;

/// Inputs required to run a complete 10-layer semantic erasure pass.
pub struct ErasureContext<'a> {
    pub store: &'a SqliteStore,
    pub security_audit: &'a SecurityAuditLog,
    pub data_dir: &'a Path,
    pub workspace_dir: &'a Path,
    pub hub_dir: &'a Path,
    pub signing_key: &'a [u8],
    pub session_id: &'a str,
}

/// Callback result describing in-memory cache layer scrub counts.
#[derive(Debug, Clone, Copy, Default)]
pub struct MemoryCacheScrubCounts {
    pub matched: usize,
    pub scrubbed: usize,
}

fn sha256_hex(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

fn contains_case_insensitive(haystack: &str, lower_needle: &str) -> bool {
    !lower_needle.is_empty() && haystack.to_ascii_lowercase().contains(lower_needle)
}

/// Bounded BFS directory file collector (zero recursion depth blowup, capped by `max_files`).
fn collect_files_bounded(roots: &[PathBuf], exts: Option<&[&str]>, max_files: usize) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut queue: VecDeque<PathBuf> = VecDeque::new();
    for root in roots {
        if root.exists() {
            queue.push_back(root.clone());
        }
    }
    while let Some(cur) = queue.pop_front() {
        if files.len() >= max_files {
            break;
        }
        if cur.is_file() {
            let ext_ok = match exts {
                None => true,
                Some(allowed) => cur
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| allowed.iter().any(|a| a.eq_ignore_ascii_case(e))),
            };
            if ext_ok {
                files.push(cur);
            }
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_symlink() {
                continue;
            }
            if p.is_dir() {
                queue.push_back(p);
            } else if p.is_file() {
                let ext_ok = match exts {
                    None => true,
                    Some(allowed) => p
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| allowed.iter().any(|a| a.eq_ignore_ascii_case(e))),
                };
                if ext_ok {
                    files.push(p);
                    if files.len() >= max_files {
                        break;
                    }
                }
            }
        }
    }
    files
}

/// Zero-overwrites a file on disk before unlinking so erased artifact/CCR handles leave zero bytes.
fn zero_overwrite_and_remove(path: &Path) -> bool {
    let len = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
    if len > 0
        && let Ok(mut file) = OpenOptions::new().write(true).open(path)
    {
        let zeros = [0u8; 4096];
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(zeros.len());
            if file.write_all(&zeros[..chunk]).is_err() {
                break;
            }
            remaining = remaining.saturating_sub(chunk);
        }
        let _ = file.sync_all();
    }
    std::fs::remove_file(path).is_ok()
}

fn scrub_zero_delete_layer(
    layer_name: &str,
    roots: &[PathBuf],
    lower_needle: &str,
    dry_run: bool,
) -> ErasureLayerSummary {
    let files = collect_files_bounded(roots, None, ERASURE_MAX_DISK_FILES);
    let mut matched = 0usize;
    let mut scrubbed = 0usize;
    for path in files {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !contains_case_insensitive(&raw, lower_needle) {
            continue;
        }
        matched = matched.saturating_add(1);
        if !dry_run && zero_overwrite_and_remove(&path) {
            scrubbed = scrubbed.saturating_add(1);
        }
    }
    ErasureLayerSummary {
        layer: layer_name.into(),
        matched,
        scrubbed,
    }
}

fn scrub_line_redact_layer(
    layer_name: &str,
    roots: &[PathBuf],
    exts: &[&str],
    lower_needle: &str,
    receipt_id: &str,
    dry_run: bool,
) -> ErasureLayerSummary {
    let files = collect_files_bounded(roots, Some(exts), ERASURE_MAX_DISK_FILES);
    let marker = format!("{ERASURE_MARKER_PREFIX} receipt={receipt_id}]");
    let mut matched = 0usize;
    let mut scrubbed = 0usize;

    for path in files {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !contains_case_insensitive(&raw, lower_needle) {
            continue;
        }
        let mut file_hits = 0usize;
        let mut out_lines = Vec::new();
        for line in raw.lines() {
            if contains_case_insensitive(line, lower_needle) {
                file_hits = file_hits.saturating_add(1);
                out_lines.push(marker.as_str());
            } else {
                out_lines.push(line);
            }
        }
        matched = matched.saturating_add(file_hits);
        if !dry_run && file_hits > 0 {
            let mut rebuilt = out_lines.join("\n");
            if raw.ends_with('\n') {
                rebuilt.push('\n');
            }
            if std::fs::write(&path, rebuilt).is_ok() {
                scrubbed = scrubbed.saturating_add(file_hits);
            }
        }
    }

    ErasureLayerSummary {
        layer: layer_name.into(),
        matched,
        scrubbed,
    }
}

fn compute_receipt_hmac(signing_key: &[u8], receipt: &ErasureReceipt) -> String {
    let query_hash = sha256_hex(&receipt.query.trim().to_ascii_lowercase());
    let mut layer_sig = String::new();
    for l in &receipt.layers {
        layer_sig.push_str(&format!("{}:{}:{};", l.layer, l.matched, l.scrubbed));
    }
    let payload = format!(
        "zenko-erasure-v1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        receipt.receipt_id,
        query_hash,
        receipt.dry_run,
        receipt.total_matched,
        receipt.total_scrubbed,
        receipt.tombstone_created,
        receipt.zero_residue_verified,
        layer_sig,
        receipt.timestamp.to_rfc3339(),
    );
    hex::encode(hmac_sha256_bytes(signing_key, payload.as_bytes()))
}

/// Verifies an `ErasureReceipt`'s HMAC-SHA256 signature using constant-time byte comparison.
pub fn verify_erasure_receipt_hmac(signing_key: &[u8], receipt: &ErasureReceipt) -> bool {
    let expected = compute_receipt_hmac(signing_key, receipt);
    if expected.len() != receipt.hmac_sha256.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.bytes().zip(receipt.hmac_sha256.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Executes all 10 layers of Zenko's `ErasureCoordinator`, runs post-scrub zero-residue
/// verification, appends a hash-chained audit record (`SemanticErased`), and returns a
/// Vault-HMAC signed `ErasureReceipt`.
pub fn execute_ten_layer_erasure<F>(
    ctx: &ErasureContext<'_>,
    query: &str,
    reason: &str,
    dry_run: bool,
    scrub_memory_caches: F,
) -> Result<ErasureReceipt>
where
    F: FnOnce(&str, bool) -> MemoryCacheScrubCounts,
{
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(ZenkoError::Tool("erasure query must not be empty".into()));
    }
    let lower_needle = trimmed.to_ascii_lowercase();
    let receipt_id = format!("er_{}", new_id());
    let clean_reason = match reason.trim().is_empty() {
        true => "user/agent semantic erasure".to_string(),
        false => reason.trim().to_string(),
    };

    // Layers 1..=5: SQLite durable tables + SuppressionTombstone
    let (mut layers, tombstone_created) = ctx.store.scrub_semantic_across_tables(
        trimmed,
        &receipt_id,
        &clean_reason,
        dry_run,
    )?;

    // Layer 6: Disk artifacts & CCR handles (zero-overwrite + unlink)
    let artifact_roots = vec![
        ctx.data_dir.join(ARTIFACTS_DIR_NAME),
        ctx.data_dir.join(CCR_DIR_NAME),
    ];
    layers.push(scrub_zero_delete_layer(
        "disk_artifacts_ccr",
        &artifact_roots,
        &lower_needle,
        dry_run,
    ));

    // Layer 7: Disk Brain docs & Personal Hub Wiki (in-place line redaction)
    let brain_roots = vec![
        ctx.data_dir.join("MEMORY.md"),
        ctx.data_dir.join("USER.md"),
        ctx.data_dir.join("SOUL.md"),
        ctx.workspace_dir.join(".zenko").join("brain"),
        ctx.workspace_dir.join("PROJECT_MEMORY.md"),
        ctx.hub_dir.join("wiki"),
    ];
    layers.push(scrub_line_redact_layer(
        "disk_brain_wiki",
        &brain_roots,
        &["md", "txt"],
        &lower_needle,
        &receipt_id,
        dry_run,
    ));

    // Layer 8: Disk OKF Knowledge Catalog (in-place line redaction)
    let okf_roots = vec![
        ctx.workspace_dir.join(".zenko").join("knowledge"),
        ctx.workspace_dir.join("knowledge"),
        ctx.hub_dir.join("knowledge"),
    ];
    layers.push(scrub_line_redact_layer(
        "disk_okf_knowledge",
        &okf_roots,
        &["md", "txt", "json"],
        &lower_needle,
        &receipt_id,
        dry_run,
    ));

    // Layer 9: In-memory session caches, read cache, jargon aligner & glossary graph
    let mem_counts = scrub_memory_caches(trimmed, dry_run);
    layers.push(ErasureLayerSummary {
        layer: "memory_caches".into(),
        matched: mem_counts.matched,
        scrubbed: mem_counts.scrubbed,
    });

    // Post-scrub zero-residue verification across SQLite + disk layers
    let zero_residue_verified = match dry_run {
        true => layers.iter().all(|l| l.matched == 0),
        false => {
            let sql_rem = ctx.store.count_semantic_residue(trimmed).unwrap_or(1);
            let art_rem = scrub_zero_delete_layer(
                "verify_artifacts",
                &artifact_roots,
                &lower_needle,
                true,
            )
            .matched;
            let brain_rem = scrub_line_redact_layer(
                "verify_brain",
                &brain_roots,
                &["md", "txt"],
                &lower_needle,
                &receipt_id,
                true,
            )
            .matched;
            let okf_rem = scrub_line_redact_layer(
                "verify_okf",
                &okf_roots,
                &["md", "txt", "json"],
                &lower_needle,
                &receipt_id,
                true,
            )
            .matched;
            sql_rem == 0 && art_rem == 0 && brain_rem == 0 && okf_rem == 0
        }
    };

    // Layer 10: SecurityAuditLog (`SemanticErased` — hashes query so audit log never leaks PII)
    let audit_recorded = match dry_run {
        true => 0usize,
        false => 1usize,
    };
    layers.push(ErasureLayerSummary {
        layer: "security_audit_log".into(),
        matched: audit_recorded,
        scrubbed: audit_recorded,
    });

    let total_matched: usize = layers.iter().map(|l| l.matched).sum();
    let total_scrubbed: usize = layers.iter().map(|l| l.scrubbed).sum();

    let mut receipt = ErasureReceipt {
        receipt_id: receipt_id.clone(),
        query: trimmed.to_string(),
        reason: clean_reason.clone(),
        dry_run,
        layers,
        total_matched,
        total_scrubbed,
        tombstone_created,
        zero_residue_verified,
        hmac_sha256: String::new(),
        timestamp: Utc::now(),
    };
    receipt.hmac_sha256 = compute_receipt_hmac(ctx.signing_key, &receipt);

    if !dry_run {
        let query_sha256 = sha256_hex(&lower_needle);
        ctx.security_audit.record(SecurityAuditEvent::now(
            ctx.session_id,
            SecurityAuditEventKind::SemanticErased,
            Some(zenko_core::TOOL_CONTEXT_INSPECT),
            format!(
                "10-layer semantic erasure receipt `{receipt_id}` (scrubbed={total_scrubbed}, zero_residue={zero_residue_verified})"
            ),
            json!({
                "receipt_id": receipt_id,
                "query_sha256": query_sha256,
                "reason": clean_reason,
                "total_matched": total_matched,
                "total_scrubbed": total_scrubbed,
                "tombstone_created": tombstone_created,
                "zero_residue_verified": zero_residue_verified,
                "hmac_sha256": receipt.hmac_sha256,
            }),
        ));
    }

    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{EventKind, EventRole};

    #[test]
    fn erasure_coordinator_scrubs_sqlite_disk_and_verifies_hmac_receipt() {
        let base = std::env::temp_dir().join(format!("zenko_erasure_test_{}", new_id()));
        let data_dir = base.join("data");
        let ws_dir = base.join("ws");
        let hub_dir = base.join("hub");
        let _ = std::fs::create_dir_all(data_dir.join(ARTIFACTS_DIR_NAME).join("s1"));
        let _ = std::fs::create_dir_all(ws_dir.join(".zenko").join("brain"));
        let _ = std::fs::create_dir_all(ws_dir.join(".zenko").join("knowledge"));
        let _ = std::fs::create_dir_all(hub_dir.join("wiki"));

        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("sqlite");
        let audit = SecurityAuditLog::in_memory();
        let secret_phrase = "ProjectHeliosZero99";

        // Seed SQLite layers: memory_entries, session + event (DAG), session_vars
        let _ = store
            .add_memory("global", "fact", "Codename", &format!("Key is {secret_phrase}"), 0.9)
            .expect("mem");
        let sess = store
            .create_session("s1", "webui", None, None, zenko_core::PermissionMode::Autonomous)
            .expect("session");
        let zero_usage = zenko_core::UsageStats::default();
        let ev1 = store
            .append_event(
                &sess.id,
                None,
                EventRole::User,
                EventKind::Message,
                json!({ "text": format!("Remember {secret_phrase} please") }),
                &zero_usage,
            )
            .expect("ev1");
        let _ev2 = store
            .append_event(
                &sess.id,
                Some(&ev1.id),
                EventRole::Assistant,
                EventKind::Message,
                json!({ "text": "Noted safely" }),
                &zero_usage,
            )
            .expect("ev2");
        let _ = store.upsert_session_var_with_secrets(
            &sess.id,
            "helios_note",
            secret_phrase,
            Some("summary"),
            &[],
        );

        // Seed disk layers: artifact, brain doc, OKF knowledge
        let art_file = data_dir.join(ARTIFACTS_DIR_NAME).join("s1").join("call_1.txt");
        let brain_file = ws_dir.join(".zenko").join("brain").join("notes.md");
        let okf_file = ws_dir.join(".zenko").join("knowledge").join("spec.md");
        std::fs::write(&art_file, format!("Raw output {secret_phrase}\n")).expect("art");
        std::fs::write(&brain_file, format!("Keep line\nSecret {secret_phrase} line\n")).expect("brain");
        std::fs::write(&okf_file, format!("# Spec\nRef: {secret_phrase}\n")).expect("okf");

        let signing_key = b"zenko-test-erasure-signing-key-32b";
        let ctx = ErasureContext {
            store: &store,
            security_audit: &audit,
            data_dir: &data_dir,
            workspace_dir: &ws_dir,
            hub_dir: &hub_dir,
            signing_key,
            session_id: &sess.id,
        };

        // 1. Dry run reports matches without mutating disk or DB
        let preview = execute_ten_layer_erasure(&ctx, secret_phrase, "privacy test", true, |_, _| {
            MemoryCacheScrubCounts { matched: 2, scrubbed: 0 }
        })
        .expect("dry run");
        assert!(preview.dry_run);
        assert_eq!(preview.layers.len(), 10);
        assert!(preview.total_matched >= 6);
        assert_eq!(preview.total_scrubbed, 0);
        assert!(!preview.tombstone_created);
        assert!(art_file.exists());
        assert!(verify_erasure_receipt_hmac(signing_key, &preview));

        // 2. Live erasure scrubs all 10 layers, preserves session DAG, proves zero residue & valid HMAC
        let receipt = execute_ten_layer_erasure(&ctx, secret_phrase, "privacy test", false, |_, _| {
            MemoryCacheScrubCounts { matched: 2, scrubbed: 2 }
        })
        .expect("live erase");
        assert!(!receipt.dry_run);
        assert_eq!(receipt.layers.len(), 10);
        assert!(receipt.total_scrubbed >= 6);
        assert!(receipt.tombstone_created);
        assert!(receipt.zero_residue_verified, "receipt={receipt:?}");
        assert!(!art_file.exists(), "artifact should be zero-filled & unlinked");
        let brain_after = std::fs::read_to_string(&brain_file).expect("brain read");
        assert!(brain_after.contains("Keep line"));
        assert!(!brain_after.contains(secret_phrase));
        assert!(brain_after.contains(ERASURE_MARKER_PREFIX));
        // Session DAG preserved: 2 events still linked cleanly
        let branch = store.get_active_branch(&sess.id).expect("branch");
        assert_eq!(branch.len(), 2);
        assert!(branch[0].content_json.to_string().contains(ERASURE_MARKER_PREFIX));
        assert_eq!(branch[1].parent_id.as_deref(), Some(ev1.id.as_str()));
        // Tombstone created & audit entry recorded without raw query leak
        assert_eq!(store.list_suppression_tombstones(10).expect("tombs").len(), 1);
        let audit_entries = audit.recent(5);
        assert_eq!(audit_entries.len(), 1);
        assert_eq!(audit_entries[0].event.kind, SecurityAuditEventKind::SemanticErased);
        assert!(!audit_entries[0].event.detail.contains(secret_phrase));
        assert!(verify_erasure_receipt_hmac(signing_key, &receipt));
        assert!(!verify_erasure_receipt_hmac(b"wrong-key", &receipt));

        let _ = std::fs::remove_dir_all(&base);
    }
}
