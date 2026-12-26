//! Tamper-Evident SHA-256 Hash-Chained Runtime Security Audit Log (`security_audit.jsonl`).
//!
//! Pure Rust, zero new external crates, zero regex, zero `.unwrap()` in production:
//! - Every security-relevant event (`PolicyDenied`, `IfcBlocked`, `MemoryShieldBlocked`,
//!   `PreconditionBlocked`, `ApprovalRequested`, `ApprovalConsumed`, `ApprovalRejected`,
//!   `SubagentSpawned`, `SubagentCompleted`, mutating `ToolExecuted`) is bound to the full
//!   history via `entry_hash = sha256("{seq}|{prev_hash}|{canonical_event_json}")`.
//! - Resumes cleanly from existing `<data_dir>/security_audit.jsonl` across daemon restarts.
//! - `verify_jsonl_str` / `verify_file` detects any single-byte edit, deletion, insertion, or
//!   reordering in `O(N)` time.

use crate::approval::canonicalize_json;
use crate::constants::{
    SECURITY_AUDIT_GENESIS_HASH, SECURITY_AUDIT_MAX_MEMORY_ENTRIES,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityAuditEventKind {
    ToolExecuted,
    PolicyDenied,
    IfcBlocked,
    MemoryShieldBlocked,
    PreconditionBlocked,
    McpQuarantined,
    ApprovalRequested,
    ApprovalConsumed,
    ApprovalRejected,
    SubagentSpawned,
    SubagentCompleted,
    SemanticErased,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecurityAuditEvent {
    pub timestamp: String,
    pub session_id: String,
    pub kind: SecurityAuditEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    pub detail: String,
    #[serde(default)]
    pub metadata: Value,
}

impl SecurityAuditEvent {
    pub fn now(
        session_id: impl Into<String>,
        kind: SecurityAuditEventKind,
        tool_name: Option<&str>,
        detail: impl Into<String>,
        metadata: Value,
    ) -> Self {
        Self {
            timestamp: Utc::now().to_rfc3339(),
            session_id: session_id.into(),
            kind,
            tool_name: tool_name.map(String::from),
            detail: detail.into(),
            metadata,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecurityAuditEntry {
    pub seq: u64,
    pub prev_hash: String,
    pub entry_hash: String,
    pub event: SecurityAuditEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityAuditChainReport {
    pub valid: bool,
    pub entries_verified: usize,
    pub head_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_broken_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn compute_audit_entry_hash(seq: u64, prev_hash: &str, event: &SecurityAuditEvent) -> String {
    let event_val = serde_json::to_value(event).unwrap_or(Value::Null);
    let canon = canonicalize_json(&event_val);
    let mut hasher = Sha256::new();
    hasher.update(seq.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(canon.as_bytes());
    hex::encode(hasher.finalize())
}

struct AuditLogInner {
    next_seq: u64,
    head_hash: String,
    entries: VecDeque<SecurityAuditEntry>,
    file_path: Option<PathBuf>,
}

pub struct SecurityAuditLog {
    inner: Mutex<AuditLogInner>,
}

impl SecurityAuditLog {
    pub fn in_memory() -> Self {
        Self {
            inner: Mutex::new(AuditLogInner {
                next_seq: 1,
                head_hash: SECURITY_AUDIT_GENESIS_HASH.to_string(),
                entries: VecDeque::new(),
                file_path: None,
            }),
        }
    }

    /// Opens or creates an append-only hash-chained `security_audit.jsonl`, resuming sequence
    /// and head hash from the tail of any existing file on disk.
    pub fn open(file_path: PathBuf) -> Self {
        let mut next_seq = 1u64;
        let mut head_hash = SECURITY_AUDIT_GENESIS_HASH.to_string();
        let mut entries = VecDeque::new();

        if let Ok(raw) = std::fs::read_to_string(&file_path) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<SecurityAuditEntry>(trimmed) {
                    next_seq = parsed.seq.saturating_add(1);
                    head_hash = parsed.entry_hash.clone();
                    if entries.len() >= SECURITY_AUDIT_MAX_MEMORY_ENTRIES {
                        entries.pop_front();
                    }
                    entries.push_back(parsed);
                }
            }
        }

        Self {
            inner: Mutex::new(AuditLogInner {
                next_seq,
                head_hash,
                entries,
                file_path: Some(file_path),
            }),
        }
    }

    pub fn file_path(&self) -> Option<PathBuf> {
        self.inner.lock().ok().and_then(|g| g.file_path.clone())
    }

    pub fn record(&self, event: SecurityAuditEvent) -> SecurityAuditEntry {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let seq = guard.next_seq;
        let prev_hash = guard.head_hash.clone();
        let entry_hash = compute_audit_entry_hash(seq, &prev_hash, &event);
        let entry = SecurityAuditEntry {
            seq,
            prev_hash,
            entry_hash: entry_hash.clone(),
            event,
        };
        guard.next_seq = seq.saturating_add(1);
        guard.head_hash = entry_hash;
        if guard.entries.len() >= SECURITY_AUDIT_MAX_MEMORY_ENTRIES {
            guard.entries.pop_front();
        }
        guard.entries.push_back(entry.clone());

        if let Some(ref path) = guard.file_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
                && let Ok(val) = serde_json::to_value(&entry)
            {
                let line = canonicalize_json(&val);
                let _ = writeln!(file, "{line}");
            }
        }
        entry
    }

    pub fn recent(&self, limit: usize) -> Vec<SecurityAuditEntry> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let skip = guard.entries.len().saturating_sub(limit);
        guard.entries.iter().skip(skip).cloned().collect()
    }

    /// Verifies the full persisted JSONL file when configured, otherwise the in-memory chain.
    pub fn verify(&self) -> SecurityAuditChainReport {
        if let Some(path) = self.file_path()
            && path.exists()
        {
            return Self::verify_file(&path);
        }
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        Self::verify_entries(guard.entries.iter())
    }

    pub fn verify_file(path: &Path) -> SecurityAuditChainReport {
        match std::fs::read_to_string(path) {
            Ok(raw) => Self::verify_jsonl_str(&raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => SecurityAuditChainReport {
                valid: true,
                entries_verified: 0,
                head_hash: SECURITY_AUDIT_GENESIS_HASH.to_string(),
                first_broken_seq: None,
                error: None,
            },
            Err(e) => SecurityAuditChainReport {
                valid: false,
                entries_verified: 0,
                head_hash: SECURITY_AUDIT_GENESIS_HASH.to_string(),
                first_broken_seq: None,
                error: Some(format!("failed to read audit log: {e}")),
            },
        }
    }

    pub fn verify_jsonl_str(raw: &str) -> SecurityAuditChainReport {
        let mut parsed_entries = Vec::new();
        for (line_idx, line) in raw.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<SecurityAuditEntry>(trimmed) {
                Ok(entry) => parsed_entries.push(entry),
                Err(e) => {
                    return SecurityAuditChainReport {
                        valid: false,
                        entries_verified: parsed_entries.len(),
                        head_hash: parsed_entries
                            .last()
                            .map(|e| e.entry_hash.clone())
                            .unwrap_or_else(|| SECURITY_AUDIT_GENESIS_HASH.to_string()),
                        first_broken_seq: Some((line_idx + 1) as u64),
                        error: Some(format!("malformed JSONL at line {}: {e}", line_idx + 1)),
                    };
                }
            }
        }
        Self::verify_entries(parsed_entries.iter())
    }

    fn verify_entries<'a>(
        entries: impl Iterator<Item = &'a SecurityAuditEntry>,
    ) -> SecurityAuditChainReport {
        let mut expected_seq = 1u64;
        let mut expected_prev = SECURITY_AUDIT_GENESIS_HASH.to_string();
        let mut count = 0usize;

        for entry in entries {
            if entry.seq != expected_seq {
                return SecurityAuditChainReport {
                    valid: false,
                    entries_verified: count,
                    head_hash: expected_prev,
                    first_broken_seq: Some(expected_seq),
                    error: Some(format!(
                        "sequence gap or reorder: expected seq {expected_seq}, got {}",
                        entry.seq
                    )),
                };
            }
            if entry.prev_hash != expected_prev {
                return SecurityAuditChainReport {
                    valid: false,
                    entries_verified: count,
                    head_hash: expected_prev,
                    first_broken_seq: Some(entry.seq),
                    error: Some(format!(
                        "prev_hash mismatch at seq {}: chain linkage broken",
                        entry.seq
                    )),
                };
            }
            let recomputed = compute_audit_entry_hash(entry.seq, &entry.prev_hash, &entry.event);
            if recomputed != entry.entry_hash {
                return SecurityAuditChainReport {
                    valid: false,
                    entries_verified: count,
                    head_hash: expected_prev,
                    first_broken_seq: Some(entry.seq),
                    error: Some(format!(
                        "entry_hash tamper detected at seq {}",
                        entry.seq
                    )),
                };
            }
            expected_prev = entry.entry_hash.clone();
            expected_seq = expected_seq.saturating_add(1);
            count += 1;
        }

        SecurityAuditChainReport {
            valid: true,
            entries_verified: count,
            head_hash: expected_prev,
            first_broken_seq: None,
            error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hash_chain_verifies_valid_log_and_detects_single_byte_tamper_or_deletion() {
        let dir = std::env::temp_dir().join(format!("zenko_audit_chain_{}", crate::new_id()));
        let path = dir.join("security_audit.jsonl");

        {
            let log = SecurityAuditLog::open(path.clone());
            log.record(SecurityAuditEvent::now(
                "s1",
                SecurityAuditEventKind::PolicyDenied,
                Some("shell_exec"),
                "blocked rm -rf",
                json!({"rule": "deny_rm"}),
            ));
            log.record(SecurityAuditEvent::now(
                "s1",
                SecurityAuditEventKind::ApprovalConsumed,
                Some("write_file"),
                "approved once",
                json!({"id": "apr_1"}),
            ));
        }

        // Resuming from disk continues seq=3 seamlessly
        let resumed = SecurityAuditLog::open(path.clone());
        let third = resumed.record(SecurityAuditEvent::now(
            "s1",
            SecurityAuditEventKind::IfcBlocked,
            Some("web_fetch"),
            "blocked secret egress",
            json!({}),
        ));
        assert_eq!(third.seq, 3);
        let ok_rep = resumed.verify();
        assert!(ok_rep.valid, "{ok_rep:?}");
        assert_eq!(ok_rep.entries_verified, 3);

        // Tampering with 1 character breaks verification deterministically at seq 2
        let raw = std::fs::read_to_string(&path).expect("read audit");
        let tampered = raw.replacen("approved once", "approved twice", 1);
        let bad_rep = SecurityAuditLog::verify_jsonl_str(&tampered);
        assert!(!bad_rep.valid);
        assert_eq!(bad_rep.first_broken_seq, Some(2));

        // Deleting line 2 breaks chain linkage / sequence check
        let lines: Vec<&str> = raw.lines().collect();
        let deleted = format!("{}\n{}\n", lines[0], lines[2]);
        let del_rep = SecurityAuditLog::verify_jsonl_str(&deleted);
        assert!(!del_rep.valid);
        assert_eq!(del_rep.first_broken_seq, Some(2));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
