//! Pure-Rust ZCraft live document download, PNG page/slide preview, and QA gate API routes.
//!
//! Security invariants:
//! - Strictly jailed inside active `workspace_dir` or `hub_dir` (canonicalized, symlink escape denied)
//! - Bounded file size (`MAX_DOC_FILE_BYTES`) and bounded render DPI (`72..=180`)
//! - Strict `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`,
//!   and `Content-Disposition: attachment` on downloads (zero stored-XSS exposure)

use super::*;
use std::path::{Path as StdPath, PathBuf};
use zenko_zcraft::constants::MAX_DOC_FILE_BYTES;
use zenko_zcraft::{
    docx_to_pdf_bytes, pptx_to_pdf_bytes, render_pdf_pages_to_png, run_zcraft_qa_gate,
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
}

fn resolve_jailed_zcraft_path(
    state: &WebState,
    raw_path: &str,
) -> std::result::Result<(PathBuf, String), (StatusCode, Json<Value>)> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing or invalid `path` parameter" })),
        ));
    }

    let cfg = state.runtime.config();
    let workspace_root = std::path::PathBuf::from(&cfg.general.workspace_dir);
    let hub_root = std::path::PathBuf::from(&cfg.general.hub_dir);

    let (base_dir, rel) = if let Some(rest) = trimmed.strip_prefix("hub:") {
        (hub_root, rest.trim_start_matches('/'))
    } else if let Some(rest) = trimmed.strip_prefix("hub/") {
        (hub_root, rest)
    } else if StdPath::new(trimmed).is_absolute() {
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
        let name = canon
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document")
            .to_string();
        return Ok((canon, name));
    } else {
        (workspace_root, trimmed.trim_start_matches("./"))
    };

    if rel.contains("..") {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "path traversal rejected" })),
        ));
    }

    let base_canon = std::fs::canonicalize(&base_dir).map_err(|_| {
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

/// `GET /api/zcraft/preview?path=<path>&page=1&dpi=110`
/// Pure-Rust on-demand CPU PNG rasterizer for PDF, DOCX, XLSX, and PPTX (zero LibreOffice/Poppler).
pub async fn api_zcraft_preview(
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
    let page = q.page.unwrap_or(1).clamp(1, 50);
    let dpi = q.dpi.unwrap_or(110.0).clamp(72.0, 180.0);

    let rendered = tokio::task::spawn_blocking(move || {
        let pdf_bytes = match ext.as_str() {
            "pdf" => bytes,
            "docx" => docx_to_pdf_bytes(&bytes, None, None)?.0,
            "xlsx" => xlsx_to_pdf_bytes(&bytes, None, None)?.0,
            "pptx" => pptx_to_pdf_bytes(&bytes, None)?.0,
            other => {
                return Err(zenko_zcraft::ZCraftError::invalid_arg(
                    format!("preview supports pdf/docx/xlsx/pptx (got `{other}`)"),
                    "Pass a supported document path.",
                ));
            }
        };
        let pages = render_pdf_pages_to_png(pdf_bytes, Some(&page.to_string()), Some(dpi))?;
        pages.into_iter().next().ok_or_else(|| {
            zenko_zcraft::ZCraftError::layout(
                format!("page {page} not rendered"),
                "Check page count bounds.",
            )
        })
    })
    .await;

    match rendered {
        Ok(Ok(frame)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "private, max-age=120")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header("x-zcraft-page", frame.page.to_string())
            .header("x-zcraft-width", frame.width_px.to_string())
            .header("x-zcraft-height", frame.height_px.to_string())
            .body(axum::body::Body::from(frame.png_bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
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
