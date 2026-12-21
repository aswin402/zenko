//! Deferred `zcraft` Tool — 100% Pure-Rust Office & PDF Productivity Suite.
//!
//! Stage 1 delivers:
//! - `inspect`: PDF metadata/pages/text/forms + structured extraction fallback for DOCX/PPTX/XLSX/MD/TXT
//! - `create_pdf`: High-craft multi-page PDF compiler (`krilla`) from Markdown or structured `blocks`
//! - `merge_pdf` / `split_pdf` / `watermark_pdf`: Structural PDF operations (`lopdf`)
//! - `list_forms` / `fill_form`: AcroForm inspection & filling (`lopdf`)
//! - `preview`: 100% pure-Rust CPU PDF -> PNG rasterization (`hayro`) with automatic vision attachment
//! - `verify`: Deterministic structural & PDF/A compliance linter
//! - `diff`: Linear-memory Myers paragraph + inline word diff

use crate::doc_extract::try_extract_local_document;
use crate::jail::{
    format_display_rel_path, resolve_readable_path_for_session, resolve_workspace_or_hub_path,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DOC_EXTRACT_MAX_OUTPUT_CHARS, HUB_SUBDIR_MEDIA_IMAGES, Result, RiskLevel, TOOL_ZCRAFT, Tool,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZCRAFT_ACTIONS,
    ZCRAFT_VISION_MAX_IMAGE_BYTES, ZCraftAction, ZenkoError, is_zcraft_args_mutating,
};
use zenko_zcraft::constants::{DOCUMENT_THEMES, MAX_DOC_FILE_BYTES, PAGE_SIZE_PRESETS};
use zenko_zcraft::{
    DetailLevel, DocumentFormat, PdfCreateSpec, ZCraftBlock, ZCraftDoc, ZCraftError,
    build_pdf_bytes, diff_document_texts, fill_pdf_forms, inspect_pdf_bytes, list_pdf_forms_bytes,
    merge_pdf_bytes, render_pdf_pages_to_png, split_pdf_bytes, validate_pdf_bytes,
    watermark_pdf_bytes,
};

pub struct ZCraftTool;

impl ZCraftTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ZCraftTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ZCraftTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_zcraft_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        let themes: Vec<&str> = DOCUMENT_THEMES.iter().map(|t| t.id).collect();
        let page_sizes: Vec<&str> = PAGE_SIZE_PRESETS.iter().map(|p| p.id).collect();
        ToolSpec {
            name: TOOL_ZCRAFT.into(),
            description: "Pure-Rust PDF & document productivity engine (ZCraft): create styled multi-page PDFs from Markdown/blocks, inspect metadata & text, merge/split/watermark PDFs, list/fill AcroForm fields, rasterize PDF pages to PNG previews, validate PDF/A compliance, and diff documents.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ZCRAFT_ACTIONS,
                        "description": "Operation: `inspect`, `create_pdf`, `merge_pdf`, `split_pdf`, `watermark_pdf`, `list_forms`, `fill_form`, `preview`, `verify`, or `diff`"
                    },
                    "path": {
                        "type": "string",
                        "description": "Input document path (workspace-relative, `hub:...`, or `artifact:...`)"
                    },
                    "output": {
                        "type": "string",
                        "description": "Output file path (workspace-relative or `hub:...`) for mutating actions"
                    },
                    "inputs": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Ordered input PDF paths for `merge_pdf` (2..32 files)"
                    },
                    "path_b": {
                        "type": "string",
                        "description": "Second document path for `diff`"
                    },
                    "detail_level": {
                        "type": "string",
                        "enum": ["metadata_only", "summary", "full"],
                        "description": "Verbosity for `inspect` (default `summary`)"
                    },
                    "title": { "type": "string", "description": "Document title for `create_pdf`" },
                    "subtitle": { "type": "string", "description": "Optional subtitle for `create_pdf`" },
                    "author": { "type": "string", "description": "Optional author metadata for `create_pdf`" },
                    "subject": { "type": "string", "description": "Optional subject metadata for `create_pdf`" },
                    "header_text": { "type": "string", "description": "Optional running header text on pages 2+" },
                    "theme": {
                        "type": "string",
                        "enum": themes,
                        "description": "60/30/10 document theme (default `vermilion_print`)"
                    },
                    "page_size": {
                        "type": "string",
                        "enum": page_sizes,
                        "description": "Page geometry preset (default `letter`)"
                    },
                    "margin_pt": { "type": "number", "description": "Page margin in PDF points (18..144, default 54)" },
                    "page_numbers": { "type": "boolean", "description": "Render `Page N / M` footer (default true)" },
                    "watermark": { "type": "string", "description": "Diagonal translucent watermark text (e.g. `DRAFT`, `CONFIDENTIAL`)" },
                    "markdown": { "type": "string", "description": "Markdown body for `create_pdf`" },
                    "markdown_file": { "type": "string", "description": "Optional path to a Markdown file to compile in `create_pdf`" },
                    "blocks": {
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "Structured ZCraft blocks (`heading`, `paragraph`, `bullet_list`, `ordered_list`, `table`, `callout`, `code_block`, `key_value`, `image`, `divider`, `page_break`)"
                    },
                    "pages": { "type": "string", "description": "1-based page range spec like `1`, `1-3`, or `1-3,5` (for `split_pdf`, `watermark_pdf`, `preview`)" },
                    "dpi": { "type": "number", "description": "Rasterization DPI for `preview` (72..300, default 144)" },
                    "values": {
                        "type": "object",
                        "description": "Key-value map of AcroForm field names to string values for `fill_form`"
                    },
                    "pdf_a": { "type": "boolean", "description": "Enable strict PDF/A compliance checks in `verify` (default false)" }
                },
                "required": ["action"]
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
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(action) = ZCraftAction::parse(raw_action) else {
            return Ok(error_output(&ZCraftError::invalid_arg(
                format!("unknown zcraft action `{raw_action}`"),
                format!("Valid actions: {}", ZCRAFT_ACTIONS.join(", ")),
            )));
        };

        let result = match action {
            ZCraftAction::Inspect => handle_inspect(ctx, &args).await,
            ZCraftAction::CreatePdf => handle_create_pdf(ctx, &args).await,
            ZCraftAction::MergePdf => handle_merge_pdf(ctx, &args).await,
            ZCraftAction::SplitPdf => handle_split_pdf(ctx, &args).await,
            ZCraftAction::WatermarkPdf => handle_watermark_pdf(ctx, &args).await,
            ZCraftAction::ListForms => handle_list_forms(ctx, &args).await,
            ZCraftAction::FillForm => handle_fill_form(ctx, &args).await,
            ZCraftAction::Preview => handle_preview(ctx, &args).await,
            ZCraftAction::Verify => handle_verify(ctx, &args).await,
            ZCraftAction::Diff => handle_diff(ctx, &args).await,
        };

        match result {
            Ok(out) => Ok(out),
            Err(err) => Ok(error_output(&err)),
        }
    }
}

fn error_output(err: &ZCraftError) -> ToolOutput {
    let payload = serde_json::to_string_pretty(&err.to_agent_json())
        .unwrap_or_else(|_| err.to_string());
    ToolOutput::err(payload)
}

fn map_zenko_err(err: ZenkoError) -> ZCraftError {
    match err {
        ZenkoError::PolicyDenied(msg) => ZCraftError::security(
            msg,
            "Use paths inside the active workspace or `hub:` directory.",
        ),
        other => ZCraftError::io(
            other.to_string(),
            "Verify the path exists and lies within the allowed workspace or `hub:` directory.",
        ),
    }
}

fn resolve_input(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZCraftError> {
    resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        raw,
        true,
    )
    .map_err(map_zenko_err)
}

fn resolve_output(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZCraftError> {
    resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, raw, false)
        .map_err(map_zenko_err)
}

async fn read_bounded_bytes(path: &Path) -> std::result::Result<Vec<u8>, ZCraftError> {
    let meta = tokio::fs::metadata(path).await?;
    if meta.len() > MAX_DOC_FILE_BYTES {
        return Err(ZCraftError::security(
            format!(
                "file `{}` ({} B) exceeds ZCraft cap ({MAX_DOC_FILE_BYTES} B)",
                path.display(),
                meta.len()
            ),
            "Split or trim the document below 32 MiB before processing.",
        ));
    }
    Ok(tokio::fs::read(path).await?)
}

async fn write_output_bytes(path: &Path, bytes: &[u8]) -> std::result::Result<(), ZCraftError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(path, bytes).await?;
    Ok(())
}

fn req_str<'a>(args: &'a Value, key: &str, hint: &str) -> std::result::Result<&'a str, ZCraftError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ZCraftError::invalid_arg(format!("missing required parameter `{key}`"), hint))
}

fn load_document_text_or_ir(
    path: &Path,
    bytes: &[u8],
    display_path: String,
) -> std::result::Result<ZCraftDoc, ZCraftError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "pdf" {
        return inspect_pdf_bytes(bytes, Some(display_path));
    }
    if let Ok(Some(extracted)) =
        try_extract_local_document(path, bytes, DOC_EXTRACT_MAX_OUTPUT_CHARS)
    {
        let fmt = DocumentFormat::from_extension(&ext).unwrap_or(DocumentFormat::Text);
        let mut doc = ZCraftDoc::new(fmt);
        doc.path = Some(display_path);
        doc.metadata.byte_size = bytes.len() as u64;
        doc.metadata.page_count = 1;
        doc.blocks = zenko_zcraft::parse_markdown_to_blocks(&extracted.markdown);
        doc.raw_text = Some(extracted.markdown);
        return Ok(doc);
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    let fmt = DocumentFormat::from_extension(&ext).unwrap_or(DocumentFormat::Text);
    let mut doc = ZCraftDoc::new(fmt);
    doc.path = Some(display_path);
    doc.metadata.byte_size = bytes.len() as u64;
    doc.metadata.page_count = 1;
    doc.blocks = zenko_zcraft::parse_markdown_to_blocks(&text);
    doc.raw_text = Some(text);
    Ok(doc)
}

async fn handle_inspect(ctx: &ToolContext, args: &Value) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_path = req_str(args, "path", "Pass `path` pointing to a PDF or Office/Markdown file.")?;
    let resolved = resolve_input(ctx, raw_path)?;
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
    let bytes = read_bounded_bytes(&resolved).await?;
    let detail = DetailLevel::parse(args.get("detail_level").and_then(Value::as_str));

    let view = tokio::task::spawn_blocking(move || {
        let doc = load_document_text_or_ir(&resolved, &bytes, display)?;
        Ok::<Value, ZCraftError>(doc.to_view_json(detail))
    })
    .await
    .map_err(|e| ZCraftError::io(format!("worker join failed: {e}"), "Retry inspect."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&view).unwrap_or_default(),
    ))
}

async fn handle_create_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_out = req_str(
        args,
        "output",
        "Pass `output` (e.g. `report.pdf` or `hub:artifacts/report.pdf`).",
    )?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);

    let mut markdown = args
        .get("markdown")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    if let Some(md_file) = args
        .get("markdown_file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let md_path = resolve_input(ctx, md_file)?;
        let md_bytes = read_bounded_bytes(&md_path).await?;
        let text = String::from_utf8_lossy(&md_bytes).into_owned();
        markdown = Some(match markdown {
            Some(existing) if !existing.trim().is_empty() => format!("{existing}\n\n{text}"),
            _ => text,
        });
    }

    let mut blocks: Vec<ZCraftBlock> = match args.get("blocks") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `blocks` array: {e}"),
                "Each block must include `kind` (`heading`, `paragraph`, `bullet_list`, `ordered_list`, `table`, `callout`, `code_block`, `key_value`, `image`, `divider`, `page_break`).",
            )
        })?,
        _ => Vec::new(),
    };

    // Jail-validate every Image block path before handing off to krilla
    for block in &mut blocks {
        if let ZCraftBlock::Image { path, .. } = block {
            let safe = resolve_input(ctx, path)?;
            *path = safe.display().to_string();
        }
    }

    if blocks.is_empty()
        && markdown.as_deref().is_none_or(|s| s.trim().is_empty())
        && args
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(ZCraftError::invalid_arg(
            "create_pdf requires `markdown`, `markdown_file`, `blocks`, or `title`",
            "Provide Markdown content or structured `blocks` to compile into a PDF.",
        ));
    }

    let spec = PdfCreateSpec {
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        subject: args.get("subject").and_then(Value::as_str).map(ToOwned::to_owned),
        header_text: args.get("header_text").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        page_size: args.get("page_size").and_then(Value::as_str).map(ToOwned::to_owned),
        margin_pt: args.get("margin_pt").and_then(Value::as_f64).map(|v| v as f32),
        page_numbers: args.get("page_numbers").and_then(Value::as_bool).unwrap_or(true),
        watermark: args.get("watermark").and_then(Value::as_str).map(ToOwned::to_owned),
        markdown,
        blocks,
    };

    let (pdf_bytes, receipt) = tokio::task::spawn_blocking(move || build_pdf_bytes(&spec))
        .await
        .map_err(|e| ZCraftError::layout(format!("PDF build worker failed: {e}"), "Retry create_pdf."))??;

    write_output_bytes(&out_path, &pdf_bytes).await?;

    let payload = json!({
        "success": true,
        "output": display_out,
        "receipt": receipt,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_merge_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_out = req_str(args, "output", "Pass `output` path for the merged PDF.")?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);

    let input_arr = args
        .get("inputs")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ZCraftError::invalid_arg(
                "missing `inputs` array for `merge_pdf`",
                "Pass 2 or more PDF file paths in `inputs`.",
            )
        })?;
    let mut buffers = Vec::with_capacity(input_arr.len());
    for item in input_arr {
        let raw = item.as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
            ZCraftError::invalid_arg(
                "each entry in `inputs` must be a non-empty file path string",
                "Pass an array of PDF path strings.",
            )
        })?;
        let p = resolve_input(ctx, raw)?;
        buffers.push(read_bounded_bytes(&p).await?);
    }

    let (merged, receipt) = tokio::task::spawn_blocking(move || {
        let slices: Vec<&[u8]> = buffers.iter().map(Vec::as_slice).collect();
        merge_pdf_bytes(&slices)
    })
    .await
    .map_err(|e| ZCraftError::io(format!("merge worker failed: {e}"), "Retry merge_pdf."))??;

    write_output_bytes(&out_path, &merged).await?;
    let payload = json!({
        "success": true,
        "output": display_out,
        "receipt": receipt,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_split_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the source PDF.")?;
    let raw_out = req_str(args, "output", "Pass `output` for the extracted PDF.")?;
    let pages = req_str(
        args,
        "pages",
        "Pass `pages` such as `1-3` or `1,4-6`.",
    )?
    .to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (split_bytes, receipt) =
        tokio::task::spawn_blocking(move || split_pdf_bytes(&src_bytes, &pages))
            .await
            .map_err(|e| ZCraftError::io(format!("split worker failed: {e}"), "Retry split_pdf."))??;

    write_output_bytes(&out_path, &split_bytes).await?;
    let payload = json!({
        "success": true,
        "output": display_out,
        "receipt": receipt,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_watermark_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the source PDF.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let watermark = req_str(
        args,
        "watermark",
        "Pass `watermark` text (e.g. `CONFIDENTIAL` or `DRAFT`).",
    )?
    .to_string();
    let pages = args.get("pages").and_then(Value::as_str).map(ToOwned::to_owned);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (wm_bytes, receipt) = tokio::task::spawn_blocking(move || {
        watermark_pdf_bytes(&src_bytes, &watermark, pages.as_deref())
    })
    .await
    .map_err(|e| ZCraftError::io(format!("watermark worker failed: {e}"), "Retry watermark_pdf."))??;

    write_output_bytes(&out_path, &wm_bytes).await?;
    let payload = json!({
        "success": true,
        "output": display_out,
        "receipt": receipt,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_list_forms(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let bytes = read_bounded_bytes(&in_path).await?;

    let fields = tokio::task::spawn_blocking(move || list_pdf_forms_bytes(&bytes))
        .await
        .map_err(|e| ZCraftError::form(format!("form worker failed: {e}"), "Retry list_forms."))??;

    let payload = json!({
        "path": display,
        "field_count": fields.len(),
        "fields": fields,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_fill_form(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a fillable PDF form.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let vals_obj = args
        .get("values")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            ZCraftError::invalid_arg(
                "missing `values` JSON object for `fill_form`",
                "Pass `values` mapping field names from `list_forms` to string/bool/number values.",
            )
        })?;
    let mut values = BTreeMap::new();
    for (k, v) in vals_obj {
        let str_val = match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        values.insert(k.clone(), str_val);
    }

    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (filled_bytes, filled_count, missing_fields) =
        tokio::task::spawn_blocking(move || fill_pdf_forms(&src_bytes, &values))
            .await
            .map_err(|e| ZCraftError::form(format!("fill_form worker failed: {e}"), "Retry fill_form."))??;

    write_output_bytes(&out_path, &filled_bytes).await?;
    let payload = json!({
        "success": true,
        "output": display_out,
        "filled_count": filled_count,
        "missing_fields": missing_fields,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_preview(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document to rasterize.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let pages = args.get("pages").and_then(Value::as_str).map(ToOwned::to_owned);
    let dpi = args.get("dpi").and_then(Value::as_f64).map(|d| d as f32);
    let pdf_bytes = read_bounded_bytes(&in_path).await?;

    let rendered = tokio::task::spawn_blocking(move || {
        render_pdf_pages_to_png(pdf_bytes, pages.as_deref(), dpi)
    })
    .await
    .map_err(|e| ZCraftError::layout(format!("preview worker failed: {e}"), "Retry preview."))??;

    let img_dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
    tokio::fs::create_dir_all(&img_dir).await?;
    let ts = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");

    let mut saved_entries = Vec::with_capacity(rendered.len());
    let mut first_abs: Option<String> = None;
    let mut first_hub: Option<String> = None;
    let mut first_bytes: usize = 0;

    for item in rendered {
        let fname = format!("zcraft_p{}_{ts}.png", item.page);
        let file_path = img_dir.join(&fname);
        tokio::fs::write(&file_path, &item.png_bytes).await?;
        let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{fname}");
        let abs_str = file_path.display().to_string();
        if first_abs.is_none() {
            first_abs = Some(abs_str.clone());
            first_hub = Some(hub_ref.clone());
            first_bytes = item.byte_len;
        }
        saved_entries.push(json!({
            "page": item.page,
            "width_px": item.width_px,
            "height_px": item.height_px,
            "bytes": item.byte_len,
            "hub_path": hub_ref,
            "path": abs_str,
        }));
    }

    let payload = json!({
        "success": true,
        "source": display_in,
        "renderer": "hayro_pure_rust_cpu",
        "rendered_pages": saved_entries,
    });
    let mut out = ToolOutput::ok(serde_json::to_string_pretty(&payload).unwrap_or_default());
    if let Some(abs_path) = first_abs {
        let vision_attached = first_bytes > 0 && first_bytes <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
        out.metadata = Some(json!({
            "path": abs_path,
            "hub_path": first_hub,
            "bytes": first_bytes,
            "vision_attached": vision_attached,
        }));
    }
    Ok(out)
}

async fn handle_verify(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document to validate.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let check_pdf_a = args.get("pdf_a").and_then(Value::as_bool).unwrap_or(false);
    let pdf_bytes = read_bounded_bytes(&in_path).await?;

    let report = tokio::task::spawn_blocking(move || validate_pdf_bytes(&pdf_bytes, check_pdf_a))
        .await
        .map_err(|e| ZCraftError::validation(format!("verify worker failed: {e}"), "Retry verify."))??;

    let payload = json!({
        "path": display_in,
        "report": report,
    });
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    ))
}

async fn handle_diff(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_a = req_str(args, "path", "Pass `path` (first document) and `path_b` (second document).")?;
    let raw_b = req_str(args, "path_b", "Pass `path_b` pointing to the second document to compare.")?;
    let path_a = resolve_input(ctx, raw_a)?;
    let path_b = resolve_input(ctx, raw_b)?;
    let disp_a = format_display_rel_path(&path_a, &ctx.workspace_dir, &ctx.hub_dir, raw_a);
    let disp_b = format_display_rel_path(&path_b, &ctx.workspace_dir, &ctx.hub_dir, raw_b);
    let bytes_a = read_bounded_bytes(&path_a).await?;
    let bytes_b = read_bounded_bytes(&path_b).await?;

    let report = tokio::task::spawn_blocking(move || {
        let doc_a = load_document_text_or_ir(&path_a, &bytes_a, disp_a.clone())?;
        let doc_b = load_document_text_or_ir(&path_b, &bytes_b, disp_b.clone())?;
        let diff = diff_document_texts(&doc_a.plain_text(), &doc_b.plain_text());
        Ok::<Value, ZCraftError>(json!({
            "file_a": disp_a,
            "file_b": disp_b,
            "diff": diff,
        }))
    })
    .await
    .map_err(|e| ZCraftError::io(format!("diff worker failed: {e}"), "Retry diff."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ctx(ws: &Path, hub: &Path) -> ToolContext {
        ToolContext {
            session_id: "test_zcraft".into(),
            workspace_dir: ws.to_path_buf(),
            hub_dir: hub.to_path_buf(),
            data_dir: hub.to_path_buf(),
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 64 * 1024,
            headless_no_wait: true,
            demote_bg: std::sync::Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        }
    }

    #[tokio::test]
    async fn zcraft_tool_create_preview_verify_and_jail_guard() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_tool_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create PDF
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "brief.pdf",
                    "title": "ZCraft Live Test",
                    "theme": "obsidian_vermilion",
                    "markdown": "# Executive Brief\n\nPure-Rust PDF pipeline verified."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create failed: {}", created.content);
        assert!(ws.join("brief.pdf").is_file());

        // 2. Preview -> PNG auto-attached for multimodal vision
        let preview = tool
            .execute(
                &ctx,
                json!({
                    "action": "preview",
                    "path": "brief.pdf",
                    "pages": "1",
                    "dpi": 96
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!preview.is_error, "preview failed: {}", preview.content);
        let meta = preview.metadata.expect("vision metadata");
        assert_eq!(meta["vision_attached"], json!(true));
        let png_path = meta["path"].as_str().unwrap();
        assert!(Path::new(png_path).is_file());

        // 3. Verify PDF/A checks
        let verified = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "brief.pdf", "pdf_a": true }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verified.is_error);
        assert!(verified.content.contains("\"valid\": true"));

        // 4. Reject workspace jail escape
        let escaped = tool
            .execute(
                &ctx,
                json!({ "action": "inspect", "path": "../../../etc/passwd" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(escaped.is_error);

        let _ = std::fs::remove_dir_all(&base);
    }
}
