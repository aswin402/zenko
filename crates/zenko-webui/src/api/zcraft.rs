//! Pure-Rust ZCraft live document download, PNG page/slide preview, and QA gate API routes.
//!
//! Security invariants:
//! - Strictly jailed inside active `workspace_dir` or `hub_dir` (canonicalized, symlink escape denied)
//! - Bounded file size (`MAX_DOC_FILE_BYTES`) and bounded render DPI (`72..=180`)
//! - Strict `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`,
//!   and `Content-Disposition: attachment` on downloads (zero stored-XSS exposure)

use super::*;
use axum::extract::ConnectInfo;
use axum::http::{Extensions, HeaderMap};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::{Path as StdPath, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use tokio::sync::watch;
use zenko_zcraft::constants::MAX_DOC_FILE_BYTES;
use zenko_zcraft::{
    DocxCreateSpec, ImagePageInput, PdfCreateSpec, PdfProtectRequest, PdfStampRequest,
    PptxCreateSpec, PptxPdfExportMode, RenderedPagePng, TemplateFormat, build_docx_bytes,
    build_pdf_bytes, build_pptx_bytes, compile_docx_from_template, compile_pdf_from_template,
    compile_pptx_from_template, compress_pdf_bytes, convert_bytes_to_markdown, csv_to_xlsx_bytes,
    docx_to_pdf_bytes, images_to_pdf_bytes, inspect_docx_bytes, inspect_pdf_bytes,
    inspect_pptx_bytes, inspect_xlsx_bytes, list_pdf_annotations_bytes, list_pdf_bookmarks_bytes,
    list_pdf_forms_bytes, list_templates, list_zcraft_themes, organize_pdf_bytes, pptx_to_pdf_bytes,
    pptx_to_pdf_with_mode, protect_pdf_bytes, read_xlsx_range_bytes, redact_pdf_bytes,
    render_pdf_arc_pages_to_png, run_zcraft_qa_gate, sanitize_pdf_bytes, stamp_pdf_bytes,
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
}

const ZCRAFT_PREVIEWABLE_EXTS: &[&str] = &["pdf", "docx", "xlsx", "pptx"];
const ZCRAFT_URI_PREFIXES: &[&str] = &["file://localhost", "file://", "sandbox:", "computer://"];
const PROXY_FORWARD_HEADERS: &[&str] = &[
    "x-forwarded-for",
    "forwarded",
    "cf-connecting-ip",
    "true-client-ip",
];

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

fn resolve_jailed_zcraft_path(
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
        if rel.is_empty() || rel.contains("..") {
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
    if rel.is_empty() || rel.contains("..") {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "path traversal rejected" })),
        ));
    }

    // Check active workspace first, then ZCraft vault (`hub:zcraft/`), then Hub root.
    let roots = [
        workspace_root,
        hub_root.join(zenko_core::HUB_SUBDIR_ZCRAFT),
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
        None => is_loopback_host_header(headers),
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

fn resolve_hub_ref(state: &WebState, canon: &StdPath) -> Option<String> {
    let hub_canon = std::fs::canonicalize(state.runtime.config().resolved_hub_dir()).ok()?;
    let rel = canon.strip_prefix(&hub_canon).ok()?;
    Some(format!("hub:{}", rel.display()))
}

async fn read_jailed_bytes(path: &StdPath) -> std::result::Result<Vec<u8>, (StatusCode, Json<Value>)> {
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
    tokio::fs::read(path).await.map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to read document" })),
        )
    })
}

fn sanitize_filename(name: &str) -> String {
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

/// `GET /api/zcraft/file?path=<workspace-or-hub-path>`
/// Forces safe attachment download with `nosniff` + `sandbox` CSP (anti-XSS).
pub async fn api_zcraft_file(
    State(state): State<WebState>,
    Query(q): Query<ZCraftFileQuery>,
) -> Response {
    let (path, raw_name) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let bytes = match read_jailed_bytes(&path).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };

    let safe_name = sanitize_filename(&raw_name);
    let mime = match ext_lower(&path).as_str() {
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "csv" => "text/csv; charset=utf-8",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{safe_name}\""),
        )
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'")
        .body(axum::body::Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

const MAX_CACHED_PREVIEW_PDFS: usize = 8;
const MAX_CACHED_PREVIEW_PNG_BYTES: usize = 24 * 1024 * 1024;
const PREVIEW_WARMUP_MAX_PAGES: u32 = 8;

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

type PdfFlightRx = watch::Receiver<Option<std::result::Result<CachedPreviewPdf, String>>>;

#[derive(Default)]
struct PreviewCacheState {
    pdfs: HashMap<DocVersionKey, CachedPreviewPdf>,
    pdf_order: VecDeque<DocVersionKey>,
    pngs: HashMap<PageCacheKey, Arc<RenderedPagePng>>,
    png_order: VecDeque<PageCacheKey>,
    png_total_bytes: usize,
    in_flight_pdfs: HashMap<DocVersionKey, PdfFlightRx>,
    in_flight_warmups: HashMap<(DocVersionKey, u16), watch::Receiver<bool>>,
}

impl PreviewCacheState {
    fn insert_pdf(&mut self, key: DocVersionKey, pdf: CachedPreviewPdf) {
        if self.pdfs.contains_key(&key) {
            self.pdfs.insert(key, pdf);
            return;
        }
        while self.pdfs.len() >= MAX_CACHED_PREVIEW_PDFS {
            let Some(evict) = self.pdf_order.pop_front() else {
                break;
            };
            self.pdfs.remove(&evict);
        }
        self.pdf_order.push_back(key.clone());
        self.pdfs.insert(key, pdf);
    }

    fn insert_png(&mut self, key: PageCacheKey, frame: Arc<RenderedPagePng>) {
        let frame_bytes = frame.png_bytes.len();
        if frame_bytes > MAX_CACHED_PREVIEW_PNG_BYTES {
            return;
        }
        if let Some(prev) = self.pngs.insert(key.clone(), frame) {
            self.png_total_bytes = self
                .png_total_bytes
                .saturating_sub(prev.png_bytes.len())
                .saturating_add(frame_bytes);
            return;
        }
        while self.png_total_bytes.saturating_add(frame_bytes) > MAX_CACHED_PREVIEW_PNG_BYTES {
            let Some(evict) = self.png_order.pop_front() else {
                break;
            };
            if let Some(removed) = self.pngs.remove(&evict) {
                self.png_total_bytes = self
                    .png_total_bytes
                    .saturating_sub(removed.png_bytes.len());
            }
        }
        self.png_order.push_back(key);
        self.png_total_bytes = self.png_total_bytes.saturating_add(frame_bytes);
    }
}

fn preview_cache() -> &'static Mutex<PreviewCacheState> {
    static CACHE: OnceLock<Mutex<PreviewCacheState>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(PreviewCacheState::default()))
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
) -> std::result::Result<CachedPreviewPdf, (StatusCode, Json<Value>)> {
    enum Lookup {
        Hit(CachedPreviewPdf),
        Wait(PdfFlightRx),
        Lead(watch::Sender<Option<std::result::Result<CachedPreviewPdf, String>>>),
    }

    let action = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = guard.pdfs.get(doc_key) {
            Lookup::Hit(cached.clone())
        } else if let Some(rx) = guard.in_flight_pdfs.get(doc_key) {
            Lookup::Wait(rx.clone())
        } else {
            let (tx, rx) = watch::channel(None);
            guard.in_flight_pdfs.insert(doc_key.clone(), rx);
            Lookup::Lead(tx)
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
        Lookup::Lead(tx) => {
            let bytes = match read_jailed_bytes(&doc_key.path).await {
                Ok(b) => b,
                Err(err) => {
                    {
                        let mut guard = preview_cache()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.in_flight_pdfs.remove(doc_key);
                    }
                    let _ = tx.send(Some(Err("failed to read document".to_string())));
                    return Err(err);
                }
            };
            let ext_owned = ext.to_string();
            let converted = tokio::task::spawn_blocking(move || match ext_owned.as_str() {
                "pdf" => {
                    let page_count = inspect_pdf_bytes(&bytes, None)
                        .map(|d| d.metadata.page_count.max(1))
                        .unwrap_or(1);
                    Ok((bytes, page_count))
                }
                "docx" => docx_to_pdf_bytes(&bytes, None, None)
                    .map(|(b, r)| (b, (r.pages as u32).max(1))),
                "xlsx" => xlsx_to_pdf_bytes(&bytes, None, None)
                    .map(|(b, r)| (b, (r.pages as u32).max(1))),
                "pptx" => pptx_to_pdf_bytes(&bytes, None)
                    .map(|(b, r)| (b, (r.pages as u32).max(1))),
                other => Err(zenko_zcraft::ZCraftError::invalid_arg(
                    format!("preview supports pdf/docx/xlsx/pptx (got `{other}`)"),
                    "Pass a supported document path.",
                )),
            })
            .await;

            let result = match converted {
                Ok(Ok((pdf_bytes, total_pages))) => Ok(CachedPreviewPdf {
                    bytes: Arc::new(pdf_bytes),
                    total_pages: total_pages.max(1),
                }),
                Ok(Err(err)) => Err((StatusCode::BAD_REQUEST, err.to_string())),
                Err(join_err) => Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("preview conversion worker failed: {join_err}"),
                )),
            };

            match result {
                Ok(cached_pdf) => {
                    {
                        let mut guard = preview_cache()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.insert_pdf(doc_key.clone(), cached_pdf.clone());
                        guard.in_flight_pdfs.remove(doc_key);
                    }
                    let _ = tx.send(Some(Ok(cached_pdf.clone())));
                    Ok(cached_pdf)
                }
                Err((status, msg)) => {
                    {
                        let mut guard = preview_cache()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.in_flight_pdfs.remove(doc_key);
                    }
                    let _ = tx.send(Some(Err(msg.clone())));
                    Err((status, Json(json!({ "error": msg }))))
                }
            }
        }
    }
}

fn spawn_preview_window_warmup(
    doc_key: DocVersionKey,
    pdf_arc: Arc<Vec<u8>>,
    total_pages: u32,
    dpi: f32,
    dpi_tenths: u16,
) {
    let end_page = total_pages.min(PREVIEW_WARMUP_MAX_PAGES);
    if end_page <= 1 {
        return;
    }

    let warmup_key = (doc_key.clone(), dpi_tenths);
    let tx = {
        let mut guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.in_flight_warmups.contains_key(&warmup_key) {
            return;
        }
        let all_cached = (2..=end_page).all(|p| {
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
        tx
    };

    tokio::spawn(async move {
        let range = format!("2-{end_page}");
        let rendered = tokio::task::spawn_blocking(move || {
            render_pdf_arc_pages_to_png(pdf_arc, Some(&range), Some(dpi))
        })
        .await;

        {
            let mut guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Ok(Ok((_, frames))) = rendered {
                for frame in frames {
                    let page_num = frame.page;
                    guard.insert_png(
                        PageCacheKey {
                            doc: doc_key.clone(),
                            page: page_num,
                            dpi_tenths,
                        },
                        Arc::new(frame),
                    );
                }
            }
            guard.in_flight_warmups.remove(&warmup_key);
        }
        let _ = tx.send(true);
    });
}

fn build_preview_png_response(
    frame: &RenderedPagePng,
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
        .body(axum::body::Body::from(frame.png_bytes.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// `GET /api/zcraft/preview?path=<path>&page=1&dpi=110`
/// Pure-Rust on-demand CPU PNG rasterizer for PDF, DOCX, XLSX, and PPTX (zero LibreOffice/Poppler)
/// backed by bounded PDF + PNG LRU caches, single-flight conversion dedup, and 4-core parallel
/// background page-window warmup.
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
    let page = q.page.unwrap_or(1).clamp(1, 50);
    let dpi = q.dpi.unwrap_or(110.0).clamp(72.0, 180.0);
    let dpi_tenths = (dpi * 10.0).round() as u16;
    let page_key = PageCacheKey {
        doc: doc_key.clone(),
        page,
        dpi_tenths,
    };

    // Fast path 1: Instant PNG cache hit (<0.3ms, zero file read or rasterization).
    let maybe_warmup_rx = {
        let guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cached_total = guard.pdfs.get(&doc_key).map(|p| p.total_pages);
        if let Some(hit) = guard.pngs.get(&page_key) {
            return build_preview_png_response(hit, cached_total, "hit");
        }
        if page <= PREVIEW_WARMUP_MAX_PAGES {
            guard
                .in_flight_warmups
                .get(&(doc_key.clone(), dpi_tenths))
                .cloned()
        } else {
            None
        }
    };

    // Fast path 2: If page 2..=8 is already being warmed in parallel, await it instead of double-rendering.
    if let Some(mut rx) = maybe_warmup_rx {
        let _ = rx.wait_for(|done| *done).await;
        let (hit, cached_total) = {
            let guard = preview_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                guard.pngs.get(&page_key).cloned(),
                guard.pdfs.get(&doc_key).map(|p| p.total_pages),
            )
        };
        if let Some(frame) = hit {
            return build_preview_png_response(&frame, cached_total, "hit");
        }
    }

    // Single-flight Office -> PDF conversion (deduplicated & cached across all pages of this doc).
    let cached_pdf = match get_or_build_preview_pdf(&doc_key, &ext).await {
        Ok(pdf) => pdf,
        Err(e) => return e.into_response(),
    };

    // Re-check cache after PDF conversion in case a sibling warmup populated this page.
    {
        let guard = preview_cache()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(hit) = guard.pngs.get(&page_key) {
            return build_preview_png_response(hit, Some(cached_pdf.total_pages), "hit");
        }
    }

    let pdf_for_render = Arc::clone(&cached_pdf.bytes);
    let page_spec = page.to_string();
    let rendered = tokio::task::spawn_blocking(move || {
        render_pdf_arc_pages_to_png(pdf_for_render, Some(&page_spec), Some(dpi))
    })
    .await;

    match rendered {
        Ok(Ok((total_pages, pages))) => {
            let Some(frame) = pages.into_iter().next() else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("page {page} not rendered") })),
                )
                    .into_response();
            };
            let frame_arc = Arc::new(frame);
            {
                let mut guard = preview_cache()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.insert_png(page_key, Arc::clone(&frame_arc));
            }
            if page == 1 && total_pages > 1 {
                spawn_preview_window_warmup(
                    doc_key,
                    Arc::clone(&cached_pdf.bytes),
                    total_pages,
                    dpi,
                    dpi_tenths,
                );
            }
            build_preview_png_response(&frame_arc, Some(total_pages), "miss")
        }
        Ok(Err(err)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
        Err(join_err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("preview worker failed: {join_err}") })),
        )
            .into_response(),
    }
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
    let bytes = match read_jailed_bytes(&path).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };
    let ext = ext_lower(&path);
    let requested_sheet = q.sheet.clone();
    let requested_range = q.range.clone();
    let byte_len = bytes.len();

    // For DOCX files, compute exact rendered PDF page count through the shared single-flight
    // preview PDF cache (eliminating inaccurate `paragraph_count / 24` estimates AND warming the
    // exact same PDF buffer for the immediately following `/api/zcraft/preview` page renders).
    let exact_docx_pages: Option<u32> = if ext == "docx" {
        match stat_doc_version_key(&path).await {
            Ok(doc_key) => get_or_build_preview_pdf(&doc_key, "docx")
                .await
                .ok()
                .map(|p| p.total_pages),
            Err(_) => None,
        }
    } else {
        None
    };

    let inspected = tokio::task::spawn_blocking(move || {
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

    let mut dest_dir = dest_root.clone();
    if let Some(sub) = req.subdir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if sub.contains("..") || sub.contains('\0') || StdPath::new(sub).is_absolute() {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "invalid destination subdir" })),
            )
                .into_response();
        }
        dest_dir = dest_dir.join(sub);
    }

    let raw_fname = req
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_name);
    if raw_fname.contains('/') || raw_fname.contains('\\') || raw_fname.contains("..") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "filename must not contain path separators or `..`" })),
        )
            .into_response();
    }
    let safe_name = sanitize_filename(raw_fname);
    if safe_name.is_empty() {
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
    let Ok(root_canon) = std::fs::canonicalize(&dest_root) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to verify destination root" })),
        )
            .into_response();
    };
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

    let final_path = dir_canon.join(&safe_name);
    if let Err(e) = tokio::fs::write(&final_path, &bytes).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to save copy: {e}") })),
        )
            .into_response();
    }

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
    let out_path = vault_dir.join(&out_name);
    if let Err(e) = tokio::fs::write(&out_path, &out_bytes).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to write quick-op output: {e}") })),
        )
            .into_response();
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
    let out_path = vault_dir.join(&out_name);
    if let Err(e) = tokio::fs::write(&out_path, &bytes).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to save generated document: {e}") })),
        )
            .into_response();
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

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

/// `POST /api/zcraft/open`
/// Opens a strictly jailed ZCraft document or reveals its local containing directory via the OS
/// desktop opener. Restricted strictly to direct loopback sessions (never proxied/LAN clients).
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
