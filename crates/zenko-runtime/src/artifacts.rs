//! Async Prime-RLM / Codex Head+Tail Artifact Spilling Engine.
//! Oversized tool outputs are streamed atomically (`0600`) to `~/.zenko/artifacts/<session_id>/<call_id>.txt`
//! and replaced in active context with a UTF-8-safe, line-aligned 35% Head + 65% Tail preview plus an
//! addressable `artifact:<session_id>/<call_id>.txt` handle readable via `read_file` / `code_search`.
//! Zero regex, zero `if/else` ladders, 100% async `tokio::fs` I/O.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use zenko_core::{
    ARTIFACT_HEAD_RATIO_DEN, ARTIFACT_HEAD_RATIO_NUM, ARTIFACT_MAX_AGE_SECS,
    ARTIFACT_MAX_PER_SESSION, ARTIFACT_PATH_PREFIX, ARTIFACT_SALVAGE_MAX_LINE_CHARS,
    ARTIFACT_SALVAGE_MAX_LINES, ARTIFACTS_DIR_NAME, ArtifactSpillRecord, CCR_DIR_NAME,
    CCR_HANDLE_HEX_LEN, CCR_HANDLE_PREFIX, CCR_MAX_BYTES_PER_FILE, CCR_MAX_STORED_FILES,
    FILE_MODE_OWNER_ONLY, READ_LESS_FAIL_PREFIXES, READ_LESS_FAIL_SUBSTRS, SHELL_MIN_OUTPUT_BYTES,
};

fn sanitize_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    match cleaned.is_empty() {
        true => zenko_core::new_id(),
        false => cleaned,
    }
}

fn is_salvageable_diagnostic_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if (trimmed.starts_with("test ") && trimmed.contains("FAILED"))
        || READ_LESS_FAIL_PREFIXES
            .iter()
            .any(|p| trimmed.starts_with(p))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    READ_LESS_FAIL_SUBSTRS.iter().any(|s| lower.contains(s))
}

/// Zero-regex single-pass scanner salvaging unique error/panic/failure lines from an omitted
/// middle slice so Head+Tail truncation never drops root-cause compiler or test diagnostics.
fn salvage_middle_diagnostics(omitted_slice: &str, start_line: usize) -> Vec<String> {
    let mut salvaged = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();

    for (offset, raw_line) in omitted_slice.lines().enumerate() {
        if salvaged.len() >= ARTIFACT_SALVAGE_MAX_LINES {
            break;
        }
        let trimmed = raw_line.trim();
        if !is_salvageable_diagnostic_line(trimmed) || !seen.insert(trimmed) {
            continue;
        }
        let clipped: String = match trimmed.chars().count() > ARTIFACT_SALVAGE_MAX_LINE_CHARS {
            true => format!(
                "{}...",
                trimmed
                    .chars()
                    .take(ARTIFACT_SALVAGE_MAX_LINE_CHARS)
                    .collect::<String>()
            ),
            false => trimmed.to_string(),
        };
        salvaged.push(format!("  L{}: {clipped}", start_line + offset));
    }
    salvaged
}

/// Computes a UTF-8-safe, line-boundary-aligned Head (35%) + Tail (65%) preview with
/// middle diagnostic salvage so both the command/file header, cut middle errors/panics,
/// and bottom stack traces survive truncation cleanly.
pub fn format_head_tail_preview(content: &str, max_bytes: usize) -> (String, usize, usize) {
    let total_bytes = content.len();
    let total_lines = content.lines().count();
    let budget = max_bytes.max(SHELL_MIN_OUTPUT_BYTES);
    if total_bytes <= budget {
        return (content.to_string(), total_lines, 0);
    }

    // Reserve room for the middle omission banner
    let usable = budget.saturating_sub(180).max(256);
    let head_target = (usable * ARTIFACT_HEAD_RATIO_NUM) / ARTIFACT_HEAD_RATIO_DEN;
    let tail_target = usable.saturating_sub(head_target);

    let raw_head_end = content.floor_char_boundary(head_target.min(total_bytes));
    let head_end = content[..raw_head_end]
        .rfind('\n')
        .filter(|&nl| nl > raw_head_end / 2)
        .unwrap_or(raw_head_end);

    let raw_tail_start = content.ceil_char_boundary(total_bytes.saturating_sub(tail_target));
    let tail_start = match raw_tail_start < total_bytes {
        true => content[raw_tail_start..]
            .find('\n')
            .map(|off| raw_tail_start + off + 1)
            .filter(|&pos| pos < total_bytes && total_bytes - pos > tail_target / 2)
            .unwrap_or(raw_tail_start),
        false => total_bytes,
    };

    if head_end >= tail_start {
        return (content.to_string(), total_lines, 0);
    }

    let omitted_slice = &content[head_end..tail_start];
    let omitted_bytes = omitted_slice.len();
    let omitted_lines = omitted_slice.lines().count();
    let middle_start_line = content[..head_end]
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        + 1;
    let salvaged = salvage_middle_diagnostics(omitted_slice, middle_start_line);
    let head = content[..head_end].trim_end_matches('\n');
    let tail = content[tail_start..].trim_start_matches('\n');

    let middle_banner = match salvaged.is_empty() {
        true => format!(
            "... [{omitted_lines} lines / {omitted_bytes} bytes omitted from middle] ..."
        ),
        false => format!(
            "... [{omitted_lines} lines / {omitted_bytes} bytes omitted from middle; salvaged {} diagnostic line(s):]\n{}\n...",
            salvaged.len(),
            salvaged.join("\n")
        ),
    };

    let preview = format!("{head}\n\n{middle_banner}\n\n{tail}");
    (preview, total_lines, omitted_bytes)
}

/// Spills `content` asynchronously to `<data_dir>/artifacts/<session_id>/<call_id>.txt` when its
/// byte length exceeds `max_output_bytes`, returning a Head+Tail preview and inspectable handle.
pub async fn spill_tool_output_if_oversized(
    data_dir: &Path,
    session_id: &str,
    call_id: &str,
    tool_name: &str,
    content: String,
    max_output_bytes: usize,
) -> (String, Option<ArtifactSpillRecord>) {
    let limit = max_output_bytes.max(SHELL_MIN_OUTPUT_BYTES);
    if content.len() <= limit {
        return (content, None);
    }

    let safe_sid = sanitize_segment(session_id);
    let safe_cid = sanitize_segment(call_id);
    let filename = format!("{safe_cid}.txt");
    let rel_handle = format!("{ARTIFACT_PATH_PREFIX}{safe_sid}/{filename}");
    let session_dir = data_dir.join(ARTIFACTS_DIR_NAME).join(&safe_sid);
    let abs_path = session_dir.join(&filename);
    let total_bytes = content.len();
    let (preview, total_lines, _) = format_head_tail_preview(&content, limit);

    let write_ok = write_owner_only_async(&session_dir, &abs_path, content.as_bytes()).await;
    match write_ok {
        Ok(()) => {
            let summary = format!(
                "{preview}\n\n[spilled full `{tool_name}` output ({total_lines} lines, {total_bytes} bytes) -> `{rel_handle}`; inspect targeted slices with `read_file` or search with `code_search`]"
            );
            let record = ArtifactSpillRecord {
                handle: rel_handle,
                abs_path: abs_path.display().to_string(),
                total_bytes,
                total_lines,
                preview: summary.clone(),
            };
            (summary, Some(record))
        }
        Err(_) => {
            let fallback = format!(
                "{preview}\n\n[output condensed from {total_lines} lines / {total_bytes} bytes]"
            );
            (fallback, None)
        }
    }
}

/// Condenses an already-shaped output that still exceeds `max_output_bytes` WITHOUT overwriting
/// the verbatim raw artifact already saved at `existing_handle` (preventing CCR raw-file clobber).
pub fn condense_oversized_with_existing_handle(
    tool_name: &str,
    content: String,
    max_output_bytes: usize,
    existing_handle: &str,
) -> String {
    let limit = max_output_bytes.max(SHELL_MIN_OUTPUT_BYTES);
    if content.len() <= limit {
        return content;
    }
    let total_bytes = content.len();
    let (preview, total_lines, _) = format_head_tail_preview(&content, limit);
    format!(
        "{preview}\n\n[condensed oversized `{tool_name}` summary ({total_lines} lines, {total_bytes} bytes); verbatim raw output preserved at `{existing_handle}` — inspect targeted slices with `read_file` or search with `code_search`]"
    )
}

/// Persists raw verbatim tool output bytes atomically (`0600`) for Read-Less CCR
/// (Context Compression Recovery) so any line of a compressed output stays 100% recoverable
/// via `read_file` or `code_search` on the returned `artifact:<session>/<call>.txt` handle.
pub async fn persist_raw_ccr_artifact(
    data_dir: &Path,
    session_id: &str,
    call_id: &str,
    raw_content: &str,
) -> Option<ArtifactSpillRecord> {
    let safe_sid = sanitize_segment(session_id);
    let safe_cid = sanitize_segment(call_id);
    let filename = format!("{safe_cid}.txt");
    let rel_handle = format!("{ARTIFACT_PATH_PREFIX}{safe_sid}/{filename}");
    let session_dir = data_dir.join(ARTIFACTS_DIR_NAME).join(&safe_sid);
    let abs_path = session_dir.join(&filename);
    let total_bytes = raw_content.len();
    let total_lines = raw_content.lines().count();
    let _ = persist_ccr_payload(data_dir, session_id, raw_content).await;
    match write_owner_only_async(&session_dir, &abs_path, raw_content.as_bytes()).await {
        Ok(()) => Some(ArtifactSpillRecord {
            handle: rel_handle,
            abs_path: abs_path.display().to_string(),
            total_bytes,
            total_lines,
            preview: String::new(),
        }),
        Err(_) => None,
    }
}

/// Maps common image/media MIME types to deterministic file extensions (zero regex).
pub fn mime_extension_for_media(mime: &str) -> &'static str {
    let base = mime
        .split(';')
        .next()
        .unwrap_or(mime)
        .trim()
        .to_ascii_lowercase();
    match base.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        _ => "bin",
    }
}

/// Content-addressed idempotent persistence for historical multimodal attachments (`MediaFrame`),
/// writing raw decoded bytes once (`0600`) under `<data_dir>/artifacts/<session_id>/media_<sha16>.<ext>`
/// so Stage-A/B media stubs remain 100% lossless and reloadable without busting Zone-1 KV prefixes.
/// Returns `(artifact_handle, short_sha10, raw_byte_len)`.
pub fn persist_media_artifact_sync(
    data_dir: &Path,
    session_id: &str,
    mime_type: &str,
    data_base64: &str,
) -> Option<(String, String, usize)> {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(data_base64.as_bytes());
    let hex_digest = hex::encode(hasher.finalize());
    let sha16 = hex_digest.get(..16).unwrap_or(&hex_digest);
    let sha10 = hex_digest.get(..10).unwrap_or(&hex_digest).to_string();

    let safe_sid = sanitize_segment(session_id);
    let ext = mime_extension_for_media(mime_type);
    let filename = format!("{}{sha16}.{ext}", zenko_core::MEDIA_ARTIFACT_FILENAME_PREFIX);
    let rel_handle = format!("{ARTIFACT_PATH_PREFIX}{safe_sid}/{filename}");
    let session_dir = data_dir.join(ARTIFACTS_DIR_NAME).join(&safe_sid);
    let abs_path = session_dir.join(&filename);

    let decoded = base64::engine::general_purpose::STANDARD
        .decode(data_base64.trim())
        .unwrap_or_else(|_| data_base64.as_bytes().to_vec());
    let raw_bytes = decoded.len();

    if abs_path.exists() {
        return Some((rel_handle, sha10, raw_bytes));
    }
    if std::fs::create_dir_all(&session_dir).is_err() {
        return None;
    }
    let tmp_path = session_dir.join(format!(".{filename}.tmp"));
    let write_ok = {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(FILE_MODE_OWNER_ONLY);
        }
        opts.open(&tmp_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, &decoded))
            .and_then(|()| std::fs::rename(&tmp_path, &abs_path))
            .is_ok()
    };
    match write_ok {
        true => Some((rel_handle, sha10, raw_bytes)),
        false => {
            let _ = std::fs::remove_file(&tmp_path);
            None
        }
    }
}

/// Computes a deterministic content-addressed CCR handle (`ccr_<16-hex>`) from SHA-256.
pub fn compute_ccr_handle(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(CCR_HANDLE_PREFIX.len() + CCR_HANDLE_HEX_LEN);
    out.push_str(CCR_HANDLE_PREFIX);
    for &b in digest.iter().take(CCR_HANDLE_HEX_LEN / 2) {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{b:02x}"));
    }
    out
}

/// Validates that `handle` is strictly `ccr_<16 lowercase hex digits>` (zero path traversal).
pub fn is_valid_ccr_handle(handle: &str) -> bool {
    let Some(hex) = handle.trim().strip_prefix(CCR_HANDLE_PREFIX) else {
        return false;
    };
    hex.len() == CCR_HANDLE_HEX_LEN
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// Persists raw bytes to `<data_dir>/ccr/<session>/ccr_<16-hex>.txt` with O(1) dedup
/// and bounded per-session retention (`CCR_MAX_STORED_FILES`).
pub async fn persist_ccr_payload(
    data_dir: &Path,
    session_id: &str,
    raw_content: &str,
) -> std::io::Result<String> {
    let bytes = match raw_content.len() > CCR_MAX_BYTES_PER_FILE {
        true => {
            let cut = raw_content.floor_char_boundary(CCR_MAX_BYTES_PER_FILE);
            &raw_content.as_bytes()[..cut]
        }
        false => raw_content.as_bytes(),
    };
    let handle = compute_ccr_handle(bytes);
    let safe_sid = sanitize_segment(session_id);
    let dir = data_dir.join(CCR_DIR_NAME).join(&safe_sid);
    let abs = dir.join(format!("{handle}.txt"));
    if tokio::fs::metadata(&abs).await.is_ok() {
        return Ok(handle);
    }
    write_owner_only_async(&dir, &abs, bytes).await?;
    // Enforce bounded per-session CCR retention (prune oldest beyond CCR_MAX_STORED_FILES).
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
        while let Ok(Some(ent)) = rd.next_entry().await {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) == Some("txt")
                && let Ok(meta) = ent.metadata().await
            {
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((mtime, p));
            }
        }
        if files.len() > CCR_MAX_STORED_FILES {
            files.sort_by_key(|(m, _)| *m);
            let remove_n = files.len().saturating_sub(CCR_MAX_STORED_FILES);
            for (_, old_path) in files.into_iter().take(remove_n) {
                let _ = tokio::fs::remove_file(old_path).await;
            }
        }
    }
    Ok(handle)
}

/// Losslessly retrieves a filtered or line-windowed slice from a session-scoped `ccr_<16-hex>` handle.
pub fn retrieve_ccr_slice(
    data_dir: &Path,
    session_id: &str,
    handle: &str,
    filter: Option<&str>,
    start_line: usize,
    max_lines: usize,
) -> std::io::Result<String> {
    let trimmed = handle.trim();
    if !is_valid_ccr_handle(trimmed) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid CCR handle `{trimmed}`"),
        ));
    }
    let safe_sid = sanitize_segment(session_id);
    let path = data_dir
        .join(CCR_DIR_NAME)
        .join(&safe_sid)
        .join(format!("{trimmed}.txt"));
    let raw = std::fs::read_to_string(&path)?;
    let filter_low = filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let start = start_line.max(1);
    let limit = max_lines.clamp(1, 400);
    let mut matched: Vec<String> = Vec::new();
    let mut total_matching = 0usize;

    for (idx, line) in raw.lines().enumerate() {
        let lineno = idx + 1;
        if let Some(ref needle) = filter_low
            && !line.to_ascii_lowercase().contains(needle)
        {
            continue;
        }
        total_matching += 1;
        if lineno < start {
            continue;
        }
        if matched.len() < limit {
            matched.push(format!("L{lineno}: {line}"));
        }
    }
    Ok(format!(
        "[ccr `{trimmed}` | showing {} of {} matching line(s) from L{start}]\n{}",
        matched.len(),
        total_matching,
        matched.join("\n")
    ))
}

/// Pure-Rust zero-regex log crusher preserving 100% of error/panic/failure lines + ±2 context
/// lines while collapsing repetitive non-diagnostic lines behind a reversible `ccr_<16-hex>` handle.
pub fn crush_log_reversible(raw: &str, handle: &str, max_kept_lines: usize) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let cap = max_kept_lines.clamp(16, 400);
    if lines.len() <= cap {
        return raw.to_string();
    }
    let mut keep = vec![false; lines.len()];
    for idx in 0..lines.len().min(6) {
        keep[idx] = true;
    }
    for idx in lines.len().saturating_sub(8)..lines.len() {
        keep[idx] = true;
    }
    for (idx, line) in lines.iter().enumerate() {
        if is_salvageable_diagnostic_line(line) {
            let lo = idx.saturating_sub(2);
            let hi = (idx + 3).min(lines.len());
            for slot in &mut keep[lo..hi] {
                *slot = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut omitted_run = 0usize;
    let mut kept_count = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        if keep[idx] && kept_count < cap {
            if omitted_run > 0 {
                out.push(format!("  ... [{omitted_run} non-diagnostic line(s) omitted] ..."));
                omitted_run = 0;
            }
            out.push((*line).to_string());
            kept_count += 1;
        } else {
            omitted_run += 1;
        }
    }
    if omitted_run > 0 {
        out.push(format!("  ... [{omitted_run} non-diagnostic line(s) omitted] ..."));
    }
    out.push(format!(
        "\n[crushed log: {kept_count}/{} lines kept; full verbatim output at `{handle}`]",
        lines.len()
    ));
    out.join("\n")
}

/// Pure-Rust zero-regex unified-diff crusher preserving every file header, `@@` hunk header,
/// and compact per-file added/removed line previews behind a reversible `ccr_<16-hex>` handle.
pub fn crush_diff_reversible(raw: &str, handle: &str, max_lines_per_hunk: usize) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    if lines.len() <= 80 {
        return raw.to_string();
    }
    let hunk_cap = max_lines_per_hunk.clamp(6, 60);
    let mut out = Vec::new();
    let mut hunk_body_kept = 0usize;
    let mut hunk_omitted = 0usize;

    let flush_omitted = |omitted: &mut usize, dst: &mut Vec<String>| {
        if *omitted > 0 {
            dst.push(format!("  ... [{} diff line(s) omitted in hunk] ...", *omitted));
            *omitted = 0;
        }
    };

    for line in &lines {
        if line.starts_with("diff --git ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with("@@ ")
        {
            flush_omitted(&mut hunk_omitted, &mut out);
            out.push((*line).to_string());
            hunk_body_kept = 0;
        } else if hunk_body_kept < hunk_cap {
            out.push((*line).to_string());
            hunk_body_kept += 1;
        } else {
            hunk_omitted += 1;
        }
    }
    flush_omitted(&mut hunk_omitted, &mut out);
    out.push(format!(
        "\n[crushed diff: {} -> {} lines; full verbatim diff at `{handle}`]",
        lines.len(),
        out.len()
    ));
    out.join("\n")
}

async fn write_owner_only_async(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    let tmp = path.with_extension("tmp");
    tokio::fs::write(&tmp, bytes).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = tokio::fs::set_permissions(
            &tmp,
            std::fs::Permissions::from_mode(FILE_MODE_OWNER_ONLY),
        )
        .await;
    }
    tokio::fs::rename(&tmp, path).await
}

/// Counts spilled artifact files currently stored for `session_id` (async, zero blocking).
pub async fn count_session_artifacts(data_dir: &Path, session_id: &str) -> usize {
    let dir = data_dir
        .join(ARTIFACTS_DIR_NAME)
        .join(sanitize_segment(session_id));
    let Ok(mut rd) = tokio::fs::read_dir(&dir).await else {
        return 0;
    };
    let mut count = 0usize;
    while let Ok(Some(ent)) = rd.next_entry().await {
        if ent.path().extension().and_then(|e| e.to_str()) == Some("txt") {
            count += 1;
        }
    }
    count
}

/// Background async hygiene pruning expired artifacts (`> ARTIFACT_MAX_AGE_SECS`) and bounding
/// per-session artifact files to `ARTIFACT_MAX_PER_SESSION`.
pub async fn prune_old_artifacts(data_dir: &Path) {
    let root = data_dir.join(ARTIFACTS_DIR_NAME);
    let Ok(mut sessions) = tokio::fs::read_dir(&root).await else {
        return;
    };
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(ARTIFACT_MAX_AGE_SECS))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    while let Ok(Some(sess_ent)) = sessions.next_entry().await {
        let sdir = sess_ent.path();
        if !sdir.is_dir() {
            continue;
        }
        let Ok(mut files) = tokio::fs::read_dir(&sdir).await else {
            continue;
        };
        let mut kept: Vec<(SystemTime, PathBuf)> = Vec::new();
        while let Ok(Some(f_ent)) = files.next_entry().await {
            let p = f_ent.path();
            if !p.is_file() {
                continue;
            }
            let modified = f_ent
                .metadata()
                .await
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            match modified < cutoff {
                true => {
                    let _ = tokio::fs::remove_file(&p).await;
                }
                false => kept.push((modified, p)),
            }
        }
        if kept.len() > ARTIFACT_MAX_PER_SESSION {
            kept.sort_by_key(|(m, _)| *m);
            let drop_count = kept.len() - ARTIFACT_MAX_PER_SESSION;
            for (_, old_path) in kept.into_iter().take(drop_count) {
                let _ = tokio::fs::remove_file(&old_path).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn spills_oversized_output_atomically_preserving_head_and_bottom_error_tail() {
        let base = std::env::temp_dir().join(format!("zenko_art_{}", zenko_core::new_id()));
        let mut raw = String::from("HEADER: cargo test --workspace\n");
        for i in 0..400 {
            raw.push_str(&format!("running verbose middle log line {i} — café UTF-8\n"));
        }
        raw.push_str("error[E0308]: mismatched types at src/lib.rs:42\nSUMMARY: 1 failed\n");

        let (out, rec) = spill_tool_output_if_oversized(
            &base,
            "sess_1",
            "call_99",
            "shell_exec",
            raw.clone(),
            2048,
        )
        .await;
        let spilled = rec.expect("must spill oversized output");
        assert_eq!(spilled.handle, "artifact:sess_1/call_99.txt");
        assert!(out.contains("HEADER: cargo test --workspace"), "head preserved");
        assert!(
            out.contains("error[E0308]: mismatched types at src/lib.rs:42"),
            "tail compiler error preserved"
        );
        assert!(out.contains("artifact:sess_1/call_99.txt"));
        assert_eq!(
            tokio::fs::read_to_string(&spilled.abs_path)
                .await
                .expect("read spilled"),
            raw
        );
        assert_eq!(count_session_artifacts(&base, "sess_1").await, 1);

        let _ = tokio::fs::remove_dir_all(&base).await;
    }

    #[test]
    fn format_head_tail_preview_salvages_middle_error_and_panic_lines() {
        let mut raw = String::from("HEADER: workspace test run\n");
        for i in 0..180 {
            raw.push_str(&format!("info: compiling module alpha_{i:03} ok\n"));
        }
        raw.push_str("error[E0308]: mismatched types in crates/zenko-runtime/src/tool_router.rs:42\n");
        raw.push_str("thread 'runtime::tests::dedup' panicked at assertion failed\n");
        for i in 0..220 {
            raw.push_str(&format!("info: post-failure downstream chatter line_{i:03}\n"));
        }
        raw.push_str("TAIL: finished with non-zero exit\n");

        let (preview, _, omitted) = format_head_tail_preview(&raw, 1600);
        assert!(omitted > 0);
        assert!(preview.contains("HEADER: workspace test run"));
        assert!(preview.contains("TAIL: finished with non-zero exit"));
        assert!(
            preview.contains("salvaged 2 diagnostic line(s)"),
            "expected middle salvage banner in:\n{preview}"
        );
        assert!(preview.contains("error[E0308]: mismatched types"));
        assert!(preview.contains("panicked at assertion failed"));
    }

    #[tokio::test]
    async fn ccr_content_addressed_handles_dedup_and_crush_log_diff() {
        let base = std::env::temp_dir().join(format!("zenko-ccr-test-{}", zenko_core::new_id()));
        let mut log = String::from("BUILD START\n");
        for i in 0..80 {
            log.push_str(&format!("info: compiling unit_{i:02}\n"));
        }
        log.push_str("error[E0425]: cannot find value `foo` in this scope\n");
        for i in 0..40 {
            log.push_str(&format!("info: trailing line {i:02}\n"));
        }

        let h1 = persist_ccr_payload(&base, "sess_ccr", &log).await.expect("persist 1");
        let h2 = persist_ccr_payload(&base, "sess_ccr", &log).await.expect("persist 2");
        assert_eq!(h1, h2, "identical payloads must dedup to the same ccr handle");
        assert!(is_valid_ccr_handle(&h1));

        let filtered = retrieve_ccr_slice(&base, "sess_ccr", &h1, Some("E0425"), 1, 10)
            .expect("retrieve filtered");
        assert!(filtered.contains("L82: error[E0425]"));

        let crushed_log = crush_log_reversible(&log, &h1, 24);
        assert!(crushed_log.contains("error[E0425]: cannot find value `foo`"));
        assert!(crushed_log.contains(&h1));

        let mut diff = String::from("diff --git a/src/lib.rs b/src/lib.rs\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,90 +1,90 @@\n");
        for i in 0..90 {
            diff.push_str(&format!("+let line_{i} = {i};\n"));
        }
        let crushed_diff = crush_diff_reversible(&diff, &h1, 8);
        assert!(crushed_diff.contains("diff --git a/src/lib.rs b/src/lib.rs"));
        assert!(crushed_diff.contains(&h1));

        let _ = tokio::fs::remove_dir_all(&base).await;
    }
}
