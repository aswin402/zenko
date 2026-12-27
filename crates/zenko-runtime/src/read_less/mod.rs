//! Pure-Rust, zero-regex Read-Less Structural Tool-Output Compressor (CCR-backed).
//! Shrinks bulky ephemeral outputs (`shell_exec`, `job_read`, `git_tool`, `web_fetch`,
//! `web_search`, `glob_find`, `script_block`, `spawn_agent`, `agent_wait`, and external `mcp__*`)
//! BEFORE they consume LLM context tokens, while strictly excluding `read_file`, `code_search`,
//! `lsp_tool`, and code editors so line numbers and hash anchors remain untouched.
//!
//! Pipeline layers:
//! - Layer 0: Trust-gated declarative custom filters (`~/.zenko/filters.toml` & SHA-256-verified `.zenko/filters.toml`)
//! - Layer 1: Command-aware ecosystem shapers (`cargo`/`rustc`/`clippy`, `tsc`, linters, `git diff/log/status`,
//!   `npm`/`pnpm`/`bun`/`pip`/`uv`, `docker`/`kubectl`, multi-ecosystem test runners) governed by `ZMode`
//! - Layer 2: Generic structural shapers (JSON schema sampler, RFC-4180 CSV sampler, `glob_find` directory
//!   grouper, Drain-style FNV-1a log template clusterer, and lossless `scrub`)
//! Every compressed payload is paired with an atomic raw `artifact:` file (`0600`) so 100% of the
//! original bytes stay recoverable on demand ("Never Worse", "Nothing Hidden").

pub mod command_shapers;
pub mod custom_filters;
pub mod smart_crusher;
pub mod toon;

use command_shapers::{
    CommandFamily, classify_tool_command, command_family_label, normalize_carriage_returns,
    shape_compiler_or_lint, shape_container_or_k8s, shape_git_diff, shape_git_log,
    shape_git_status, shape_package_install,
};
use custom_filters::try_apply_trusted_custom_filters;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use zenko_core::{
    ARTIFACT_PATH_PREFIX, FNV1A_OFFSET_BASIS, FNV1A_PRIME, MCP_TOOL_PREFIX,
    READ_LESS_BUILD_PROGRESS_PREFIXES, READ_LESS_CSV_MIN_COLS, READ_LESS_CSV_MIN_ROWS,
    READ_LESS_CSV_SAMPLE_SCAN_LINES, READ_LESS_DEDUP_MAX_CALL_GAP,
    READ_LESS_DEDUP_MAX_ENTRIES_PER_SESSION, READ_LESS_DEDUP_MIN_BYTES,
    READ_LESS_DEDUP_MIN_REPEATS, READ_LESS_ELIGIBLE_TOOLS, READ_LESS_EXIT_CODE_PREFIX,
    READ_LESS_FAIL_PREFIXES, READ_LESS_FAIL_SUBSTRS, READ_LESS_GLOB_MAX_PER_DIR,
    READ_LESS_GLOB_MIN_LINES,
    READ_LESS_LOG_HEAD_KEEP, READ_LESS_LOG_MAX_KEPT_LINES, READ_LESS_LOG_MAX_MIDDLE_DIAGS,
    READ_LESS_LOG_MAX_REPEAT_SAMPLES, READ_LESS_MAX_SAMPLE_ROWS, READ_LESS_MAX_TAIL_LINES,
    READ_LESS_MIN_LINES, READ_LESS_MIN_SAVED_BYTES, READ_LESS_MIN_SAVINGS_PCT,
    READ_LESS_PASS_PREFIXES, READ_LESS_SCRUB_MIN_BYTES, READ_LESS_SCRUB_MIN_SAVED_BYTES,
    READ_LESS_SUMMARY_PREFIXES, READ_LESS_TAIL_ROWS, READ_LESS_TEST_MAX_KEPT_OTHER_LINES,
    READ_LESS_TEST_MIN_PASS_WITHOUT_SUMMARY, READ_LESS_TEST_MIN_PASS_WITH_SUMMARY, TOOL_GLOB_FIND,
    TOOL_WEB_FETCH, TOOL_WEB_SEARCH, TOOL_ZBROWSER, TOOL_ZCRAWL, TOOL_ZSEARCH, TOOL_ZSEARCH_RECALL,
    ZMode,
};
use zenko_memory::SqliteStore;
use zenko_tools::pty::strip_ansi_escapes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadLessShape {
    CustomFilter,
    CompilerDiag,
    GitDiff,
    GitLog,
    GitStatus,
    PackageInstall,
    ContainerLog,
    Toon,
    Json,
    Csv,
    MarkdownTable,
    YamlTomlConfig,
    GlobList,
    TestOutput,
    BuildOrLog,
    Scrub,
}

impl ReadLessShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CustomFilter => "custom_filter",
            Self::CompilerDiag => "compiler_diag",
            Self::GitDiff => "git_diff",
            Self::GitLog => "git_log",
            Self::GitStatus => "git_status",
            Self::PackageInstall => "pkg_install",
            Self::ContainerLog => "container_log",
            Self::Toon => "toon",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::MarkdownTable => "markdown_table",
            Self::YamlTomlConfig => "config",
            Self::GlobList => "glob_list",
            Self::TestOutput => "test_output",
            Self::BuildOrLog => "build_log",
            Self::Scrub => "scrub",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReadLessResult {
    pub compressed: String,
    pub shape: ReadLessShape,
    pub command_family: &'static str,
    pub custom_filter_name: Option<String>,
    pub original_bytes: usize,
    pub compressed_bytes: usize,
    pub bytes_saved: usize,
    pub tokens_saved: usize,
    pub savings_pct: f64,
}

/// Optional runtime context enabling trust-gated custom TOML filters during Read-Less shaping.
pub struct CustomFilterContext<'a> {
    pub store: &'a SqliteStore,
    pub repo_scope: &'a str,
    pub data_dir: &'a Path,
    pub workspace_dir: &'a Path,
}

/// Exact-match fingerprint for bounded per-session tool-output deduplication (zero heap bloat).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OutputFingerprint {
    tool: String,
    fnv1a: u64,
    len: usize,
    head: [u8; 32],
    tail: [u8; 32],
}

impl OutputFingerprint {
    fn compute(tool_name: &str, bytes: &[u8]) -> Self {
        let mut h = FNV1A_OFFSET_BASIS;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV1A_PRIME);
        }
        let mut head = [0u8; 32];
        let head_n = bytes.len().min(32);
        head[..head_n].copy_from_slice(&bytes[..head_n]);
        let mut tail = [0u8; 32];
        let tail_start = bytes.len().saturating_sub(32);
        let tail_n = bytes.len() - tail_start;
        tail[..tail_n].copy_from_slice(&bytes[tail_start..]);
        Self {
            tool: tool_name.to_string(),
            fnv1a: h,
            len: bytes.len(),
            head,
            tail,
        }
    }
}

#[derive(Debug, Clone)]
struct DedupRecord {
    last_seq: u64,
    prior_handle: Option<String>,
}

/// Result returned when an eligible tool emits byte-identical output already active in context.
#[derive(Debug, Clone)]
pub struct OutputDedupHit {
    pub calls_ago: u64,
    pub original_bytes: usize,
    pub compressed_bytes: usize,
    pub bytes_saved: usize,
    pub tokens_saved: usize,
    pub prior_handle: Option<String>,
    pub replacement: String,
}

/// Bounded, compaction-aware per-session LRU deduplicator for allowlisted ephemeral tool outputs.
/// Strictly excludes `read_file`, `code_search`, `lsp_tool`, and all file mutation tools.
#[derive(Debug, Default)]
pub struct SessionOutputDedup {
    call_seq: u64,
    entries: HashMap<OutputFingerprint, DedupRecord>,
    lru: VecDeque<OutputFingerprint>,
    boilerplate_blocks: HashMap<u64, usize>,
}

impl SessionOutputDedup {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru.clear();
        self.boilerplate_blocks.clear();
        self.call_seq = 0;
    }

    fn touch_lru(&mut self, key: &OutputFingerprint) {
        if let Some(pos) = self.lru.iter().position(|k| k == key) {
            self.lru.remove(pos);
        }
        self.lru.push_back(key.clone());
        while self.entries.len() > READ_LESS_DEDUP_MAX_ENTRIES_PER_SESSION {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    /// Checks whether `raw` matches a recent identical or timing-only near-duplicate output from
    /// `tool_name` in this session. Records the normalized fingerprint when unseen/stale; returns
    /// `Some(OutputDedupHit)` on an active hit.
    pub fn check_or_record(
        &mut self,
        tool_name: &str,
        raw: &str,
        is_error: bool,
    ) -> Option<OutputDedupHit> {
        self.call_seq = self.call_seq.saturating_add(1);
        if is_error
            || !is_output_dedup_eligible(tool_name)
            || raw.len() < READ_LESS_DEDUP_MIN_BYTES
            || raw.contains("[dedup:")
            || raw.contains("[read-less:")
            || raw.contains("[failure-tee:")
            || raw.contains("[spilled full `")
        {
            return None;
        }
        let cleaned = strip_ansi_escapes(raw);
        let trimmed = cleaned.trim();
        if trimmed.len() < READ_LESS_DEDUP_MIN_BYTES {
            return None;
        }
        let normalized = normalize_for_dedup(trimmed);
        let key = OutputFingerprint::compute(tool_name, &normalized);
        let now_seq = self.call_seq;

        if let Some(existing) = self.entries.get_mut(&key) {
            let gap = now_seq.saturating_sub(existing.last_seq);
            existing.last_seq = now_seq;
            let prior_handle = existing.prior_handle.clone();
            self.touch_lru(&key);
            if gap > 0 && gap <= READ_LESS_DEDUP_MAX_CALL_GAP {
                let original_bytes = raw.len();
                let handle_note = match &prior_handle {
                    Some(h) => format!(" · raw at `{h}`"),
                    None => String::new(),
                };
                let draft_saved = original_bytes.saturating_sub(96);
                let replacement = format!(
                    "[dedup: identical to prior `{tool_name}` output from {gap} tool call(s) ago ({original_bytes} B, ~{} tok saved){handle_note}]",
                    draft_saved.div_ceil(4)
                );
                if replacement.len() < original_bytes {
                    let bytes_saved = original_bytes.saturating_sub(replacement.len());
                    let tokens_saved = bytes_saved.div_ceil(4);
                    return Some(OutputDedupHit {
                        calls_ago: gap,
                        original_bytes,
                        compressed_bytes: replacement.len(),
                        bytes_saved,
                        tokens_saved,
                        prior_handle,
                        replacement,
                    });
                }
            }
            return None;
        }

        self.entries.insert(
            key.clone(),
            DedupRecord {
                last_seq: now_seq,
                prior_handle: None,
            },
        );
        self.touch_lru(&key);
        None
    }

    /// Associates a persisted `artifact:` handle with an already-recorded raw output fingerprint.
    pub fn attach_artifact_handle(&mut self, tool_name: &str, raw: &str, handle: String) {
        if !is_output_dedup_eligible(tool_name) || raw.len() < READ_LESS_DEDUP_MIN_BYTES {
            return;
        }
        let cleaned = strip_ansi_escapes(raw);
        let trimmed = cleaned.trim();
        let normalized = normalize_for_dedup(trimmed);
        let key = OutputFingerprint::compute(tool_name, &normalized);
        if let Some(rec) = self.entries.get_mut(&key) {
            rec.prior_handle = Some(handle);
        }
    }

    /// Post-crusher `EngramBoilerplateTable` (DeepSeek Engram pattern):
    /// Detects repeating non-diagnostic `>= 4`-line static boilerplate blocks across turns
    /// (e.g., recurring SDK banners, CI headers, CLI footers) in O(n) via FNV-1a window hashing
    /// and collapses subsequent occurrences into compact `[engram_ref #k lines=L]` pointers.
    pub fn offload_repeating_boilerplate(
        &mut self,
        tool_name: &str,
        text: &str,
    ) -> Option<(String, usize)> {
        if !is_read_less_eligible(tool_name) || text.len() < 240 {
            return None;
        }
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() < 6 {
            return None;
        }
        const WIN: usize = 4;
        // Mark diagnostic lines AND contiguous traceback frames (header + indented stack frames +
        // final exception line) so Python/Rust/JS tracebacks are NEVER collapsed as boilerplate.
        let mut diag_mask = vec![false; lines.len()];
        let mut in_traceback = false;
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            let starts_tb = zenko_core::READ_LESS_TRACEBACK_HEADERS
                .iter()
                .any(|hdr| lower.contains(hdr));
            if starts_tb {
                diag_mask[i] = true;
                in_traceback = true;
                continue;
            }
            if in_traceback {
                diag_mask[i] = true;
                let indented = line.starts_with(' ') || line.starts_with('\t');
                if !indented && !trimmed.is_empty() {
                    // Exception summary line directly terminating the traceback block.
                    in_traceback = false;
                } else if trimmed.is_empty() {
                    in_traceback = false;
                }
                continue;
            }
            if is_failing_or_diag_line(line) {
                diag_mask[i] = true;
            }
        }

        let mut out: Vec<String> = Vec::with_capacity(lines.len());
        let mut replaced_lines = 0usize;
        let mut idx = 0usize;

        while idx < lines.len() {
            if idx + WIN <= lines.len() {
                let slice = &lines[idx..idx + WIN];
                let block_bytes: usize = slice.iter().map(|l| l.len()).sum();
                let eligible = block_bytes >= 120
                    && slice.iter().all(|l| !l.trim().is_empty())
                    && !(idx..idx + WIN).any(|k| diag_mask[k]);
                if eligible {
                    let mut h = FNV1A_OFFSET_BASIS;
                    for l in slice {
                        for &b in l.trim().as_bytes() {
                            h ^= b as u64;
                            h = h.wrapping_mul(FNV1A_PRIME);
                        }
                        h ^= b'\n' as u64;
                        h = h.wrapping_mul(FNV1A_PRIME);
                    }
                    if let Some(&ref_id) = self.boilerplate_blocks.get(&h) {
                        out.push(format!("[engram_ref #{ref_id} lines={WIN} repeated boilerplate]"));
                        replaced_lines += WIN;
                        idx += WIN;
                        continue;
                    }
                    if self.boilerplate_blocks.len() < 128 {
                        let next_id = self.boilerplate_blocks.len() + 1;
                        self.boilerplate_blocks.insert(h, next_id);
                    }
                }
            }
            out.push(lines[idx].to_string());
            idx += 1;
        }

        if replaced_lines == 0 {
            return None;
        }
        let compact = out.join("\n");
        let saved_bytes = text.len().saturating_sub(compact.len());
        match saved_bytes >= 80 {
            true => Some((compact, saved_bytes.div_ceil(4))),
            false => None,
        }
    }
}

/// Returns `true` strictly for noisy/ephemeral tools eligible for Read-Less compression.
/// Never matches `read_file`, `hash_edit`, `apply_patch`, `write_file`, `code_search`, or `lsp_tool`.
pub fn is_read_less_eligible(tool_name: &str) -> bool {
    READ_LESS_ELIGIBLE_TOOLS.contains(&tool_name) || tool_name.starts_with(MCP_TOOL_PREFIX)
}

/// Returns `true` for tools eligible for normalized session output deduplication (includes
/// `READ_LESS_ELIGIBLE_TOOLS`, `mcp__*`, and `READ_LESS_DEDUP_EXTRA_TOOLS`, while strictly
/// excluding `read_file`, `code_search`, `lsp_tool`, and file mutations).
pub fn is_output_dedup_eligible(tool_name: &str) -> bool {
    is_read_less_eligible(tool_name) || zenko_core::READ_LESS_DEDUP_EXTRA_TOOLS.contains(&tool_name)
}

/// Deterministic zero-regex normalizer for near-duplicate output fingerprinting: replaces volatile
/// ISO timestamps, UUIDs, hex pointers (`0x...`), and durations (`4.21s`, `350ms`, `120us`, `45ns`)
/// with fixed sentinel tokens while preserving all structural text, paths, and identifiers.
fn normalize_for_dedup(raw: &str) -> Vec<u8> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        // 1. ISO-8601 timestamp `YYYY-MM-DDTHH:MM:SS...` (20+ chars)
        if i + 19 <= bytes.len()
            && bytes[i].is_ascii_digit()
            && bytes[i + 4] == b'-'
            && bytes[i + 7] == b'-'
            && matches!(bytes[i + 10], b'T' | b' ')
            && bytes[i + 13] == b':'
            && bytes[i + 16] == b':'
            && bytes[i..i + 4].iter().all(u8::is_ascii_digit)
        {
            i += 19;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'Z' | b'+' | b'-' | b':'))
            {
                i += 1;
            }
            out.extend_from_slice(zenko_core::READ_LESS_DEDUP_SENTINEL_TS);
            continue;
        }
        // 2. Canonical UUID `8-4-4-4-12` hex
        if i + 36 <= bytes.len()
            && bytes[i + 8] == b'-'
            && bytes[i + 13] == b'-'
            && bytes[i + 18] == b'-'
            && bytes[i + 23] == b'-'
            && bytes[i..i + 36]
                .iter()
                .enumerate()
                .all(|(k, &b)| matches!(k, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
        {
            i += 36;
            out.extend_from_slice(zenko_core::READ_LESS_DEDUP_SENTINEL_UUID);
            continue;
        }
        // 3. Hex pointer `0x[0-9a-fA-F]{4,}`
        if i + 6 <= bytes.len()
            && bytes[i] == b'0'
            && matches!(bytes[i + 1], b'x' | b'X')
            && bytes[i + 2..i + 6].iter().all(u8::is_ascii_hexdigit)
        {
            i += 2;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            out.extend_from_slice(zenko_core::READ_LESS_DEDUP_SENTINEL_HEX);
            continue;
        }
        // 4. Volatile durations (`12.34s`, `450ms`, `120us`, `45ns`) bounded by non-ident chars
        let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if prev_ok && bytes[i].is_ascii_digit() {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            let unit_len = match (bytes.get(j), bytes.get(j + 1)) {
                (Some(b'm' | b'u' | b'n'), Some(b's')) => 2usize,
                (Some(b's'), _) => 1usize,
                _ => 0usize,
            };
            let after_unit = j + unit_len;
            let next_ok = after_unit >= bytes.len()
                || !(bytes[after_unit].is_ascii_alphanumeric() || bytes[after_unit] == b'_');
            if unit_len > 0 && next_ok {
                i = after_unit;
                out.extend_from_slice(zenko_core::READ_LESS_DEDUP_SENTINEL_DUR);
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Convenience entry point without command args or custom filter context (`ZMode::Balanced`).
pub fn try_compress_tool_output(
    tool_name: &str,
    raw: &str,
    min_bytes: usize,
) -> Option<ReadLessResult> {
    try_compress_tool_output_with_context(
        tool_name,
        &Value::Null,
        raw,
        min_bytes,
        ZMode::Balanced,
        false,
        None,
    )
}

/// Full context-aware Read-Less compressor combining:
/// 1) Trust-gated declarative custom filters (`.zenko/filters.toml` / `~/.zenko/filters.toml`),
/// 2) Command-aware ecosystem shapers (`cargo`, `tsc`, linters, `git`, `pkg`, `docker`, `test`),
/// 3) Generic structural shapers (`json`, `csv`, `glob_list`, `test_output`, `build_log`, `scrub`).
#[allow(clippy::too_many_arguments)]
pub fn try_compress_tool_output_with_context(
    tool_name: &str,
    tool_args: &Value,
    raw: &str,
    min_bytes: usize,
    zmode: ZMode,
    is_error: bool,
    custom_ctx: Option<&CustomFilterContext<'_>>,
) -> Option<ReadLessResult> {
    if !is_read_less_eligible(tool_name) {
        return None;
    }
    let original_bytes = raw.len();
    let line_count = raw.lines().count();
    if raw.contains("[read-less:")
        || raw.contains("[dedup:")
        || raw.contains("[failure-tee:")
        || raw.contains("[spilled full `")
        || raw.contains(ARTIFACT_PATH_PREFIX)
    {
        return None;
    }

    let (cmd_family, cmd_str) = classify_tool_command(tool_name, tool_args);
    let cleaned = normalize_carriage_returns(&strip_ansi_escapes(raw));

    // Layer 0: Trusted custom declarative TOML filter (enabled in Balanced/High/Ultra)
    let mut custom_filter_name: Option<String> = None;
    let shaped_opt: Option<(ReadLessShape, String)> = if zmode != ZMode::Lite
        && let (Some(ctx), Some(cmd)) = (custom_ctx, cmd_str.as_deref())
        && let Some((fname, out)) = try_apply_trusted_custom_filters(
            ctx.store,
            ctx.repo_scope,
            ctx.data_dir,
            ctx.workspace_dir,
            cmd,
            &cleaned,
            is_error,
        ) {
        custom_filter_name = Some(fname);
        Some((ReadLessShape::CustomFilter, out))
    } else {
        let heavy_eligible = original_bytes >= min_bytes || line_count >= READ_LESS_MIN_LINES;
        match heavy_eligible {
            true => compress_command_aware(cmd_family, &cleaned, zmode)
                .or_else(|| compress_by_detected_shape(tool_name, tool_args, &cleaned, zmode))
                .or_else(|| try_lossless_scrub(&cleaned).map(|s| (ReadLessShape::Scrub, s))),
            false if original_bytes >= READ_LESS_SCRUB_MIN_BYTES => {
                // Always fold huge lockfile diffs, apply strictly lossless Tier-1 TOON on
                // medium structured JSON, or run lossless scrub on medium outputs.
                match cmd_family == CommandFamily::GitDiff {
                    true => shape_git_diff(&cleaned).map(|s| (ReadLessShape::GitDiff, s)),
                    false => None,
                }
                .or_else(|| {
                    smart_crusher::try_crush_json_toon_only(&cleaned)
                        .map(|s| (ReadLessShape::Toon, s))
                })
                .or_else(|| try_lossless_scrub(&cleaned).map(|s| (ReadLessShape::Scrub, s)))
            }
            false => None,
        }
    };

    let (shape, compressed) = shaped_opt?;
    let compressed_bytes = compressed.len();
    if compressed_bytes >= original_bytes {
        return None;
    }
    let bytes_saved = original_bytes.saturating_sub(compressed_bytes);
    let pct_whole = (bytes_saved * 100) / original_bytes.max(1);
    let meets_threshold = match shape {
        ReadLessShape::Scrub
        | ReadLessShape::CustomFilter
        | ReadLessShape::GitStatus
        | ReadLessShape::Toon => bytes_saved >= READ_LESS_SCRUB_MIN_SAVED_BYTES,
        _ => bytes_saved >= READ_LESS_MIN_SAVED_BYTES && pct_whole >= READ_LESS_MIN_SAVINGS_PCT,
    };
    if !meets_threshold {
        return None;
    }
    let tokens_saved = bytes_saved.div_ceil(4);
    let savings_pct = ((bytes_saved as f64 / original_bytes as f64) * 1000.0).round() / 10.0;
    let family_label = command_family_label(tool_name, cmd_family, custom_filter_name.is_some());

    Some(ReadLessResult {
        compressed,
        shape,
        command_family: family_label,
        custom_filter_name,
        original_bytes,
        compressed_bytes,
        bytes_saved,
        tokens_saved,
        savings_pct,
    })
}

fn compress_command_aware(
    family: CommandFamily,
    text: &str,
    zmode: ZMode,
) -> Option<(ReadLessShape, String)> {
    match family {
        CommandFamily::GitDiff => shape_git_diff(text).map(|s| (ReadLessShape::GitDiff, s)),
        CommandFamily::GitLog => shape_git_log(text).map(|s| (ReadLessShape::GitLog, s)),
        CommandFamily::GitStatus => shape_git_status(text).map(|s| (ReadLessShape::GitStatus, s)),
        CommandFamily::RustCompiler | CommandFamily::TypeScriptCompiler | CommandFamily::Linter => {
            shape_compiler_or_lint(text, family, zmode).map(|s| (ReadLessShape::CompilerDiag, s))
        }
        CommandFamily::PackageInstall if zmode != ZMode::Lite => {
            shape_package_install(text).map(|s| (ReadLessShape::PackageInstall, s))
        }
        CommandFamily::ContainerOrK8s if zmode != ZMode::Lite => {
            shape_container_or_k8s(text).map(|s| (ReadLessShape::ContainerLog, s))
        }
        CommandFamily::TestRunner => {
            try_compress_test_output(text).map(|s| (ReadLessShape::TestOutput, s))
        }
        _ => None,
    }
}

fn compress_by_detected_shape(
    tool_name: &str,
    tool_args: &Value,
    text: &str,
    zmode: ZMode,
) -> Option<(ReadLessShape, String)> {
    smart_crusher::try_crush_json_body(text, tool_args, zmode)
        .map(|crushed| {
            let shape = match crushed.kind {
                smart_crusher::JsonCrushKind::ToonLossless => ReadLessShape::Toon,
                smart_crusher::JsonCrushKind::JsonScored => ReadLessShape::Json,
            };
            (shape, crushed.rendered)
        })
        .or_else(|| shape_git_diff(text).map(|s| (ReadLessShape::GitDiff, s)))
        .or_else(|| try_compress_test_output(text).map(|s| (ReadLessShape::TestOutput, s)))
        .or_else(|| try_compress_markdown_table(text).map(|s| (ReadLessShape::MarkdownTable, s)))
        .or_else(|| try_compress_csv(text).map(|s| (ReadLessShape::Csv, s)))
        .or_else(|| {
            try_compress_yaml_toml_config(text).map(|s| (ReadLessShape::YamlTomlConfig, s))
        })
        .or_else(|| match tool_name == TOOL_GLOB_FIND {
            true => try_compress_glob_list(text).map(|s| (ReadLessShape::GlobList, s)),
            false => None,
        })
        .or_else(|| match tool_name {
            // Never crush Markdown web research/articles with the build-log head/tail dropper
            // (web tools enforce their own Readability + BM25 + `max_chars` budgets).
            TOOL_WEB_FETCH
            | TOOL_WEB_SEARCH
            | TOOL_ZSEARCH
            | TOOL_ZSEARCH_RECALL
            | TOOL_ZCRAWL
            | TOOL_ZBROWSER => {
                None
            }
            _ => try_compress_build_or_log(text).map(|s| (ReadLessShape::BuildOrLog, s)),
        })
}

/// Zero-regex Markdown pipe-table compressor: strips column alignment padding, hoists constant
/// columns, and preserves header + first/last boundary rows + diagnostic rows cleanly.
fn try_compress_markdown_table(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 10 {
        return None;
    }
    let sep_idx = lines.windows(2).position(|w| {
        w[0].contains('|')
            && w[1].contains('|')
            && w[1].contains('-')
            && w[1]
                .chars()
                .all(|c| c == '|' || c == '-' || c == ':' || c.is_whitespace())
    })?;
    let header_idx = sep_idx;
    let data_start = sep_idx + 2;
    let mut data_end = data_start;
    while data_end < lines.len() && lines[data_end].contains('|') && !lines[data_end].trim().is_empty()
    {
        data_end += 1;
    }
    let row_count = data_end.saturating_sub(data_start);
    if row_count < 8 {
        return None;
    }
    let split_pipe = |line: &str| -> Vec<String> {
        line.trim()
            .trim_matches('|')
            .split('|')
            .map(|c| c.trim().to_string())
            .collect()
    };
    let headers = split_pipe(lines[header_idx]);
    if headers.len() < 2 {
        return None;
    }
    let rows: Vec<Vec<String>> = lines[data_start..data_end]
        .iter()
        .map(|l| split_pipe(l))
        .collect();

    let mut out: Vec<String> = Vec::new();
    for prefix in &lines[..header_idx] {
        out.push((*prefix).to_string());
    }
    out.push(format!("| {} |", headers.join(" | ")));
    out.push(format!(
        "| {} |",
        vec!["---"; headers.len()].join(" | ")
    ));
    let keep_head = 4usize.min(row_count);
    let keep_tail = 3usize.min(row_count.saturating_sub(keep_head));
    let tail_start = row_count.saturating_sub(keep_tail);
    let mut omitted = 0usize;
    for (i, row) in rows.iter().enumerate() {
        let is_diag = is_failing_or_diag_line(lines[data_start + i])
            || row.iter().any(|cell| {
                cell.split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|t| !t.is_empty())
                    .any(|t| {
                        let lower = t.to_ascii_lowercase();
                        zenko_core::SMART_CRUSHER_ERROR_STATUS_VALUES.contains(&lower.as_str())
                    })
            });
        if i < keep_head || i >= tail_start || is_diag {
            if omitted > 0 {
                out.push(format!("| ... (+{omitted} table rows omitted) |"));
                omitted = 0;
            }
            out.push(format!("| {} |", row.join(" | ")));
        } else {
            omitted += 1;
        }
    }
    if omitted > 0 {
        out.push(format!("| ... (+{omitted} table rows omitted) |"));
    }
    for suffix in &lines[data_end..] {
        out.push((*suffix).to_string());
    }
    let rendered = out.join("\n");
    (rendered.len() < text.len()).then_some(rendered)
}

/// Zero-regex YAML / TOML / Kubernetes manifest compressor: preserves top-level keys, section
/// headers, and diagnostic lines while collapsing repetitive list items (`- ...`) or repeated
/// TOML array-of-tables blocks (`[[...]]`) beyond the boundary window.
fn try_compress_yaml_toml_config(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 28 {
        return None;
    }
    let mut yaml_kv = 0usize;
    let mut toml_sec = 0usize;
    for line in lines.iter().take(40) {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with("[[") && t.ends_with("]]") {
            toml_sec += 1;
        } else if t.starts_with('[') && t.ends_with(']') && !t.contains(' ') {
            toml_sec += 1;
        } else if let Some((k, _)) = t.split_once(':')
            && !k.is_empty()
            && !k.contains(' ')
            && k.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            yaml_kv += 1;
        }
    }
    let is_toml = toml_sec >= 3;
    let is_yaml = yaml_kv >= 6;
    if !is_toml && !is_yaml {
        return None;
    }

    let mut out: Vec<String> = Vec::with_capacity(lines.len() / 2);
    let mut repeated_blocks = 0usize;
    let mut seen_header_counts: HashMap<String, usize> = HashMap::new();
    let mut skipping_block = false;
    let mut skipped_lines = 0usize;

    for (idx, &line) in lines.iter().enumerate() {
        let t = line.trim();
        let in_boundary = idx < 10 || idx + 6 >= lines.len();
        let is_diag = is_failing_or_diag_line(line);

        if is_toml && t.starts_with("[[") && t.ends_with("]]") {
            let c = seen_header_counts.entry(t.to_string()).or_insert(0);
            *c += 1;
            if *c > 4 && !in_boundary {
                skipping_block = true;
                repeated_blocks += 1;
                skipped_lines += 1;
                continue;
            }
            if skipping_block && skipped_lines > 0 {
                out.push(format!(
                    "# [+{repeated_blocks} repeated `{t}` config entries ({skipped_lines} lines) collapsed]"
                ));
                repeated_blocks = 0;
                skipped_lines = 0;
            }
            skipping_block = false;
        } else if is_yaml && t.starts_with("- ") {
            let indent = line.len() - line.trim_start().len();
            let key = format!("yaml_item:{indent}");
            let c = seen_header_counts.entry(key).or_insert(0);
            *c += 1;
            if *c > 6 && !in_boundary && !is_diag {
                skipping_block = true;
                repeated_blocks += 1;
                skipped_lines += 1;
                continue;
            }
            if skipping_block && skipped_lines > 0 {
                out.push(format!(
                    "# [+{repeated_blocks} repeated YAML items ({skipped_lines} lines) collapsed]"
                ));
                repeated_blocks = 0;
                skipped_lines = 0;
            }
            skipping_block = false;
        } else if skipping_block {
            let is_top_level = !line.starts_with(' ') && !line.starts_with('\t') && !t.is_empty();
            if is_top_level || is_diag || in_boundary {
                if skipped_lines > 0 {
                    out.push(format!(
                        "# [+{repeated_blocks} repeated config blocks ({skipped_lines} lines) collapsed]"
                    ));
                    repeated_blocks = 0;
                    skipped_lines = 0;
                }
                skipping_block = false;
            } else {
                skipped_lines += 1;
                continue;
            }
        }
        out.push(line.to_string());
    }
    if skipped_lines > 0 {
        out.push(format!(
            "# [+{repeated_blocks} repeated config blocks ({skipped_lines} lines) collapsed]"
        ));
    }

    let rendered = out.join("\n");
    (rendered.len() + 64 < text.len()).then_some(rendered)
}

pub(crate) fn split_optional_exit_header(text: &str) -> (Option<&str>, &str) {
    match text.strip_prefix(READ_LESS_EXIT_CODE_PREFIX) {
        Some(_) => match text.find('\n') {
            Some(pos) => (Some(&text[..pos]), &text[pos + 1..]),
            None => (Some(text), ""),
        },
        None => (None, text),
    }
}

fn is_passing_test_line(line: &str) -> bool {
    let t = line.trim();
    (t.starts_with("test ") && t.ends_with("... ok"))
        || t.ends_with(" PASSED")
        || t.contains(" PASSED [")
        || (t.starts_with("ok ") && t.contains("s)"))
        || READ_LESS_PASS_PREFIXES.iter().any(|p| t.starts_with(p))
}

fn is_failing_or_diag_line(line: &str) -> bool {
    let t = line.trim();
    if (t.starts_with("test ") && t.contains("FAILED"))
        || t.contains(" FAILED [")
        || t.ends_with(" FAILED")
        || READ_LESS_FAIL_PREFIXES.iter().any(|p| t.starts_with(p))
    {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    READ_LESS_FAIL_SUBSTRS.iter().any(|s| lower.contains(s))
}

fn is_test_summary_line(line: &str) -> bool {
    let t = line.trim();
    READ_LESS_SUMMARY_PREFIXES.iter().any(|p| t.starts_with(p))
        || (t.starts_with("running ") && t.contains(" test"))
        || (t.starts_with("===") && (t.contains("passed") || t.contains("failed")))
        || (t.starts_with("collected ") && t.contains(" item"))
}

fn is_build_progress_line(line: &str) -> bool {
    let t = line.trim_start();
    READ_LESS_BUILD_PROGRESS_PREFIXES
        .iter()
        .any(|p| t.starts_with(p))
}

fn try_compress_test_output(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let pass_count = lines.iter().filter(|l| is_passing_test_line(l)).count();
    let summary_count = lines.iter().filter(|l| is_test_summary_line(l)).count();
    if pass_count < READ_LESS_TEST_MIN_PASS_WITH_SUMMARY
        || (summary_count == 0 && pass_count < READ_LESS_TEST_MIN_PASS_WITHOUT_SUMMARY)
    {
        return None;
    }

    let mut out: Vec<String> = Vec::with_capacity(lines.len() / 3 + 8);
    let mut collapsed_pass = 0usize;
    let mut collapsed_progress = 0usize;
    let mut in_failures_section = false;

    let flush_collapsed = |out: &mut Vec<String>, pass: &mut usize, prog: &mut usize| {
        if *prog > 0 {
            out.push(format!("  [+{} build/progress lines collapsed]", *prog));
            *prog = 0;
        }
        if *pass > 0 {
            out.push(format!("  [+{} passing tests collapsed]", *pass));
            *pass = 0;
        }
    };

    for line in &lines {
        let trimmed = line.trim();
        if trimmed == "failures:"
            || trimmed.starts_with("=== FAILURES ===")
            || trimmed.starts_with("=== short test summary")
        {
            flush_collapsed(&mut out, &mut collapsed_pass, &mut collapsed_progress);
            in_failures_section = true;
            out.push((*line).to_string());
            continue;
        }
        if in_failures_section {
            out.push((*line).to_string());
            if trimmed.starts_with("test result:")
                || (trimmed.starts_with("===") && (trimmed.contains("passed") || trimmed.contains("failed")))
            {
                in_failures_section = false;
            }
            continue;
        }
        if is_passing_test_line(line) {
            collapsed_pass += 1;
            continue;
        }
        if is_build_progress_line(line) {
            collapsed_progress += 1;
            continue;
        }
        let keep_line = is_failing_or_diag_line(line)
            || is_test_summary_line(line)
            || trimmed.starts_with("exit_code:")
            || trimmed.starts_with("Finished ")
            || trimmed.starts_with("Running ")
            || (!trimmed.is_empty() && out.len() < READ_LESS_TEST_MAX_KEPT_OTHER_LINES);
        if keep_line {
            flush_collapsed(&mut out, &mut collapsed_pass, &mut collapsed_progress);
            out.push((*line).to_string());
        }
    }
    flush_collapsed(&mut out, &mut collapsed_pass, &mut collapsed_progress);
    Some(out.join("\n"))
}

/// RFC-4180 quote-aware finite-state column counter (zero regex).
fn count_delimited_columns(line: &str, delim: u8) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut cols = 1usize;
    let mut in_quotes = false;
    let mut at_field_start = true;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        match (in_quotes, b) {
            (true, b'"') => match bytes.get(i + 1) == Some(&b'"') {
                true => i += 2,
                false => {
                    in_quotes = false;
                    i += 1;
                }
            },
            (true, _) => i += 1,
            (false, b'"') if at_field_start => {
                in_quotes = true;
                at_field_start = false;
                i += 1;
            }
            (false, c) if c == delim => {
                cols += 1;
                at_field_start = true;
                i += 1;
            }
            (false, _) => {
                at_field_start = false;
                i += 1;
            }
        }
    }
    match in_quotes {
        true => None,
        false => Some(cols),
    }
}

fn detect_delimited_cols(lines: &[&str], delim: u8) -> Option<usize> {
    let sample = &lines[..lines.len().min(READ_LESS_CSV_SAMPLE_SCAN_LINES)];
    let first_cols = count_delimited_columns(sample.first()?, delim)?;
    if first_cols < READ_LESS_CSV_MIN_COLS {
        return None;
    }
    let consistent = sample
        .iter()
        .all(|l| count_delimited_columns(l, delim) == Some(first_cols));
    match consistent {
        true => Some(first_cols),
        false => None,
    }
}

fn try_compress_csv(text: &str) -> Option<String> {
    let (header_line, body) = split_optional_exit_header(text);
    let rows: Vec<&str> = body
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    if rows.len() < READ_LESS_CSV_MIN_ROWS {
        return None;
    }
    let cols =
        detect_delimited_cols(&rows, b',').or_else(|| detect_delimited_cols(&rows, b'\t'))?;
    let keep_head = 1 + READ_LESS_MAX_SAMPLE_ROWS;
    let keep_tail = READ_LESS_TAIL_ROWS;
    if rows.len() <= keep_head + keep_tail + 2 {
        return None;
    }

    let omitted = rows.len().saturating_sub(keep_head + keep_tail);
    let data_rows = rows.len().saturating_sub(1);
    let mut out = Vec::with_capacity(keep_head + keep_tail + 2);
    if let Some(h) = header_line {
        out.push(h.to_string());
    }
    for row in &rows[..keep_head] {
        out.push((*row).to_string());
    }
    out.push(format!(
        "... [{omitted} rows omitted; {data_rows} data rows x {cols} columns] ..."
    ));
    for row in &rows[rows.len() - keep_tail..] {
        out.push((*row).to_string());
    }
    Some(out.join("\n"))
}

#[inline]
fn fnv1a_byte(hash: &mut u64, b: u8) {
    *hash ^= u64::from(b);
    *hash = hash.wrapping_mul(FNV1A_PRIME);
}

fn is_hex_or_uuid_token(tok: &str) -> bool {
    let body = tok
        .strip_prefix("0x")
        .or_else(|| tok.strip_prefix("0X"))
        .unwrap_or(tok);
    let is_prefixed = body.len() != tok.len();
    let mut hex_count = 0usize;
    let mut has_digit = false;
    for b in body.bytes() {
        match b {
            b'0'..=b'9' => {
                hex_count += 1;
                has_digit = true;
            }
            b'a'..=b'f' | b'A'..=b'F' => hex_count += 1,
            b'-' if !is_prefixed => {}
            _ => return false,
        }
    }
    match is_prefixed {
        true => hex_count >= 2,
        false => hex_count >= 6 && has_digit,
    }
}

fn hash_log_atom(h: &mut u64, atom: &str) {
    let core = atom.trim_matches(|c: char| {
        matches!(c, '[' | ']' | '(' | ')' | ',' | ';' | '"' | '\'')
    });
    if is_hex_or_uuid_token(core) {
        fnv1a_byte(h, b'$');
        return;
    }
    let mut prev_digit = false;
    for b in atom.bytes() {
        match b.is_ascii_digit() {
            true if prev_digit => {}
            true => {
                fnv1a_byte(h, b'#');
                prev_digit = true;
            }
            false => {
                fnv1a_byte(h, b.to_ascii_lowercase());
                prev_digit = false;
            }
        }
    }
}

/// Drain-style deterministic 64-bit FNV-1a structural log template fingerprinter (zero regex).
fn structural_log_template_hash(line: &str) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    for tok in line.split_whitespace() {
        match tok.split_once('=') {
            Some((key, val)) if !key.is_empty() && !val.is_empty() => {
                hash_log_atom(&mut h, key);
                fnv1a_byte(&mut h, b'=');
                hash_log_atom(&mut h, val);
            }
            _ => hash_log_atom(&mut h, tok),
        }
        fnv1a_byte(&mut h, b' ');
    }
    h
}

fn try_compress_build_or_log(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < READ_LESS_MIN_LINES {
        return None;
    }

    let hashes: Vec<u64> = lines
        .iter()
        .map(|l| structural_log_template_hash(l.trim()))
        .collect();

    let mut deduped: Vec<String> = Vec::with_capacity(lines.len());
    let mut progress_count = 0usize;
    let mut template_freq: HashMap<u64, usize> = HashMap::new();
    let mut suppressed_by_freq = 0usize;
    let mut idx = 0usize;

    while idx < lines.len() {
        let cur = lines[idx];
        let trimmed = cur.trim();
        if is_build_progress_line(cur) {
            progress_count += 1;
            idx += 1;
            continue;
        }
        if progress_count > 0 {
            deduped.push(format!("[+{progress_count} build/progress lines collapsed]"));
            progress_count = 0;
        }
        if trimmed.is_empty() {
            if deduped.last().is_some_and(|prev| !prev.is_empty()) {
                deduped.push(String::new());
            }
            idx += 1;
            continue;
        }

        let cur_hash = hashes[idx];
        let is_diag = is_failing_or_diag_line(cur);
        let mut run = 1usize;
        if !is_diag {
            while idx + run < lines.len()
                && !is_failing_or_diag_line(lines[idx + run])
                && hashes[idx + run] == cur_hash
            {
                run += 1;
            }
        }

        if run >= READ_LESS_DEDUP_MIN_REPEATS {
            let exact_same = lines[idx..idx + run]
                .iter()
                .all(|l| l.trim() == trimmed);
            let tag = match exact_same {
                true => format!("[x{run}]"),
                false => format!("[~x{run} similar lines]"),
            };
            deduped.push(format!("{cur} {tag}"));
        } else {
            let seen = template_freq.entry(cur_hash).or_insert(0);
            *seen += 1;
            let in_tail = idx + READ_LESS_MAX_TAIL_LINES >= lines.len();
            let keep = *seen <= READ_LESS_LOG_MAX_REPEAT_SAMPLES || is_diag || in_tail;
            match keep {
                true => deduped.push(cur.to_string()),
                false => suppressed_by_freq += 1,
            }
        }
        idx += run;
    }
    if progress_count > 0 {
        deduped.push(format!("[+{progress_count} build/progress lines collapsed]"));
    }
    if suppressed_by_freq > 0 {
        deduped.push(format!(
            "[+{suppressed_by_freq} recurring template log lines collapsed]"
        ));
    }

    if deduped.len() <= READ_LESS_LOG_MAX_KEPT_LINES {
        return Some(deduped.join("\n"));
    }
    let tail_start = deduped.len().saturating_sub(READ_LESS_MAX_TAIL_LINES);
    let head_end = READ_LESS_LOG_HEAD_KEEP.min(tail_start);
    let mut out: Vec<String> = Vec::with_capacity(READ_LESS_LOG_MAX_KEPT_LINES + 8);
    for line in &deduped[..head_end] {
        out.push(line.clone());
    }
    let mut middle_omitted = 0usize;
    let mut middle_diags: Vec<&str> = Vec::new();
    for line in &deduped[head_end..tail_start] {
        if is_failing_or_diag_line(line) && middle_diags.len() < READ_LESS_LOG_MAX_MIDDLE_DIAGS {
            middle_diags.push(line.as_str());
        } else {
            middle_omitted += 1;
        }
    }
    for d in middle_diags {
        out.push(d.to_string());
    }
    if middle_omitted > 0 {
        out.push(format!(
            "... [{middle_omitted} repetitive log lines collapsed] ..."
        ));
    }
    for line in &deduped[tail_start..] {
        out.push(line.clone());
    }
    Some(out.join("\n"))
}

/// Lossless `scrub` tier: trims trailing whitespace, collapses consecutive blank runs to a single
/// blank line, and folds `>= 2` exact consecutive identical lines to `[xN]`.
fn try_lossless_scrub(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    if lines.is_empty() {
        return None;
    }
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut idx = 0usize;
    while idx < lines.len() {
        let cur = lines[idx];
        if cur.is_empty() {
            if out.last().is_some_and(|prev| !prev.is_empty()) {
                out.push(String::new());
            }
            idx += 1;
            continue;
        }
        let mut run = 1usize;
        while idx + run < lines.len() && lines[idx + run] == cur {
            run += 1;
        }
        match run >= READ_LESS_DEDUP_MIN_REPEATS {
            true => out.push(format!("{cur} [x{run}]")),
            false => {
                for _ in 0..run {
                    out.push(cur.to_string());
                }
            }
        }
        idx += run;
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let scrubbed = out.join("\n");
    match scrubbed.len() < text.len() {
        true => Some(scrubbed),
        false => None,
    }
}

/// Groups repetitive `glob_find` path listings by parent directory.
fn try_compress_glob_list(text: &str) -> Option<String> {
    let mut header_lines: Vec<&str> = Vec::new();
    let mut grouped: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut path_count = 0usize;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("Found ") || line.starts_with('[') || line.contains(" file(s)") {
            header_lines.push(line);
            continue;
        }
        let candidate = line.split_whitespace().next().unwrap_or(line);
        if candidate.contains('/') {
            if let Some((dir, file)) = candidate.rsplit_once('/') {
                let dir_key = match dir.is_empty() {
                    true => "/",
                    false => dir,
                };
                grouped.entry(dir_key).or_default().push(file);
                path_count += 1;
            }
        } else if candidate.contains('.') {
            grouped.entry(".").or_default().push(candidate);
            path_count += 1;
        }
    }

    if path_count < READ_LESS_GLOB_MIN_LINES || grouped.is_empty() {
        return None;
    }

    let mut out: Vec<String> = Vec::with_capacity(grouped.len() + header_lines.len() + 2);
    for h in header_lines {
        out.push(h.to_string());
    }
    out.push(format!(
        "Grouped {path_count} paths across {} director(y/ies):",
        grouped.len()
    ));
    for (dir, files) in grouped {
        let shown = files.len().min(READ_LESS_GLOB_MAX_PER_DIR);
        let joined = files[..shown].join(", ");
        let extra = files.len().saturating_sub(shown);
        match extra > 0 {
            true => out.push(format!("  {dir}/ ({}): {joined}, [+{extra} more]", files.len())),
            false => out.push(format!("  {dir}/ ({}): {joined}", files.len())),
        }
    }
    Some(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::{TOOL_READ_FILE, TOOL_SHELL_EXEC};

    #[test]
    fn read_file_is_strictly_exempt_from_read_less() {
        assert!(!is_read_less_eligible(TOOL_READ_FILE));
        assert!(is_read_less_eligible(TOOL_SHELL_EXEC));
        assert!(is_read_less_eligible(zenko_core::TOOL_AGENT_WAIT));
        assert!(is_read_less_eligible("mcp__github__list_issues"));
        let big = "line\n".repeat(200);
        assert!(try_compress_tool_output(TOOL_READ_FILE, &big, 128).is_none());
    }

    #[test]
    fn compresses_large_json_array_preserving_schema_and_sample() {
        let items: Vec<Value> = (0..60)
            .map(|i| {
                json!({
                    "id": i,
                    "name": format!("pkg-{i}"),
                    "status": "ok",
                    "payload": "x".repeat(40)
                })
            })
            .collect();
        let raw = serde_json::to_string_pretty(&Value::Array(items)).expect("json");
        let res = try_compress_tool_output("mcp__demo__list", &raw, 256).expect("compressed");
        assert_eq!(res.shape, ReadLessShape::Json);
        assert_eq!(res.command_family, "mcp");
        assert!(res.savings_pct >= 50.0, "pct={}", res.savings_pct);
        assert!(res.compressed.contains("\"_total_items\":60"));
        assert!(res.compressed.contains("\"_item_keys\""));
    }

    #[test]
    fn compresses_cargo_and_pytest_passing_noise_while_keeping_failures_verbatim() {
        let mut lines = vec![
            "exit_code: 101".to_string(),
            "   Compiling zenko-core v0.0.22".to_string(),
            "   Compiling zenko-tools v0.0.22".to_string(),
            "running 30 tests".to_string(),
        ];
        for i in 0..29 {
            lines.push(format!("test module::tests::case_{i} ... ok"));
        }
        lines.push("test module::tests::broken_case ... FAILED".to_string());
        lines.push("failures:".to_string());
        lines.push("---- module::tests::broken_case stdout ----".to_string());
        lines.push("thread 'broken_case' panicked at src/lib.rs:42: assertion left == right failed".to_string());
        lines.push("test result: FAILED. 29 passed; 1 failed; 0 ignored".to_string());
        let raw = lines.join("\n");

        let res = try_compress_tool_output(TOOL_SHELL_EXEC, &raw, 256).expect("compressed");
        assert_eq!(res.shape, ReadLessShape::TestOutput);
        assert!(res.compressed.contains("+29 passing tests collapsed"));
        assert!(res.compressed.contains("broken_case ... FAILED"));
        assert!(res.compressed.contains("panicked at src/lib.rs:42"));

        // Pytest multi-ecosystem test runner
        let mut py = vec!["collected 25 items".to_string()];
        for i in 0..24 {
            py.push(format!("tests/test_api.py::test_case_{i} PASSED [ {:>2}%]", (i + 1) * 4));
        }
        py.push("tests/test_api.py::test_auth FAILED [100%]".to_string());
        py.push("=== short test summary info ===".to_string());
        py.push("FAILED tests/test_api.py::test_auth - AssertionError: 401 != 200".to_string());
        py.push("=== 1 failed, 24 passed in 0.42s ===".to_string());
        let py_res = try_compress_tool_output_with_context(
            TOOL_SHELL_EXEC,
            &json!({ "command": "uv run pytest -v" }),
            &py.join("\n"),
            256,
            ZMode::Balanced,
            true,
            None,
        )
        .expect("pytest compressed");
        assert_eq!(py_res.shape, ReadLessShape::TestOutput);
        assert_eq!(py_res.command_family, "test");
        assert!(py_res.compressed.contains("+24 passing tests collapsed"));
        assert!(py_res.compressed.contains("AssertionError: 401 != 200"));
    }

    #[test]
    fn compresses_rfc4180_quoted_csv_with_embedded_commas() {
        let mut lines = vec!["id,owner,service,latency_ms,status".to_string()];
        for i in 0..80 {
            lines.push(format!(
                "{i},\"Smith, Alice \"\"Dev\"\"\",api-gateway,{},ok",
                10 + (i % 50)
            ));
        }
        let raw = lines.join("\n");
        let res = try_compress_tool_output(TOOL_SHELL_EXEC, &raw, 256).expect("compressed");
        assert_eq!(res.shape, ReadLessShape::Csv);
        assert!(res.compressed.contains("id,owner,service,latency_ms,status"));
        assert!(res.compressed.contains("80 data rows x 5 columns"));
        assert!(res.compressed.contains("79,\"Smith, Alice"));
    }

    #[test]
    fn clusters_timestamped_repeating_logs_via_fnv1a_templates_preserving_errors() {
        let mut lines = vec!["exit_code: 0".to_string()];
        for i in 0..45 {
            lines.push(format!(
                "[09:12:{:02}.{:03}] GET /api/health 200 {}ms req=0x{:08x}",
                i % 60,
                (i * 17) % 1000,
                10 + (i % 9),
                0xdead_0000u32 + i as u32
            ));
        }
        lines.push("error: upstream socket reset on shard 3".to_string());
        for i in 45..70 {
            lines.push(format!(
                "[09:13:{:02}.{:03}] GET /api/health 200 {}ms req=0x{:08x}",
                i % 60,
                (i * 13) % 1000,
                12 + (i % 7),
                0xbeef_0000u32 + i as u32
            ));
        }
        let raw = lines.join("\n");
        let res = try_compress_tool_output(TOOL_SHELL_EXEC, &raw, 256).expect("compressed");
        assert_eq!(res.shape, ReadLessShape::BuildOrLog);
        assert!(res.compressed.contains("[~x45 similar lines]"), "out={}", res.compressed);
        assert!(res.compressed.contains("error: upstream socket reset on shard 3"));
        assert!(res.compressed.contains("[~x25 similar lines]"), "out={}", res.compressed);
    }

    #[test]
    fn session_output_dedup_collapses_exact_repeats_and_respects_clear_and_exemptions() {
        let mut dedup = SessionOutputDedup::default();
        let body = "M crates/zenko-core/src/types.rs\n".repeat(25);

        assert!(dedup.check_or_record(TOOL_READ_FILE, &body, false).is_none());
        assert!(dedup.check_or_record(TOOL_READ_FILE, &body, false).is_none());
        assert!(dedup.check_or_record(TOOL_SHELL_EXEC, &body, true).is_none());

        assert!(dedup.check_or_record(TOOL_SHELL_EXEC, &body, false).is_none());
        dedup.attach_artifact_handle(
            TOOL_SHELL_EXEC,
            &body,
            "artifact:s1/c1.txt".to_string(),
        );

        let hit = dedup
            .check_or_record(TOOL_SHELL_EXEC, &body, false)
            .expect("second identical call must dedup");
        assert_eq!(hit.calls_ago, 1);
        assert!(hit.bytes_saved > 500);
        assert!(hit.tokens_saved > 100);
        assert!(hit.replacement.contains("[dedup:"));
        assert!(hit.replacement.contains("artifact:s1/c1.txt"));

        dedup.clear();
        assert!(dedup.check_or_record(TOOL_SHELL_EXEC, &body, false).is_none());
    }

    #[test]
    fn lossless_scrub_and_glob_directory_grouping_compress_cleanly() {
        let mut medium = String::new();
        for _ in 0..8 {
            medium.push_str("\x1b[32mstatus: healthy\x1b[0m   \n");
        }
        medium.push_str("\n\n\n\n");
        for i in 0..6 {
            medium.push_str(&format!("\x1b[33munique-line-{i}\x1b[0m     \n"));
        }
        let scrubbed =
            try_compress_tool_output(TOOL_SHELL_EXEC, &medium, 4096).expect("lossless scrub");
        assert_eq!(scrubbed.shape, ReadLessShape::Scrub);
        assert!(scrubbed.compressed.contains("status: healthy [x8]"));
        assert!(scrubbed.compressed.contains("unique-line-5"));
        assert!(!scrubbed.compressed.contains("\x1b["));

        let mut glob_lines = vec!["Found 36 file(s):".to_string()];
        for dir in ["crates/zenko-core/src", "crates/zenko-tools/src", "webui/src/components"] {
            for i in 0..12 {
                glob_lines.push(format!("{dir}/module_{i:02}.rs"));
            }
        }
        let glob_raw = glob_lines.join("\n");
        let glob_res =
            try_compress_tool_output(TOOL_GLOB_FIND, &glob_raw, 256).expect("glob_list compressed");
        assert_eq!(glob_res.shape, ReadLessShape::GlobList);
        assert_eq!(glob_res.command_family, "glob");
        assert!(glob_res.compressed.contains("crates/zenko-core/src/ (12):"));
        assert!(glob_res.compressed.contains("[+4 more]"));
    }

    #[test]
    fn medium_minified_json_array_uses_lossless_toon_below_min_bytes() {
        // Single-line minified 16-row JSON (~1.3 KiB): below Balanced `min_bytes` (2048) and
        // `READ_LESS_MIN_LINES`, yet Tier-1 lossless TOON still fires with zero dropped rows.
        let items: Vec<Value> = (0..16)
            .map(|i| {
                json!({
                    "service_id": i,
                    "service_name": format!("worker-{i}"),
                    "region": "us-east-1",
                    "status": "healthy",
                    "latency_ms": 10 + i
                })
            })
            .collect();
        let raw = serde_json::to_string(&Value::Array(items)).expect("minified json");
        assert!(raw.len() < 2048, "raw_len={}", raw.len());
        let res = try_compress_tool_output("mcp__ops__list_services", &raw, 2048)
            .expect("lossless TOON should fire below min_bytes");
        assert_eq!(res.shape, ReadLessShape::Toon);
        assert!(res.compressed.starts_with("[16]{"), "out={}", res.compressed);
        for i in 0..16 {
            assert!(res.compressed.contains(&format!("worker-{i}")));
        }
    }

    #[test]
    fn compresses_markdown_tables_yaml_configs_and_engram_boilerplate() {
        // 1. Markdown pipe table
        let mut md = String::from("| id | service | status | latency |\n| --- | --- | --- | --- |\n");
        for i in 0..30 {
            let status = if i == 15 { "ERROR_TIMEOUT" } else { "ok" };
            md.push_str(&format!("| {i} | svc-{i} | {status} | {}ms |\n", 10 + i));
        }
        let md_res = try_compress_tool_output(TOOL_SHELL_EXEC, &md, 256).expect("md table");
        assert_eq!(md_res.shape, ReadLessShape::MarkdownTable);
        assert!(md_res.compressed.contains("ERROR_TIMEOUT"));
        assert!(md_res.compressed.contains("table rows omitted"));

        // 2. YAML config with repetitive list items
        let mut yaml = String::from("apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: zenko\nitems:\n");
        for i in 0..40 {
            yaml.push_str(&format!("  - name: entry-{i}\n    region: us-east-1\n    replicas: 2\n"));
        }
        let yaml_res = try_compress_tool_output(TOOL_SHELL_EXEC, &yaml, 256).expect("yaml config");
        assert_eq!(yaml_res.shape, ReadLessShape::YamlTomlConfig);
        assert!(yaml_res.compressed.contains("collapsed"));

        // 3. Post-crusher EngramBoilerplateTable across two CI runs
        let banner = "============================================================\n\
                      ZENKO ENTERPRISE SDK CI RUNNER v4.2.0 ENVIRONMENT BOOTSTRAP\n\
                      Loading cached toolchains and deterministic workspace guards\n\
                      Starting isolated verification pipeline for target crate...\n";
        let run1 = format!("{banner}test alpha ... ok\ntest beta ... ok\ntest gamma ... ok\nResult: 3 passed\n");
        let run2 = format!("{banner}test delta ... ok\ntest eps ... ok\ntest zeta ... ok\nResult: 3 passed\n");
        let mut dedup = SessionOutputDedup::default();
        assert!(dedup.offload_repeating_boilerplate(TOOL_SHELL_EXEC, &run1).is_none());
        let (offloaded, saved_tok) = dedup
            .offload_repeating_boilerplate(TOOL_SHELL_EXEC, &run2)
            .expect("repeating boilerplate should offload on run 2");
        assert!(offloaded.contains("[engram_ref #1"));
        assert!(offloaded.contains("test delta ... ok"));
        assert!(saved_tok > 20);
    }

    #[test]
    fn normalized_output_dedup_collapses_timing_uuid_hex_variants_and_covers_extra_tools() {
        assert!(is_output_dedup_eligible(zenko_core::TOOL_LIST_DIR));
        assert!(is_output_dedup_eligible(zenko_core::TOOL_ZBROWSER));
        assert!(is_output_dedup_eligible(zenko_core::TOOL_ARCH_MAP));
        assert!(!is_output_dedup_eligible(TOOL_READ_FILE));

        let mut dedup = SessionOutputDedup::default();
        let make_run = |ts: &str, uuid: &str, ptr: &str, dur: &str, status: &str| {
            format!(
                "timestamp={ts} trace={uuid} frame={ptr} elapsed={dur} status={status}\n{}",
                "workspace/crates/zenko-runtime/src/tool_router.rs: verified cleanly\n".repeat(12)
            )
        };
        let run1 = make_run(
            "2026-12-21T02:10:01.123Z",
            "550e8400-e29b-41d4-a716-446655440000",
            "0x7fff1234abcd",
            "4.21s",
            "ok",
        );
        let run2_volatile_only = make_run(
            "2026-12-21T02:11:49.987+05:30",
            "6ba7b810-9dad-11d1-80b4-00c04fd430c8",
            "0x0000deadbeef",
            "5.89s",
            "ok",
        );
        let run3_different_content = make_run(
            "2026-12-21T02:12:00.000Z",
            "6ba7b810-9dad-11d1-80b4-00c04fd430c8",
            "0x0000deadbeef",
            "120ms",
            "FAILED",
        );

        assert!(dedup.check_or_record(zenko_core::TOOL_LIST_DIR, &run1, false).is_none());
        let hit = dedup
            .check_or_record(zenko_core::TOOL_LIST_DIR, &run2_volatile_only, false)
            .expect("timing/UUID/hex-only variance must dedup cleanly");
        assert_eq!(hit.calls_ago, 1);
        assert!(hit.bytes_saved > 400);

        assert!(
            dedup
                .check_or_record(zenko_core::TOOL_LIST_DIR, &run3_different_content, false)
                .is_none(),
            "genuinely different structural content must NEVER falsely dedup"
        );
    }

    #[test]
    fn engram_boilerplate_table_never_collapses_python_tracebacks_or_module_errors() {
        let mut dedup = SessionOutputDedup::default();
        let make_tb = |extra: &str| {
            format!(
                "exit_code: 1\n\
                 Traceback (most recent call last):\n\
                   File \"/tmp/venv/lib/python3.14/site-packages/demo.py\", line 12, in <module>\n\
                     import trimesh, PIL\n\
                     ^^^^^^^^^^^^^^^^^^^\n\
                 ModuleNotFoundError: No module named 'trimesh'\n\
                 {extra}\n"
            )
        };
        let first = make_tb("listing alpha\nlisting beta\nlisting gamma");
        let second = make_tb("listing delta\nlisting epsilon\nlisting zeta");
        let _ = dedup.offload_repeating_boilerplate(TOOL_SHELL_EXEC, &first);
        let second_out = dedup.offload_repeating_boilerplate(TOOL_SHELL_EXEC, &second);
        assert!(
            second_out.is_none(),
            "Python traceback and ModuleNotFoundError must NEVER be collapsed into engram_ref boilerplate: {second_out:?}"
        );
    }
}
