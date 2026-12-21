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
    ImagePageInput, PdfCreateSpec, build_pdf_bytes, compress_pdf_bytes, convert_bytes_to_markdown,
    csv_to_xlsx_bytes, docx_to_pdf_bytes, images_to_pdf_bytes, inspect_pdf_bytes,
    organize_pdf_bytes, pptx_to_pdf_bytes, render_pdf_pages_to_png, run_zcraft_qa_gate,
    sanitize_pdf_bytes, xlsx_to_pdf_bytes,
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
}

#[derive(Debug, Clone, Copy)]
enum QuickOpKind {
    Compress,
    Rotate90,
    Sanitize,
    ToMarkdown,
    ToPdf,
}

impl QuickOpKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compress" => Some(Self::Compress),
            "rotate_90" => Some(Self::Rotate90),
            "sanitize" => Some(Self::Sanitize),
            "to_markdown" => Some(Self::ToMarkdown),
            "to_pdf" => Some(Self::ToPdf),
            _ => None,
        }
    }
}

/// `POST /api/zcraft/quick-op`
/// Pure-Rust one-click ZCraft Vault operations (`compress`, `rotate_90`, `sanitize`, `to_markdown`, `to_pdf`)
/// jailed to workspace/hub inputs and saving output cleanly into `hub:zcraft/`.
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
