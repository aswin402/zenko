//! CLI handler for `zenko zcraft` — Pure-Rust PDF, DOCX, XLSX/CSV & PPTX productivity subcommands.

use crate::cli::ZCraftCmd;
use anyhow::{Context, Result};
use chrono::Utc;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;
use zenko_zcraft::{
    BatchMode, CellAlign, ChartKind, ChartSeries, ChartSpec, DataValidationSpec, DetailLevel,
    DocxCreateSpec, DocxEditRequest, DocxRedlineRequest, DocxReviewRequest, ImagePageInput,
    MailMergeRequest, OoxmlArchive, PdfAnnotationKind, PdfAnnotationSpec, PdfBookmarkSpec,
    PdfCreateSpec, PdfFormFieldKind, PdfFormFieldSpec, PdfPageLabelRange, PdfPageLabelStyle,
    PdfProtectRequest, PdfSpatialOptions, PdfStampRequest, PptxCreateSpec, PptxEditRequest,
    PptxOrganizeRequest, PptxPdfExportMode, SheetSpec, SlideAnimationKind, SlideDiagramItem,
    SlideDiagramKind, SlideDiagramSpec, SlideLayoutKind, SlideMetric, SlideSpec, SlideTableSpec,
    SlideTransitionKind, TemplateFormat, XlsxCellPatch, XlsxCreateSpec, XlsxEditRequest,
    XlsxFilterSpec, XlsxPivotRequest, XlsxSortSpec, XlsxStreamRequest, XlsxTransformRequest,
    ZCraftBatchOp, ZCraftBatchRequest, ZCraftBlock, add_pdf_form_fields_bytes, annotate_pdf_bytes,
    build_docx_bytes, build_pdf_bytes, build_pptx_bytes, build_xlsx_bytes,
    compile_docx_from_template, compile_pdf_from_template, compile_pptx_from_template,
    compress_pdf_bytes, convert_bytes_to_markdown, csv_to_merge_records, csv_to_xlsx_bytes,
    diff_document_texts, digest_zip_archive_bytes, docx_to_markdown, docx_to_pdf_bytes,
    dump_document_blueprint, edit_docx_bytes, edit_pptx_bytes, edit_xlsx_bytes,
    evaluate_workbook_formulas, execute_zcraft_batch, extract_pdf_spatial, fill_docx_template_bytes,
    fill_pdf_forms, fill_pptx_template_bytes, images_to_pdf_bytes, inspect_docx_bytes,
    inspect_pdf_bytes, inspect_pptx_bytes, inspect_xlsx_bytes, list_pdf_annotations_bytes,
    list_pdf_bookmarks_bytes, list_pdf_forms_bytes, list_templates, list_zcraft_themes,
    mail_merge_docx_bytes, merge_pdf_bytes, organize_pdf_bytes,
    organize_pptx_bytes, parse_csv, parse_xlsx_workbook, pivot_xlsx_bytes, pptx_to_markdown,
    pptx_to_pdf_bytes, pptx_to_pdf_with_mode, protect_pdf_bytes, read_xlsx_range_bytes,
    redact_pdf_bytes, redline_docx_bytes, render_pdf_pages_to_png, review_docx_bytes,
    run_zcraft_qa_gate, sanitize_pdf_bytes, search_pdf_bytes, set_pdf_bookmarks_bytes,
    set_pdf_page_labels_bytes, split_pdf_bytes, stamp_pdf_bytes, stream_xlsx_rows_bytes,
    transform_xlsx_bytes, unlock_pdf_bytes, validate_docx_bytes, validate_pdf_bytes,
    validate_pptx_bytes, validate_xlsx_bytes, visual_diff_documents_bytes, visual_diff_pdf_bytes,
    watermark_pdf_bytes, xlsx_to_csv, xlsx_to_markdown, xlsx_to_pdf_bytes,
};

pub fn run_zcraft(action: ZCraftCmd, json_out: bool) -> Result<()> {
    match action {
        ZCraftCmd::Templates { format, query } => {
            let fmt = format.as_deref().and_then(TemplateFormat::parse);
            let templates = list_templates(fmt, query.as_deref());
            let themes = list_zcraft_themes();
            print_value(
                &json!({
                    "templates": templates,
                    "themes": themes,
                }),
                json_out,
            );
        }
        ZCraftCmd::Inspect { file, detail } => {
            let bytes = std::fs::read(&file)
                .with_context(|| format!("failed to read `{}`", file.display()))?;
            let lvl = DetailLevel::parse(Some(&detail));
            let view = match ext_lower(&file).as_str() {
                "docx" => {
                    let s = inspect_docx_bytes(&bytes, Some(file.display().to_string()))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    let mut v = s.doc.to_view_json(lvl);
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert(
                            "docx_telemetry".into(),
                            json!({
                                "paragraph_count": s.paragraph_count,
                                "table_count": s.table_count,
                                "tracked_insertions": s.tracked_insertions,
                                "tracked_deletions": s.tracked_deletions,
                                "comment_count": s.comment_count,
                                "header_parts": s.header_parts,
                                "footer_parts": s.footer_parts,
                                "media_count": s.media_count,
                            }),
                        );
                    }
                    v
                }
                "xlsx" => {
                    let s = inspect_xlsx_bytes(&bytes, Some(file.display().to_string()))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    let mut v = s.doc.to_view_json(lvl);
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert(
                            "xlsx_telemetry".into(),
                            json!({
                                "sheets": s.sheets,
                                "total_formulas": s.total_formulas,
                                "chart_count": s.chart_count,
                                "media_count": s.media_count,
                            }),
                        );
                    }
                    v
                }
                "pptx" => {
                    let s = inspect_pptx_bytes(&bytes, Some(file.display().to_string()))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    let mut v = s.doc.to_view_json(lvl);
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert(
                            "pptx_telemetry".into(),
                            json!({
                                "slide_width_pt": s.slide_width_pt,
                                "slide_height_pt": s.slide_height_pt,
                                "slides": s.slides,
                                "master_count": s.master_count,
                                "layout_count": s.layout_count,
                                "chart_count": s.chart_count,
                                "media_count": s.media_count,
                            }),
                        );
                    }
                    v
                }
                "zip" => {
                    let digest = digest_zip_archive_bytes(&bytes, None)
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    json!({
                        "format": "zip",
                        "path": file.display().to_string(),
                        "total_files": digest.total_files,
                        "digest": digest,
                    })
                }
                "csv" => {
                    let rows = parse_csv(&String::from_utf8_lossy(&bytes));
                    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
                    json!({
                        "format": "csv",
                        "path": file.display().to_string(),
                        "rows": rows.len(),
                        "cols": col_count,
                        "preview": rows.iter().take(10).collect::<Vec<_>>(),
                    })
                }
                _ => {
                    let doc = inspect_pdf_bytes(&bytes, Some(file.display().to_string()))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    let mut v = doc.to_view_json(lvl);
                    if let (Some(obj), Ok(spatial)) = (
                        v.as_object_mut(),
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
                    v
                }
            };
            print_value(&view, json_out);
        }
        ZCraftCmd::CreatePdf {
            output,
            from_md,
            text,
            title,
            subtitle,
            author,
            header,
            footer,
            theme,
            page_size,
            orientation,
            toc,
            cover_page,
            vars_json,
            watermark,
            conformance,
            template_preset,
            data_json,
            no_page_numbers,
        } => {
            let markdown = read_opt_md(from_md.as_deref(), text)?;
            let variables = vars_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --vars-json")?;
            let data: Option<serde_json::Value> = data_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --data-json")?;
            let base_spec = PdfCreateSpec {
                title,
                subtitle,
                author,
                subject: None,
                header_text: header,
                footer_text: footer,
                theme: Some(theme),
                page_size: Some(page_size),
                orientation,
                margin_pt: None,
                margins: None,
                page_numbers: !no_page_numbers,
                toc,
                cover_page,
                watermark,
                conformance,
                markdown,
                blocks: Vec::new(),
                variables,
                embedded_media: BTreeMap::new(),
            };
            let spec = match template_preset.as_deref() {
                Some(tid) => compile_pdf_from_template(tid, data.as_ref(), base_spec)
                    .map_err(|e| anyhow::anyhow!("{e}"))?,
                None => base_spec,
            };
            let (bytes, receipt) = build_pdf_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::CreateDocx {
            output,
            from_md,
            text,
            title,
            subtitle,
            author,
            header,
            theme,
            page_size,
            no_page_numbers,
            toc,
            vars_json,
            template_preset,
            data_json,
        } => {
            let markdown = read_opt_md(from_md.as_deref(), text)?;
            let variables = vars_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --vars-json")?;
            let data: Option<serde_json::Value> = data_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --data-json")?;
            let base_spec = DocxCreateSpec {
                title,
                subtitle,
                author,
                subject: None,
                header_text: header,
                theme: Some(theme),
                page_size: Some(page_size),
                page_numbers: !no_page_numbers,
                toc,
                markdown,
                blocks: Vec::new(),
                variables,
            };
            let spec = match template_preset.as_deref() {
                Some(tid) => compile_docx_from_template(tid, data.as_ref(), base_spec)
                    .map_err(|e| anyhow::anyhow!("{e}"))?,
                None => base_spec,
            };
            let (bytes, receipt) = build_docx_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::EditDocx {
            input,
            output,
            selector,
            text,
            find,
            replace,
            append,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = DocxEditRequest {
                selector,
                text,
                find,
                replace,
                append_paragraph: append,
            };
            let (updated, receipt) =
                edit_docx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &updated)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Redline {
            input,
            output,
            selector,
            find,
            replace,
            author,
            comment,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = DocxRedlineRequest {
                selector,
                find,
                replace,
                author,
                timestamp_iso: Some(Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()),
                comment,
            };
            let (updated, receipt) =
                redline_docx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &updated)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::FillTemplate {
            input,
            output,
            vars_json,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let vars: serde_json::Value =
                serde_json::from_str(&vars_json).context("invalid JSON passed to --vars-json")?;
            let (filled, receipt_val) = match ext_lower(&input).as_str() {
                "pptx" => {
                    let (b, r) =
                        fill_pptx_template_bytes(&src, &vars).map_err(|e| anyhow::anyhow!("{e}"))?;
                    (b, serde_json::to_value(r)?)
                }
                _ => {
                    let (b, r) =
                        fill_docx_template_bytes(&src, &vars).map_err(|e| anyhow::anyhow!("{e}"))?;
                    (b, serde_json::to_value(r)?)
                }
            };
            write_parent_and_file(&output, &filled)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt_val }),
                json_out,
            );
        }
        ZCraftCmd::CreateXlsx {
            output,
            from_csv,
            sheets_json,
            title,
            author,
            sheet_name,
            theme,
        } => {
            let (bytes, receipt) = if let Some(csv_path) = from_csv {
                let csv_text = std::fs::read_to_string(&csv_path)
                    .with_context(|| format!("failed to read `{}`", csv_path.display()))?;
                csv_to_xlsx_bytes(&csv_text, Some(&sheet_name), Some(&theme))
                    .map_err(|e| anyhow::anyhow!("{e}"))?
            } else if let Some(raw_json) = sheets_json {
                let sheets: Vec<SheetSpec> = serde_json::from_str(&raw_json)
                    .context("invalid JSON array passed to --sheets-json")?;
                let spec = XlsxCreateSpec {
                    title,
                    author,
                    theme: Some(theme),
                    sheets,
                };
                build_xlsx_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?
            } else {
                anyhow::bail!("pass either `--from-csv <file>` or `--sheets-json <json>`");
            };
            write_parent_and_file(&output, &bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::EditXlsx {
            input,
            output,
            set_cells,
            updates_json,
            append_json,
            add_sheets,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let mut cell_updates: Vec<XlsxCellPatch> = match updates_json {
                Some(raw) => serde_json::from_str(&raw)
                    .context("invalid JSON array passed to --updates-json")?,
                None => Vec::new(),
            };
            for spec in set_cells {
                let Some((cell, raw_val)) = spec.split_once('=') else {
                    anyhow::bail!("invalid `--set` argument `{spec}` (expected `CELL=VALUE`, e.g. `Sheet1!B2=2500`)");
                };
                let val = serde_json::Value::String(raw_val.to_string());
                cell_updates.push(XlsxCellPatch {
                    cell: cell.trim().to_string(),
                    sheet: None,
                    value: val,
                });
            }
            let append_rows: BTreeMap<String, Vec<Vec<serde_json::Value>>> = match append_json {
                Some(raw) => serde_json::from_str(&raw)
                    .context("invalid JSON map passed to --append-json")?,
                None => BTreeMap::new(),
            };
            let req = XlsxEditRequest {
                cell_updates,
                append_rows,
                add_sheets,
            };
            let (updated, receipt) =
                edit_xlsx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &updated)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::FormulaCheck { input } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let mut wb = parse_xlsx_workbook(&src).map_err(|e| anyhow::anyhow!("{e}"))?;
            let report = evaluate_workbook_formulas(&mut wb, false);
            print_value(
                &json!({ "input": input.display().to_string(), "report": report }),
                json_out,
            );
        }
        ZCraftCmd::CreatePptx {
            output,
            from_md,
            slides_json,
            title,
            author,
            aspect,
            theme,
            no_slide_numbers,
            transition,
            animation,
            vars_json,
            template,
            template_preset,
            data_json,
        } => {
            let markdown = match from_md {
                Some(p) => Some(
                    std::fs::read_to_string(&p)
                        .with_context(|| format!("failed to read `{}`", p.display()))?,
                ),
                None => None,
            };
            let slides: Vec<SlideSpec> = match slides_json {
                Some(raw) => serde_json::from_str(&raw)
                    .context("invalid JSON array passed to --slides-json")?,
                None => Vec::new(),
            };
            let variables = vars_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --vars-json")?;
            let data: Option<serde_json::Value> = data_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .context("invalid JSON passed to --data-json")?;
            let template_pptx = match template {
                Some(p) => Some(
                    std::fs::read(&p)
                        .with_context(|| format!("failed to read template `{}`", p.display()))?,
                ),
                None => None,
            };
            let base_spec = PptxCreateSpec {
                title,
                subtitle: None,
                author,
                theme: Some(theme),
                aspect: Some(aspect),
                slide_numbers: !no_slide_numbers,
                default_transition: zenko_zcraft::SlideTransitionKind::parse(transition.as_deref()),
                default_animation: SlideAnimationKind::parse(animation.as_deref()),
                markdown,
                slides,
                variables,
                template_pptx,
            };
            let spec = match template_preset.as_deref() {
                Some(tid) => compile_pptx_from_template(tid, data.as_ref(), base_spec)
                    .map_err(|e| anyhow::anyhow!("{e}"))?,
                None => base_spec,
            };
            let (bytes, receipt) = build_pptx_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::EditPptx {
            input,
            output,
            selector,
            text,
            find,
            replace,
            slide_index,
            notes_json,
            add_slides_json,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let mut notes_updates: BTreeMap<usize, String> = BTreeMap::new();
            if let Some(raw) = notes_json {
                let parsed: BTreeMap<String, String> = serde_json::from_str(&raw)
                    .context("invalid JSON map passed to --notes-json")?;
                for (k, v) in parsed {
                    let idx: usize = k
                        .parse()
                        .with_context(|| format!("invalid slide index `{k}` in --notes-json"))?;
                    notes_updates.insert(idx, v);
                }
            }
            let add_slides: Vec<SlideSpec> = match add_slides_json {
                Some(raw) => serde_json::from_str(&raw)
                    .context("invalid JSON array passed to --add-slides-json")?,
                None => Vec::new(),
            };
            let req = PptxEditRequest {
                selector,
                text,
                find,
                replace,
                slide_index,
                notes_updates,
                add_slides,
                theme: None,
            };
            let (updated, receipt) =
                edit_pptx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &updated)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::OrganizePptx {
            input,
            output,
            order,
            duplicate,
            delete,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let parse_csv_usize = |opt: Option<String>| -> Result<Vec<usize>> {
                match opt {
                    Some(raw) => raw
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.parse::<usize>().with_context(|| format!("invalid slide index `{s}`")))
                        .collect(),
                    None => Ok(Vec::new()),
                }
            };
            let slide_order = match order {
                Some(raw) => Some(parse_csv_usize(Some(raw))?),
                None => None,
            };
            let req = PptxOrganizeRequest {
                slide_order,
                duplicate_slides: parse_csv_usize(duplicate)?,
                delete_slides: parse_csv_usize(delete)?,
            };
            let (out_bytes, receipt) =
                organize_pptx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Convert {
            input,
            output,
            theme,
            page_size,
            sheet_name,
            export_mode,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let src_ext = ext_lower(&input);
            let dst_ext = ext_lower(&output);
            let pptx_mode = PptxPdfExportMode::parse(Some(&export_mode))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let bytes = match (src_ext.as_str(), dst_ext.as_str()) {
                ("docx", "pdf") => docx_to_pdf_bytes(&src, Some(&theme), Some(&page_size))
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                ("docx", "md" | "markdown" | "txt") => docx_to_markdown(&src)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .into_bytes(),
                ("xlsx", "csv") => xlsx_to_csv(&src, sheet_name.as_deref())
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .into_bytes(),
                ("xlsx", "md" | "markdown" | "txt") => xlsx_to_markdown(&src)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .into_bytes(),
                ("xlsx", "pdf") => xlsx_to_pdf_bytes(&src, Some(&theme), Some(&page_size))
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                ("csv", "xlsx") => {
                    let csv = String::from_utf8_lossy(&src);
                    csv_to_xlsx_bytes(&csv, sheet_name.as_deref(), Some(&theme))
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .0
                }
                ("csv", "pdf") => {
                    let csv = String::from_utf8_lossy(&src);
                    let (xlsx, _) = csv_to_xlsx_bytes(&csv, sheet_name.as_deref(), Some(&theme))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    xlsx_to_pdf_bytes(&xlsx, Some(&theme), Some(&page_size))
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .0
                }
                ("csv", "md" | "markdown") => {
                    let csv = String::from_utf8_lossy(&src);
                    let (xlsx, _) = csv_to_xlsx_bytes(&csv, sheet_name.as_deref(), Some(&theme))
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    xlsx_to_markdown(&xlsx)
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .into_bytes()
                }
                ("md" | "markdown" | "txt", "pdf") => build_pdf_bytes(&PdfCreateSpec {
                    theme: Some(theme),
                    page_size: Some(page_size),
                    page_numbers: true,
                    markdown: Some(String::from_utf8_lossy(&src).into_owned()),
                    ..Default::default()
                })
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .0,
                ("md" | "markdown" | "txt", "docx") => build_docx_bytes(&DocxCreateSpec {
                    theme: Some(theme),
                    page_size: Some(page_size),
                    page_numbers: true,
                    markdown: Some(String::from_utf8_lossy(&src).into_owned()),
                    ..Default::default()
                })
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .0,
                ("md" | "markdown" | "txt", "pptx") => build_pptx_bytes(&PptxCreateSpec {
                    theme: Some(theme),
                    slide_numbers: true,
                    markdown: Some(String::from_utf8_lossy(&src).into_owned()),
                    ..Default::default()
                })
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .0,
                ("pptx", "pdf") => pptx_to_pdf_with_mode(&src, Some(&theme), pptx_mode)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                ("pptx", "md" | "markdown" | "txt") => pptx_to_markdown(&src)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .into_bytes(),
                ("pdf", "md" | "markdown" | "txt") => {
                    let doc =
                        inspect_pdf_bytes(&src, None).map_err(|e| anyhow::anyhow!("{e}"))?;
                    doc.plain_text().into_bytes()
                }
                (f, t) => anyhow::bail!("unsupported conversion `{f}` -> `{t}`"),
            };
            write_parent_and_file(&output, &bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "bytes": bytes.len() }),
                json_out,
            );
        }
        ZCraftCmd::Merge { output, inputs } => {
            let mut bufs = Vec::with_capacity(inputs.len());
            for p in &inputs {
                bufs.push(
                    std::fs::read(p)
                        .with_context(|| format!("failed to read `{}`", p.display()))?,
                );
            }
            let slices: Vec<&[u8]> = bufs.iter().map(Vec::as_slice).collect();
            let (merged, receipt) =
                merge_pdf_bytes(&slices).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &merged)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Split {
            input,
            output,
            pages,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (split, receipt) =
                split_pdf_bytes(&src, &pages).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &split)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::OrganizePdf {
            input,
            output,
            order,
            rotate,
            delete,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let page_order: Option<Vec<u32>> = match order {
                Some(raw) => {
                    let mut v = Vec::new();
                    for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        v.push(tok.parse::<u32>().with_context(|| format!("invalid page `{tok}` in --order"))?);
                    }
                    Some(v)
                }
                None => None,
            };
            let mut rotations = BTreeMap::new();
            if let Some(raw) = rotate {
                for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let Some((p_s, d_s)) = tok.split_once(':') else {
                        anyhow::bail!("invalid --rotate entry `{tok}` (expected `page:deg`, e.g. `1:90`)");
                    };
                    rotations.insert(
                        p_s.trim().parse::<u32>().context("invalid page in --rotate")?,
                        d_s.trim().parse::<i64>().context("invalid degrees in --rotate")?,
                    );
                }
            }
            let mut delete_pages = Vec::new();
            if let Some(raw) = delete {
                for tok in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    delete_pages.push(
                        tok.parse::<u32>()
                            .with_context(|| format!("invalid page `{tok}` in --delete"))?,
                    );
                }
            }
            let (out_bytes, receipt) =
                organize_pdf_bytes(&src, page_order.as_deref(), &rotations, &delete_pages)
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::CompressPdf {
            input,
            output,
            strip_metadata,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (out_bytes, receipt) = compress_pdf_bytes(&src, strip_metadata)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::RedactPdf {
            input,
            output,
            terms,
            replacement,
            case_sensitive,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (out_bytes, receipt) =
                redact_pdf_bytes(&src, &terms, Some(&replacement), !case_sensitive)
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::ImagesToPdf {
            output,
            page_size,
            original_size,
            inputs,
        } => {
            let mut items = Vec::with_capacity(inputs.len());
            for p in &inputs {
                let bytes = std::fs::read(p)
                    .with_context(|| format!("failed to read `{}`", p.display()))?;
                items.push(ImagePageInput {
                    bytes,
                    ext: ext_lower(p),
                    caption: None,
                });
            }
            let (out_bytes, receipt) =
                images_to_pdf_bytes(&items, Some(&page_size), !original_size, None)
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &out_bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::StampPdf {
            input,
            output,
            header,
            footer,
            bates_prefix,
            bates_start,
            bates_digits,
            page_numbers,
            pages,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = PdfStampRequest {
                header_text: header,
                footer_text: footer,
                bates_prefix,
                bates_start,
                bates_digits,
                page_numbers,
                pages,
            };
            let (out_bytes, receipt) =
                stamp_pdf_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::SanitizePdf { input, output } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (out_bytes, receipt) =
                sanitize_pdf_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::SearchPdf {
            input,
            query,
            case_sensitive,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let report = search_pdf_bytes(&src, &query, case_sensitive, None)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            print_value(&serde_json::to_value(&report)?, json_out);
        }
        ZCraftCmd::AnnotatePdf {
            input,
            output,
            annotations_json,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            if let Some(raw) = annotations_json {
                let specs: Vec<PdfAnnotationSpec> = serde_json::from_str(&raw)
                    .context("invalid JSON array passed to --annotations-json")?;
                let (out_bytes, receipt) =
                    annotate_pdf_bytes(&src, &specs).map_err(|e| anyhow::anyhow!("{e}"))?;
                let target = output.unwrap_or(input);
                write_parent_and_file(&target, &out_bytes)?;
                print_value(
                    &json!({ "output": target.display().to_string(), "receipt": receipt }),
                    json_out,
                );
            } else {
                let list =
                    list_pdf_annotations_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?;
                print_value(
                    &json!({ "annotation_count": list.len(), "annotations": list }),
                    json_out,
                );
            }
        }
        ZCraftCmd::ProtectPdf {
            input,
            output,
            user_password,
            owner_password,
            no_print,
            no_copy,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = PdfProtectRequest {
                user_password,
                owner_password,
                allow_print: !no_print,
                allow_copy: !no_copy,
                allow_modify: false,
                allow_annotate: true,
            };
            let (out_bytes, receipt) =
                protect_pdf_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::UnlockPdf {
            input,
            output,
            password,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (out_bytes, receipt) =
                unlock_pdf_bytes(&src, &password).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::AddFormFields {
            input,
            output,
            fields_json,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let fields: Vec<PdfFormFieldSpec> = serde_json::from_str(&fields_json)
                .context("invalid JSON array passed to --fields-json")?;
            let (out_bytes, receipt) =
                add_pdf_form_fields_bytes(&src, &fields).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Bookmarks {
            input,
            set_json,
            output,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            if let Some(raw) = set_json {
                let bms: Vec<PdfBookmarkSpec> = serde_json::from_str(&raw)
                    .context("invalid JSON array passed to --set-json")?;
                let (out_bytes, receipt) =
                    set_pdf_bookmarks_bytes(&src, &bms).map_err(|e| anyhow::anyhow!("{e}"))?;
                let target = output.unwrap_or(input);
                write_parent_and_file(&target, &out_bytes)?;
                print_value(
                    &json!({ "output": target.display().to_string(), "receipt": receipt }),
                    json_out,
                );
            } else {
                let bms = list_pdf_bookmarks_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?;
                print_value(
                    &json!({ "bookmark_count": bms.len(), "bookmarks": bms }),
                    json_out,
                );
            }
        }
        ZCraftCmd::PageLabels {
            input,
            output,
            labels_json,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let ranges: Vec<PdfPageLabelRange> = serde_json::from_str(&labels_json)
                .context("invalid JSON array passed to --labels-json")?;
            let (out_bytes, receipt) =
                set_pdf_page_labels_bytes(&src, &ranges).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Watermark {
            input,
            output,
            text,
            pages,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let (wm, receipt) = watermark_pdf_bytes(&src, &text, pages.as_deref())
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &wm)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Forms {
            input,
            fill_json,
            output,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            if let Some(raw_json) = fill_json {
                let parsed: serde_json::Value = serde_json::from_str(&raw_json)
                    .context("invalid JSON passed to --fill-json")?;
                let obj = parsed
                    .as_object()
                    .ok_or_else(|| anyhow::anyhow!("--fill-json must be a JSON object"))?;
                let mut map = BTreeMap::new();
                for (k, v) in obj {
                    let s = match v {
                        serde_json::Value::String(x) => x.clone(),
                        other => other.to_string(),
                    };
                    map.insert(k.clone(), s);
                }
                let (filled, count, missing) =
                    fill_pdf_forms(&src, &map).map_err(|e| anyhow::anyhow!("{e}"))?;
                let target = output.unwrap_or(input);
                write_parent_and_file(&target, &filled)?;
                print_value(
                    &json!({
                        "output": target.display().to_string(),
                        "filled_count": count,
                        "missing_fields": missing,
                    }),
                    json_out,
                );
            } else {
                let fields = list_pdf_forms_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?;
                print_value(
                    &json!({ "field_count": fields.len(), "fields": fields }),
                    json_out,
                );
            }
        }
        ZCraftCmd::Preview {
            input,
            pages,
            dpi,
            out_dir,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let pdf_bytes = match ext_lower(&input).as_str() {
                "docx" => docx_to_pdf_bytes(&src, None, None)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                "xlsx" => xlsx_to_pdf_bytes(&src, None, None)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                "pptx" => pptx_to_pdf_bytes(&src, None)
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .0,
                _ => src,
            };
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("page");
            let rendered = render_pdf_pages_to_png(pdf_bytes, pages.as_deref(), Some(dpi))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            std::fs::create_dir_all(&out_dir)?;
            let mut files = Vec::with_capacity(rendered.len());
            for page in rendered {
                let out_path = out_dir.join(format!("{stem}_p{}.png", page.page));
                std::fs::write(&out_path, &page.png_bytes)?;
                files.push(json!({
                    "page": page.page,
                    "width_px": page.width_px,
                    "height_px": page.height_px,
                    "bytes": page.byte_len,
                    "path": out_path.display().to_string(),
                }));
            }
            print_value(&json!({ "rendered": files }), json_out);
        }
        ZCraftCmd::Verify {
            input,
            pdf_a,
            render_smoke,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let ext = ext_lower(&input);
            let qa = run_zcraft_qa_gate(&ext, &src, pdf_a, render_smoke)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let report = match ext.as_str() {
                "docx" => serde_json::to_value(
                    validate_docx_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?,
                )?,
                "xlsx" => serde_json::to_value(
                    validate_xlsx_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?,
                )?,
                "pptx" => serde_json::to_value(
                    validate_pptx_bytes(&src).map_err(|e| anyhow::anyhow!("{e}"))?,
                )?,
                _ => serde_json::to_value(
                    validate_pdf_bytes(&src, pdf_a).map_err(|e| anyhow::anyhow!("{e}"))?,
                )?,
            };
            print_value(&json!({ "qa": qa, "report": report }), json_out);
        }
        ZCraftCmd::DigestArchive { input, max_depth } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let digest = digest_zip_archive_bytes(&src, Some(max_depth))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            print_value(
                &json!({
                    "input": input.display().to_string(),
                    "total_files": digest.total_files,
                    "digest": digest,
                }),
                json_out,
            );
        }
        ZCraftCmd::ToMarkdown {
            input,
            output,
            output_mode,
            no_strip_artifacts,
            chunk_max_chars,
            offset_chars,
            max_chars,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let fname = input.display().to_string();
            let mode = output_mode.trim().to_ascii_lowercase();
            if ext_lower(&input) == "pdf" && (mode == "chunks" || mode == "json" || no_strip_artifacts || chunk_max_chars.is_some()) {
                let opts = PdfSpatialOptions {
                    strip_artifacts: !no_strip_artifacts,
                    chunk_max_chars: chunk_max_chars
                        .unwrap_or(zenko_zcraft::constants::PDF_RAG_DEFAULT_CHUNK_CHARS),
                    ..Default::default()
                };
                let report =
                    extract_pdf_spatial(&src, &opts).map_err(|e| anyhow::anyhow!("{e}"))?;
                let val = match mode.as_str() {
                    "chunks" => json!({
                        "input": fname,
                        "output_mode": "chunks",
                        "page_count": report.page_count,
                        "body_font_pt": report.body_font_pt,
                        "artifacts_stripped": report.artifacts_stripped,
                        "tables_reconstructed": report.tables_reconstructed,
                        "multi_column_pages": report.multi_column_pages,
                        "needs_vision_ocr_pages": report.needs_vision_ocr_pages,
                        "chunks": report.chunks,
                    }),
                    "json" => serde_json::to_value(&report)?,
                    _ => json!({
                        "input": fname,
                        "output_mode": "markdown",
                        "markdown": report.markdown,
                        "artifacts_stripped": report.artifacts_stripped,
                        "tables_reconstructed": report.tables_reconstructed,
                        "needs_vision_ocr_pages": report.needs_vision_ocr_pages,
                    }),
                };
                if let Some(out_path) = output {
                    let data = if mode == "markdown" {
                        report.markdown.into_bytes()
                    } else {
                        serde_json::to_vec_pretty(&val)?
                    };
                    write_parent_and_file(&out_path, &data)?;
                    print_value(
                        &json!({ "input": fname, "output": out_path.display().to_string(), "output_mode": mode }),
                        json_out,
                    );
                } else if mode == "markdown" && !json_out {
                    println!("{}", report.markdown);
                } else {
                    print_value(&val, true);
                }
            } else {
                let res = convert_bytes_to_markdown(&fname, &src, offset_chars, max_chars)
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                if let Some(out_path) = output {
                    write_parent_and_file(&out_path, res.markdown.as_bytes())?;
                    print_value(
                        &json!({
                            "input": fname,
                            "output": out_path.display().to_string(),
                            "converter": res.converter,
                            "format": res.format,
                            "total_chars": res.total_chars,
                            "returned_chars": res.returned_chars,
                            "truncated": res.truncated,
                            "metadata": res.metadata,
                        }),
                        json_out,
                    );
                } else if json_out {
                    print_value(&serde_json::to_value(&res)?, true);
                } else {
                    println!("{}", res.markdown);
                }
            }
        }
        ZCraftCmd::Dump { input, output } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let bp = dump_document_blueprint(&ext_lower(&input), &src)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let val = serde_json::to_value(&bp)?;
            if let Some(out_path) = output {
                let pretty = serde_json::to_vec_pretty(&val)?;
                write_parent_and_file(&out_path, &pretty)?;
                print_value(
                    &json!({
                        "input": input.display().to_string(),
                        "output": out_path.display().to_string(),
                        "format": bp.format,
                        "node_count": bp.nodes.len(),
                        "schema_valid": bp.schema_report.schema_valid,
                    }),
                    json_out,
                );
            } else {
                print_value(&val, json_out);
            }
        }
        ZCraftCmd::Batch {
            input,
            output,
            ops_json,
            ops_file,
            mode,
            no_verify_schema,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let raw_ops = match (ops_file, ops_json) {
                (Some(p), _) => std::fs::read_to_string(&p)
                    .with_context(|| format!("failed to read `{}`", p.display()))?,
                (None, Some(s)) => s,
                (None, None) => anyhow::bail!("pass either `--ops-json` or `--ops-file`"),
            };
            let ops: Vec<ZCraftBatchOp> =
                serde_json::from_str(&raw_ops).context("invalid batch operations JSON array")?;
            let req = ZCraftBatchRequest {
                mode: BatchMode::parse(Some(&mode)),
                verify_schema: !no_verify_schema,
                ops,
            };
            let (result_bytes, receipt) = execute_zcraft_batch(&ext_lower(&input), &src, &req)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            if receipt.committed {
                write_parent_and_file(&target, &result_bytes)?;
            }
            print_value(
                &json!({
                    "output": target.display().to_string(),
                    "committed": receipt.committed,
                    "rolled_back": receipt.rolled_back,
                    "receipt": receipt,
                }),
                json_out,
            );
        }
        ZCraftCmd::ReadRange { input, range } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let slice =
                read_xlsx_range_bytes(&src, &range).map_err(|e| anyhow::anyhow!("{e}"))?;
            print_value(&serde_json::to_value(&slice)?, json_out);
        }
        ZCraftCmd::TransformXlsx {
            input,
            output,
            sheet,
            target_sheet,
            filters_json,
            sort_json,
            dedup_cols,
            dedup_all,
            limit,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let filters: Vec<XlsxFilterSpec> = match filters_json {
                Some(ref raw) => serde_json::from_str(raw).context("invalid `--filters-json`")?,
                None => Vec::new(),
            };
            let sort_by: Vec<XlsxSortSpec> = match sort_json {
                Some(ref raw) => serde_json::from_str(raw).context("invalid `--sort-json`")?,
                None => Vec::new(),
            };
            let deduplicate_columns = dedup_cols.map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            });
            let req = XlsxTransformRequest {
                sheet,
                target_sheet,
                has_header: true,
                filters,
                sort_by,
                deduplicate_columns,
                deduplicate_all: dedup_all,
                limit,
            };
            let (out_bytes, receipt) =
                transform_xlsx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::PivotXlsx {
            input,
            output,
            sheet,
            target_sheet,
            row_field,
            col_field,
            value_field,
            agg,
            static_values,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = XlsxPivotRequest {
                source_sheet: sheet,
                target_sheet: Some(target_sheet),
                row_field,
                col_field,
                value_field,
                agg,
                live_formulas: !static_values,
            };
            let (out_bytes, receipt) =
                pivot_xlsx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = output.unwrap_or(input);
            write_parent_and_file(&target, &out_bytes)?;
            print_value(
                &json!({ "output": target.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::ReviewDocx {
            input,
            output,
            mode,
            author,
            remove_comments,
        } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let is_list = mode.eq_ignore_ascii_case("list") && !remove_comments;
            let req = DocxReviewRequest {
                mode,
                author,
                remove_comments,
                resolve_comment_ids: Vec::new(),
            };
            let (updated, receipt) =
                review_docx_bytes(&src, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            if is_list {
                print_value(&serde_json::to_value(&receipt)?, json_out);
            } else {
                let target = output.unwrap_or(input);
                write_parent_and_file(&target, &updated)?;
                print_value(
                    &json!({ "output": target.display().to_string(), "receipt": receipt }),
                    json_out,
                );
            }
        }
        ZCraftCmd::MailMerge {
            template,
            output,
            from_csv,
            records_json,
            mode,
            filename_field,
        } => {
            let tpl = std::fs::read(&template)
                .with_context(|| format!("failed to read `{}`", template.display()))?;
            let records = match (from_csv, records_json) {
                (Some(csv_path), _) => {
                    let text = std::fs::read_to_string(&csv_path)
                        .with_context(|| format!("failed to read `{}`", csv_path.display()))?;
                    csv_to_merge_records(&text).map_err(|e| anyhow::anyhow!("{e}"))?
                }
                (None, Some(raw)) => serde_json::from_str(&raw).context("invalid `--records-json`")?,
                (None, None) => anyhow::bail!("pass `--from-csv` or `--records-json`"),
            };
            let req = MailMergeRequest {
                records,
                output_mode: mode,
                filename_field,
                ..Default::default()
            };
            let (out_bytes, receipt) =
                mail_merge_docx_bytes(&tpl, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &out_bytes)?;
            print_value(
                &json!({ "output": output.display().to_string(), "receipt": receipt }),
                json_out,
            );
        }
        ZCraftCmd::Diff { file_a, file_b } => {
            let text_a = read_plain_for_diff(&file_a)?;
            let text_b = read_plain_for_diff(&file_b)?;
            let report = diff_document_texts(&text_a, &text_b);
            print_value(&serde_json::to_value(&report)?, json_out);
        }
        ZCraftCmd::VisualDiff {
            file_a,
            file_b,
            pages,
            dpi,
            threshold,
            output,
        } => {
            let bytes_a = std::fs::read(&file_a)
                .with_context(|| format!("failed to read `{}`", file_a.display()))?;
            let bytes_b = std::fs::read(&file_b)
                .with_context(|| format!("failed to read `{}`", file_b.display()))?;
            let report = visual_diff_documents_bytes(
                &ext_lower(&file_a),
                &bytes_a,
                &ext_lower(&file_b),
                &bytes_b,
                pages.as_deref(),
                Some(dpi),
                threshold,
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?;
            if let (Some(out_path), Some(first)) = (output.as_ref(), report.pages.first()) {
                write_parent_and_file(out_path, &first.heatmap_png)?;
            }
            print_value(
                &json!({
                    "file_a": file_a.display().to_string(),
                    "file_b": file_b.display().to_string(),
                    "heatmap_output": output.map(|p| p.display().to_string()),
                    "report": report,
                }),
                json_out,
            );
        }
        ZCraftCmd::StreamXlsx {
            input,
            sheet,
            offset,
            max_rows,
            filter,
            count_all,
        } => {
            let bytes = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let req = XlsxStreamRequest {
                sheet,
                offset_row: offset,
                max_rows: Some(max_rows),
                filter_contains: filter,
                include_header: true,
                count_all_rows: count_all,
            };
            let chunk = stream_xlsx_rows_bytes(&bytes, &req).map_err(|e| anyhow::anyhow!("{e}"))?;
            print_value(
                &json!({ "input": input.display().to_string(), "chunk": chunk }),
                json_out,
            );
        }
        ZCraftCmd::Mcp { .. } => {
            anyhow::bail!("`zenko zcraft mcp` is dispatched asynchronously from CLI entrypoint");
        }
        ZCraftCmd::Bench => {
            run_zcraft_bench(json_out)?;
        }
    }
    Ok(())
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn read_opt_md(from_md: Option<&Path>, text: Option<String>) -> Result<Option<String>> {
    match (from_md, text) {
        (Some(path), extra) => {
            let body = std::fs::read_to_string(path)
                .with_context(|| format!("failed to read `{}`", path.display()))?;
            Ok(Some(match extra {
                Some(t) if !t.trim().is_empty() => format!("{body}\n\n{t}"),
                _ => body,
            }))
        }
        (None, extra) => Ok(extra),
    }
}

fn read_plain_for_diff(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("failed to read `{}`", path.display()))?;
    match ext_lower(path).as_str() {
        "pdf" => Ok(inspect_pdf_bytes(&bytes, Some(path.display().to_string()))
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .plain_text()),
        "docx" => Ok(inspect_docx_bytes(&bytes, Some(path.display().to_string()))
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .doc
            .plain_text()),
        "xlsx" => Ok(inspect_xlsx_bytes(&bytes, Some(path.display().to_string()))
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .doc
            .plain_text()),
        "pptx" => Ok(inspect_pptx_bytes(&bytes, Some(path.display().to_string()))
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .doc
            .plain_text()),
        _ => Ok(String::from_utf8_lossy(&bytes).into_owned()),
    }
}

fn round2(ms: f64) -> f64 {
    (ms * 100.0).round() / 100.0
}

fn run_zcraft_bench(json_out: bool) -> Result<()> {
    let rows: Vec<Vec<String>> = (1..=40)
        .map(|i| {
            vec![
                format!("ROW-{i:03}"),
                format!("Pure-Rust ZCraft benchmark entry #{i}"),
                format!("{:.2} ms", (i as f64) * 0.35),
            ]
        })
        .collect();
    let pdf_spec = PdfCreateSpec {
        title: Some("Zenko ZCraft Benchmark".into()),
        subtitle: Some("Stage 1 + Stage 2 Pure-Rust Latency Proof".into()),
        author: Some("Zenko".into()),
        subject: Some("Benchmark".into()),
        header_text: Some("Zenko ZCraft".into()),
        theme: Some("vermilion_print".into()),
        page_size: Some("a4".into()),
        margin_pt: None,
        page_numbers: true,
        watermark: Some("BENCH".into()),
        markdown: Some("# Summary\n\nMeasuring krilla PDF, lopdf ops, hayro CPU PNG, and surgical DOCX.".into()),
        blocks: vec![ZCraftBlock::Table {
            caption: Some("40-Row Multi-Page Table".into()),
            headers: vec!["ID".into(), "Item".into(), "Metric".into()],
            rows: rows.clone(),
            alignments: vec![CellAlign::Left, CellAlign::Left, CellAlign::Right],
        }],
        ..Default::default()
    };

    let t0 = Instant::now();
    let (pdf_bytes, create_rcpt) = build_pdf_bytes(&pdf_spec).map_err(|e| anyhow::anyhow!("{e}"))?;
    let create_pdf_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let doc = inspect_pdf_bytes(&pdf_bytes, None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let inspect_pdf_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let pngs = render_pdf_pages_to_png(pdf_bytes.clone(), Some("1"), Some(144.0))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let render_png_ms = t2.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let (merged, merge_rcpt) =
        merge_pdf_bytes(&[&pdf_bytes, &pdf_bytes]).map_err(|e| anyhow::anyhow!("{e}"))?;
    let merge_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let t4 = Instant::now();
    let (_split, _) = split_pdf_bytes(&merged, "1-2").map_err(|e| anyhow::anyhow!("{e}"))?;
    let split_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let pdf_report = validate_pdf_bytes(&pdf_bytes, true).map_err(|e| anyhow::anyhow!("{e}"))?;
    let validate_pdf_ms = t5.elapsed().as_secs_f64() * 1000.0;

    // Stage 2 DOCX benchmarks
    let t6 = Instant::now();
    let (docx_bytes, docx_rcpt) = build_docx_bytes(&DocxCreateSpec {
        title: Some("Contract {{version}}".into()),
        author: Some("Zenko".into()),
        header_text: Some("Zenko Legal".into()),
        theme: Some("vermilion_print".into()),
        page_size: Some("a4".into()),
        page_numbers: true,
        markdown: Some("# Terms\n\nClient {{client}} agrees to net 60 days.".into()),
        blocks: vec![ZCraftBlock::Table {
            caption: None,
            headers: vec!["ID".into(), "Item".into(), "Metric".into()],
            rows,
            alignments: vec![CellAlign::Left, CellAlign::Left, CellAlign::Right],
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let create_docx_ms = t6.elapsed().as_secs_f64() * 1000.0;

    let t7 = Instant::now();
    let (tpl_docx, _) = fill_docx_template_bytes(
        &docx_bytes,
        &json!({ "version": "2.0", "client": "Acme Labs" }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let fill_template_ms = t7.elapsed().as_secs_f64() * 1000.0;

    let t8 = Instant::now();
    let (redlined_docx, rl_rcpt) = redline_docx_bytes(
        &tpl_docx,
        &DocxRedlineRequest {
            selector: None,
            find: Some("net 60 days".into()),
            replace: "net 30 days".into(),
            author: "Zenko Legal".into(),
            timestamp_iso: Some("2026-12-21T12:00:00Z".into()),
            comment: Some("Policy alignment".into()),
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let redline_docx_ms = t8.elapsed().as_secs_f64() * 1000.0;

    let t9 = Instant::now();
    let docx_val = validate_docx_bytes(&redlined_docx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let validate_docx_ms = t9.elapsed().as_secs_f64() * 1000.0;

    let t10 = Instant::now();
    let (_conv_pdf, _) = docx_to_pdf_bytes(&redlined_docx, Some("vermilion_print"), Some("a4"))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let docx_to_pdf_ms = t10.elapsed().as_secs_f64() * 1000.0;

    // Stage 3 XLSX + Formula benchmarks
    let xlsx_rows: Vec<Vec<serde_json::Value>> = (1..=40)
        .map(|i| {
            vec![
                json!(format!("SKU-{i:03}")),
                json!(if i % 2 == 0 { "North" } else { "South" }),
                json!((i as f64) * 125.0),
                json!(0.35 + ((i % 5) as f64) * 0.03),
            ]
        })
        .collect();
    let xlsx_spec = XlsxCreateSpec {
        title: Some("Zenko ZCraft Sheets Benchmark".into()),
        author: Some("Zenko".into()),
        theme: Some("vermilion_print".into()),
        sheets: vec![
            SheetSpec {
                name: "Sales".into(),
                headers: vec!["SKU".into(), "Region".into(), "Revenue".into(), "Margin".into()],
                rows: xlsx_rows,
                column_formats: vec![
                    "general".into(),
                    "general".into(),
                    "currency".into(),
                    "percent".into(),
                ],
                ..Default::default()
            },
            SheetSpec {
                name: "Summary".into(),
                headers: vec!["Metric".into(), "Value".into()],
                rows: vec![
                    vec![json!("Total Revenue"), json!("=SUM(Sales!C2:C41)")],
                    vec![json!("North Revenue"), json!("=SUMIF(Sales!B2:B41, \"North\", Sales!C2:C41)")],
                    vec![json!("Avg Margin"), json!("=AVERAGE(Sales!D2:D41)")],
                    vec![json!("Top Lookup"), json!("=VLOOKUP(\"SKU-040\", Sales!A2:D41, 3, FALSE)")],
                    vec![json!("NPV 8%"), json!("=ROUND(NPV(0.08, 1000, 1500, 2200), 2)")],
                ],
                ..Default::default()
            },
        ],
    };

    let t11 = Instant::now();
    let (xlsx_bytes, xlsx_rcpt) =
        build_xlsx_bytes(&xlsx_spec).map_err(|e| anyhow::anyhow!("{e}"))?;
    let create_xlsx_ms = t11.elapsed().as_secs_f64() * 1000.0;

    let t12 = Instant::now();
    let (edited_xlsx, xlsx_edit_rcpt) = edit_xlsx_bytes(
        &xlsx_bytes,
        &XlsxEditRequest {
            cell_updates: vec![XlsxCellPatch {
                cell: "Sales!C2".into(),
                sheet: None,
                value: json!(9999.0),
            }],
            ..Default::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let edit_xlsx_recalc_ms = t12.elapsed().as_secs_f64() * 1000.0;

    let t13 = Instant::now();
    let mut parsed_wb = parse_xlsx_workbook(&edited_xlsx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let f_report = evaluate_workbook_formulas(&mut parsed_wb, false);
    let formula_check_ms = t13.elapsed().as_secs_f64() * 1000.0;

    let t14 = Instant::now();
    let xlsx_val = validate_xlsx_bytes(&edited_xlsx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let validate_xlsx_ms = t14.elapsed().as_secs_f64() * 1000.0;

    let t15 = Instant::now();
    let csv_str = xlsx_to_csv(&edited_xlsx, Some("Summary")).map_err(|e| anyhow::anyhow!("{e}"))?;
    let xlsx_to_csv_ms = t15.elapsed().as_secs_f64() * 1000.0;

    let t16 = Instant::now();
    let (_xlsx_pdf, xlsx_pdf_rcpt) =
        xlsx_to_pdf_bytes(&edited_xlsx, Some("vermilion_print"), Some("a4_landscape"))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    let xlsx_to_pdf_ms = t16.elapsed().as_secs_f64() * 1000.0;

    // Stage 4 PPTX + Font-Metric Overflow Solver benchmarks
    let pptx_spec = PptxCreateSpec {
        title: Some("Zenko ZCraft Slides Benchmark".into()),
        author: Some("Zenko".into()),
        theme: Some("obsidian_vermilion".into()),
        aspect: Some("16:9".into()),
        slide_numbers: true,
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                kicker: Some("BENCHMARK".into()),
                title: "Deck for {{client}}".into(),
                subtitle: Some("Pure-Rust PresentationML + TrueType Overflow Solver".into()),
                notes: Some("Intro talking points for {{client}}.".into()),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Metrics),
                title: "Key Metrics".into(),
                metrics: vec![
                    SlideMetric { label: "PDF".into(), value: "krilla".into(), delta: Some("Pure Rust".into()) },
                    SlideMetric { label: "PNG".into(), value: "hayro".into(), delta: Some("Zero Poppler".into()) },
                    SlideMetric { label: "Overflow".into(), value: "0 pt".into(), delta: Some("TrueType".into()) },
                ],
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Table),
                title: "Suite Coverage".into(),
                table: Some(SlideTableSpec {
                    headers: vec!["Format".into(), "Create".into(), "Surgical".into()],
                    rows: vec![
                        vec!["DOCX".into(), "Yes".into(), "Tracked Changes".into()],
                        vec!["XLSX".into(), "Yes".into(), "35+ Formulas".into()],
                        vec!["PPTX".into(), "Yes".into(), "SlideMaster Safe".into()],
                    ],
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let t17 = Instant::now();
    let (pptx_bytes, pptx_rcpt) =
        build_pptx_bytes(&pptx_spec).map_err(|e| anyhow::anyhow!("{e}"))?;
    let create_pptx_ms = t17.elapsed().as_secs_f64() * 1000.0;

    let t18 = Instant::now();
    let (tpl_pptx, _) = fill_pptx_template_bytes(&pptx_bytes, &json!({ "client": "Acme Labs" }))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let fill_pptx_template_ms = t18.elapsed().as_secs_f64() * 1000.0;

    let t19 = Instant::now();
    let (edited_pptx, pptx_edit_rcpt) = edit_pptx_bytes(
        &tpl_pptx,
        &PptxEditRequest {
            find: Some("Key Metrics".into()),
            replace: Some("Verified Metrics".into()),
            ..Default::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let edit_pptx_ms = t19.elapsed().as_secs_f64() * 1000.0;

    let t20 = Instant::now();
    let pptx_val = validate_pptx_bytes(&edited_pptx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let validate_pptx_ms = t20.elapsed().as_secs_f64() * 1000.0;

    let t21 = Instant::now();
    let (_pptx_pdf, pptx_pdf_rcpt) = pptx_to_pdf_bytes(&edited_pptx, Some("obsidian_vermilion"))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let pptx_to_pdf_ms = t21.elapsed().as_secs_f64() * 1000.0;

    // Stage 5 Recursive Archive Digest + Unified Closed-Loop QA Gate benchmarks
    let mut bundle = OoxmlArchive::new();
    bundle.write_entry("report.pdf", &pdf_bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    bundle.write_entry("contract.docx", &redlined_docx).map_err(|e| anyhow::anyhow!("{e}"))?;
    bundle.write_entry("model.xlsx", &edited_xlsx).map_err(|e| anyhow::anyhow!("{e}"))?;
    bundle.write_entry("deck.pptx", &edited_pptx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let bundle_bytes = bundle.to_bytes().map_err(|e| anyhow::anyhow!("{e}"))?;

    let t22 = Instant::now();
    let archive_digest = digest_zip_archive_bytes(&bundle_bytes, Some(3))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let digest_archive_ms = t22.elapsed().as_secs_f64() * 1000.0;

    let t23 = Instant::now();
    let qa_pdf = run_zcraft_qa_gate("pdf", &pdf_bytes, true, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let qa_docx = run_zcraft_qa_gate("docx", &redlined_docx, false, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let qa_xlsx = run_zcraft_qa_gate("xlsx", &edited_xlsx, false, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let qa_pptx = run_zcraft_qa_gate("pptx", &edited_pptx, false, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let qa_gate_all4_ms = t23.elapsed().as_secs_f64() * 1000.0;

    // Upgrade A: Portable JSON Blueprint `dump` + Atomic Multi-Op `batch` benchmarks
    let t24 = Instant::now();
    let docx_bp = dump_document_blueprint("docx", &redlined_docx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let xlsx_bp = dump_document_blueprint("xlsx", &edited_xlsx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let pptx_bp = dump_document_blueprint("pptx", &edited_pptx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let dump_all3_ms = t24.elapsed().as_secs_f64() * 1000.0;

    let t25 = Instant::now();
    let (_batched_docx, batch_rcpt) = execute_zcraft_batch(
        "docx",
        &docx_bytes,
        &ZCraftBatchRequest {
            mode: BatchMode::Atomic,
            verify_schema: true,
            ops: vec![
                ZCraftBatchOp::FillTemplate {
                    variables: json!({ "version": "2.1", "client": "Acme Labs" }),
                },
                ZCraftBatchOp::EditDocx(DocxEditRequest {
                    append_paragraph: Some("Atomic batch verified.".into()),
                    ..Default::default()
                }),
            ],
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let atomic_batch_docx_ms = t25.elapsed().as_secs_f64() * 1000.0;

    // Upgrade B: Native DrawingML Charts + Excel Data Validations + PPTX Morph Transition benchmarks
    let bench_chart = ChartSpec {
        kind: ChartKind::Column,
        title: Some("Quarterly ARR".into()),
        categories: vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
        series: vec![
            ChartSeries { name: "Actual".into(), values: vec![120.0, 165.0, 210.0, 290.0] },
            ChartSeries { name: "Plan".into(), values: vec![110.0, 150.0, 200.0, 260.0] },
        ],
        show_legend: true,
        show_values: true,
        ..Default::default()
    };
    let t26 = Instant::now();
    let (charted_xlsx, charted_xlsx_rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
        title: Some("Charted Forecast".into()),
        theme: Some("vermilion_print".into()),
        sheets: vec![SheetSpec {
            name: "Forecast".into(),
            headers: vec!["Quarter".into(), "ARR".into(), "Stage".into()],
            rows: vec![
                vec![json!("Q1"), json!(120), json!("Closed")],
                vec![json!("Q2"), json!(165), json!("Closed")],
            ],
            data_validations: vec![DataValidationSpec {
                range: "C2:C10".into(),
                options: vec!["Open".into(), "Closed".into()],
                allow_blank: false,
            }],
            charts: vec![bench_chart.clone()],
            ..Default::default()
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let charted_xlsx_ms = t26.elapsed().as_secs_f64() * 1000.0;

    let t27 = Instant::now();
    let (charted_pptx, charted_pptx_rcpt) = build_pptx_bytes(&PptxCreateSpec {
        title: Some("Charted Deck".into()),
        theme: Some("obsidian_vermilion".into()),
        default_transition: Some(SlideTransitionKind::Morph),
        slides: vec![SlideSpec {
            layout: Some(SlideLayoutKind::Chart),
            title: "ARR Trajectory".into(),
            chart: Some(bench_chart),
            bullets: vec!["+42% YoY growth.".into()],
            ..Default::default()
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let charted_pptx_ms = t27.elapsed().as_secs_f64() * 1000.0;
    let charted_xlsx_valid = validate_xlsx_bytes(&charted_xlsx).map_err(|e| anyhow::anyhow!("{e}"))?.valid;
    let charted_pptx_valid = validate_pptx_bytes(&charted_pptx).map_err(|e| anyhow::anyhow!("{e}"))?.valid;

    // Upgrade C: Pure-Rust Zero-Regex SVG -> Native Editable DrawingML Compiler benchmark
    let bench_svg = r##"<svg viewBox="0 0 700 280"><rect x="20" y="70" width="160" height="80" rx="10" fill="theme:surface" stroke="theme:accent" stroke-width="2"/><text x="100" y="116" font-size="14" font-weight="bold" text-anchor="middle" fill="theme:ink">Prompt</text><line x1="180" y1="110" x2="280" y2="110" stroke="theme:accent" stroke-width="2" data-arrow="true"/><circle cx="340" cy="110" r="48" fill="theme:accent"/><text x="340" y="115" font-size="13" font-weight="bold" text-anchor="middle" fill="white">ZCraft</text><line x1="388" y1="110" x2="480" y2="110" stroke="theme:accent" stroke-width="2" data-arrow="true"/><polygon points="480,110 560,65 640,110 560,155" fill="theme:surface" stroke="theme:border" stroke-width="2"/></svg>"##;
    let t28 = Instant::now();
    let (svg_pptx, svg_pptx_rcpt) = build_pptx_bytes(&PptxCreateSpec {
        title: Some("SVG Native Vectors".into()),
        theme: Some("obsidian_vermilion".into()),
        slides: vec![SlideSpec {
            layout: Some(SlideLayoutKind::SvgCanvas),
            title: "Editable DrawingML Vector Diagram".into(),
            svg: Some(bench_svg.into()),
            ..Default::default()
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let svg_to_pptx_ms = t28.elapsed().as_secs_f64() * 1000.0;
    let svg_pptx_valid = validate_pptx_bytes(&svg_pptx).map_err(|e| anyhow::anyhow!("{e}"))?.valid;

    // Upgrade D: Unified pure-Rust `to_markdown` ingestion hub benchmark (HTML + IPYNB + EML + PNG meta)
    let sample_html = br#"<html><head><title>Bench</title><script>x=1</script></head><body><h1>Report</h1><table><tr><th>K</th><th>V</th></tr><tr><td>Rust</td><td>Fast</td></tr></table></body></html>"#;
    let sample_ipynb = br##"{"metadata":{"kernelspec":{"language":"python"}},"cells":[{"cell_type":"markdown","source":["# NB"]},{"cell_type":"code","source":["print(42)"],"outputs":[{"text":["42\n"]}]}]}"##;
    let sample_eml = b"From: dev@zenko.dev\r\nSubject: Bench\r\nContent-Type: text/plain\r\n\r\nReady to ship.\r\n";
    let t29 = Instant::now();
    let ing_html = convert_bytes_to_markdown("bench.html", sample_html, 0, None)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let ing_ipynb = convert_bytes_to_markdown("bench.ipynb", sample_ipynb, 0, None)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let ing_eml = convert_bytes_to_markdown("bench.eml", sample_eml, 0, None)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let ing_png = pngs
        .first()
        .map(|p| convert_bytes_to_markdown("page1.png", &p.png_bytes, 0, None))
        .transpose()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let ingest_multi_ms = t29.elapsed().as_secs_f64() * 1000.0;

    // Wave 1: Marker-inspired pure-Rust Spatial PDF Layout, XY-Cut, Artifact Stripping & RAG Chunking benchmark
    let t30 = Instant::now();
    let spatial_pdf = extract_pdf_spatial(&pdf_bytes, &PdfSpatialOptions::default())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let spatial_pdf_ms = t30.elapsed().as_secs_f64() * 1000.0;

    // Wave 2: APITemplate-inspired Publication PDF (inline rich text, clickable URI links, 2-pass TOC, bookmarks, cover page, data templates)
    let t31 = Instant::now();
    let (_pub_pdf, pub_rcpt) = build_pdf_bytes(&PdfCreateSpec {
        title: Some("{{client}} Publication Report".into()),
        subtitle: Some("Wave 2 Pure-Rust Inline Rich Text + 2-Pass TOC + Bookmarks".into()),
        author: Some("Zenko".into()),
        footer_text: Some("{{client}} · Page {{page}} / {{total}}".into()),
        theme: Some("vermilion_print".into()),
        page_size: Some("a4".into()),
        orientation: Some("landscape".into()),
        toc: true,
        cover_page: true,
        variables: Some(json!({ "client": "Zenko Labs" })),
        markdown: Some("# Overview\n\nCompiled with **krilla**, *TrueType*, and `zcraft` ([Docs](https://zenko.dev))[^1].\n\n## Status\n\n- [x] Inline rich text\n- [x] 2-pass TOC & PDF Outline\n- [ ] Wave 3 PDF toolkit\n\n[^1]: Zero Chromium.".into()),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let wave2_pub_pdf_ms = t31.elapsed().as_secs_f64() * 1000.0;

    // Wave 3: OpenPDF-inspired Pure-Rust PDF Toolkit benchmark (organize + Bates stamp + sanitize + compress + images_to_pdf)
    let t32 = Instant::now();
    let mut bench_rots = BTreeMap::new();
    bench_rots.insert(1u32, 90i64);
    let (org_pdf, org_rcpt) = organize_pdf_bytes(&merged, Some(&[2, 1]), &bench_rots, &[])
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (bates_pdf, bates_rcpt) = stamp_pdf_bytes(
        &org_pdf,
        &PdfStampRequest {
            bates_prefix: Some("EXH-".into()),
            bates_start: 1,
            bates_digits: 4,
            page_numbers: true,
            ..Default::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (san_pdf, san_rcpt) =
        sanitize_pdf_bytes(&bates_pdf).map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_comp_pdf, comp_rcpt) =
        compress_pdf_bytes(&san_pdf, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_img_pdf, img_pdf_rcpt) = if let Some(first_png) = pngs.first() {
        images_to_pdf_bytes(
            &[ImagePageInput {
                bytes: first_png.png_bytes.clone(),
                ext: "png".into(),
                caption: Some("Bench Page 1".into()),
            }],
            Some("a4"),
            true,
            None,
        )
        .map_err(|e| anyhow::anyhow!("{e}"))?
    } else {
        (
            Vec::new(),
            zenko_zcraft::PdfImagesReceipt {
                pages: 0,
                images_embedded: 0,
                page_size: "a4".into(),
                fit_to_page: true,
                bytes: 0,
            },
        )
    };
    let wave3_toolkit_ms = t32.elapsed().as_secs_f64() * 1000.0;

    // Wave 4: pdfcraft-inspired PDF Workbench benchmark (annotate + form authoring + bookmarks + page labels + AES-256 protect/unlock + Arlington audit)
    let t33 = Instant::now();
    let (w4_ann, w4_ann_rcpt) = annotate_pdf_bytes(
        &pdf_bytes,
        &[PdfAnnotationSpec {
            kind: PdfAnnotationKind::Note,
            page: Some(1),
            find_text: None,
            rect: Some([480.0, 60.0, 24.0, 24.0]),
            contents: Some("Reviewed".into()),
            author: Some("Zenko".into()),
            color: None,
        }],
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w4_form, w4_form_rcpt) = add_pdf_form_fields_bytes(
        &w4_ann,
        &[PdfFormFieldSpec {
            name: "approver".into(),
            kind: PdfFormFieldKind::Text,
            page: 1,
            rect: [54.0, 720.0, 180.0, 20.0],
            default_value: None,
            options: vec![],
            required: true,
            readonly: false,
        }],
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w4_bm, w4_bm_rcpt) = set_pdf_bookmarks_bytes(
        &w4_form,
        &[
            PdfBookmarkSpec { title: "Summary".into(), page: 1, level: 1 },
            PdfBookmarkSpec { title: "Table".into(), page: 2, level: 1 },
        ],
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w4_lbl, _) = set_pdf_page_labels_bytes(
        &w4_bm,
        &[PdfPageLabelRange {
            start_page: 1,
            style: PdfPageLabelStyle::Decimal,
            prefix: Some("R-".into()),
            start_at: 1,
        }],
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let w4_val = validate_pdf_bytes(&w4_lbl, false).map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w4_enc, _) = protect_pdf_bytes(
        &w4_lbl,
        &PdfProtectRequest {
            user_password: "bench".into(),
            owner_password: "owner".into(),
            allow_print: true,
            allow_copy: true,
            allow_modify: false,
            allow_annotate: true,
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_w4_dec, w4_dec_rcpt) =
        unlock_pdf_bytes(&w4_enc, "bench").map_err(|e| anyhow::anyhow!("{e}"))?;
    let wave4_workbench_ms = t33.elapsed().as_secs_f64() * 1000.0;

    // Wave 5 (`gridcraft`-inspired): 90+ formulas + numfmt + transform + live SUMIFS pivot + ODS ingest
    let t34 = Instant::now();
    let (w5_base, w5_base_rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
        title: Some("Wave 5 Sales".into()),
        sheets: vec![SheetSpec {
            name: "Sales".into(),
            headers: vec!["Region".into(), "Quarter".into(), "Revenue".into()],
            column_formats: vec!["general".into(), "general".into(), "currency".into()],
            rows: vec![
                vec![json!("North"), json!("Q1"), json!(1200)],
                vec![json!("North"), json!("Q2"), json!(1800)],
                vec![json!("South"), json!("Q1"), json!(950)],
                vec![json!("South"), json!("Q2"), json!(2400)],
                vec![json!("North"), json!("Q1"), json!(1200)],
            ],
            ..Default::default()
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w5_tx, w5_tx_rcpt) = transform_xlsx_bytes(
        &w5_base,
        &XlsxTransformRequest {
            sheet: Some("Sales".into()),
            target_sheet: Some("Clean".into()),
            has_header: true,
            filters: vec![XlsxFilterSpec {
                column: "Revenue".into(),
                op: "gte".into(),
                value: Some(json!(950)),
            }],
            sort_by: vec![XlsxSortSpec {
                column: "Revenue".into(),
                descending: true,
            }],
            deduplicate_columns: None,
            deduplicate_all: true,
            limit: None,
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w5_piv, w5_piv_rcpt) = pivot_xlsx_bytes(
        &w5_tx,
        &XlsxPivotRequest {
            source_sheet: Some("Clean".into()),
            target_sheet: Some("Pivot".into()),
            row_field: "Region".into(),
            col_field: Some("Quarter".into()),
            value_field: "Revenue".into(),
            agg: "sum".into(),
            live_formulas: true,
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let w5_slice =
        read_xlsx_range_bytes(&w5_piv, "Clean!A1:C3").map_err(|e| anyhow::anyhow!("{e}"))?;
    let wave5_excel_ms = t34.elapsed().as_secs_f64() * 1000.0;

    // Wave 6 (`wordcraft`-inspired): rich inline DOCX + TOC + footnotes + review accept/reject + bulk mail merge
    let t35 = Instant::now();
    let (w6_rich, w6_rich_rcpt) = build_docx_bytes(&DocxCreateSpec {
        title: Some("Wave 6 MSA".into()),
        toc: true,
        markdown: Some(
            "# Terms\n\nSee [Zenko](https://zenko.dev) for **Net 30** terms[^1].\n\n[^1]: Approved.\n"
                .into(),
        ),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w6_rl, _) = redline_docx_bytes(
        &w6_rich,
        &DocxRedlineRequest {
            selector: None,
            find: Some("Net 30".into()),
            replace: "Net 45".into(),
            author: "Legal".into(),
            timestamp_iso: Some("2026-12-21T00:00:00Z".into()),
            comment: Some("Approved".into()),
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_w6_fin, w6_rev_rcpt) = review_docx_bytes(
        &w6_rl,
        &DocxReviewRequest {
            mode: "accept_all".into(),
            remove_comments: true,
            ..Default::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w6_tpl, _) = build_docx_bytes(&DocxCreateSpec {
        markdown: Some("Hello {{name}}, welcome to {{org}}.".into()),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_w6_mm, w6_mm_rcpt) = mail_merge_docx_bytes(
        &w6_tpl,
        &MailMergeRequest {
            records: vec![
                json!({"name": "Ada", "org": "Zenko"}),
                json!({"name": "Grace", "org": "Zenko"}),
            ],
            output_mode: "zip_docx".into(),
            filename_field: Some("name".into()),
            ..Default::default()
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let wave6_word_ms = t35.elapsed().as_secs_f64() * 1000.0;

    // Wave 7 (`deckcraft`-inspired): rich inline slide runs + <p:timing> animations + organize_pptx + notes/handouts PDF
    let t36 = Instant::now();
    let (w7_deck, w7_build_rcpt) = build_pptx_bytes(&PptxCreateSpec {
        title: Some("Wave 7 Bench Deck".into()),
        default_animation: Some(SlideAnimationKind::Fade),
        slides: vec![
            SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                title: "Wave 7 Deck".into(),
                subtitle: Some("Pure Rust **DeckCraft**".into()),
                notes: Some("Intro notes.".into()),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                title: "Highlights".into(),
                bullets: vec!["**Inline** runs".into(), "`<p:timing>` builds".into()],
                animation: Some(SlideAnimationKind::FlyIn),
                animate_by_paragraph: true,
                notes: Some("Slide 2 notes.".into()),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Section),
                title: "Temp Slide".into(),
                ..Default::default()
            },
            SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                title: "Closing".into(),
                bullets: vec!["Done".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (w7_org, w7_org_rcpt) = organize_pptx_bytes(
        &w7_deck,
        &PptxOrganizeRequest {
            slide_order: Some(vec![4, 1, 2]),
            duplicate_slides: vec![2],
            delete_slides: vec![3],
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_, w7_notes_rcpt) =
        pptx_to_pdf_with_mode(&w7_org, Some("vermilion_print"), PptxPdfExportMode::NotesPages)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_, w7_handouts_rcpt) =
        pptx_to_pdf_with_mode(&w7_org, Some("vermilion_print"), PptxPdfExportMode::Handouts4)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    let wave7_slides_ms = t36.elapsed().as_secs_f64() * 1000.0;

    // Native raster image embedding in DOCX + PPTX + PPTX->PDF render
    let t37 = Instant::now();
    let bench_img_path = std::env::temp_dir().join(format!(
        "zenko_zcraft_bench_img_{}.png",
        std::process::id()
    ));
    let (media_docx_imgs, media_pptx_imgs, media_pdf_pages) = if let Some(first_png) = pngs.first()
        && std::fs::write(&bench_img_path, &first_png.png_bytes).is_ok()
    {
        let p_str = bench_img_path.display().to_string();
        let (_, m_docx_rcpt) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Media Bench DOCX".into()),
            markdown: Some(format!("# Embedded Visual\n\n![Bench Chart]({p_str})")),
            ..Default::default()
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        let (m_pptx, m_pptx_rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Media Bench PPTX".into()),
            slides: vec![SlideSpec {
                title: "Embedded Slide Visual".into(),
                image: Some(p_str),
                image_caption: Some("Pure-Rust Raster Embed".into()),
                bullets: vec!["Native <p:pic>".into(), "Rendered via krilla".into()],
                ..Default::default()
            }],
            ..Default::default()
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
        let (_, m_pdf_rcpt) = pptx_to_pdf_bytes(&m_pptx, Some("vermilion_print"))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let _ = std::fs::remove_file(&bench_img_path);
        (
            m_docx_rcpt.images_embedded,
            m_pptx_rcpt.images_embedded,
            m_pdf_rcpt.pages,
        )
    } else {
        (0, 0, 0)
    };
    let media_embed_ms = t37.elapsed().as_secs_f64() * 1000.0;

    // Track 2: Tagged PDF/A-2b+UA-1, QR codes, flex Card/Columns layout, Visual Diff & PPTX Template Cloning
    let t38 = Instant::now();
    let (t2_pdf_a, t2_pdf_rcpt) = build_pdf_bytes(&PdfCreateSpec {
        title: Some("Track 2 Accessible Invoice".into()),
        author: Some("Zenko".into()),
        conformance: Some("pdf_a2b_ua1".into()),
        blocks: vec![
            ZCraftBlock::Columns {
                columns: vec![
                    vec![ZCraftBlock::Card {
                        title: Some("Bill To".into()),
                        subtitle: Some("Acme Corp".into()),
                        accent_bar: true,
                        blocks: vec![ZCraftBlock::Paragraph {
                            text: "Invoice #2026-042 · Net 30".into(),
                            bold: false,
                            italic: false,
                            muted: false,
                        }],
                    }],
                    vec![ZCraftBlock::QrCode {
                        data: "https://zenko.dev/pay/2026-042".into(),
                        label: Some("Scan to Pay".into()),
                        size_pt: Some(82.0),
                    }],
                ],
                ratios: vec![1.6, 1.0],
                gap_pt: Some(16.0),
            },
        ],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (t2_pdf_b, _) = build_pdf_bytes(&PdfCreateSpec {
        title: Some("Track 2 Accessible Invoice (Revised)".into()),
        author: Some("Zenko".into()),
        conformance: Some("pdf_ua1".into()),
        blocks: vec![ZCraftBlock::Paragraph {
            text: "Revised total: $12,400".into(),
            bold: true,
            italic: false,
            muted: false,
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let t2_vdiff = visual_diff_pdf_bytes(t2_pdf_a, t2_pdf_b, Some("1"), Some(96.0), 8)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_, t2_tpl_pptx_rcpt) = build_pptx_bytes(&PptxCreateSpec {
        title: Some("Cloned Brand Deck".into()),
        slides: vec![SlideSpec {
            layout: Some(SlideLayoutKind::Title),
            title: "Brand Inherited".into(),
            subtitle: Some("Zero-loss SlideMaster & Theme cloning".into()),
            ..Default::default()
        }],
        template_pptx: Some(w7_deck.clone()),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let track2_ms = t38.elapsed().as_secs_f64() * 1000.0;

    // Track 3: Pure-Rust LaTeX<->OMML Math, Smart PPTX Diagrams & Streaming 5k-Row Excel Reader
    let t39 = Instant::now();
    let math_doc_md = "# Track 3 Math\n\nInline $E = mc^{2}$ and display:\n\n$$\nx = \\frac{-b \\pm \\sqrt{b^{2} - 4ac}}{2a}\n$$\n";
    let (t3_math_docx, _) = build_docx_bytes(&DocxCreateSpec {
        title: Some("Math Benchmark".into()),
        markdown: Some(math_doc_md.into()),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let t3_math_rt = docx_to_markdown(&t3_math_docx).map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_, t3_math_pdf_rcpt) = build_pdf_bytes(&PdfCreateSpec {
        title: Some("Math Benchmark PDF".into()),
        markdown: Some(math_doc_md.into()),
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (_, t3_diag_rcpt) = build_pptx_bytes(&PptxCreateSpec {
        title: Some("Smart Diagrams Bench".into()),
        slides: vec![
            SlideSpec {
                title: "Timeline".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Timeline,
                    items: vec![
                        SlideDiagramItem { title: "Step 1".into(), metric: Some("Q1".into()), detail: Some("Core".into()) },
                        SlideDiagramItem { title: "Step 2".into(), metric: Some("Q2".into()), detail: Some("Visual".into()) },
                        SlideDiagramItem { title: "Step 3".into(), metric: Some("Q3".into()), detail: Some("MCP".into()) },
                    ],
                }),
                ..Default::default()
            },
            SlideSpec {
                title: "Funnel".into(),
                diagram: Some(SlideDiagramSpec {
                    kind: SlideDiagramKind::Funnel,
                    items: vec![
                        SlideDiagramItem { title: "Leads".into(), metric: Some("10k".into()), detail: None },
                        SlideDiagramItem { title: "Trials".into(), metric: Some("2.4k".into()), detail: None },
                        SlideDiagramItem { title: "Paid".into(), metric: Some("420".into()), detail: None },
                    ],
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let big_rows: Vec<Vec<serde_json::Value>> = (1..=5_000u32)
        .map(|i| vec![json!(format!("ID-{i:05}")), json!(i % 7), json!(f64::from(i) * 1.25)])
        .collect();
    let (t3_big_xlsx, _) = build_xlsx_bytes(&XlsxCreateSpec {
        title: Some("5k Stream Bench".into()),
        sheets: vec![SheetSpec {
            name: "Stream".into(),
            headers: vec!["ID".into(), "Bucket".into(), "Value".into()],
            rows: big_rows,
            ..Default::default()
        }],
        ..Default::default()
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let t3_stream = stream_xlsx_rows_bytes(
        &t3_big_xlsx,
        &XlsxStreamRequest {
            sheet: Some("Stream".into()),
            offset_row: 100,
            max_rows: Some(50),
            filter_contains: None,
            include_header: true,
            count_all_rows: false,
        },
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    let track3_ms = t39.elapsed().as_secs_f64() * 1000.0;

    let mut timings = serde_json::Map::new();
    for (k, v) in [
        ("create_pdf", create_pdf_ms),
        ("inspect_pdf", inspect_pdf_ms),
        ("render_png_144dpi", render_png_ms),
        ("merge_2x", merge_ms),
        ("split_1_2", split_ms),
        ("validate_pdf_a", validate_pdf_ms),
        ("create_docx", create_docx_ms),
        ("fill_docx_template", fill_template_ms),
        ("redline_docx", redline_docx_ms),
        ("validate_docx", validate_docx_ms),
        ("docx_to_pdf", docx_to_pdf_ms),
        ("create_xlsx", create_xlsx_ms),
        ("edit_xlsx_recalc", edit_xlsx_recalc_ms),
        ("formula_check", formula_check_ms),
        ("validate_xlsx", validate_xlsx_ms),
        ("xlsx_to_csv", xlsx_to_csv_ms),
        ("xlsx_to_pdf", xlsx_to_pdf_ms),
        ("create_pptx", create_pptx_ms),
        ("fill_pptx_template", fill_pptx_template_ms),
        ("edit_pptx", edit_pptx_ms),
        ("validate_pptx", validate_pptx_ms),
        ("pptx_to_pdf", pptx_to_pdf_ms),
        ("digest_archive_4docs", digest_archive_ms),
        ("qa_gate_all4", qa_gate_all4_ms),
        ("dump_all3_blueprints", dump_all3_ms),
        ("atomic_batch_docx", atomic_batch_docx_ms),
        ("charted_xlsx_with_dv", charted_xlsx_ms),
        ("charted_pptx_with_morph", charted_pptx_ms),
        ("svg_to_native_pptx", svg_to_pptx_ms),
        ("ingest_4formats_to_md", ingest_multi_ms),
        ("spatial_pdf_xycut_rag", spatial_pdf_ms),
        ("wave2_publication_pdf", wave2_pub_pdf_ms),
        ("wave3_openpdf_toolkit", wave3_toolkit_ms),
        ("wave4_pdfcraft_workbench", wave4_workbench_ms),
        ("wave5_gridcraft_excel", wave5_excel_ms),
        ("wave6_wordcraft_word", wave6_word_ms),
        ("wave7_deckcraft_slides", wave7_slides_ms),
        ("media_embed_docx_pptx", media_embed_ms),
        ("track2_tagged_vdiff_qr_tpl", track2_ms),
        ("track3_math_diagrams_stream", track3_ms),
    ] {
        timings.insert(k.to_string(), json!(round2(v)));
    }

    let mut summary = serde_json::Map::new();
    summary.insert(
        "pdf".into(),
        json!({
            "pages_created": create_rcpt.pages,
            "pdf_bytes": create_rcpt.bytes,
            "inspected_pages": doc.metadata.page_count,
            "preview_png_bytes": pngs.first().map_or(0, |p| p.byte_len),
            "merged_pages": merge_rcpt.total_pages,
            "pdf_a_valid": pdf_report.valid,
        }),
    );
    summary.insert(
        "docx".into(),
        json!({
            "docx_bytes": docx_rcpt.bytes,
            "redlined_paragraphs": rl_rcpt.paragraphs_redlined,
            "tracked_insertions": docx_val.tracked_insertions,
            "tracked_deletions": docx_val.tracked_deletions,
            "comments": docx_val.comment_count,
            "valid": docx_val.valid,
        }),
    );
    summary.insert(
        "xlsx".into(),
        json!({
            "xlsx_bytes": xlsx_rcpt.bytes,
            "sheets": xlsx_rcpt.sheet_count,
            "formulas": f_report.formula_count,
            "zero_formula_errors": f_report.zero_errors,
            "untouched_parts_preserved": xlsx_edit_rcpt.untouched_parts_preserved,
            "csv_bytes": csv_str.len(),
            "pdf_pages": xlsx_pdf_rcpt.pages,
            "valid": xlsx_val.valid,
        }),
    );
    summary.insert(
        "pptx".into(),
        json!({
            "pptx_bytes": pptx_rcpt.bytes,
            "slides": pptx_rcpt.slide_count,
            "zero_overflows": pptx_val.layout_audit.zero_overflows,
            "zero_overlaps": pptx_val.layout_audit.zero_overlaps,
            "untouched_parts_preserved": pptx_edit_rcpt.untouched_parts_preserved,
            "pdf_pages": pptx_pdf_rcpt.pages,
            "valid": pptx_val.valid,
        }),
    );
    summary.insert(
        "stage5".into(),
        json!({
            "archive_files_digested": archive_digest.total_files,
            "qa_scores": {
                "pdf": qa_pdf.score_0_100,
                "docx": qa_docx.score_0_100,
                "xlsx": qa_xlsx.score_0_100,
                "pptx": qa_pptx.score_0_100,
            },
            "all_qa_passed": qa_pdf.passed && qa_docx.passed && qa_xlsx.passed && qa_pptx.passed,
        }),
    );
    summary.insert(
        "upgrade_a".into(),
        json!({
            "blueprint_nodes": {
                "docx": docx_bp.nodes.len(),
                "xlsx": xlsx_bp.nodes.len(),
                "pptx": pptx_bp.nodes.len(),
            },
            "all_schemas_valid": docx_bp.schema_report.schema_valid
                && xlsx_bp.schema_report.schema_valid
                && pptx_bp.schema_report.schema_valid,
            "atomic_batch_committed": batch_rcpt.committed,
            "atomic_batch_qa_score": batch_rcpt.qa_score_0_100,
        }),
    );
    summary.insert(
        "upgrade_b".into(),
        json!({
            "xlsx_charts": charted_xlsx_rcpt.chart_count,
            "xlsx_validations": charted_xlsx_rcpt.validation_count,
            "xlsx_valid": charted_xlsx_valid,
            "pptx_charts": charted_pptx_rcpt.chart_count,
            "pptx_valid": charted_pptx_valid,
        }),
    );
    summary.insert(
        "upgrade_c".into(),
        json!({
            "svg_elements_compiled": svg_pptx_rcpt.svg_elements_compiled,
            "svg_pptx_valid": svg_pptx_valid,
        }),
    );
    summary.insert(
        "upgrade_d".into(),
        json!({
            "converters_verified": [
                ing_html.converter,
                ing_ipynb.converter,
                ing_eml.converter,
                ing_png.as_ref().map_or("none", |p| p.converter.as_str()),
            ],
            "png_width_px": ing_png.as_ref().and_then(|p| p.metadata.get("width_px")).cloned(),
        }),
    );
    summary.insert(
        "wave1_spatial_pdf".into(),
        json!({
            "pages": spatial_pdf.page_count,
            "body_font_pt": spatial_pdf.body_font_pt,
            "artifacts_stripped": spatial_pdf.artifacts_stripped,
            "tables_reconstructed": spatial_pdf.tables_reconstructed,
            "rag_chunks": spatial_pdf.chunks.len(),
            "needs_vision_ocr_pages": spatial_pdf.needs_vision_ocr_pages,
        }),
    );
    summary.insert(
        "wave2_publication_pdf".into(),
        json!({
            "pages": pub_rcpt.pages,
            "bytes": pub_rcpt.bytes,
            "bookmarks_count": pub_rcpt.bookmarks_count,
            "toc_entries": pub_rcpt.toc_entries,
            "links_count": pub_rcpt.links_count,
        }),
    );
    summary.insert(
        "wave3_openpdf_toolkit".into(),
        json!({
            "organized_pages": org_rcpt.output_pages,
            "rotated_pages": org_rcpt.rotated_pages,
            "bates_range": bates_rcpt.bates_range,
            "sanitized_info_keys": san_rcpt.info_keys_removed,
            "compressed_after_bytes": comp_rcpt.after_bytes,
            "images_to_pdf_pages": img_pdf_rcpt.pages,
        }),
    );
    summary.insert(
        "wave4_pdfcraft_workbench".into(),
        json!({
            "annotations_added": w4_ann_rcpt.annotations_added,
            "form_fields_authored": w4_form_rcpt.fields_added,
            "bookmarks_written": w4_bm_rcpt.bookmarks_written,
            "arlington_passed": w4_val.arlington_checks_passed,
            "aes256_roundtrip_pages": w4_dec_rcpt.pages,
        }),
    );
    summary.insert(
        "wave5_gridcraft_excel".into(),
        json!({
            "base_sheets": w5_base_rcpt.sheet_count,
            "duplicates_removed": w5_tx_rcpt.duplicates_removed,
            "pivot_row_groups": w5_piv_rcpt.row_groups,
            "pivot_col_groups": w5_piv_rcpt.col_groups,
            "pivot_grand_total": w5_piv_rcpt.grand_total,
            "pivot_zero_formula_errors": w5_piv_rcpt.formula_report.zero_errors,
            "numfmt_sample": w5_slice.rows.get(1).and_then(|r| r.get(2)).cloned(),
        }),
    );
    summary.insert(
        "wave6_wordcraft_word".into(),
        json!({
            "rich_has_toc": w6_rich_rcpt.has_toc,
            "rich_hyperlinks": w6_rich_rcpt.hyperlinks_count,
            "rich_footnotes": w6_rich_rcpt.footnotes_count,
            "review_remaining_insertions": w6_rev_rcpt.remaining_insertions,
            "review_comments_removed": w6_rev_rcpt.comments_removed,
            "mail_merge_files": w6_mm_rcpt.files_generated,
        }),
    );
    summary.insert(
        "wave7_deckcraft_slides".into(),
        json!({
            "animations_count": w7_build_rcpt.animations_count,
            "organized_slides": w7_org_rcpt.output_slides,
            "slides_duplicated": w7_org_rcpt.slides_duplicated,
            "slides_deleted": w7_org_rcpt.slides_deleted,
            "notes_pdf_pages": w7_notes_rcpt.pages,
            "handouts_4up_pages": w7_handouts_rcpt.pages,
        }),
    );
    summary.insert(
        "media_embed".into(),
        json!({
            "docx_images_embedded": media_docx_imgs,
            "pptx_images_embedded": media_pptx_imgs,
            "pptx_with_images_pdf_pages": media_pdf_pages,
        }),
    );
    summary.insert(
        "track2_features".into(),
        json!({
            "tagged_pdf_conformance": t2_pdf_rcpt.conformance,
            "tagged_pdf_enabled": t2_pdf_rcpt.tagged,
            "visual_diff_similarity_pct": t2_vdiff.overall_similarity_pct,
            "visual_diff_bboxes": t2_vdiff.pages.first().map_or(0, |p| p.diff_bboxes.len()),
            "cloned_pptx_template": t2_tpl_pptx_rcpt.cloned_template,
        }),
    );
    summary.insert(
        "track3_features".into(),
        json!({
            "omml_latex_roundtrip_ok": t3_math_rt.contains(r"\frac{"),
            "math_pdf_pages": t3_math_pdf_rcpt.pages,
            "smart_diagrams_zero_overflows": t3_diag_rcpt.layout_audit.zero_overflows,
            "smart_diagrams_zero_overlaps": t3_diag_rcpt.layout_audit.zero_overlaps,
            "stream_xlsx_rows_returned": t3_stream.rows_returned,
            "stream_xlsx_early_exit_scanned": t3_stream.rows_scanned,
        }),
    );
    summary.insert("timings_ms".into(), serde_json::Value::Object(timings));
    print_value(&serde_json::Value::Object(summary), json_out);
    Ok(())
}

fn write_parent_and_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes).with_context(|| format!("failed to write `{}`", path.display()))
}

fn print_value(val: &serde_json::Value, _json_out: bool) {
    println!(
        "{}",
        serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string())
    );
}
