//! Zero-LLM, zero-regex Turn-End Troubleshooting Case Miner (OpenContext "ship, then persist"
//! without slash commands).
//!
//! Deterministic causal state machine (`Idle -> ObservedFailure -> EditedAfterFailure ->
//! VerifiedRecovery`): only distills a structured `MemoryKind::Case` (`Symptom -> Touched Files
//! -> Verified Fix`) when a root turn encounters a real execution failure, mutates workspace files
//! to fix it, and subsequently passes a verification command — suppressing noise on clean 1-shot
//! turns or unresolved errors.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use zenko_core::{
    CASE_MINER_MAX_FILES, CASE_MINER_MAX_SYMPTOM_CHARS, CASE_MINER_MIN_SYMPTOM_CHARS,
    CASE_MINER_SALIENCE, CONTEXT_URI_SCHEME, ContextRelationKind,
    FAILURE_DIAGNOSTIC_PRIORITY_MARKERS, MUTATING_FILE_TOOLS, MemoryEntry, MemoryKind,
    TOOL_CODE_REFACTOR, TOOL_MEMORY, TOOL_SCRIPT_BLOCK, TOOL_SHELL_EXEC, compact_preview,
};
use zenko_memory::{
    SqliteStore, project_scope_for_workspace, sanitize_memory_text_with_secrets,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum CaseMinerPhase {
    #[default]
    Idle,
    ObservedFailure,
    EditedAfterFailure,
    VerifiedRecovery,
}

#[derive(Debug, Clone, Default)]
pub struct TurnCaseTrace {
    phase: CaseMinerPhase,
    primary_command: Option<String>,
    symptom_excerpt: Option<String>,
    mutated_files: BTreeSet<String>,
    all_mutated_files: BTreeSet<String>,
    verified_command: Option<String>,
    explicit_case_written: bool,
}

impl TurnCaseTrace {
    pub fn mutated_files(&self) -> Vec<String> {
        self.mutated_files.iter().cloned().collect()
    }

    /// Returns every workspace file mutated during the turn (including clean 1-shot edits).
    pub fn all_mutated_files(&self) -> Vec<String> {
        self.all_mutated_files.iter().cloned().collect()
    }

    pub fn is_recovered(&self) -> bool {
        self.phase == CaseMinerPhase::VerifiedRecovery
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinedCaseCandidate {
    pub title: String,
    pub content: String,
}

fn extract_diagnostic_line(output: &str) -> Option<String> {
    let mut fallback: Option<&str> = None;
    for raw in output.lines() {
        let trimmed = raw.trim();
        if trimmed.len() < CASE_MINER_MIN_SYMPTOM_CHARS {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if FAILURE_DIAGNOSTIC_PRIORITY_MARKERS
            .iter()
            .any(|m| lower.contains(m))
        {
            return Some(compact_preview(trimmed, CASE_MINER_MAX_SYMPTOM_CHARS));
        }
        if fallback.is_none() {
            fallback = Some(trimmed);
        }
    }
    fallback.map(|line| compact_preview(line, CASE_MINER_MAX_SYMPTOM_CHARS))
}

const APPLY_PATCH_FILE_PREFIXES: &[&str] = &[
    "*** Update File:",
    "*** Add File:",
    "*** Delete File:",
    "*** Move to:",
];

fn extract_apply_patch_paths(patch_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in patch_text.lines() {
        let trimmed = line.trim();
        for prefix in APPLY_PATCH_FILE_PREFIXES {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let path = rest.trim();
                if !path.is_empty() {
                    out.push(path.to_string());
                }
                break;
            }
        }
    }
    out
}

fn extract_mutated_paths(args: &Value) -> Vec<String> {
    let mut paths = Vec::new();
    for key in ["path", "file_path", "target"] {
        if let Some(p) = args
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            paths.push(p.to_string());
        }
    }
    if let Some(patch) = args.get("patch").and_then(Value::as_str) {
        paths.extend(extract_apply_patch_paths(patch));
    }
    if let Some(arr) = args.get("files").and_then(Value::as_array) {
        for item in arr {
            if let Some(p) = item
                .get("path")
                .and_then(Value::as_str)
                .or_else(|| item.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                paths.push(p.to_string());
            }
        }
    }
    paths
}

fn command_head_label(cmd: &str) -> String {
    let tokens: Vec<&str> = cmd.split_whitespace().take(3).collect();
    match tokens.is_empty() {
        true => "build/test".to_string(),
        false => compact_preview(&tokens.join(" "), 40),
    }
}

fn file_basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl TurnCaseTrace {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one completed tool outcome into the deterministic causal state machine.
    pub fn record_tool_outcome(
        &mut self,
        tool_name: &str,
        args: &Value,
        is_error: bool,
        output_text: &str,
    ) {
        if tool_name == TOOL_MEMORY && !is_error {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(action.as_str(), "add_entry" | "add" | "save" | "remember")
                && matches!(kind.as_str(), "case" | "lesson")
            {
                self.explicit_case_written = true;
            }
            return;
        }

        match (tool_name, is_error) {
            (TOOL_SHELL_EXEC | TOOL_SCRIPT_BLOCK, true) => {
                let cmd = args
                    .get("command")
                    .or_else(|| args.get("script"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| compact_preview(s, 120));
                if let Some(symptom) = extract_diagnostic_line(output_text) {
                    if self.symptom_excerpt.is_none() {
                        self.symptom_excerpt = Some(symptom);
                        self.primary_command = cmd;
                    }
                    if self.phase == CaseMinerPhase::Idle {
                        self.phase = CaseMinerPhase::ObservedFailure;
                    }
                }
            }
            (TOOL_SHELL_EXEC, false) => {
                if self.phase == CaseMinerPhase::EditedAfterFailure
                    && let Some(cmd) = args
                        .get("command")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    && crate::orchestrator::is_verification_command(cmd)
                {
                    self.verified_command = Some(compact_preview(cmd, 120));
                    self.phase = CaseMinerPhase::VerifiedRecovery;
                }
            }
            (name, false)
                if MUTATING_FILE_TOOLS.contains(&name) || name == TOOL_CODE_REFACTOR =>
            {
                let extracted = extract_mutated_paths(args);
                for p in &extracted {
                    self.all_mutated_files.insert(p.clone());
                }
                if matches!(
                    self.phase,
                    CaseMinerPhase::ObservedFailure
                        | CaseMinerPhase::EditedAfterFailure
                        | CaseMinerPhase::VerifiedRecovery
                ) {
                    for p in extracted {
                        if self.mutated_files.len() < CASE_MINER_MAX_FILES {
                            self.mutated_files.insert(p);
                        }
                    }
                    if !self.mutated_files.is_empty()
                        && self.phase == CaseMinerPhase::ObservedFailure
                    {
                        self.phase = CaseMinerPhase::EditedAfterFailure;
                    }
                }
            }
            _ => {}
        }
    }

    /// Distills a clean `MinedCaseCandidate` iff the full causal sequence completed:
    /// `ObservedFailure -> EditedAfterFailure -> VerifiedRecovery` without explicit manual capture.
    pub fn distill_verified_case(&self, known_secrets: &[String]) -> Option<MinedCaseCandidate> {
        if self.phase != CaseMinerPhase::VerifiedRecovery
            || self.explicit_case_written
            || self.mutated_files.is_empty()
        {
            return None;
        }
        let raw_symptom = self.symptom_excerpt.as_deref()?;
        let raw_verify = self.verified_command.as_deref()?;
        let clean_symptom = sanitize_memory_text_with_secrets(raw_symptom, known_secrets);
        let clean_verify = sanitize_memory_text_with_secrets(raw_verify, known_secrets);
        if clean_symptom.trim().len() < CASE_MINER_MIN_SYMPTOM_CHARS {
            return None;
        }
        let files: Vec<String> = self
            .mutated_files
            .iter()
            .take(CASE_MINER_MAX_FILES)
            .cloned()
            .collect();
        let primary_file = files
            .first()
            .map(|p| file_basename(p))
            .unwrap_or("workspace");
        let cmd_label = self
            .primary_command
            .as_deref()
            .map(command_head_label)
            .unwrap_or_else(|| command_head_label(&clean_verify));
        let title = compact_preview(&format!("Case: {cmd_label} fix in {primary_file}"), 96);
        let content = format!(
            "Symptom: {clean_symptom}\nTouched Files: {}\nVerified Fix: `{clean_verify}` passed after edits.",
            files.join(", ")
        );
        Some(MinedCaseCandidate { title, content })
    }
}

/// Persists a mined verified troubleshooting case into SQLite (`MemoryKind::Case`, deduplicated)
/// and links it via `DerivedFrom` to `zenko://sessions/<session_id>` (minting a stable ID).
pub fn persist_mined_case(
    store: &SqliteStore,
    workspace_dir: &Path,
    session_id: &str,
    trace: &TurnCaseTrace,
    known_secrets: &[String],
) -> Option<MemoryEntry> {
    let cand = trace.distill_verified_case(known_secrets)?;
    let scope = project_scope_for_workspace(workspace_dir);
    let up = store
        .upsert_memory_dedup_with_secrets(
            &scope,
            MemoryKind::Case.as_str(),
            &cand.title,
            &cand.content,
            CASE_MINER_SALIENCE,
            Some(session_id),
            None,
            true,
            known_secrets,
        )
        .ok()?;
    let mem_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", up.entry.id);
    let _ = store.ensure_stable_id_for_uri(&mem_uri);
    if !session_id.trim().is_empty() {
        let _ = store.upsert_context_relation(
            &mem_uri,
            &format!("{CONTEXT_URI_SCHEME}sessions/{session_id}"),
            ContextRelationKind::DerivedFrom,
            "Auto-mined verified troubleshooting case at turn end",
            None,
        );
    }
    Some(up.entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn case_miner_enforces_causal_failure_edit_verify_sequence_and_scrubs_secrets() {
        // 1. Clean edit + passing test (no prior failure) emits nothing
        let mut clean = TurnCaseTrace::new();
        clean.record_tool_outcome(
            zenko_core::TOOL_HASH_EDIT,
            &json!({ "path": "src/lib.rs" }),
            false,
            "ok",
        );
        clean.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "cargo test" }),
            false,
            "test result: ok",
        );
        assert!(clean.distill_verified_case(&[]).is_none());

        // 2. Failure -> Edit -> Passing Verification distills clean redacted Case
        let mut trace = TurnCaseTrace::new();
        let secret = "sk-live-supersecret-token-99999";
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "cargo test -p zenko-memory" }),
            true,
            &format!("error[E0308]: mismatched types near token {secret}\naborting"),
        );
        trace.record_tool_outcome(
            zenko_core::TOOL_HASH_EDIT,
            &json!({ "path": "crates/zenko-memory/src/context_fs.rs" }),
            false,
            "patched",
        );
        trace.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({ "command": "cargo test -p zenko-memory" }),
            false,
            "test result: ok. 6 passed",
        );
        let cand = trace
            .distill_verified_case(&[secret.to_string()])
            .expect("should distill verified case");
        assert!(cand.title.contains("context_fs.rs"));
        assert!(cand.content.contains("Symptom:"));
        assert!(cand.content.contains("Verified Fix:"));
        assert!(!cand.content.contains(secret));

        // 3. Explicit manual case suppresses duplicate auto-mining
        trace.record_tool_outcome(
            TOOL_MEMORY,
            &json!({ "action": "add_entry", "kind": "case", "title": "Manual" }),
            false,
            "Saved",
        );
        assert!(trace.distill_verified_case(&[]).is_none());

        // 4. Clean 1-shot apply_patch + write_file populates all_mutated_files without false case mining
        let mut clean_patch = TurnCaseTrace::new();
        clean_patch.record_tool_outcome(
            zenko_core::TOOL_APPLY_PATCH,
            &json!({ "patch": "*** Begin Patch\n*** Update File: src/calc.py\n@@\n-a\n+b\n*** End Patch" }),
            false,
            "patched",
        );
        clean_patch.record_tool_outcome(
            zenko_core::TOOL_WRITE_FILE,
            &json!({ "path": "out/qa_verified.txt", "content": "qa_ok" }),
            false,
            "wrote",
        );
        assert!(clean_patch.distill_verified_case(&[]).is_none());
        assert_eq!(
            clean_patch.all_mutated_files(),
            vec!["out/qa_verified.txt".to_string(), "src/calc.py".to_string()]
        );
    }
}
