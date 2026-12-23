//! Deferred `zcraft` Tool — 100% Pure-Rust Office & PDF Productivity Suite.
//!
//! Stage 1 + Stage 2 + Stage 3 + Stage 4 capabilities (zero Python/Node/LibreOffice/Poppler):
//! - `inspect`: PDF, DOCX, XLSX/CSV & PPTX structural inspection (metadata, pages, sheets, slides, formulas, tracked changes, comments)
//! - `create_pdf` / `create_docx` / `create_xlsx` / `create_pptx`: Styled PDF (`krilla`), DOCX, XLSX & PPTX (TrueType overflow-solved!)
//! - `edit_docx` / `redline_docx`: Lossless path-addressed (`p[N]`, `table[T].r[R].c[C]`) editing & native Word Tracked Changes + comments
//! - `fill_template`: Lossless cross-run zero-regex template engine on both `.docx` & `.pptx` (`{{var}}`, `{{#if}}`, `{{#each}}`)
//! - `edit_xlsx` / `formula_check`: Lossless chart/style-preserving XLSX editing + 35+ function formula/cycle auditor
//! - `edit_pptx`: Lossless SlideMaster/theme/chart/media-preserving PPTX editing, speaker notes & slide appending
//! - `convert`: Pure-Rust cross-format conversion (DOCX/XLSX/PPTX/CSV/MD/PDF)
//! - `merge_pdf` / `split_pdf` / `watermark_pdf` / `list_forms` / `fill_form`: Structural PDF & AcroForms
//! - `preview`: Pure-Rust CPU PNG rasterization (`hayro`, including DOCX/XLSX/PPTX -> krilla PDF -> hayro PNG!)
//! - `verify`: Deterministic structural, OOXML tag-balance, formula-error, TrueType slide overflow/overlap & PDF/A linter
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
    DOC_EXTRACT_MAX_OUTPUT_CHARS, HUB_SUBDIR_MEDIA_IMAGES, HUB_SUBDIR_ZCRAFT,
    HUB_SUBDIR_ZCRAFT_TEMPLATES, Result, RiskLevel, TOOL_ZCRAFT, Tool, ToolConcurrency, ToolContext,
    ToolExposure, ToolOutput, ToolSet, ToolSpec, ZCRAFT_ACTIONS, ZCRAFT_VISION_MAX_IMAGE_BYTES,
    ZCraftAction, ZenkoError, is_zcraft_args_mutating,
};
use zenko_zcraft::constants::{
    BATCH_MODE_NAMES, DOCUMENT_THEMES, DOCX_REVIEW_MODES, INGEST_OUTPUT_MODES,
    MAIL_MERGE_OUTPUT_MODES, MAX_DOC_FILE_BYTES, PAGE_SIZE_PRESETS, PDF_CONFORMANCE_PROFILES,
    PDF_ORIENTATIONS, PPTX_PDF_EXPORT_MODES, SLIDE_ANIMATION_KINDS, SLIDE_TRANSITION_NAMES,
    XLSX_PIVOT_AGGS, is_convertible_to_md_ext, is_extended_ingest_ext,
};
use zenko_zcraft::{
    BatchMode, DetailLevel, DocumentFormat, DocxCreateSpec, DocxEditRequest, DocxRedlineRequest,
    DocxReviewRequest, ImagePageInput, MailMergeOutputMode, MailMergeRequest, PdfAnnotationSpec,
    PdfBookmarkSpec, PdfCreateSpec, PdfFormFieldSpec, PdfMargins, PdfPageLabelRange,
    PdfProtectRequest, PdfSpatialOptions, PdfStampRequest, PptxCreateSpec, PptxEditRequest,
    PptxOrganizeRequest, PptxPdfExportMode, SheetSpec, SlideAnimationKind, SlideSpec,
    TemplateFormat, XlsxCellPatch, XlsxCreateSpec, XlsxEditRequest, XlsxFilterSpec,
    XlsxPivotRequest, XlsxSortSpec, XlsxStreamRequest, XlsxTransformRequest, ZCraftBatchOp,
    ZCraftBatchRequest, ZCraftBlock, ZCraftDoc, ZCraftError, add_pdf_form_fields_bytes,
    annotate_pdf_bytes, build_docx_bytes, build_pdf_bytes, build_pptx_bytes, build_xlsx_bytes,
    compile_docx_from_template, compile_pdf_from_template, compile_pptx_from_template,
    compress_pdf_bytes, convert_bytes_to_markdown, csv_to_merge_records, csv_to_xlsx_bytes,
    diff_document_texts, digest_zip_archive_bytes, docx_to_markdown, docx_to_pdf_bytes,
    dump_document_blueprint, edit_docx_bytes, edit_pptx_bytes, edit_xlsx_bytes,
    evaluate_workbook_formulas, execute_zcraft_batch, extract_pdf_spatial, fill_docx_template_bytes,
    fill_pdf_forms, fill_pptx_template_bytes, find_template, images_to_pdf_bytes,
    inspect_docx_bytes, inspect_pdf_bytes, inspect_pptx_bytes, inspect_xlsx_bytes,
    list_pdf_annotations_bytes, list_pdf_bookmarks_bytes, list_pdf_forms_bytes, list_templates,
    list_zcraft_themes, mail_merge_docx_bytes, merge_pdf_bytes, organize_pdf_bytes, organize_pptx_bytes, parse_csv,
    parse_xlsx_workbook, pivot_xlsx_bytes, pptx_to_markdown, pptx_to_pdf_bytes,
    pptx_to_pdf_with_mode, protect_pdf_bytes, read_xlsx_range_bytes, redact_pdf_bytes,
    redline_docx_bytes, render_pdf_pages_to_png, review_docx_bytes, run_zcraft_qa_gate,
    sanitize_pdf_bytes, search_pdf_bytes, set_pdf_bookmarks_bytes, set_pdf_page_labels_bytes,
    split_pdf_bytes, stamp_pdf_bytes, stream_xlsx_rows_bytes, transform_xlsx_bytes,
    unlock_pdf_bytes, validate_docx_bytes,
    validate_pdf_bytes, validate_pptx_bytes, validate_xlsx_bytes, visual_diff_documents_bytes,
    watermark_pdf_bytes, xlsx_to_csv, xlsx_to_markdown, xlsx_to_pdf_bytes,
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
            description: "Pure-Rust PDF, DOCX, XLSX/CSV & PPTX productivity suite (ZCraft): create styled PDFs/DOCX/XLSX/PPTX with TrueType slide overflow solving, surgically edit or redline Office docs, audit Excel formulas, fill templates & AcroForms, convert formats, merge/split/watermark PDFs, rasterize PNG previews, validate, and diff.".into(),
            parameters: build_zcraft_parameters_schema(themes, page_sizes),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args.get("action").and_then(Value::as_str).unwrap_or("");
        let Some(action) = ZCraftAction::parse(raw_action) else {
            return Ok(error_output(&ZCraftError::invalid_arg(
                format!("unknown zcraft action `{raw_action}`"),
                format!("Valid actions: {}", ZCRAFT_ACTIONS.join(", ")),
            )));
        };

        let result = match action {
            ZCraftAction::ListTemplates => handle_list_templates(ctx, &args).await,
            ZCraftAction::Inspect => handle_inspect(ctx, &args).await,
            ZCraftAction::ToMarkdown => handle_to_markdown(ctx, &args).await,
            ZCraftAction::Dump => handle_dump(ctx, &args).await,
            ZCraftAction::Batch => handle_batch(ctx, &args).await,
            ZCraftAction::DigestArchive => handle_digest_archive(ctx, &args).await,
            ZCraftAction::CreatePdf => handle_create_pdf(ctx, &args).await,
            ZCraftAction::CreateDocx => handle_create_docx(ctx, &args).await,
            ZCraftAction::EditDocx => handle_edit_docx(ctx, &args).await,
            ZCraftAction::RedlineDocx => handle_redline_docx(ctx, &args).await,
            ZCraftAction::ReviewDocx => handle_review_docx(ctx, &args).await,
            ZCraftAction::MailMerge => handle_mail_merge(ctx, &args).await,
            ZCraftAction::FillTemplate => handle_fill_template(ctx, &args).await,
            ZCraftAction::CreateXlsx => handle_create_xlsx(ctx, &args).await,
            ZCraftAction::EditXlsx => handle_edit_xlsx(ctx, &args).await,
            ZCraftAction::ReadRange => handle_read_range(ctx, &args).await,
            ZCraftAction::TransformXlsx => handle_transform_xlsx(ctx, &args).await,
            ZCraftAction::PivotXlsx => handle_pivot_xlsx(ctx, &args).await,
            ZCraftAction::StreamXlsx => handle_stream_xlsx(ctx, &args).await,
            ZCraftAction::FormulaCheck => handle_formula_check(ctx, &args).await,
            ZCraftAction::CreatePptx => handle_create_pptx(ctx, &args).await,
            ZCraftAction::EditPptx => handle_edit_pptx(ctx, &args).await,
            ZCraftAction::OrganizePptx => handle_organize_pptx(ctx, &args).await,
            ZCraftAction::Convert => handle_convert(ctx, &args).await,
            ZCraftAction::MergePdf => handle_merge_pdf(ctx, &args).await,
            ZCraftAction::SplitPdf => handle_split_pdf(ctx, &args).await,
            ZCraftAction::OrganizePdf => handle_organize_pdf(ctx, &args).await,
            ZCraftAction::CompressPdf => handle_compress_pdf(ctx, &args).await,
            ZCraftAction::RedactPdf => handle_redact_pdf(ctx, &args).await,
            ZCraftAction::ImagesToPdf => handle_images_to_pdf(ctx, &args).await,
            ZCraftAction::StampPdf => handle_stamp_pdf(ctx, &args).await,
            ZCraftAction::SanitizePdf => handle_sanitize_pdf(ctx, &args).await,
            ZCraftAction::WatermarkPdf => handle_watermark_pdf(ctx, &args).await,
            ZCraftAction::SearchPdf => handle_search_pdf(ctx, &args).await,
            ZCraftAction::ListAnnotations => handle_list_annotations(ctx, &args).await,
            ZCraftAction::AnnotatePdf => handle_annotate_pdf(ctx, &args).await,
            ZCraftAction::ProtectPdf => handle_protect_pdf(ctx, &args).await,
            ZCraftAction::UnlockPdf => handle_unlock_pdf(ctx, &args).await,
            ZCraftAction::AddFormFields => handle_add_form_fields(ctx, &args).await,
            ZCraftAction::ListBookmarks => handle_list_bookmarks(ctx, &args).await,
            ZCraftAction::SetBookmarks => handle_set_bookmarks(ctx, &args).await,
            ZCraftAction::SetPageLabels => handle_set_page_labels(ctx, &args).await,
            ZCraftAction::ListForms => handle_list_forms(ctx, &args).await,
            ZCraftAction::FillForm => handle_fill_form(ctx, &args).await,
            ZCraftAction::Preview => handle_preview(ctx, &args).await,
            ZCraftAction::Verify => handle_verify(ctx, &args).await,
            ZCraftAction::Diff => handle_diff(ctx, &args).await,
            ZCraftAction::VisualDiff => handle_visual_diff(ctx, &args).await,
        };

        match result {
            Ok(out) => Ok(out),
            Err(err) => Ok(error_output(&err)),
        }
    }
}

fn build_zcraft_parameters_schema(themes: Vec<&str>, page_sizes: Vec<&str>) -> Value {
    let mut props = serde_json::Map::new();
    let entries: [(&str, Value); 39] = [
        (
            "action",
            json!({
                "type": "string",
                "enum": ZCRAFT_ACTIONS,
                "description": "Operation: `inspect`, `to_markdown`, `dump`, `batch`, `digest_archive`, `create_pdf`, `create_docx`, `edit_docx`, `redline_docx`, `fill_template`, `create_xlsx`, `edit_xlsx`, `formula_check`, `create_pptx`, `edit_pptx`, `convert`, `merge_pdf`, `split_pdf`, `organize_pdf`, `compress_pdf`, `redact_pdf`, `images_to_pdf`, `stamp_pdf`, `sanitize_pdf`, `watermark_pdf`, `list_forms`, `fill_form`, `preview`, `verify`, or `diff`"
            }),
        ),
        ("path", json!({ "type": "string", "description": "Input document path (workspace-relative, `hub:...`, or `artifact:...`)" })),
        ("output", json!({ "type": "string", "description": "Output file path (workspace-relative or `hub:...`) for mutating actions" })),
        ("inputs", json!({ "type": "array", "items": { "type": "string" }, "description": "Ordered input PDF paths for `merge_pdf` (2..32 files)" })),
        ("path_b", json!({ "type": "string", "description": "Second document path for `diff`" })),
        ("detail_level", json!({ "type": "string", "enum": ["metadata_only", "summary", "full"], "description": "Verbosity for `inspect` (default `summary`)" })),
        ("title", json!({ "type": "string", "description": "Document title for `create_pdf` / `create_docx` / `create_xlsx` / `create_pptx`" })),
        ("subtitle", json!({ "type": "string", "description": "Optional subtitle" })),
        ("author", json!({ "type": "string", "description": "Author name for metadata or `redline_docx` Tracked Changes" })),
        ("subject", json!({ "type": "string", "description": "Optional subject metadata" })),
        ("header_text", json!({ "type": "string", "description": "Optional running header text" })),
        ("theme", json!({ "type": "string", "enum": themes, "description": "60/30/10 document theme (default `vermilion_print`)" })),
        ("page_size", json!({ "type": "string", "enum": page_sizes, "description": "Page geometry preset (default `letter`)" })),
        ("aspect", json!({ "type": "string", "enum": ["16:9", "4:3"], "description": "Slide canvas aspect ratio for `create_pptx` (default `16:9`)" })),
        ("margin_pt", json!({ "type": "number", "description": "Page margin in PDF points (18..144, default 54)" })),
        ("page_numbers", json!({ "type": "boolean", "description": "Render `Page N / M` footer (default true)" })),
        ("slide_numbers", json!({ "type": "boolean", "description": "Render `N / M` slide footer in `create_pptx` (default true)" })),
        ("watermark", json!({ "type": "string", "description": "Diagonal translucent watermark text (e.g. `DRAFT`, `CONFIDENTIAL`)" })),
        ("markdown", json!({ "type": "string", "description": "Markdown body for `create_pdf` / `create_docx` / `create_pptx`" })),
        ("markdown_file", json!({ "type": "string", "description": "Optional path to a Markdown file to compile" })),
        ("blocks", json!({ "type": "array", "items": { "type": "object" }, "description": "Structured ZCraft blocks (`heading`, `paragraph`, `bullet_list`, `ordered_list`, `task_list`, `table`, `callout`, `code_block`, `key_value`, `image`, `chart`, `qr_code`, `card`, `columns`, `equation`, `divider`, `page_break`)" })),
        ("sheets", json!({ "type": "array", "items": { "type": "object" }, "description": "Worksheet specs for `create_xlsx`: `[{ name, headers, rows, freeze_header?, auto_filter?, column_formats?, conditional_rules?, data_validations?: [{ range, options, allow_blank? }], charts?: [{ kind: \"column\"|\"bar\"|\"line\"|\"pie\"|\"area\", title?, categories, series: [{ name, values }], show_legend?, show_values? }] }]`" })),
        ("cell_updates", json!({ "type": "array", "items": { "type": "object" }, "description": "Cell patches for `edit_xlsx`: `[{ cell: \"Sheet1!B4\", sheet?, value }]` (supports numbers, strings, booleans, and `=...` formulas)" })),
        ("append_rows", json!({ "type": "object", "description": "Map of sheet name -> array of rows to append in `edit_xlsx`" })),
        ("add_sheets", json!({ "type": "array", "items": { "type": "string" }, "description": "Optional new worksheet names to add in `edit_xlsx`" })),
        ("sheet_name", json!({ "type": "string", "description": "Optional worksheet name for `convert` (`xlsx->csv` or `csv->xlsx`)" })),
        ("slides", json!({ "type": "array", "items": { "type": "object" }, "description": "Slide specs for `create_pptx`: `[{ layout?, kicker?, title, subtitle?, bullets?, left_title?, left_items?, right_title?, right_items?, metrics?, table?, chart?: { kind, title?, categories, series }, svg?: \"<svg viewBox=...>...</svg>\", image?: \"local/image.png\", image_caption?, diagram?: { kind: \"timeline\"|\"process\"|\"funnel\"|\"matrix_2x2\", items: [{ title, metric?, detail? }] }, transition?: \"fade\"|\"push\"|\"wipe\"|\"morph\"|\"cut\"|\"split\", animation?: \"appear\"|\"fade\"|\"fly_in\"|\"wipe\", animate_by_paragraph?, code?, quote?, quote_author?, notes? }]`" })),
        ("add_slides", json!({ "type": "array", "items": { "type": "object" }, "description": "New slides appended cleanly in `edit_pptx` preserving existing SlideMaster/theme" })),
        ("notes_updates", json!({ "type": "object", "description": "Map of 0-based slide index string (e.g. `\"0\"`) -> speaker notes text in `edit_pptx`" })),
        ("slide_index", json!({ "type": "integer", "description": "Optional 0-based slide index restricting `find`/`replace` in `edit_pptx`" })),
        ("selector", json!({ "type": "string", "description": "Addressable node selector (`p[N]`, `table[T].r[R].c[C]` for DOCX; `slide[N].title|body|shape[K]|notes` for PPTX)" })),
        ("text", json!({ "type": "string", "description": "New text for selector-based `edit_docx` / `edit_pptx`" })),
        ("append_paragraph", json!({ "type": "string", "description": "Paragraph text to append to end of DOCX in `edit_docx`" })),
        ("find", json!({ "type": "string", "description": "Literal text to find across coalesced runs in `edit_docx` / `redline_docx` / `edit_pptx`" })),
        ("replace", json!({ "type": "string", "description": "Replacement text in `edit_docx` / `redline_docx` / `edit_pptx`" })),
        ("comment", json!({ "type": "string", "description": "Optional Word margin comment attached to `redline_docx` changes" })),
        ("variables", json!({ "type": "object", "description": "Structured JSON variable map for `fill_template` (`.docx`/`.pptx`) or data-driven `create_pdf` / `create_docx` / `create_pptx` (`{{var}}`, `{{#if}}`, `{{#each}}`)" })),
        ("target_format", json!({ "type": "string", "enum": ["pdf", "docx", "xlsx", "pptx", "csv", "md", "txt"], "description": "Target format for `convert` (inferred from `output` extension if omitted)" })),
        ("pages", json!({ "type": "string", "description": "1-based page/slide range like `1`, `1-3`, or `1-3,5` (for `split_pdf`, `watermark_pdf`, `preview`)" })),
    ];
    for (k, v) in entries {
        props.insert(k.to_string(), v);
    }
    props.insert("dpi".into(), json!({ "type": "number", "description": "Rasterization DPI for `preview` (72..300, default 144)" }));
    props.insert("values".into(), json!({ "type": "object", "description": "Key-value map of AcroForm field names to values for `fill_form`" }));
    props.insert("pdf_a".into(), json!({ "type": "boolean", "description": "Enable strict PDF/A checks in `verify` (default false)" }));
    props.insert("render_smoke".into(), json!({ "type": "boolean", "description": "Run Page-1 PNG smoke rasterization inside `verify` closed-loop QA gate (default false)" }));
    props.insert("max_depth".into(), json!({ "type": "integer", "description": "Max nested ZIP recursion depth for `digest_archive` (1..3, default 3)" }));
    props.insert("save_to_vault".into(), json!({ "type": "boolean", "description": "Mirror generated/edited output into Zenko's ZCraft vault (`hub:zcraft/`, default true)" }));
    props.insert("ops".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered operation list for atomic `batch`: `[{ op: \"edit_docx\"|\"redline_docx\"|\"fill_template\"|\"edit_xlsx\"|\"assert_formulas_clean\"|\"edit_pptx\"|\"assert_layout_clean\", ... }]`" }));
    props.insert("batch_mode".into(), json!({ "type": "string", "enum": BATCH_MODE_NAMES, "description": "Rollback policy for `batch` (default `atomic`: byte-identical rollback on any op or OPC schema failure)" }));
    props.insert("verify_schema".into(), json!({ "type": "boolean", "description": "Verify ECMA-376 OPC/OOXML schema integrity before committing `batch` (default true)" }));
    props.insert("default_transition".into(), json!({ "type": "string", "enum": SLIDE_TRANSITION_NAMES, "description": "Optional default PowerPoint slide transition for `create_pptx` (e.g. `fade` or Office 365 `morph`)" }));
    props.insert("offset_chars".into(), json!({ "type": "integer", "description": "Starting character offset for bounded chunked reading in `to_markdown` (default 0)" }));
    props.insert("max_chars".into(), json!({ "type": "integer", "description": "Max characters to return per call in `to_markdown` (default 48000)" }));
    props.insert("output_mode".into(), json!({ "type": "string", "enum": INGEST_OUTPUT_MODES, "description": "Output format for `to_markdown`: `markdown` (default), `chunks` (heading-aware grounded RAG chunks with page & bbox), or `json` (full spatial blocks + OCR telemetry)" }));
    props.insert("strip_artifacts".into(), json!({ "type": "boolean", "description": "Strip repeating PDF headers, footers & page numbers in spatial `to_markdown` (default true)" }));
    props.insert("chunk_max_chars".into(), json!({ "type": "integer", "description": "Target max characters per semantic RAG chunk when `output_mode` is `chunks` or `json` (default 1600)" }));
    props.insert("toc".into(), json!({ "type": "boolean", "description": "Generate a 2-pass clickable Table of Contents with dot leaders & exact page numbers in `create_pdf` (default false)" }));
    props.insert("cover_page".into(), json!({ "type": "boolean", "description": "Render a dedicated full-page typographic cover page in `create_pdf` (default false)" }));
    props.insert("orientation".into(), json!({ "type": "string", "enum": PDF_ORIENTATIONS, "description": "Page orientation override (`portrait` | `landscape`) for `create_pdf`" }));
    props.insert("margins".into(), json!({ "type": "object", "description": "Asymmetric PDF margins in points (`{ top, right, bottom, left }`, each clamped to 18..144)" }));
    props.insert("footer_text".into(), json!({ "type": "string", "description": "Custom running footer template for `create_pdf` or `stamp_pdf` supporting `{{page}}`, `{{total}}`, and `{{bates}}`" }));
    props.insert("page_order".into(), json!({ "type": "array", "items": { "type": "integer" }, "description": "1-based desired page order for `organize_pdf` (e.g. `[3, 1, 2]`)" }));
    props.insert("rotations".into(), json!({ "type": "object", "description": "Map of 1-based page number string -> clockwise degrees (`0|90|180|270`) for `organize_pdf`" }));
    props.insert("delete_pages".into(), json!({ "type": "array", "items": { "type": "integer" }, "description": "1-based page numbers to delete in `organize_pdf`" }));
    props.insert("strip_metadata".into(), json!({ "type": "boolean", "description": "Also strip Info & XMP metadata during `compress_pdf` (default false)" }));
    props.insert("terms".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Literal strings/PII terms to destructively scrub in `redact_pdf`" }));
    props.insert("replacement".into(), json!({ "type": "string", "description": "Replacement mask string for `redact_pdf` (default `[REDACTED]`)" }));
    props.insert("case_insensitive".into(), json!({ "type": "boolean", "description": "Match `terms` case-insensitively in `redact_pdf` (default true)" }));
    props.insert("fit_to_page".into(), json!({ "type": "boolean", "description": "Scale images to fit inside `page_size` margins in `images_to_pdf` (default true)" }));
    props.insert("captions".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Optional per-image captions matching `inputs` in `images_to_pdf`" }));
    props.insert("bates_prefix".into(), json!({ "type": "string", "description": "Bates numbering prefix for `stamp_pdf` (e.g. `EXH-` -> `EXH-0001`)" }));
    props.insert("bates_start".into(), json!({ "type": "integer", "description": "Starting Bates number for `stamp_pdf` (default 1)" }));
    props.insert("bates_digits".into(), json!({ "type": "integer", "description": "Zero-padded Bates width for `stamp_pdf` (1..10, default 4)" }));
    props.insert("query".into(), json!({ "type": "string", "description": "Literal search query for coordinate-grounded `search_pdf`" }));
    props.insert("annotations".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Annotation specs for `annotate_pdf`: `[{ kind: \"highlight\"|\"underline\"|\"strikeout\"|\"note\"|\"freetext\", find_text?, page?, rect?: [x,y,w,h], contents?, author?, color?: \"#RRGGBB\" }]`" }));
    props.insert("user_password".into(), json!({ "type": "string", "description": "Open password for `protect_pdf` (AES-256)" }));
    props.insert("owner_password".into(), json!({ "type": "string", "description": "Owner/permissions password for `protect_pdf`" }));
    props.insert("password".into(), json!({ "type": "string", "description": "Decryption password for `unlock_pdf`" }));
    props.insert("allow_print".into(), json!({ "type": "boolean", "description": "Allow printing in `protect_pdf` (default true)" }));
    props.insert("allow_copy".into(), json!({ "type": "boolean", "description": "Allow text copy in `protect_pdf` (default true)" }));
    props.insert("allow_modify".into(), json!({ "type": "boolean", "description": "Allow content edits in `protect_pdf` (default false)" }));
    props.insert("allow_annotate".into(), json!({ "type": "boolean", "description": "Allow annotations & form filling in `protect_pdf` (default true)" }));
    props.insert("fields".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Interactive AcroForm field specs for `add_form_fields`: `[{ name, kind: \"text\"|\"checkbox\"|\"dropdown\", page, rect: [x,y,w,h], default_value?, options?, required?, readonly? }]`" }));
    props.insert("bookmarks".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Outline bookmark entries for `set_bookmarks`: `[{ title, page, level? }]`" }));
    props.insert("page_labels".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Logical `/PageLabels` ranges for `set_page_labels`: `[{ start_page, style: \"decimal\"|\"roman_lower\"|\"roman_upper\"|\"alpha_lower\"|\"alpha_upper\"|\"none\", prefix?, start_at? }]`" }));
    props.insert("range".into(), json!({ "type": "string", "description": "Targeted Excel A1 range for `read_range`, e.g. `Sales!A1:F25` or `A1:D10`" }));
    props.insert("sheet".into(), json!({ "type": "string", "description": "Source worksheet name for `transform_xlsx` (defaults to first sheet)" }));
    props.insert("target_sheet".into(), json!({ "type": "string", "description": "Target worksheet name for `transform_xlsx` or `pivot_xlsx`" }));
    props.insert("has_header".into(), json!({ "type": "boolean", "description": "Treat row 1 as headers in `transform_xlsx` (default true)" }));
    props.insert("filters".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Row filters for `transform_xlsx`: `[{ column, op: \"eq\"|\"ne\"|\"gt\"|\"gte\"|\"lt\"|\"lte\"|\"contains\"|\"starts_with\"|\"ends_with\"|\"not_empty\"|\"is_empty\", value? }]`" }));
    props.insert("sort_by".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Multi-key sort specs for `transform_xlsx`: `[{ column, descending? }]`" }));
    props.insert("deduplicate_columns".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Column names/letters used to deduplicate rows in `transform_xlsx`" }));
    props.insert("deduplicate_all".into(), json!({ "type": "boolean", "description": "Deduplicate across all columns in `transform_xlsx` (default false)" }));
    props.insert("limit".into(), json!({ "type": "integer", "description": "Optional max data rows to retain after filtering & sorting in `transform_xlsx`" }));
    props.insert("source_sheet".into(), json!({ "type": "string", "description": "Source worksheet name for `pivot_xlsx` (defaults to first sheet)" }));
    props.insert("row_field".into(), json!({ "type": "string", "description": "Row grouping column name/letter for `pivot_xlsx` (e.g. `Region`)" }));
    props.insert("col_field".into(), json!({ "type": "string", "description": "Optional column cross-tab field for `pivot_xlsx` (e.g. `Quarter`)" }));
    props.insert("value_field".into(), json!({ "type": "string", "description": "Value column name/letter to aggregate in `pivot_xlsx` (e.g. `Revenue`)" }));
    props.insert("agg".into(), json!({ "type": "string", "enum": XLSX_PIVOT_AGGS, "description": "Pivot aggregation function (`sum` | `avg` | `count` | `min` | `max`, default `sum`)" }));
    props.insert("live_formulas".into(), json!({ "type": "boolean", "description": "Emit live `=SUMIFS`/`=COUNTIFS`/`=AVERAGEIFS` + `=SUM` formulas in `pivot_xlsx` (default true)" }));
    props.insert("review_mode".into(), json!({ "type": "string", "enum": DOCX_REVIEW_MODES, "description": "Tracked-changes review action for `review_docx`: `list` | `accept_all` | `reject_all` | `accept_by_author` | `reject_by_author`" }));
    props.insert("remove_comments".into(), json!({ "type": "boolean", "description": "Remove all Word margin comments in `review_docx` (default false)" }));
    props.insert("resolve_comment_ids".into(), json!({ "type": "array", "items": { "type": "string" }, "description": "Specific comment ID strings to resolve/remove in `review_docx`" }));
    props.insert("records".into(), json!({ "type": "array", "items": { "type": "object" }, "description": "Recipient JSON record objects for bulk `mail_merge` (1..100 records)" }));
    props.insert("records_csv".into(), json!({ "type": "string", "description": "Optional path to a CSV file supplying recipient rows for `mail_merge`" }));
    props.insert("merge_output_mode".into(), json!({ "type": "string", "enum": MAIL_MERGE_OUTPUT_MODES, "description": "Output format for `mail_merge`: `zip_docx` (default), `zip_pdf`, or `merged_pdf`" }));
    props.insert("filename_field".into(), json!({ "type": "string", "description": "Optional record field name used to name individual files in `mail_merge`" }));
    props.insert("default_animation".into(), json!({ "type": "string", "enum": SLIDE_ANIMATION_KINDS, "description": "Optional default PowerPoint `<p:timing>` entrance animation for `create_pptx` (`appear` | `fade` | `fly_in` | `wipe`)" }));
    props.insert("slide_order".into(), json!({ "type": "array", "items": { "type": "integer" }, "description": "1-based desired slide order for `organize_pptx` (e.g. `[4, 1, 2]`)" }));
    props.insert("duplicate_slides".into(), json!({ "type": "array", "items": { "type": "integer" }, "description": "1-based slide indices to duplicate in `organize_pptx`" }));
    props.insert("delete_slides".into(), json!({ "type": "array", "items": { "type": "integer" }, "description": "1-based slide indices to delete in `organize_pptx`" }));
    props.insert("export_mode".into(), json!({ "type": "string", "enum": PPTX_PDF_EXPORT_MODES, "description": "PPTX -> PDF export layout mode for `convert` (`slides` | `notes_pages` | `handouts_2` | `handouts_3` | `handouts_4` | `handouts_6`)" }));
    props.insert("conformance".into(), json!({ "type": "string", "enum": PDF_CONFORMANCE_PROFILES, "description": "PDF archival/accessibility conformance profile for `create_pdf` (`standard` | `pdf_a2b` | `pdf_a3b` | `pdf_ua1` | `pdf_a2b_ua1`)" }));
    props.insert("template_path".into(), json!({ "type": "string", "description": "Optional corporate `.pptx` template path whose SlideMaster, SlideLayouts, and Theme are cloned intact during `create_pptx`" }));
    props.insert("pixel_threshold".into(), json!({ "type": "integer", "description": "Per-channel RGBA delta threshold (0..255, default 8) for `visual_diff`" }));
    props.insert("offset_row".into(), json!({ "type": "integer", "description": "0-based matching row offset for O(1)-RAM `stream_xlsx` (default 0)" }));
    props.insert("max_rows".into(), json!({ "type": "integer", "description": "Max rows per bounded page in `stream_xlsx` (1..2000, default 100)" }));
    props.insert("filter_contains".into(), json!({ "type": "string", "description": "Optional case-insensitive literal substring filter for `stream_xlsx`" }));
    props.insert("count_all_rows".into(), json!({ "type": "boolean", "description": "Scan to EOF to count total rows in `stream_xlsx` (default false for instant early-exit)" }));
    props.insert("template".into(), json!({ "type": "string", "description": "Built-in executive template ID (`invoice`, `resume`, `executive_report`, `proposal`, `contract_nda`, `technical_spec`, `meeting_brief`, `pitch_deck`, `quarterly_review`, `architecture_deck`, `project_roadmap`, `sales_deck`) or a custom template filename under `hub:zcraft/templates/` for `create_pdf` / `create_docx` / `create_pptx`. Defaults to Zenko's canonical 60/30/10 theme unless `theme` is specified." }));
    props.insert("data".into(), json!({ "type": "object", "description": "Structured JSON payload populating fields of a built-in or custom `template` (call `list_templates` to see each template's schema & sample_data)" }));
    json!({
        "type": "object",
        "properties": Value::Object(props),
        "required": ["action"]
    })
}

fn error_output(err: &ZCraftError) -> ToolOutput {
    let payload =
        serde_json::to_string_pretty(&err.to_agent_json()).unwrap_or_else(|_| err.to_string());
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

fn slugify_filename_stem(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let clean = out.trim_matches('_');
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean.to_string()
    }
}

/// Resolves explicit `output` or defaults to `hub:zcraft/<slug>_<ts>.<ext>` when omitted on create actions.
fn resolve_create_output_arg(args: &Value, default_stem: &str, ext: &str) -> String {
    if let Some(raw) = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return raw.to_string();
    }
    let title_hint = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(default_stem);
    let stem = slugify_filename_stem(title_hint, default_stem);
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    format!("hub:{HUB_SUBDIR_ZCRAFT}/{stem}_{ts}.{ext}")
}

/// Persists `bytes` to `out_path` and (unless `save_to_vault == false`) ensures an archived copy
/// exists inside Zenko's dedicated ZCraft vault (`hub:zcraft/<filename>`). Returns the vault
/// `hub:zcraft/...` reference when stored.
async fn write_output_with_vault(
    ctx: &ToolContext,
    args: &Value,
    out_path: &Path,
    bytes: &[u8],
) -> std::result::Result<Option<String>, ZCraftError> {
    write_output_bytes(out_path, bytes).await?;
    let save_to_vault = args
        .get("save_to_vault")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vault_dir = ctx.hub_dir.join(HUB_SUBDIR_ZCRAFT);
    let file_name = out_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("document.bin");

    // If the primary output is already inside `hub:zcraft/`, return its canonical `hub:zcraft/...` ref!
    if out_path.starts_with(&vault_dir) {
        let rel = out_path
            .strip_prefix(&vault_dir)
            .unwrap_or_else(|_| Path::new(file_name));
        return Ok(Some(format!(
            "hub:{HUB_SUBDIR_ZCRAFT}/{}",
            rel.display()
        )));
    }
    if !save_to_vault {
        return Ok(None);
    }

    let safe_name: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_name.is_empty() || safe_name == "." || safe_name == ".." {
        return Ok(None);
    }
    if tokio::fs::create_dir_all(&vault_dir).await.is_ok()
        && let Ok(hub_canon) = std::fs::canonicalize(&ctx.hub_dir)
        && let Ok(vault_canon) = std::fs::canonicalize(&vault_dir)
        && vault_canon.starts_with(&hub_canon)
    {
        let vault_target = vault_canon.join(&safe_name);
        // Reject overwriting a pre-existing symlink inside the vault directory.
        let is_symlink = tokio::fs::symlink_metadata(&vault_target)
            .await
            .is_ok_and(|m| m.file_type().is_symlink());
        if !is_symlink && tokio::fs::write(&vault_target, bytes).await.is_ok() {
            return Ok(Some(format!("hub:{HUB_SUBDIR_ZCRAFT}/{safe_name}")));
        }
    }
    Ok(None)
}

fn req_str<'a>(args: &'a Value, key: &str, hint: &str) -> std::result::Result<&'a str, ZCraftError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ZCraftError::invalid_arg(format!("missing required parameter `{key}`"), hint))
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn load_document_ir(
    path: &Path,
    bytes: &[u8],
    display_path: String,
) -> std::result::Result<ZCraftDoc, ZCraftError> {
    let ext = ext_lower(path);
    match ext.as_str() {
        "pdf" => inspect_pdf_bytes(bytes, Some(display_path)),
        "docx" => Ok(inspect_docx_bytes(bytes, Some(display_path))?.doc),
        "xlsx" => Ok(inspect_xlsx_bytes(bytes, Some(display_path))?.doc),
        "pptx" => Ok(inspect_pptx_bytes(bytes, Some(display_path))?.doc),
        "csv" => {
            let text = String::from_utf8_lossy(bytes);
            let rows = parse_csv(&text);
            let mut doc = ZCraftDoc::new(DocumentFormat::Csv);
            doc.path = Some(display_path);
            doc.metadata.byte_size = bytes.len() as u64;
            doc.metadata.page_count = 1;
            if let Some((first, rest)) = rows.split_first() {
                doc.blocks.push(ZCraftBlock::Table {
                    caption: None,
                    headers: first.clone(),
                    rows: rest.to_vec(),
                    alignments: Vec::new(),
                });
            }
            doc.raw_text = Some(text.into_owned());
            Ok(doc)
        }
        _ => {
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
    }
}

async fn resolve_markdown_and_blocks(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<(Option<String>, Vec<ZCraftBlock>), ZCraftError> {
    let mut markdown = args
        .get("markdown")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let md_file_opt = args
        .get("markdown_file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if markdown.is_none() {
                args.get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| {
                        let low = s.to_ascii_lowercase();
                        low.ends_with(".md")
                            || low.ends_with(".markdown")
                            || low.ends_with(".txt")
                    })
            } else {
                None
            }
        });
    if let Some(md_file) = md_file_opt {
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

    jail_block_images(ctx, &mut blocks)?;
    if let Some(ref md) = markdown {
        // Expand template variables BEFORE jailing Markdown image paths so `![x]({{p}})`
        // with `{"p": "../../secret.png"}` can never bypass the workspace/hub sandbox!
        let expanded_md = match args.get("variables").filter(|v| !v.is_null()) {
            Some(vars) if md.contains("{{") => {
                zenko_zcraft::render_template(md, vars).rendered
            }
            _ => md.clone(),
        };
        markdown = Some(jail_markdown_image_paths(ctx, &expanded_md)?);
    }
    Ok((markdown, blocks))
}

fn jail_block_images(
    ctx: &ToolContext,
    blocks: &mut [ZCraftBlock],
) -> std::result::Result<(), ZCraftError> {
    for block in blocks {
        match block {
            ZCraftBlock::Image { path, .. } => {
                let safe = resolve_input(ctx, path)?;
                *path = safe.display().to_string();
            }
            ZCraftBlock::Card { blocks: inner, .. } => {
                jail_block_images(ctx, inner)?;
            }
            ZCraftBlock::Columns { columns, .. } => {
                for col in columns {
                    jail_block_images(ctx, col)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn jail_slide_images(
    ctx: &ToolContext,
    slides: &mut [SlideSpec],
) -> std::result::Result<(), ZCraftError> {
    for slide in slides {
        if let Some(ref img_raw) = slide.image
            && !img_raw.trim().is_empty()
        {
            let safe = resolve_input(ctx, img_raw)?;
            slide.image = Some(safe.display().to_string());
        }
    }
    Ok(())
}

/// Zero-regex deterministic scanner that jails every Markdown image target `![alt](target)`
/// through Zenko's workspace/hub/artifact sandbox, rejecting path-traversal escapes and
/// unresolved template placeholders inside local image targets while leaving remote
/// `http(s)://` and `data:` URIs untouched.
fn jail_markdown_image_paths(
    ctx: &ToolContext,
    md: &str,
) -> std::result::Result<String, ZCraftError> {
    let mut out = String::with_capacity(md.len());
    let mut cursor = 0usize;
    let bytes = md.as_bytes();

    while cursor < bytes.len() {
        let Some(rel_bang) = md[cursor..].find("![") else {
            out.push_str(&md[cursor..]);
            break;
        };
        let bang = cursor + rel_bang;
        out.push_str(&md[cursor..bang]);
        // Find matching `]` on the same line (avoid swallowing unrelated `[link](url)` later!)
        let rest_alt = &md[bang + 2..];
        let Some(close_bracket_rel) = rest_alt.find(']') else {
            out.push_str("![");
            cursor = bang + 2;
            continue;
        };
        let after_bracket = bang + 2 + close_bracket_rel + 1;
        if bytes.get(after_bracket) != Some(&b'(') {
            out.push_str(&md[bang..after_bracket]);
            cursor = after_bracket;
            continue;
        }
        let target_start = after_bracket + 1;
        // Scan balanced parentheses for `target_end` so filenames like `chart(1).png` work cleanly.
        let mut paren_depth = 0usize;
        let mut target_end_opt = None;
        for (off, ch) in md[target_start..].char_indices() {
            match ch {
                '(' => paren_depth += 1,
                ')' => {
                    if paren_depth == 0 {
                        target_end_opt = Some(target_start + off);
                        break;
                    }
                    paren_depth -= 1;
                }
                '\n' => break,
                _ => {}
            }
        }
        let Some(target_end) = target_end_opt else {
            out.push_str(&md[bang..target_start]);
            cursor = target_start;
            continue;
        };
        let raw_target = md[target_start..target_end].trim();
        let (path_part, trailing_title) = if let Some(after_lt) = raw_target.strip_prefix('<')
            && let Some(gt_idx) = after_lt.find('>')
        {
            (&after_lt[..gt_idx], after_lt[gt_idx + 1..].trim())
        } else if let Some(ws_idx) = raw_target.find(char::is_whitespace) {
            (&raw_target[..ws_idx], raw_target[ws_idx..].trim())
        } else {
            (raw_target, "")
        };
        let lower_prefix = path_part.to_ascii_lowercase();

        let rewritten = if path_part.is_empty()
            || lower_prefix.starts_with("http://")
            || lower_prefix.starts_with("https://")
            || lower_prefix.starts_with("data:")
        {
            raw_target.to_string()
        } else {
            if path_part.contains("{{") || path_part.contains("}}") {
                return Err(ZCraftError::security(
                    format!("unresolved template placeholder in local image path `{path_part}`"),
                    "Provide all template variables before embedding local image paths.",
                ));
            }
            let safe = resolve_readable_path_for_session(
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &ctx.data_dir,
                &ctx.session_id,
                path_part,
                true,
            )
            .map_err(map_zenko_err)?;
            if trailing_title.is_empty() {
                safe.display().to_string()
            } else {
                format!("<{}> {trailing_title}", safe.display())
            }
        };

        out.push_str(&md[bang..target_start]);
        out.push_str(&rewritten);
        out.push(')');
        cursor = target_end + 1;
    }

    Ok(out)
}

async fn handle_list_templates(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let format_filter = args
        .get("target_format")
        .or_else(|| args.get("format"))
        .and_then(Value::as_str)
        .and_then(TemplateFormat::parse);
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let builtin = list_templates(format_filter, query);
    let themes = list_zcraft_themes();

    let tpl_dir = ctx.hub_dir.join(HUB_SUBDIR_ZCRAFT_TEMPLATES);
    let mut custom_templates = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&tpl_dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let ext = ext_lower(&p);
            let Some(fmt) = TemplateFormat::parse(&ext) else {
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
                "hub_path": format!("hub:{HUB_SUBDIR_ZCRAFT_TEMPLATES}/{name}"),
                "bytes": bytes,
            }));
        }
    }
    custom_templates.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });

    let recommended_id = query.and_then(|_| {
        builtin
            .first()
            .filter(|t| t.match_score.unwrap_or(0) > 0)
            .map(|t| t.id.clone())
    });

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "recommended": recommended_id,
            "templates": builtin,
            "custom_templates": custom_templates,
            "custom_templates_dir": format!("hub:{HUB_SUBDIR_ZCRAFT_TEMPLATES}/"),
            "themes": themes,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_inspect(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_path = req_str(
        args,
        "path",
        "Pass `path` pointing to a PDF, DOCX, PPTX, XLSX, or Markdown file.",
    )?;
    let resolved = resolve_input(ctx, raw_path)?;
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
    let bytes = read_bounded_bytes(&resolved).await?;
    let detail = DetailLevel::parse(args.get("detail_level").and_then(Value::as_str));

    let view = tokio::task::spawn_blocking(move || {
        match ext_lower(&resolved).as_str() {
            "pdf" => {
                let doc = inspect_pdf_bytes(&bytes, Some(display))?;
                let mut val = doc.to_view_json(detail);
                if let (Some(obj), Ok(spatial)) = (
                    val.as_object_mut(),
                    extract_pdf_spatial(&bytes, &PdfSpatialOptions::default()),
                ) {
                    obj.insert(
                        "spatial_telemetry".into(),
                        json!({
                            "body_font_pt": spatial.body_font_pt,
                            "artifacts_stripped": spatial.artifacts_stripped,
                            "tables_reconstructed": spatial.tables_reconstructed,
                            "multi_column_pages": spatial.multi_column_pages,
                            "needs_vision_ocr_pages": spatial.needs_vision_ocr_pages,
                            "rag_chunk_count": spatial.chunks.len(),
                        }),
                    );
                }
                Ok(val)
            }
            "docx" => {
                let summary = inspect_docx_bytes(&bytes, Some(display))?;
                let mut val = summary.doc.to_view_json(detail);
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "docx_telemetry".into(),
                        json!({
                            "paragraph_count": summary.paragraph_count,
                            "table_count": summary.table_count,
                            "tracked_insertions": summary.tracked_insertions,
                            "tracked_deletions": summary.tracked_deletions,
                            "comment_count": summary.comment_count,
                            "header_parts": summary.header_parts,
                            "footer_parts": summary.footer_parts,
                            "media_count": summary.media_count,
                        }),
                    );
                }
                Ok::<Value, ZCraftError>(val)
            }
            "xlsx" => {
                let summary = inspect_xlsx_bytes(&bytes, Some(display))?;
                let mut val = summary.doc.to_view_json(detail);
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "xlsx_telemetry".into(),
                        json!({
                            "sheets": summary.sheets,
                            "total_formulas": summary.total_formulas,
                            "chart_count": summary.chart_count,
                            "media_count": summary.media_count,
                        }),
                    );
                }
                Ok(val)
            }
            "pptx" => {
                let summary = inspect_pptx_bytes(&bytes, Some(display))?;
                let mut val = summary.doc.to_view_json(detail);
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "pptx_telemetry".into(),
                        json!({
                            "slide_width_pt": summary.slide_width_pt,
                            "slide_height_pt": summary.slide_height_pt,
                            "slides": summary.slides,
                            "master_count": summary.master_count,
                            "layout_count": summary.layout_count,
                            "chart_count": summary.chart_count,
                            "media_count": summary.media_count,
                        }),
                    );
                }
                Ok(val)
            }
            "zip" => {
                let digest = digest_zip_archive_bytes(&bytes, None)?;
                Ok(json!({
                    "format": "zip",
                    "path": display,
                    "total_files": digest.total_files,
                    "digest": digest,
                }))
            }
            ext if is_extended_ingest_ext(ext) => {
                let max_chars = match detail {
                    DetailLevel::MetadataOnly => Some(1_024),
                    DetailLevel::Summary => Some(8_000),
                    DetailLevel::Full => None,
                };
                let ingested = convert_bytes_to_markdown(&display, &bytes, 0, max_chars)?;
                Ok(json!({
                    "format": ingested.format,
                    "converter": ingested.converter,
                    "path": display,
                    "title": ingested.title,
                    "total_chars": ingested.total_chars,
                    "truncated": ingested.truncated,
                    "next_offset_chars": ingested.next_offset_chars,
                    "metadata": ingested.metadata,
                    "markdown": ingested.markdown,
                }))
            }
            _ => {
                let doc = load_document_ir(&resolved, &bytes, display)?;
                Ok(doc.to_view_json(detail))
            }
        }
    })
    .await
    .map_err(|e| ZCraftError::io(format!("worker join failed: {e}"), "Retry inspect."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&view).unwrap_or_default(),
    ))
}

async fn handle_digest_archive(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_path = req_str(
        args,
        "path",
        "Pass `path` pointing to a `.zip` archive to recursively inspect.",
    )?;
    let resolved = resolve_input(ctx, raw_path)?;
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
    let max_depth = args.get("max_depth").and_then(Value::as_u64).map(|d| d as usize);
    let bytes = read_bounded_bytes(&resolved).await?;

    let digest =
        tokio::task::spawn_blocking(move || digest_zip_archive_bytes(&bytes, max_depth))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("archive digest worker failed: {e}"),
                    "Retry digest_archive.",
                )
            })??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "total_files": digest.total_files,
            "digest": digest,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_create_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let template_id = args
        .get("template")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let default_stem = template_id.unwrap_or("document");
    let raw_out = resolve_create_output_arg(args, default_stem, "pdf");
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
    let (markdown, blocks) = resolve_markdown_and_blocks(ctx, args).await?;

    if template_id.is_none()
        && blocks.is_empty()
        && markdown.as_deref().is_none_or(|s| s.trim().is_empty())
        && args
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(ZCraftError::invalid_arg(
            "create_pdf requires `template`, `markdown`, `markdown_file`, `blocks`, or `title`",
            "Pass `template: \"invoice\"` (see `list_templates`) or provide Markdown/structured `blocks`.",
        ));
    }

    let margins: Option<PdfMargins> = match args.get("margins") {
        Some(v) if !v.is_null() => Some(serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `margins` object: {e}"),
                "Pass `{ \"top\": 54, \"right\": 48, \"bottom\": 54, \"left\": 60 }` in PDF points.",
            )
        })?),
        _ => None,
    };

    let base_spec = PdfCreateSpec {
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        subject: args.get("subject").and_then(Value::as_str).map(ToOwned::to_owned),
        header_text: args.get("header_text").and_then(Value::as_str).map(ToOwned::to_owned),
        footer_text: args.get("footer_text").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        page_size: args.get("page_size").and_then(Value::as_str).map(ToOwned::to_owned),
        orientation: args.get("orientation").and_then(Value::as_str).map(ToOwned::to_owned),
        margin_pt: args.get("margin_pt").and_then(Value::as_f64).map(|v| v as f32),
        margins,
        page_numbers: args.get("page_numbers").and_then(Value::as_bool).unwrap_or(true),
        toc: args.get("toc").and_then(Value::as_bool).unwrap_or(false),
        cover_page: args.get("cover_page").and_then(Value::as_bool).unwrap_or(false),
        watermark: args.get("watermark").and_then(Value::as_str).map(ToOwned::to_owned),
        conformance: args
            .get("conformance")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        markdown,
        blocks,
        variables: args.get("variables").filter(|v| !v.is_null()).cloned(),
        embedded_media: BTreeMap::new(),
    };

    let mut spec = match template_id {
        Some(tid) => {
            let data = args
                .get("data")
                .or_else(|| args.get("variables"))
                .filter(|v| !v.is_null());
            compile_pdf_from_template(tid, data, base_spec)?
        }
        None => base_spec,
    };
    jail_block_images(ctx, &mut spec.blocks)?;
    if let Some(ref md) = spec.markdown {
        spec.markdown = Some(jail_markdown_image_paths(ctx, md)?);
    }

    let (pdf_bytes, receipt) = tokio::task::spawn_blocking(move || build_pdf_bytes(&spec))
        .await
        .map_err(|e| ZCraftError::layout(format!("PDF build worker failed: {e}"), "Retry create_pdf."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &pdf_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "template": template_id,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_create_docx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let template_ref = args
        .get("template")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let default_stem = template_ref
        .map(|t| t.trim_end_matches(".docx"))
        .unwrap_or("document");
    let raw_out = resolve_create_output_arg(args, default_stem, "docx");
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    // If `template` points to a user custom `.docx` file (or `hub:zcraft/templates/...`), fill it directly!
    if let Some(tpl) = template_ref
        && find_template(tpl).is_none()
    {
        let resolved_tpl = if tpl.contains('/') || tpl.starts_with("hub:") {
            resolve_input(ctx, tpl)?
        } else {
            resolve_input(ctx, &format!("hub:{HUB_SUBDIR_ZCRAFT_TEMPLATES}/{tpl}"))?
        };
        let tpl_bytes = read_bounded_bytes(&resolved_tpl).await?;
        let vars = args
            .get("data")
            .or_else(|| args.get("variables"))
            .cloned()
            .unwrap_or_else(|| json!({}));
        let (filled, receipt) =
            tokio::task::spawn_blocking(move || fill_docx_template_bytes(&tpl_bytes, &vars))
                .await
                .map_err(|e| {
                    ZCraftError::io(
                        format!("custom DOCX template worker failed: {e}"),
                        "Retry create_docx.",
                    )
                })??;
        let vault_path = write_output_with_vault(ctx, args, &out_path, &filled).await?;
        return Ok(ToolOutput::ok(
            serde_json::to_string_pretty(&json!({
                "success": true,
                "output": display_out,
                "vault_path": vault_path,
                "template": tpl,
                "custom_template": true,
                "receipt": receipt,
            }))
            .unwrap_or_default(),
        ));
    }

    let (markdown, blocks) = resolve_markdown_and_blocks(ctx, args).await?;

    if template_ref.is_none()
        && blocks.is_empty()
        && markdown.as_deref().is_none_or(|s| s.trim().is_empty())
        && args
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(ZCraftError::invalid_arg(
            "create_docx requires `template`, `markdown`, `markdown_file`, `blocks`, or `title`",
            "Pass `template: \"proposal\"` (see `list_templates`) or provide Markdown/structured `blocks`.",
        ));
    }

    let base_spec = DocxCreateSpec {
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        subject: args.get("subject").and_then(Value::as_str).map(ToOwned::to_owned),
        header_text: args.get("header_text").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        page_size: args.get("page_size").and_then(Value::as_str).map(ToOwned::to_owned),
        page_numbers: args.get("page_numbers").and_then(Value::as_bool).unwrap_or(true),
        toc: args.get("toc").and_then(Value::as_bool).unwrap_or(false),
        markdown,
        blocks,
        variables: args.get("variables").filter(|v| !v.is_null()).cloned(),
    };

    let mut spec = match template_ref {
        Some(tid) => {
            let data = args
                .get("data")
                .or_else(|| args.get("variables"))
                .filter(|v| !v.is_null());
            compile_docx_from_template(tid, data, base_spec)?
        }
        None => base_spec,
    };
    jail_block_images(ctx, &mut spec.blocks)?;
    if let Some(ref md) = spec.markdown {
        spec.markdown = Some(jail_markdown_image_paths(ctx, md)?);
    }

    let (docx_bytes, receipt) = tokio::task::spawn_blocking(move || build_docx_bytes(&spec))
        .await
        .map_err(|e| ZCraftError::layout(format!("DOCX build worker failed: {e}"), "Retry create_docx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &docx_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "template": template_ref,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_edit_docx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the `.docx` document to edit.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let req = DocxEditRequest {
        selector: args.get("selector").and_then(Value::as_str).map(ToOwned::to_owned),
        text: args.get("text").and_then(Value::as_str).map(ToOwned::to_owned),
        find: args.get("find").and_then(Value::as_str).map(ToOwned::to_owned),
        replace: args.get("replace").and_then(Value::as_str).map(ToOwned::to_owned),
        append_paragraph: args
            .get("append_paragraph")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
    };

    let (updated, receipt) = tokio::task::spawn_blocking(move || edit_docx_bytes(&src_bytes, &req))
        .await
        .map_err(|e| ZCraftError::io(format!("edit_docx worker failed: {e}"), "Retry edit_docx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &updated).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_redline_docx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the `.docx` document to redline.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let replace = req_str(
        args,
        "replace",
        "Pass `replace` text alongside `find` or `selector` (`p[N]`).",
    )?
    .to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let req = DocxRedlineRequest {
        selector: args.get("selector").and_then(Value::as_str).map(ToOwned::to_owned),
        find: args.get("find").and_then(Value::as_str).map(ToOwned::to_owned),
        replace,
        author: args
            .get("author")
            .and_then(Value::as_str)
            .unwrap_or("Zenko")
            .to_string(),
        timestamp_iso: Some(Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        comment: args.get("comment").and_then(Value::as_str).map(ToOwned::to_owned),
    };

    let (updated, receipt) =
        tokio::task::spawn_blocking(move || redline_docx_bytes(&src_bytes, &req))
            .await
            .map_err(|e| ZCraftError::io(format!("redline worker failed: {e}"), "Retry redline_docx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &updated).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_review_docx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to the `.docx` document to review tracked changes/comments.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let src_bytes = read_bounded_bytes(&in_path).await?;
    let mode = args
        .get("review_mode")
        .or_else(|| args.get("mode"))
        .and_then(Value::as_str)
        .unwrap_or("list")
        .to_string();
    let remove_comments = args
        .get("remove_comments")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let resolve_comment_ids: Vec<String> = args
        .get("resolve_comment_ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToOwned::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let is_read_only = mode.eq_ignore_ascii_case("list")
        && !remove_comments
        && resolve_comment_ids.is_empty();

    let req = DocxReviewRequest {
        mode,
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        remove_comments,
        resolve_comment_ids,
    };

    let (updated, receipt) =
        tokio::task::spawn_blocking(move || review_docx_bytes(&src_bytes, &req))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("review_docx worker failed: {e}"),
                    "Retry review_docx.",
                )
            })??;

    if is_read_only {
        let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
        return Ok(ToolOutput::ok(
            serde_json::to_string_pretty(&json!({
                "path": display,
                "receipt": receipt,
            }))
            .unwrap_or_default(),
        ));
    }

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let vault_path = write_output_with_vault(ctx, args, &out_path, &updated).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_mail_merge(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to the `.docx` template file for `mail_merge`.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let tpl_bytes = read_bounded_bytes(&in_path).await?;

    let mode_str = args
        .get("merge_output_mode")
        .or_else(|| args.get("output_mode"))
        .and_then(Value::as_str)
        .unwrap_or("zip_docx")
        .to_string();
    let parsed_mode = MailMergeOutputMode::parse(&mode_str)?;
    let raw_out = resolve_create_output_arg(args, "mail_merge", parsed_mode.default_extension());
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let records: Vec<Value> = if let Some(csv_raw) = args
        .get("records_csv")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let csv_path = resolve_input(ctx, csv_raw)?;
        let csv_bytes = read_bounded_bytes(&csv_path).await?;
        let csv_text = String::from_utf8_lossy(&csv_bytes).into_owned();
        csv_to_merge_records(&csv_text)?
    } else if let Some(arr) = args.get("records").and_then(Value::as_array) {
        arr.clone()
    } else {
        return Err(ZCraftError::invalid_arg(
            "mail_merge requires `records` array or `records_csv` path",
            "Pass `records: [{...}]` or `records_csv: \"recipients.csv\"`.",
        ));
    };

    let req = MailMergeRequest {
        records,
        output_mode: mode_str,
        filename_field: args
            .get("filename_field")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        page_size: args.get("page_size").and_then(Value::as_str).map(ToOwned::to_owned),
    };

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || mail_merge_docx_bytes(&tpl_bytes, &req))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("mail_merge worker failed: {e}"),
                    "Retry mail_merge.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_fill_template(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a `.docx` or `.pptx` template file.")?;
    let raw_out = req_str(
        args,
        "output",
        "Pass `output` path for the rendered `.docx` or `.pptx`.",
    )?;
    let vars = args.get("variables").cloned().ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing `variables` JSON object for `fill_template`",
            "Pass a JSON object mapping template keys to values.",
        )
    })?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let ext = ext_lower(&in_path);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (filled, receipt_json) = tokio::task::spawn_blocking(move || match ext.as_str() {
        "pptx" => {
            let (bytes, r) = fill_pptx_template_bytes(&src_bytes, &vars)?;
            Ok::<(Vec<u8>, Value), ZCraftError>((bytes, serde_json::to_value(r).unwrap_or_default()))
        }
        _ => {
            let (bytes, r) = fill_docx_template_bytes(&src_bytes, &vars)?;
            Ok((bytes, serde_json::to_value(r).unwrap_or_default()))
        }
    })
    .await
    .map_err(|e| ZCraftError::io(format!("template worker failed: {e}"), "Retry fill_template."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &filled).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt_json,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_create_xlsx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_out = resolve_create_output_arg(args, "workbook", "xlsx");
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let sheets_val = args.get("sheets").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing required `sheets` array for `create_xlsx`",
            "Pass `sheets: [{ \"name\": \"Summary\", \"headers\": [...], \"rows\": [...] }]`.",
        )
    })?;
    let sheets: Vec<SheetSpec> = serde_json::from_value(sheets_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `sheets` specification: {e}"),
            "Each sheet requires `name` plus optional `headers`, `rows`, `freeze_header`, `auto_filter`, `column_formats`, `conditional_rules`.",
        )
    })?;

    let spec = XlsxCreateSpec {
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        sheets,
    };

    let (xlsx_bytes, receipt) = tokio::task::spawn_blocking(move || build_xlsx_bytes(&spec))
        .await
        .map_err(|e| ZCraftError::layout(format!("XLSX build worker failed: {e}"), "Retry create_xlsx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &xlsx_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_edit_xlsx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the `.xlsx` workbook to edit.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let cell_updates: Vec<XlsxCellPatch> = match args.get("cell_updates") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `cell_updates` array: {e}"),
                "Each patch must include `{ \"cell\": \"Sheet1!B2\", \"value\": ... }`.",
            )
        })?,
        _ => Vec::new(),
    };
    let append_rows: BTreeMap<String, Vec<Vec<Value>>> = match args.get("append_rows") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `append_rows` map: {e}"),
                "Map worksheet names to arrays of row arrays.",
            )
        })?,
        _ => BTreeMap::new(),
    };
    let add_sheets: Vec<String> = match args.get("add_sheets") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `add_sheets` array: {e}"),
                "Pass an array of worksheet name strings.",
            )
        })?,
        _ => Vec::new(),
    };

    let req = XlsxEditRequest {
        cell_updates,
        append_rows,
        add_sheets,
    };

    let (updated, receipt) = tokio::task::spawn_blocking(move || edit_xlsx_bytes(&src_bytes, &req))
        .await
        .map_err(|e| ZCraftError::io(format!("edit_xlsx worker failed: {e}"), "Retry edit_xlsx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &updated).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_read_range(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to an `.xlsx` workbook to read a cell range.",
    )?;
    let range_ref = req_str(
        args,
        "range",
        "Pass `range` in Excel A1 notation such as `Sales!A1:F25` or `A1:D10`.",
    )?
    .to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let slice = tokio::task::spawn_blocking(move || read_xlsx_range_bytes(&src_bytes, &range_ref))
        .await
        .map_err(|e| ZCraftError::io(format!("read_range worker failed: {e}"), "Retry read_range."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "slice": slice,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_transform_xlsx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the source `.xlsx` workbook.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let filters: Vec<XlsxFilterSpec> = match args.get("filters") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `filters` array: {e}"),
                "Each filter takes `{ column, op, value? }`.",
            )
        })?,
        _ => Vec::new(),
    };
    let sort_by: Vec<XlsxSortSpec> = match args.get("sort_by") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `sort_by` array: {e}"),
                "Each sort spec takes `{ column, descending? }`.",
            )
        })?,
        _ => Vec::new(),
    };
    let deduplicate_columns: Option<Vec<String>> = match args.get("deduplicate_columns") {
        Some(v) if !v.is_null() => Some(serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `deduplicate_columns` array: {e}"),
                "Pass an array of column names or letters.",
            )
        })?),
        _ => None,
    };

    let req = XlsxTransformRequest {
        sheet: args.get("sheet").and_then(Value::as_str).map(ToOwned::to_owned),
        target_sheet: args
            .get("target_sheet")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        has_header: args.get("has_header").and_then(Value::as_bool).unwrap_or(true),
        filters,
        sort_by,
        deduplicate_columns,
        deduplicate_all: args
            .get("deduplicate_all")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        limit: args
            .get("limit")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
    };

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || transform_xlsx_bytes(&src_bytes, &req))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("transform_xlsx worker failed: {e}"),
                    "Retry transform_xlsx.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_pivot_xlsx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the source `.xlsx` workbook.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let row_field = req_str(
        args,
        "row_field",
        "Pass `row_field` column name/letter for `pivot_xlsx`.",
    )?
    .to_string();
    let value_field = req_str(
        args,
        "value_field",
        "Pass `value_field` column name/letter for `pivot_xlsx`.",
    )?
    .to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let req = XlsxPivotRequest {
        source_sheet: args
            .get("source_sheet")
            .or_else(|| args.get("sheet"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        target_sheet: args
            .get("target_sheet")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        row_field,
        col_field: args
            .get("col_field")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        value_field,
        agg: args
            .get("agg")
            .and_then(Value::as_str)
            .unwrap_or("sum")
            .to_string(),
        live_formulas: args
            .get("live_formulas")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || pivot_xlsx_bytes(&src_bytes, &req))
            .await
            .map_err(|e| ZCraftError::io(format!("pivot_xlsx worker failed: {e}"), "Retry pivot_xlsx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_stream_xlsx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to an `.xlsx` workbook to stream rows in O(1) memory.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;
    let req = XlsxStreamRequest {
        sheet: args
            .get("sheet")
            .or_else(|| args.get("sheet_name"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        offset_row: args
            .get("offset_row")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        max_rows: args
            .get("max_rows")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        filter_contains: args
            .get("filter_contains")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        include_header: args
            .get("include_header")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        count_all_rows: args
            .get("count_all_rows")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };

    let chunk = tokio::task::spawn_blocking(move || stream_xlsx_rows_bytes(&src_bytes, &req))
        .await
        .map_err(|e| {
            ZCraftError::io(
                format!("stream_xlsx worker failed: {e}"),
                "Retry stream_xlsx.",
            )
        })??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "chunk": chunk,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_formula_check(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to an `.xlsx` workbook to audit formulas.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let report = tokio::task::spawn_blocking(move || {
        let mut wb = parse_xlsx_workbook(&src_bytes)?;
        Ok::<_, ZCraftError>(evaluate_workbook_formulas(&mut wb, false))
    })
    .await
    .map_err(|e| ZCraftError::validation(format!("formula_check worker failed: {e}"), "Retry formula_check."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "report": report,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_create_pptx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let template_ref = args
        .get("template")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let default_stem = template_ref
        .map(|t| t.trim_end_matches(".pptx"))
        .unwrap_or("presentation");
    let raw_out = resolve_create_output_arg(args, default_stem, "pptx");
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let mut slides: Vec<SlideSpec> = match args.get("slides") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `slides` array: {e}"),
                "Each slide accepts `layout`, `kicker`, `title`, `subtitle`, `bullets`, `left_title`/`left_items`, `right_title`/`right_items`, `metrics`, `table`, `chart`, `svg`, `image`, `image_caption`, `diagram`, `code`, `quote`, `quote_author`, and `notes`.",
            )
        })?,
        _ => Vec::new(),
    };
    for slide in &mut slides {
        if let Some(ref img_raw) = slide.image
            && !img_raw.trim().is_empty()
        {
            let safe = resolve_input(ctx, img_raw)?;
            slide.image = Some(safe.display().to_string());
        }
    }
    let (markdown, _) = resolve_markdown_and_blocks(ctx, args).await?;

    let builtin_preset = template_ref.filter(|t| find_template(t).is_some());
    let custom_tpl_ref = args
        .get("template_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            template_ref
                .filter(|t| find_template(t).is_none())
                .map(|t| {
                    if t.contains('/') || t.starts_with("hub:") {
                        t.to_string()
                    } else {
                        format!("hub:{HUB_SUBDIR_ZCRAFT_TEMPLATES}/{t}")
                    }
                })
        });

    let template_pptx = if let Some(ref raw_tpl) = custom_tpl_ref {
        let tpl_path = resolve_input(ctx, raw_tpl)?;
        Some(read_bounded_bytes(&tpl_path).await?)
    } else {
        None
    };

    let base_spec = PptxCreateSpec {
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        aspect: args.get("aspect").and_then(Value::as_str).map(ToOwned::to_owned),
        slide_numbers: args.get("slide_numbers").and_then(Value::as_bool).unwrap_or(true),
        default_transition: zenko_zcraft::SlideTransitionKind::parse(
            args.get("default_transition").and_then(Value::as_str),
        ),
        default_animation: SlideAnimationKind::parse(
            args.get("default_animation").and_then(Value::as_str),
        ),
        markdown,
        slides,
        variables: args.get("variables").filter(|v| !v.is_null()).cloned(),
        template_pptx,
    };

    let mut spec = match builtin_preset {
        Some(tid) => {
            let data = args
                .get("data")
                .or_else(|| args.get("variables"))
                .filter(|v| !v.is_null());
            compile_pptx_from_template(tid, data, base_spec)?
        }
        None => base_spec,
    };
    jail_slide_images(ctx, &mut spec.slides)?;
    if let Some(ref md) = spec.markdown {
        spec.markdown = Some(jail_markdown_image_paths(ctx, md)?);
    }

    let (pptx_bytes, receipt) = tokio::task::spawn_blocking(move || build_pptx_bytes(&spec))
        .await
        .map_err(|e| ZCraftError::layout(format!("PPTX build worker failed: {e}"), "Retry create_pptx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &pptx_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "template": template_ref,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_edit_pptx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the `.pptx` presentation to edit.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let mut notes_updates: BTreeMap<usize, String> = BTreeMap::new();
    if let Some(obj) = args.get("notes_updates").and_then(Value::as_object) {
        for (k, v) in obj {
            let idx: usize = k.parse().map_err(|_| {
                ZCraftError::invalid_arg(
                    format!("invalid slide index key `{k}` in `notes_updates`"),
                    "Use 0-based numeric slide index keys such as `\"0\"`, `\"1\"`.",
                )
            })?;
            let text = v.as_str().map(ToOwned::to_owned).unwrap_or_else(|| v.to_string());
            notes_updates.insert(idx, text);
        }
    }

    let mut add_slides: Vec<SlideSpec> = match args.get("add_slides") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone()).map_err(|e| {
            ZCraftError::invalid_arg(
                format!("invalid `add_slides` array: {e}"),
                "Provide valid slide objects matching `create_pptx`.",
            )
        })?,
        _ => Vec::new(),
    };
    for slide in &mut add_slides {
        if let Some(ref img_raw) = slide.image
            && !img_raw.trim().is_empty()
        {
            let safe = resolve_input(ctx, img_raw)?;
            slide.image = Some(safe.display().to_string());
        }
    }

    let req = PptxEditRequest {
        selector: args.get("selector").and_then(Value::as_str).map(ToOwned::to_owned),
        text: args.get("text").and_then(Value::as_str).map(ToOwned::to_owned),
        find: args.get("find").and_then(Value::as_str).map(ToOwned::to_owned),
        replace: args.get("replace").and_then(Value::as_str).map(ToOwned::to_owned),
        slide_index: args.get("slide_index").and_then(Value::as_u64).map(|v| v as usize),
        notes_updates,
        add_slides,
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
    };

    let (updated, receipt) = tokio::task::spawn_blocking(move || edit_pptx_bytes(&src_bytes, &req))
        .await
        .map_err(|e| ZCraftError::io(format!("edit_pptx worker failed: {e}"), "Retry edit_pptx."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &updated).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_organize_pptx(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to the `.pptx` deck to reorder, duplicate, or delete slides.",
    )?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let slide_order: Option<Vec<usize>> = args
        .get("slide_order")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect()
        });
    let duplicate_slides: Vec<usize> = args
        .get("duplicate_slides")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect()
        })
        .unwrap_or_default();
    let delete_slides: Vec<usize> = args
        .get("delete_slides")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect()
        })
        .unwrap_or_default();

    let req = PptxOrganizeRequest {
        slide_order,
        duplicate_slides,
        delete_slides,
    };

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || organize_pptx_bytes(&src_bytes, &req))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("organize_pptx worker failed: {e}"),
                    "Retry organize_pptx.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_convert(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` pointing to the source document.")?;
    let raw_out = req_str(args, "output", "Pass `output` path for the converted document.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_ext = ext_lower(&in_path);
    let dst_ext = args
        .get("target_format")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| ext_lower(&out_path));
    let theme = args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned);
    let page_size = args
        .get("page_size")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let sheet_name = args
        .get("sheet_name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let export_mode = PptxPdfExportMode::parse(args.get("export_mode").and_then(Value::as_str))?;
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, detail) = tokio::task::spawn_blocking(move || {
        match (src_ext.as_str(), dst_ext.as_str()) {
            ("docx", "pdf") => {
                let (pdf, rcpt) =
                    docx_to_pdf_bytes(&src_bytes, theme.as_deref(), page_size.as_deref())?;
                Ok::<(Vec<u8>, Value), ZCraftError>((pdf, json!({ "receipt": rcpt })))
            }
            ("docx", "md" | "markdown" | "txt") => {
                let md = docx_to_markdown(&src_bytes)?;
                let len = md.len();
                Ok((md.into_bytes(), json!({ "bytes": len })))
            }
            ("xlsx", "csv") => {
                let csv = xlsx_to_csv(&src_bytes, sheet_name.as_deref())?;
                let len = csv.len();
                Ok((csv.into_bytes(), json!({ "bytes": len })))
            }
            ("xlsx", "md" | "markdown" | "txt") => {
                let md = xlsx_to_markdown(&src_bytes)?;
                let len = md.len();
                Ok((md.into_bytes(), json!({ "bytes": len })))
            }
            ("xlsx", "pdf") => {
                let (pdf, rcpt) =
                    xlsx_to_pdf_bytes(&src_bytes, theme.as_deref(), page_size.as_deref())?;
                Ok((pdf, json!({ "receipt": rcpt })))
            }
            ("csv", "xlsx") => {
                let csv_text = String::from_utf8_lossy(&src_bytes);
                let (xlsx, rcpt) =
                    csv_to_xlsx_bytes(&csv_text, sheet_name.as_deref(), theme.as_deref())?;
                Ok((xlsx, json!({ "receipt": rcpt })))
            }
            ("csv", "pdf") => {
                let csv_text = String::from_utf8_lossy(&src_bytes);
                let (xlsx, _) =
                    csv_to_xlsx_bytes(&csv_text, sheet_name.as_deref(), theme.as_deref())?;
                let (pdf, rcpt) =
                    xlsx_to_pdf_bytes(&xlsx, theme.as_deref(), page_size.as_deref())?;
                Ok((pdf, json!({ "receipt": rcpt })))
            }
            ("csv", "md" | "markdown") => {
                let csv_text = String::from_utf8_lossy(&src_bytes);
                let (xlsx, _) =
                    csv_to_xlsx_bytes(&csv_text, sheet_name.as_deref(), theme.as_deref())?;
                let md = xlsx_to_markdown(&xlsx)?;
                let len = md.len();
                Ok((md.into_bytes(), json!({ "bytes": len })))
            }
            ("md" | "markdown" | "txt", "pdf") => {
                let md = String::from_utf8_lossy(&src_bytes).into_owned();
                let spec = PdfCreateSpec {
                    theme,
                    page_size,
                    page_numbers: true,
                    markdown: Some(md),
                    ..Default::default()
                };
                let (pdf, rcpt) = build_pdf_bytes(&spec)?;
                Ok((pdf, json!({ "receipt": rcpt })))
            }
            ("md" | "markdown" | "txt", "docx") => {
                let md = String::from_utf8_lossy(&src_bytes).into_owned();
                let spec = DocxCreateSpec {
                    theme,
                    page_size,
                    page_numbers: true,
                    markdown: Some(md),
                    ..Default::default()
                };
                let (docx, rcpt) = build_docx_bytes(&spec)?;
                Ok((docx, json!({ "receipt": rcpt })))
            }
            ("md" | "markdown" | "txt", "pptx") => {
                let md = String::from_utf8_lossy(&src_bytes).into_owned();
                let spec = PptxCreateSpec {
                    theme,
                    slide_numbers: true,
                    markdown: Some(md),
                    ..Default::default()
                };
                let (pptx, rcpt) = build_pptx_bytes(&spec)?;
                Ok((pptx, json!({ "receipt": rcpt })))
            }
            ("pptx", "pdf") => {
                let (pdf, rcpt) =
                    pptx_to_pdf_with_mode(&src_bytes, theme.as_deref(), export_mode)?;
                Ok((pdf, json!({ "receipt": rcpt, "export_mode": export_mode.as_str() })))
            }
            ("pptx", "md" | "markdown" | "txt") => {
                let md = pptx_to_markdown(&src_bytes)?;
                let len = md.len();
                Ok((md.into_bytes(), json!({ "bytes": len })))
            }
            ("pdf", "md" | "markdown" | "txt") => {
                let spatial = extract_pdf_spatial(&src_bytes, &PdfSpatialOptions::default())?;
                let len = spatial.markdown.len();
                Ok((
                    spatial.markdown.into_bytes(),
                    json!({
                        "bytes": len,
                        "pages": spatial.page_count,
                        "tables_reconstructed": spatial.tables_reconstructed,
                        "artifacts_stripped": spatial.artifacts_stripped,
                        "multi_column_pages": spatial.multi_column_pages,
                        "needs_vision_ocr_pages": spatial.needs_vision_ocr_pages,
                    }),
                ))
            }
            (from, "md" | "markdown" | "txt") if is_convertible_to_md_ext(from) => {
                let res = convert_bytes_to_markdown(from, &src_bytes, 0, Some(usize::MAX))?;
                let bytes_len = res.markdown.len();
                Ok((
                    res.markdown.into_bytes(),
                    json!({
                        "bytes": bytes_len,
                        "converter": res.converter,
                        "metadata": res.metadata,
                    }),
                ))
            }
            (from, to) => Err(ZCraftError::invalid_arg(
                format!("unsupported pure-Rust conversion `{from}` -> `{to}`"),
                "Supported conversions: `docx->pdf|md`, `xlsx->csv|pdf|md`, `pptx->pdf|md`, `csv->xlsx|pdf|md`, `md->pdf|docx|pptx`, `pdf|epub|ipynb|html|rss|atom|eml|zip|image->md|txt`.",
            )),
        }
    })
    .await
    .map_err(|e| ZCraftError::io(format!("convert worker failed: {e}"), "Retry convert."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "bytes": out_bytes.len(),
            "detail": detail,
        }))
        .unwrap_or_default(),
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
        let raw = item
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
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

    let vault_path = write_output_with_vault(ctx, args, &out_path, &merged).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_split_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the source PDF.")?;
    let raw_out = req_str(args, "output", "Pass `output` for the extracted PDF.")?;
    let pages = req_str(args, "pages", "Pass `pages` such as `1-3` or `1,4-6`.")?.to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (split_bytes, receipt) =
        tokio::task::spawn_blocking(move || split_pdf_bytes(&src_bytes, &pages))
            .await
            .map_err(|e| ZCraftError::io(format!("split worker failed: {e}"), "Retry split_pdf."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &split_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_organize_pdf(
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
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let page_order: Option<Vec<u32>> = match args.get("page_order").and_then(Value::as_array) {
        Some(arr) => {
            let mut v = Vec::with_capacity(arr.len());
            for item in arr {
                let p = item.as_u64().ok_or_else(|| {
                    ZCraftError::invalid_arg(
                        "`page_order` entries must be positive 1-based integers",
                        "Pass e.g. `page_order: [3, 1, 2]`.",
                    )
                })?;
                v.push(p as u32);
            }
            Some(v)
        }
        None => None,
    };
    let delete_pages: Vec<u32> = args
        .get("delete_pages")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_u64)
                .map(|v| v as u32)
                .collect()
        })
        .unwrap_or_default();
    let mut rotations = BTreeMap::new();
    if let Some(obj) = args.get("rotations").and_then(Value::as_object) {
        for (k, v) in obj {
            let p: u32 = k.parse().map_err(|_| {
                ZCraftError::invalid_arg(
                    format!("invalid page key `{k}` in `rotations`"),
                    "Use 1-based page number strings like `{\"1\": 90}`.",
                )
            })?;
            let deg = v.as_i64().ok_or_else(|| {
                ZCraftError::invalid_arg(
                    format!("rotation for page `{k}` must be an integer (0|90|180|270)"),
                    "Pass 0, 90, 180, or 270.",
                )
            })?;
            rotations.insert(p, deg);
        }
    }

    let (out_bytes, receipt) = tokio::task::spawn_blocking(move || {
        organize_pdf_bytes(&src_bytes, page_order.as_deref(), &rotations, &delete_pages)
    })
    .await
    .map_err(|e| ZCraftError::io(format!("organize_pdf worker failed: {e}"), "Retry organize_pdf."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_compress_pdf(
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
    let strip_metadata = args
        .get("strip_metadata")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || compress_pdf_bytes(&src_bytes, strip_metadata))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("compress_pdf worker failed: {e}"),
                    "Retry compress_pdf.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_redact_pdf(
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
    let terms: Vec<String> = args
        .get("terms")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if terms.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "missing required non-empty `terms` array for `redact_pdf`",
            "Pass `terms: [\"secret\", \"123-45-6789\"]` to destructively scrub.",
        ));
    }
    let replacement = args
        .get("replacement")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let case_insensitive = args
        .get("case_insensitive")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) = tokio::task::spawn_blocking(move || {
        redact_pdf_bytes(&src_bytes, &terms, replacement.as_deref(), case_insensitive)
    })
    .await
    .map_err(|e| ZCraftError::io(format!("redact_pdf worker failed: {e}"), "Retry redact_pdf."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_images_to_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_out = resolve_create_output_arg(args, "images", "pdf");
    let out_path = resolve_output(ctx, &raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let input_arr = args
        .get("inputs")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ZCraftError::invalid_arg(
                "missing `inputs` array of image file paths for `images_to_pdf`",
                "Pass 1..64 PNG, JPEG, GIF, or WebP file paths in `inputs`.",
            )
        })?;
    let captions: Vec<Option<String>> = args
        .get("captions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|v| v.as_str().map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let mut pages = Vec::with_capacity(input_arr.len());
    for (idx, item) in input_arr.iter().enumerate() {
        let raw = item
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZCraftError::invalid_arg(
                    "each entry in `inputs` must be a non-empty image path string",
                    "Pass an array of image file paths.",
                )
            })?;
        let p = resolve_input(ctx, raw)?;
        let ext = ext_lower(&p);
        let bytes = read_bounded_bytes(&p).await?;
        pages.push(ImagePageInput {
            bytes,
            ext,
            caption: captions.get(idx).cloned().flatten(),
        });
    }

    let page_size = args
        .get("page_size")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let fit_to_page = args
        .get("fit_to_page")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let theme = args
        .get("theme")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let (out_bytes, receipt) = tokio::task::spawn_blocking(move || {
        images_to_pdf_bytes(&pages, page_size.as_deref(), fit_to_page, theme.as_deref())
    })
    .await
    .map_err(|e| {
        ZCraftError::layout(
            format!("images_to_pdf worker failed: {e}"),
            "Retry images_to_pdf.",
        )
    })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_stamp_pdf(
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
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let req = PdfStampRequest {
        header_text: args.get("header_text").and_then(Value::as_str).map(ToOwned::to_owned),
        footer_text: args.get("footer_text").and_then(Value::as_str).map(ToOwned::to_owned),
        bates_prefix: args.get("bates_prefix").and_then(Value::as_str).map(ToOwned::to_owned),
        bates_start: args.get("bates_start").and_then(Value::as_u64).unwrap_or(1) as u32,
        bates_digits: args.get("bates_digits").and_then(Value::as_u64).unwrap_or(4) as usize,
        page_numbers: args.get("page_numbers").and_then(Value::as_bool).unwrap_or(false),
        pages: args.get("pages").and_then(Value::as_str).map(ToOwned::to_owned),
    };

    let (out_bytes, receipt) = tokio::task::spawn_blocking(move || stamp_pdf_bytes(&src_bytes, &req))
        .await
        .map_err(|e| ZCraftError::io(format!("stamp_pdf worker failed: {e}"), "Retry stamp_pdf."))??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_sanitize_pdf(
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
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) = tokio::task::spawn_blocking(move || sanitize_pdf_bytes(&src_bytes))
        .await
        .map_err(|e| {
            ZCraftError::io(
                format!("sanitize_pdf worker failed: {e}"),
                "Retry sanitize_pdf.",
            )
        })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_search_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document to search.")?;
    let query = req_str(args, "query", "Pass `query` text to locate with bounding boxes.")?
        .to_string();
    let case_sensitive = args
        .get("case_insensitive")
        .and_then(Value::as_bool)
        .map(|ci| !ci)
        .unwrap_or(false);
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let report = tokio::task::spawn_blocking(move || {
        search_pdf_bytes(&src_bytes, &query, case_sensitive, None)
    })
    .await
    .map_err(|e| ZCraftError::io(format!("search_pdf worker failed: {e}"), "Retry search_pdf."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "query": report.query,
            "total_hits": report.total_hits,
            "hits": report.hits,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_list_annotations(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let annots = tokio::task::spawn_blocking(move || list_pdf_annotations_bytes(&src_bytes))
        .await
        .map_err(|e| {
            ZCraftError::io(
                format!("list_annotations worker failed: {e}"),
                "Retry list_annotations.",
            )
        })??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "annotation_count": annots.len(),
            "annotations": annots,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_annotate_pdf(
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
    let specs_val = args.get("annotations").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing required `annotations` array for `annotate_pdf`",
            "Pass `annotations: [{ kind: \"highlight\", find_text: \"...\", contents: \"...\" }]`.",
        )
    })?;
    let specs: Vec<PdfAnnotationSpec> = serde_json::from_value(specs_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `annotations` array: {e}"),
            "Each item requires `kind` (`highlight`|`underline`|`strikeout`|`note`|`freetext`) plus `find_text` or `page`+`rect`.",
        )
    })?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || annotate_pdf_bytes(&src_bytes, &specs))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("annotate_pdf worker failed: {e}"),
                    "Retry annotate_pdf.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_protect_pdf(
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
    let req = PdfProtectRequest {
        user_password: args
            .get("user_password")
            .or_else(|| args.get("password"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        owner_password: args
            .get("owner_password")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        allow_print: args
            .get("allow_print")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        allow_copy: args
            .get("allow_copy")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        allow_modify: args
            .get("allow_modify")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        allow_annotate: args
            .get("allow_annotate")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || protect_pdf_bytes(&src_bytes, &req))
            .await
            .map_err(|e| {
                ZCraftError::security(
                    format!("protect_pdf worker failed: {e}"),
                    "Retry protect_pdf.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_unlock_pdf(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to the encrypted PDF.")?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let password = args
        .get("password")
        .or_else(|| args.get("user_password"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || unlock_pdf_bytes(&src_bytes, &password))
            .await
            .map_err(|e| {
                ZCraftError::security(
                    format!("unlock_pdf worker failed: {e}"),
                    "Retry unlock_pdf.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_add_form_fields(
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
    let fields_val = args.get("fields").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing required `fields` array for `add_form_fields`",
            "Pass `fields: [{ name, kind: \"text\"|\"checkbox\"|\"dropdown\", page: 1, rect: [x,y,w,h] }]`.",
        )
    })?;
    let fields: Vec<PdfFormFieldSpec> = serde_json::from_value(fields_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `fields` array: {e}"),
            "Verify each form field has `name`, `kind`, `page`, and 4-number `rect`.",
        )
    })?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || add_pdf_form_fields_bytes(&src_bytes, &fields))
            .await
            .map_err(|e| {
                ZCraftError::form(
                    format!("add_form_fields worker failed: {e}"),
                    "Retry add_form_fields.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_list_bookmarks(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(args, "path", "Pass `path` to a PDF document.")?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let bookmarks = tokio::task::spawn_blocking(move || list_pdf_bookmarks_bytes(&src_bytes))
        .await
        .map_err(|e| {
            ZCraftError::io(
                format!("list_bookmarks worker failed: {e}"),
                "Retry list_bookmarks.",
            )
        })??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "bookmark_count": bookmarks.len(),
            "bookmarks": bookmarks,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_set_bookmarks(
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
    let bm_val = args.get("bookmarks").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing `bookmarks` array for `set_bookmarks`",
            "Pass `bookmarks: [{ title: \"Chapter 1\", page: 1 }]` (or `[]` to clear).",
        )
    })?;
    let bookmarks: Vec<PdfBookmarkSpec> = serde_json::from_value(bm_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `bookmarks` array: {e}"),
            "Each bookmark entry requires `title` and 1-based `page`.",
        )
    })?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || set_pdf_bookmarks_bytes(&src_bytes, &bookmarks))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("set_bookmarks worker failed: {e}"),
                    "Retry set_bookmarks.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_set_page_labels(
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
    let lbl_val = args.get("page_labels").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing `page_labels` array for `set_page_labels`",
            "Pass `page_labels: [{ start_page: 1, style: \"roman_lower\" }, { start_page: 3, style: \"decimal\" }]`.",
        )
    })?;
    let ranges: Vec<PdfPageLabelRange> = serde_json::from_value(lbl_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `page_labels` array: {e}"),
            "Verify each range has 1-based `start_page` and valid `style`.",
        )
    })?;
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (out_bytes, receipt) =
        tokio::task::spawn_blocking(move || set_pdf_page_labels_bytes(&src_bytes, &ranges))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("set_page_labels worker failed: {e}"),
                    "Retry set_page_labels.",
                )
            })??;

    let vault_path = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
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

    let vault_path = write_output_with_vault(ctx, args, &out_path, &wm_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "receipt": receipt,
        }))
        .unwrap_or_default(),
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

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display,
            "field_count": fields.len(),
            "fields": fields,
        }))
        .unwrap_or_default(),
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
                "Pass `values` mapping field names from `list_forms` to values.",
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

    let vault_path = write_output_with_vault(ctx, args, &out_path, &filled_bytes).await?;
    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "success": true,
            "output": display_out,
            "vault_path": vault_path,
            "filled_count": filled_count,
            "missing_fields": missing_fields,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_preview(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to a PDF, DOCX, XLSX, or PPTX document to rasterize.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let ext = ext_lower(&in_path);
    let pages = args.get("pages").and_then(Value::as_str).map(ToOwned::to_owned);
    let dpi = args.get("dpi").and_then(Value::as_f64).map(|d| d as f32);
    let theme = args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned);
    let page_size = args
        .get("page_size")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (rendered, pipeline) = tokio::task::spawn_blocking(move || {
        let (pdf_bytes, pipe) = match ext.as_str() {
            "pdf" => (src_bytes, "hayro_pure_rust_cpu"),
            "docx" => {
                let (pdf, _) =
                    docx_to_pdf_bytes(&src_bytes, theme.as_deref(), page_size.as_deref())?;
                (pdf, "docx_krilla_hayro_pure_rust")
            }
            "xlsx" => {
                let (pdf, _) =
                    xlsx_to_pdf_bytes(&src_bytes, theme.as_deref(), page_size.as_deref())?;
                (pdf, "xlsx_krilla_hayro_pure_rust")
            }
            "pptx" => {
                let (pdf, _) = pptx_to_pdf_bytes(&src_bytes, theme.as_deref())?;
                (pdf, "pptx_krilla_hayro_pure_rust")
            }
            other => {
                return Err(ZCraftError::invalid_arg(
                    format!("preview supports `.pdf`, `.docx`, `.xlsx`, and `.pptx` (got `.{other}`)"),
                    "Convert or pass a `.pdf`, `.docx`, `.xlsx`, or `.pptx` path.",
                ));
            }
        };
        let pages_png = render_pdf_pages_to_png(pdf_bytes, pages.as_deref(), dpi)?;
        Ok::<_, ZCraftError>((pages_png, pipe))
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
        "renderer": pipeline,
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
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` to a PDF, DOCX, XLSX, or PPTX document to validate.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let ext = ext_lower(&in_path);
    let check_pdf_a = args.get("pdf_a").and_then(Value::as_bool).unwrap_or(false);
    let render_smoke = args
        .get("render_smoke")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let (qa_val, report_val) = tokio::task::spawn_blocking(move || {
        let qa = run_zcraft_qa_gate(&ext, &src_bytes, check_pdf_a, render_smoke)?;
        let report = match ext.as_str() {
            "pdf" => serde_json::to_value(validate_pdf_bytes(&src_bytes, check_pdf_a)?)
                .unwrap_or_default(),
            "docx" => {
                serde_json::to_value(validate_docx_bytes(&src_bytes)?).unwrap_or_default()
            }
            "xlsx" => {
                serde_json::to_value(validate_xlsx_bytes(&src_bytes)?).unwrap_or_default()
            }
            "pptx" => {
                serde_json::to_value(validate_pptx_bytes(&src_bytes)?).unwrap_or_default()
            }
            other => {
                return Err(ZCraftError::invalid_arg(
                    format!("verify supports `.pdf`, `.docx`, `.xlsx`, and `.pptx` (got `.{other}`)"),
                    "Pass a `.pdf`, `.docx`, `.xlsx`, or `.pptx` file to verify.",
                ));
            }
        };
        Ok::<(Value, Value), ZCraftError>((serde_json::to_value(qa).unwrap_or_default(), report))
    })
    .await
    .map_err(|e| ZCraftError::validation(format!("verify worker failed: {e}"), "Retry verify."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "path": display_in,
            "qa": qa_val,
            "report": report_val,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_diff(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_a = req_str(
        args,
        "path",
        "Pass `path` (first document) and `path_b` (second document).",
    )?;
    let raw_b = req_str(
        args,
        "path_b",
        "Pass `path_b` pointing to the second document to compare.",
    )?;
    let path_a = resolve_input(ctx, raw_a)?;
    let path_b = resolve_input(ctx, raw_b)?;
    let disp_a = format_display_rel_path(&path_a, &ctx.workspace_dir, &ctx.hub_dir, raw_a);
    let disp_b = format_display_rel_path(&path_b, &ctx.workspace_dir, &ctx.hub_dir, raw_b);
    let bytes_a = read_bounded_bytes(&path_a).await?;
    let bytes_b = read_bounded_bytes(&path_b).await?;

    let report = tokio::task::spawn_blocking(move || {
        let doc_a = load_document_ir(&path_a, &bytes_a, disp_a.clone())?;
        let doc_b = load_document_ir(&path_b, &bytes_b, disp_b.clone())?;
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

async fn handle_visual_diff(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_a = req_str(
        args,
        "path",
        "Pass `path` (first PDF/DOCX/XLSX/PPTX) and `path_b` (second document).",
    )?;
    let raw_b = req_str(
        args,
        "path_b",
        "Pass `path_b` pointing to the second document to compare visually.",
    )?;
    let path_a = resolve_input(ctx, raw_a)?;
    let path_b = resolve_input(ctx, raw_b)?;
    let disp_a = format_display_rel_path(&path_a, &ctx.workspace_dir, &ctx.hub_dir, raw_a);
    let disp_b = format_display_rel_path(&path_b, &ctx.workspace_dir, &ctx.hub_dir, raw_b);
    let ext_a = ext_lower(&path_a);
    let ext_b = ext_lower(&path_b);
    let bytes_a = read_bounded_bytes(&path_a).await?;
    let bytes_b = read_bounded_bytes(&path_b).await?;
    let pages_arg = args.get("pages").and_then(Value::as_str).map(ToOwned::to_owned);
    let dpi = args.get("dpi").and_then(Value::as_f64).map(|v| v as f32);
    let threshold = args
        .get("pixel_threshold")
        .and_then(Value::as_u64)
        .unwrap_or(8)
        .min(255) as u8;

    let report = tokio::task::spawn_blocking(move || {
        visual_diff_documents_bytes(
            &ext_a,
            &bytes_a,
            &ext_b,
            &bytes_b,
            pages_arg.as_deref(),
            dpi,
            threshold,
        )
    })
    .await
    .map_err(|e| {
        ZCraftError::layout(
            format!("visual_diff worker failed: {e}"),
            "Retry visual_diff.",
        )
    })??;

    let img_dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
    tokio::fs::create_dir_all(&img_dir).await?;
    let ts = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");

    let mut page_entries = Vec::with_capacity(report.pages.len());
    let mut first_abs: Option<String> = None;
    let mut first_hub: Option<String> = None;
    let mut first_bytes: usize = 0;
    let mut saved_output_display: Option<String> = None;
    let mut saved_vault: Option<String> = None;

    for item in &report.pages {
        let fname = format!("zcraft_vdiff_p{}_{ts}.png", item.page);
        let file_path = img_dir.join(&fname);
        tokio::fs::write(&file_path, &item.heatmap_png).await?;
        let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{fname}");
        let abs_str = file_path.display().to_string();
        if first_abs.is_none() {
            first_abs = Some(abs_str.clone());
            first_hub = Some(hub_ref.clone());
            first_bytes = item.heatmap_bytes;
            if let Some(raw_out) = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let out_path = resolve_output(ctx, raw_out)?;
                saved_output_display = Some(format_display_rel_path(
                    &out_path,
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    raw_out,
                ));
                saved_vault = write_output_with_vault(ctx, args, &out_path, &item.heatmap_png).await?;
            }
        }
        page_entries.push(json!({
            "page": item.page,
            "width_px": item.width_px,
            "height_px": item.height_px,
            "total_pixels": item.total_pixels,
            "changed_pixels": item.changed_pixels,
            "similarity_pct": item.similarity_pct,
            "diff_bboxes": item.diff_bboxes,
            "heatmap_bytes": item.heatmap_bytes,
            "hub_path": hub_ref,
            "path": abs_str,
        }));
    }

    let payload = json!({
        "file_a": disp_a,
        "file_b": disp_b,
        "pages_a": report.pages_a,
        "pages_b": report.pages_b,
        "pages_compared": report.pages_compared,
        "overall_similarity_pct": report.overall_similarity_pct,
        "identical": report.identical,
        "output": saved_output_display,
        "vault_path": saved_vault,
        "pages": page_entries,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IngestOutputMode {
    Markdown,
    Chunks,
    Json,
}

impl IngestOutputMode {
    fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("chunks") => Self::Chunks,
            Some("json") => Self::Json,
            _ => Self::Markdown,
        }
    }
}

fn slice_utf8_chars(text: &str, offset: usize, max: Option<usize>) -> (String, usize, bool, Option<usize>) {
    let total = text.chars().count();
    let limit = max.unwrap_or(48_000).max(1);
    let sliced: String = text.chars().skip(offset).take(limit).collect();
    let returned = sliced.chars().count();
    let truncated = offset.saturating_add(returned) < total;
    let next = truncated.then_some(offset.saturating_add(returned));
    (sliced, total, truncated, next)
}

async fn handle_to_markdown(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` pointing to a PDF, DOCX, XLSX, PPTX, CSV, ZIP, EPUB, IPYNB, HTML, RSS/Atom, EML, or image file.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let ext = ext_lower(&in_path);
    let src_bytes = read_bounded_bytes(&in_path).await?;
    let offset_chars = args
        .get("offset_chars")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let max_chars = args
        .get("max_chars")
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let output_mode = IngestOutputMode::parse(args.get("output_mode").and_then(Value::as_str));
    let strip_artifacts = args
        .get("strip_artifacts")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let chunk_max_chars = args
        .get("chunk_max_chars")
        .and_then(Value::as_u64)
        .map(|v| v as usize);

    if ext == "pdf"
        && (output_mode != IngestOutputMode::Markdown
            || !strip_artifacts
            || chunk_max_chars.is_some())
    {
        let opts = PdfSpatialOptions {
            strip_artifacts,
            chunk_max_chars: chunk_max_chars
                .unwrap_or(zenko_zcraft::constants::PDF_RAG_DEFAULT_CHUNK_CHARS),
            ..Default::default()
        };
        let report = tokio::task::spawn_blocking(move || extract_pdf_spatial(&src_bytes, &opts))
            .await
            .map_err(|e| {
                ZCraftError::io(
                    format!("spatial PDF worker failed: {e}"),
                    "Retry to_markdown.",
                )
            })??;
        let ocr_hint = (!report.needs_vision_ocr_pages.is_empty()).then_some(
            "Scanned or garbled pages detected: call `zcraft` action `preview` on `needs_vision_ocr_pages` to inspect via multimodal Vision LLM.",
        );
        let payload = match output_mode {
            IngestOutputMode::Chunks => json!({
                "action": "to_markdown",
                "output_mode": "chunks",
                "path": display_in,
                "converter": "pdf_spatial",
                "format": "pdf",
                "page_count": report.page_count,
                "body_font_pt": report.body_font_pt,
                "artifacts_stripped": report.artifacts_stripped,
                "tables_reconstructed": report.tables_reconstructed,
                "multi_column_pages": report.multi_column_pages,
                "needs_vision_ocr_pages": report.needs_vision_ocr_pages,
                "vision_ocr_hint": ocr_hint,
                "chunk_count": report.chunks.len(),
                "chunks": report.chunks,
            }),
            IngestOutputMode::Json => {
                let (md, total_chars, truncated, next_offset) =
                    slice_utf8_chars(&report.markdown, offset_chars, max_chars);
                json!({
                    "action": "to_markdown",
                    "output_mode": "json",
                    "path": display_in,
                    "converter": "pdf_spatial",
                    "format": "pdf",
                    "page_count": report.page_count,
                    "body_font_pt": report.body_font_pt,
                    "artifacts_stripped": report.artifacts_stripped,
                    "tables_reconstructed": report.tables_reconstructed,
                    "multi_column_pages": report.multi_column_pages,
                    "needs_vision_ocr_pages": report.needs_vision_ocr_pages,
                    "vision_ocr_hint": ocr_hint,
                    "total_chars": total_chars,
                    "truncated": truncated,
                    "next_offset_chars": next_offset,
                    "block_count": report.blocks.len(),
                    "blocks": report.blocks,
                    "chunk_count": report.chunks.len(),
                    "chunks": report.chunks,
                    "markdown": md,
                })
            }
            IngestOutputMode::Markdown => {
                let (md, total_chars, truncated, next_offset) =
                    slice_utf8_chars(&report.markdown, offset_chars, max_chars);
                let returned_chars = md.chars().count();
                json!({
                    "action": "to_markdown",
                    "output_mode": "markdown",
                    "path": display_in,
                    "converter": "pdf_spatial",
                    "format": "pdf",
                    "total_chars": total_chars,
                    "offset_chars": offset_chars,
                    "returned_chars": returned_chars,
                    "truncated": truncated,
                    "next_offset_chars": next_offset,
                    "metadata": {
                        "page_count": report.page_count,
                        "body_font_pt": report.body_font_pt,
                        "artifacts_stripped": report.artifacts_stripped,
                        "tables_reconstructed": report.tables_reconstructed,
                        "multi_column_pages": report.multi_column_pages,
                        "needs_vision_ocr_pages": report.needs_vision_ocr_pages,
                        "rag_chunks": report.chunks.len(),
                        "vision_ocr_hint": ocr_hint,
                    },
                    "markdown": md,
                })
            }
        };
        return Ok(ToolOutput::ok(
            serde_json::to_string_pretty(&payload).unwrap_or_default(),
        ));
    }

    let fname = display_in.clone();
    let res = tokio::task::spawn_blocking(move || {
        convert_bytes_to_markdown(&fname, &src_bytes, offset_chars, max_chars)
    })
    .await
    .map_err(|e| ZCraftError::io(format!("to_markdown worker failed: {e}"), "Retry to_markdown."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "action": "to_markdown",
            "path": display_in,
            "converter": res.converter,
            "format": res.format,
            "title": res.title,
            "total_chars": res.total_chars,
            "offset_chars": res.offset_chars,
            "returned_chars": res.returned_chars,
            "truncated": res.truncated,
            "next_offset_chars": res.next_offset_chars,
            "metadata": res.metadata,
            "markdown": res.markdown,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_dump(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` pointing to a `.docx`, `.xlsx`, or `.pptx` file to export its portable JSON blueprint.",
    )?;
    let in_path = resolve_input(ctx, raw_in)?;
    let display_in = format_display_rel_path(&in_path, &ctx.workspace_dir, &ctx.hub_dir, raw_in);
    let ext = ext_lower(&in_path);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let blueprint = tokio::task::spawn_blocking(move || dump_document_blueprint(&ext, &src_bytes))
        .await
        .map_err(|e| ZCraftError::io(format!("dump worker failed: {e}"), "Retry dump."))??;

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&json!({
            "action": "dump",
            "path": display_in,
            "format": blueprint.format,
            "node_count": blueprint.nodes.len(),
            "schema_report": blueprint.schema_report,
            "nodes": blueprint.nodes,
            "replay_spec": blueprint.replay_spec,
        }))
        .unwrap_or_default(),
    ))
}

async fn handle_batch(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZCraftError> {
    let raw_in = req_str(
        args,
        "path",
        "Pass `path` pointing to a `.docx`, `.xlsx`, or `.pptx` file for atomic `batch` editing.",
    )?;
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_in);
    let in_path = resolve_input(ctx, raw_in)?;
    let out_path = resolve_output(ctx, raw_out)?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
    let ext = ext_lower(&in_path);
    let src_bytes = read_bounded_bytes(&in_path).await?;

    let ops_val = args.get("ops").ok_or_else(|| {
        ZCraftError::invalid_arg(
            "missing required parameter `ops` for `batch`",
            "Pass `ops` as a non-empty array of tagged batch operations (`edit_docx`, `redline_docx`, `fill_template`, `edit_xlsx`, `assert_formulas_clean`, `edit_pptx`, `assert_layout_clean`).",
        )
    })?;
    let ops: Vec<ZCraftBatchOp> = serde_json::from_value(ops_val.clone()).map_err(|e| {
        ZCraftError::invalid_arg(
            format!("invalid `ops` array for `batch`: {e}"),
            "Ensure each entry in `ops` specifies a valid `op` tag and matching fields.",
        )
    })?;
    let mode = BatchMode::parse(args.get("batch_mode").and_then(Value::as_str));
    let verify_schema = args
        .get("verify_schema")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let req = ZCraftBatchRequest {
        mode,
        verify_schema,
        ops,
    };

    let (result_bytes, receipt) =
        tokio::task::spawn_blocking(move || execute_zcraft_batch(&ext, &src_bytes, &req))
            .await
            .map_err(|e| ZCraftError::io(format!("batch worker failed: {e}"), "Retry batch."))??;

    let vault_path = if receipt.committed {
        write_output_with_vault(ctx, args, &out_path, &result_bytes).await?
    } else {
        None
    };

    let mut payload = json!({
        "action": "batch",
        "output": display_out,
        "committed": receipt.committed,
        "rolled_back": receipt.rolled_back,
        "receipt": receipt,
    });
    if let (Some(obj), Some(vp)) = (payload.as_object_mut(), vault_path) {
        obj.insert("vault_path".into(), json!(vp));
    }

    Ok(ToolOutput::ok(
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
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
        assert!(
            hub.join("zcraft").join("brief.pdf").is_file(),
            "mutating ZCraft output must auto-mirror to hub:zcraft/"
        );
        assert!(created.content.contains("hub:zcraft/brief.pdf"));

        // Verify omitted `output` defaults cleanly into `hub:zcraft/<slug>_<ts>.pdf`
        let auto_vault = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "title": "Auto Vault Note",
                    "markdown": "# Stored in Vault\n\nDefault destination test."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!auto_vault.is_error, "auto_vault failed: {}", auto_vault.content);
        assert!(auto_vault.content.contains("hub:zcraft/auto_vault_note_"));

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

    #[tokio::test]
    async fn zcraft_tool_docx_create_template_redline_convert_and_preview() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_docx_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create DOCX template
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "tpl.docx",
                    "title": "MSA Template",
                    "markdown": "# Agreement\n\nClient {{client}} agrees to net 60 days."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_docx failed: {}", created.content);

        // 2. Fill template -> msa.docx
        let filled = tool
            .execute(
                &ctx,
                json!({
                    "action": "fill_template",
                    "path": "tpl.docx",
                    "output": "msa.docx",
                    "variables": { "client": "Zenko Corp" }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!filled.is_error, "fill_template failed: {}", filled.content);

        // 3. Redline with native Tracked Changes + comment
        let redlined = tool
            .execute(
                &ctx,
                json!({
                    "action": "redline_docx",
                    "path": "msa.docx",
                    "find": "net 60 days",
                    "replace": "net 30 days",
                    "author": "Zenko Legal",
                    "comment": "Aligned with Q4 policy"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!redlined.is_error, "redline failed: {}", redlined.content);

        // 4. Verify DOCX structure & revision counts
        let verified = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "msa.docx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verified.is_error);
        assert!(verified.content.contains("\"valid\": true"));
        assert!(verified.content.contains("\"comment_count\": 1"));

        // 5. Pure-Rust DOCX preview -> PNG auto-attached (zero LibreOffice!)
        let preview = tool
            .execute(
                &ctx,
                json!({ "action": "preview", "path": "msa.docx", "pages": "1", "dpi": 96 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!preview.is_error, "docx preview failed: {}", preview.content);
        assert_eq!(preview.metadata.unwrap()["vision_attached"], json!(true));

        // 6. Convert DOCX -> PDF
        let converted = tool
            .execute(
                &ctx,
                json!({ "action": "convert", "path": "msa.docx", "output": "msa.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!converted.is_error, "convert failed: {}", converted.content);
        assert!(ws.join("msa.pdf").is_file());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_xlsx_create_edit_formula_check_convert_and_preview() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_xlsx_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create styled multi-sheet Excel workbook with cross-sheet formulas
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_xlsx",
                    "output": "q4.xlsx",
                    "title": "Q4 Budget",
                    "theme": "vermilion_print",
                    "sheets": [
                        {
                            "name": "Items",
                            "headers": ["Category", "Spend"],
                            "rows": [
                                ["Compute", 1200],
                                ["Storage", 300]
                            ],
                            "column_formats": ["general", "currency"]
                        },
                        {
                            "name": "Summary",
                            "headers": ["Metric", "Value"],
                            "rows": [
                                ["Total", "=SUM(Items!B2:B3)"],
                                ["Status", "=IF(B2<=2000, \"OK\", \"OVER\")"]
                            ]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_xlsx failed: {}", created.content);
        assert!(created.content.contains("\"zero_errors\": true"));

        // 2. Surgically edit Items!B2 -> 2500 and verify Summary recalculates!
        let edited = tool
            .execute(
                &ctx,
                json!({
                    "action": "edit_xlsx",
                    "path": "q4.xlsx",
                    "cell_updates": [
                        { "cell": "Items!B2", "value": 2500 }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!edited.is_error, "edit_xlsx failed: {}", edited.content);
        assert!(edited.content.contains("2800"));
        assert!(edited.content.contains("\"OVER\""));

        // 3. Audit formulas with read-only `formula_check`
        let audited = tool
            .execute(
                &ctx,
                json!({ "action": "formula_check", "path": "q4.xlsx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!audited.is_error, "formula_check failed: {}", audited.content);
        assert!(audited.content.contains("\"zero_errors\": true"));

        // 4. Verify + Inspect XLSX
        let verified = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "q4.xlsx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verified.is_error);
        assert!(verified.content.contains("\"valid\": true"));

        let inspected = tool
            .execute(
                &ctx,
                json!({ "action": "inspect", "path": "q4.xlsx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!inspected.is_error);
        assert!(inspected.content.contains("\"xlsx_telemetry\""));

        // 5. Convert XLSX -> CSV -> XLSX & XLSX -> PDF
        let to_csv = tool
            .execute(
                &ctx,
                json!({ "action": "convert", "path": "q4.xlsx", "output": "summary.csv", "sheet_name": "Summary" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!to_csv.is_error, "xlsx->csv failed: {}", to_csv.content);
        let csv_body = std::fs::read_to_string(ws.join("summary.csv")).unwrap();
        assert!(csv_body.contains("Total,2800"));

        let to_pdf = tool
            .execute(
                &ctx,
                json!({ "action": "convert", "path": "q4.xlsx", "output": "q4.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!to_pdf.is_error, "xlsx->pdf failed: {}", to_pdf.content);
        assert!(ws.join("q4.pdf").is_file());

        // 6. Pure-Rust XLSX -> PDF -> hayro PNG preview with auto-vision!
        let preview = tool
            .execute(
                &ctx,
                json!({ "action": "preview", "path": "q4.xlsx", "pages": "1", "dpi": 96 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!preview.is_error, "xlsx preview failed: {}", preview.content);
        assert_eq!(preview.metadata.unwrap()["vision_attached"], json!(true));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_pptx_create_template_edit_convert_and_preview() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_pptx_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create 16:9 Obsidian Vermilion deck with overflow-solved slides + template token
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "tpl.pptx",
                    "title": "Q4 Pitch",
                    "theme": "obsidian_vermilion",
                    "aspect": "16:9",
                    "slides": [
                        {
                            "layout": "title",
                            "title": "Zenko Pitch for {{client}}",
                            "subtitle": "Pure-Rust AI Office Suite",
                            "notes": "Welcome {{client}}."
                        },
                        {
                            "layout": "metrics",
                            "title": "Key Outcomes",
                            "metrics": [
                                { "label": "Speedup", "value": "50x" },
                                { "label": "Deps", "value": "Zero" }
                            ]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pptx failed: {}", created.content);
        assert!(created.content.contains("\"zero_overflows\": true"));

        // 2. Fill PPTX template
        let filled = tool
            .execute(
                &ctx,
                json!({
                    "action": "fill_template",
                    "path": "tpl.pptx",
                    "output": "deck.pptx",
                    "variables": { "client": "Nebula Labs" }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!filled.is_error, "fill_template pptx failed: {}", filled.content);

        // 3. Surgical edit + append slide
        let edited = tool
            .execute(
                &ctx,
                json!({
                    "action": "edit_pptx",
                    "path": "deck.pptx",
                    "find": "Pure-Rust AI Office Suite",
                    "replace": "100% Pure-Rust Office Engine",
                    "add_slides": [
                        {
                            "layout": "bullets",
                            "title": "Next Steps",
                            "bullets": ["Pilot kickoff", "Production rollout"]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!edited.is_error, "edit_pptx failed: {}", edited.content);
        assert!(edited.content.contains("\"slides_added\": 1"));

        // 4. Verify + Inspect PPTX
        let verified = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "deck.pptx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verified.is_error);
        assert!(verified.content.contains("\"valid\": true"));
        assert!(verified.content.contains("\"slide_count\": 3"));

        let inspected = tool
            .execute(
                &ctx,
                json!({ "action": "inspect", "path": "deck.pptx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!inspected.is_error);
        assert!(inspected.content.contains("\"pptx_telemetry\""));
        assert!(inspected.content.contains("Nebula Labs"));

        // 5. Convert PPTX -> PDF & PPTX -> Markdown
        let to_pdf = tool
            .execute(
                &ctx,
                json!({ "action": "convert", "path": "deck.pptx", "output": "deck.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!to_pdf.is_error, "pptx->pdf failed: {}", to_pdf.content);
        assert!(ws.join("deck.pdf").is_file());

        // 6. Pure-Rust PPTX -> PDF -> hayro PNG thumbnail with auto-vision!
        let preview = tool
            .execute(
                &ctx,
                json!({ "action": "preview", "path": "deck.pptx", "pages": "1", "dpi": 96 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!preview.is_error, "pptx preview failed: {}", preview.content);
        assert_eq!(preview.metadata.unwrap()["vision_attached"], json!(true));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_stage5_archive_digest_and_closed_loop_qa_gate() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_s5_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // Create a PDF + XLSX, pack into a ZIP, and run digest_archive + verify(render_smoke=true)!
        let _ = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "brief.pdf",
                    "title": "Stage 5 Brief",
                    "markdown": "# Summary\n\nClosed-loop QA verified."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();

        let qa = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "brief.pdf", "render_smoke": true }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!qa.is_error, "verify failed: {}", qa.content);
        assert!(qa.content.contains("\"passed\": true"));
        assert!(qa.content.contains("\"preview_smoke_png_bytes\""));

        let mut bundle = zenko_zcraft::OoxmlArchive::new();
        bundle
            .write_entry("docs/brief.pdf", &std::fs::read(ws.join("brief.pdf")).unwrap())
            .unwrap();
        bundle
            .write_entry("readme.md", b"# Pack\n\nAll files verified.")
            .unwrap();
        std::fs::write(ws.join("bundle.zip"), bundle.to_bytes().unwrap()).unwrap();

        let digested = tool
            .execute(
                &ctx,
                json!({ "action": "digest_archive", "path": "bundle.zip" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!digested.is_error, "digest_archive failed: {}", digested.content);
        assert!(digested.content.contains("\"total_files\": 2"));
        assert!(digested.content.contains("docs/brief.pdf"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_upgrade_a_dump_blueprint_and_atomic_batch() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_ua_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create a DOCX template and export its portable JSON blueprint via `dump`
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "agreement.docx",
                    "title": "Service Agreement",
                    "markdown": "# Terms\n\nPrepared for {{client}} on Net 30 terms."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_docx failed: {}", created.content);

        let dumped = tool
            .execute(
                &ctx,
                json!({ "action": "dump", "path": "agreement.docx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!dumped.is_error, "dump failed: {}", dumped.content);
        assert!(dumped.content.contains("\"schema_valid\": true"));
        assert!(dumped.content.contains("\"replay_spec\""));

        // 2. Commit an atomic 3-op DOCX batch and verify vault mirror
        let committed = tool
            .execute(
                &ctx,
                json!({
                    "action": "batch",
                    "path": "agreement.docx",
                    "output": "agreement_final.docx",
                    "batch_mode": "atomic",
                    "ops": [
                        { "op": "fill_template", "variables": { "client": "Orion Robotics" } },
                        { "op": "edit_docx", "append_paragraph": "All invoices payable in USD." },
                        {
                            "op": "redline_docx",
                            "find": "Net 30",
                            "replace": "Net 15",
                            "author": "Zenko Legal",
                            "comment": "Updated payment cadence"
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!committed.is_error, "batch commit failed: {}", committed.content);
        assert!(committed.content.contains("\"committed\": true"));
        assert!(ws.join("agreement_final.docx").is_file());
        assert!(hub.join("zcraft").join("agreement_final.docx").is_file());

        // 3. Create XLSX and verify atomic rollback leaves file on disk byte-for-byte identical
        let _ = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_xlsx",
                    "output": "model.xlsx",
                    "sheets": [{
                        "name": "Model",
                        "headers": ["Metric", "Value"],
                        "rows": [["Base", 100], ["Total", "=SUM(B2:B2)"]]
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let before_bytes = std::fs::read(ws.join("model.xlsx")).unwrap();

        let rolled = tool
            .execute(
                &ctx,
                json!({
                    "action": "batch",
                    "path": "model.xlsx",
                    "batch_mode": "atomic",
                    "ops": [
                        { "op": "edit_xlsx", "cell_updates": [{ "cell": "Model!B2", "value": "=10/0" }] },
                        { "op": "assert_formulas_clean" }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!rolled.is_error, "batch rollback call errored: {}", rolled.content);
        assert!(rolled.content.contains("\"committed\": false"));
        assert!(rolled.content.contains("\"rolled_back\": true"));
        assert_eq!(std::fs::read(ws.join("model.xlsx")).unwrap(), before_bytes);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_upgrade_b_charts_validations_and_transitions() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_ub_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. XLSX with native DrawingML column chart + dropdown validation + PNG preview
        let xlsx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_xlsx",
                    "output": "charted.xlsx",
                    "title": "Sales Dashboard",
                    "sheets": [{
                        "name": "Q4",
                        "headers": ["Region", "ARR", "Stage"],
                        "rows": [["North", 240, "Won"], ["South", 180, "Open"]],
                        "data_validations": [{
                            "range": "C2:C10",
                            "options": ["Open", "Won", "Lost"]
                        }],
                        "charts": [{
                            "kind": "column",
                            "title": "ARR by Region",
                            "categories": ["North", "South"],
                            "series": [{ "name": "ARR", "values": [240, 180] }]
                        }]
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!xlsx_res.is_error, "create_xlsx failed: {}", xlsx_res.content);
        assert!(xlsx_res.content.contains("\"chart_count\": 1"));
        assert!(xlsx_res.content.contains("\"validation_count\": 1"));

        let verify_xlsx = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "charted.xlsx", "render_smoke": true }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verify_xlsx.is_error);
        assert!(verify_xlsx.content.contains("\"passed\": true"));

        // 2. PPTX with native DrawingML chart + Office 365 morph transition + PNG preview
        let pptx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "charted_deck.pptx",
                    "title": "Q4 Board Deck",
                    "default_transition": "morph",
                    "slides": [{
                        "layout": "chart",
                        "title": "Quarterly Trajectory",
                        "chart": {
                            "kind": "line",
                            "title": "Velocity",
                            "categories": ["Q1", "Q2", "Q3", "Q4"],
                            "series": [{ "name": "Actual", "values": [50, 95, 145, 220] }]
                        },
                        "bullets": ["Consistent +45% QoQ velocity."]
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pptx_res.is_error, "create_pptx failed: {}", pptx_res.content);
        assert!(pptx_res.content.contains("\"chart_count\": 1"));

        let verify_pptx = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "charted_deck.pptx", "render_smoke": true }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verify_pptx.is_error);
        assert!(verify_pptx.content.contains("\"passed\": true"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_upgrade_c_svg_to_native_drawingml() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_uc_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        let svg = r##"<svg viewBox="0 0 600 240"><rect x="20" y="60" width="150" height="80" rx="10" fill="theme:surface" stroke="theme:accent" stroke-width="2"/><text x="95" y="106" font-size="14" font-weight="bold" text-anchor="middle" fill="theme:ink">Input</text><line x1="170" y1="100" x2="270" y2="100" stroke="theme:accent" stroke-width="2" data-arrow="true"/><circle cx="330" cy="100" r="46" fill="theme:accent"/><text x="330" y="105" font-size="13" font-weight="bold" text-anchor="middle" fill="white">Zenko</text></svg>"##;

        let res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "vector_arch.pptx",
                    "title": "Vector Architecture",
                    "slides": [{
                        "layout": "svg_canvas",
                        "title": "Native DrawingML Vector Diagram",
                        "svg": svg,
                        "bullets": ["Zero raster screenshots", "Fully editable PowerPoint vectors"]
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!res.is_error, "create_pptx svg failed: {}", res.content);
        assert!(res.content.contains("\"svg_elements_compiled\": 5"));

        let verify = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "vector_arch.pptx", "render_smoke": true }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!verify.is_error);
        assert!(verify.content.contains("\"passed\": true"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_upgrade_d_to_markdown_hub_and_chunked_reading() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_ud_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Seed a Jupyter `.ipynb` + `.eml` inside workspace
        let nb = json!({
            "metadata": { "kernelspec": { "language": "python" } },
            "cells": [
                { "cell_type": "markdown", "source": ["# Q4 Metrics"] },
                { "cell_type": "code", "source": ["print(2 + 2)"], "outputs": [{ "text": ["4\n"] }] }
            ]
        });
        std::fs::write(ws.join("metrics.ipynb"), serde_json::to_string(&nb).unwrap()).unwrap();
        std::fs::write(
            ws.join("memo.eml"),
            "From: ceo@zenko.dev\r\nSubject: Ship Upgrade D\r\nContent-Type: text/plain\r\n\r\nAll systems green.\r\n",
        )
        .unwrap();

        let nb_md = tool
            .execute(
                &ctx,
                json!({ "action": "to_markdown", "path": "metrics.ipynb" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!nb_md.is_error, "to_markdown ipynb failed: {}", nb_md.content);
        assert!(nb_md.content.contains("\"converter\": \"ipynb\""));
        assert!(nb_md.content.contains("print(2 + 2)"));

        // 2. Convert `.eml` -> `.md` file via unified `convert`
        let eml_conv = tool
            .execute(
                &ctx,
                json!({ "action": "convert", "path": "memo.eml", "output": "memo.md" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!eml_conv.is_error, "convert eml->md failed: {}", eml_conv.content);
        let written_md = std::fs::read_to_string(ws.join("memo.md")).unwrap();
        assert!(written_md.contains("# Ship Upgrade D"));
        assert!(written_md.contains("All systems green."));

        // 3. Bounded chunked reading via `offset_chars` & `max_chars`
        std::fs::write(ws.join("long.txt"), "X".repeat(600)).unwrap();
        let chunk = tool
            .execute(
                &ctx,
                json!({ "action": "to_markdown", "path": "long.txt", "offset_chars": 0, "max_chars": 256 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!chunk.is_error);
        assert!(chunk.content.contains("\"truncated\": true"));
        assert!(chunk.content.contains("\"next_offset_chars\": 256"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave1_spatial_pdf_chunks_and_ocr_flag() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w1_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create a structured PDF with headings + table
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "spatial_doc.pdf",
                    "title": "Spatial PDF Test",
                    "header_text": "ZENKO INTERNAL",
                    "markdown": "# Section One\n\nFirst paragraph about pure-Rust PDF layout.\n\n## Metrics\n\n| Metric | Value |\n| --- | --- |\n| Speed | 4ms |\n| RAM | 2MB |"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pdf failed: {}", created.content);

        // 2. Inspect attaches `spatial_telemetry`
        let inspected = tool
            .execute(
                &ctx,
                json!({ "action": "inspect", "path": "spatial_doc.pdf", "detail_level": "summary" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!inspected.is_error, "inspect failed: {}", inspected.content);
        assert!(inspected.content.contains("\"spatial_telemetry\""));
        assert!(inspected.content.contains("\"needs_vision_ocr_pages\""));

        // 3. `to_markdown` with `output_mode: "chunks"` returns grounded RAG chunks
        let chunks = tool
            .execute(
                &ctx,
                json!({
                    "action": "to_markdown",
                    "path": "spatial_doc.pdf",
                    "output_mode": "chunks",
                    "chunk_max_chars": 800
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!chunks.is_error, "to_markdown chunks failed: {}", chunks.content);
        assert!(chunks.content.contains("\"output_mode\": \"chunks\""));
        assert!(chunks.content.contains("\"chunks\": ["));
        assert!(chunks.content.contains("\"bbox\""));

        // 4. `to_markdown` with `output_mode: "json"` returns spatial blocks + markdown
        let json_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "to_markdown",
                    "path": "spatial_doc.pdf",
                    "output_mode": "json"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!json_out.is_error, "to_markdown json failed: {}", json_out.content);
        assert!(json_out.content.contains("\"blocks\": ["));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave2_publication_pdf_toc_links_cover_and_templates() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w2_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "pub_report.pdf",
                    "title": "{{client}} Annual Review",
                    "subtitle": "Pure-Rust Publication Pipeline",
                    "author": "Zenko",
                    "page_size": "a4",
                    "orientation": "landscape",
                    "margins": { "top": 48, "right": 42, "bottom": 48, "left": 56 },
                    "footer_text": "{{client}} Confidential · Page {{page}} / {{total}}",
                    "toc": true,
                    "cover_page": true,
                    "variables": { "client": "Apex Labs" },
                    "markdown": "# Overview\n\nBuilt with **krilla**, *TrueType*, and `zcraft` — see [Portal](https://zenko.dev)[^1].\n\n## Checklist\n\n- [x] Shipped **Wave 2**\n- [ ] Ship Wave 3\n\n[^1]: Zero Chromium required."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pdf wave2 failed: {}", created.content);
        assert!(created.content.contains("\"bookmarks_count\": 2"));
        assert!(created.content.contains("\"toc_entries\": 2"));
        assert!(created.content.contains("\"links_count\": 3"));

        let preview = tool
            .execute(
                &ctx,
                json!({ "action": "preview", "path": "pub_report.pdf", "pages": "1-2", "dpi": 96 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!preview.is_error, "preview wave2 failed: {}", preview.content);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave3_openpdf_toolkit_roundtrip() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w3_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create a 2-page PDF
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "pack.pdf",
                    "title": "Toolkit Test",
                    "author": "Secret Author",
                    "markdown": "# Page One\n\nFirst page body.\n\n<!-- pagebreak -->\n\n# Page Two\n\nSecond page body."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pdf failed: {}", created.content);

        // 2. Organize: reverse pages [2, 1] + rotate page 1 by 90 deg
        let org = tool
            .execute(
                &ctx,
                json!({
                    "action": "organize_pdf",
                    "path": "pack.pdf",
                    "output": "pack_org.pdf",
                    "page_order": [2, 1],
                    "rotations": { "1": 90 }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!org.is_error, "organize_pdf failed: {}", org.content);
        assert!(org.content.contains("\"rotated_pages\": 1"));

        // 3. Bates stamp + page numbers
        let stamped = tool
            .execute(
                &ctx,
                json!({
                    "action": "stamp_pdf",
                    "path": "pack_org.pdf",
                    "output": "pack_bates.pdf",
                    "bates_prefix": "DOC-",
                    "bates_start": 10,
                    "page_numbers": true
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!stamped.is_error, "stamp_pdf failed: {}", stamped.content);
        assert!(stamped.content.contains("DOC-0010..DOC-0011"));

        // 4. Sanitize metadata & Compress
        let sanitized = tool
            .execute(
                &ctx,
                json!({ "action": "sanitize_pdf", "path": "pack_bates.pdf", "output": "pack_clean.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!sanitized.is_error, "sanitize_pdf failed: {}", sanitized.content);

        let compressed = tool
            .execute(
                &ctx,
                json!({ "action": "compress_pdf", "path": "pack_clean.pdf", "output": "pack_min.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!compressed.is_error, "compress_pdf failed: {}", compressed.content);
        assert!(compressed.content.contains("\"after_bytes\""));

        // 5. Render PNG preview & repack back into PDF via `images_to_pdf`!
        let prev = tool
            .execute(
                &ctx,
                json!({ "action": "preview", "path": "pack_min.pdf", "pages": "1", "dpi": 72 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let hub_png = prev.metadata.unwrap()["hub_path"].as_str().unwrap().to_string();
        let img_pdf = tool
            .execute(
                &ctx,
                json!({
                    "action": "images_to_pdf",
                    "inputs": [hub_png],
                    "captions": ["Scanned Exhibit 1"],
                    "output": "scans.pdf"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!img_pdf.is_error, "images_to_pdf failed: {}", img_pdf.content);
        assert!(img_pdf.content.contains("\"images_embedded\": 1"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave4_pdfcraft_annotations_forms_encrypt_and_bookmarks() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w4_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create a PDF and add sticky-note annotation + fillable AcroForm fields + bookmarks + page labels
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "intake.pdf",
                    "title": "Onboarding Intake",
                    "markdown": "# Section One\n\nPlease complete the interactive fields below.\n\n<!-- pagebreak -->\n\n# Appendix\n\nSign and return."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pdf failed: {}", created.content);

        let ann = tool
            .execute(
                &ctx,
                json!({
                    "action": "annotate_pdf",
                    "path": "intake.pdf",
                    "output": "intake_ann.pdf",
                    "annotations": [{
                        "kind": "note",
                        "page": 1,
                        "rect": [480, 80, 24, 24],
                        "contents": "Check tax ID",
                        "author": "HR"
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!ann.is_error, "annotate_pdf failed: {}", ann.content);
        assert!(ann.content.contains("\"annotations_added\": 1"));

        let authored = tool
            .execute(
                &ctx,
                json!({
                    "action": "add_form_fields",
                    "path": "intake_ann.pdf",
                    "output": "intake_form.pdf",
                    "fields": [{
                        "name": "employee_name",
                        "kind": "text",
                        "page": 1,
                        "rect": [54, 220, 220, 22],
                        "required": true
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!authored.is_error, "add_form_fields failed: {}", authored.content);
        assert!(authored.content.contains("\"fields_added\": 1"));

        let bm = tool
            .execute(
                &ctx,
                json!({
                    "action": "set_bookmarks",
                    "path": "intake_form.pdf",
                    "bookmarks": [
                        { "title": "Intake", "page": 1 },
                        { "title": "Appendix", "page": 2 }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!bm.is_error, "set_bookmarks failed: {}", bm.content);

        let lbl = tool
            .execute(
                &ctx,
                json!({
                    "action": "set_page_labels",
                    "path": "intake_form.pdf",
                    "page_labels": [
                        { "start_page": 1, "style": "roman_lower" },
                        { "start_page": 2, "style": "decimal", "prefix": "A-" }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!lbl.is_error, "set_page_labels failed: {}", lbl.content);

        // 2. Verify Arlington audit + AES-256 protect -> unlock roundtrip
        let ver = tool
            .execute(
                &ctx,
                json!({ "action": "verify", "path": "intake_form.pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!ver.is_error);
        assert!(ver.content.contains("\"arlington_checks_passed\": true"));

        let locked = tool
            .execute(
                &ctx,
                json!({
                    "action": "protect_pdf",
                    "path": "intake_form.pdf",
                    "output": "intake_locked.pdf",
                    "user_password": "zenko-pw"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!locked.is_error, "protect_pdf failed: {}", locked.content);

        let unlocked = tool
            .execute(
                &ctx,
                json!({
                    "action": "unlock_pdf",
                    "path": "intake_locked.pdf",
                    "output": "intake_unlocked.pdf",
                    "password": "zenko-pw"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!unlocked.is_error, "unlock_pdf failed: {}", unlocked.content);
        assert!(unlocked.content.contains("\"was_encrypted\": true"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave5_gridcraft_range_transform_pivot_and_formulas() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w5_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_xlsx",
                    "output": "rev.xlsx",
                    "title": "Revenue",
                    "sheets": [{
                        "name": "Deals",
                        "headers": ["Region", "Quarter", "Amount"],
                        "column_formats": ["general", "general", "currency"],
                        "rows": [
                            ["EMEA", "Q1", 1000],
                            ["EMEA", "Q2", 1500],
                            ["APAC", "Q1", 800],
                            ["EMEA", "Q1", 1000],
                            ["NA", "Q2", 2200]
                        ]
                    }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_xlsx failed: {}", created.content);

        // 1. Targeted read_range with formatted currency
        let range = tool
            .execute(
                &ctx,
                json!({ "action": "read_range", "path": "rev.xlsx", "range": "Deals!A1:C3" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!range.is_error, "read_range failed: {}", range.content);
        assert!(range.content.contains("$1,000.00"));

        // 2. Transform: deduplicate + filter Amount >= 1000 + sort Amount desc into `Filtered`
        let tx = tool
            .execute(
                &ctx,
                json!({
                    "action": "transform_xlsx",
                    "path": "rev.xlsx",
                    "output": "rev_tx.xlsx",
                    "sheet": "Deals",
                    "target_sheet": "Filtered",
                    "filters": [{ "column": "Amount", "op": "gte", "value": 1000 }],
                    "deduplicate_all": true,
                    "sort_by": [{ "column": "Amount", "descending": true }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!tx.is_error, "transform_xlsx failed: {}", tx.content);
        assert!(tx.content.contains("\"duplicates_removed\": 1"));
        assert!(tx.content.contains("\"rows_after\": 3"));

        // 3. Pivot cross-tab with live `=SUMIFS` formulas!
        let piv = tool
            .execute(
                &ctx,
                json!({
                    "action": "pivot_xlsx",
                    "path": "rev_tx.xlsx",
                    "output": "rev_piv.xlsx",
                    "source_sheet": "Filtered",
                    "target_sheet": "SummaryPivot",
                    "row_field": "Region",
                    "col_field": "Quarter",
                    "value_field": "Amount",
                    "agg": "sum",
                    "live_formulas": true
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!piv.is_error, "pivot_xlsx failed: {}", piv.content);
        assert!(piv.content.contains("\"zero_errors\": true"));
        assert!(piv.content.contains("\"grand_total\": 4700.0"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave6_wordcraft_review_and_mail_merge() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w6_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Create rich DOCX with TOC, hyperlink & footnote, redline it, then accept tracked changes
        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "contract.docx",
                    "title": "Service Agreement",
                    "toc": true,
                    "markdown": "# Terms\n\nSee [Portal](https://zenko.dev) for **Net 30** terms[^1].\n\n[^1]: Standard billing.\n"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_docx failed: {}", created.content);
        assert!(created.content.contains("\"has_toc\": true"));
        assert!(created.content.contains("\"hyperlinks_count\": 1"));
        assert!(created.content.contains("\"footnotes_count\": 1"));

        let rl = tool
            .execute(
                &ctx,
                json!({
                    "action": "redline_docx",
                    "path": "contract.docx",
                    "output": "contract_rl.docx",
                    "find": "Net 30",
                    "replace": "Net 45",
                    "author": "Legal",
                    "comment": "Approved"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!rl.is_error, "redline_docx failed: {}", rl.content);

        let rev = tool
            .execute(
                &ctx,
                json!({
                    "action": "review_docx",
                    "path": "contract_rl.docx",
                    "output": "contract_final.docx",
                    "review_mode": "accept_all",
                    "remove_comments": true
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!rev.is_error, "review_docx failed: {}", rev.content);
        assert!(rev.content.contains("\"remaining_insertions\": 0"));
        assert!(rev.content.contains("\"comments_removed\": 1"));

        // 2. Bulk Mail Merge to `merged_pdf`
        let tpl = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "letter_tpl.docx",
                    "markdown": "Dear {{name}}, your tier is {{tier}}."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!tpl.is_error);

        let merged = tool
            .execute(
                &ctx,
                json!({
                    "action": "mail_merge",
                    "path": "letter_tpl.docx",
                    "output": "letters.pdf",
                    "merge_output_mode": "merged_pdf",
                    "filename_field": "name",
                    "records": [
                        { "name": "Alice", "tier": "Pro" },
                        { "name": "Bob", "tier": "Enterprise" }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!merged.is_error, "mail_merge failed: {}", merged.content);
        assert!(merged.content.contains("\"records_processed\": 2"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_wave7_deckcraft_organize_handouts_and_animations() {
        let base = std::env::temp_dir().join(format!("zenko_zcraft_w7_{}", zenko_core::new_id()));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        let created = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "deck.pptx",
                    "title": "Launch Deck",
                    "default_animation": "fade",
                    "slides": [
                        { "layout": "title", "title": "Launch Deck", "subtitle": "Pure Rust", "notes": "Opening notes." },
                        { "layout": "bullets", "title": "Features", "bullets": ["**Fast** pure Rust", "`zero` external binaries"], "animation": "fly_in", "animate_by_paragraph": true, "notes": "Feature notes." },
                        { "layout": "section", "title": "Cut Slide" },
                        { "layout": "bullets", "title": "Summary", "bullets": ["Ship it!"], "notes": "Closing notes." }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!created.is_error, "create_pptx failed: {}", created.content);
        assert!(created.content.contains("\"animations_count\":"));

        let organized = tool
            .execute(
                &ctx,
                json!({
                    "action": "organize_pptx",
                    "path": "deck.pptx",
                    "output": "deck_org.pptx",
                    "slide_order": [4, 1, 2],
                    "duplicate_slides": [2],
                    "delete_slides": [3]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!organized.is_error, "organize_pptx failed: {}", organized.content);
        assert!(organized.content.contains("\"output_slides\": 4"));
        assert!(organized.content.contains("\"slides_duplicated\": 1"));

        let handouts = tool
            .execute(
                &ctx,
                json!({
                    "action": "convert",
                    "path": "deck_org.pptx",
                    "output": "handouts.pdf",
                    "export_mode": "handouts_4"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!handouts.is_error, "convert handouts_4 failed: {}", handouts.content);
        assert!(handouts.content.contains("\"export_mode\": \"handouts_4\""));
        assert!(handouts.content.contains("\"pages\": 1"));

        let notes_pdf = tool
            .execute(
                &ctx,
                json!({
                    "action": "convert",
                    "path": "deck_org.pptx",
                    "output": "notes.pdf",
                    "export_mode": "notes_pages"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!notes_pdf.is_error, "convert notes_pages failed: {}", notes_pdf.content);
        assert!(notes_pdf.content.contains("\"pages\": 4"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn step1_zcraft_tool_embeds_jailed_images_in_docx_and_pptx() {
        let base = std::env::temp_dir().join(format!(
            "zenko_zcraft_step1_media_{}",
            zenko_core::new_id()
        ));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // Generate a real PNG inside workspace via PDF + preview
        let (seed_pdf, _) = zenko_zcraft::build_pdf_bytes(&zenko_zcraft::PdfCreateSpec {
            title: Some("Hero".into()),
            markdown: Some("# Snapshot".into()),
            ..Default::default()
        })
        .unwrap();
        let png = zenko_zcraft::render_pdf_pages_to_png(seed_pdf, Some("1"), Some(72.0)).unwrap();
        std::fs::write(ws.join("chart.png"), &png[0].png_bytes).unwrap();

        // 1. Markdown image embedded into DOCX
        let docx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "visual.docx",
                    "title": "Visual Memo",
                    "markdown": "# Overview\n\n![Architecture Chart](chart.png)\n\nDone."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!docx_res.is_error, "create_docx failed: {}", docx_res.content);
        assert!(docx_res.content.contains("\"images_embedded\": 1"));

        // 2. SlideSpec.image embedded into PPTX
        let pptx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "visual.pptx",
                    "title": "Visual Deck",
                    "slides": [
                        {
                            "title": "Architecture Snapshot",
                            "image": "chart.png",
                            "image_caption": "Pure-Rust Snapshot",
                            "bullets": ["Fast", "Native"]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pptx_res.is_error, "create_pptx failed: {}", pptx_res.content);
        assert!(pptx_res.content.contains("\"images_embedded\": 1"));

        // 3. Traversal escape in Markdown image must be rejected!
        let escape_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "escape.docx",
                    "markdown": "![Leak](../../../etc/passwd)"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(escape_res.is_error, "expected path traversal rejection");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn track2_zcraft_tool_tagged_pdf_visual_diff_template_pptx_and_nested_jailing() {
        let base = std::env::temp_dir().join(format!(
            "zenko_zcraft_track2_{}",
            zenko_core::new_id()
        ));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. Tagged PDF/A-2b+UA-1 with Columns + Card + QrCode
        let pdf1 = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "invoice_v1.pdf",
                    "title": "Invoice v1",
                    "conformance": "pdf_a2b_ua1",
                    "blocks": [
                        {
                            "kind": "columns",
                            "ratios": [1.5, 1.0],
                            "columns": [
                                [
                                    {
                                        "kind": "card",
                                        "title": "Summary",
                                        "accent_bar": true,
                                        "blocks": [
                                            { "kind": "paragraph", "text": "Total due: $2,500" }
                                        ]
                                    }
                                ],
                                [
                                    {
                                        "kind": "qr_code",
                                        "data": "https://zenko.dev/pay/101",
                                        "label": "Scan to Pay",
                                        "size_pt": 84
                                    }
                                ]
                            ]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pdf1.is_error, "create_pdf v1 failed: {}", pdf1.content);
        assert!(pdf1.content.contains("\"conformance\": \"pdf_a2b_ua1\""));
        assert!(pdf1.content.contains("\"tagged\": true"));

        let pdf2 = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "invoice_v2.pdf",
                    "title": "Invoice v2",
                    "conformance": "pdf_ua1",
                    "markdown": "# Invoice v2\n\nTotal due: $3,900."
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pdf2.is_error, "create_pdf v2 failed: {}", pdf2.content);

        // 2. Visual pixel diff with heatmap output + vision_attached metadata
        let vdiff = tool
            .execute(
                &ctx,
                json!({
                    "action": "visual_diff",
                    "path": "invoice_v1.pdf",
                    "path_b": "invoice_v2.pdf",
                    "pages": "1",
                    "dpi": 96,
                    "output": "diff_p1.png"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!vdiff.is_error, "visual_diff failed: {}", vdiff.content);
        assert!(vdiff.content.contains("\"identical\": false"));
        assert!(ws.join("diff_p1.png").exists());
        assert!(vdiff.metadata.is_some());

        // 3. Nested Image inside Card/Columns must still be jailed!
        let nested_escape = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "escape.pdf",
                    "blocks": [
                        {
                            "kind": "card",
                            "title": "Bad",
                            "blocks": [
                                { "kind": "image", "path": "../../../etc/passwd" }
                            ]
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(nested_escape.is_error, "nested image escape must be blocked");

        // 4. Corporate PPTX template cloning via template_path
        let tpl_deck = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "corp_template.pptx",
                    "title": "Corporate Template",
                    "aspect": "4:3",
                    "slides": [{ "layout": "title", "title": "Template Master" }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!tpl_deck.is_error, "create template pptx failed: {}", tpl_deck.content);

        let cloned_deck = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "cloned_deck.pptx",
                    "title": "New Branded Deck",
                    "template_path": "corp_template.pptx",
                    "slides": [{ "layout": "bullets", "title": "Agenda", "bullets": ["Point A", "Point B"] }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!cloned_deck.is_error, "cloned pptx failed: {}", cloned_deck.content);
        assert!(cloned_deck.content.contains("\"cloned_template\": true"));
        assert!(cloned_deck.content.contains("\"aspect\": \"4:3\""));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn track3_zcraft_tool_math_diagrams_and_stream_xlsx() {
        let base = std::env::temp_dir().join(format!(
            "zenko_zcraft_track3_{}",
            zenko_core::new_id()
        ));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // 1. LaTeX <-> OMML math in DOCX + PDF
        let math_docx = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "math.docx",
                    "title": "Math Doc",
                    "markdown": "# Equation\n\nInline $E = mc^{2}$ and display:\n\n$$\nx = \\frac{-b \\pm \\sqrt{b^{2} - 4ac}}{2a}\n$$\n"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!math_docx.is_error, "math docx failed: {}", math_docx.content);

        let math_md = tool
            .execute(
                &ctx,
                json!({ "action": "to_markdown", "path": "math.docx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!math_md.is_error, "math to_markdown failed: {}", math_md.content);
        assert!(math_md.content.contains("\\\\frac{"));

        // 2. Smart PPTX diagram slide
        let diag_pptx = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "roadmap.pptx",
                    "title": "Roadmap",
                    "slides": [
                        {
                            "title": "Execution Timeline",
                            "diagram": {
                                "kind": "timeline",
                                "items": [
                                    { "title": "Phase 1", "metric": "Week 1", "detail": "Core IR" },
                                    { "title": "Phase 2", "metric": "Week 2", "detail": "Visual QA" },
                                    { "title": "Phase 3", "metric": "Week 3", "detail": "MCP Server" }
                                ]
                            }
                        }
                    ]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!diag_pptx.is_error, "diagram pptx failed: {}", diag_pptx.content);
        assert!(diag_pptx.content.contains("\"zero_overflows\": true"));
        assert!(diag_pptx.content.contains("\"zero_overlaps\": true"));

        // 3. O(1)-RAM streaming Excel reader
        let rows: Vec<Value> = (1..=300)
            .map(|i| json!([format!("ROW-{i:04}"), if i % 2 == 0 { "EVEN" } else { "ODD" }, i * 10]))
            .collect();
        let xlsx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_xlsx",
                    "output": "big.xlsx",
                    "sheets": [{ "name": "Data", "headers": ["ID", "Parity", "Value"], "rows": rows }]
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!xlsx_res.is_error, "create_xlsx failed: {}", xlsx_res.content);

        let stream_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "stream_xlsx",
                    "path": "big.xlsx",
                    "sheet": "Data",
                    "offset_row": 10,
                    "max_rows": 15,
                    "filter_contains": "EVEN"
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!stream_res.is_error, "stream_xlsx failed: {}", stream_res.content);
        assert!(stream_res.content.contains("\"rows_returned\": 15"));
        assert!(stream_res.content.contains("\"has_more\": true"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn zcraft_tool_declarative_templates_and_custom_hub_discovery() {
        let base = std::env::temp_dir().join(format!(
            "zenko_zcraft_tpl_{}",
            zenko_core::new_id()
        ));
        let ws = base.join("ws");
        let hub = base.join("hub");
        let custom_tpl_dir = hub.join(HUB_SUBDIR_ZCRAFT_TEMPLATES);
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&custom_tpl_dir).unwrap();
        let ctx = test_ctx(&ws, &hub);
        let tool = ZCraftTool::new();

        // Seed a custom DOCX template inside `hub:zcraft/templates/`
        let (seed_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Custom Memo".into()),
            markdown: Some("Prepared for {{client}} on {{date}}.".into()),
            ..Default::default()
        })
        .unwrap();
        std::fs::write(custom_tpl_dir.join("acme_memo.docx"), &seed_docx).unwrap();

        // 1. list_templates discovers both 12 built-in presets (with recommender) + custom hub template!
        let list_res = tool
            .execute(
                &ctx,
                json!({ "action": "list_templates", "query": "client invoice payment", "target_format": "pdf" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!list_res.is_error, "list_templates failed: {}", list_res.content);
        assert!(list_res.content.contains("\"recommended\": \"invoice\""));
        assert!(list_res.content.contains("vermilion_print"));

        let list_docx = tool
            .execute(
                &ctx,
                json!({ "action": "list_templates", "target_format": "docx" }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(list_docx.content.contains("acme_memo.docx"));

        // 2. Built-in PDF template with default Zenko theme
        let pdf_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pdf",
                    "output": "zenko_invoice.pdf",
                    "template": "invoice",
                    "data": { "invoice_number": "INV-8801", "client_name": "Orbital Labs", "total_due": "$7,200.00" }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pdf_res.is_error, "template pdf failed: {}", pdf_res.content);
        assert!(pdf_res.content.contains("\"theme\": \"vermilion_print\""));
        assert!(ws.join("zenko_invoice.pdf").exists());

        // 3. Built-in PPTX template with default Zenko deck theme (`obsidian_vermilion`) + zero overflows
        let pptx_res = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_pptx",
                    "output": "zenko_pitch.pptx",
                    "template": "pitch_deck",
                    "data": { "company": "Zenko Orbital", "tagline": "Native Rust Autonomy" }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!pptx_res.is_error, "template pptx failed: {}", pptx_res.content);
        assert!(pptx_res.content.contains("\"theme\": \"obsidian_vermilion\""));
        assert!(pptx_res.content.contains("\"zero_overflows\": true"));

        // 4. Custom DOCX template inside `hub:zcraft/templates/` auto-filled via `create_docx(template="acme_memo.docx")`
        let custom_docx = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_docx",
                    "output": "filled_memo.docx",
                    "template": "acme_memo.docx",
                    "data": { "client": "Apex Bio", "date": "2026-12-23" }
                }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!custom_docx.is_error, "custom docx template failed: {}", custom_docx.content);
        assert!(custom_docx.content.contains("\"custom_template\": true"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
