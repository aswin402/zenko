//! Pure-Rust ZCraft live document download, PNG page/slide preview, and QA gate API routes.
//!
//! Security invariants:
//! - Strictly jailed inside active `workspace_dir` or `hub_dir` (canonicalized, symlink escape denied)
//! - Bounded file size (`MAX_DOC_FILE_BYTES`) and bounded render DPI (`72..=180`)
//! - Strict `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`,
//!   and `Content-Disposition: attachment` on downloads (zero stored-XSS exposure)

use super::*;
use axum::body::Bytes;
use axum::extract::ConnectInfo;
use axum::http::{Extensions, HeaderMap};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Component, Path as StdPath, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::watch;
use zenko_zcraft::constants::MAX_DOC_FILE_BYTES;
use zenko_zcraft::{
    DocxCreateSpec, ImagePageInput, PdfCreateSpec, PdfProtectRequest, PdfStampRequest,
    PptxCreateSpec, PptxPdfExportMode, RenderedPagePng, TemplateFormat, XlsxStreamRequest,
    build_docx_bytes, build_pdf_bytes, build_pptx_bytes, compile_docx_from_template,
    compile_pdf_from_template, compile_pptx_from_template, compress_pdf_bytes,
    convert_bytes_to_markdown, csv_to_xlsx_bytes, docx_to_pdf_bytes, images_to_pdf_bytes,
    inspect_docx_bytes, inspect_pdf_bytes, inspect_pptx_bytes, inspect_xlsx_bytes,
    list_pdf_annotations_bytes, list_pdf_bookmarks_bytes, list_pdf_forms_bytes, list_templates,
    list_zcraft_themes, organize_pdf_bytes, pptx_to_pdf_bytes, pptx_to_pdf_with_mode,
    protect_pdf_bytes, read_xlsx_range_bytes, redact_pdf_bytes, render_pdf_arc_pages_to_png,
    run_zcraft_qa_gate, sanitize_pdf_bytes, stamp_pdf_bytes, stream_xlsx_rows_bytes,
    xlsx_to_pdf_bytes,
};

#[derive(Deserialize, Default)]
pub struct ZCraftFileQuery {
    pub path: String,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub dpi: Option<f32>,
    #[serde(default)]
    pub pdf_a: Option<bool>,
    #[serde(default)]
    pub sheet: Option<String>,
    #[serde(default)]
    pub range: Option<String>,
    #[serde(default)]
    pub range_only: Option<bool>,
    #[serde(default)]
    pub inline: Option<bool>,
}

const ZCRAFT_PREVIEWABLE_EXTS: &[&str] = &["pdf", "docx", "xlsx", "pptx"];
const ZCRAFT_OPENABLE_EXTS: &[&str] = &[
    "pdf", "docx", "doc", "odt", "rtf", "xlsx", "xls", "ods", "csv", "tsv", "pptx", "ppt", "odp",
    "md", "markdown", "txt", "json", "yaml", "yml", "toml", "xml", "html", "tex", "epub", "ipynb",
    "png", "jpg", "jpeg", "webp", "gif", "apng", "svg", "tif", "tiff", "dng", "hdr", "cube", "mp3",
    "wav",
    "ogg", "opus", "flac",
    "m4a", "aac", "mp4", "m4v", "webm", "mov", "mkv", "otio", "edl", "fcpxml", "srt", "vtt", "glb",
    "gltf", "obj", "mtl", "mtlx",
    "stl", "3mf", "zip",
];
const ZCRAFT_URI_PREFIXES: &[&str] = &["file://localhost", "file://", "sandbox:", "computer://"];
const PROXY_FORWARD_HEADERS: &[&str] = &[
    "x-forwarded-for",
    "forwarded",
    "cf-connecting-ip",
    "true-client-ip",
];

pub(crate) fn has_parent_dir_component(rel: &str) -> bool {
    StdPath::new(rel)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_path(raw: &str) -> String {
    if !raw.as_bytes().contains(&b'%') {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

fn normalize_raw_zcraft_path(raw: &str) -> String {
    let mut cur = raw.trim();
    let mut stripped_uri = false;
    for prefix in ZCRAFT_URI_PREFIXES {
        if let Some(rest) = cur.strip_prefix(prefix) {
            cur = rest;
            stripped_uri = true;
            break;
        }
    }
    if stripped_uri {
        if let Some((path_only, _)) = cur.split_once(['?', '#']) {
            cur = path_only;
        }
    }
    let decoded = percent_decode_path(cur);
    let trimmed = decoded.trim();
    if let Some(rest) = trimmed.strip_prefix("/hub:") {
        return format!("hub:{rest}");
    }
    trimmed.to_string()
}

fn canonicalize_jailed_file(
    base_dir: &StdPath,
    rel: &str,
) -> std::result::Result<(PathBuf, String), (StatusCode, Json<Value>)> {
    let base_canon = std::fs::canonicalize(base_dir).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "root directory not available" })),
        )
    })?;
    let candidate = base_canon.join(rel);
    let canon = std::fs::canonicalize(&candidate).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "document not found" })),
        )
    })?;
    if !canon.starts_with(&base_canon) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "symlink escape outside jail rejected" })),
        ));
    }
    if !canon.is_file() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "path is not a regular file" })),
        ));
    }
    let name = canon
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document")
        .to_string();
    Ok((canon, name))
}

pub(crate) fn resolve_jailed_zcraft_path(
    state: &WebState,
    raw_path: &str,
) -> std::result::Result<(PathBuf, String), (StatusCode, Json<Value>)> {
    let normalized = normalize_raw_zcraft_path(raw_path);
    let trimmed = normalized.as_str();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing or invalid `path` parameter" })),
        ));
    }

    let cfg = state.runtime.config();
    let workspace_root = std::path::PathBuf::from(&cfg.general.workspace_dir);
    let hub_root = cfg.resolved_hub_dir();

    if let Some(rest) = trimmed
        .strip_prefix("hub:")
        .or_else(|| trimmed.strip_prefix("hub/"))
    {
        let rel = rest.trim_start_matches('/');
        if rel.is_empty() || has_parent_dir_component(rel) {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "path traversal rejected" })),
            ));
        }
        return canonicalize_jailed_file(&hub_root, rel);
    }

    if StdPath::new(trimmed).is_absolute() {
        let p = PathBuf::from(trimmed);
        // Absolute path is only permitted if canonicalized strictly under workspace_root or hub_root
        let canon = std::fs::canonicalize(&p).map_err(|_| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "document not found" })),
            )
        })?;
        let ws_canon = std::fs::canonicalize(&workspace_root).ok();
        let hub_canon = std::fs::canonicalize(&hub_root).ok();
        let allowed = ws_canon.as_ref().is_some_and(|w| canon.starts_with(w))
            || hub_canon.as_ref().is_some_and(|h| canon.starts_with(h));
        if !allowed {
            return Err((
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "path lies outside workspace and hub jail" })),
            ));
        }
        if !canon.is_file() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "path is not a regular file" })),
            ));
        }
        let name = canon
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document")
            .to_string();
        return Ok((canon, name));
    }

    let rel = trimmed.trim_start_matches("./");
    if rel.is_empty() || has_parent_dir_component(rel) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "path traversal rejected" })),
        ));
    }

    // Check active workspace first, then ZCraft, ZStudio & ZData vaults, then Hub root.
    let roots = [
        workspace_root,
        hub_root.join(zenko_core::HUB_SUBDIR_ZCRAFT),
        hub_root.join(zenko_core::HUB_SUBDIR_ZSTUDIO),
        hub_root.join(zenko_core::HUB_SUBDIR_ZDATA),
        hub_root,
    ];
    let mut last_err = (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "document not found" })),
    );
    for root in &roots {
        match canonicalize_jailed_file(root, rel) {
            Ok(found) => return Ok(found),
            Err((StatusCode::FORBIDDEN, body)) => return Err((StatusCode::FORBIDDEN, body)),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

#[cfg(test)]
fn is_loopback_host_header(headers: &HeaderMap) -> bool {
    let Some(raw) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let trimmed = raw.trim();
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        trimmed.split(':').next().unwrap_or("")
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

fn is_loopback_request(connect_info: Option<SocketAddr>, headers: &HeaderMap) -> bool {
    if PROXY_FORWARD_HEADERS
        .iter()
        .any(|h| headers.contains_key(*h))
    {
        return false;
    }
    match connect_info {
        Some(addr) => addr.ip().is_loopback(),
        #[cfg(test)]
        None => is_loopback_host_header(headers),
        #[cfg(not(test))]
        None => false,
    }
}

fn shorten_home_dir(path: &StdPath) -> String {
    let rendered = path.display().to_string();
    if let Ok(home) = std::env::var("HOME") {
        let home_trimmed = home.trim_end_matches('/');
        if !home_trimmed.is_empty() {
            if rendered == home_trimmed {
                return "~".to_string();
            }
            if let Some(rest) = rendered.strip_prefix(home_trimmed) {
                if rest.starts_with('/') {
                    return format!("~{rest}");
                }
            }
        }
    }
    rendered
}

pub(crate) fn resolve_hub_ref(state: &WebState, canon: &StdPath) -> Option<String> {
    let hub_canon = std::fs::canonicalize(state.runtime.config().resolved_hub_dir()).ok()?;
    let rel = canon.strip_prefix(&hub_canon).ok()?;
    Some(format!("hub:{}", rel.display()))
}

async fn read_jailed_bytes_with_key(
    path: &StdPath,
) -> std::result::Result<(Vec<u8>, DocVersionKey), (StatusCode, Json<Value>)> {
    let mut file = tokio::fs::File::open(path).await.map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "document not found" })),
        )
    })?;
    let meta = file.metadata().await.map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "document not found" })),
        )
    })?;
    if meta.len() > MAX_DOC_FILE_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "error": format!(
                    "document exceeds {} MiB ZCraft size cap",
                    MAX_DOC_FILE_BYTES / (1024 * 1024)
                )
            })),
        ));
    }
    let mut buf = Vec::with_capacity((meta.len() as usize).min(256 * 1024));
    let mut limited = (&mut file).take(MAX_DOC_FILE_BYTES.saturating_add(1));
    limited.read_to_end(&mut buf).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to read document" })),
        )
    })?;
    if (buf.len() as u64) > MAX_DOC_FILE_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "error": format!(
                    "document exceeds {} MiB ZCraft size cap",
                    MAX_DOC_FILE_BYTES / (1024 * 1024)
                )
            })),
        ));
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let doc_key = DocVersionKey {
        path: path.to_path_buf(),
        mtime_ns,
        len: buf.len() as u64,
    };
    Ok((buf, doc_key))
}

pub(crate) async fn read_jailed_bytes(path: &StdPath) -> std::result::Result<Vec<u8>, (StatusCode, Json<Value>)> {
    read_jailed_bytes_with_key(path).await.map(|(b, _)| b)
}

pub(crate) async fn write_jailed_file_no_symlink(
    dir_canon: &StdPath,
    safe_name: &str,
    bytes: &[u8],
) -> std::result::Result<PathBuf, (StatusCode, Json<Value>)> {
    let final_path = dir_canon.join(safe_name);
    if let Ok(meta) = tokio::fs::symlink_metadata(&final_path).await
        && meta.file_type().is_symlink()
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "refusing to overwrite symlink destination" })),
        ));
    }
    tokio::fs::write(&final_path, bytes).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to write document: {e}") })),
        )
    })?;
    Ok(final_path)
}

pub(crate) fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn ext_lower(path: &StdPath) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Maximum file size served via zero-copy async byte streaming for binary media (2 GiB).
const MAX_STREAMED_MEDIA_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Constant per-request read buffer size (64 KiB) for O(1)-RAM HTTP `206 Range` media streaming.
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

/// Parses a single RFC 9110 HTTP `Range: bytes=...` header into an inclusive `(start, end)` pair.
/// Multi-range specs return `None` (caller serves `200 OK` full response per spec); syntactically
/// invalid or unsatisfiable single ranges return `Some(Err(()))` (caller serves `416`).
pub(crate) fn parse_http_byte_range(
    header_val: &str,
    total_len: u64,
) -> Option<std::result::Result<(u64, u64), ()>> {
    let spec = header_val.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    if total_len == 0 {
        return Some(Err(()));
    }
    let (start_s, end_s) = spec.split_once('-')?;
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        let suffix: u64 = match end_s.parse() {
            Ok(n) if n > 0 => n,
            _ => return Some(Err(())),
        };
        let start = total_len.saturating_sub(suffix);
        return Some(Ok((start, total_len - 1)));
    }
    let Ok(start) = start_s.parse::<u64>() else {
        return Some(Err(()));
    };
    if start >= total_len {
        return Some(Err(()));
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        match end_s.parse::<u64>() {
            Ok(e) if e >= start => e.min(total_len - 1),
            _ => return Some(Err(())),
        }
    };
    Some(Ok((start, end)))
}

fn is_safe_inline_media_mime(mime: &str) -> bool {
    mime.starts_with("video/")
        || mime.starts_with("audio/")
        || mime.starts_with("model/")
        || matches!(
            mime,
            "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/apng"
        )
}

/// Builds a fused async byte-range stream (`64 KiB` chunks, zero full-file RAM buffering) so
/// middleware wrappers such as `tower_http::compression::CompressionBody` can safely poll past
/// EOF without triggering `futures_util::stream::Unfold`'s post-termination panic.
fn build_fused_file_byte_range_stream(
    file: tokio::fs::File,
    remaining: u64,
) -> impl futures_util::Stream<Item = std::result::Result<Bytes, std::io::Error>> + Send + 'static
{
    use futures_util::StreamExt as _;

    futures_util::stream::unfold((file, remaining), |(mut file, rem)| async move {
        if rem == 0 {
            return None;
        }
        let to_read = (rem as usize).min(STREAM_CHUNK_BYTES);
        let mut chunk = vec![0u8; to_read];
        match file.read(&mut chunk).await {
            Ok(0) => None,
            Ok(n) => {
                chunk.truncate(n);
                let next_rem = rem.saturating_sub(n as u64);
                Some((
                    Ok::<Bytes, std::io::Error>(Bytes::from(chunk)),
                    (file, next_rem),
                ))
            }
            Err(err) => Some((Err(err), (file, 0))),
        }
    })
    .fuse()
}

/// Streams exactly `remaining` bytes from an already-seeked `tokio::fs::File` in `64 KiB` chunks
/// with zero full-file RAM buffering.
fn stream_file_byte_range(file: tokio::fs::File, remaining: u64) -> axum::body::Body {
    axum::body::Body::from_stream(build_fused_file_byte_range_stream(file, remaining))
}

/// `GET /api/zcraft/file?path=<workspace-or-hub-path>[&inline=true]`
/// Zero-copy async streamed HTTP `Range` (`206 Partial Content` + `Accept-Ranges: bytes`) for
/// instant scrubbing across large 4K videos and broadcast 48 kHz WAV/FLAC audio (constant 64 KiB RAM),
/// while enforcing `nosniff`, `sandbox` CSP, and safe `Content-Disposition`.
pub async fn api_zcraft_file(
    State(state): State<WebState>,
    headers: HeaderMap,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (path, raw_name) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "document not found" })),
            )
                .into_response();
        }
    };
    let meta = match file.metadata().await {
        Ok(m) => m,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "failed to read file metadata" })),
            )
                .into_response();
        }
    };

    let safe_name = sanitize_filename(&raw_name);
    let mime = zenko_zcraft::constants::lookup_document_mime(&ext_lower(&path));
    let size_cap = if is_safe_inline_media_mime(mime) {
        MAX_STREAMED_MEDIA_BYTES
    } else {
        MAX_DOC_FILE_BYTES
    };
    let total_len = meta.len();
    if total_len > size_cap {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "error": format!(
                    "file exceeds streaming size limit ({} MiB)",
                    size_cap / (1024 * 1024)
                )
            })),
        )
            .into_response();
    }

    let disposition = if q.inline == Some(true) && is_safe_inline_media_mime(mime) {
        format!("inline; filename=\"{safe_name}\"")
    } else {
        format!("attachment; filename=\"{safe_name}\"")
    };

    if let Some(range_raw) = headers.get(header::RANGE).and_then(|v| v.to_str().ok())
        && let Some(parsed) = parse_http_byte_range(range_raw, total_len)
    {
        return match parsed {
            Ok((start, end)) => {
                if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
                let slice_len = end.saturating_sub(start).saturating_add(1);
                Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::CONTENT_DISPOSITION, disposition)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total_len}"),
                    )
                    .header(header::CONTENT_LENGTH, slice_len.to_string())
                    .header(header::CACHE_CONTROL, "private, no-cache")
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .header(header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'")
                    .body(stream_file_byte_range(file, slice_len))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
            Err(()) => Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                .body(axum::body::Body::empty())
                .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response()),
        };
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total_len.to_string())
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'")
        .body(stream_file_byte_range(file, total_len))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

const MAX_CACHED_PREVIEW_PDFS: usize = 8;
const MAX_CACHED_PREVIEW_PDF_BYTES: usize = 48 * 1024 * 1024;
const MAX_CACHED_PREVIEW_PNG_BYTES: usize = 24 * 1024 * 1024;
const PREVIEW_WARMUP_WINDOW_SIZE: u32 = zenko_zcraft::constants::MAX_RENDER_PAGES as u32;
const PREVIEW_MAX_PAGE: u32 = 50;
const PREVIEW_WARMUP_LOOKAHEAD_TRIGGER: u32 = 2;
/// Route `.xlsx` files at or above 2 MiB through O(1)-RAM streaming preview inspection
/// so multi-megabyte workbooks never allocate a full-sheet DOM in the WebUI Preview Sidebar.
const LARGE_XLSX_STREAM_THRESHOLD_BYTES: usize = 2 * 1024 * 1024;
const STREAMED_XLSX_PREVIEW_ROWS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DocVersionKey {
    path: PathBuf,
    mtime_ns: u128,
    len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PageCacheKey {
    doc: DocVersionKey,
    page: u32,
    dpi_tenths: u16,
}

#[derive(Clone)]
struct CachedPreviewPdf {
    bytes: Arc<Vec<u8>>,
    total_pages: u32,
}

/// Zero-copy cached PNG frame backed by refcounted `axum::body::Bytes` (O(1) clone on cache hit).
#[derive(Clone)]
struct CachedPreviewPng {
    page: u32,
    width_px: u16,
    height_px: u16,
    png: Bytes,
}

impl From<RenderedPagePng> for CachedPreviewPng {
    fn from(frame: RenderedPagePng) -> Self {
        Self {
            page: frame.page,
            width_px: frame.width_px,
            height_px: frame.height_px,
            png: Bytes::from(frame.png_bytes),
        }
    }
}

type PdfFlightTx = watch::Sender<Option<std::result::Result<CachedPreviewPdf, String>>>;
type PdfFlightRx = watch::Receiver<Option<std::result::Result<CachedPreviewPdf, String>>>;
type PageFlightTx = watch::Sender<Option<std::result::Result<(CachedPreviewPng, u32), String>>>;
type PageFlightRx = watch::Receiver<Option<std::result::Result<(CachedPreviewPng, u32), String>>>;
type WarmupWindowKey = (DocVersionKey, u16, u32);

/// RAII guard guaranteeing `in_flight_pdfs` is cleaned up even if the lead HTTP request is aborted.
struct PdfFlightGuard {
    key: DocVersionKey,
    tx: PdfFlightTx,
    completed: bool,
}

impl PdfFlightGuard {
    fn finish(mut self, outcome: std::result::Result<CachedPreviewPdf, String>) {
        self.completed = true;
        {
            let mut guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Ok(ref pdf) = outcome {
                guard.insert_pdf(self.key.clone(), pdf.clone());
            }
            guard.in_flight_pdfs.remove(&self.key);
        }
        let _ = self.tx.send(Some(outcome));
    }
}

impl Drop for PdfFlightGuard {
    fn drop(&mut self) {
        if !self.completed {
            {
                let mut guard = preview_cache()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.in_flight_pdfs.remove(&self.key);
            }
            let _ = self
                .tx
                .send(Some(Err("preview PDF conversion cancelled".to_string())));
        }
    }
}

/// RAII guard guaranteeing `in_flight_pages` is cleaned up even if the lead render request is aborted.
struct PageFlightGuard {
    key: PageCacheKey,
    tx: PageFlightTx,
    completed: bool,
}

impl PageFlightGuard {
    fn finish(mut self, outcome: std::result::Result<(CachedPreviewPng, u32), String>) {
        self.completed = true;
        {
            let mut guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Ok((ref frame, total_pages)) = outcome {
                guard.insert_png(self.key.clone(), frame.clone());
                if let Some(pdf) = guard.pdfs.get_mut(&self.key.doc) {
                    pdf.total_pages = total_pages.max(1);
                }
            }
            guard.in_flight_pages.remove(&self.key);
        }
        let _ = self.tx.send(Some(outcome));
    }
}

impl Drop for PageFlightGuard {
    fn drop(&mut self) {
        if !self.completed {
            {
                let mut guard = preview_cache()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.in_flight_pages.remove(&self.key);
            }
            let _ = self
                .tx
                .send(Some(Err("preview page render cancelled".to_string())));
        }
    }
}

/// RAII guard guaranteeing `in_flight_warmups` is cleaned up if a warmup worker aborts or panics.
struct WarmupFlightGuard {
    key: WarmupWindowKey,
    tx: watch::Sender<bool>,
}

impl Drop for WarmupFlightGuard {
    fn drop(&mut self) {
        {
            let mut guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.in_flight_warmups.remove(&self.key);
        }
        let _ = self.tx.send(true);
    }
}

#[derive(Default)]
struct PreviewCacheState {
    pdfs: HashMap<DocVersionKey, CachedPreviewPdf>,
    pdf_order: VecDeque<DocVersionKey>,
    pdf_total_bytes: usize,
    pngs: HashMap<PageCacheKey, CachedPreviewPng>,
    png_order: VecDeque<PageCacheKey>,
    png_total_bytes: usize,
    in_flight_pdfs: HashMap<DocVersionKey, PdfFlightRx>,
    in_flight_pages: HashMap<PageCacheKey, PageFlightRx>,
    in_flight_warmups: HashMap<WarmupWindowKey, watch::Receiver<bool>>,
}

impl PreviewCacheState {
    fn touch_pdf(&mut self, key: &DocVersionKey) {
        if let Some(pos) = self.pdf_order.iter().position(|k| k == key)
            && let Some(item) = self.pdf_order.remove(pos)
        {
            self.pdf_order.push_back(item);
        }
    }

    fn touch_png(&mut self, key: &PageCacheKey) {
        if let Some(pos) = self.png_order.iter().position(|k| k == key)
            && let Some(item) = self.png_order.remove(pos)
        {
            self.png_order.push_back(item);
        }
    }

    fn get_pdf_lru(&mut self, key: &DocVersionKey) -> Option<CachedPreviewPdf> {
        let hit = self.pdfs.get(key).cloned();
        if hit.is_some() {
            self.touch_pdf(key);
        }
        hit
    }

    fn get_png_lru(&mut self, key: &PageCacheKey) -> Option<CachedPreviewPng> {
        let hit = self.pngs.get(key).cloned();
        if hit.is_some() {
            self.touch_png(key);
        }
        hit
    }

    fn insert_pdf(&mut self, key: DocVersionKey, pdf: CachedPreviewPdf) {
        let pdf_bytes = pdf.bytes.len();
        if pdf_bytes > MAX_CACHED_PREVIEW_PDF_BYTES {
            return;
        }
        if let Some(prev) = self.pdfs.insert(key.clone(), pdf) {
            self.pdf_total_bytes = self
                .pdf_total_bytes
                .saturating_sub(prev.bytes.len())
                .saturating_add(pdf_bytes);
            self.touch_pdf(&key);
        } else {
            self.pdf_order.push_back(key.clone());
            self.pdf_total_bytes = self.pdf_total_bytes.saturating_add(pdf_bytes);
        }
        while self.pdfs.len() > MAX_CACHED_PREVIEW_PDFS
            || self.pdf_total_bytes > MAX_CACHED_PREVIEW_PDF_BYTES
        {
            let Some(evict) = self.pdf_order.pop_front() else {
                break;
            };
            if evict == key && self.pdfs.len() == 1 {
                self.pdf_order.push_back(evict);
                break;
            }
            if let Some(removed) = self.pdfs.remove(&evict) {
                self.pdf_total_bytes = self.pdf_total_bytes.saturating_sub(removed.bytes.len());
            }
        }
    }

    fn insert_png(&mut self, key: PageCacheKey, frame: CachedPreviewPng) {
        let frame_bytes = frame.png.len();
        if frame_bytes > MAX_CACHED_PREVIEW_PNG_BYTES {
            return;
        }
        if let Some(prev) = self.pngs.insert(key.clone(), frame) {
            self.png_total_bytes = self
                .png_total_bytes
                .saturating_sub(prev.png.len())
                .saturating_add(frame_bytes);
            self.touch_png(&key);
        } else {
            self.png_order.push_back(key.clone());
            self.png_total_bytes = self.png_total_bytes.saturating_add(frame_bytes);
        }
        while self.png_total_bytes > MAX_CACHED_PREVIEW_PNG_BYTES {
            let Some(evict) = self.png_order.pop_front() else {
                break;
            };
            if evict == key && self.pngs.len() == 1 {
                self.png_order.push_back(evict);
                break;
            }
            if let Some(removed) = self.pngs.remove(&evict) {
                self.png_total_bytes = self.png_total_bytes.saturating_sub(removed.png.len());
            }
        }
    }
}

fn preview_cache() -> &'static Mutex<PreviewCacheState> {
    static CACHE: OnceLock<Mutex<PreviewCacheState>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(PreviewCacheState::default()))
}

/// Computes the next bounded rolling 8-page warmup window `(window_idx, start_page, end_page)`
/// for a requested `page` on a `total_pages` document (capped at `PREVIEW_MAX_PAGE`).
pub(crate) fn compute_rolling_warmup_window(page: u32, total_pages: u32) -> Option<(u32, u32, u32)> {
    let capped_total = total_pages.min(PREVIEW_MAX_PAGE);
    if capped_total <= 1 || page == 0 {
        return None;
    }
    let cur_window = page.saturating_sub(1) / PREVIEW_WARMUP_WINDOW_SIZE;
    let cur_window_end = ((cur_window + 1) * PREVIEW_WARMUP_WINDOW_SIZE).min(capped_total);

    if page == 1 && cur_window_end > 1 {
        return Some((0, 2, cur_window_end));
    }
    if cur_window_end < capped_total
        && page >= cur_window_end.saturating_sub(PREVIEW_WARMUP_LOOKAHEAD_TRIGGER)
    {
        let next_window = cur_window + 1;
        let next_start = cur_window_end + 1;
        let next_end = (cur_window_end + PREVIEW_WARMUP_WINDOW_SIZE).min(capped_total);
        if next_start <= next_end {
            return Some((next_window, next_start, next_end));
        }
    }
    None
}

async fn stat_doc_version_key(
    path: &StdPath,
) -> std::result::Result<DocVersionKey, (StatusCode, Json<Value>)> {
    let meta = tokio::fs::metadata(path).await.map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "document not found" })),
        )
    })?;
    if meta.len() > MAX_DOC_FILE_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "document exceeds 32 MiB ZCraft size cap" })),
        ));
    }
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(DocVersionKey {
        path: path.to_path_buf(),
        mtime_ns,
        len: meta.len(),
    })
}

async fn get_or_build_preview_pdf(
    doc_key: &DocVersionKey,
    ext: &str,
    preloaded_bytes: Option<Arc<Vec<u8>>>,
) -> std::result::Result<CachedPreviewPdf, (StatusCode, Json<Value>)> {
    enum Lookup {
        Hit(CachedPreviewPdf),
        Wait(PdfFlightRx),
        Lead(PdfFlightGuard),
    }

    let action = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = guard.get_pdf_lru(doc_key) {
            Lookup::Hit(cached)
        } else if let Some(rx) = guard.in_flight_pdfs.get(doc_key) {
            Lookup::Wait(rx.clone())
        } else {
            let (tx, rx) = watch::channel(None);
            guard.in_flight_pdfs.insert(doc_key.clone(), rx);
            Lookup::Lead(PdfFlightGuard {
                key: doc_key.clone(),
                tx,
                completed: false,
            })
        }
    };

    match action {
        Lookup::Hit(pdf) => Ok(pdf),
        Lookup::Wait(mut rx) => {
            let _ = rx.wait_for(Option::is_some).await;
            let borrowed = rx.borrow();
            match borrowed.as_ref() {
                Some(Ok(pdf)) => Ok(pdf.clone()),
                Some(Err(msg)) => Err((StatusCode::BAD_REQUEST, Json(json!({ "error": msg })))),
                None => Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "preview PDF conversion cancelled" })),
                )),
            }
        }
        Lookup::Lead(flight) => {
            let source_arc = match preloaded_bytes {
                Some(existing) => existing,
                None => match read_jailed_bytes(&doc_key.path).await {
                    Ok(b) => Arc::new(b),
                    Err(err) => {
                        flight.finish(Err("failed to read document".to_string()));
                        return Err(err);
                    }
                },
            };
            let ext_owned = ext.to_string();
            let converted = tokio::task::spawn_blocking(move || match ext_owned.as_str() {
                "pdf" => {
                    let page_count = inspect_pdf_bytes(&source_arc, None)
                        .map(|d| d.metadata.page_count.max(1))
                        .unwrap_or(1);
                    Ok((source_arc, page_count))
                }
                "docx" => docx_to_pdf_bytes(&source_arc, None, None)
                    .map(|(b, r)| (Arc::new(b), (r.pages as u32).max(1))),
                "xlsx" => xlsx_to_pdf_bytes(&source_arc, None, None)
                    .map(|(b, r)| (Arc::new(b), (r.pages as u32).max(1))),
                "pptx" => pptx_to_pdf_bytes(&source_arc, None)
                    .map(|(b, r)| (Arc::new(b), (r.pages as u32).max(1))),
                other => Err(zenko_zcraft::ZCraftError::invalid_arg(
                    format!("preview supports pdf/docx/xlsx/pptx (got `{other}`)"),
                    "Pass a supported document path.",
                )),
            })
            .await;

            match converted {
                Ok(Ok((pdf_arc, total_pages))) => {
                    let cached_pdf = CachedPreviewPdf {
                        bytes: pdf_arc,
                        total_pages: total_pages.max(1),
                    };
                    flight.finish(Ok(cached_pdf.clone()));
                    Ok(cached_pdf)
                }
                Ok(Err(err)) => {
                    let msg = err.to_string();
                    flight.finish(Err(msg.clone()));
                    Err((StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))))
                }
                Err(join_err) => {
                    let msg = format!("preview conversion worker failed: {join_err}");
                    flight.finish(Err(msg.clone()));
                    Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": msg })),
                    ))
                }
            }
        }
    }
}

fn spawn_preview_window_warmup(
    doc_key: DocVersionKey,
    pdf_arc: Arc<Vec<u8>>,
    page: u32,
    total_pages: u32,
    dpi: f32,
    dpi_tenths: u16,
) {
    let Some((window_idx, start_page, end_page)) = compute_rolling_warmup_window(page, total_pages)
    else {
        return;
    };

    let warmup_key: WarmupWindowKey = (doc_key.clone(), dpi_tenths, window_idx);
    let flight = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.in_flight_warmups.contains_key(&warmup_key) {
            return;
        }
        let all_cached = (start_page..=end_page).all(|p| {
            guard.pngs.contains_key(&PageCacheKey {
                doc: doc_key.clone(),
                page: p,
                dpi_tenths,
            })
        });
        if all_cached {
            return;
        }
        let (tx, rx) = watch::channel(false);
        guard.in_flight_warmups.insert(warmup_key.clone(), rx);
        WarmupFlightGuard {
            key: warmup_key,
            tx,
        }
    };

    tokio::spawn(async move {
        let _flight_guard = flight;
        let range = if start_page == end_page {
            start_page.to_string()
        } else {
            format!("{start_page}-{end_page}")
        };
        let rendered = tokio::task::spawn_blocking(move || {
            render_pdf_arc_pages_to_png(pdf_arc, Some(&range), Some(dpi))
        })
        .await;

        if let Ok(Ok((actual_total, frames))) = rendered {
            let mut guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(pdf) = guard.pdfs.get_mut(&doc_key) {
                pdf.total_pages = actual_total.max(1);
            }
            for frame in frames {
                let page_num = frame.page;
                guard.insert_png(
                    PageCacheKey {
                        doc: doc_key.clone(),
                        page: page_num,
                        dpi_tenths,
                    },
                    CachedPreviewPng::from(frame),
                );
            }
        }
    });
}

fn build_preview_png_response(
    frame: &CachedPreviewPng,
    total_pages: Option<u32>,
    cache_state: &'static str,
) -> Response {
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "private, max-age=120")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header("x-zcraft-page", frame.page.to_string())
        .header("x-zcraft-width", frame.width_px.to_string())
        .header("x-zcraft-height", frame.height_px.to_string())
        .header("x-zcraft-cache", cache_state);
    if let Some(total) = total_pages {
        builder = builder.header("x-zcraft-total-pages", total.to_string());
    }
    builder
        // Zero-copy refcount clone of `Bytes` (no Vec<u8> memcpy on cache hits).
        .body(axum::body::Body::from(frame.png.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// `GET /api/zcraft/preview?path=<path>&page=1&dpi=110`
/// Pure-Rust on-demand CPU PNG rasterizer for PDF, DOCX, XLSX, and PPTX (zero LibreOffice/Poppler)
/// backed by bounded zero-copy `Bytes` PNG + PDF LRU caches, single-flight conversion dedup, and
/// rolling 8-page 4-core parallel background warmup across multi-page documents.
pub async fn api_zcraft_preview(
    State(state): State<WebState>,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (path, _) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let doc_key = match stat_doc_version_key(&path).await {
        Ok(k) => k,
        Err(e) => return e.into_response(),
    };
    let ext = ext_lower(&path);
    let page = q.page.unwrap_or(1).clamp(1, PREVIEW_MAX_PAGE);
    let dpi = q.dpi.unwrap_or(110.0).clamp(72.0, 180.0);
    let dpi_tenths = (dpi * 10.0).round() as u16;
    let page_key = PageCacheKey {
        doc: doc_key.clone(),
        page,
        dpi_tenths,
    };
    let page_window_idx = page.saturating_sub(1) / PREVIEW_WARMUP_WINDOW_SIZE;

    // Fast path 1: Instant zero-copy `Bytes` PNG cache hit (<0.3ms, zero file read or memcpy).
    enum FastLookup {
        Hit(CachedPreviewPng, Option<CachedPreviewPdf>),
        WaitPage(PageFlightRx),
        WaitWarmup(watch::Receiver<bool>),
        Miss,
    }

    let fast = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cached_pdf = guard.get_pdf_lru(&doc_key);
        if let Some(hit) = guard.get_png_lru(&page_key) {
            FastLookup::Hit(hit, cached_pdf)
        } else if let Some(rx) = guard.in_flight_pages.get(&page_key).cloned() {
            FastLookup::WaitPage(rx)
        } else if let Some(rx) = guard
            .in_flight_warmups
            .get(&(doc_key.clone(), dpi_tenths, page_window_idx))
            .cloned()
        {
            FastLookup::WaitWarmup(rx)
        } else {
            FastLookup::Miss
        }
    };

    match fast {
        FastLookup::Hit(hit, cached_pdf) => {
            let total_pages = cached_pdf.as_ref().map(|p| p.total_pages);
            if let Some(pdf) = cached_pdf {
                spawn_preview_window_warmup(
                    doc_key,
                    pdf.bytes,
                    page,
                    pdf.total_pages,
                    dpi,
                    dpi_tenths,
                );
            }
            return build_preview_png_response(&hit, total_pages, "hit");
        }
        FastLookup::WaitPage(mut rx) => {
            let _ = rx.wait_for(Option::is_some).await;
            let borrowed = rx.borrow();
            if let Some(Ok((ref frame, total_pages))) = *borrowed {
                return build_preview_png_response(frame, Some(total_pages), "hit");
            }
        }
        FastLookup::WaitWarmup(mut rx) => {
            let _ = rx.wait_for(|done| *done).await;
            let (hit, cached_pdf) = {
                let mut guard = preview_cache()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                (guard.get_png_lru(&page_key), guard.get_pdf_lru(&doc_key))
            };
            if let Some(frame) = hit {
                let total_pages = cached_pdf.as_ref().map(|p| p.total_pages);
                if let Some(pdf) = cached_pdf {
                    spawn_preview_window_warmup(
                        doc_key,
                        pdf.bytes,
                        page,
                        pdf.total_pages,
                        dpi,
                        dpi_tenths,
                    );
                }
                return build_preview_png_response(&frame, total_pages, "hit");
            }
        }
        FastLookup::Miss => {}
    }

    // Single-flight Office -> PDF conversion (deduplicated & cached across all pages of this doc).
    let cached_pdf = match get_or_build_preview_pdf(&doc_key, &ext, None).await {
        Ok(pdf) => pdf,
        Err(e) => return e.into_response(),
    };

    // Single-flight per-page rasterization dedup (eliminates duplicate CPU work on eager loads).
    enum PageFlight {
        Hit(CachedPreviewPng, u32),
        Wait(PageFlightRx),
        Lead(PageFlightGuard),
    }

    let page_flight = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(hit) = guard.get_png_lru(&page_key) {
            PageFlight::Hit(hit, cached_pdf.total_pages)
        } else if let Some(rx) = guard.in_flight_pages.get(&page_key).cloned() {
            PageFlight::Wait(rx)
        } else {
            let (tx, rx) = watch::channel(None);
            guard.in_flight_pages.insert(page_key.clone(), rx);
            PageFlight::Lead(PageFlightGuard {
                key: page_key.clone(),
                tx,
                completed: false,
            })
        }
    };

    let lead_guard = match page_flight {
        PageFlight::Hit(hit, total) => {
            spawn_preview_window_warmup(
                doc_key,
                Arc::clone(&cached_pdf.bytes),
                page,
                total,
                dpi,
                dpi_tenths,
            );
            return build_preview_png_response(&hit, Some(total), "hit");
        }
        PageFlight::Wait(mut rx) => {
            let _ = rx.wait_for(Option::is_some).await;
            let borrowed = rx.borrow();
            return match borrowed.as_ref() {
                Some(Ok((frame, total))) => build_preview_png_response(frame, Some(*total), "hit"),
                Some(Err(msg)) => {
                    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
                }
                None => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "preview page render cancelled" })),
                )
                    .into_response(),
            };
        }
        PageFlight::Lead(g) => g,
    };

    let pdf_for_render = Arc::clone(&cached_pdf.bytes);
    let page_spec = page.to_string();
    let rendered = tokio::task::spawn_blocking(move || {
        render_pdf_arc_pages_to_png(pdf_for_render, Some(&page_spec), Some(dpi))
    })
    .await;

    match rendered {
        Ok(Ok((total_pages, pages))) => {
            let Some(frame) = pages.into_iter().next() else {
                let msg = format!("page {page} not rendered");
                lead_guard.finish(Err(msg.clone()));
                return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response();
            };
            let cached_frame = CachedPreviewPng::from(frame);
            lead_guard.finish(Ok((cached_frame.clone(), total_pages)));
            spawn_preview_window_warmup(
                doc_key,
                Arc::clone(&cached_pdf.bytes),
                page,
                total_pages,
                dpi,
                dpi_tenths,
            );
            build_preview_png_response(&cached_frame, Some(total_pages), "miss")
        }
        Ok(Err(err)) => {
            let msg = err.to_string();
            lead_guard.finish(Err(msg.clone()));
            (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
        }
        Err(join_err) => {
            let msg = format!("preview worker failed: {join_err}");
            lead_guard.finish(Err(msg.clone()));
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": msg })),
            )
                .into_response()
        }
    }
}

/// Builds the `/api/zcraft/inspect` response for large `.xlsx` workbooks via `stream_xlsx_rows_bytes`
/// (`O(1)` RAM, zero full-sheet DOM allocation).
pub(crate) fn inspect_xlsx_streamed_json(
    file_name: &str,
    bytes: &[u8],
    byte_len: usize,
    requested_sheet: Option<String>,
) -> std::result::Result<Value, zenko_zcraft::ZCraftError> {
    let chunk = stream_xlsx_rows_bytes(
        bytes,
        &XlsxStreamRequest {
            sheet: requested_sheet,
            offset_row: 0,
            max_rows: Some(STREAMED_XLSX_PREVIEW_ROWS),
            include_header: true,
            count_all_rows: false,
            ..Default::default()
        },
    )?;

    let headers = chunk.headers.clone();
    let body_rows: Vec<Vec<String>> = chunk
        .rows
        .iter()
        .filter(|r| !(!headers.is_empty() && r.row_number == 1))
        .map(|r| r.cells.clone())
        .collect();

    let escape_cell = |c: &str| c.replace('|', "\\|").replace('\n', " ");
    let mut md = format!("## {}\n\n", chunk.sheet);
    if !headers.is_empty() {
        md.push_str("| ");
        md.push_str(
            &headers
                .iter()
                .map(|h| escape_cell(h))
                .collect::<Vec<_>>()
                .join(" | "),
        );
        md.push_str(" |\n| ");
        md.push_str(&vec!["---"; headers.len()].join(" | "));
        md.push_str(" |\n");
    }
    for row in &body_rows {
        md.push_str("| ");
        md.push_str(
            &row.iter()
                .map(|c| escape_cell(c))
                .collect::<Vec<_>>()
                .join(" | "),
        );
        md.push_str(" |\n");
    }
    if chunk.has_more {
        md.push_str("\n_Showing first 40 streamed rows (O(1)-RAM large workbook preview)._\n");
    }

    let sheets_json: Vec<Value> = chunk
        .available_sheets
        .iter()
        .map(|name| json!({ "name": name }))
        .collect();

    Ok(json!({
        "format": "xlsx",
        "file_name": file_name,
        "bytes": byte_len,
        "page_count": chunk.available_sheets.len().max(1),
        "can_preview": true,
        "title": file_name,
        "author": Value::Null,
        "markdown": md,
        "markdown_truncated": chunk.has_more,
        "sheets": sheets_json,
        "active_sheet": chunk.sheet,
        "range_slice": {
            "sheet": chunk.sheet,
            "range": format!("A1:row{}", STREAMED_XLSX_PREVIEW_ROWS),
            "headers": headers,
            "rows": body_rows,
        },
        "details": {
            "sheet_count": chunk.available_sheets.len(),
            "streamed": true,
            "rows_previewed": body_rows.len(),
            "has_more": chunk.has_more,
        },
    }))
}

const BINARY_MAGIC_SIGNATURES: &[(&[u8], &str)] = &[
    (b"BLENDER", "Blender Project (.blend)"),
    (b"glTF", "glTF 2.0 Binary (.glb)"),
    (b"\x89PNG\r\n\x1a\n", "PNG Image"),
    (b"\xFF\xD8\xFF", "JPEG Image"),
    (b"GIF87a", "GIF Image"),
    (b"GIF89a", "GIF Image"),
    (b"PK\x03\x04", "ZIP / OPC Archive"),
    (b"SQLite format 3\0", "SQLite Database"),
    (b"\x00asm", "WebAssembly Binary"),
    (b"\x7fELF", "ELF Executable / Library"),
    (b"\x1f\x8b", "Gzip Compressed Binary"),
    (b"\x28\xb5\x2f\xfd", "Zstandard Compressed Binary"),
    (b"%PDF-", "PDF Document"),
];

/// Deterministic zero-regex binary payload detector (checks magic header table + NUL/control ratio).
pub(crate) fn detect_binary_payload(bytes: &[u8], ext: &str) -> Option<&'static str> {
    if bytes.is_empty() {
        return None;
    }
    if ext.starts_with("blend") {
        if bytes.starts_with(b"BLENDER") {
            return Some("Blender Project (.blend)");
        }
        if bytes.starts_with(b"\x1f\x8b") {
            return Some("Blender Project (Gzip Compressed .blend)");
        }
        if bytes.starts_with(b"\x28\xb5\x2f\xfd") {
            return Some("Blender Project (Zstd Compressed .blend)");
        }
    }
    for &(magic, label) in BINARY_MAGIC_SIGNATURES {
        if bytes.starts_with(magic) {
            return Some(label);
        }
    }
    let sample = &bytes[..bytes.len().min(8192)];
    let mut ctrl_count = 0usize;
    for &b in sample {
        if b == 0 {
            return Some("Binary File");
        }
        if b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t' | 0x0c) {
            ctrl_count += 1;
        }
    }
    match ctrl_count * 100 > sample.len() * 15 {
        true => Some("Binary File"),
        false => None,
    }
}

/// Pure-Rust zero-dependency Blender `.blend` header & DNA block metadata inspector.
/// Supports Blender 2.x/3.x/4.x (12-byte header) and Blender 5.0 (17-byte header), plus detects
/// gzip/zstd compressed `.blend` archives cleanly with bounded block traversal and zero panics.
fn inspect_blend_bytes(bytes: &[u8], companion_3d_path: Option<String>) -> Value {
    if bytes.starts_with(b"\x1f\x8b") || bytes.starts_with(b"\x28\xb5\x2f\xfd") {
        let compression = match bytes.starts_with(b"\x1f\x8b") {
            true => "gzip",
            false => "zstd",
        };
        return json!({
            "version": Value::Null,
            "pointer_bits": Value::Null,
            "endian": Value::Null,
            "compressed": compression,
            "total_blocks": 0,
            "counts": {},
            "scenes": [],
            "objects": [],
            "meshes": [],
            "materials": [],
            "images": [],
            "actions": [],
            "companion_3d_path": companion_3d_path,
        });
    }

    if bytes.len() < 12 || !bytes.starts_with(b"BLENDER") {
        return json!({
            "version": Value::Null,
            "pointer_bits": Value::Null,
            "endian": Value::Null,
            "compressed": Value::Null,
            "total_blocks": 0,
            "counts": {},
            "scenes": [],
            "objects": [],
            "meshes": [],
            "materials": [],
            "images": [],
            "actions": [],
            "companion_3d_path": companion_3d_path,
        });
    }

    // Standard 12-byte header: `BLENDER` + (`_` 32-bit | `-` 64-bit) + (`v` LE | `V` BE) + `405`
    // Blender 5.0 17-byte header: `BLENDER17-01v0500`
    let (ptr_bits, little_endian, version_str, mut pos, bhead_ver5) =
        if bytes.len() >= 17 && bytes[7].is_ascii_digit() && bytes[8].is_ascii_digit() {
            let le = bytes[12] == b'v';
            let ver_raw = std::str::from_utf8(&bytes[13..17]).unwrap_or("5000");
            let formatted = match ver_raw.len() == 4 {
                true => format!(
                    "{}.{}",
                    ver_raw[..2].trim_start_matches('0'),
                    &ver_raw[2..4]
                ),
                false => ver_raw.to_string(),
            };
            (64u8, le, formatted, 17usize, true)
        } else {
            let bits = match bytes[7] {
                b'-' => 64u8,
                _ => 32u8,
            };
            let le = bytes[8] != b'V';
            let ver_raw = std::str::from_utf8(&bytes[9..12]).unwrap_or("000");
            let formatted = match ver_raw.len() == 3 {
                true => format!("{}.{}", &ver_raw[..1], &ver_raw[1..3]),
                false => ver_raw.to_string(),
            };
            (bits, le, formatted, 12usize, false)
        };

    let read_u32 = |slice: &[u8]| -> u32 {
        let arr: [u8; 4] = [slice[0], slice[1], slice[2], slice[3]];
        match little_endian {
            true => u32::from_le_bytes(arr),
            false => u32::from_be_bytes(arr),
        }
    };
    let read_u64 = |slice: &[u8]| -> u64 {
        let arr: [u8; 8] = [
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ];
        match little_endian {
            true => u64::from_le_bytes(arr),
            false => u64::from_be_bytes(arr),
        }
    };

    let header_len: usize = match (bhead_ver5, ptr_bits) {
        (true, _) => 32,
        (false, 64) => 24,
        (false, _) => 20,
    };

    const MAX_BLEND_BLOCKS: usize = 250_000;
    const MAX_NAMES_PER_GROUP: usize = 64;

    let mut total_blocks = 0usize;
    let mut scenes: Vec<String> = Vec::new();
    let mut objects: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut materials: Vec<String> = Vec::new();
    let mut images: Vec<String> = Vec::new();
    let mut actions: Vec<String> = Vec::new();
    let mut cameras = 0usize;
    let mut lights = 0usize;
    let mut collections = 0usize;
    let mut count_ob = 0usize;
    let mut count_me = 0usize;
    let mut count_ma = 0usize;
    let mut count_sc = 0usize;
    let mut count_im = 0usize;
    let mut count_ac = 0usize;

    let extract_id_name = |payload: &[u8], code2: [u8; 2]| -> Option<String> {
        let window = &payload[..payload.len().min(160)];
        let start = window.windows(2).position(|w| w == code2)?;
        let rest = &window[start + 2..];
        let nul = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        let raw_name = std::str::from_utf8(&rest[..nul]).ok()?.trim();
        if raw_name.is_empty() || raw_name.chars().any(|c| c.is_control()) {
            return None;
        }
        Some(raw_name.to_string())
    };

    while pos + header_len <= bytes.len() && total_blocks < MAX_BLEND_BLOCKS {
        let code_raw = &bytes[pos..pos + 4];
        let size: usize = match bhead_ver5 {
            true => read_u64(&bytes[pos + 16..pos + 24]) as usize,
            false => read_u32(&bytes[pos + 4..pos + 8]) as usize,
        };
        let payload_start = pos + header_len;
        let Some(payload_end) = payload_start.checked_add(size) else {
            break;
        };
        if payload_end > bytes.len() {
            break;
        }
        total_blocks += 1;
        if code_raw == b"ENDB" {
            break;
        }
        let payload = &bytes[payload_start..payload_end];
        let push_name = |dst: &mut Vec<String>, code2: [u8; 2]| {
            if dst.len() < MAX_NAMES_PER_GROUP
                && let Some(name) = extract_id_name(payload, code2)
                && !dst.contains(&name)
            {
                dst.push(name);
            }
        };
        match (code_raw[0], code_raw[1]) {
            (b'S', b'C') => {
                count_sc += 1;
                push_name(&mut scenes, [b'S', b'C']);
            }
            (b'O', b'B') => {
                count_ob += 1;
                push_name(&mut objects, [b'O', b'B']);
            }
            (b'M', b'E') => {
                count_me += 1;
                push_name(&mut meshes, [b'M', b'E']);
            }
            (b'M', b'A') => {
                count_ma += 1;
                push_name(&mut materials, [b'M', b'A']);
            }
            (b'I', b'M') => {
                count_im += 1;
                push_name(&mut images, [b'I', b'M']);
            }
            (b'A', b'C') => {
                count_ac += 1;
                push_name(&mut actions, [b'A', b'C']);
            }
            (b'C', b'A') => cameras += 1,
            (b'L', b'A') => lights += 1,
            (b'G', b'R') => collections += 1,
            _ => {}
        }
        pos = payload_end;
    }

    json!({
        "version": version_str,
        "pointer_bits": ptr_bits,
        "endian": match little_endian { true => "little", false => "big" },
        "compressed": Value::Null,
        "total_blocks": total_blocks,
        "counts": {
            "scenes": count_sc,
            "objects": count_ob,
            "meshes": count_me,
            "materials": count_ma,
            "images": count_im,
            "actions": count_ac,
            "cameras": cameras,
            "lights": lights,
            "collections": collections,
        },
        "scenes": scenes,
        "objects": objects,
        "meshes": meshes,
        "materials": materials,
        "images": images,
        "actions": actions,
        "companion_3d_path": companion_3d_path,
    })
}

/// Checks if a `.blend` file has a renderable sibling 3D mesh (`.glb`, `.gltf`, `.obj`, `.stl`, `.3mf`)
/// right next to it in the same directory so preview tabs can render interactive 3D immediately.
fn find_companion_3d_preview_path(
    resolved_path: &std::path::Path,
    raw_query_path: &str,
) -> Option<String> {
    let stem = resolved_path.file_stem()?.to_str()?;
    let parent = resolved_path.parent()?;
    const COMPANION_EXTS: &[&str] = &["glb", "gltf", "obj", "stl", "3mf"];
    let clean_query = raw_query_path.trim().trim_end_matches('/');
    let query_prefix = match clean_query.rfind('/') {
        Some(idx) => &clean_query[..=idx],
        None => match clean_query.rfind(':') {
            Some(idx) => &clean_query[..=idx],
            None => "",
        },
    };
    for ext in COMPANION_EXTS {
        let candidate_name = format!("{stem}.{ext}");
        let candidate = parent.join(&candidate_name);
        if candidate.is_file() {
            return Some(format!("{query_prefix}{candidate_name}"));
        }
    }
    None
}

/// `GET /api/zcraft/inspect?path=<path>&sheet=<optional>&range=<optional>`
/// Returns rich document metadata, page/sheet/slide count, live extracted Markdown snippet,
/// and targeted formatted Excel ranges for the WebUI ZCraft Document Workbench.
pub async fn api_zcraft_inspect(
    State(state): State<WebState>,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (path, file_name) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let (raw_bytes, doc_key) = match read_jailed_bytes_with_key(&path).await {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let byte_len = raw_bytes.len();
    let bytes = Arc::new(raw_bytes);
    let ext = ext_lower(&path);
    let companion_3d_path = match ext.starts_with("blend") {
        true => find_companion_3d_preview_path(&path, &q.path),
        false => None,
    };
    let requested_sheet = q.sheet.clone();
    let requested_range = q.range.clone();
    let range_only = q.range_only.unwrap_or(false);

    // For DOCX files, compute exact rendered PDF page count through the shared single-flight
    // preview PDF cache — reusing the already-read `Arc<Vec<u8>>` and atomic FD `DocVersionKey`!
    let exact_docx_pages: Option<u32> = if ext == "docx" {
        get_or_build_preview_pdf(&doc_key, "docx", Some(Arc::clone(&bytes)))
            .await
            .ok()
            .map(|p| p.total_pages)
    } else {
        None
    };

    let inspected = tokio::task::spawn_blocking(move || {
        // Large XLSX fast path: skip full-workbook DOM parsing and stream top 40 rows in O(1) RAM.
        if ext == "xlsx" && byte_len >= LARGE_XLSX_STREAM_THRESHOLD_BYTES {
            return inspect_xlsx_streamed_json(&file_name, &bytes, byte_len, requested_sheet);
        }

        // Fast sheet-tab switch path for `.xlsx`: skip full Markdown conversion & workbook summary!
        if ext == "xlsx" && range_only {
            let active_sheet = requested_sheet
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let slice_spec = match (
                &active_sheet,
                requested_range
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
            ) {
                (Some(sh), Some(rng)) => format!("{sh}!{rng}"),
                (Some(sh), None) => format!("{sh}!A1:L40"),
                (None, Some(rng)) => rng.to_string(),
                (None, None) => "A1:L40".to_string(),
            };
            let range_slice = read_xlsx_range_bytes(&bytes, &slice_spec).ok();
            return Ok(json!({
                "format": "xlsx",
                "active_sheet": active_sheet,
                "range_slice": range_slice,
            }));
        }

        if ext.starts_with("blend") {
            let blend_info = inspect_blend_bytes(&bytes, companion_3d_path);
            let bin_label = detect_binary_payload(&bytes, &ext).unwrap_or("Blender Project (.blend)");
            return Ok(json!({
                "format": "blend",
                "file_name": file_name,
                "bytes": byte_len,
                "page_count": 1,
                "can_preview": false,
                "is_binary": true,
                "binary_label": bin_label,
                "blend_info": blend_info,
                "title": file_name,
                "author": Value::Null,
                "markdown": "",
                "markdown_truncated": false,
                "details": {},
            }));
        }

        const WORKBENCH_MD_CAP: usize = 24_000;
        let md_res = convert_bytes_to_markdown(&file_name, &bytes, 0, Some(WORKBENCH_MD_CAP)).ok();
        let markdown = md_res.as_ref().map(|m| m.markdown.clone()).unwrap_or_default();
        let markdown_truncated = md_res.as_ref().is_some_and(|m| m.truncated);

        match ext.as_str() {
            "pdf" => {
                let doc = inspect_pdf_bytes(&bytes, Some(file_name.clone()))?;
                let annotations_count = list_pdf_annotations_bytes(&bytes).map(|v| v.len()).unwrap_or(0);
                let bookmarks_count = list_pdf_bookmarks_bytes(&bytes).map(|v| v.len()).unwrap_or(0);
                let forms_count = list_pdf_forms_bytes(&bytes).map(|v| v.len()).unwrap_or(0);
                Ok::<Value, zenko_zcraft::ZCraftError>(json!({
                    "format": "pdf",
                    "file_name": file_name,
                    "bytes": byte_len,
                    "page_count": doc.metadata.page_count.max(1),
                    "can_preview": true,
                    "title": doc.metadata.title,
                    "author": doc.metadata.author,
                    "markdown": markdown,
                    "markdown_truncated": markdown_truncated,
                    "details": {
                        "annotations": annotations_count,
                        "bookmarks": bookmarks_count,
                        "form_fields": forms_count,
                    },
                }))
            }
            "docx" => {
                let summary = inspect_docx_bytes(&bytes, Some(file_name.clone()))?;
                let fallback_pages = (summary.paragraph_count / 24).max(1) as u32;
                let exact_pages = exact_docx_pages
                    .unwrap_or_else(|| summary.doc.metadata.page_count.max(fallback_pages))
                    .max(1);
                Ok(json!({
                    "format": "docx",
                    "file_name": file_name,
                    "bytes": byte_len,
                    "page_count": exact_pages,
                    "can_preview": true,
                    "title": summary.doc.metadata.title,
                    "author": summary.doc.metadata.author,
                    "markdown": markdown,
                    "markdown_truncated": markdown_truncated,
                    "details": {
                        "paragraphs": summary.paragraph_count,
                        "tables": summary.table_count,
                        "tracked_insertions": summary.tracked_insertions,
                        "tracked_deletions": summary.tracked_deletions,
                        "comments": summary.comment_count,
                        "media": summary.media_count,
                        "detected_theme": summary.detected_theme,
                    },
                }))
            }
            "xlsx" => {
                let summary = inspect_xlsx_bytes(&bytes, Some(file_name.clone()))?;
                let active_sheet = requested_sheet
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| summary.sheets.first().map(|s| s.name.clone()));
                let slice_spec = match (&active_sheet, requested_range.as_deref().map(str::trim).filter(|s| !s.is_empty())) {
                    (Some(sh), Some(rng)) => format!("{sh}!{rng}"),
                    (Some(sh), None) => format!("{sh}!A1:L40"),
                    (None, Some(rng)) => rng.to_string(),
                    (None, None) => "A1:L40".to_string(),
                };
                let range_slice = read_xlsx_range_bytes(&bytes, &slice_spec).ok();
                Ok(json!({
                    "format": "xlsx",
                    "file_name": file_name,
                    "bytes": byte_len,
                    "page_count": summary.sheets.len().max(1),
                    "can_preview": true,
                    "title": summary.doc.metadata.title,
                    "author": summary.doc.metadata.author,
                    "markdown": markdown,
                    "markdown_truncated": markdown_truncated,
                    "sheets": summary.sheets,
                    "active_sheet": active_sheet,
                    "range_slice": range_slice,
                    "details": {
                        "sheet_count": summary.sheets.len(),
                        "formulas": summary.total_formulas,
                        "charts": summary.chart_count,
                    },
                }))
            }
            "pptx" => {
                let summary = inspect_pptx_bytes(&bytes, Some(file_name.clone()))?;
                Ok(json!({
                    "format": "pptx",
                    "file_name": file_name,
                    "bytes": byte_len,
                    "page_count": summary.slides.len().max(1),
                    "can_preview": true,
                    "title": summary.doc.metadata.title,
                    "author": summary.doc.metadata.author,
                    "markdown": markdown,
                    "markdown_truncated": markdown_truncated,
                    "slides": summary.slides,
                    "details": {
                        "slide_count": summary.slides.len(),
                        "charts": summary.chart_count,
                        "media": summary.media_count,
                    },
                }))
            }
            other => {
                if markdown.is_empty()
                    && let Some(binary_label) = detect_binary_payload(&bytes, other)
                {
                    return Ok(json!({
                        "format": other,
                        "file_name": file_name,
                        "bytes": byte_len,
                        "page_count": 1,
                        "can_preview": false,
                        "is_binary": true,
                        "binary_label": binary_label,
                        "title": file_name,
                        "author": Value::Null,
                        "markdown": "",
                        "markdown_truncated": false,
                        "details": {},
                    }));
                }
                let text_body = if !markdown.is_empty() {
                    markdown
                } else {
                    String::from_utf8_lossy(&bytes)
                        .chars()
                        .take(WORKBENCH_MD_CAP)
                        .collect()
                };
                Ok(json!({
                    "format": other,
                    "file_name": file_name,
                    "bytes": byte_len,
                    "page_count": 1,
                    "can_preview": false,
                    "is_binary": false,
                    "title": md_res.as_ref().and_then(|m| m.title.clone()),
                    "author": Value::Null,
                    "markdown": text_body,
                    "markdown_truncated": markdown_truncated,
                    "details": md_res.map(|m| m.metadata).unwrap_or_default(),
                }))
            }
        }
    })
    .await;

    match inspected {
        Ok(Ok(val)) => (StatusCode::OK, Json(val)).into_response(),
        Ok(Err(err)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
        Err(join_err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("inspect worker failed: {join_err}") })),
        )
            .into_response(),
    }
}

/// `GET /api/zcraft/qa?path=<path>&pdf_a=false`
/// Runs the unified closed-loop ZCraft QA gate across PDF, DOCX, XLSX, and PPTX.
pub async fn api_zcraft_qa(
    State(state): State<WebState>,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (path, _) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let bytes = match read_jailed_bytes(&path).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };
    let ext = ext_lower(&path);
    let pdf_a = q.pdf_a.unwrap_or(false);

    let result = tokio::task::spawn_blocking(move || run_zcraft_qa_gate(&ext, &bytes, pdf_a, false))
        .await;

    match result {
        Ok(Ok(report)) => (StatusCode::OK, Json(json!({ "qa": report }))).into_response(),
        Ok(Err(err)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
        Err(join_err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("QA worker failed: {join_err}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct ZCraftCopyRequest {
    pub source: String,
    pub target_id: String,
    #[serde(default)]
    pub subdir: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

/// `GET /api/zcraft/destinations`
/// Lists safe, server-verified destination folders for "Save Copy To...": Zenko ZCraft Vault
/// (`~/zenko_hub/zcraft`), active workspace, Hub Artifacts, and verified host directory bookmarks
/// (`Desktop`, `Documents`, `Downloads`, user bookmarks).
pub async fn api_zcraft_destinations(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    let hub_root = cfg.resolved_hub_dir();
    let ws_root = std::path::PathBuf::from(&cfg.general.workspace_dir);
    let mut targets = vec![
        json!({
            "id": "zcraft_vault",
            "label": "Zenko Vault (ZCraft)",
            "kind": "vault",
            "path": hub_root.join(zenko_core::HUB_SUBDIR_ZCRAFT).display().to_string(),
        }),
        json!({
            "id": "workspace",
            "label": "Active Workspace",
            "kind": "workspace",
            "path": ws_root.display().to_string(),
        }),
        json!({
            "id": "hub_artifacts",
            "label": "Zenko Hub · Artifacts",
            "kind": "hub",
            "path": hub_root.join(zenko_core::HUB_SUBDIR_ARTIFACTS).display().to_string(),
        }),
    ];

    if let Ok(snap) = state.runtime.host_snapshot(true) {
        for bm in snap.dirs.into_iter().filter(|d| d.exists).take(12) {
            targets.push(json!({
                "id": format!("host:{}", bm.alias),
                "label": format!("{} ({})", bm.alias, bm.category),
                "kind": "host_bookmark",
                "path": bm.path,
            }));
        }
    }

    (StatusCode::OK, Json(json!({ "destinations": targets }))).into_response()
}

/// `POST /api/zcraft/copy`
/// Copies a jailed ZCraft artifact to a verified destination root (Zenko ZCraft Vault, workspace,
/// Hub Artifacts, or a verified host bookmark directory). Strictly rejects path traversal.
pub async fn api_zcraft_copy(
    State(state): State<WebState>,
    Json(req): Json<ZCraftCopyRequest>,
) -> Response {
    let (src_path, default_name) = match resolve_jailed_zcraft_path(&state, &req.source) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let bytes = match read_jailed_bytes(&src_path).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };

    let cfg = state.runtime.config();
    let (dest_root, display_prefix) = match req.target_id.trim() {
        "zcraft_vault" => (
            cfg.resolved_hub_dir().join(zenko_core::HUB_SUBDIR_ZCRAFT),
            format!("hub:{}", zenko_core::HUB_SUBDIR_ZCRAFT),
        ),
        "hub_artifacts" => (
            cfg.resolved_hub_dir().join(zenko_core::HUB_SUBDIR_ARTIFACTS),
            format!("hub:{}", zenko_core::HUB_SUBDIR_ARTIFACTS),
        ),
        "workspace" => (
            std::path::PathBuf::from(&cfg.general.workspace_dir),
            "workspace".to_string(),
        ),
        other => match other.strip_prefix("host:") {
            Some(alias) if !alias.trim().is_empty() => {
                let Ok(snap) = state.runtime.host_snapshot(true) else {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": "host bookmarks unavailable" })),
                    )
                        .into_response();
                };
                let Some(bm) = snap
                    .dirs
                    .into_iter()
                    .find(|d| d.exists && d.alias.eq_ignore_ascii_case(alias))
                else {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "error": format!("unknown or missing host bookmark `{alias}`") })),
                    )
                        .into_response();
                };
                (std::path::PathBuf::from(&bm.path), bm.path)
            }
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("unsupported copy destination `{other}`") })),
                )
                    .into_response();
            }
        },
    };

    // Ensure destination root exists and canonicalize BEFORE validating/creating any subdir.
    if let Err(e) = tokio::fs::create_dir_all(&dest_root).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare destination root: {e}") })),
        )
            .into_response();
    }
    let Ok(root_canon) = std::fs::canonicalize(&dest_root) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to verify destination root" })),
        )
            .into_response();
    };

    let mut dest_dir = root_canon.clone();
    if let Some(sub) = req.subdir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if has_parent_dir_component(sub) || sub.contains('\0') || StdPath::new(sub).is_absolute() {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "invalid destination subdir" })),
            )
                .into_response();
        }
        // Walk each path component and reject any pre-existing symlink before creating subdirs.
        for comp in StdPath::new(sub).components() {
            match comp {
                Component::Normal(seg) => {
                    dest_dir.push(seg);
                    if let Ok(meta) = tokio::fs::symlink_metadata(&dest_dir).await
                        && meta.file_type().is_symlink()
                    {
                        return (
                            StatusCode::FORBIDDEN,
                            Json(json!({ "error": "symlink component in destination subdir rejected" })),
                        )
                            .into_response();
                    }
                }
                Component::CurDir => {}
                _ => {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(json!({ "error": "invalid destination subdir component" })),
                    )
                        .into_response();
                }
            }
        }
    }

    let raw_fname = req
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_name);
    if raw_fname.contains('/') || raw_fname.contains('\\') || raw_fname == "." || raw_fname == ".." {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "filename must not contain path separators or `.`/`..`" })),
        )
            .into_response();
    }
    let safe_name = sanitize_filename(raw_fname);
    if safe_name.is_empty() || safe_name == "." || safe_name == ".." {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "empty filename" })),
        )
            .into_response();
    }

    if let Err(e) = tokio::fs::create_dir_all(&dest_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare destination folder: {e}") })),
        )
            .into_response();
    }
    let Ok(dir_canon) = std::fs::canonicalize(&dest_dir) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to verify destination folder" })),
        )
            .into_response();
    };
    if !dir_canon.starts_with(&root_canon) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "destination escaped allowed root" })),
        )
            .into_response();
    }

    let final_path = match write_jailed_file_no_symlink(&dir_canon, &safe_name, &bytes).await {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };

    let display_path = format!("{display_prefix}/{safe_name}");
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "bytes": bytes.len(),
            "saved_path": final_path.display().to_string(),
            "display_path": display_path,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct ZCraftQuickOpRequest {
    pub path: String,
    pub op: String,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub terms: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
enum QuickOpKind {
    Compress,
    Rotate90,
    Sanitize,
    BatesStamp,
    ProtectPdf,
    RedactPdf,
    NotesPages,
    Handouts4,
    ToMarkdown,
    ToPdf,
}

impl QuickOpKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compress" => Some(Self::Compress),
            "rotate_90" => Some(Self::Rotate90),
            "sanitize" => Some(Self::Sanitize),
            "bates_stamp" => Some(Self::BatesStamp),
            "protect_pdf" => Some(Self::ProtectPdf),
            "redact_pdf" => Some(Self::RedactPdf),
            "notes_pages" => Some(Self::NotesPages),
            "handouts_4" => Some(Self::Handouts4),
            "to_markdown" => Some(Self::ToMarkdown),
            "to_pdf" => Some(Self::ToPdf),
            _ => None,
        }
    }
}

/// `POST /api/zcraft/quick-op`
/// Pure-Rust one-click ZCraft Vault operations (`compress`, `rotate_90`, `sanitize`,
/// `bates_stamp`, `protect_pdf`, `redact_pdf`, `notes_pages`, `handouts_4`, `to_markdown`,
/// `to_pdf`) jailed to workspace/hub inputs and saving output cleanly into `hub:zcraft/`.
pub async fn api_zcraft_quick_op(
    State(state): State<WebState>,
    Json(req): Json<ZCraftQuickOpRequest>,
) -> Response {
    let Some(op) = QuickOpKind::parse(&req.op) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": format!(
                    "unsupported quick op `{}` (allowed: {})",
                    req.op,
                    zenko_zcraft::PDF_QUICK_OPS.join(", ")
                )
            })),
        )
            .into_response();
    };
    let (src_path, raw_name) = match resolve_jailed_zcraft_path(&state, &req.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let bytes = match read_jailed_bytes(&src_path).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };
    let ext = ext_lower(&src_path);
    let stem = sanitize_filename(
        StdPath::new(&raw_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("document"),
    );

    let fname_for_md = raw_name.clone();
    let req_prefix = req.prefix.clone();
    let req_password = req.password.clone();
    let req_terms = req.terms.clone();
    let result = tokio::task::spawn_blocking(move || match op {
        QuickOpKind::Compress => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`compress` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let (out, rcpt) = compress_pdf_bytes(&bytes, false)?;
            Ok((
                out,
                format!("{stem}_compressed.pdf"),
                format!("Compressed ({:.1}% saved)", rcpt.savings_pct),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::Rotate90 => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`rotate_90` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let info = inspect_pdf_bytes(&bytes, None)?;
            let mut rots = std::collections::BTreeMap::new();
            for p in 1..=info.metadata.page_count {
                rots.insert(p, 90i64);
            }
            let (out, rcpt) = organize_pdf_bytes(&bytes, None, &rots, &[])?;
            Ok((
                out,
                format!("{stem}_rotated.pdf"),
                format!("Rotated {} page(s) +90 deg", rcpt.rotated_pages),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::Sanitize => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`sanitize` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let (out, rcpt) = sanitize_pdf_bytes(&bytes)?;
            Ok((
                out,
                format!("{stem}_sanitized.pdf"),
                format!(
                    "Sanitized ({} metadata keys removed)",
                    rcpt.info_keys_removed
                ),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::BatesStamp => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`bates_stamp` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let prefix = req_prefix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("EXH-")
                .to_string();
            let (out, rcpt) = stamp_pdf_bytes(
                &bytes,
                &PdfStampRequest {
                    bates_prefix: Some(prefix),
                    bates_start: 1,
                    bates_digits: 4,
                    footer_text: Some("{{bates}}  ·  Page {{page}} / {{total}}".into()),
                    ..Default::default()
                },
            )?;
            Ok((
                out,
                format!("{stem}_stamped.pdf"),
                format!(
                    "Stamped {} page(s) ({})",
                    rcpt.pages_stamped,
                    rcpt.bates_range.as_deref().unwrap_or("done")
                ),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::ProtectPdf => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`protect_pdf` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let pwd = req_password
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    zenko_zcraft::ZCraftError::invalid_arg(
                        "`protect_pdf` requires a non-empty `password`",
                        "Provide an encryption password.",
                    )
                })?
                .to_string();
            let (out, rcpt) = protect_pdf_bytes(
                &bytes,
                &PdfProtectRequest {
                    user_password: pwd.clone(),
                    owner_password: pwd,
                    allow_print: true,
                    allow_copy: true,
                    allow_modify: false,
                    allow_annotate: true,
                },
            )?;
            Ok((
                out,
                format!("{stem}_protected.pdf"),
                format!("Encrypted ({})", rcpt.algorithm),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::RedactPdf => {
            if ext != "pdf" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`redact_pdf` requires a `.pdf` file",
                    "Select a PDF document.",
                ));
            }
            let terms: Vec<String> = req_terms
                .unwrap_or_default()
                .into_iter()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();
            if terms.is_empty() {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`redact_pdf` requires at least one non-empty term in `terms`",
                    "Provide one or more literal strings to scrub.",
                ));
            }
            let (out, rcpt) = redact_pdf_bytes(&bytes, &terms, Some("[REDACTED]"), true)?;
            Ok((
                out,
                format!("{stem}_redacted.pdf"),
                format!("Redacted {} occurrence(s)", rcpt.occurrences_redacted),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::NotesPages => {
            if ext != "pptx" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`notes_pages` requires a `.pptx` presentation",
                    "Select a PowerPoint deck.",
                ));
            }
            let (out, rcpt) =
                pptx_to_pdf_with_mode(&bytes, None, PptxPdfExportMode::NotesPages)?;
            Ok((
                out,
                format!("{stem}_notes.pdf"),
                format!("Exported Speaker Notes PDF ({} pages)", rcpt.pages),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::Handouts4 => {
            if ext != "pptx" {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    "`handouts_4` requires a `.pptx` presentation",
                    "Select a PowerPoint deck.",
                ));
            }
            let (out, rcpt) =
                pptx_to_pdf_with_mode(&bytes, None, PptxPdfExportMode::Handouts4)?;
            Ok((
                out,
                format!("{stem}_handouts_4up.pdf"),
                format!("Exported 4-up Handouts PDF ({} pages)", rcpt.pages),
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        QuickOpKind::ToMarkdown => {
            let res = convert_bytes_to_markdown(&fname_for_md, &bytes, 0, Some(usize::MAX))?;
            let meta = json!({
                "converter": res.converter,
                "total_chars": res.total_chars,
                "metadata": res.metadata,
            });
            Ok((
                res.markdown.into_bytes(),
                format!("{stem}.md"),
                format!("Converted to Markdown ({} chars)", res.total_chars),
                meta,
            ))
        }
        QuickOpKind::ToPdf => match ext.as_str() {
            "docx" => {
                let (out, rcpt) = docx_to_pdf_bytes(&bytes, None, None)?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    format!("Exported PDF ({} pages)", rcpt.pages),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            "xlsx" => {
                let (out, rcpt) = xlsx_to_pdf_bytes(&bytes, None, None)?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    format!("Exported PDF ({} pages)", rcpt.pages),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            "pptx" => {
                let (out, rcpt) = pptx_to_pdf_bytes(&bytes, None)?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    format!("Exported PDF ({} pages)", rcpt.pages),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            "csv" => {
                let csv_text = String::from_utf8_lossy(&bytes);
                let (xlsx, _) = csv_to_xlsx_bytes(&csv_text, None, None)?;
                let (out, rcpt) = xlsx_to_pdf_bytes(&xlsx, None, None)?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    format!("Exported PDF ({} pages)", rcpt.pages),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            "md" | "markdown" | "txt" => {
                let md = String::from_utf8_lossy(&bytes).into_owned();
                let (out, rcpt) = build_pdf_bytes(&PdfCreateSpec {
                    page_numbers: true,
                    markdown: Some(md),
                    ..Default::default()
                })?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    format!("Exported PDF ({} pages)", rcpt.pages),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            "png" | "jpg" | "jpeg" | "webp" | "gif" => {
                let (out, rcpt) = images_to_pdf_bytes(
                    &[ImagePageInput {
                        bytes,
                        ext,
                        caption: None,
                    }],
                    Some("a4"),
                    true,
                    None,
                )?;
                Ok((
                    out,
                    format!("{stem}.pdf"),
                    "Exported image to PDF".to_string(),
                    serde_json::to_value(rcpt).unwrap_or_default(),
                ))
            }
            other => Err(zenko_zcraft::ZCraftError::invalid_arg(
                format!("`to_pdf` does not support `.{other}`"),
                "Select a DOCX, XLSX, PPTX, CSV, Markdown, text, or image file.",
            )),
        },
    })
    .await;

    let (out_bytes, out_name, summary, detail) = match result {
        Ok(Ok(v)) => v,
        Ok(Err(err)) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": err.to_string() })),
            )
                .into_response();
        }
        Err(join_err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("quick-op worker failed: {join_err}") })),
            )
                .into_response();
        }
    };

    let vault_dir = state
        .runtime
        .config()
        .resolved_hub_dir()
        .join(zenko_core::HUB_SUBDIR_ZCRAFT);
    if let Err(e) = tokio::fs::create_dir_all(&vault_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare ZCraft vault: {e}") })),
        )
            .into_response();
    }
    let Ok(vault_canon) = std::fs::canonicalize(&vault_dir) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to verify ZCraft vault directory" })),
        )
            .into_response();
    };
    if let Err(e) = write_jailed_file_no_symlink(&vault_canon, &out_name, &out_bytes).await {
        return e.into_response();
    }

    let hub_ref = format!("hub:{}/{out_name}", zenko_core::HUB_SUBDIR_ZCRAFT);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "summary": summary,
            "hub_path": hub_ref,
            "bytes": out_bytes.len(),
            "detail": detail,
        })),
    )
        .into_response()
}

#[derive(Deserialize, Default)]
pub struct ZCraftTemplatesQuery {
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

/// `GET /api/zcraft/templates?format=&query=`
/// Lists Zenko's declarative built-in templates, selectable 60/30/10 document themes,
/// and any custom user templates stored under `hub:zcraft/templates/`.
pub async fn api_zcraft_templates(
    State(state): State<WebState>,
    Query(q): Query<ZCraftTemplatesQuery>,
) -> Response {
    let format_filter = q.format.as_deref().and_then(TemplateFormat::parse);
    let query_opt = q.query.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let templates = list_templates(format_filter, query_opt);
    let themes = list_zcraft_themes();

    let tpl_dir = state
        .runtime
        .config()
        .resolved_hub_dir()
        .join(zenko_core::HUB_SUBDIR_ZCRAFT_TEMPLATES);
    let mut custom_templates = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&tpl_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(fmt) = TemplateFormat::parse(&ext_lower(&p)) else {
                continue;
            };
            if format_filter.is_some_and(|want| want != fmt) {
                continue;
            }
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let bytes = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            custom_templates.push(json!({
                "name": name,
                "format": fmt.as_str(),
                "hub_path": format!("hub:{}/{name}", zenko_core::HUB_SUBDIR_ZCRAFT_TEMPLATES),
                "bytes": bytes,
            }));
        }
    }
    custom_templates.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });

    (
        StatusCode::OK,
        Json(json!({
            "templates": templates,
            "themes": themes,
            "custom_templates": custom_templates,
            "custom_templates_dir": format!("hub:{}/", zenko_core::HUB_SUBDIR_ZCRAFT_TEMPLATES),
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct ZCraftFromTemplateRequest {
    pub template_id: String,
    pub format: String,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub data: Option<Value>,
}

/// `POST /api/zcraft/from-template`
/// Compiles any built-in executive template into PDF, DOCX, or PPTX using Zenko's canonical
/// 60/30/10 theme by default (or the caller-selected theme) and saves it straight into `hub:zcraft/`.
pub async fn api_zcraft_from_template(
    State(state): State<WebState>,
    Json(req): Json<ZCraftFromTemplateRequest>,
) -> Response {
    let Some(fmt) = TemplateFormat::parse(&req.format) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("unsupported template format `{}` (use pdf, docx, or pptx)", req.format) })),
        )
            .into_response();
    };
    let template_id = req.template_id.trim().to_string();
    let theme_opt = req
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let data = req.data.filter(|v| !v.is_null());
    let custom_name = req
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let tpl_for_worker = template_id.clone();
    let built = tokio::task::spawn_blocking(move || match fmt {
        TemplateFormat::Pdf => {
            let spec = compile_pdf_from_template(
                &tpl_for_worker,
                data.as_ref(),
                PdfCreateSpec {
                    theme: theme_opt,
                    ..Default::default()
                },
            )?;
            let (bytes, rcpt) = build_pdf_bytes(&spec)?;
            Ok::<(Vec<u8>, Value), zenko_zcraft::ZCraftError>((
                bytes,
                serde_json::to_value(rcpt).unwrap_or_default(),
            ))
        }
        TemplateFormat::Docx => {
            let spec = compile_docx_from_template(
                &tpl_for_worker,
                data.as_ref(),
                DocxCreateSpec {
                    theme: theme_opt,
                    ..Default::default()
                },
            )?;
            let (bytes, rcpt) = build_docx_bytes(&spec)?;
            Ok((bytes, serde_json::to_value(rcpt).unwrap_or_default()))
        }
        TemplateFormat::Pptx => {
            let spec = compile_pptx_from_template(
                &tpl_for_worker,
                data.as_ref(),
                PptxCreateSpec {
                    theme: theme_opt,
                    ..Default::default()
                },
            )?;
            let (bytes, rcpt) = build_pptx_bytes(&spec)?;
            Ok((bytes, serde_json::to_value(rcpt).unwrap_or_default()))
        }
    })
    .await;

    let (bytes, receipt) = match built {
        Ok(Ok(v)) => v,
        Ok(Err(err)) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": err.to_string() })),
            )
                .into_response();
        }
        Err(join_err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("template build worker failed: {join_err}") })),
            )
                .into_response();
        }
    };

    let ext = fmt.as_str();
    let base_stem = sanitize_filename(
        custom_name
            .as_deref()
            .map(|n| n.trim_end_matches(&format!(".{ext}")))
            .filter(|s| !s.is_empty())
            .unwrap_or(&template_id),
    );
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let out_name = format!("{base_stem}_{ts}.{ext}");
    let vault_dir = state
        .runtime
        .config()
        .resolved_hub_dir()
        .join(zenko_core::HUB_SUBDIR_ZCRAFT);
    if let Err(e) = tokio::fs::create_dir_all(&vault_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare ZCraft vault: {e}") })),
        )
            .into_response();
    }
    let Ok(vault_canon) = std::fs::canonicalize(&vault_dir) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to verify ZCraft vault directory" })),
        )
            .into_response();
    };
    if let Err(e) = write_jailed_file_no_symlink(&vault_canon, &out_name, &bytes).await {
        return e.into_response();
    }

    let hub_ref = format!("hub:{}/{out_name}", zenko_core::HUB_SUBDIR_ZCRAFT);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "template_id": template_id,
            "format": ext,
            "hub_path": hub_ref,
            "bytes": bytes.len(),
            "receipt": receipt,
        })),
    )
        .into_response()
}

/// `GET /api/zcraft/meta?path=<workspace-or-hub-path>`
/// Returns canonical local file path, containing directory, size, previewability, and whether
/// loopback desktop open actions are permitted for this session.
pub async fn api_zcraft_meta(
    State(state): State<WebState>,
    extensions: Extensions,
    headers: HeaderMap,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (canon, filename) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let bytes = tokio::fs::metadata(&canon)
        .await
        .map(|m| m.len())
        .unwrap_or(0);
    let ext = ext_lower(&canon);
    let previewable = ZCRAFT_PREVIEWABLE_EXTS.contains(&ext.as_str());
    let parent = canon.parent().unwrap_or(&canon);
    let local_path = canon.display().to_string();
    let local_dir = parent.display().to_string();
    let display_dir = shorten_home_dir(parent);
    let display_path = shorten_home_dir(&canon);
    let hub_path = resolve_hub_ref(&state, &canon);
    let peer_addr = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let can_open_local = is_loopback_request(peer_addr, &headers);

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "filename": filename,
            "ext": ext,
            "bytes": bytes,
            "local_path": local_path,
            "local_dir": local_dir,
            "display_path": display_path,
            "display_dir": display_dir,
            "hub_path": hub_path,
            "previewable": previewable,
            "can_open_local": can_open_local,
        })),
    )
        .into_response()
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ZCraftOpenMode {
    #[default]
    File,
    Folder,
}

impl ZCraftOpenMode {
    const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Folder => "folder",
        }
    }
}

#[derive(Deserialize)]
pub struct ZCraftOpenRequest {
    pub path: String,
    #[serde(default)]
    pub mode: ZCraftOpenMode,
    #[serde(default)]
    pub dry_run: bool,
}

fn spawn_os_opener(
    canon_file: &StdPath,
    target_dir: &StdPath,
    mode: ZCraftOpenMode,
) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        match mode {
            ZCraftOpenMode::File => {
                c.arg(canon_file);
            }
            ZCraftOpenMode::Folder => {
                c.arg("-R").arg(canon_file);
            }
        }
        c
    };

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer");
        match mode {
            ZCraftOpenMode::File => {
                c.arg(canon_file);
            }
            ZCraftOpenMode::Folder => {
                c.arg(target_dir);
            }
        }
        c
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        match mode {
            ZCraftOpenMode::File => {
                c.arg(canon_file);
            }
            ZCraftOpenMode::Folder => {
                c.arg(target_dir);
            }
        }
        c
    };

    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reap spawned opener asynchronously so zero zombie processes leak on Unix.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// `POST /api/zcraft/open`
/// Opens a strictly jailed ZCraft document or reveals its local containing directory via the OS
/// desktop opener. Restricted strictly to direct loopback sessions (never proxied/LAN clients)
/// and non-executable document/media extensions.
pub async fn api_zcraft_open(
    State(state): State<WebState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<ZCraftOpenRequest>,
) -> Response {
    let peer_addr = extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    if !is_loopback_request(peer_addr, &headers) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "local open is restricted to loopback sessions" })),
        )
            .into_response();
    }

    let (canon, filename) = match resolve_jailed_zcraft_path(&state, &req.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    if req.mode == ZCraftOpenMode::File {
        let ext = ext_lower(&canon);
        if !ZCRAFT_OPENABLE_EXTS.contains(&ext.as_str()) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": format!("opening `.{ext}` files via desktop opener is not permitted; reveal the folder instead")
                })),
            )
                .into_response();
        }
    }
    let parent = canon.parent().unwrap_or(&canon);

    if !req.dry_run {
        if let Err(err) = spawn_os_opener(&canon, parent, req.mode) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("failed to launch desktop opener: {err}") })),
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "mode": req.mode.as_str(),
            "filename": filename,
            "local_path": canon.display().to_string(),
            "local_dir": parent.display().to_string(),
            "display_path": shorten_home_dir(&canon),
            "display_dir": shorten_home_dir(parent),
        })),
    )
        .into_response()
}

#[cfg(test)]
mod range_tests {
    use super::{is_safe_inline_media_mime, parse_http_byte_range};

    #[test]
    fn http_byte_range_parsing_covers_standard_and_edge_cases() {
        assert_eq!(parse_http_byte_range("bytes=0-99", 1000), Some(Ok((0, 99))));
        assert_eq!(parse_http_byte_range("bytes=500-", 1000), Some(Ok((500, 999))));
        assert_eq!(parse_http_byte_range("bytes=-200", 1000), Some(Ok((800, 999))));
        assert_eq!(parse_http_byte_range("bytes=-5000", 1000), Some(Ok((0, 999))));
        assert_eq!(parse_http_byte_range("bytes=0-9999", 1000), Some(Ok((0, 999))));
        assert_eq!(parse_http_byte_range("bytes=1000-1005", 1000), Some(Err(())));
        assert_eq!(parse_http_byte_range("bytes=200-100", 1000), Some(Err(())));
        assert_eq!(parse_http_byte_range("bytes=0-10,20-30", 1000), None);
        assert_eq!(parse_http_byte_range("items=0-5", 1000), None);
        assert_eq!(parse_http_byte_range("bytes=0-0", 0), Some(Err(())));
    }

    #[test]
    fn safe_inline_media_mime_blocks_scriptable_formats() {
        assert!(is_safe_inline_media_mime("video/mp4"));
        assert!(is_safe_inline_media_mime("video/webm"));
        assert!(is_safe_inline_media_mime("audio/wav"));
        assert!(is_safe_inline_media_mime("audio/flac"));
        assert!(is_safe_inline_media_mime("audio/ogg"));
        assert!(is_safe_inline_media_mime("audio/opus"));
        assert!(is_safe_inline_media_mime("image/png"));
        assert!(is_safe_inline_media_mime("image/webp"));
        assert!(!is_safe_inline_media_mime("image/svg+xml"));
        assert!(!is_safe_inline_media_mime("text/html; charset=utf-8"));
        assert!(!is_safe_inline_media_mime("application/pdf"));
    }

    #[tokio::test]
    async fn streamed_file_byte_range_returns_exact_slice_and_is_fused_after_eof() {
        use axum::body::to_bytes;
        use futures_util::StreamExt as _;
        use tokio::io::AsyncSeekExt;
        let tmp = std::env::temp_dir().join(format!("zenko_stream_range_{}.bin", std::process::id()));
        let payload: Vec<u8> = (0..(180 * 1024)).map(|i| (i % 251) as u8).collect();
        tokio::fs::write(&tmp, &payload).await.expect("write test media");

        let start = 70_000u64;
        let end = 160_000u64;
        let len = end - start + 1;

        // 1. Exact byte-range slicing through axum::body::Body
        let mut f = tokio::fs::File::open(&tmp).await.expect("open test media");
        f.seek(std::io::SeekFrom::Start(start)).await.expect("seek");
        let body = super::stream_file_byte_range(f, len);
        let collected = to_bytes(body, 256 * 1024).await.expect("collect streamed range");
        assert_eq!(collected.len(), len as usize);
        assert_eq!(&collected[..], &payload[start as usize..=end as usize]);

        // 2. Regression check: polling the fused stream past EOF must return None, never panic
        let mut f2 = tokio::fs::File::open(&tmp).await.expect("open test media 2");
        f2.seek(std::io::SeekFrom::Start(start)).await.expect("seek 2");
        let mut stream = std::pin::pin!(super::build_fused_file_byte_range_stream(f2, len));
        let mut drained = Vec::new();
        while let Some(chunk) = stream.next().await {
            drained.extend_from_slice(&chunk.expect("chunk ok"));
        }
        assert_eq!(drained.len(), len as usize);
        assert!(stream.next().await.is_none(), "1st poll past EOF must be None");
        assert!(stream.next().await.is_none(), "2nd poll past EOF must be None");

        let _ = tokio::fs::remove_file(&tmp).await;
    }

    #[test]
    fn blend_inspector_parses_header_and_id_blocks_without_binary_garbage() {
        use serde_json::json;
        // Synthetic Blender 4.05 64-bit little-endian file with SC, OB, ME, MA, ENDB blocks
        let mut raw = Vec::new();
        raw.extend_from_slice(b"BLENDER-v405");
        let push_block = |buf: &mut Vec<u8>, code: &[u8; 4], id_prefix: Option<&[u8; 2]>, name: &str| {
            let mut payload = vec![0u8; 64];
            if let Some(pref) = id_prefix {
                payload[32..34].copy_from_slice(pref);
                let nb = name.as_bytes();
                payload[34..34 + nb.len()].copy_from_slice(nb);
            }
            buf.extend_from_slice(code);
            buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            buf.extend_from_slice(&0u64.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&1u32.to_le_bytes());
            buf.extend_from_slice(&payload);
        };
        push_block(&mut raw, b"SC\0\0", Some(b"SC"), "Scene");
        push_block(&mut raw, b"OB\0\0", Some(b"OB"), "TabbyHead");
        push_block(&mut raw, b"ME\0\0", Some(b"ME"), "TabbyHeadMesh");
        push_block(&mut raw, b"MA\0\0", Some(b"MA"), "AshTabbyCoat");
        push_block(&mut raw, b"ENDB", None, "");

        assert_eq!(
            super::detect_binary_payload(&raw, "blend"),
            Some("Blender Project (.blend)")
        );
        let info = super::inspect_blend_bytes(&raw, Some("hub:zstudio/cat.glb".into()));
        assert_eq!(info["version"], json!("4.05"));
        assert_eq!(info["pointer_bits"], json!(64));
        assert_eq!(info["endian"], json!("little"));
        assert_eq!(info["counts"]["objects"], json!(1));
        assert_eq!(info["counts"]["meshes"], json!(1));
        assert_eq!(info["counts"]["materials"], json!(1));
        assert_eq!(info["objects"], json!(["TabbyHead"]));
        assert_eq!(info["meshes"], json!(["TabbyHeadMesh"]));
        assert_eq!(info["materials"], json!(["AshTabbyCoat"]));
        assert_eq!(info["companion_3d_path"], json!("hub:zstudio/cat.glb"));
    }
}
