use crate::codex_patch::{CodexPatchFileOp, CodexUpdateHunk, parse_auto_patch};
use crate::jail::{
    atomic_write_jailed, open_jailed_read_file, read_jailed_string_bounded, remove_jailed_file,
    resolve_readable_path_for_session, resolve_workspace_or_hub_path, select_jail_root,
};
use crate::outline::{extract_outline, find_outline_symbol_spans, format_outline_report};
use async_trait::async_trait;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use similar::TextDiff;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    APPLY_PATCH_AMBIGUITY_MAX_LOCS, APPLY_PATCH_MAX_EDITS, APPLY_PATCH_MAX_FILES, ContextRoot,
    ContextTier, DEFAULT_READ_FILE_LINE_WINDOW, DEFAULT_READ_FILE_MAX_BYTES,
    FILE_FRESHNESS_PREVIEW_LINES, FS_MAX_EDIT_FILE_BYTES, FS_MAX_SINGLE_READ_LINE_BYTES,
    FileFreshnessCheck, HASH_EDIT_MAX_HUNKS, HASH_EDIT_NO_AUTO_INDENT_PREFIXES, HASH_EDIT_OPS,
    HASH_EDIT_POST_CONTEXT_LINES, HASH_EDIT_POST_MAX_LINES, HASH_EDIT_RECOVERY_RADIUS, HashEditOp,
    OUTLINE_MAX_ENTRIES, OUTLINE_MAX_FILE_BYTES, PATCH_FILE_ACTIONS, PatchFileAction,
    READ_FILE_CONTEXT_DIET_HINT_MIN_LINES, READ_FILE_MAX_RANGES, READ_FILE_MAX_SYMBOL_QUERIES,
    READ_FILE_MODE_L0, READ_FILE_MODE_L1, READ_FILE_MODE_L2, READ_FILE_MODE_LINES,
    READ_FILE_MODE_OUTLINE, READ_FILE_MODES, READ_FILE_SYMBOL_NOT_FOUND_PREVIEW, ResourceLockKey,
    Result, RiskLevel, SkillsConfig, TOOL_APPLY_PATCH, TOOL_HASH_EDIT, TOOL_LIST_DIR,
    TOOL_READ_FILE, TOOL_WRITE_FILE, Tool, ToolConcurrency, ToolContext, ToolOutput, ToolSet,
    ToolSpec, ZenkoError,
};
use zenko_memory::{
    SnapshotManager, SqliteStore, is_context_uri, parse_context_uri, render_context_tier,
    resolve_context_uri,
};

async fn open_jailed_async(ctx: &ToolContext, abs_path: &Path) -> Result<tokio::fs::File> {
    let root = select_jail_root(
        abs_path,
        &ctx.workspace_dir,
        &ctx.hub_dir,
        Some(&ctx.data_dir),
    )
    .ok_or_else(|| {
        ZenkoError::PolicyDenied(format!(
            "path '{}' is outside all confined roots",
            abs_path.display()
        ))
    })?;
    let target = abs_path.to_path_buf();
    let std_file = tokio::task::spawn_blocking(move || open_jailed_read_file(&root, &target))
        .await
        .map_err(|e| ZenkoError::Tool(format!("confined open join error: {e}")))??;
    Ok(tokio::fs::File::from_std(std_file))
}

pub(crate) async fn read_jailed_string_async(
    ctx: &ToolContext,
    abs_path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<String> {
    let root = select_jail_root(
        abs_path,
        &ctx.workspace_dir,
        &ctx.hub_dir,
        Some(&ctx.data_dir),
    )
    .ok_or_else(|| {
        ZenkoError::PolicyDenied(format!(
            "path '{}' is outside all confined roots",
            abs_path.display()
        ))
    })?;
    let target = abs_path.to_path_buf();
    let lbl = label.to_string();
    tokio::task::spawn_blocking(move || read_jailed_string_bounded(&root, &target, max_bytes, &lbl))
        .await
        .map_err(|e| ZenkoError::Tool(format!("confined read join error: {e}")))?
}

pub(crate) async fn atomic_write_in_ctx(
    ctx: &ToolContext,
    abs_path: &Path,
    content: &str,
) -> Result<()> {
    let root = select_jail_root(abs_path, &ctx.workspace_dir, &ctx.hub_dir, None).ok_or_else(
        || {
            ZenkoError::PolicyDenied(format!(
                "write path '{}' is outside writable workspace and hub roots",
                abs_path.display()
            ))
        },
    )?;
    let target = abs_path.to_path_buf();
    let bytes = content.as_bytes().to_vec();
    tokio::task::spawn_blocking(move || atomic_write_jailed(&root, &target, &bytes))
        .await
        .map_err(|e| ZenkoError::Tool(format!("confined atomic write join error: {e}")))?
}

pub(crate) async fn remove_jailed_in_ctx(ctx: &ToolContext, abs_path: &Path) -> Result<()> {
    let root = select_jail_root(abs_path, &ctx.workspace_dir, &ctx.hub_dir, None).ok_or_else(
        || {
            ZenkoError::PolicyDenied(format!(
                "delete path '{}' is outside writable workspace and hub roots",
                abs_path.display()
            ))
        },
    )?;
    let target = abs_path.to_path_buf();
    tokio::task::spawn_blocking(move || remove_jailed_file(&root, &target))
        .await
        .map_err(|e| ZenkoError::Tool(format!("confined delete join error: {e}")))?
}

/// Computes full-content SHA-256 hex digest used by `FileStateBridge` stale-read detection.
pub(crate) fn content_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn canonical_state_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn record_fresh_file_state(ctx: &ToolContext, path: &Path, content: &str) {
    if let Some(ref bridge) = ctx.file_state {
        let canon = canonical_state_path(path);
        let sha = content_sha256_hex(content.as_bytes());
        bridge.record_file_state(&ctx.session_id, &canon, sha, content.len() as u64);
    }
}

pub(crate) fn forget_fresh_file_state(ctx: &ToolContext, path: &Path) {
    if let Some(ref bridge) = ctx.file_state {
        let canon = canonical_state_path(path);
        bridge.forget_file_state(&ctx.session_id, &canon);
    }
}

fn format_fresh_head_preview(content: &str) -> String {
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return "(file is empty)".into();
    }
    let mut out = String::new();
    for (idx, line) in lines.iter().take(FILE_FRESHNESS_PREVIEW_LINES).enumerate() {
        let ln = idx + 1;
        let h = line_hash(line);
        out.push_str(&format!("{ln}:{h}| {line}\n"));
    }
    if lines.len() > FILE_FRESHNESS_PREVIEW_LINES {
        out.push_str(&format!(
            "... (+{} more lines; inspect with `read_file`)\n",
            lines.len() - FILE_FRESHNESS_PREVIEW_LINES
        ));
    }
    out
}

pub(crate) fn check_existing_file_freshness(
    ctx: &ToolContext,
    req_path: &str,
    abs_path: &Path,
    current_content: &str,
    allow_unread_existing: bool,
) -> std::result::Result<(), String> {
    let Some(ref bridge) = ctx.file_state else {
        return Ok(());
    };
    let canon = canonical_state_path(abs_path);
    let current_sha = content_sha256_hex(current_content.as_bytes());
    match bridge.check_file_freshness(&ctx.session_id, &canon, &current_sha) {
        FileFreshnessCheck::Fresh => Ok(()),
        FileFreshnessCheck::UnreadExisting => match allow_unread_existing {
            true => Ok(()),
            false => {
                let total_lines = current_content.lines().count();
                let preview = format_fresh_head_preview(current_content);
                Err(format!(
                    "Refused to overwrite existing unread file `{req_path}` (stale-read guard). Read it with `read_file` first, edit surgically with `hash_edit`/`apply_patch`, or pass `overwrite: true` to replace it intentionally.\nCurrent file preview ({total_lines} lines):\n{preview}"
                ))
            }
        },
        FileFreshnessCheck::ExternallyModified {
            recorded_sha256,
            current_sha256,
        } => {
            let total_lines = current_content.lines().count();
            let preview = format_fresh_head_preview(current_content);
            let old_short = &recorded_sha256[..recorded_sha256.len().min(10)];
            let new_short = &current_sha256[..current_sha256.len().min(10)];
            Err(format!(
                "File `{req_path}` changed externally on disk since you last read it (sha256 `{old_short}..` -> `{new_short}..`). Re-read with `read_file` before mutating so external edits are not clobbered.\nCurrent file preview ({total_lines} lines):\n{preview}"
            ))
        }
    }
}

/// Deterministic 3-hex-char content hash for Oh My Pi / Oh My OpenCode hash-anchored edits.
pub fn line_hash(line: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(line.trim_end_matches('\r').as_bytes());
    let digest = hasher.finalize();
    format!("{:02x}{:x}", digest[0], digest[1] >> 4)
}

pub fn unified_diff(path: &str, old: &str, new: &str) -> String {
    TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string()
}

fn detect_line_ending(text: &str) -> &'static str {
    match text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    }
}

/// Deterministic canonical resource-lock key for file mutation tools.
/// Disjoint relative workspace files receive distinct `ToolConcurrency::Keyed(...)` keys so
/// independent edits execute concurrently while same-file edits serialize strictly.
/// Absolute, tilde, `hub:`, or parent-traversal (`..`) paths fall back conservatively to `Global`
/// so relative vs absolute references to the same file can never race.
fn file_lock_key(args: &Value) -> ToolConcurrency {
    let Some(raw) = args.get("path").and_then(Value::as_str).map(str::trim) else {
        return ToolConcurrency::Global;
    };
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.starts_with('~')
        || raw.contains(':')
    {
        return ToolConcurrency::Global;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => return ToolConcurrency::Global,
            other => parts.push(other),
        }
    }
    match parts.is_empty() {
        true => ToolConcurrency::Global,
        false => ToolConcurrency::Keyed(ResourceLockKey::File(parts.join("/"))),
    }
}

/// Formats a compact fresh `line:hash| text` recovery window around `target_line` (1-based)
/// so hash-mismatch errors give the LLM exact current anchors without an extra `read_file` turn.
fn format_hash_recovery_window(lines: &[String], target_line: usize) -> String {
    if lines.is_empty() {
        return "(file is empty)".into();
    }
    let clamped = target_line.clamp(1, lines.len());
    let lo = clamped.saturating_sub(HASH_EDIT_RECOVERY_RADIUS).max(1);
    let hi = clamped
        .saturating_add(HASH_EDIT_RECOVERY_RADIUS)
        .min(lines.len());
    let mut out = String::new();
    for line_no in lo..=hi {
        let text = &lines[line_no - 1];
        let h = line_hash(text);
        let marker = match line_no == clamped {
            true => ">>",
            false => "  ",
        };
        out.push_str(&format!("{marker} {line_no}:{h}| {text}\n"));
    }
    out
}

// ─── read_file (Hash-Anchored Lines, Multi-Range Slices, Structural Outline & zenko://) ──

#[derive(Clone, Default)]
pub struct ContextFsHandle {
    store: Option<SqliteStore>,
    skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
}

impl ContextFsHandle {
    pub fn new(store: SqliteStore, skills_cfg: Option<Arc<RwLock<SkillsConfig>>>) -> Self {
        Self {
            store: Some(store),
            skills_cfg,
        }
    }

    fn skills_config_snapshot(&self) -> SkillsConfig {
        self.skills_cfg
            .as_ref()
            .and_then(|lock| lock.read().ok().map(|g| g.clone()))
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub struct ReadFileTool {
    context: ContextFsHandle,
    viewed_skills: Option<crate::context_tools::ViewedSkillsTracker>,
}

impl ReadFileTool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_context_fs(
        store: SqliteStore,
        skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
    ) -> Self {
        Self {
            context: ContextFsHandle::new(store, skills_cfg),
            viewed_skills: None,
        }
    }

    pub fn with_viewed_tracker(
        mut self,
        tracker: crate::context_tools::ViewedSkillsTracker,
    ) -> Self {
        self.viewed_skills = Some(tracker);
        self
    }
}

#[derive(Debug, Clone, Copy)]
struct LineRange {
    start: usize,
    end: usize,
}

fn parse_read_ranges(args: &Value) -> Result<Vec<LineRange>> {
    if let Some(arr) = args.get("ranges").and_then(Value::as_array) {
        if arr.is_empty() {
            return Err(ZenkoError::Tool(
                "`ranges` must contain at least one `{start_line, end_line}` object".into(),
            ));
        }
        if arr.len() > READ_FILE_MAX_RANGES {
            return Err(ZenkoError::Tool(format!(
                "`ranges` exceeds max {READ_FILE_MAX_RANGES} slices per call"
            )));
        }
        let mut parsed = Vec::with_capacity(arr.len());
        for (idx, item) in arr.iter().enumerate() {
            let start = item
                .get("start_line")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    ZenkoError::Tool(format!("ranges[{idx}] missing integer `start_line`"))
                })?
                .max(1) as usize;
            let end = item
                .get("end_line")
                .and_then(Value::as_u64)
                .map(|v| (v as usize).max(start))
                .unwrap_or(start.saturating_add(DEFAULT_READ_FILE_LINE_WINDOW));
            parsed.push(LineRange { start, end });
        }
        parsed.sort_by_key(|r| (r.start, r.end));
        // Coalesce overlapping or directly adjacent windows cleanly.
        let mut merged: Vec<LineRange> = Vec::with_capacity(parsed.len());
        for r in parsed {
            match merged.last_mut() {
                Some(prev) if r.start <= prev.end.saturating_add(1) => {
                    prev.end = prev.end.max(r.end);
                }
                _ => merged.push(r),
            }
        }
        return Ok(merged);
    }

    let start = args
        .get("start_line")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as usize;
    let end = args
        .get("end_line")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).max(start))
        .unwrap_or(start.saturating_add(DEFAULT_READ_FILE_LINE_WINDOW));
    Ok(vec![LineRange { start, end }])
}

fn parse_requested_symbols(args: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(single) = args.get("symbol").and_then(Value::as_str) {
        let s = single.trim();
        if !s.is_empty() {
            out.push(s.to_string());
        }
    }
    if let Some(arr) = args.get("symbols").and_then(Value::as_array) {
        for item in arr {
            if out.len() >= READ_FILE_MAX_SYMBOL_QUERIES {
                break;
            }
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                && !out.iter().any(|existing| existing == s)
            {
                out.push(s.to_string());
            }
        }
    }
    out
}

enum ReadFileRequestMode {
    Outline,
    Symbols(Vec<String>),
    ContextTier(ContextTier),
    Lines,
}

fn classify_read_file_mode(args: &Value) -> ReadFileRequestMode {
    let raw_mode = args
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or(READ_FILE_MODE_LINES)
        .trim()
        .to_ascii_lowercase();
    match raw_mode.as_str() {
        READ_FILE_MODE_OUTLINE => ReadFileRequestMode::Outline,
        READ_FILE_MODE_L0 => ReadFileRequestMode::ContextTier(ContextTier::L0),
        READ_FILE_MODE_L1 => ReadFileRequestMode::ContextTier(ContextTier::L1),
        READ_FILE_MODE_L2 => ReadFileRequestMode::Lines,
        _ => {
            let symbols = parse_requested_symbols(args);
            match symbols.is_empty() {
                false => ReadFileRequestMode::Symbols(symbols),
                true => ReadFileRequestMode::Lines,
            }
        }
    }
}

#[async_trait]
impl Tool for ReadFileTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_READ_FILE.into(),
            description: "Read workspace, `hub:`, `artifact:`, or `zenko://` context URI (`lines`, `outline`, `symbol`/`symbols`, `ranges`, or `l0`/`l1`/`l2`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Workspace, `hub:`, `artifact:`, or `zenko://...` path." },
                    "mode": { "type": "string", "enum": READ_FILE_MODES },
                    "symbol": { "type": "string", "description": "Single symbol name." },
                    "symbols": { "type": "array", "items": { "type": "string" } },
                    "start_line": { "type": "integer" },
                    "end_line": { "type": "integer" },
                    "ranges": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "start_line": { "type": "integer" },
                                "end_line": { "type": "integer" }
                            },
                            "required": ["start_line"]
                        }
                    },
                    "max_symbols": { "type": "integer" },
                    "raw": { "type": "boolean" },
                    "extract_document": { "type": "boolean" }
                },
                "required": ["path"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let req_path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `path`".into()))?;

        if is_context_uri(req_path) {
            let Some(ref store) = self.context.store else {
                return Err(ZenkoError::Tool(
                    "`zenko://` context URIs require an active memory store".into(),
                ));
            };
            let explicit_tier = args
                .get("mode")
                .and_then(Value::as_str)
                .and_then(ContextTier::parse);
            let mgr = SnapshotManager::new(&ctx.data_dir, &ctx.workspace_dir).with_hub_dir(&ctx.hub_dir);
            let cfg = self.context.skills_config_snapshot();
            let initial_tier = explicit_tier.unwrap_or(ContextTier::L2);
            let mut node = resolve_context_uri(store, &mgr, &cfg, req_path, initial_tier)?;
            if explicit_tier.is_none() && node.is_dir {
                node = resolve_context_uri(store, &mgr, &cfg, req_path, ContextTier::L1)?;
            }
            let rendered = format!(
                "URI: {}\nTier: {} (~{} tok)\n\n{}",
                node.uri,
                node.tier.as_str(),
                node.token_estimate,
                node.body
            );
            let mut out = ToolOutput::ok(rendered);
            let mut meta = serde_json::to_value(&node).ok();
            // Only count non-directory L1/L2 skill reads as full skill loads (never L0 peeks),
            // satisfying Hermes read-before-write and propagating `skill_allowed_tools` cleanly.
            if node.root == Some(ContextRoot::Skills)
                && !node.is_dir
                && node.tier != ContextTier::L0
                && let Ok((_, sub)) = parse_context_uri(&node.uri)
                && let Some(slug) = sub.split('/').next().map(str::trim).filter(|s| !s.is_empty())
                && let Ok((skill, _)) = mgr.read_skill_with_config(slug, None, &cfg)
                && let Some(obj) = meta.as_mut().and_then(Value::as_object_mut)
            {
                crate::context_tools::mark_session_skill_viewed(
                    &self.viewed_skills,
                    &ctx.session_id,
                    &skill.slug,
                );
                obj.insert("skill_slug".into(), Value::String(skill.slug));
                obj.insert(
                    "context_mode".into(),
                    Value::String(skill.context_mode.as_str().into()),
                );
                if !skill.allowed_tools.is_empty() {
                    obj.insert("skill_allowed_tools".into(), json!(skill.allowed_tools));
                }
            }
            out.metadata = meta;
            return Ok(out);
        }

        let path = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            req_path,
            true,
        )?;

        if tokio::fs::metadata(&path)
            .await
            .map(|m| m.is_dir())
            .unwrap_or(false)
        {
            let mut entries: Vec<(bool, String)> = Vec::new();
            let mut rd = tokio::fs::read_dir(&path)
                .await
                .map_err(|e| ZenkoError::Tool(format!("cannot list directory '{req_path}': {e}")))?;
            while let Some(entry) = rd
                .next_entry()
                .await
                .map_err(|e| ZenkoError::Tool(format!("cannot read directory '{req_path}': {e}")))?
            {
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry
                    .file_type()
                    .await
                    .map(|ft| ft.is_dir())
                    .unwrap_or(false);
                entries.push((is_dir, name));
            }
            entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let total = entries.len();
            let shown = total.min(zenko_core::READ_FILE_DIR_FALLBACK_MAX_ENTRIES);
            let mut body = format!(
                "[Directory: {req_path} ({total} entries) — pass a specific file path to `read_file` to inspect contents]\n"
            );
            for (is_dir, name) in entries.into_iter().take(shown) {
                let kind = match is_dir {
                    true => "dir ",
                    false => "file",
                };
                body.push_str(&format!("{kind}  {name}\n"));
            }
            if total > shown {
                body.push_str(&format!("... (+{} more entries)\n", total - shown));
            }
            let mut out = ToolOutput::ok(body);
            out.metadata = Some(json!({
                "mode": "directory_fallback",
                "path": req_path,
                "entries": total,
            }));
            return Ok(out);
        }

        let raw_bypass = args.get("raw").and_then(Value::as_bool).unwrap_or(false);
        let explicit_doc_extract = args
            .get("extract_document")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !raw_bypass
            && (explicit_doc_extract || crate::doc_extract::should_auto_extract_in_read_file(&path))
        {
            let file = open_jailed_async(ctx, &path).await?;
            let meta_len = file.metadata().await?.len();
            if meta_len <= zenko_core::DOC_EXTRACT_MAX_FILE_BYTES {
                use tokio::io::AsyncReadExt;
                let mut bytes = Vec::with_capacity((meta_len as usize).min(256 * 1024));
                let mut limited = file.take(zenko_core::DOC_EXTRACT_MAX_FILE_BYTES + 1);
                limited.read_to_end(&mut bytes).await?;
                if let Some(doc) = crate::doc_extract::try_extract_local_document(
                    &path,
                    &bytes,
                    zenko_core::DOC_EXTRACT_MAX_OUTPUT_CHARS,
                )? {
                    let mut out = ToolOutput::ok(format!(
                        "Document: {req_path} [{}] ({} bytes{})\n\n{}",
                        doc.format_label,
                        doc.bytes_read,
                        match doc.truncated {
                            true => ", truncated",
                            false => "",
                        },
                        doc.markdown
                    ));
                    out.metadata = Some(json!({
                        "mode": "document_extract",
                        "format": doc.format_label,
                        "bytes": doc.bytes_read,
                        "truncated": doc.truncated,
                    }));
                    return Ok(out);
                }
            }
        }

        // Prevent raw binary/image byte dumps from polluting LLM context; attach raster images
        // cleanly via `image_path` metadata and summarize other binary assets deterministically.
        if !raw_bypass {
            use tokio::io::AsyncReadExt;
            let file = open_jailed_async(ctx, &path).await?;
            let meta_len = file.metadata().await?.len();
            let mut probe = Vec::with_capacity((meta_len as usize).min(4096));
            let mut limited = file.take(4096);
            limited.read_to_end(&mut probe).await?;
            if let Some((is_image, format_label, dims)) = sniff_binary_or_image_probe(&probe, &path)
            {
                let dim_str = match dims {
                    Some((w, h)) => format!(", {w}x{h}"),
                    None => String::new(),
                };
                if is_image {
                    let abs_str = path.display().to_string();
                    let mut out = ToolOutput::ok(format!(
                        "Image file: {req_path} [{format_label}{dim_str}, {meta_len} bytes] — attached for visual inspection."
                    ));
                    out.metadata = Some(json!({
                        "mode": "image_attachment",
                        "format": format_label,
                        "bytes": meta_len,
                        "vision_attached": true,
                        "preview_image_path": abs_str,
                        "image_path": abs_str,
                    }));
                    return Ok(out);
                }
                let mut out = ToolOutput::ok(format!(
                    "Binary file: {req_path} [{format_label}, {meta_len} bytes] — skipped raw text dump to avoid garbled binary output (pass `raw: true` only if raw lossy bytes are explicitly needed)."
                ));
                out.metadata = Some(json!({
                    "mode": "binary_summary",
                    "format": format_label,
                    "bytes": meta_len,
                }));
                return Ok(out);
            }
        }

        match classify_read_file_mode(&args) {
            ReadFileRequestMode::ContextTier(tier) => {
                let raw = read_jailed_string_async(ctx, &path, OUTLINE_MAX_FILE_BYTES, req_path)
                    .await?;
                let title = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(req_path);
                let rendered = render_context_tier(title, &raw, tier, &[], &[]);
                let mut out = ToolOutput::ok(format!(
                    "File: {req_path} [tier={}]\n\n{rendered}",
                    tier.as_str()
                ));
                out.metadata = Some(json!({
                    "mode": tier.as_str(),
                    "path": req_path,
                    "bytes": raw.len(),
                }));
                return Ok(out);
            }
            ReadFileRequestMode::Outline => {
                let max_symbols = args
                    .get("max_symbols")
                    .and_then(Value::as_u64)
                    .unwrap_or(OUTLINE_MAX_ENTRIES as u64)
                    .clamp(1, OUTLINE_MAX_ENTRIES as u64) as usize;
                let raw = read_jailed_string_async(ctx, &path, OUTLINE_MAX_FILE_BYTES, req_path)
                    .await?;
                let report = extract_outline(&path, &raw, max_symbols);
                let rendered = format_outline_report(req_path, &report);
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(json!({
                    "mode": READ_FILE_MODE_OUTLINE,
                    "total_lines": report.total_lines,
                    "symbols": report.entries.len(),
                    "truncated": report.truncated,
                }));
                return Ok(out);
            }
            ReadFileRequestMode::Symbols(requested_symbols) => {
                let raw = read_jailed_string_async(ctx, &path, OUTLINE_MAX_FILE_BYTES, req_path)
                    .await?;
                record_fresh_file_state(ctx, &path, &raw);
                let report = extract_outline(&path, &raw, OUTLINE_MAX_ENTRIES);
                let hits = find_outline_symbol_spans(&report, &requested_symbols);
                if hits.is_empty() {
                    let preview: Vec<String> = report
                        .entries
                        .iter()
                        .take(READ_FILE_SYMBOL_NOT_FOUND_PREVIEW)
                        .map(|e| {
                            format!(
                                "  {}:{}| [{}] {} (L{}..L{})",
                                e.line, e.hash, e.kind, e.signature, e.line, e.end_line
                            )
                        })
                        .collect();
                    let avail = match preview.is_empty() {
                        true => "No structural symbols detected in this file; read explicit `start_line`/`end_line` windows.".to_string(),
                        false => format!(
                            "Available symbols ({} total, showing up to {}):\n{}",
                            report.entries.len(),
                            preview.len(),
                            preview.join("\n")
                        ),
                    };
                    return Ok(ToolOutput::ok(format!(
                        "Symbol(s) [{}] not found in `{req_path}` ({} lines).\n{avail}",
                        requested_symbols.join(", "),
                        report.total_lines
                    )));
                }
                let lines: Vec<&str> = raw.lines().collect();
                let mut out = format!(
                    "File: {req_path} ({} matched symbol(s), total {} lines)\n",
                    hits.len(),
                    lines.len()
                );
                for entry in &hits {
                    let start = entry.line.max(1);
                    let end = entry.end_line.max(start).min(lines.len());
                    out.push_str(&format!(
                        "\n--- [{}] {} (lines {start}..={end}) ---\n",
                        entry.kind, entry.signature
                    ));
                    for ln in start..=end {
                        let text = lines[ln - 1];
                        let h = line_hash(text);
                        out.push_str(&format!("{ln}:{h}| {text}\n"));
                    }
                }
                let mut res = ToolOutput::ok(out);
                res.metadata = Some(json!({
                    "mode": "symbol",
                    "matched_symbols": hits.len(),
                    "total_lines": lines.len(),
                }));
                return Ok(res);
            }
            ReadFileRequestMode::Lines => {}
        }

        let was_explicit_window = args.get("start_line").is_some()
            || args.get("end_line").is_some()
            || args.get("ranges").is_some();
        let ranges = parse_read_ranges(&args)?;
        let max_requested_end = ranges.iter().map(|r| r.end).max().unwrap_or(1);

        // Stream line-by-line via kernel-confined `openat(O_NOFOLLOW)` handle with strict RAM bounds.
        let file = open_jailed_async(ctx, &path).await?;
        let file_bytes = file.metadata().await?.len();
        let mut reader = BufReader::with_capacity(16 * 1024, file);
        let mut raw_line = Vec::with_capacity(512);
        let mut line_no = 0usize;
        let mut captured_per_range: Vec<Vec<String>> = vec![Vec::new(); ranges.len()];
        let mut out_bytes = 0usize;
        let mut hit_byte_budget = false;
        let byte_budget = ctx
            .max_output_bytes
            .saturating_mul(16)
            .clamp(64 * 1024, 512 * 1024);
        let stop_early = file_bytes > DEFAULT_READ_FILE_MAX_BYTES;
        let track_hash = ctx.file_state.is_some() && !stop_early;
        let mut full_hasher = track_hash.then(Sha256::new);
        let mut active_range_idx = 0usize;

        loop {
            raw_line.clear();
            let mut truncated_line = false;
            let n = {
                use tokio::io::AsyncReadExt;
                let mut limited = (&mut reader).take(FS_MAX_SINGLE_READ_LINE_BYTES as u64);
                limited.read_until(b'\n', &mut raw_line).await?
            };
            if n == 0 {
                break;
            }
            if let Some(ref mut hasher) = full_hasher {
                hasher.update(&raw_line);
            }
            if !raw_line.ends_with(b"\n") && n == FS_MAX_SINGLE_READ_LINE_BYTES {
                truncated_line = true;
                loop {
                    let buf = reader.fill_buf().await?;
                    if buf.is_empty() {
                        break;
                    }
                    if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                        if let Some(ref mut hasher) = full_hasher {
                            hasher.update(&buf[..=pos]);
                        }
                        reader.consume(pos + 1);
                        break;
                    }
                    let len = buf.len();
                    if let Some(ref mut hasher) = full_hasher {
                        hasher.update(buf);
                    }
                    reader.consume(len);
                }
            }
            line_no += 1;

            while active_range_idx < ranges.len() && line_no > ranges[active_range_idx].end {
                active_range_idx += 1;
            }
            if let Some(cur) = ranges.get(active_range_idx)
                && line_no >= cur.start
                && line_no <= cur.end
            {
                match out_bytes < byte_budget {
                    true => {
                        let line_str = String::from_utf8_lossy(&raw_line);
                        let clean = line_str.trim_end_matches(['\r', '\n']);
                        let h = line_hash(clean);
                        let suffix = match truncated_line {
                            true => " ...[line truncated]",
                            false => "",
                        };
                        let formatted = format!("{line_no}:{h}| {clean}{suffix}\n");
                        out_bytes += formatted.len();
                        captured_per_range[active_range_idx].push(formatted);
                    }
                    false => {
                        hit_byte_budget = true;
                    }
                }
            }
            if stop_early && line_no >= max_requested_end {
                break;
            }
        }

        if let (Some(bridge), Some(hasher)) = (ctx.file_state.as_ref(), full_hasher) {
            let digest = hasher.finalize();
            let mut sha = String::with_capacity(64);
            for b in digest {
                use std::fmt::Write as _;
                let _ = write!(&mut sha, "{b:02x}");
            }
            let canon = canonical_state_path(&path);
            bridge.record_file_state(&ctx.session_id, &canon, sha, file_bytes);
        }

        let total_captured: usize = captured_per_range.iter().map(Vec::len).sum();
        if total_captured == 0 && line_no > 0 {
            let first_start = ranges.first().map(|r| r.start).unwrap_or(1);
            return Ok(ToolOutput::ok(format!(
                "File '{}' has {line_no} lines (requested start_line={first_start}).",
                req_path
            )));
        }

        let total_label = match stop_early {
            true => format!("{line_no}+ ({} KB file, streamed)", file_bytes / 1024),
            false => format!("{line_no}"),
        };

        if ranges.len() == 1 {
            let r = ranges[0];
            let rows = &captured_per_range[0];
            let end_shown = r
                .start
                .saturating_add(rows.len().saturating_sub(1))
                .min(line_no);
            let budget_note = match hit_byte_budget {
                true => " [byte budget reached; narrow range to read further]",
                false => "",
            };
            let mut out = format!(
                "File: {req_path} (lines {}..={end_shown} of {total_label}){budget_note}\n",
                r.start
            );
            for row in rows {
                out.push_str(row);
            }
            if !was_explicit_window
                && line_no >= READ_FILE_CONTEXT_DIET_HINT_MIN_LINES
                && end_shown < line_no
            {
                out.push_str(&format!(
                    "\n[context-diet: {total_label} lines total — use `mode=\"outline\"`, `symbol=\"<name>\"`, or `ranges=[...]` instead of paginating full files]\n"
                ));
            }
            return Ok(ToolOutput::ok(out));
        }

        let mut out = format!(
            "File: {req_path} ({} slices, total {total_label} lines)\n",
            ranges.len()
        );
        for (r, rows) in ranges.iter().zip(captured_per_range.iter()) {
            if rows.is_empty() {
                let reason = match (r.start > line_no, hit_byte_budget) {
                    (true, _) => format!("past EOF; file has {line_no} lines"),
                    (false, true) => "omitted: read byte budget reached; request this range separately".to_string(),
                    (false, false) => "empty".to_string(),
                };
                out.push_str(&format!("\n--- lines {}..={} ({reason}) ---\n", r.start, r.end));
                continue;
            }
            let end_shown = r
                .start
                .saturating_add(rows.len().saturating_sub(1))
                .min(line_no);
            out.push_str(&format!("\n--- lines {}..={end_shown} ---\n", r.start));
            for row in rows {
                out.push_str(row);
            }
        }
        Ok(ToolOutput::ok(out))
    }
}

// ─── hash_edit (Multi-Hunk Atomic Hashline Edits + Fine-Grained Ops + Recovery) ──

#[derive(Debug, Clone)]
struct HashEditHunk {
    op: HashEditOp,
    start_line: usize,
    start_hash: String,
    end_line: usize,
    end_hash: String,
    replacement: String,
}

fn hash_edit_op_order(op: HashEditOp) -> u8 {
    match op {
        HashEditOp::InsertBefore => 0,
        HashEditOp::Replace | HashEditOp::Delete => 1,
        HashEditOp::InsertAfter => 2,
    }
}

fn hash_hunks_conflict(prev: &HashEditHunk, cur: &HashEditHunk) -> bool {
    match (prev.op, cur.op) {
        (HashEditOp::InsertBefore, HashEditOp::InsertBefore)
        | (HashEditOp::InsertAfter, HashEditOp::InsertAfter) => prev.start_line == cur.start_line,
        (HashEditOp::InsertBefore, HashEditOp::InsertAfter) => false,
        (HashEditOp::InsertAfter, HashEditOp::InsertBefore) => prev.start_line == cur.start_line,
        (HashEditOp::Replace | HashEditOp::Delete, HashEditOp::Replace | HashEditOp::Delete) => {
            cur.start_line <= prev.end_line
        }
        (
            HashEditOp::InsertBefore | HashEditOp::InsertAfter,
            HashEditOp::Replace | HashEditOp::Delete,
        ) => prev.start_line >= cur.start_line && prev.start_line <= cur.end_line,
        (
            HashEditOp::Replace | HashEditOp::Delete,
            HashEditOp::InsertBefore | HashEditOp::InsertAfter,
        ) => cur.start_line >= prev.start_line && cur.start_line <= prev.end_line,
    }
}

fn parse_hash_edit_hunks(args: &Value) -> Result<Vec<HashEditHunk>> {
    if let Some(arr) = args.get("edits").and_then(Value::as_array) {
        if arr.is_empty() {
            return Err(ZenkoError::Tool(
                "`edits` must contain at least one hash-anchored edit hunk".into(),
            ));
        }
        if arr.len() > HASH_EDIT_MAX_HUNKS {
            return Err(ZenkoError::Tool(format!(
                "`edits` exceeds maximum {HASH_EDIT_MAX_HUNKS} hunks per call"
            )));
        }
        let mut hunks = Vec::with_capacity(arr.len());
        for (idx, item) in arr.iter().enumerate() {
            hunks.push(parse_single_hash_hunk(item, Some(idx))?);
        }
        return Ok(hunks);
    }
    Ok(vec![parse_single_hash_hunk(args, None)?])
}

/// Deterministically normalizes pasted `read_file` line anchors (e.g. `"12:a3f|"`, `"12:a3f"`,
/// `"#a3f"`, `"a3f|"`) down to the clean lowercase 3-char line hash so LLMs/SLMs never trip on
/// copied prefix/delimiter characters.
fn normalize_hash_anchor(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('|').trim();
    let without_line = match trimmed.rsplit_once(':') {
        Some((prefix, suffix))
            if !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_digit()) =>
        {
            suffix.trim()
        }
        _ => trimmed,
    };
    without_line
        .trim_start_matches('#')
        .trim_end_matches('|')
        .trim()
        .to_ascii_lowercase()
}

fn parse_single_hash_hunk(obj: &Value, idx: Option<usize>) -> Result<HashEditHunk> {
    let prefix = match idx {
        Some(i) => format!("edits[{i}]."),
        None => String::new(),
    };
    let op = match obj.get("op").and_then(Value::as_str) {
        Some(raw) => HashEditOp::parse(raw).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "invalid `{prefix}op` `{raw}`. Valid ops: {}.",
                HASH_EDIT_OPS.join(", ")
            ))
        })?,
        None => HashEditOp::Replace,
    };
    let start_line = obj
        .get("start_line")
        .and_then(Value::as_u64)
        .ok_or_else(|| ZenkoError::Tool(format!("missing `{prefix}start_line`")))?
        as usize;
    let end_line = obj
        .get("end_line")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(start_line);
    if matches!(op, HashEditOp::InsertAfter | HashEditOp::InsertBefore) && end_line != start_line {
        return Err(ZenkoError::Tool(format!(
            "`{prefix}op` `{}` anchors on a single line (`start_line`={start_line}, omit `end_line` or set equal to `start_line`)",
            op.as_str()
        )));
    }
    let start_hash = obj
        .get("start_hash")
        .and_then(Value::as_str)
        .map(normalize_hash_anchor)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ZenkoError::Tool(format!("missing `{prefix}start_hash`")))?;
    let end_hash = obj
        .get("end_hash")
        .and_then(Value::as_str)
        .map(normalize_hash_anchor)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| match end_line == start_line {
            true => start_hash.clone(),
            false => String::new(),
        });
    if end_hash.is_empty() {
        return Err(ZenkoError::Tool(format!("missing `{prefix}end_hash`")));
    }
    let replacement = match op {
        HashEditOp::Delete => obj
            .get("replacement")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        HashEditOp::Replace | HashEditOp::InsertAfter | HashEditOp::InsertBefore => obj
            .get("replacement")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool(format!("missing `{prefix}replacement`")))?
            .to_string(),
    };
    Ok(HashEditHunk {
        op,
        start_line,
        start_hash,
        end_line,
        end_hash,
        replacement,
    })
}

fn leading_whitespace(line: &str) -> &str {
    let idx = line
        .bytes()
        .position(|b| b != b' ' && b != b'\t')
        .unwrap_or(line.len());
    &line[..idx]
}

/// Preserves the anchor line's base indentation when a model submits a column-0 replacement
/// (`min_indent == 0`) for an indented anchor in `hash_edit`, while leaving any explicitly
/// indented snippet (`min_indent > 0`) and explicit closing delimiters/macros untouched.
fn preserve_hash_edit_indent(
    hunk: &HashEditHunk,
    file_lines: &[String],
    mut replacement_lines: Vec<String>,
) -> (Vec<String>, bool) {
    if matches!(hunk.op, HashEditOp::Delete) || replacement_lines.is_empty() {
        return (replacement_lines, false);
    }
    let anchor_line = match hunk.op {
        HashEditOp::Replace => file_lines[(hunk.start_line - 1)..hunk.end_line]
            .iter()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(&file_lines[hunk.start_line - 1]),
        HashEditOp::InsertBefore | HashEditOp::InsertAfter => &file_lines[hunk.start_line - 1],
        HashEditOp::Delete => return (replacement_lines, false),
    };
    let anchor_indent = leading_whitespace(anchor_line);
    if anchor_indent.is_empty() {
        return (replacement_lines, false);
    }
    let Some(first_non_empty) = replacement_lines.iter().find(|l| !l.trim().is_empty()) else {
        return (replacement_lines, false);
    };
    let min_indent = replacement_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| leading_whitespace(l).len())
        .min()
        .unwrap_or(0);
    if min_indent > 0 {
        return (replacement_lines, false);
    }
    let trimmed_first = first_non_empty.trim_start();
    if HASH_EDIT_NO_AUTO_INDENT_PREFIXES
        .iter()
        .any(|prefix| trimmed_first.starts_with(prefix))
    {
        return (replacement_lines, false);
    }
    for line in &mut replacement_lines {
        if !line.trim().is_empty() {
            line.insert_str(0, anchor_indent);
        }
    }
    (replacement_lines, true)
}

fn format_hash_post_edit_windows(lines: &[String], post_ranges: &[(usize, usize)]) -> String {
    if lines.is_empty() || post_ranges.is_empty() {
        return String::new();
    }
    let mut windows: Vec<(usize, usize)> = Vec::with_capacity(post_ranges.len());
    for &(s, e) in post_ranges {
        let lo = s.saturating_sub(HASH_EDIT_POST_CONTEXT_LINES).max(1);
        let hi = e
            .saturating_add(HASH_EDIT_POST_CONTEXT_LINES)
            .clamp(lo, lines.len());
        if let Some(last) = windows.last_mut()
            && lo <= last.1.saturating_add(1)
        {
            last.1 = last.1.max(hi);
        } else {
            windows.push((lo, hi));
        }
    }
    let mut out = String::new();
    let mut emitted = 0usize;
    for (w_idx, (lo, hi)) in windows.into_iter().enumerate() {
        if w_idx > 0 && emitted < HASH_EDIT_POST_MAX_LINES {
            out.push_str("...\n");
        }
        for line_no in lo..=hi {
            if emitted >= HASH_EDIT_POST_MAX_LINES {
                out.push_str("... (more edited lines omitted)\n");
                return out;
            }
            let text = &lines[line_no - 1];
            let h = line_hash(text);
            out.push_str(&format!("{line_no}:{h}| {text}\n"));
            emitted += 1;
        }
    }
    out
}

pub struct HashEditTool;

#[async_trait]
impl Tool for HashEditTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        file_lock_key(args)
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_HASH_EDIT.into(),
            description: format!(
                "Atomic 3-char hashline edits (`replace`, `insert_after`, `insert_before`, `delete`). Example: {}",
                zenko_core::lookup_tool_input_example(TOOL_HASH_EDIT).unwrap_or("{}")
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "op": { "type": "string", "enum": HASH_EDIT_OPS },
                    "start_line": { "type": "integer" },
                    "start_hash": { "type": "string" },
                    "end_line": { "type": "integer" },
                    "end_hash": { "type": "string" },
                    "replacement": { "type": "string" },
                    "edits": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": HASH_EDIT_OPS },
                                "start_line": { "type": "integer" },
                                "start_hash": { "type": "string" },
                                "end_line": { "type": "integer" },
                                "end_hash": { "type": "string" },
                                "replacement": { "type": "string" }
                            },
                            "required": ["start_line", "start_hash"]
                        }
                    }
                },
                "required": ["path"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let req_path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `path`".into()))?;
        let mut hunks = parse_hash_edit_hunks(&args)?;

        let path = resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, req_path, true)?;
        let old = read_jailed_string_async(ctx, &path, FS_MAX_EDIT_FILE_BYTES, req_path).await?;
        let eol = detect_line_ending(&old);
        let mut lines: Vec<String> = old.lines().map(String::from).collect();

        // Step 1: Bounds & conflict validation across all hunks before mutating anything.
        hunks.sort_by_key(|h| (h.start_line, hash_edit_op_order(h.op), h.end_line));
        for (i, h) in hunks.iter().enumerate() {
            if h.start_line == 0 || h.end_line < h.start_line || h.end_line > lines.len() {
                let tail_window = format_hash_recovery_window(&lines, lines.len());
                return Ok(ToolOutput::err(format!(
                    "Invalid range {}..={} in `{req_path}` (file has {} lines).\nRecent tail lines:\n{tail_window}",
                    h.start_line,
                    h.end_line,
                    lines.len()
                )));
            }
            if i > 0 && hash_hunks_conflict(&hunks[i - 1], h) {
                return Ok(ToolOutput::err(format!(
                    "Conflicting hash_edit hunks: {} {}..={} conflicts with {} {}..={}. Merge overlapping edits into a single hunk.",
                    hunks[i - 1].op.as_str(),
                    hunks[i - 1].start_line,
                    hunks[i - 1].end_line,
                    h.op.as_str(),
                    h.start_line,
                    h.end_line
                )));
            }
        }

        // Step 2: Verify every anchor upfront; on any mismatch, return fresh hash-anchored lines inline.
        let mut mismatches = Vec::new();
        for h in &hunks {
            let actual_start = line_hash(&lines[h.start_line - 1]);
            let actual_end = line_hash(&lines[h.end_line - 1]);
            if actual_start != h.start_hash || actual_end != h.end_hash {
                let mut detail = format!(
                    "Hash mismatch on {} {}..={} in `{req_path}`: expected start {}:{}, end {}:{} — actual start {}:{actual_start}, end {}:{actual_end}.",
                    h.op.as_str(),
                    h.start_line,
                    h.end_line,
                    h.start_line,
                    h.start_hash,
                    h.end_line,
                    h.end_hash,
                    h.start_line,
                    h.end_line
                );
                detail.push_str("\nFresh lines around start:\n");
                detail.push_str(&format_hash_recovery_window(&lines, h.start_line));
                if h.end_line.saturating_sub(h.start_line) > HASH_EDIT_RECOVERY_RADIUS {
                    detail.push_str("Fresh lines around end:\n");
                    detail.push_str(&format_hash_recovery_window(&lines, h.end_line));
                }
                mismatches.push(detail);
            }
        }
        if !mismatches.is_empty() {
            return Ok(ToolOutput::err(format!(
                "{}\nRetry `hash_edit` directly using the fresh `line:hash|` anchors above (no extra `read_file` needed).",
                mismatches.join("\n")
            )));
        }

        // Step 3: Resolve replacements with anchor-indent preservation, compute post-edit spans,
        // and apply splices bottom-up so earlier line indices never drift.
        let applied_spans: Vec<String> = hunks
            .iter()
            .map(|h| format!("{}({}..={})", h.op.as_str(), h.start_line, h.end_line))
            .collect();
        let mut auto_indented = 0usize;
        let mut resolved_replacements: Vec<Vec<String>> = Vec::with_capacity(hunks.len());
        let mut post_ranges: Vec<(usize, usize)> = Vec::with_capacity(hunks.len());
        let mut line_delta: isize = 0;
        for h in &hunks {
            let raw_lines: Vec<String> = match h.replacement.is_empty() {
                true => Vec::new(),
                false => h.replacement.lines().map(String::from).collect(),
            };
            let (rep_lines, indented) = preserve_hash_edit_indent(h, &lines, raw_lines);
            if indented {
                auto_indented += 1;
            }
            let old_len = match h.op {
                HashEditOp::Replace | HashEditOp::Delete => h.end_line - h.start_line + 1,
                HashEditOp::InsertBefore | HashEditOp::InsertAfter => 0,
            };
            let base_start = match h.op {
                HashEditOp::InsertAfter => h.start_line + 1,
                _ => h.start_line,
            };
            let adj_start = ((base_start as isize) + line_delta).max(1) as usize;
            let adj_end = adj_start.saturating_add(rep_lines.len().saturating_sub(1));
            post_ranges.push((adj_start, adj_end));
            line_delta += (rep_lines.len() as isize) - (old_len as isize);
            resolved_replacements.push(rep_lines);
        }

        for (h, replacement_lines) in hunks.into_iter().zip(resolved_replacements).rev() {
            match h.op {
                HashEditOp::Replace => {
                    lines.splice((h.start_line - 1)..h.end_line, replacement_lines);
                }
                HashEditOp::Delete => {
                    lines.splice((h.start_line - 1)..h.end_line, std::iter::empty());
                }
                HashEditOp::InsertAfter => {
                    lines.splice(h.start_line..h.start_line, replacement_lines);
                }
                HashEditOp::InsertBefore => {
                    let idx = h.start_line - 1;
                    lines.splice(idx..idx, replacement_lines);
                }
            }
        }

        let mut new = lines.join(eol);
        if old.ends_with('\n') && !new.ends_with('\n') {
            new.push_str(eol);
        }

        atomic_write_in_ctx(ctx, &path, &new).await?;
        record_fresh_file_state(ctx, &path, &new);
        let diff = unified_diff(req_path, &old, &new);
        let indent_note = match auto_indented {
            0 => String::new(),
            n => format!("; preserved base indent on {n} hunk(s)"),
        };
        let post_preview = format_hash_post_edit_windows(&lines, &post_ranges);
        let mut msg = format!(
            "Applied {} hash_edit hunk(s) to {req_path} ({}{indent_note}).",
            applied_spans.len(),
            applied_spans.join(", ")
        );
        if !post_preview.is_empty() {
            msg.push_str("\nUpdated lines:\n");
            msg.push_str(&post_preview);
        }
        let mut out = ToolOutput::ok_with_diff(msg, diff);
        out.metadata = Some(json!({ "edited_files": [req_path] }));
        Ok(out)
    }
}

// ─── apply_patch (Ambiguity-Guarded Multi-Edit Search-and-Replace) ────────────

#[derive(Debug, Clone)]
struct PatchEditItem {
    old_text: String,
    new_text: String,
    replace_all: bool,
    expected_occurrences: Option<usize>,
}

fn parse_patch_edits(args: &Value) -> Result<Vec<PatchEditItem>> {
    if let Some(arr) = args.get("edits").and_then(Value::as_array) {
        if arr.is_empty() {
            return Err(ZenkoError::Tool(
                "`edits` must contain at least one `{old_text, new_text}` entry".into(),
            ));
        }
        if arr.len() > APPLY_PATCH_MAX_EDITS {
            return Err(ZenkoError::Tool(format!(
                "`edits` exceeds max {APPLY_PATCH_MAX_EDITS} operations per call"
            )));
        }
        let mut out = Vec::with_capacity(arr.len());
        for (idx, item) in arr.iter().enumerate() {
            out.push(parse_single_patch_edit(item, Some(idx))?);
        }
        return Ok(out);
    }
    Ok(vec![parse_single_patch_edit(args, None)?])
}

fn parse_single_patch_edit(obj: &Value, idx: Option<usize>) -> Result<PatchEditItem> {
    let prefix = match idx {
        Some(i) => format!("edits[{i}]."),
        None => String::new(),
    };
    let old_text = obj
        .get("old_text")
        .and_then(Value::as_str)
        .ok_or_else(|| ZenkoError::Tool(format!("missing `{prefix}old_text`")))?
        .to_string();
    let new_text = obj
        .get("new_text")
        .and_then(Value::as_str)
        .ok_or_else(|| ZenkoError::Tool(format!("missing `{prefix}new_text`")))?
        .to_string();
    let replace_all = obj
        .get("replace_all")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let expected_occurrences = obj
        .get("expected_occurrences")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    Ok(PatchEditItem {
        old_text,
        new_text,
        replace_all,
        expected_occurrences,
    })
}

fn byte_offset_to_line_no(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx].bytes().filter(|&b| b == b'\n').count() + 1
}

fn format_occurrence_locations(text: &str, line_numbers: &[usize]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut rows = Vec::new();
    for &ln in line_numbers.iter().take(APPLY_PATCH_AMBIGUITY_MAX_LOCS) {
        let preview = lines.get(ln.saturating_sub(1)).copied().unwrap_or("");
        let h = line_hash(preview);
        rows.push(format!("  {ln}:{h}| {}", preview.trim()));
    }
    if line_numbers.len() > APPLY_PATCH_AMBIGUITY_MAX_LOCS {
        rows.push(format!(
            "  ... (+{} more occurrences)",
            line_numbers.len() - APPLY_PATCH_AMBIGUITY_MAX_LOCS
        ));
    }
    rows.join("\n")
}

/// Rebases replacement line indentation by the exact leading-whitespace delta between the
/// matched file block and `pattern_lines` when `apply_patch` falls back to fuzzy matching
/// (e.g. off-by-1 leading space copied from `read_file`'s `| ` separator, or col-0 snippets).
fn rebase_fuzzy_patch_indent(
    matched_file_lines: &[&str],
    pattern_lines: &[&str],
    rep_lines: &[String],
) -> Vec<String> {
    fn min_indent<'a>(slice: &[&'a str]) -> Option<&'a str> {
        slice
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| leading_whitespace(l))
            .min_by_key(|ws| ws.len())
    }
    let (Some(orig_indent), Some(pat_indent)) =
        (min_indent(matched_file_lines), min_indent(pattern_lines))
    else {
        return rep_lines.to_vec();
    };
    if orig_indent == pat_indent {
        return rep_lines.to_vec();
    }
    let all_share_pat_indent = rep_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.starts_with(pat_indent));
    if !all_share_pat_indent {
        return rep_lines.to_vec();
    }
    rep_lines
        .iter()
        .map(|line| match line.trim().is_empty() {
            true => line.clone(),
            false => format!("{orig_indent}{}", &line[pat_indent.len()..]),
        })
        .collect()
}

fn apply_single_patch_to_buffer(
    req_path: &str,
    buf: &str,
    eol: &str,
    edit: &PatchEditItem,
    edit_label: &str,
) -> std::result::Result<(String, usize), String> {
    if edit.old_text.is_empty() {
        return Err(format!(
            "{edit_label}: `old_text` must be non-empty to prevent accidental prepending."
        ));
    }
    if edit.old_text == edit.new_text {
        return Err(format!(
            "{edit_label} in `{req_path}`: no-op edit (`new_text` is byte-identical to `old_text`). Provide an actual change (check leading indentation if fixing alignment)."
        ));
    }

    // 1. Try exact non-overlapping byte occurrences first.
    let exact_offsets: Vec<usize> = buf
        .match_indices(&edit.old_text)
        .map(|(idx, _)| idx)
        .collect();
    if !exact_offsets.is_empty() {
        let count = exact_offsets.len();
        if let Some(exp) = edit.expected_occurrences
            && count != exp
        {
            let lines: Vec<usize> = exact_offsets
                .iter()
                .map(|&off| byte_offset_to_line_no(buf, off))
                .collect();
            return Err(format!(
                "{edit_label} in `{req_path}`: expected {exp} occurrence(s), found {count}:\n{}",
                format_occurrence_locations(buf, &lines)
            ));
        }
        if count > 1 && !edit.replace_all && edit.expected_occurrences.is_none() {
            let lines: Vec<usize> = exact_offsets
                .iter()
                .map(|&off| byte_offset_to_line_no(buf, off))
                .collect();
            return Err(format!(
                "Ambiguous {edit_label} in `{req_path}`: `old_text` matched {count} places:\n{}\nInclude more surrounding context, pass `replace_all: true`, or target exact lines with `hash_edit`.",
                format_occurrence_locations(buf, &lines)
            ));
        }

        let mut out = String::with_capacity(buf.len() + edit.new_text.len() * count);
        let mut cursor = 0usize;
        for &off in &exact_offsets {
            out.push_str(&buf[cursor..off]);
            out.push_str(&edit.new_text);
            cursor = off + edit.old_text.len();
        }
        out.push_str(&buf[cursor..]);
        return Ok((out, count));
    }

    // 2. Fall back to Codex-inspired multi-stage tolerant line sequence seeking (all non-overlapping matches).
    let file_lines: Vec<&str> = buf.lines().collect();
    let pattern_lines: Vec<&str> = edit.old_text.lines().collect();
    let matches = seek_sequence_all(&file_lines, &pattern_lines);
    if matches.is_empty() {
        let base = format!(
            "Could not locate target block for {edit_label} in `{req_path}` even with tolerant seeking."
        );
        return match format_nearest_patch_recovery_hint(&file_lines, &pattern_lines) {
            Some(hint) => Err(format!("{base}\n{hint}")),
            None => Err(base),
        };
    }
    let count = matches.len();
    let one_based: Vec<usize> = matches.iter().map(|&idx| idx + 1).collect();
    if let Some(exp) = edit.expected_occurrences
        && count != exp
    {
        return Err(format!(
            "{edit_label} in `{req_path}`: expected {exp} occurrence(s), found {count} (tolerant match):\n{}",
            format_occurrence_locations(buf, &one_based)
        ));
    }
    if count > 1 && !edit.replace_all && edit.expected_occurrences.is_none() {
        return Err(format!(
            "Ambiguous {edit_label} in `{req_path}`: `old_text` matched {count} places (tolerant match):\n{}\nInclude more surrounding context, pass `replace_all: true`, or target exact lines with `hash_edit`.",
            format_occurrence_locations(buf, &one_based)
        ));
    }

    let mut rebuilt: Vec<String> = file_lines.iter().map(|s| (*s).to_string()).collect();
    let rep: Vec<String> = match edit.new_text.is_empty() {
        true => Vec::new(),
        false => edit.new_text.lines().map(String::from).collect(),
    };
    for &start in matches.iter().rev() {
        let rebased = rebase_fuzzy_patch_indent(
            &file_lines[start..(start + pattern_lines.len())],
            &pattern_lines,
            &rep,
        );
        rebuilt.splice(start..(start + pattern_lines.len()), rebased);
    }
    let mut joined = rebuilt.join(eol);
    if buf.ends_with('\n') && !joined.ends_with('\n') {
        joined.push_str(eol);
    }
    Ok((joined, count))
}

enum PlannedFileTx {
    Create {
        req_path: String,
        abs_path: PathBuf,
        content: String,
    },
    Update {
        req_path: String,
        abs_path: PathBuf,
        old_content: String,
        new_content: String,
        replacements: usize,
        move_to: Option<(String, PathBuf)>,
    },
    Delete {
        req_path: String,
        abs_path: PathBuf,
        old_content: String,
    },
}

fn apply_codex_hunk_to_buffer(
    req_path: &str,
    buf: &str,
    eol: &str,
    hunk: &CodexUpdateHunk,
    hunk_idx: usize,
) -> std::result::Result<(String, usize), String> {
    let file_lines: Vec<&str> = buf.lines().collect();
    if hunk.old_lines.is_empty() {
        let mut rebuilt: Vec<String> = file_lines.iter().map(|s| (*s).to_string()).collect();
        rebuilt.extend(hunk.new_lines.iter().cloned());
        let mut joined = rebuilt.join(eol);
        if !joined.is_empty() && !joined.ends_with('\n') {
            joined.push_str(eol);
        }
        return Ok((joined, 1));
    }
    let pattern_refs: Vec<&str> = hunk.old_lines.iter().map(String::as_str).collect();
    let mut matches = seek_sequence_all(&file_lines, &pattern_refs);
    if matches.is_empty() {
        let base = format!(
            "Codex patch hunk #{hunk_idx} in `{req_path}` could not locate target lines."
        );
        return match format_nearest_patch_recovery_hint(&file_lines, &pattern_refs) {
            Some(hint) => Err(format!("{base}\n{hint}")),
            None => Err(base),
        };
    }
    let chosen_idx = match (matches.len(), hunk.is_eof, hunk.context_header.as_deref()) {
        (1, _, _) => matches[0],
        (_, true, _) => {
            let eof_start = file_lines.len().saturating_sub(pattern_refs.len());
            match matches.iter().copied().find(|&m| m == eof_start) {
                Some(m) => m,
                None => {
                    let one_based: Vec<usize> = matches.iter().map(|&i| i + 1).collect();
                    return Err(format!(
                        "Ambiguous Codex patch hunk #{hunk_idx} in `{req_path}` matched {} places:\n{}",
                        matches.len(),
                        format_occurrence_locations(buf, &one_based)
                    ));
                }
            }
        }
        (_, false, Some(ctx_hdr)) if !ctx_hdr.trim().is_empty() => {
            let needle = ctx_hdr.trim();
            let ctx_pos = file_lines.iter().position(|l| l.contains(needle));
            match ctx_pos {
                Some(cpos) => {
                    matches.retain(|&m| m >= cpos);
                    match matches.first().copied() {
                        Some(first) => first,
                        None => {
                            return Err(format!(
                                "Codex patch hunk #{hunk_idx} in `{req_path}` found no match after `@@ {needle}`."
                            ));
                        }
                    }
                }
                None => {
                    let one_based: Vec<usize> = matches.iter().map(|&i| i + 1).collect();
                    return Err(format!(
                        "Ambiguous Codex patch hunk #{hunk_idx} in `{req_path}` matched {} places:\n{}",
                        matches.len(),
                        format_occurrence_locations(buf, &one_based)
                    ));
                }
            }
        }
        _ => {
            let one_based: Vec<usize> = matches.iter().map(|&i| i + 1).collect();
            return Err(format!(
                "Ambiguous Codex patch hunk #{hunk_idx} in `{req_path}` matched {} places:\n{}",
                matches.len(),
                format_occurrence_locations(buf, &one_based)
            ));
        }
    };

    let mut rebuilt: Vec<String> = file_lines.iter().map(|s| (*s).to_string()).collect();
    let rebased = rebase_fuzzy_patch_indent(
        &file_lines[chosen_idx..(chosen_idx + pattern_refs.len())],
        &pattern_refs,
        &hunk.new_lines,
    );
    rebuilt.splice(chosen_idx..(chosen_idx + pattern_refs.len()), rebased);
    let mut joined = rebuilt.join(eol);
    if buf.ends_with('\n') && !joined.ends_with('\n') {
        joined.push_str(eol);
    }
    Ok((joined, 1))
}

async fn plan_codex_patch_transaction(
    ctx: &ToolContext,
    raw_patch: &str,
) -> Result<std::result::Result<Vec<PlannedFileTx>, String>> {
    let (_format, ops) = parse_auto_patch(raw_patch)?;
    let mut planned = Vec::with_capacity(ops.len());
    let mut touched: HashSet<PathBuf> = HashSet::new();

    for op in ops {
        match op {
            CodexPatchFileOp::Add { path: req_path, content } => {
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    false,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in the same patch transaction."
                    )));
                }
                if abs.exists() {
                    return Ok(Err(format!(
                        "Refused to add `{req_path}`: file already exists on disk."
                    )));
                }
                planned.push(PlannedFileTx::Create {
                    req_path,
                    abs_path: abs,
                    content,
                });
            }
            CodexPatchFileOp::Delete { path: req_path } => {
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    true,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in the same patch transaction."
                    )));
                }
                let old_content =
                    read_jailed_string_async(ctx, &abs, FS_MAX_EDIT_FILE_BYTES, &req_path).await?;
                if let Err(stale) =
                    check_existing_file_freshness(ctx, &req_path, &abs, &old_content, true)
                {
                    return Ok(Err(stale));
                }
                planned.push(PlannedFileTx::Delete {
                    req_path,
                    abs_path: abs,
                    old_content,
                });
            }
            CodexPatchFileOp::Update {
                path: req_path,
                move_to,
                hunks,
            } => {
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    true,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in the same patch transaction."
                    )));
                }
                let old_content =
                    read_jailed_string_async(ctx, &abs, FS_MAX_EDIT_FILE_BYTES, &req_path).await?;
                if let Err(stale) =
                    check_existing_file_freshness(ctx, &req_path, &abs, &old_content, true)
                {
                    return Ok(Err(stale));
                }
                let resolved_move = match move_to {
                    Some(dest_req) => {
                        let dest_abs = resolve_workspace_or_hub_path(
                            &ctx.workspace_dir,
                            &ctx.hub_dir,
                            &dest_req,
                            false,
                        )?;
                        let dest_key = canonical_state_path(&dest_abs);
                        if dest_abs != abs {
                            if !touched.insert(dest_key) {
                                return Ok(Err(format!(
                                    "Conflicting patch destination `{dest_req}`."
                                )));
                            }
                            if dest_abs.exists() {
                                return Ok(Err(format!(
                                    "Refused to move `{req_path}` -> `{dest_req}`: destination already exists."
                                )));
                            }
                        }
                        Some((dest_req, dest_abs))
                    }
                    None => None,
                };
                let eol = detect_line_ending(&old_content);
                let mut working = old_content.clone();
                let mut replacements = 0usize;
                for (h_idx, hunk) in hunks.iter().enumerate() {
                    match apply_codex_hunk_to_buffer(&req_path, &working, eol, hunk, h_idx) {
                        Ok((next, count)) => {
                            working = next;
                            replacements += count;
                        }
                        Err(err) => return Ok(Err(err)),
                    }
                }
                planned.push(PlannedFileTx::Update {
                    req_path,
                    abs_path: abs,
                    old_content,
                    new_content: working,
                    replacements,
                    move_to: resolved_move,
                });
            }
        }
    }
    Ok(Ok(planned))
}

async fn plan_structured_files_transaction(
    ctx: &ToolContext,
    items: &[Value],
) -> Result<std::result::Result<Vec<PlannedFileTx>, String>> {
    if items.is_empty() {
        return Err(ZenkoError::Tool(
            "`files` must contain at least one file operation".into(),
        ));
    }
    if items.len() > APPLY_PATCH_MAX_FILES {
        return Err(ZenkoError::Tool(format!(
            "`files` exceeds maximum {APPLY_PATCH_MAX_FILES} files per atomic patch"
        )));
    }
    let mut planned = Vec::with_capacity(items.len());
    let mut touched: HashSet<PathBuf> = HashSet::new();

    for (idx, item) in items.iter().enumerate() {
        let req_path = item
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ZenkoError::Tool(format!("missing `files[{idx}].path`")))?
            .to_string();
        let action = match item.get("action").and_then(Value::as_str) {
            Some(raw) => PatchFileAction::parse(raw).ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "invalid `files[{idx}].action` `{raw}`. Valid actions: {}.",
                    PATCH_FILE_ACTIONS.join(", ")
                ))
            })?,
            None => PatchFileAction::Update,
        };
        let overwrite = item
            .get("overwrite")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        match action {
            PatchFileAction::Create => {
                let content = item
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ZenkoError::Tool(format!(
                            "missing `files[{idx}].content` for `action=\"create\"`"
                        ))
                    })?
                    .to_string();
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    false,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in `files[]`."
                    )));
                }
                if abs.exists() && !overwrite {
                    return Ok(Err(format!(
                        "Refused to create `{req_path}`: file already exists (pass `overwrite: true` or use `action=\"update\"`)."
                    )));
                }
                planned.push(PlannedFileTx::Create {
                    req_path,
                    abs_path: abs,
                    content,
                });
            }
            PatchFileAction::Delete => {
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    true,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in `files[]`."
                    )));
                }
                let old_content =
                    read_jailed_string_async(ctx, &abs, FS_MAX_EDIT_FILE_BYTES, &req_path).await?;
                if let Err(stale) =
                    check_existing_file_freshness(ctx, &req_path, &abs, &old_content, true)
                {
                    return Ok(Err(stale));
                }
                planned.push(PlannedFileTx::Delete {
                    req_path,
                    abs_path: abs,
                    old_content,
                });
            }
            PatchFileAction::Update | PatchFileAction::Move => {
                let abs = resolve_workspace_or_hub_path(
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &req_path,
                    true,
                )?;
                let key = canonical_state_path(&abs);
                if !touched.insert(key) {
                    return Ok(Err(format!(
                        "Duplicate operation targeting `{req_path}` in `files[]`."
                    )));
                }
                let old_content =
                    read_jailed_string_async(ctx, &abs, FS_MAX_EDIT_FILE_BYTES, &req_path).await?;
                if let Err(stale) =
                    check_existing_file_freshness(ctx, &req_path, &abs, &old_content, true)
                {
                    return Ok(Err(stale));
                }
                let move_to_req = item
                    .get("move_to")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                if action == PatchFileAction::Move && move_to_req.is_none() {
                    return Err(ZenkoError::Tool(format!(
                        "missing `files[{idx}].move_to` for `action=\"move\"`"
                    )));
                }
                let resolved_move = match move_to_req {
                    Some(dest_req) => {
                        let dest_abs = resolve_workspace_or_hub_path(
                            &ctx.workspace_dir,
                            &ctx.hub_dir,
                            &dest_req,
                            false,
                        )?;
                        let dest_key = canonical_state_path(&dest_abs);
                        if dest_abs != abs {
                            if !touched.insert(dest_key) {
                                return Ok(Err(format!(
                                    "Conflicting destination `{dest_req}` in `files[]`."
                                )));
                            }
                            if dest_abs.exists() && !overwrite {
                                return Ok(Err(format!(
                                    "Refused to move `{req_path}` -> `{dest_req}`: destination already exists."
                                )));
                            }
                        }
                        Some((dest_req, dest_abs))
                    }
                    None => None,
                };
                let has_edits =
                    item.get("edits").is_some() || item.get("old_text").is_some();
                let (working, replacements) = match (action, has_edits) {
                    (PatchFileAction::Move, false) => (old_content.clone(), 0),
                    _ => {
                        let edits = parse_patch_edits(item)?;
                        let eol = detect_line_ending(&old_content);
                        let mut cur = old_content.clone();
                        let mut total = 0usize;
                        for (e_idx, edit) in edits.iter().enumerate() {
                            let label = format!("files[{idx}].edits[{e_idx}]");
                            match apply_single_patch_to_buffer(&req_path, &cur, eol, edit, &label) {
                                Ok((next, count)) => {
                                    cur = next;
                                    total += count;
                                }
                                Err(msg) => return Ok(Err(msg)),
                            }
                        }
                        (cur, total)
                    }
                };
                planned.push(PlannedFileTx::Update {
                    req_path,
                    abs_path: abs,
                    old_content,
                    new_content: working,
                    replacements,
                    move_to: resolved_move,
                });
            }
        }
    }
    Ok(Ok(planned))
}

async fn commit_planned_file_tx(
    ctx: &ToolContext,
    ops: Vec<PlannedFileTx>,
) -> Result<ToolOutput> {
    let mut diffs: Vec<String> = Vec::with_capacity(ops.len());
    let mut summaries: Vec<String> = Vec::with_capacity(ops.len());
    let mut edited_files: Vec<String> = Vec::new();
    let mut deleted_files: Vec<String> = Vec::new();

    for op in ops {
        match op {
            PlannedFileTx::Create {
                req_path,
                abs_path,
                content,
            } => {
                atomic_write_in_ctx(ctx, &abs_path, &content).await?;
                record_fresh_file_state(ctx, &abs_path, &content);
                diffs.push(unified_diff(&req_path, "", &content));
                summaries.push(format!("created `{req_path}` ({} bytes)", content.len()));
                edited_files.push(req_path);
            }
            PlannedFileTx::Update {
                req_path,
                abs_path,
                old_content,
                new_content,
                replacements,
                move_to,
            } => match move_to {
                Some((dest_req, dest_abs)) if dest_abs != abs_path => {
                    atomic_write_in_ctx(ctx, &dest_abs, &new_content).await?;
                    remove_jailed_in_ctx(ctx, &abs_path).await?;
                    forget_fresh_file_state(ctx, &abs_path);
                    record_fresh_file_state(ctx, &dest_abs, &new_content);
                    diffs.push(unified_diff(
                        &format!("{req_path} -> {dest_req}"),
                        &old_content,
                        &new_content,
                    ));
                    summaries.push(format!(
                        "moved `{req_path}` -> `{dest_req}` ({replacements} replacement(s))"
                    ));
                    deleted_files.push(req_path);
                    edited_files.push(dest_req);
                }
                _ => {
                    atomic_write_in_ctx(ctx, &abs_path, &new_content).await?;
                    record_fresh_file_state(ctx, &abs_path, &new_content);
                    diffs.push(unified_diff(&req_path, &old_content, &new_content));
                    summaries.push(format!(
                        "updated `{req_path}` ({replacements} replacement(s))"
                    ));
                    edited_files.push(req_path);
                }
            },
            PlannedFileTx::Delete {
                req_path,
                abs_path,
                old_content,
            } => {
                remove_jailed_in_ctx(ctx, &abs_path).await?;
                forget_fresh_file_state(ctx, &abs_path);
                diffs.push(unified_diff(&req_path, &old_content, ""));
                summaries.push(format!("deleted `{req_path}`"));
                deleted_files.push(req_path);
            }
        }
    }

    let combined_diff = diffs.join("\n");
    let mut out = ToolOutput::ok_with_diff(
        format!(
            "Committed atomic patch across {} file(s): {}.",
            summaries.len(),
            summaries.join("; ")
        ),
        combined_diff,
    );
    out.metadata = Some(json!({
        "edited_files": edited_files,
        "deleted_files": deleted_files,
    }));
    Ok(out)
}

pub struct ApplyPatchTool;

#[async_trait]
impl Tool for ApplyPatchTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("patch").is_some() || args.get("files").is_some() {
            true => ToolConcurrency::Global,
            false => file_lock_key(args),
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_APPLY_PATCH.into(),
            description: format!(
                "Atomic single-file (`path`+`old_text`/`new_text` or `edits[]`), multi-file (`files[]`), or unified/Codex `patch` edits. Example: {}",
                zenko_core::lookup_tool_input_example(TOOL_APPLY_PATCH).unwrap_or("{}")
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_text": { "type": "string" },
                    "new_text": { "type": "string" },
                    "replace_all": { "type": "boolean" },
                    "expected_occurrences": { "type": "integer" },
                    "edits": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "old_text": { "type": "string" },
                                "new_text": { "type": "string" },
                                "replace_all": { "type": "boolean" },
                                "expected_occurrences": { "type": "integer" }
                            },
                            "required": ["old_text", "new_text"]
                        }
                    },
                    "files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "action": { "type": "string", "enum": PATCH_FILE_ACTIONS },
                                "move_to": { "type": "string" },
                                "content": { "type": "string" },
                                "overwrite": { "type": "boolean" },
                                "old_text": { "type": "string" },
                                "new_text": { "type": "string" },
                                "replace_all": { "type": "boolean" },
                                "expected_occurrences": { "type": "integer" },
                                "edits": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "old_text": { "type": "string" },
                                            "new_text": { "type": "string" },
                                            "replace_all": { "type": "boolean" },
                                            "expected_occurrences": { "type": "integer" }
                                        },
                                        "required": ["old_text", "new_text"]
                                    }
                                }
                            },
                            "required": ["path"]
                        }
                    },
                    "patch": { "type": "string", "description": "Codex or unified diff patch block." }
                }
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        if let Some(raw_patch) = args.get("patch").and_then(Value::as_str) {
            return match plan_codex_patch_transaction(ctx, raw_patch).await? {
                Ok(planned) => commit_planned_file_tx(ctx, planned).await,
                Err(msg) => Ok(ToolOutput::err(msg)),
            };
        }

        if let Some(files) = args.get("files").and_then(Value::as_array) {
            return match plan_structured_files_transaction(ctx, files).await? {
                Ok(planned) => commit_planned_file_tx(ctx, planned).await,
                Err(msg) => Ok(ToolOutput::err(msg)),
            };
        }

        let req_path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                ZenkoError::Tool("missing `path`, `files`, or `patch`".into())
            })?;
        let edits = parse_patch_edits(&args)?;

        let path = resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, req_path, true)?;
        let old = read_jailed_string_async(ctx, &path, FS_MAX_EDIT_FILE_BYTES, req_path).await?;
        if let Err(stale) = check_existing_file_freshness(ctx, req_path, &path, &old, true) {
            return Ok(ToolOutput::err(stale));
        }
        let eol = detect_line_ending(&old);

        let mut working = old.clone();
        let mut total_replacements = 0usize;
        for (idx, edit) in edits.iter().enumerate() {
            let label = match edits.len() {
                1 => "patch".to_string(),
                _ => format!("edits[{idx}]"),
            };
            match apply_single_patch_to_buffer(req_path, &working, eol, edit, &label) {
                Ok((next, count)) => {
                    working = next;
                    total_replacements += count;
                }
                Err(msg) => return Ok(ToolOutput::err(msg)),
            }
        }

        atomic_write_in_ctx(ctx, &path, &working).await?;
        record_fresh_file_state(ctx, &path, &working);
        let diff = unified_diff(req_path, &old, &working);
        let mut out = ToolOutput::ok_with_diff(
            format!(
                "Patched {req_path} successfully ({total_replacements} replacement(s) across {} edit(s)).",
                edits.len()
            ),
            diff,
        );
        out.metadata = Some(json!({ "edited_files": [req_path] }));
        Ok(out)
    }
}

/// Codex-inspired tolerant line sequence seeker returning the first match index.
pub fn seek_sequence(lines: &[&str], pattern: &[&str]) -> Option<usize> {
    seek_sequence_all(lines, pattern).into_iter().next()
}

fn collapse_ascii_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.trim().chars() {
        match ch.is_ascii_whitespace() {
            true => {
                if !prev_ws {
                    out.push(' ');
                    prev_ws = true;
                }
            }
            false => {
                out.push(ch);
                prev_ws = false;
            }
        }
    }
    out
}

fn normalized_line_similarity(a: &str, b: &str) -> f64 {
    let ta = a.trim();
    let tb = b.trim();
    if ta == tb {
        return 1.0;
    }
    let ac: Vec<char> = ta.chars().collect();
    let bc: Vec<char> = tb.chars().collect();
    let max_len = ac.len().max(bc.len());
    if max_len == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=bc.len()).collect();
    let mut curr = vec![0usize; bc.len() + 1];
    for (i, ca) in ac.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    1.0 - (prev[bc.len()] as f64 / max_len as f64)
}

/// Deterministic zero-regex nearest-anchor locator for failed `apply_patch` / Codex hunks.
/// Returns a hash-anchored snippet (`line:hash| text`) around the closest matching block so
/// both SLMs and LLMs can self-correct in 1 turn without burning an extra `read_file` round-trip.
fn format_nearest_patch_recovery_hint(
    file_lines: &[&str],
    pattern_lines: &[&str],
) -> Option<String> {
    if file_lines.is_empty()
        || file_lines.len() > zenko_core::PATCH_RECOVERY_MAX_FILE_LINES
    {
        return None;
    }
    let anchors: Vec<(usize, &str)> = pattern_lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .take(zenko_core::PATCH_RECOVERY_ANCHOR_LINES)
        .map(|(i, l)| (i, *l))
        .collect();
    if anchors.is_empty()
        || anchors
            .iter()
            .any(|(_, l)| l.len() > zenko_core::PATCH_RECOVERY_MAX_LINE_LEN)
    {
        return None;
    }

    let mut best_line: Option<usize> = None;
    let mut best_score = 0.0f64;
    let first_offset = anchors[0].0;

    for start_idx in 0..file_lines.len() {
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for &(rel_idx, pat) in &anchors {
            let target_idx = start_idx.saturating_add(rel_idx.saturating_sub(first_offset));
            if let Some(&cand) = file_lines.get(target_idx) {
                if cand.len() <= zenko_core::PATCH_RECOVERY_MAX_LINE_LEN {
                    sum += normalized_line_similarity(cand, pat);
                }
                count += 1;
            }
        }
        if count == 0 {
            continue;
        }
        let avg = sum / count as f64;
        if avg > best_score {
            best_score = avg;
            best_line = Some(start_idx);
            if avg >= zenko_core::PATCH_RECOVERY_EXACT_SIMILARITY {
                break;
            }
        }
    }

    let center_zero = best_line?;
    if best_score < zenko_core::PATCH_RECOVERY_MIN_SIMILARITY {
        return None;
    }
    let radius = zenko_core::PATCH_RECOVERY_CONTEXT_RADIUS;
    let lo = center_zero.saturating_sub(radius);
    let hi = (center_zero
        + pattern_lines
            .len()
            .min(zenko_core::PATCH_RECOVERY_MAX_HUNK_LINES)
        + radius)
        .min(file_lines.len());
    let mut out = format!(
        "Closest matching lines around L{} (similarity {:.0}%):\n",
        center_zero + 1,
        best_score * 100.0
    );
    for (idx, line) in file_lines.iter().enumerate().take(hi).skip(lo) {
        let h = line_hash(line);
        out.push_str(&format!("{}:{h}| {line}\n", idx + 1));
    }
    out.push_str(
        "Retry `apply_patch` using the exact lines above or target exact anchors with `hash_edit` (no extra `read_file` needed).",
    );
    Some(out)
}

/// Finds all non-overlapping tolerant line sequence matches at the tightest matching stage:
/// 1. exact line equality
/// 2. trailing-whitespace-trimmed equality
/// 3. indentation-flexible trimmed equality
/// 4. collapsed internal ASCII whitespace equality
/// 5. block-anchor similarity (for multi-line blocks `len >= 3`: exact trimmed first & last
///    anchor lines + mean interior line similarity >= `APPLY_PATCH_BLOCK_ANCHOR_MIN_SIMILARITY`)
pub fn seek_sequence_all(lines: &[&str], pattern: &[&str]) -> Vec<usize> {
    if pattern.is_empty() || pattern.len() > lines.len() {
        return Vec::new();
    }
    let stages: &[fn(&str, &str) -> bool] = &[
        |a, b| a == b,
        |a, b| a.trim_end() == b.trim_end(),
        |a, b| a.trim() == b.trim(),
        |a, b| collapse_ascii_ws(a) == collapse_ascii_ws(b),
    ];
    for cmp in stages {
        let mut hits = Vec::new();
        let mut i = 0usize;
        let last = lines.len() - pattern.len();
        while i <= last {
            if lines[i..i + pattern.len()]
                .iter()
                .zip(pattern)
                .all(|(a, b)| cmp(a, b))
            {
                hits.push(i);
                i += pattern.len();
            } else {
                i += 1;
            }
        }
        if !hits.is_empty() {
            return hits;
        }
    }

    // Stage 5: OpenCode-inspired Block-Anchor fallback for multi-line blocks (>= 3 lines).
    if pattern.len() >= 3 {
        let first_anchor = pattern[0].trim();
        let last_anchor = pattern[pattern.len() - 1].trim();
        if !first_anchor.is_empty() && !last_anchor.is_empty() {
            let mut hits = Vec::new();
            let mut i = 0usize;
            let last = lines.len() - pattern.len();
            while i <= last {
                let win = &lines[i..i + pattern.len()];
                if win[0].trim() == first_anchor && win[pattern.len() - 1].trim() == last_anchor {
                    let interior = pattern.len() - 2;
                    let sim_sum: f64 = win[1..pattern.len() - 1]
                        .iter()
                        .zip(&pattern[1..pattern.len() - 1])
                        .map(|(a, b)| normalized_line_similarity(a, b))
                        .sum();
                    if (sim_sum / interior as f64)
                        >= zenko_core::APPLY_PATCH_BLOCK_ANCHOR_MIN_SIMILARITY
                    {
                        hits.push(i);
                        i += pattern.len();
                        continue;
                    }
                }
                i += 1;
            }
            if !hits.is_empty() {
                return hits;
            }
        }
    }
    Vec::new()
}

// ─── write_file & list_dir ────────────────────────────────────────────────────

pub struct WriteFileTool;

#[async_trait]
impl Tool for WriteFileTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        file_lock_key(args)
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_WRITE_FILE.into(),
            description: "Create, overwrite (`overwrite: true`), or append (`append: true`) a workspace/`hub:` file with freshness checks.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "overwrite": { "type": "boolean" },
                    "append": { "type": "boolean" }
                },
                "required": ["path", "content"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let req_path = args
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `path`".into()))?;
        let content = args
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `content`".into()))?;
        let overwrite = args
            .get("overwrite")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let append = args
            .get("append")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let path = resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, req_path, false)?;
        let existed = path.is_file();
        let old = match (existed, append) {
            (true, true) => {
                read_jailed_string_async(ctx, &path, FS_MAX_EDIT_FILE_BYTES, req_path).await?
            }
            (true, false) => read_jailed_string_async(ctx, &path, FS_MAX_EDIT_FILE_BYTES, req_path)
                .await
                .unwrap_or_default(),
            (false, _) => String::new(),
        };
        if existed
            && let Err(stale_msg) =
                check_existing_file_freshness(ctx, req_path, &path, &old, overwrite || append)
        {
            return Ok(ToolOutput::err(stale_msg));
        }

        let (final_content, summary) = match append {
            true => {
                let next_len = old.len().saturating_add(content.len()) as u64;
                if next_len > FS_MAX_EDIT_FILE_BYTES {
                    return Ok(ToolOutput::err(format!(
                        "Refused to append to '{req_path}': resulting size ({next_len} bytes) exceeds edit safety limit ({FS_MAX_EDIT_FILE_BYTES} bytes)."
                    )));
                }
                let mut combined = String::with_capacity(old.len() + content.len());
                combined.push_str(&old);
                combined.push_str(content);
                let msg = format!(
                    "Appended {} bytes to {req_path} (total {} bytes).",
                    content.len(),
                    combined.len()
                );
                (combined, msg)
            }
            false => (
                content.to_string(),
                format!("Wrote {} bytes to {req_path}.", content.len()),
            ),
        };

        atomic_write_in_ctx(ctx, &path, &final_content).await?;
        record_fresh_file_state(ctx, &path, &final_content);
        let diff = unified_diff(req_path, &old, &final_content);
        let mut out = ToolOutput::ok_with_diff(summary, diff);
        out.metadata = Some(json!({ "edited_files": [req_path] }));
        Ok(out)
    }
}

#[derive(Default)]
pub struct ListDirTool {
    context: ContextFsHandle,
}

impl ListDirTool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_context_fs(
        store: SqliteStore,
        skills_cfg: Option<Arc<RwLock<SkillsConfig>>>,
    ) -> Self {
        Self {
            context: ContextFsHandle::new(store, skills_cfg),
        }
    }
}

#[async_trait]
impl Tool for ListDirTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn exposure(&self) -> zenko_core::ToolExposure {
        zenko_core::ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_LIST_DIR.into(),
            description: "List files and directories inside a workspace path OR browse unified virtual `zenko://` context directories (`zenko://`, `zenko://memories`, `zenko://skills`, `zenko://brain`, `zenko://wiki`, `zenko://research`, `zenko://knowledge`, `zenko://sessions`).".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path (default '.') or `zenko://...` virtual context URI" },
                    "recursive": { "type": "boolean", "description": "Recursively list subdirectories up to `max_depth` (skips `.git`, default false)" },
                    "max_depth": { "type": "integer", "description": "Maximum recursion depth when `recursive=true` (1..=6, default 3)" }
                }
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let req_path = args.get("path").and_then(Value::as_str).unwrap_or(".");
        if is_context_uri(req_path) {
            let Some(ref store) = self.context.store else {
                return Err(ZenkoError::Tool(
                    "`zenko://` context URIs require an active memory store".into(),
                ));
            };
            let mgr = SnapshotManager::new(&ctx.data_dir, &ctx.workspace_dir).with_hub_dir(&ctx.hub_dir);
            let cfg = self.context.skills_config_snapshot();
            let node = resolve_context_uri(store, &mgr, &cfg, req_path, ContextTier::L1)?;
            let rendered = match node.children.is_empty() {
                true => node.body.clone(),
                false => node
                    .children
                    .iter()
                    .map(|c| {
                        let kind = match c.is_dir {
                            true => "dir ",
                            false => "item",
                        };
                        format!("{kind}  {}  —  {}", c.uri, c.summary_l0)
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            };
            let mut out = ToolOutput::ok(rendered);
            out.metadata = serde_json::to_value(&node).ok();
            return Ok(out);
        }
        let path = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            req_path,
            true,
        )?;
        let recursive = args
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if recursive {
            let max_depth = args
                .get("max_depth")
                .and_then(Value::as_u64)
                .map(|d| d.clamp(1, 6) as usize)
                .unwrap_or(3);
            let base = path.clone();
            let rows = tokio::task::spawn_blocking(move || -> std::io::Result<(Vec<String>, bool)> {
                let mut rows = Vec::new();
                let mut truncated = false;
                let walker = ignore::WalkBuilder::new(&base)
                    .max_depth(Some(max_depth))
                    .hidden(false)
                    .git_ignore(true)
                    .filter_entry(|e| e.file_name() != ".git")
                    .build();
                for entry in walker.flatten() {
                    if entry.depth() == 0 {
                        continue;
                    }
                    if rows.len() >= 200 {
                        truncated = true;
                        break;
                    }
                    let Ok(meta) = entry.metadata() else {
                        continue;
                    };
                    let kind = match meta.is_dir() {
                        true => "dir ",
                        false => "file",
                    };
                    let rel = entry
                        .path()
                        .strip_prefix(&base)
                        .unwrap_or(entry.path())
                        .to_string_lossy()
                        .replace('\\', "/");
                    rows.push(format!("{kind}  {:>8}  {rel}", meta.len()));
                }
                rows.sort();
                Ok((rows, truncated))
            })
            .await
            .map_err(|e| ZenkoError::Tool(format!("list_dir worker failed: {e}")))??;
            let mut out = rows.0.join("\n");
            if rows.1 {
                out.push_str("\n... [truncated at 200 entries; pass a narrower `path` or smaller `max_depth`]");
            }
            return Ok(ToolOutput::ok(out));
        }
        let mut entries = tokio::fs::read_dir(&path).await?;
        let mut rows = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let meta = entry.metadata().await?;
            let kind = match meta.is_dir() {
                true => "dir ",
                false => "file",
            };
            let name = entry.file_name().to_string_lossy().to_string();
            rows.push(format!("{kind}  {:>8}  {name}", meta.len()));
        }
        rows.sort();
        Ok(ToolOutput::ok(rows.join("\n")))
    }
}

/// Deterministic zero-regex binary/image probe for `read_file` preventing raw binary dumps
/// into LLM context. Returns `(is_image, format_label, optional_pixel_dims)`.
fn sniff_binary_or_image_probe(
    probe: &[u8],
    path: &std::path::Path,
) -> Option<(bool, &'static str, Option<(u32, u32)>)> {
    if probe.is_empty() {
        return None;
    }
    if probe.starts_with(b"\x89PNG\r\n\x1a\n") {
        let dims = (probe.len() >= 24 && &probe[12..16] == b"IHDR").then(|| {
            let w = u32::from_be_bytes([probe[16], probe[17], probe[18], probe[19]]);
            let h = u32::from_be_bytes([probe[20], probe[21], probe[22], probe[23]]);
            (w, h)
        });
        return Some((true, "PNG Image", dims));
    }
    if probe.starts_with(b"\xFF\xD8\xFF") {
        return Some((true, "JPEG Image", None));
    }
    if probe.starts_with(b"GIF87a") || probe.starts_with(b"GIF89a") {
        let dims = (probe.len() >= 10).then(|| {
            let w = u32::from(u16::from_le_bytes([probe[6], probe[7]]));
            let h = u32::from(u16::from_le_bytes([probe[8], probe[9]]));
            (w, h)
        });
        return Some((true, "GIF Image", dims));
    }
    if probe.len() >= 12 && &probe[0..4] == b"RIFF" && &probe[8..12] == b"WEBP" {
        return Some((true, "WebP Image", None));
    }
    if probe.starts_with(b"BM")
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("bmp"))
    {
        return Some((true, "BMP Image", None));
    }
    const NON_IMAGE_MAGIC: &[(&[u8], &str)] = &[
        (b"BLENDER", "Blender Project (.blend)"),
        (b"glTF", "glTF 2.0 Binary (.glb)"),
        (b"SQLite format 3\0", "SQLite Database"),
        (b"\x00asm", "WebAssembly Binary"),
        (b"\x7fELF", "ELF Binary"),
        (b"\x1f\x8b", "Gzip Archive"),
        (b"\x28\xb5\x2f\xfd", "Zstandard Archive"),
        (b"PK\x03\x04", "ZIP / OPC Archive"),
    ];
    for &(magic, label) in NON_IMAGE_MAGIC {
        if probe.starts_with(magic) {
            return Some((false, label, None));
        }
    }
    let mut ctrl = 0usize;
    for &b in probe {
        if b == 0 {
            return Some((false, "Binary File", None));
        }
        if b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t' | 0x0c) {
            ctrl += 1;
        }
    }
    match ctrl * 100 > probe.len() * 15 {
        true => Some((false, "Binary File", None)),
        false => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_binary_or_image_probe_identifies_png_blend_and_plain_text() {
        let mut png = vec![0u8; 24];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&640u32.to_be_bytes());
        png[20..24].copy_from_slice(&480u32.to_be_bytes());
        let p = std::path::Path::new("cat.png");
        assert_eq!(
            sniff_binary_or_image_probe(&png, p),
            Some((true, "PNG Image", Some((640, 480))))
        );

        let blend = b"BLENDER-v405REND\x00\x00\x00\x00";
        assert_eq!(
            sniff_binary_or_image_probe(blend, std::path::Path::new("cat.blend")),
            Some((false, "Blender Project (.blend)", None))
        );

        assert_eq!(
            sniff_binary_or_image_probe(b"fn main() { println!(\"hi\"); }\n", std::path::Path::new("main.rs")),
            None
        );
    }

    fn test_ctx(dir: &std::path::Path) -> ToolContext {
        ToolContext {
            session_id: "s1".into(),
            workspace_dir: dir.to_path_buf(),
            data_dir: dir.to_path_buf(),
            hub_dir: dir.to_path_buf(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 0,
            max_output_bytes: 4096,
            headless_no_wait: false,
            demote_bg: std::sync::Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        }
    }

    #[tokio::test]
    async fn hash_edit_multi_hunk_and_self_healing_recovery() {
        let dir = std::env::temp_dir().join(format!("zenko_fs_v2_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("demo.rs");
        std::fs::write(
            &file,
            "fn one() {}\nlet a = 1;\nfn two() {}\nlet b = 2;\nfn three() {}\n",
        )
        .expect("write");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();

        // 1. Stale hash returns inline fresh hash-anchored lines so no extra read_file is needed.
        let stale = HashEditTool
            .execute(
                &ctx,
                json!({
                    "path": "demo.rs",
                    "start_line": 2,
                    "start_hash": "000",
                    "end_line": 2,
                    "end_hash": "000",
                    "replacement": "let a = 10;"
                }),
                cancel.clone(),
            )
            .await
            .expect("stale");
        assert!(stale.is_error);
        let expected_h2 = line_hash("let a = 1;");
        assert!(
            stale.content.contains(&format!("2:{expected_h2}| let a = 1;")),
            "stale recovery missing fresh anchor: {}",
            stale.content
        );

        // 2. Multi-hunk atomic bottom-up edit succeeds without line drift.
        let h4 = line_hash("let b = 2;");
        let multi = HashEditTool
            .execute(
                &ctx,
                json!({
                    "path": "demo.rs",
                    "edits": [
                        { "start_line": 2, "start_hash": expected_h2, "replacement": "let a = 10;\nlet a2 = 11;" },
                        { "start_line": 4, "start_hash": h4, "replacement": "let b = 20;" }
                    ]
                }),
                cancel.clone(),
            )
            .await
            .expect("multi");
        assert!(!multi.is_error, "multi err: {}", multi.content);
        let after = std::fs::read_to_string(&file).expect("read");
        assert!(after.contains("let a = 10;\nlet a2 = 11;\nfn two() {}\nlet b = 20;\n"));

        // 3. Read file supports multi-range slices & outline mode.
        let outline = ReadFileTool::new()
            .execute(
                &ctx,
                json!({ "path": "demo.rs", "mode": "outline" }),
                cancel.clone(),
            )
            .await
            .expect("outline");
        assert!(!outline.is_error);
        assert!(outline.content.contains("[fn] fn one()"));
        assert!(outline.content.contains("[fn] fn three()"));

        let ranges = ReadFileTool::new()
            .execute(
                &ctx,
                json!({
                    "path": "demo.rs",
                    "ranges": [
                        { "start_line": 1, "end_line": 1 },
                        { "start_line": 5, "end_line": 6 }
                    ]
                }),
                cancel,
            )
            .await
            .expect("ranges");
        assert!(!ranges.is_error);
        assert!(ranges.content.contains("1:"));
        assert!(ranges.content.contains("fn three()"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn apply_patch_guards_ambiguity_and_supports_multi_edit() {
        let dir = std::env::temp_dir().join(format!("zenko_patch_v2_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("dup.txt");
        std::fs::write(&file, "foo\nbar\nfoo\nbaz\n").expect("write");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();

        // Ambiguous match must be refused with line numbers instead of silently mutating match #1.
        let amb = ApplyPatchTool
            .execute(
                &ctx,
                json!({ "path": "dup.txt", "old_text": "foo", "new_text": "qux" }),
                cancel.clone(),
            )
            .await
            .expect("amb");
        assert!(amb.is_error);
        assert!(amb.content.contains("Ambiguous"), "amb={}", amb.content);
        assert!(amb.content.contains("1:"));
        assert!(amb.content.contains("3:"));

        // Explicit replace_all + multi-edit succeeds transactionally.
        let ok = ApplyPatchTool
            .execute(
                &ctx,
                json!({
                    "path": "dup.txt",
                    "edits": [
                        { "old_text": "foo", "new_text": "qux", "replace_all": true, "expected_occurrences": 2 },
                        { "old_text": "baz", "new_text": "BAZ" }
                    ]
                }),
                cancel,
            )
            .await
            .expect("ok");
        assert!(!ok.is_error, "err={}", ok.content);
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "qux\nbar\nqux\nBAZ\n");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[derive(Debug, Default)]
    struct MockFileState(std::sync::Mutex<std::collections::HashMap<PathBuf, String>>);

    impl zenko_core::FileStateBridge for MockFileState {
        fn record_file_state(&self, _sid: &str, path: &Path, sha256: String, _bytes: u64) {
            if let Ok(mut map) = self.0.lock() {
                map.insert(path.to_path_buf(), sha256);
            }
        }
        fn forget_file_state(&self, _sid: &str, path: &Path) {
            if let Ok(mut map) = self.0.lock() {
                map.remove(path);
            }
        }
        fn check_file_freshness(
            &self,
            _sid: &str,
            path: &Path,
            current_sha256: &str,
        ) -> FileFreshnessCheck {
            let guard = self.0.lock().expect("lock");
            match guard.get(path) {
                None => FileFreshnessCheck::UnreadExisting,
                Some(prev) if prev == current_sha256 => FileFreshnessCheck::Fresh,
                Some(prev) => FileFreshnessCheck::ExternallyModified {
                    recorded_sha256: prev.clone(),
                    current_sha256: current_sha256.to_string(),
                },
            }
        }
    }

    #[tokio::test]
    async fn hash_edit_supports_insert_after_insert_before_and_delete() {
        let dir = std::env::temp_dir().join(format!("zenko_fs_v3_ops_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("lib.rs");
        std::fs::write(&file, "use std::io;\nfn alpha() {}\nfn dead() {}\n").expect("write");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();
        let h1 = line_hash("use std::io;");
        let h2 = line_hash("fn alpha() {}");
        let h3 = line_hash("fn dead() {}");

        let res = HashEditTool
            .execute(
                &ctx,
                json!({
                    "path": "lib.rs",
                    "edits": [
                        { "op": "insert_after", "start_line": 1, "start_hash": h1, "replacement": "use std::fs;" },
                        { "op": "insert_before", "start_line": 2, "start_hash": h2, "replacement": "// doc comment" },
                        { "op": "delete", "start_line": 3, "start_hash": h3 }
                    ]
                }),
                cancel,
            )
            .await
            .expect("exec");
        assert!(!res.is_error, "err={}", res.content);
        assert_eq!(
            std::fs::read_to_string(&file).expect("read"),
            "use std::io;\nuse std::fs;\n// doc comment\nfn alpha() {}\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn apply_patch_executes_atomic_multi_file_and_codex_patch_with_rollback() {
        let dir = std::env::temp_dir().join(format!("zenko_patch_v3_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("a.rs"), "let x = 1;\n").expect("a");
        std::fs::write(dir.join("obsolete.rs"), "old\n").expect("obs");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();

        // 1. Failing second file in `files[]` must NOT touch the first file on disk!
        let fail_tx = ApplyPatchTool
            .execute(
                &ctx,
                json!({
                    "files": [
                        { "path": "a.rs", "action": "update", "old_text": "let x = 1;", "new_text": "let x = 99;" },
                        { "path": "a.rs", "action": "delete" }
                    ]
                }),
                cancel.clone(),
            )
            .await
            .expect("fail_tx");
        assert!(fail_tx.is_error);
        assert_eq!(std::fs::read_to_string(dir.join("a.rs")).expect("read"), "let x = 1;\n");

        // 2. Native Codex multi-file patch (add + update/move + delete) succeeds atomically!
        let codex = "*** Begin Patch\n*** Add File: created.rs\n+pub const OK: bool = true;\n*** Update File: a.rs\n*** Move to: b.rs\n@@\n-let x = 1;\n+let x = 2;\n*** Delete File: obsolete.rs\n*** End Patch\n";
        let ok = ApplyPatchTool
            .execute(&ctx, json!({ "patch": codex }), cancel)
            .await
            .expect("codex");
        assert!(!ok.is_error, "codex err={}", ok.content);
        assert!(!dir.join("a.rs").exists());
        assert!(!dir.join("obsolete.rs").exists());
        assert_eq!(std::fs::read_to_string(dir.join("b.rs")).expect("b"), "let x = 2;\n");
        assert_eq!(
            std::fs::read_to_string(dir.join("created.rs")).expect("created"),
            "pub const OK: bool = true;\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn stale_read_guard_blocks_unread_overwrite_and_external_drift() {
        let dir = std::env::temp_dir().join(format!("zenko_stale_v3_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("config.toml");
        std::fs::write(&file, "mode = \"safe\"\n").expect("write");

        let mut ctx = test_ctx(&dir);
        ctx.file_state = Some(std::sync::Arc::new(MockFileState::default()));
        let cancel = CancellationToken::new();

        // 1. Blind overwrite of existing unread file is refused unless `overwrite: true`
        let blocked = WriteFileTool
            .execute(
                &ctx,
                json!({ "path": "config.toml", "content": "mode = \"fast\"\n" }),
                cancel.clone(),
            )
            .await
            .expect("blocked");
        assert!(blocked.is_error);
        assert!(blocked.content.contains("stale-read guard"), "out={}", blocked.content);

        // 2. Explicit `overwrite: true` succeeds under Guarded Freedom!
        let forced = WriteFileTool
            .execute(
                &ctx,
                json!({ "path": "config.toml", "content": "mode = \"fast\"\n", "overwrite": true }),
                cancel.clone(),
            )
            .await
            .expect("forced");
        assert!(!forced.is_error, "forced err={}", forced.content);

        // 3. Reading records fingerprint; external disk edit causes stale-read block!
        let _ = ReadFileTool::new()
            .execute(&ctx, json!({ "path": "config.toml" }), cancel.clone())
            .await
            .expect("read");
        std::fs::write(&file, "mode = \"external_edit\"\n").expect("ext");
        let drifted = ApplyPatchTool
            .execute(
                &ctx,
                json!({ "path": "config.toml", "old_text": "external_edit", "new_text": "clobber" }),
                cancel,
            )
            .await
            .expect("drift");
        assert!(drifted.is_error);
        assert!(drifted.content.contains("changed externally"), "out={}", drifted.content);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn chisel_symbol_read_context_diet_unified_diff_and_append_work_end_to_end() {
        let dir = std::env::temp_dir().join(format!("zenko_chisel_{}", zenko_core::new_id()));
        std::fs::create_dir_all(dir.join("src")).expect("mkdir");

        // Build a 320-line Rust file with distinct symbols to test one-shot symbol read & Context Diet hint
        let mut big = String::new();
        for i in 1..=305 {
            big.push_str(&format!("// filler line {i}\n"));
        }
        big.push_str("pub fn compute_tax(amount: u64) -> u64 {\n    amount / 10\n}\n\npub struct Ledger {\n    pub total: u64,\n}\n");
        std::fs::write(dir.join("src/billing.rs"), &big).expect("write billing");

        let mut ctx = test_ctx(&dir);
        ctx.file_state = Some(std::sync::Arc::new(MockFileState::default()));
        let cancel = CancellationToken::new();

        // 1. Unwindowed read of >= 300-line file emits Context Diet footer; explicit window does NOT
        let unwindowed = ReadFileTool::new()
            .execute(&ctx, json!({ "path": "src/billing.rs" }), cancel.clone())
            .await
            .expect("unwindowed");
        assert!(!unwindowed.is_error);
        assert!(
            unwindowed.content.contains("[context-diet:"),
            "expected context-diet footer on large unwindowed read: {}",
            unwindowed.content
        );
        let windowed = ReadFileTool::new()
            .execute(
                &ctx,
                json!({ "path": "src/billing.rs", "start_line": 1, "end_line": 5 }),
                cancel.clone(),
            )
            .await
            .expect("windowed");
        assert!(!windowed.content.contains("[context-diet:"));

        // 2. One-shot `read_file(symbol=...)` returns ONLY that symbol with hash anchors
        let sym = ReadFileTool::new()
            .execute(
                &ctx,
                json!({ "path": "src/billing.rs", "symbol": "compute_tax" }),
                cancel.clone(),
            )
            .await
            .expect("symbol read");
        assert!(!sym.is_error);
        assert!(sym.content.contains("pub fn compute_tax"));
        assert!(sym.content.contains("amount / 10"));
        assert!(!sym.content.contains("pub struct Ledger"));

        // 3. Standard POSIX/Git unified diff works directly in `apply_patch`
        let udiff = "\
```diff
--- a/src/billing.rs
+++ b/src/billing.rs
@@ -306,3 +306,3 @@ pub fn compute_tax
 pub fn compute_tax(amount: u64) -> u64 {
-    amount / 10
+    amount / 5
 }
```";
        let patched = ApplyPatchTool
            .execute(&ctx, json!({ "patch": udiff }), cancel.clone())
            .await
            .expect("unified diff patch");
        assert!(!patched.is_error, "unified diff failed: {}", patched.content);
        let updated = std::fs::read_to_string(dir.join("src/billing.rs")).expect("read");
        assert!(updated.contains("amount / 5"));

        // 4. `write_file(append=true)` performs atomic O(delta) append and preserves prior bytes
        std::fs::write(dir.join("NOTES.md"), "# Notes\n").expect("notes");
        let app = WriteFileTool
            .execute(
                &ctx,
                json!({ "path": "NOTES.md", "content": "- added entry\n", "append": true }),
                cancel,
            )
            .await
            .expect("append");
        assert!(!app.is_error, "append failed: {}", app.content);
        assert!(app.content.contains("Appended"));
        assert_eq!(
            std::fs::read_to_string(dir.join("NOTES.md")).expect("notes after"),
            "# Notes\n- added entry\n"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hash_anchor_normalizer_fuzzy_block_anchor_and_valid_apply_patch_schema() {
        assert_eq!(normalize_hash_anchor("12:A3F|"), "a3f");
        assert_eq!(normalize_hash_anchor("42:9bc"), "9bc");
        assert_eq!(normalize_hash_anchor("#7e1"), "7e1");
        assert_eq!(normalize_hash_anchor("  f04| "), "f04");

        // Stage 4: collapsed internal ASCII whitespace
        let lines = vec![
            "fn main() {",
            "    let   total  =  compute(a,   b);",
            "    println!(\"{total}\");",
            "}",
        ];
        assert_eq!(
            seek_sequence_all(&lines, &["let total = compute(a, b);"]),
            vec![1]
        );

        // Stage 5: block-anchor similarity (>= 0.80 interior similarity with matching first & last lines)
        let block_lines = vec![
            "fn greet(name: &str) {",
            "    let formatted_greeting = format!(\"Hello, {name}!\");",
            "    println!(\"{formatted_greeting}\");",
            "}",
        ];
        let slightly_drifted = vec![
            "fn greet(name: &str) {",
            "    let formatted_greeting = format!(\"Hello, {name}\");",
            "    println!(\"{formatted_greeting}\");",
            "}",
        ];
        assert_eq!(seek_sequence_all(&block_lines, &slightly_drifted), vec![0]);

        // Ensure `apply_patch` `files[].edits` declares valid `items` schema (OpenAI/Gemini/GBNF valid)
        let spec = ApplyPatchTool.spec();
        let edits_schema = &spec.parameters["properties"]["files"]["items"]["properties"]["edits"];
        assert!(
            edits_schema.get("items").is_some(),
            "apply_patch files[].edits array must declare `items`"
        );
    }

    #[tokio::test]
    async fn hash_edit_preserves_anchor_indent_and_returns_fresh_post_edit_anchors() {
        let dir = std::env::temp_dir().join(format!("zenko_hash_indent_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("ledger.py");
        std::fs::write(
            &file,
            "class Ledger:\n    def transfer(self):\n        if bal > cents:\n            return True\n        raise ValueError()\n",
        )
        .expect("write");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();
        let h3 = line_hash("        if bal > cents:");
        let h4 = line_hash("            return True");

        // Column-0 replacements on indented anchors inherit base indent; relative sub-indent stays intact.
        let res = HashEditTool
            .execute(
                &ctx,
                json!({
                    "path": "ledger.py",
                    "edits": [
                        { "op": "replace", "start_line": 3, "start_hash": h3, "replacement": "if bal >= cents:" },
                        { "op": "insert_before", "start_line": 4, "start_hash": h4, "replacement": "self.seen.add(tx)" }
                    ]
                }),
                cancel.clone(),
            )
            .await
            .expect("exec");
        assert!(!res.is_error, "err={}", res.content);
        assert!(
            res.content.contains("preserved base indent on 2 hunk(s)"),
            "missing indent preservation notice: {}",
            res.content
        );
        assert!(
            res.content.contains("Updated lines:"),
            "must return fresh post-edit hash anchors: {}",
            res.content
        );
        let written = std::fs::read_to_string(&file).expect("read");
        assert_eq!(
            written,
            "class Ledger:\n    def transfer(self):\n        if bal >= cents:\n            self.seen.add(tx)\n            return True\n        raise ValueError()\n"
        );
        let fresh_h4 = line_hash("            self.seen.add(tx)");
        assert!(
            res.content.contains(&format!("4:{fresh_h4}|             self.seen.add(tx)")),
            "post-edit preview must include fresh hash anchor: {}",
            res.content
        );

        // Explicitly indented dedent (min_indent > 0) MUST NOT be shifted!
        let res2 = HashEditTool
            .execute(
                &ctx,
                json!({
                    "path": "ledger.py",
                    "op": "replace",
                    "start_line": 4,
                    "start_hash": fresh_h4,
                    "replacement": "        self.seen.add(tx)"
                }),
                cancel,
            )
            .await
            .expect("exec2");
        assert!(!res2.is_error, "err2={}", res2.content);
        assert!(!res2.content.contains("preserved base indent"));
        assert!(
            std::fs::read_to_string(&file)
                .expect("read2")
                .contains("\n        self.seen.add(tx)\n")
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn apply_patch_rebases_fuzzy_indentation_delta_and_rejects_noop_edits() {
        let dir = std::env::temp_dir().join(format!("zenko_patch_indent_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("ledger.py");
        std::fs::write(
            &file,
            "class Ledger:\n    def transfer(self):\n        if bal >= cents:\n            self.balances[dst] += cents\n            return True\n",
        )
        .expect("write");

        let ctx = test_ctx(&dir);
        let cancel = CancellationToken::new();

        // Off-by-1 extra leading space copied from `read_file` separator (`13` vs actual `12` spaces)
        // must rebase cleanly back to `12` spaces without introducing Python IndentationError!
        let res = ApplyPatchTool
            .execute(
                &ctx,
                json!({
                    "path": "ledger.py",
                    "old_text": "             self.balances[dst] += cents",
                    "new_text": "             self.balances[dst] += cents\n             self.seen_tx_ids.add(tx_id)"
                }),
                cancel.clone(),
            )
            .await
            .expect("patch");
        assert!(!res.is_error, "err={}", res.content);
        let written = std::fs::read_to_string(&file).expect("read");
        assert!(
            written.contains("            self.balances[dst] += cents\n            self.seen_tx_ids.add(tx_id)\n"),
            "fuzzy match must preserve exact 12-space indent, got:\n{written}"
        );

        // No-op edit (`old_text == new_text`) must return clear diagnostic error instead of silent ok.
        let noop = ApplyPatchTool
            .execute(
                &ctx,
                json!({
                    "path": "ledger.py",
                    "old_text": "            return True",
                    "new_text": "            return True"
                }),
                cancel,
            )
            .await
            .expect("noop");
        assert!(noop.is_error, "no-op edit must error: {}", noop.content);
        assert!(noop.content.contains("no-op edit"), "msg={}", noop.content);

        // Missed block returns nearest hash-anchored recovery snippet so model fixes in 1 turn
        let miss = ApplyPatchTool
            .execute(
                &ctx,
                json!({
                    "path": "ledger.py",
                    "old_text": "            self.balances[dst] += amount_typo",
                    "new_text": "            self.balances[dst] += cents"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("miss");
        assert!(miss.is_error);
        assert!(
            miss.content.contains("Closest matching lines around L4")
                && miss.content.contains("self.balances[dst] += cents"),
            "miss error must include nearest hash-anchored recovery snippet: {}",
            miss.content
        );

        let _ = std::fs::remove_dir_all(dir);
    }
}
