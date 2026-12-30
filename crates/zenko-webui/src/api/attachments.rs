use super::*;
use axum::extract::ConnectInfo;
use axum::http::Extensions;
use base64::Engine as _;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use zenko_core::{
    CLIPBOARD_BRIDGE_TIMEOUT_SECS, CLIPBOARD_IMAGE_MIMES, CLIPBOARD_URI_TARGETS,
    COMPOSER_MAX_ATTACHMENTS, COMPOSER_MAX_FILE_BYTES, COMPOSER_MAX_INLINE_TEXT_CHARS,
    HTTP_PROXY_FORWARD_HEADERS, UserAttachment, UserAttachmentKind,
    WORKSPACE_FILE_SEARCH_DEFAULT_LIMIT, WORKSPACE_FILE_SEARCH_IGNORED_DIRS,
    WORKSPACE_FILE_SEARCH_MAX_LIMIT, WORKSPACE_FILE_SEARCH_MAX_SCAN, ZenkoConfig,
};

const CODE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "c", "cc", "cpp",
    "h", "hpp", "cs", "rb", "php", "swift", "zig", "sh", "bash", "zsh", "fish", "sql", "toml",
    "yaml", "yml", "json", "jsonc", "xml", "html", "htm", "css", "scss", "less", "vue", "svelte",
    "astro", "dockerfile", "makefile", "justfile", "nix", "lua", "r", "scala", "ex", "exs",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "mdx", "csv", "tsv", "log", "env", "ini", "cfg", "conf", "diff",
    "patch", "rst", "org", "tex", "svg",
];

#[derive(Debug, Clone, Deserialize)]
pub struct IncomingAttachment {
    pub name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub data_base64: Option<String>,
    #[serde(default)]
    pub text_content: Option<String>,
    #[serde(default)]
    pub workspace_path: Option<String>,
}

fn sanitize_segment(raw: &str, fallback: &str, max_len: usize) -> String {
    let trimmed = raw.trim();
    let mut out = String::with_capacity(trimmed.len().min(max_len));
    for ch in trimmed.chars() {
        if out.len() >= max_len {
            break;
        }
        let allowed = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_');
        if allowed {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    let cleaned = out.trim_matches('.').to_string();
    match cleaned.is_empty() {
        true => fallback.to_string(),
        false => cleaned,
    }
}

fn extension_lower(name: &str) -> String {
    FsPath::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn classify_kind(raw_kind: Option<&str>, mime: &str, name: &str) -> UserAttachmentKind {
    match raw_kind.map(str::trim) {
        Some("image") => return UserAttachmentKind::Image,
        Some("code") => return UserAttachmentKind::Code,
        Some("document") => return UserAttachmentKind::Document,
        Some("workspace_file") => return UserAttachmentKind::WorkspaceFile,
        Some("workspace_folder") => return UserAttachmentKind::WorkspaceFolder,
        _ => {}
    }
    if mime.starts_with("image/") {
        return UserAttachmentKind::Image;
    }
    let ext = extension_lower(name);
    if CODE_EXTENSIONS.contains(&ext.as_str()) {
        return UserAttachmentKind::Code;
    }
    UserAttachmentKind::Document
}

fn is_inline_text_eligible(mime: &str, name: &str) -> bool {
    if mime.starts_with("text/")
        || matches!(
            mime,
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/typescript"
                | "application/x-yaml"
                | "application/toml"
        )
    {
        return true;
    }
    let ext = extension_lower(name);
    CODE_EXTENSIONS.contains(&ext.as_str()) || TEXT_EXTENSIONS.contains(&ext.as_str())
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut count = 0usize;
    let mut end = text.len();
    for (idx, _) in text.char_indices() {
        if count == max_chars {
            end = idx;
            break;
        }
        count += 1;
    }
    match end < text.len() {
        true => format!("{}\n… [truncated]", &text[..end]),
        false => text.to_string(),
    }
}

fn strip_data_url_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    match trimmed.strip_prefix("data:") {
        Some(rest) => match rest.find(";base64,") {
            Some(pos) => &rest[(pos + ";base64,".len())..],
            None => trimmed,
        },
        None => trimmed,
    }
}

fn session_attachments_dir(cfg: &ZenkoConfig, session_id: &str) -> PathBuf {
    let sid_clean = sanitize_segment(session_id, "session", 80);
    cfg.resolved_data_dir().join("attachments").join(sid_clean)
}

fn resolve_workspace_candidate(workspace_root: &FsPath, raw_rel: &str) -> Option<(PathBuf, String)> {
    let trimmed = raw_rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    let root_canon = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let candidate = FsPath::new(trimmed);
    let joined = match candidate.is_absolute() {
        true => candidate.to_path_buf(),
        false => root_canon.join(candidate),
    };
    let canon = joined.canonicalize().ok()?;
    if !canon.starts_with(&root_canon) {
        return None;
    }
    let rel = canon
        .strip_prefix(&root_canon)
        .ok()
        .map(|p| p.display().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| ".".to_string());
    Some((canon, rel))
}

/// Validates and persists incoming composer attachments onto disk (for uploaded/pasted blobs)
/// or verifies canonical workspace-relative paths (for workspace file/folder picks).
pub fn materialize_incoming_attachments(
    cfg: &ZenkoConfig,
    session_id: &str,
    incoming: Vec<IncomingAttachment>,
) -> std::result::Result<Vec<UserAttachment>, String> {
    if incoming.is_empty() {
        return Ok(Vec::new());
    }
    if incoming.len() > COMPOSER_MAX_ATTACHMENTS {
        return Err(format!(
            "at most {COMPOSER_MAX_ATTACHMENTS} attachments allowed per message"
        ));
    }

    let workspace_root = cfg.resolved_workspace_dir();
    let dir = session_attachments_dir(cfg, session_id);
    let mut out = Vec::with_capacity(incoming.len());

    for item in incoming {
        let id = new_id();
        let display_name = {
            let trimmed = item.name.trim();
            match trimmed.is_empty() {
                true => "attachment".to_string(),
                false => trimmed.chars().take(160).collect(),
            }
        };

        // Case 1: Workspace file or folder reference picked from folder search
        if let Some(ws_raw) = item
            .workspace_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Some((canon, rel)) = resolve_workspace_candidate(&workspace_root, ws_raw) else {
                return Err(format!(
                    "workspace attachment `{ws_raw}` is outside the active workspace or does not exist"
                ));
            };
            let meta = std::fs::metadata(&canon)
                .map_err(|e| format!("failed to inspect workspace path `{rel}`: {e}"))?;
            let is_dir = meta.is_dir();
            let kind = match is_dir {
                true => UserAttachmentKind::WorkspaceFolder,
                false => UserAttachmentKind::WorkspaceFile,
            };
            let mime = match is_dir {
                true => "inode/directory".to_string(),
                false => mime_guess::from_path(&canon)
                    .first_or_octet_stream()
                    .essence_str()
                    .to_string(),
            };
            let text_excerpt = if !is_dir
                && meta.len() as usize <= COMPOSER_MAX_FILE_BYTES
                && is_inline_text_eligible(&mime, &display_name)
            {
                std::fs::read(&canon)
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok())
                    .map(|s| truncate_chars(&s, COMPOSER_MAX_INLINE_TEXT_CHARS))
            } else {
                None
            };

            let saved_path = match mime.starts_with("image/") && !is_dir {
                true => Some(canon.display().to_string()),
                false => None,
            };
            out.push(UserAttachment {
                id,
                name: display_name,
                mime_type: mime,
                size_bytes: match is_dir {
                    true => 0,
                    false => meta.len(),
                },
                kind,
                saved_path,
                workspace_path: Some(rel),
                preview_url: None,
                text_excerpt,
            });
            continue;
        }

        // Case 2: Uploaded / pasted binary or text file
        let inferred_mime = match item.mime_type.trim().is_empty() {
            true => mime_guess::from_path(&display_name)
                .first_or_octet_stream()
                .essence_str()
                .to_string(),
            false => item.mime_type.trim().to_string(),
        };
        let kind = classify_kind(item.kind.as_deref(), &inferred_mime, &display_name);

        let raw_bytes: Vec<u8> = if let Some(b64_raw) = item.data_base64.as_deref() {
            let cleaned = strip_data_url_prefix(b64_raw);
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(cleaned)
                .map_err(|e| format!("invalid base64 payload for `{display_name}`: {e}"))?;
            if decoded.len() > COMPOSER_MAX_FILE_BYTES {
                return Err(format!(
                    "attachment `{display_name}` exceeds {} MiB limit",
                    COMPOSER_MAX_FILE_BYTES / (1024 * 1024)
                ));
            }
            decoded
        } else if let Some(text) = item.text_content.as_deref() {
            let bytes = text.as_bytes();
            if bytes.len() > COMPOSER_MAX_FILE_BYTES {
                return Err(format!(
                    "attachment `{display_name}` exceeds {} MiB limit",
                    COMPOSER_MAX_FILE_BYTES / (1024 * 1024)
                ));
            }
            bytes.to_vec()
        } else {
            return Err(format!(
                "attachment `{display_name}` must provide file data or a workspace path"
            ));
        };

        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to prepare attachment directory: {e}"))?;
        let safe_base = sanitize_segment(&display_name, "file", 96);
        let stored_name = format!("{id}_{safe_base}");
        let dest = dir.join(&stored_name);
        std::fs::write(&dest, &raw_bytes)
            .map_err(|e| format!("failed to persist attachment `{display_name}`: {e}"))?;

        let text_excerpt = if let Some(explicit_text) = item.text_content.as_deref()
            && !explicit_text.trim().is_empty()
        {
            Some(truncate_chars(explicit_text, COMPOSER_MAX_INLINE_TEXT_CHARS))
        } else if kind != UserAttachmentKind::Image
            && is_inline_text_eligible(&inferred_mime, &display_name)
        {
            std::str::from_utf8(&raw_bytes)
                .ok()
                .map(|s| truncate_chars(s, COMPOSER_MAX_INLINE_TEXT_CHARS))
        } else {
            None
        };

        let size_bytes = match raw_bytes.is_empty() {
            true => item.size_bytes,
            false => raw_bytes.len() as u64,
        };
        let preview_url = format!(
            "/api/sessions/{}/attachments/{}",
            sanitize_segment(session_id, "session", 80),
            stored_name
        );

        out.push(UserAttachment {
            id,
            name: display_name,
            mime_type: inferred_mime,
            size_bytes,
            kind,
            saved_path: Some(dest.display().to_string()),
            workspace_path: None,
            preview_url: Some(preview_url),
            text_excerpt,
        });
    }

    Ok(out)
}

pub async fn api_get_session_attachment(
    State(state): State<WebState>,
    Path((session_id, file_name)): Path<(String, String)>,
) -> Response {
    let trimmed = file_name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid attachment filename" })),
        )
            .into_response();
    }
    let cfg = state.runtime.config();
    let dir = session_attachments_dir(&cfg, &session_id);
    let path = dir.join(trimmed);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "attachment not found" })),
        )
            .into_response();
    };
    let safe_download_name: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut builder = axum::response::Response::builder()
        .status(StatusCode::OK)
        .header(header::CACHE_CONTROL, "private, max-age=3600")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'");

    // Only magic-byte-verified raster images may render inline; all other uploads (including
    // HTML, SVG, XML, JS) are forced to download so same-origin stored XSS cannot execute.
    if let Some((_, raster_mime)) = super::ui_models::detect_image_format(&bytes) {
        builder = builder.header(header::CONTENT_TYPE, raster_mime);
    } else {
        let guessed = mime_guess::from_path(&path)
            .first_or_octet_stream()
            .essence_str()
            .to_string();
        let lower = guessed.to_ascii_lowercase();
        let effective_mime = if lower.contains("html")
            || lower.contains("svg")
            || lower.contains("xml")
            || lower.contains("javascript")
            || lower.contains("ecmascript")
        {
            "application/octet-stream"
        } else {
            guessed.as_str()
        };
        builder = builder
            .header(header::CONTENT_TYPE, effective_mime)
            .header(
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{safe_download_name}\""),
            );
    }

    builder
        .body(axum::body::Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[derive(Deserialize, Default)]
pub struct WorkspaceFilesQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(serde::Serialize)]
struct WorkspaceFileHit {
    path: String,
    name: String,
    is_dir: bool,
    size_bytes: u64,
    ext: String,
    #[serde(skip_serializing)]
    rank: u8,
}

fn score_match(query_lower: &str, name_lower: &str, path_lower: &str) -> Option<u8> {
    if query_lower.is_empty() {
        return Some(3);
    }
    if name_lower == query_lower {
        return Some(0);
    }
    if name_lower.starts_with(query_lower) {
        return Some(1);
    }
    if name_lower.contains(query_lower) {
        return Some(2);
    }
    if path_lower.contains(query_lower) {
        return Some(3);
    }
    None
}

pub async fn api_search_workspace_files(
    State(state): State<WebState>,
    Query(q): Query<WorkspaceFilesQuery>,
) -> Response {
    let cfg = state.runtime.config();
    let root = cfg.resolved_workspace_dir();
    let query_lower = q
        .q
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    let limit = q
        .limit
        .unwrap_or(WORKSPACE_FILE_SEARCH_DEFAULT_LIMIT)
        .clamp(1, WORKSPACE_FILE_SEARCH_MAX_LIMIT);
    let kind_filter = q.kind.as_deref().map(str::trim).unwrap_or("all").to_string();

    let root_for_task = root.clone();
    let res = tokio::task::spawn_blocking(move || {
        scan_workspace_files(&root_for_task, &query_lower, &kind_filter, limit)
    })
    .await;

    match res {
        Ok(entries) => Json(json!({
            "root": root.display().to_string(),
            "entries": entries,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("workspace scan failed: {e}") })),
        )
            .into_response(),
    }
}

fn scan_workspace_files(
    root: &FsPath,
    query_lower: &str,
    kind_filter: &str,
    limit: usize,
) -> Vec<WorkspaceFileHit> {
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));
    let mut hits: Vec<WorkspaceFileHit> = Vec::new();
    let mut scanned = 0usize;

    while let Some((dir, depth)) = queue.pop_front() {
        if scanned >= WORKSPACE_FILE_SEARCH_MAX_SCAN || depth > 7 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|a| a.file_name());
        for dent in entries {
            if scanned >= WORKSPACE_FILE_SEARCH_MAX_SCAN {
                break;
            }
            scanned += 1;
            let name = dent.file_name().to_string_lossy().to_string();
            let Ok(ft) = dent.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let is_dir = ft.is_dir();
            if is_dir && WORKSPACE_FILE_SEARCH_IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            let full = dent.path();
            if is_dir {
                queue.push_back((full.clone(), depth + 1));
            }
            let include_kind = match kind_filter {
                "files" => !is_dir,
                "dirs" => is_dir,
                _ => true,
            };
            if !include_kind {
                continue;
            }
            let rel = full
                .strip_prefix(root)
                .unwrap_or(&full)
                .display()
                .to_string();
            let name_lower = name.to_ascii_lowercase();
            let rel_lower = rel.to_ascii_lowercase();
            if let Some(rank) = score_match(query_lower, &name_lower, &rel_lower) {
                let size_bytes = match is_dir {
                    true => 0,
                    false => dent.metadata().map(|m| m.len()).unwrap_or(0),
                };
                let ext = match is_dir {
                    true => String::new(),
                    false => extension_lower(&name),
                };
                hits.push(WorkspaceFileHit {
                    path: rel,
                    name,
                    is_dir,
                    size_bytes,
                    ext,
                    rank,
                });
            }
        }
    }

    hits.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.path.len().cmp(&b.path.len()))
            .then_with(|| a.path.cmp(&b.path))
    });
    hits.truncate(limit);
    hits
}

// ─── Loopback-Guarded Native Desktop Clipboard Bridge (PDFs, Images, Files) ──

#[derive(Deserialize, Default)]
pub struct ClipboardReadReq {
    #[serde(default)]
    pub max_items: Option<usize>,
    #[serde(default)]
    pub uri_hints: Vec<String>,
    #[serde(default)]
    pub path_hints: Vec<String>,
    #[serde(default)]
    pub allow_text_fallback: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClipboardAttachmentPayload {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub kind: &'static str,
    pub data_base64: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    pub source: &'static str,
}

#[derive(Debug, Default, serde::Serialize)]
struct ClipboardReadOutcome {
    items: Vec<ClipboardAttachmentPayload>,
    rejected: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback_text: Option<String>,
}

const CLIPBOARD_TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
];
const CLIPBOARD_TEXT_FALLBACK_MAX_BYTES: usize = 64 * 1024;

struct ClipboardBackend {
    program: &'static str,
    list_args: &'static [&'static str],
    read_prefix: &'static [&'static str],
}

const WAYLAND_CLIPBOARD_BACKEND: ClipboardBackend = ClipboardBackend {
    program: "wl-paste",
    list_args: &["--list-types"],
    read_prefix: &["--type"],
};

const X11_CLIPBOARD_BACKEND: ClipboardBackend = ClipboardBackend {
    program: "xclip",
    list_args: &["-selection", "clipboard", "-o", "-t", "TARGETS"],
    read_prefix: &["-selection", "clipboard", "-o", "-t"],
};

fn is_loopback_clipboard_request(connect_info: Option<SocketAddr>, headers: &HeaderMap) -> bool {
    if HTTP_PROXY_FORWARD_HEADERS
        .iter()
        .any(|h| headers.contains_key(*h))
    {
        return false;
    }
    match connect_info {
        Some(addr) => addr.ip().is_loopback(),
        #[cfg(test)]
        None => headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(|raw| {
                let host = raw
                    .trim()
                    .strip_prefix('[')
                    .and_then(|s| s.split(']').next())
                    .unwrap_or_else(|| raw.trim().split(':').next().unwrap_or(""));
                matches!(
                    host.to_ascii_lowercase().as_str(),
                    "localhost" | "127.0.0.1" | "::1"
                )
            })
            .unwrap_or(false),
        #[cfg(not(test))]
        None => false,
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_percent_uri_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("file://localhost/")
        .map(|s| format!("/{s}"))
        .or_else(|| trimmed.strip_prefix("file:///").map(|s| format!("/{s}")))?;
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            decoded.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let path_str = String::from_utf8(decoded).ok()?;
    let path = PathBuf::from(path_str);
    match path.is_absolute() {
        true => Some(path),
        false => None,
    }
}

fn decode_local_path_hint(raw: &str) -> Option<PathBuf> {
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('\'') && trimmed.ends_with('\''))
            || (trimmed.starts_with('"') && trimmed.ends_with('"')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    if trimmed.is_empty() {
        return None;
    }
    if let Some(uri_path) = decode_percent_uri_path(trimmed) {
        return Some(uri_path);
    }
    if let Some(rel) = trimmed.strip_prefix("~/") {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let candidate = home.join(rel);
        return match candidate.is_absolute() {
            true => Some(candidate),
            false => None,
        };
    }
    let path = PathBuf::from(trimmed);
    match path.is_absolute() {
        true => Some(path),
        false => None,
    }
}

fn parse_clipboard_uri_payload(raw_bytes: &[u8]) -> Vec<PathBuf> {
    let text = String::from_utf8_lossy(raw_bytes);
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || matches!(trimmed, "copy" | "cut")
        {
            continue;
        }
        if let Some(path) = decode_local_path_hint(trimmed)
            && !out.contains(&path)
        {
            out.push(path);
        }
    }
    out
}

fn attachment_kind_str(kind: UserAttachmentKind) -> &'static str {
    match kind {
        UserAttachmentKind::Image => "image",
        UserAttachmentKind::Code => "code",
        UserAttachmentKind::Document => "document",
        UserAttachmentKind::WorkspaceFile => "workspace_file",
        UserAttachmentKind::WorkspaceFolder => "workspace_folder",
    }
}

fn read_local_files_to_clipboard_payloads(
    paths: &[PathBuf],
    max_items: usize,
) -> ClipboardReadOutcome {
    let mut outcome = ClipboardReadOutcome::default();
    let limit = max_items.clamp(1, COMPOSER_MAX_ATTACHMENTS);

    for path in paths {
        if outcome.items.len() >= limit {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            outcome.rejected.push(format!(
                "Limit of {COMPOSER_MAX_ATTACHMENTS} attachments reached ({name} skipped)."
            ));
            continue;
        }
        let Ok(meta) = std::fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("pasted-file")
            .to_string();
        if meta.len() as usize > COMPOSER_MAX_FILE_BYTES {
            outcome.rejected.push(format!(
                "{name} exceeds {} MB limit.",
                COMPOSER_MAX_FILE_BYTES / (1024 * 1024)
            ));
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            outcome.rejected.push(format!("Could not read {name}."));
            continue;
        };
        let mime_type = mime_guess::from_path(path)
            .first_or_octet_stream()
            .essence_str()
            .to_string();
        let kind = classify_kind(None, &mime_type, &name);
        let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let preview_url = match kind == UserAttachmentKind::Image {
            true => Some(format!("data:{mime_type};base64,{data_base64}")),
            false => None,
        };
        let text_content = match kind != UserAttachmentKind::Image
            && is_inline_text_eligible(&mime_type, &name)
        {
            true => std::str::from_utf8(&bytes)
                .ok()
                .map(|s| truncate_chars(s, COMPOSER_MAX_INLINE_TEXT_CHARS)),
            false => None,
        };
        outcome.items.push(ClipboardAttachmentPayload {
            id: format!("clip_{}", new_id()),
            name,
            mime_type,
            size_bytes: bytes.len() as u64,
            kind: attachment_kind_str(kind),
            data_base64,
            text_content,
            preview_url,
            source: "paste",
        });
    }

    outcome
}

async fn run_clipboard_cmd(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(
        Duration::from_secs(CLIPBOARD_BRIDGE_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .ok()?
    .ok()?;
    match output.status.success() && !output.stdout.is_empty() {
        true => Some(output.stdout),
        false => None,
    }
}

async fn read_native_clipboard_attachments(
    max_items: usize,
    allow_text_fallback: bool,
) -> ClipboardReadOutcome {
    let backends: [&ClipboardBackend; 2] = match std::env::var_os("WAYLAND_DISPLAY").is_some() {
        true => [&WAYLAND_CLIPBOARD_BACKEND, &X11_CLIPBOARD_BACKEND],
        false => [&X11_CLIPBOARD_BACKEND, &WAYLAND_CLIPBOARD_BACKEND],
    };

    for backend in backends {
        let Some(targets_raw) = run_clipboard_cmd(backend.program, backend.list_args).await else {
            continue;
        };
        let targets: Vec<String> = String::from_utf8_lossy(&targets_raw)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        // 1. Copied local files from Linux file managers (PDFs, images, docs, code)
        for uri_target in CLIPBOARD_URI_TARGETS {
            if targets.iter().any(|t| t.eq_ignore_ascii_case(uri_target)) {
                let mut args: Vec<&str> = backend.read_prefix.to_vec();
                args.push(uri_target);
                if let Some(raw) = run_clipboard_cmd(backend.program, &args).await {
                    let paths = parse_clipboard_uri_payload(&raw);
                    if !paths.is_empty() {
                        let outcome = tokio::task::spawn_blocking(move || {
                            read_local_files_to_clipboard_payloads(&paths, max_items)
                        })
                        .await
                        .unwrap_or_default();
                        if !outcome.items.is_empty() || !outcome.rejected.is_empty() {
                            return outcome;
                        }
                    }
                }
            }
        }

        // 2. Copied screenshots / raster images when WebKitGTK omits `clipboardData.files`
        for (mime, ext) in CLIPBOARD_IMAGE_MIMES {
            if targets.iter().any(|t| t.eq_ignore_ascii_case(mime)) {
                let mut args: Vec<&str> = backend.read_prefix.to_vec();
                args.push(mime);
                if let Some(bytes) = run_clipboard_cmd(backend.program, &args).await {
                    if bytes.len() > COMPOSER_MAX_FILE_BYTES {
                        return ClipboardReadOutcome {
                            items: Vec::new(),
                            rejected: vec![format!(
                                "Pasted image exceeds {} MB limit.",
                                COMPOSER_MAX_FILE_BYTES / (1024 * 1024)
                            )],
                            fallback_text: None,
                        };
                    }
                    let data_base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    let preview_url = format!("data:{mime};base64,{data_base64}");
                    return ClipboardReadOutcome {
                        items: vec![ClipboardAttachmentPayload {
                            id: format!("clip_{}", new_id()),
                            name: format!("pasted-image.{ext}"),
                            mime_type: (*mime).to_string(),
                            size_bytes: bytes.len() as u64,
                            kind: "image",
                            data_base64,
                            text_content: None,
                            preview_url: Some(preview_url),
                            source: "paste",
                        }],
                        rejected: Vec::new(),
                        fallback_text: None,
                    };
                }
            }
        }

        // 3. When WebKitGTK reports empty `clipboardData` on a plain-text copy, check whether
        //    the clipboard's text target is actually local file path(s) (attach them!) or normal text.
        if allow_text_fallback {
            for text_mime in CLIPBOARD_TEXT_MIMES {
                if targets.iter().any(|t| t.eq_ignore_ascii_case(text_mime)) {
                    let mut args: Vec<&str> = backend.read_prefix.to_vec();
                    args.push(text_mime);
                    if let Some(raw) = run_clipboard_cmd(backend.program, &args).await {
                        let paths = parse_clipboard_uri_payload(&raw);
                        if !paths.is_empty() {
                            let outcome = tokio::task::spawn_blocking(move || {
                                read_local_files_to_clipboard_payloads(&paths, max_items)
                            })
                            .await
                            .unwrap_or_default();
                            if !outcome.items.is_empty() || !outcome.rejected.is_empty() {
                                return outcome;
                            }
                        }
                        let capped = &raw[..raw.len().min(CLIPBOARD_TEXT_FALLBACK_MAX_BYTES)];
                        if let Ok(text) = std::str::from_utf8(capped)
                            && !text.is_empty()
                        {
                            return ClipboardReadOutcome {
                                items: Vec::new(),
                                rejected: Vec::new(),
                                fallback_text: Some(text.to_string()),
                            };
                        }
                    }
                }
            }
        }
    }

    ClipboardReadOutcome::default()
}

pub async fn api_read_clipboard_attachments(
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<ClipboardReadReq>,
) -> Response {
    let peer_addr = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    if !is_loopback_clipboard_request(peer_addr, &headers) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "clipboard bridge is restricted to local desktop sessions" })),
        )
            .into_response();
    }

    let max_items = req
        .max_items
        .unwrap_or(COMPOSER_MAX_ATTACHMENTS)
        .clamp(1, COMPOSER_MAX_ATTACHMENTS);

    // Priority 1: If the WebView supplied `file://` URI or local path hints, resolve existing files directly.
    let mut hinted_paths: Vec<PathBuf> = Vec::new();
    for raw in req.uri_hints.iter().chain(req.path_hints.iter()) {
        if let Some(p) = decode_local_path_hint(raw)
            && !hinted_paths.contains(&p)
        {
            hinted_paths.push(p);
        }
    }
    if !hinted_paths.is_empty() {
        let outcome = tokio::task::spawn_blocking(move || {
            read_local_files_to_clipboard_payloads(&hinted_paths, max_items)
        })
        .await
        .unwrap_or_default();
        if !outcome.items.is_empty() || !outcome.rejected.is_empty() {
            return Json(outcome).into_response();
        }
    }

    // Priority 2: Read native OS clipboard (Wayland `wl-paste` / X11 `xclip`) for copied files or screenshots.
    let outcome = read_native_clipboard_attachments(max_items, req.allow_text_fallback).await;
    Json(outcome).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_and_materialize_attachments_and_search_workspace() {
        let dir = std::env::temp_dir().join(format!("zenko_att_test_{}", new_id()));
        let ws = dir.join("ws");
        let _ = std::fs::create_dir_all(ws.join("src"));
        let _ = std::fs::write(ws.join("src/app.ts"), "export const answer = 42;\n");

        let mut cfg = ZenkoConfig::default();
        cfg.general.data_dir = dir.join("data").display().to_string();
        cfg.general.workspace_dir = ws.display().to_string();

        // 1. Pasted PNG base64 upload + workspace file reference
        let png_b64 = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nfake");
        let out = materialize_incoming_attachments(
            &cfg,
            "sess_123",
            vec![
                IncomingAttachment {
                    name: "../evil screenshot.png".into(),
                    mime_type: "image/png".into(),
                    size_bytes: 12,
                    kind: Some("image".into()),
                    data_base64: Some(format!("data:image/png;base64,{png_b64}")),
                    text_content: None,
                    workspace_path: None,
                },
                IncomingAttachment {
                    name: "app.ts".into(),
                    mime_type: "text/typescript".into(),
                    size_bytes: 0,
                    kind: Some("workspace_file".into()),
                    data_base64: None,
                    text_content: None,
                    workspace_path: Some("src/app.ts".into()),
                },
            ],
        )
        .expect("materialize attachments");

        assert_eq!(out.len(), 2);
        assert_eq!(out[0].kind, UserAttachmentKind::Image);
        assert!(out[0].saved_path.is_some());
        assert!(out[0]
            .preview_url
            .as_deref()
            .is_some_and(|u| u.starts_with("/api/sessions/sess_123/attachments/")));
        assert_eq!(out[1].kind, UserAttachmentKind::WorkspaceFile);
        assert_eq!(out[1].workspace_path.as_deref(), Some("src/app.ts"));
        assert!(out[1]
            .text_excerpt
            .as_deref()
            .is_some_and(|t| t.contains("answer = 42")));

        // 2. Reject path traversal outside workspace
        let err = materialize_incoming_attachments(
            &cfg,
            "sess_123",
            vec![IncomingAttachment {
                name: "passwd".into(),
                mime_type: String::new(),
                size_bytes: 0,
                kind: Some("workspace_file".into()),
                data_base64: None,
                text_content: None,
                workspace_path: Some("../../../etc/passwd".into()),
            }],
        );
        assert!(err.is_err());

        // 3. Workspace file search finds src and src/app.ts
        let hits = scan_workspace_files(&ws, "app", "all", 20);
        assert!(hits.iter().any(|h| h.path == "src/app.ts" && !h.is_dir));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clipboard_uri_decoding_and_local_file_payload_materialization() {
        let dir = std::env::temp_dir().join(format!("zenko_clip_test_{}", new_id()));
        let sub = dir.join("my docs");
        std::fs::create_dir_all(&sub).expect("mkdir");
        let pdf = sub.join("report final.pdf");
        let png = sub.join("shot.png");
        let rs = sub.join("demo.rs");
        std::fs::write(&pdf, b"%PDF-1.7\nfake-pdf-body").expect("write pdf");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nfake-png").expect("write png");
        std::fs::write(&rs, "fn main() {}\n").expect("write rs");

        let enc_dir = dir.display().to_string();
        let gnome_payload = format!(
            "copy\nfile://{enc_dir}/my%20docs/report%20final.pdf\r\nfile://localhost{enc_dir}/my%20docs/shot.png\n# comment\nhttps://example.com/skip.pdf\nfile://{enc_dir}/my%20docs/demo.rs\n"
        );
        let parsed = parse_clipboard_uri_payload(gnome_payload.as_bytes());
        assert_eq!(parsed, vec![pdf.clone(), png.clone(), rs.clone()]);
        assert!(decode_percent_uri_path("https://example.com/a.pdf").is_none());
        assert_eq!(
            decode_local_path_hint(&format!("'{}'", pdf.display())),
            Some(pdf.clone())
        );
        assert_eq!(
            decode_local_path_hint(&format!("\"{}\"", png.display())),
            Some(png.clone())
        );

        let outcome = read_local_files_to_clipboard_payloads(&parsed, 8);
        assert!(outcome.rejected.is_empty());
        assert_eq!(outcome.items.len(), 3);
        assert_eq!(outcome.items[0].name, "report final.pdf");
        assert_eq!(outcome.items[0].mime_type, "application/pdf");
        assert_eq!(outcome.items[0].kind, "document");
        assert!(outcome.items[0].preview_url.is_none());
        assert_eq!(outcome.items[1].name, "shot.png");
        assert_eq!(outcome.items[1].kind, "image");
        assert!(outcome.items[1]
            .preview_url
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/png;base64,")));
        assert_eq!(outcome.items[2].kind, "code");
        assert!(outcome.items[2]
            .text_content
            .as_deref()
            .is_some_and(|s| s.contains("fn main()")));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
