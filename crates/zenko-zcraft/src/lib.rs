//! Zenko ZCraft — 100% pure-Rust, zero-dependency Office & PDF productivity engine.
//!
//! Capabilities:
//! - Unified addressable IR (`ir::ZCraftDoc`, `NodeSelector`, zero-regex Markdown parser)
//! - Zip-bomb-safe lossless OOXML container + zero-regex XML FSM (`ooxml::OoxmlArchive`)
//! - Exact TrueType/OpenType glyph measurement & cross-platform font discovery (`fonts::FontBundle`)
//! - High-craft multi-page PDF compiler (`pdf::layout`, built on `krilla`)
//! - Structural PDF engine (`pdf::ops`: inspect, merge, split, watermark, AcroForm list & fill)
//! - Pure-Rust CPU PDF -> PNG rasterizer (`pdf::render`, built on `hayro`)
//! - Deterministic structural & PDF/A validator (`pdf::validate`)
//! - Zero-regex stack template engine (`template`) & lossless Word `.docx` + Tracked Changes (`word`)
//! - Pure-Rust Excel `.xlsx` / `.csv` engine with 35+ formula evaluator & cycle/error linter (`sheets`)
//! - Pure-Rust PowerPoint `.pptx` engine with TrueType font-metric overflow solver & SlideMaster preservation (`slides`)
//! - Zip-bomb-safe recursive archive digester (`archive`) & unified closed-loop QA gate (`qa`)
//! - Deeper ECMA-376 OPC/OOXML schema integrity linter (`ooxml_schema`)
//! - Round-trip portable JSON blueprint exporter (`dump`) & atomic multi-op transactions (`batch`)
//! - Linear-memory Myers/Patience document diffing (`diff`)

pub mod archive;
pub mod batch;
pub mod charts;
pub mod constants;
pub mod diff;
pub mod dump;
pub mod error;
pub mod fonts;
pub mod ingest;
pub mod ir;
pub mod math;
pub mod media;
pub mod ooxml;
pub mod ooxml_schema;
pub mod pdf;
pub mod presets;
pub mod qa;
pub mod qr;
pub mod sheets;
pub mod slides;
pub mod template;
pub mod visual_diff;
pub mod word;

pub use archive::{
    ArchiveDigestReport, ArchiveMemberDigest, MAX_ARCHIVE_DEPTH, MAX_ARCHIVE_FILES,
    MAX_ARCHIVE_TOTAL_BYTES, digest_zip_archive_bytes,
};
pub use batch::{
    BatchMode, ZCraftBatchOp, ZCraftBatchOpResult, ZCraftBatchReceipt, ZCraftBatchRequest,
    execute_zcraft_batch,
};
pub use charts::{
    ChartKind, ChartSeries, ChartSpec, chart_series_color, draw_chart_on_surface, nice_axis_ceil,
    parse_chart_space_xml, render_chart_space_xml,
};
pub use constants::{
    BATCH_MODE_NAMES, DEFAULT_DECK_THEME_ID, DEFAULT_PRINT_THEME_ID, DEFAULT_THEME_ID,
    DOCUMENT_MIME_TYPES, DOCUMENT_THEMES, DOCX_REVIEW_MODES, IMAGE_MIME_TYPES, INGEST_OUTPUT_MODES,
    MAIL_MERGE_OUTPUT_MODES, PAGE_SIZE_PRESETS, PDF_ANNOTATION_KINDS, PDF_CONFORMANCE_PROFILES,
    PDF_FORM_FIELD_KINDS, PDF_ORIENTATIONS, PDF_PAGE_LABEL_STYLES, PDF_QUICK_OPS,
    PDF_VALID_ROTATIONS, PPTX_PDF_EXPORT_MODES, QR_INK_DARK, QR_QUIET_LIGHT, SLIDE_ANIMATION_KINDS,
    SLIDE_DIAGRAM_KINDS, SLIDE_TRANSITION_NAMES, XLSX_FILTER_OPS, XLSX_PIVOT_AGGS,
    ZCRAFT_TEMPLATE_CATEGORIES, ZCRAFT_TEMPLATE_FORMATS, is_convertible_to_md_ext,
    is_extended_ingest_ext, lookup_document_mime, lookup_exif_ifd0_tag, lookup_image_mime,
    lookup_svg_named_color, resolve_page_size, resolve_theme,
};
pub use diff::{DiffEntry, DiffKind, DocumentDiffReport, diff_document_texts};
pub use dump::{ZCraftBlueprint, ZCraftNodeIndexEntry, dump_document_blueprint};
pub use error::{ErrorCategory, ZCraftError, ZCraftErrorReport, ZCraftResult};
pub use ingest::{
    DEFAULT_INGEST_MAX_CHARS, INGEST_SUPPORTED_EXTENSIONS, IngestResult, convert_bytes_to_markdown,
    html_to_markdown,
};
pub use ir::{
    CellAlign, DetailLevel, DocumentFormat, NodeSelector, PageSummary, TaskItem, ZCraftBlock,
    ZCraftDoc, ZCraftMetadata, parse_markdown_to_blocks, parse_markdown_to_blocks_rich,
    parse_node_selector, parse_page_ranges,
};
pub use math::{
    MathNode, latex_to_omml, latex_to_unicode, omml_to_latex, parse_latex_math,
    split_first_inline_math, split_top_level_fraction_for_pdf,
};
pub use media::{
    EmbeddedRasterImage, RasterImageFormat, decode_krilla_image, fit_image_contain_pt,
    fit_image_no_upscale_pt, load_embeddable_image, parse_raster_image_bytes,
};
pub use ooxml::{
    OoxmlArchive, OoxmlArchiveView, OoxmlRead, XmlEvent, decode_xml_entities, escape_xml,
    scan_xml_events,
};
pub use ooxml_schema::{OoxmlFaultKind, OoxmlSchemaFault, OoxmlSchemaReport, audit_ooxml_schema};
pub use pdf::{
    FormFieldInfo, ImagePageInput, InlineSpan, InlineStyle, PdfAnnotateReceipt, PdfAnnotationInfo,
    PdfAnnotationKind, PdfAnnotationSpec, PdfAuthorFormsReceipt, PdfBBox, PdfBookmarkReceipt,
    PdfBookmarkSpec, PdfBuildReceipt, PdfCompressReceipt, PdfCreateSpec, PdfFormFieldKind,
    PdfFormFieldSpec, PdfImagesReceipt, PdfMargins, PdfMergeReceipt, PdfOrganizeReceipt,
    PdfPageLabelRange, PdfPageLabelStyle, PdfPageLabelsReceipt, PdfProtectReceipt,
    PdfProtectRequest, PdfRagChunk, PdfRedactReceipt, PdfSanitizeReceipt, PdfSearchHit,
    PdfSearchReport, PdfSpatialBlock, PdfSpatialOptions, PdfSpatialReport, PdfSplitReceipt,
    PdfStampReceipt, PdfStampRequest, PdfUnlockReceipt, PdfValidationReport, PdfWatermarkReceipt,
    RenderedPagePng, SpatialBlockKind, add_pdf_form_fields_bytes, annotate_pdf_bytes,
    build_pdf_bytes, compress_pdf_bytes, extract_pdf_spatial, fill_pdf_forms, images_to_pdf_bytes,
    inspect_pdf_bytes, list_pdf_annotations_bytes, list_pdf_bookmarks_bytes, list_pdf_forms_bytes,
    merge_pdf_bytes, organize_pdf_bytes, parse_inline_spans, protect_pdf_bytes, redact_pdf_bytes,
    render_pdf_arc_pages_to_png, render_pdf_pages_to_png, sanitize_pdf_bytes, search_pdf_bytes,
    set_pdf_bookmarks_bytes,
    set_pdf_page_labels_bytes, split_pdf_bytes, stamp_pdf_bytes, unlock_pdf_bytes,
    validate_pdf_bytes, watermark_pdf_bytes,
};
pub use presets::{
    DocumentBlueprint, FieldBag, TemplateBlueprint, TemplateFieldInfo, TemplateFieldSpec,
    TemplateFormat, ZCRAFT_TEMPLATE_CATALOG, ZCraftTemplateDescriptor, ZCraftTemplateInfo,
    ZCraftThemeInfo, compile_docx_from_template, compile_pdf_from_template,
    compile_pptx_from_template, find_template, list_templates, list_zcraft_themes,
    recommend_templates,
};
pub use qa::{ZCraftQaReport, run_zcraft_qa_gate};
pub use qr::{QrMatrix, draw_qr_on_surface, encode_qr_matrix, qr_matrix_to_png};
pub use visual_diff::{
    VisualDiffPageReport, VisualDiffReport, visual_diff_documents_bytes, visual_diff_pdf_bytes,
};
pub use sheets::{
    CellCoord, CellData, CellFormulaDiag, CellValue, ConditionalRuleSpec, DataValidationSpec,
    FormulaCheckReport, FormulaErrorKind, MAX_STREAM_ROWS_PER_CALL, PivotAgg, SheetGrid, SheetSpec,
    StreamedXlsxRow, WorkbookModel, XlsxBuildReceipt, XlsxCellPatch, XlsxCreateSpec,
    XlsxEditReceipt, XlsxEditRequest, XlsxFilterOp, XlsxFilterSpec, XlsxInspectSummary,
    XlsxPivotReceipt, XlsxPivotRequest, XlsxRangeSlice, XlsxSortSpec, XlsxStreamChunk,
    XlsxStreamRequest, XlsxTransformReceipt, XlsxTransformRequest, XlsxValidationReport,
    build_xlsx_bytes, builtin_numfmt_code, csv_to_xlsx_bytes, edit_xlsx_bytes,
    evaluate_workbook_formulas, excel_serial_to_ymd, format_a1, format_cell_value_with_numfmt,
    format_excel_number, inspect_xlsx_bytes, parse_a1, parse_csv, parse_sheet_cell_ref,
    parse_styles_numfmts, parse_xlsx_workbook, pivot_xlsx_bytes, read_xlsx_range_bytes,
    stream_xlsx_rows_bytes, transform_xlsx_bytes, validate_xlsx_bytes, write_csv, xlsx_to_csv,
    xlsx_to_markdown, xlsx_to_pdf_bytes, ymd_to_excel_serial,
};
pub use slides::{
    DeckModel, FittedTextLayout, ParsedShape, ParsedSlide, ParsedSlideChart, ParsedSlideImage,
    ParsedSlideTable, ParsedSvgCanvas, PptxBuildReceipt, PptxCreateSpec, PptxEditReceipt,
    PptxEditRequest, PptxInspectSummary, PptxOrganizeReceipt, PptxOrganizeRequest,
    PptxPdfExportMode, PptxTemplateReceipt, PptxValidationReport, SlideAnimationKind, SlideAspect,
    SlideBox, SlideDiagramItem, SlideDiagramKind, SlideDiagramSpec, SlideLayoutAudit,
    SlideLayoutKind, SlideMetaSummary, SlideMetric, SlideOverflowDiag, SlideOverlapDiag, SlideSpec,
    SlideTableSpec, SlideTransitionKind, SvgColor, SvgCompileResult, SvgPrimitive,
    audit_deck_layout, build_pptx_bytes, check_shape_overlaps, compile_svg_to_drawingml,
    draw_svg_canvas_on_surface, edit_pptx_bytes, emu_to_pt, fill_pptx_template_bytes,
    fit_paragraphs_to_box, inspect_pptx_bytes, markdown_to_slides, organize_pptx_bytes,
    parse_pptx_deck, parse_svg_canvas, parse_svg_color, pptx_to_markdown, pptx_to_pdf_bytes,
    pptx_to_pdf_with_mode, pt_to_emu, validate_pptx_bytes,
};
pub use template::{TemplateRenderResult, render_template};
pub use word::{
    DocxBuildReceipt, DocxCreateSpec, DocxEditReceipt, DocxEditRequest, DocxInspectSummary,
    DocxRedlineReceipt, DocxRedlineRequest, DocxReviewMode, DocxReviewReceipt, DocxReviewRequest,
    DocxTemplateReceipt, DocxValidationReport, MAX_MAIL_MERGE_RECORDS, MailMergeOutputMode,
    MailMergeReceipt, MailMergeRequest, TrackedChangeInfo, WordCommentInfo, build_docx_bytes,
    csv_to_merge_records, docx_to_markdown, docx_to_pdf_bytes, edit_docx_bytes,
    fill_docx_template_bytes, inspect_docx_bytes, inspect_docx_with_media, mail_merge_docx_bytes,
    redline_docx_bytes, review_docx_bytes, validate_docx_bytes,
};

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Dictionary, Document as LopdfDoc, Object, Stream, StringFormat};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn node_selector_and_page_range_parsers_are_deterministic() {
        assert_eq!(parse_node_selector("p[3]").unwrap(), NodeSelector::Paragraph(3));
        assert_eq!(parse_node_selector("h[0]").unwrap(), NodeSelector::Heading(0));
        assert_eq!(
            parse_node_selector("table[1].r[2].c[0]").unwrap(),
            NodeSelector::TableCell {
                table: 1,
                row: 2,
                col: 0
            }
        );
        assert_eq!(
            parse_node_selector("Sheet1!A1:D10").unwrap(),
            NodeSelector::SheetRange {
                sheet: "Sheet1".into(),
                range: "A1:D10".into(),
            }
        );
        assert_eq!(
            parse_node_selector("slide[2].body[0]").unwrap(),
            NodeSelector::Slide {
                slide: 2,
                child: Some("body[0]".into()),
            }
        );
        assert!(parse_node_selector("").is_err());

        assert_eq!(parse_page_ranges("1-3,5,2", 8).unwrap(), vec![1, 2, 3, 5]);
        assert!(parse_page_ranges("0-2", 5).is_err());
        assert!(parse_page_ranges("4-9", 5).is_err());
    }

    #[test]
    fn markdown_parser_extracts_rich_blocks_without_regex() {
        let md = r#"
# Quarterly Report

Executive **summary** with [link](https://zenko.dev) and `inline`.

> [!IMPORTANT]
> Margin expanded by 420 bps.

| Metric | Q1 | Q2 |
| --- | ---: | ---: |
| Revenue | $1.2M | $1.8M |
| Margin | 41% | 45% |

- Zero Python runtime
- Native Rust PDF engine

1. Compile via krilla
2. Rasterize via hayro

```rust
fn main() { println!("zcraft"); }
```

---
"#;
        let blocks = parse_markdown_to_blocks(md);
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::Heading { level: 1, .. })));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::Callout { title: Some(t), .. } if t == "IMPORTANT")));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::Table { headers, rows, .. } if headers.len() == 3 && rows.len() == 2)));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::BulletList { items } if items.len() == 2)));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::OrderedList { items } if items.len() == 2)));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::CodeBlock { language: Some(l), .. } if l == "rust")));
        assert!(blocks.iter().any(|b| matches!(b, ZCraftBlock::Divider)));
    }

    #[test]
    fn ooxml_archive_preserves_untouched_entries_and_blocks_traversal() {
        let mut archive = OoxmlArchive::new();
        archive
            .write_entry("[Content_Types].xml", b"<Types/>")
            .unwrap();
        archive
            .write_entry("word/document.xml", b"<w:document><w:t>Hello &amp; World</w:t></w:document>")
            .unwrap();
        let bytes = archive.to_bytes().unwrap();

        let mut loaded = OoxmlArchive::from_bytes(&bytes).unwrap();
        assert_eq!(loaded.entry_names().len(), 2);
        let xml = loaded.read_entry_utf8("word/document.xml").unwrap();
        let events = scan_xml_events(&xml);
        assert!(events.contains(&XmlEvent::Text("Hello &amp; World")));
        assert_eq!(decode_xml_entities("Hello &amp; &#65; &#x42;"), "Hello & A B");

        // Reject zip traversal
        assert!(loaded.write_entry("../escape.txt", b"nope").is_err());

        // Modify one entry, preserve the other
        loaded
            .write_entry("word/document.xml", b"<w:document><w:t>Updated</w:t></w:document>")
            .unwrap();
        let bytes2 = loaded.to_bytes().unwrap();
        let reloaded = OoxmlArchive::from_bytes(&bytes2).unwrap();
        assert_eq!(reloaded.read_entry_utf8("[Content_Types].xml").unwrap(), "<Types/>");
        assert!(reloaded
            .read_entry_utf8("word/document.xml")
            .unwrap()
            .contains("Updated"));
    }

    #[test]
    fn end_to_end_pdf_create_inspect_render_merge_split_watermark_validate() {
        // 1. Create a rich multi-page PDF via krilla
        let mut rows = Vec::new();
        for i in 1..=35 {
            rows.push(vec![
                format!("Item-{i:02}"),
                format!("Native Rust benchmark row {i}"),
                format!("{} ms", i * 2),
            ]);
        }
        let spec = PdfCreateSpec {
            title: Some("Zenko ZCraft Stage 1 Report".into()),
            subtitle: Some("Pure-Rust PDF Layout, Structural Ops & CPU Rasterization".into()),
            author: Some("Zenko Agent".into()),
            subject: Some("Architecture Verification".into()),
            header_text: Some("Zenko ZCraft · Stage 1".into()),
            theme: Some("vermilion_print".into()),
            page_size: Some("a4".into()),
            margin_pt: None,
            page_numbers: true,
            watermark: Some("DRAFT".into()),
            markdown: Some("# Overview\n\nZenko ZCraft runs with zero Python, Node, or LibreOffice.".into()),
            blocks: vec![
                ZCraftBlock::KeyValue {
                    pairs: vec![
                        ("Engine".into(), "Pure Rust".into()),
                        ("Rasterizer".into(), "Hayro CPU".into()),
                        ("Deps".into(), "Zero External".into()),
                    ],
                },
                ZCraftBlock::Callout {
                    title: Some("NOTE".into()),
                    text: "Tables repeat headers automatically across page boundaries.".into(),
                },
                ZCraftBlock::Table {
                    caption: Some("Performance Matrix".into()),
                    headers: vec!["ID".into(), "Description".into(), "Latency".into()],
                    rows,
                    alignments: vec![CellAlign::Left, CellAlign::Left, CellAlign::Right],
                },
                ZCraftBlock::CodeBlock {
                    language: Some("rust".into()),
                    code: "let (pdf, receipt) = build_pdf_bytes(&spec)?;".into(),
                },
            ],
            ..Default::default()
        };

        let (pdf_bytes, receipt) = build_pdf_bytes(&spec).expect("krilla build");
        assert!(receipt.pages >= 2, "expected multi-page PDF, got {}", receipt.pages);
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        // 2. Inspect via lopdf
        let doc = inspect_pdf_bytes(&pdf_bytes, Some("report.pdf".into())).expect("inspect");
        assert_eq!(doc.metadata.page_count as usize, receipt.pages);
        assert_eq!(doc.metadata.title.as_deref(), Some("Zenko ZCraft Stage 1 Report"));

        // 3. Render page 1 to PNG via pure-Rust hayro (zero Poppler/LibreOffice!)
        let pngs = render_pdf_pages_to_png(pdf_bytes.clone(), Some("1"), Some(96.0)).expect("hayro render");
        assert_eq!(pngs.len(), 1);
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(pngs[0].width_px > 200 && pngs[0].height_px > 200);

        // 4. Validate structure & PDF/A checks
        let report = validate_pdf_bytes(&pdf_bytes, true).expect("validate");
        assert!(report.valid, "krilla PDF should pass structural + PDF/A checks: {:?}", report.errors);
        assert!(report.has_xmp_metadata);
        assert!(report.unembedded_fonts.is_empty());

        // 5. Split page 1
        let (split_bytes, split_receipt) = split_pdf_bytes(&pdf_bytes, "1").expect("split");
        assert_eq!(split_receipt.selected_pages, vec![1]);
        let split_doc = inspect_pdf_bytes(&split_bytes, None).expect("inspect split");
        assert_eq!(split_doc.metadata.page_count, 1);

        // 6. Merge original + split
        let (merged_bytes, merge_receipt) = merge_pdf_bytes(&[&pdf_bytes, &split_bytes]).expect("merge");
        assert_eq!(merge_receipt.total_pages, receipt.pages + 1);

        // 7. Watermark merged PDF & confirm hayro still renders it cleanly
        let (wm_bytes, wm_receipt) =
            watermark_pdf_bytes(&merged_bytes, "CONFIDENTIAL", Some("1")).expect("watermark");
        assert_eq!(wm_receipt.pages_stamped, 1);
        let wm_pngs = render_pdf_pages_to_png(wm_bytes, Some("1"), Some(72.0)).expect("render watermarked");
        assert!(wm_pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 8. Diff test
        let diff = diff_document_texts("Line one\nAmount: $100\n", "Line one\nAmount: $150\n");
        assert!(!diff.identical);
        assert_eq!(diff.modified_count, 1);
    }

    #[test]
    fn acroform_list_and_fill_roundtrip() {
        // Synthesize a minimal PDF containing a Text + Checkbox AcroForm
        let mut doc = LopdfDoc::with_version("1.7");
        let pages_id = doc.new_object_id();
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), Vec::new())));
        let page_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Page".to_vec())),
            (b"Parent".to_vec(), Object::Reference(pages_id)),
            (b"Contents".to_vec(), Object::Reference(content_id)),
            (
                b"MediaBox".to_vec(),
                Object::Array(vec![0.into(), 0.into(), 612.into(), 792.into()]),
            ),
        ])));
        doc.objects.insert(
            pages_id,
            Object::Dictionary(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Pages".to_vec())),
                (b"Kids".to_vec(), Object::Array(vec![Object::Reference(page_id)])),
                (b"Count".to_vec(), Object::Integer(1)),
            ])),
        );
        let name_field_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
            (b"FT".to_vec(), Object::Name(b"Tx".to_vec())),
            (b"T".to_vec(), Object::String(b"applicant_name".to_vec(), StringFormat::Literal)),
            (b"Ff".to_vec(), Object::Integer(2)), // required
        ])));
        let agree_field_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
            (b"FT".to_vec(), Object::Name(b"Btn".to_vec())),
            (b"T".to_vec(), Object::String(b"agree_terms".to_vec(), StringFormat::Literal)),
        ])));
        let acro_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([(
            b"Fields".to_vec(),
            Object::Array(vec![
                Object::Reference(name_field_id),
                Object::Reference(agree_field_id),
            ]),
        )])));
        let catalog_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Catalog".to_vec())),
            (b"Pages".to_vec(), Object::Reference(pages_id)),
            (b"AcroForm".to_vec(), Object::Reference(acro_id)),
        ])));
        doc.trailer.set("Root", Object::Reference(catalog_id));
        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).unwrap();

        let fields = list_pdf_forms_bytes(&pdf_bytes).expect("list forms");
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name, "applicant_name");
        assert!(fields[0].required);
        assert_eq!(fields[1].field_type, "button");

        let mut vals = BTreeMap::new();
        vals.insert("applicant_name".into(), "Ada Lovelace".into());
        vals.insert("agree_terms".into(), "true".into());
        let (filled_bytes, count, missing) = fill_pdf_forms(&pdf_bytes, &vals).expect("fill forms");
        assert_eq!(count, 2);
        assert!(missing.is_empty());

        let after = list_pdf_forms_bytes(&filled_bytes).expect("list after fill");
        assert_eq!(after[0].value.as_deref(), Some("Ada Lovelace"));
        assert_eq!(after[1].value.as_deref(), Some("Yes"));
    }

    #[test]
    fn zero_regex_template_engine_handles_nested_paths_loops_conditionals_and_unresolved() {
        let vars = serde_json::json!({
            "client": { "name": "Acme Corp", "vip": true },
            "items": ["Rust", "PDF", "DOCX"],
            "empty": []
        });
        let tpl = "Client: {{client.name}} | {{#if client.vip}}VIP{{else}}STD{{/if}} | {{#each items}}[{{this}}]{{/each}} | {{^empty}}NONE{{/empty}} | {{missing_key}}";
        let res = render_template(tpl, &vars);
        assert_eq!(
            res.rendered,
            "Client: Acme Corp | VIP | [Rust][PDF][DOCX] | NONE | {{missing_key}}"
        );
        assert!(res.substitutions >= 5);
        assert_eq!(res.unresolved_keys, vec!["missing_key".to_string()]);
    }

    #[test]
    fn docx_create_inspect_validate_pdf_preview_and_markdown_roundtrip() {
        let spec = DocxCreateSpec {
            title: Some("Service Agreement".into()),
            subtitle: Some("Zenko ZCraft Stage 2 Proof".into()),
            author: Some("Zenko".into()),
            subject: Some("Master Contract".into()),
            header_text: Some("Confidential · Zenko".into()),
            theme: Some("vermilion_print".into()),
            page_size: Some("a4".into()),
            page_numbers: true,
            markdown: Some(
                "# Terms\n\nPayment terms are net 60 days.\n\n| Item | Fee |\n| --- | ---: |\n| Audit | $5,000 |\n\n- Native Rust OOXML\n- Zero LibreOffice\n".into(),
            ),
            blocks: vec![],
            ..Default::default()
        };
        let (docx_bytes, receipt) = build_docx_bytes(&spec).expect("build docx");
        assert!(receipt.bytes > 1000);
        assert!(receipt.has_header && receipt.has_footer);

        let val = validate_docx_bytes(&docx_bytes).expect("validate");
        assert!(val.valid, "docx validation errors: {:?}", val.errors);
        assert_eq!(val.table_count, 1);

        let summary = inspect_docx_bytes(&docx_bytes, Some("agreement.docx".into())).expect("inspect");
        assert_eq!(summary.doc.metadata.title.as_deref(), Some("Service Agreement"));
        assert!(summary.doc.plain_text().contains("Payment terms are net 60 days."));

        let md = docx_to_markdown(&docx_bytes).expect("docx to md");
        assert!(md.contains("Payment terms are net 60 days."));
        assert!(md.contains("Audit"));

        // Pure-Rust DOCX -> PDF (krilla) -> PNG (hayro) with zero LibreOffice/Poppler!
        let (pdf_bytes, pdf_rcpt) =
            docx_to_pdf_bytes(&docx_bytes, Some("vermilion_print"), Some("a4")).expect("docx->pdf");
        assert!(pdf_rcpt.pages >= 1);
        let pngs = render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(96.0)).expect("hayro render");
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn docx_cross_run_coalescing_surgical_edit_redline_and_untouched_part_preservation() {
        // Build a base DOCX, then inject an untouched binary media asset + a split-run placeholder!
        let (base_bytes, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Contract".into()),
            markdown: Some("Payment terms are net 60 days.\n\n| Role | Owner |\n| --- | --- |\n| Lead | TBD |\n".into()),
            ..Default::default()
        })
        .expect("base docx");

        let mut archive = OoxmlArchive::from_bytes(&base_bytes).expect("open base");
        let sentinel_media = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02, 0x03, 0x04];
        archive
            .write_entry("word/media/logo.bin", &sentinel_media)
            .expect("add untouched media");

        // Inject a realistic Microsoft Word split-run paragraph: `Hello {{cli` + `ent.` + `name}}!`
        let doc_xml = archive.read_entry_utf8("word/document.xml").unwrap();
        let split_para = r#"<w:p><w:r><w:t xml:space="preserve">Hello {{cli</w:t></w:r><w:r><w:t>ent.</w:t></w:r><w:r><w:t xml:space="preserve">name}}!</w:t></w:r></w:p>"#;
        let injected = doc_xml.replace("<w:sectPr", &format!("{split_para}<w:sectPr"));
        archive
            .write_entry("word/document.xml", injected.as_bytes())
            .unwrap();
        let seeded_bytes = archive.to_bytes().unwrap();

        // 1. Fill template across split XML runs
        let (filled_bytes, tpl_rcpt) = fill_docx_template_bytes(
            &seeded_bytes,
            &serde_json::json!({ "client": { "name": "Zenko Labs" } }),
        )
        .expect("fill template");
        assert_eq!(tpl_rcpt.substitutions, 1);
        assert!(tpl_rcpt.unresolved_keys.is_empty());
        let after_tpl = inspect_docx_bytes(&filled_bytes, None).unwrap();
        assert!(after_tpl.doc.plain_text().contains("Hello Zenko Labs!"));

        // 2. Path-addressed table cell edit (`table[0].r[1].c[1]`: `TBD` -> `Alice`)
        let (edited_bytes, edit_rcpt) = edit_docx_bytes(
            &filled_bytes,
            &DocxEditRequest {
                selector: Some("table[0].r[1].c[1]".into()),
                text: Some("Alice".into()),
                ..Default::default()
            },
        )
        .expect("edit cell");
        assert_eq!(edit_rcpt.paragraphs_modified, 1);
        assert!(inspect_docx_bytes(&edited_bytes, None)
            .unwrap()
            .doc
            .plain_text()
            .contains("Lead | Alice"));

        // 3. Native Tracked Changes redline (`60` -> `30`) + attached Word comment
        let (redlined_bytes, rl_rcpt) = redline_docx_bytes(
            &edited_bytes,
            &DocxRedlineRequest {
                selector: None,
                find: Some("net 60 days".into()),
                replace: "net 30 days".into(),
                author: "Zenko Legal".into(),
                timestamp_iso: Some("2026-12-21T12:00:00Z".into()),
                comment: Some("Shortened payment terms per CFO approval.".into()),
            },
        )
        .expect("redline");
        assert_eq!(rl_rcpt.paragraphs_redlined, 1);
        assert!(rl_rcpt.insertions >= 1 && rl_rcpt.deletions >= 1);
        assert_eq!(rl_rcpt.comments_added, 1);

        // Verify valid XML, clean reading text, tracked revision telemetry, AND byte-for-byte untouched media!
        let val = validate_docx_bytes(&redlined_bytes).expect("validate redlined");
        assert!(val.valid, "redlined docx validation errors: {:?}", val.errors);
        assert!(val.tracked_insertions >= 1 && val.tracked_deletions >= 1);
        assert_eq!(val.comment_count, 1);

        let inspected = inspect_docx_bytes(&redlined_bytes, None).unwrap();
        assert!(inspected.doc.plain_text().contains("net 30 days"));
        assert!(!inspected.doc.plain_text().contains("net 60 days"));

        let final_archive = OoxmlArchive::from_bytes(&redlined_bytes).unwrap();
        assert_eq!(
            final_archive.read_entry("word/media/logo.bin").unwrap(),
            sentinel_media,
            "untouched media binary part must survive surgical round-trip byte-for-byte!"
        );
        let final_xml = final_archive.read_entry_utf8("word/document.xml").unwrap();
        assert!(final_xml.contains("<w:del ") && final_xml.contains("<w:ins "));
        assert!(final_xml.contains("<w:commentReference "));
        assert!(final_archive
            .read_entry_utf8("word/comments.xml")
            .unwrap()
            .contains("Shortened payment terms per CFO approval."));
    }

    #[test]
    fn sheets_a1_coords_and_rfc4180_csv_roundtrip() {
        assert_eq!(format_a1(0, 0), "A1");
        assert_eq!(format_a1(1, 26), "AA2");
        assert_eq!(parse_a1("$B$12").unwrap(), CellCoord::new(11, 1));
        assert_eq!(parse_a1("AA2").unwrap(), CellCoord::new(1, 26));
        assert!(parse_a1("A0").is_err());

        let (sheet, coord) = parse_sheet_cell_ref("'Q1 Sales'!$C$10").unwrap();
        assert_eq!(sheet.as_deref(), Some("Q1 Sales"));
        assert_eq!(coord, CellCoord::new(9, 2));

        let csv_in = "Name,Note,Amount\r\n\"Acme, Inc.\",\"Line 1\n\"\"Quoted\"\"\",1250.5\r\nBeta,Plain,300\r\n";
        let rows = parse_csv(csv_in);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1][0], "Acme, Inc.");
        assert_eq!(rows[1][1], "Line 1\n\"Quoted\"");
        assert_eq!(rows[1][2], "1250.5");

        let serialized = write_csv(&rows);
        assert_eq!(parse_csv(&serialized), rows);
    }

    #[test]
    fn sheets_formula_engine_cross_sheet_financial_lookups_and_cycle_detection() {
        let spec = XlsxCreateSpec {
            title: Some("Financial Model".into()),
            author: Some("Zenko".into()),
            theme: Some("vermilion_print".into()),
            sheets: vec![
                SheetSpec {
                    name: "Sales".into(),
                    headers: vec!["SKU".into(), "Region".into(), "Revenue".into(), "Margin".into()],
                    rows: vec![
                        vec![json!("A10"), json!("North"), json!(1000), json!(0.40)],
                        vec![json!("B20"), json!("South"), json!(1500), json!(0.45)],
                        vec![json!("C30"), json!("North"), json!(2500), json!(0.50)],
                    ],
                    column_formats: vec!["general".into(), "general".into(), "currency".into(), "percent".into()],
                    conditional_rules: vec![ConditionalRuleSpec {
                        range: "C2:C4".into(),
                        operator: "greater_than".into(),
                        threshold: "1200".into(),
                    }],
                    ..Default::default()
                },
                SheetSpec {
                    name: "Summary".into(),
                    headers: vec!["Metric".into(), "Value".into()],
                    rows: vec![
                        vec![json!("Total Revenue"), json!("=SUM(Sales!C2:C4)")],
                        vec![json!("Avg Revenue"), json!("=AVERAGE(Sales!C2:C4)")],
                        vec![json!("North Revenue"), json!("=SUMIF(Sales!B2:B4, \"North\", Sales!C2:C4)")],
                        vec![json!("North Count"), json!("=COUNTIF(Sales!B2:B4, \"North\")")],
                        vec![json!("B20 Lookup"), json!("=VLOOKUP(\"B20\", Sales!A2:D4, 3, FALSE)")],
                        vec![json!("C30 XLookup"), json!("=XLOOKUP(\"C30\", Sales!A2:A4, Sales!D2:D4)")],
                        vec![json!("IndexMatch"), json!("=INDEX(Sales!C2:C4, MATCH(\"A10\", Sales!A2:A4, 0))")],
                        vec![json!("Status"), json!("=IF(B2>=4000, \"BEAT\", \"MISS\")")],
                        vec![json!("NPV 10%"), json!("=ROUND(NPV(0.1, 1000, 1500, 2500), 2)")],
                        vec![json!("PMT"), json!("=ROUND(PMT(0.05, 12, -10000), 2)")],
                    ],
                    ..Default::default()
                },
            ],
        };

        let (xlsx_bytes, rcpt) = build_xlsx_bytes(&spec).expect("build xlsx");
        assert_eq!(rcpt.sheet_count, 2);
        assert!(
            rcpt.formula_report.zero_errors,
            "formula errors: {:?}",
            rcpt.formula_report.errors
        );
        assert_eq!(rcpt.formula_report.formula_count, 10);

        let eval = &rcpt.formula_report.evaluated_cells;
        assert_eq!(eval.get("Summary!B2"), Some(&CellValue::Number(5000.0)));
        assert_eq!(eval.get("Summary!B4"), Some(&CellValue::Number(3500.0)));
        assert_eq!(eval.get("Summary!B5"), Some(&CellValue::Number(2.0)));
        assert_eq!(eval.get("Summary!B6"), Some(&CellValue::Number(1500.0)));
        assert_eq!(eval.get("Summary!B7"), Some(&CellValue::Number(0.5)));
        assert_eq!(eval.get("Summary!B8"), Some(&CellValue::Number(1000.0)));
        assert_eq!(eval.get("Summary!B9"), Some(&CellValue::Text("BEAT".into())));
        // NPV(0.1, 1000, 1500, 2500) = 1000/1.1 + 1500/1.21 + 2500/1.331 = 4027.05
        assert_eq!(eval.get("Summary!B10"), Some(&CellValue::Number(4027.05)));
        // PMT(0.05, 12, -10000) = 1128.25
        assert_eq!(eval.get("Summary!B11"), Some(&CellValue::Number(1128.25)));

        // Validate clean workbook
        let val = validate_xlsx_bytes(&xlsx_bytes).expect("validate xlsx");
        assert!(val.valid, "validation errors: {:?}", val.errors);
        assert_eq!(val.formula_report.error_count, 0);

        // Plant errors & a circular cycle: #DIV/0!, #NAME?, #REF!, and A1 <-> B1 cycle
        let (bad_bytes, bad_rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
            sheets: vec![SheetSpec {
                name: "Errors".into(),
                headers: Vec::new(),
                rows: vec![vec![
                    json!("=B1+1"),
                    json!("=A1+1"),
                    json!("=10/0"),
                    json!("=UNKNOWNFUNC(1)"),
                    json!("=MissingSheet!A1"),
                ]],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build bad xlsx");
        assert!(!bad_rcpt.formula_report.zero_errors);
        assert!(bad_rcpt.formula_report.cycle_count >= 1);
        assert!(bad_rcpt.formula_report.error_count >= 4);

        let bad_val = validate_xlsx_bytes(&bad_bytes).expect("validate bad xlsx");
        assert!(!bad_val.valid);
        assert!(bad_val
            .formula_report
            .errors
            .iter()
            .any(|d| d.error_kind == Some(FormulaErrorKind::Cycle)));
        assert!(bad_val
            .formula_report
            .errors
            .iter()
            .any(|d| d.error_kind == Some(FormulaErrorKind::DivZero)));
        assert!(bad_val
            .formula_report
            .errors
            .iter()
            .any(|d| d.error_kind == Some(FormulaErrorKind::Name)));
        assert!(bad_val
            .formula_report
            .errors
            .iter()
            .any(|d| d.error_kind == Some(FormulaErrorKind::Ref)));
    }

    #[test]
    fn sheets_surgical_edit_recalculates_preserves_charts_and_converts_to_csv_md_pdf_png() {
        let (base_bytes, _) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("Q4 Ledger".into()),
            author: Some("Zenko".into()),
            theme: Some("obsidian_vermilion".into()),
            sheets: vec![
                SheetSpec {
                    name: "Ledger".into(),
                    headers: vec!["Item".into(), "Amount".into()],
                    rows: vec![
                        vec![json!("Core"), json!(200)],
                        vec![json!("Add-on"), json!(300)],
                        vec![json!("Total"), json!("=SUM(B2:B3)")],
                    ],
                    ..Default::default()
                },
                SheetSpec {
                    name: "Archive".into(),
                    headers: vec!["Quarter".into(), "Note".into()],
                    rows: vec![vec![json!("Q3"), json!("Locked")]],
                    ..Default::default()
                },
            ],
        })
        .expect("build base xlsx");

        // Inject a synthetic untouched Excel chart part to prove byte-for-byte preservation!
        let mut archive = OoxmlArchive::from_bytes(&base_bytes).expect("open xlsx");
        let sentinel_chart = b"<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:title>Preserved</c:title></c:chartSpace>".to_vec();
        archive
            .write_entry("xl/charts/chart1.xml", &sentinel_chart)
            .expect("inject chart");
        let untouched_sheet2_before = archive.read_entry("xl/worksheets/sheet2.xml").unwrap().to_vec();
        let seeded_bytes = archive.to_bytes().unwrap();

        // Surgically edit Ledger!B2 from 200 -> 700, keeping Archive + chart1.xml completely untouched!
        let (edited_bytes, edit_rcpt) = edit_xlsx_bytes(
            &seeded_bytes,
            &XlsxEditRequest {
                cell_updates: vec![XlsxCellPatch {
                    cell: "Ledger!B2".into(),
                    sheet: None,
                    value: json!(700),
                }],
                ..Default::default()
            },
        )
        .expect("edit xlsx");

        assert_eq!(edit_rcpt.cells_updated, 1);
        assert!(edit_rcpt.formula_report.zero_errors);
        assert_eq!(
            edit_rcpt.formula_report.evaluated_cells.get("Ledger!B4"),
            Some(&CellValue::Number(1000.0))
        );
        assert!(edit_rcpt.untouched_parts_preserved >= 2);

        // Verify byte-for-byte untouched preservation of chart1.xml and Archive sheet2.xml!
        let after_archive = OoxmlArchive::from_bytes(&edited_bytes).unwrap();
        assert_eq!(
            after_archive.read_entry("xl/charts/chart1.xml").unwrap(),
            sentinel_chart.as_slice(),
            "untouched chart XML must survive surgical edit byte-for-byte!"
        );
        assert_eq!(
            after_archive.read_entry("xl/worksheets/sheet2.xml").unwrap(),
            untouched_sheet2_before.as_slice(),
            "untouched worksheet must survive surgical edit byte-for-byte!"
        );

        let inspected = inspect_xlsx_bytes(&edited_bytes, Some("ledger.xlsx".into())).unwrap();
        assert_eq!(inspected.chart_count, 1);
        assert_eq!(inspected.total_formulas, 1);
        assert!(inspected.doc.plain_text().contains("1000"));

        // CSV round-trip
        let csv_out = xlsx_to_csv(&edited_bytes, Some("Ledger")).expect("xlsx->csv");
        assert!(csv_out.contains("Total,1000"));
        let (from_csv_bytes, csv_rcpt) =
            csv_to_xlsx_bytes(&csv_out, Some("Imported"), None).expect("csv->xlsx");
        assert_eq!(csv_rcpt.sheet_count, 1);
        assert!(validate_xlsx_bytes(&from_csv_bytes).unwrap().valid);

        // Markdown & Pure-Rust PDF -> hayro PNG preview
        let md = xlsx_to_markdown(&edited_bytes).expect("xlsx->md");
        assert!(md.contains("| Total | 1000 |"));
        let (pdf_bytes, pdf_rcpt) =
            xlsx_to_pdf_bytes(&edited_bytes, Some("vermilion_print"), None).expect("xlsx->pdf");
        assert!(pdf_rcpt.pages >= 1);
        let pngs = render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(96.0)).expect("hayro png");
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn slides_font_metric_overflow_solver_and_overlap_detector() {
        let fonts = fonts::FontBundle::load_system().expect("system fonts");
        let dense_bullets: Vec<String> = (1..=12)
            .map(|i| format!("•  Milestone {i}: Deterministic TrueType metric auto-fit keeps every bullet cleanly inside the slide box."))
            .collect();
        let box_pt = SlideBox::new(48.0, 128.0, 864.0, 340.0);
        let fit = fit_paragraphs_to_box(
            &fonts,
            fonts::FontRole::Regular,
            &dense_bullets,
            box_pt,
            10.0,
            6.0,
            22.0,
            9.5,
            1.25,
            6.0,
            false,
        );
        assert!(fit.auto_fitted, "dense bullets should auto-scale down from 22pt");
        assert!(fit.fitted_font_pt < 22.0 && fit.fitted_font_pt >= 9.5);
        assert!(fit.overflow_pt <= 1.0, "expected clean fit, overflow={}", fit.overflow_pt);

        // Verify AABB overlap detector catches colliding text shapes
        let s1 = ParsedShape {
            shape_id: 2,
            name: "Title".into(),
            bounds: SlideBox::new(40.0, 40.0, 400.0, 100.0),
            paragraphs: vec!["Header".into()],
            ..Default::default()
        };
        let s2 = ParsedShape {
            shape_id: 3,
            name: "Body".into(),
            bounds: SlideBox::new(100.0, 90.0, 400.0, 150.0),
            paragraphs: vec!["Overlapping body".into()],
            ..Default::default()
        };
        let overlaps = check_shape_overlaps(0, &[s1, s2]);
        assert_eq!(overlaps.len(), 1);
        assert!(overlaps[0].overlap_area_pt2 > 1000.0);
    }

    #[test]
    fn slides_create_all_layouts_validate_markdown_and_pure_rust_pdf_png_preview() {
        let spec = PptxCreateSpec {
            title: Some("Zenko ZCraft Q4 Executive Deck".into()),
            author: Some("Zenko".into()),
            theme: Some("obsidian_vermilion".into()),
            aspect: Some("16:9".into()),
            slide_numbers: true,
            slides: vec![
                SlideSpec {
                    layout: Some(SlideLayoutKind::Title),
                    kicker: Some("ZENKO ZCRAFT · STAGE 4".into()),
                    title: "Pure-Rust Presentation Engine".into(),
                    subtitle: Some("Deterministic TrueType overflow solver · Zero LibreOffice".into()),
                    notes: Some("Open by highlighting zero Python/LibreOffice dependencies.".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Metrics),
                    title: "Latency & Footprint".into(),
                    metrics: vec![
                        SlideMetric { label: "PPTX Build".into(), value: "3 ms".into(), delta: Some("50x faster".into()) },
                        SlideMetric { label: "Extra Crates".into(), value: "0".into(), delta: Some("Zero bloat".into()) },
                        SlideMetric { label: "Overflow".into(), value: "0 pt".into(), delta: Some("TrueType solved".into()) },
                    ],
                    bullets: vec!["Every text box fits deterministically via ttf-parser glyph widths.".into()],
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::TwoColumn),
                    title: "Architecture Split".into(),
                    left_title: Some("Create & Solve".into()),
                    left_items: vec!["60/30/10 theme tokens".into(), "Binary-search font fitting".into()],
                    right_title: Some("Surgical & Preview".into()),
                    right_items: vec!["SlideMaster byte preservation".into(), "krilla PDF -> hayro PNG".into()],
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Table),
                    title: "Benchmark Matrix".into(),
                    table: Some(SlideTableSpec {
                        headers: vec!["Engine".into(), "Runtime".into(), "Deps".into()],
                        rows: vec![
                            vec!["ZCraft Slides".into(), "Pure Rust".into(), "0 external".into()],
                            vec!["Legacy Stack".into(), "Python + LO".into(), "600 MB+".into()],
                        ],
                    }),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Code),
                    title: "Zero-Bloat Invocation".into(),
                    code: Some("let (pptx, rcpt) = build_pptx_bytes(&spec)?;\nassert!(rcpt.layout_audit.zero_overflows);".into()),
                    bullets: vec!["Single deferred zcraft tool across PDF, DOCX, XLSX, and PPTX.".into()],
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Quote),
                    quote: Some("Zero clipping, zero LibreOffice, and full SlideMaster fidelity.".into()),
                    quote_author: Some("Zenko Architecture".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let (pptx_bytes, rcpt) = build_pptx_bytes(&spec).expect("build pptx");
        assert_eq!(rcpt.slide_count, 6);
        assert_eq!(rcpt.notes_slides, 1);
        assert!(rcpt.layout_audit.zero_overflows, "overflows: {:?}", rcpt.layout_audit.overflows);
        assert!(rcpt.layout_audit.zero_overlaps, "overlaps: {:?}", rcpt.layout_audit.overlaps);

        let val = validate_pptx_bytes(&pptx_bytes).expect("validate pptx");
        assert!(val.valid, "validation errors: {:?}", val.errors);
        assert!(val.layout_audit.zero_overflows);
        assert!(val.layout_audit.zero_overlaps);

        let inspected = inspect_pptx_bytes(&pptx_bytes, Some("deck.pptx".into())).expect("inspect pptx");
        assert_eq!(inspected.slides.len(), 6);
        assert_eq!(inspected.master_count, 1);
        assert_eq!(inspected.layout_count, 1);
        assert!(inspected.slides[0].has_notes);
        assert!(inspected.doc.plain_text().contains("Pure-Rust Presentation Engine"));

        let md = pptx_to_markdown(&pptx_bytes).expect("pptx->md");
        assert!(md.contains("ZCraft Slides"));
        assert!(md.contains("Notes: Open by highlighting"));

        // Pure-Rust PPTX -> krilla PDF -> hayro PNG thumbnail!
        let (pdf_bytes, pdf_rcpt) = pptx_to_pdf_bytes(&pptx_bytes, Some("obsidian_vermilion")).expect("pptx->pdf");
        assert_eq!(pdf_rcpt.pages, 6);
        let pngs = render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(96.0)).expect("hayro png");
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(pngs[0].width_px > pngs[0].height_px, "16:9 slide PNG should be landscape");
    }

    #[test]
    fn slides_surgical_edit_cross_run_template_and_slidemaster_chart_preservation() {
        let (base_bytes, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Client Deck".into()),
            slides: vec![
                SlideSpec {
                    layout: Some(SlideLayoutKind::Title),
                    title: "Proposal for Placeholder".into(),
                    subtitle: Some("Prepared by Zenko".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Bullets),
                    title: "Untouched Slide".into(),
                    bullets: vec!["Must survive byte-for-byte intact.".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build base pptx");

        // Inject synthetic untouched chart + binary media + split-run template placeholder!
        let mut archive = OoxmlArchive::from_bytes(&base_bytes).expect("open pptx");
        let sentinel_chart = b"<c:chartSpace><c:title>Executive Chart</c:title></c:chartSpace>".to_vec();
        let sentinel_media = vec![0x89, 0x50, 0x4E, 0x47, 0xCA, 0xFE, 0xBA, 0xBE];
        archive.write_entry("ppt/charts/chart1.xml", &sentinel_chart).unwrap();
        archive.write_entry("ppt/media/logo.bin", &sentinel_media).unwrap();

        let s1_xml = archive.read_entry_utf8("ppt/slides/slide1.xml").unwrap();
        let split_title = s1_xml.replace(
            "<a:t>Proposal for Placeholder</a:t>",
            "<a:t>Proposal for {{cli</a:t></a:r><a:r><a:t>ent.name}}</a:t>",
        );
        archive.write_entry("ppt/slides/slide1.xml", split_title.as_bytes()).unwrap();

        let master_before = archive.read_entry("ppt/slideMasters/slideMaster1.xml").unwrap().to_vec();
        let theme_before = archive.read_entry("ppt/theme/theme1.xml").unwrap().to_vec();
        let slide2_before = archive.read_entry("ppt/slides/slide2.xml").unwrap().to_vec();
        let seeded_bytes = archive.to_bytes().unwrap();

        // 1. Fill split-run template across Slide 1
        let (filled_bytes, tpl_rcpt) = fill_pptx_template_bytes(
            &seeded_bytes,
            &json!({ "client": { "name": "Apex Robotics" } }),
        )
        .expect("fill pptx template");
        assert_eq!(tpl_rcpt.substitutions, 1);
        assert!(tpl_rcpt.unresolved_keys.is_empty());

        // 2. Surgical edit: update subtitle + add speaker notes + append Slide 3
        let mut notes_map = BTreeMap::new();
        notes_map.insert(0usize, "Updated executive talking points.".to_string());
        let (edited_bytes, edit_rcpt) = edit_pptx_bytes(
            &filled_bytes,
            &PptxEditRequest {
                find: Some("Prepared by Zenko".into()),
                replace: Some("Prepared by Zenko Engineering".into()),
                notes_updates: notes_map,
                add_slides: vec![SlideSpec {
                    layout: Some(SlideLayoutKind::Bullets),
                    title: "Next Steps".into(),
                    bullets: vec!["Approve roadmap".into(), "Launch pilot".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
        .expect("edit pptx");
        assert_eq!(edit_rcpt.slides_added, 1);
        assert_eq!(edit_rcpt.notes_updated, 1);
        assert!(edit_rcpt.untouched_parts_preserved >= 5);

        let val = validate_pptx_bytes(&edited_bytes).expect("validate edited pptx");
        assert!(val.valid, "errors: {:?}", val.errors);
        assert_eq!(val.slide_count, 3);

        let inspected = inspect_pptx_bytes(&edited_bytes, None).unwrap();
        assert_eq!(inspected.chart_count, 1);
        assert_eq!(inspected.media_count, 1);
        assert!(inspected.doc.plain_text().contains("Proposal for Apex Robotics"));
        assert!(inspected.doc.plain_text().contains("Prepared by Zenko Engineering"));
        assert!(inspected.doc.plain_text().contains("Next Steps"));
        assert!(inspected.slides[0].has_notes);

        // Prove byte-for-byte preservation of SlideMaster, Theme, Chart, Media, and untouched Slide 2!
        let final_archive = OoxmlArchive::from_bytes(&edited_bytes).unwrap();
        assert_eq!(final_archive.read_entry("ppt/slideMasters/slideMaster1.xml").unwrap(), master_before.as_slice());
        assert_eq!(final_archive.read_entry("ppt/theme/theme1.xml").unwrap(), theme_before.as_slice());
        assert_eq!(final_archive.read_entry("ppt/charts/chart1.xml").unwrap(), sentinel_chart.as_slice());
        assert_eq!(final_archive.read_entry("ppt/media/logo.bin").unwrap(), sentinel_media.as_slice());
        assert_eq!(final_archive.read_entry("ppt/slides/slide2.xml").unwrap(), slide2_before.as_slice());
    }

    #[test]
    fn stage5_recursive_archive_digest_and_unified_closed_loop_qa_gate() {
        // Build one of every Office/PDF format and pack into a nested ZIP bundle!
        let (pdf_bytes, _) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Q4 Summary".into()),
            markdown: Some("# Q4\n\nAll targets met.".into()),
            ..Default::default()
        })
        .expect("pdf");
        let (docx_bytes, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("MSA".into()),
            markdown: Some("# Terms\n\nNet 30 days.".into()),
            ..Default::default()
        })
        .expect("docx");
        let (xlsx_bytes, _) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("Model".into()),
            sheets: vec![SheetSpec {
                name: "Data".into(),
                headers: vec!["Item".into(), "Val".into()],
                rows: vec![vec![json!("A"), json!(42)], vec![json!("Sum"), json!("=SUM(B2:B2)")]],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("xlsx");
        let (pptx_bytes, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Board Deck".into()),
            slides: vec![SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                title: "Q4 Board Deck".into(),
                subtitle: Some("Pure Rust".into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("pptx");

        // 1. Unified Closed-Loop QA Gate with Page-1 PNG smoke verification on all 4 formats!
        for (ext, buf) in [
            ("pdf", pdf_bytes.as_slice()),
            ("docx", docx_bytes.as_slice()),
            ("xlsx", xlsx_bytes.as_slice()),
            ("pptx", pptx_bytes.as_slice()),
        ] {
            let qa = run_zcraft_qa_gate(ext, buf, ext == "pdf", true).expect("qa gate");
            assert!(qa.passed, "{ext} QA failed: {:?}", qa.errors);
            let min_score = if ext == "pdf" { 95 } else { 100 };
            assert!(
                qa.score_0_100 >= min_score,
                "{ext} expected >= {min_score}/100 score, got {}",
                qa.score_0_100
            );
            assert!(qa.preview_smoke_png_bytes.unwrap_or(0) > 100, "{ext} missing PNG smoke bytes");
        }

        // Verify broken formula workbook fails QA gate with actionable next_actions
        let (bad_xlsx, _) = build_xlsx_bytes(&XlsxCreateSpec {
            sheets: vec![SheetSpec {
                name: "Broken".into(),
                headers: vec!["Expr".into()],
                rows: vec![vec![json!("=10/0")]],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("bad xlsx");
        let bad_qa = run_zcraft_qa_gate("xlsx", &bad_xlsx, false, false).expect("bad qa");
        assert!(!bad_qa.passed);
        assert!(bad_qa.score_0_100 < 70);
        assert!(!bad_qa.next_actions.is_empty());

        // 2. Recursive nested ZIP archive digest (outer.zip -> inner.zip -> docs)
        let mut inner = OoxmlArchive::new();
        inner.write_entry("financials/model.xlsx", &xlsx_bytes).unwrap();
        inner.write_entry("deck/board.pptx", &pptx_bytes).unwrap();
        let inner_zip = inner.to_bytes().unwrap();

        let mut outer = OoxmlArchive::new();
        outer.write_entry("report.pdf", &pdf_bytes).unwrap();
        outer.write_entry("contract.docx", &docx_bytes).unwrap();
        outer.write_entry("notes.md", b"# Bundle Notes\n\nIncludes nested archive.").unwrap();
        outer.write_entry("nested/pack.zip", &inner_zip).unwrap();
        let outer_zip = outer.to_bytes().unwrap();

        let digest = digest_zip_archive_bytes(&outer_zip, None).expect("digest archive");
        assert_eq!(digest.nested_archives, 1);
        assert_eq!(digest.max_depth_reached, 1);
        assert_eq!(digest.total_files, 5);
        assert!(!digest.truncated);
        assert!(digest.entries.iter().any(|e| e.format == "pdf" && e.path == "report.pdf"));
        assert!(digest.entries.iter().any(|e| e.format == "docx" && e.path == "contract.docx"));
        assert!(digest.entries.iter().any(|e| e.format == "xlsx" && e.path == "nested/pack.zip::financials/model.xlsx"));
        assert!(digest.entries.iter().any(|e| e.format == "pptx" && e.path == "nested/pack.zip::deck/board.pptx"));
    }

    #[test]
    fn upgrade_a_ooxml_schema_linter_dump_blueprint_and_atomic_batch_rollback() {
        // 1. Round-trip portable JSON blueprint `dump` across DOCX, XLSX, and PPTX
        let (docx_bytes, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Client Agreement".into()),
            author: Some("Zenko Legal".into()),
            markdown: Some("# Terms\n\nPrepared for {{client}} under Net 30.\n\n| Clause | Owner |\n| --- | --- |\n| SLA | Zenko |".into()),
            ..Default::default()
        })
        .expect("docx");
        let docx_bp = dump_document_blueprint("docx", &docx_bytes).expect("dump docx");
        assert!(docx_bp.schema_report.schema_valid, "faults: {:?}", docx_bp.schema_report.faults);
        assert!(docx_bp.nodes.iter().any(|n| n.selector == "p[0]"));
        assert!(docx_bp.nodes.iter().any(|n| n.selector == "table[0].r[1].c[0]"));
        let replayed_docx_spec: DocxCreateSpec =
            serde_json::from_value(docx_bp.replay_spec).expect("deserialize docx replay_spec");
        let (replayed_docx, _) = build_docx_bytes(&replayed_docx_spec).expect("replay docx");
        assert!(validate_docx_bytes(&replayed_docx).unwrap().valid);

        let (xlsx_bytes, _) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("Budget".into()),
            sheets: vec![SheetSpec {
                name: "Budget".into(),
                headers: vec!["Item".into(), "Cost".into()],
                rows: vec![
                    vec![json!("Compute"), json!(400)],
                    vec![json!("Storage"), json!(100)],
                    vec![json!("Total"), json!("=SUM(B2:B3)")],
                ],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("xlsx");
        let xlsx_bp = dump_document_blueprint("xlsx", &xlsx_bytes).expect("dump xlsx");
        assert!(xlsx_bp.schema_report.schema_valid);
        assert!(xlsx_bp.nodes.iter().any(|n| n.selector == "Budget!B4" && n.kind == "formula"));
        let replayed_xlsx_spec: XlsxCreateSpec =
            serde_json::from_value(xlsx_bp.replay_spec).expect("deserialize xlsx replay_spec");
        let (replayed_xlsx, _) = build_xlsx_bytes(&replayed_xlsx_spec).expect("replay xlsx");
        assert!(validate_xlsx_bytes(&replayed_xlsx).unwrap().valid);

        let (pptx_bytes, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Launch Deck".into()),
            slides: vec![SlideSpec {
                layout: Some(SlideLayoutKind::Bullets),
                title: "Milestones".into(),
                bullets: vec!["Alpha shipped".into(), "GA ready".into()],
                notes: Some("Highlight deterministic QA.".into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("pptx");
        let pptx_bp = dump_document_blueprint("pptx", &pptx_bytes).expect("dump pptx");
        assert!(pptx_bp.schema_report.schema_valid);
        assert!(pptx_bp.nodes.iter().any(|n| n.selector == "slide[0].title"));
        let replayed_pptx_spec: PptxCreateSpec =
            serde_json::from_value(pptx_bp.replay_spec).expect("deserialize pptx replay_spec");
        let (replayed_pptx, _) = build_pptx_bytes(&replayed_pptx_spec).expect("replay pptx");
        assert!(validate_pptx_bytes(&replayed_pptx).unwrap().valid);

        // 2. Atomic multi-op DOCX batch (fill_template + edit_docx + redline_docx) commits cleanly
        let (committed_docx, docx_batch_rcpt) = execute_zcraft_batch(
            "docx",
            &docx_bytes,
            &ZCraftBatchRequest {
                mode: BatchMode::Atomic,
                verify_schema: true,
                ops: vec![
                    ZCraftBatchOp::FillTemplate {
                        variables: json!({ "client": "Hyperion Corp" }),
                    },
                    ZCraftBatchOp::EditDocx(DocxEditRequest {
                        append_paragraph: Some("Governed by New York law.".into()),
                        ..Default::default()
                    }),
                    ZCraftBatchOp::RedlineDocx(DocxRedlineRequest {
                        selector: None,
                        find: Some("Net 30".into()),
                        replace: "Net 15".into(),
                        author: "Zenko Counsel".into(),
                        timestamp_iso: None,
                        comment: Some("Accelerated billing terms.".into()),
                    }),
                ],
            },
        )
        .expect("atomic docx batch");
        assert!(docx_batch_rcpt.committed);
        assert!(!docx_batch_rcpt.rolled_back);
        assert_eq!(docx_batch_rcpt.ops_succeeded, 3);
        assert_eq!(docx_batch_rcpt.ops_failed, 0);
        assert!(docx_batch_rcpt.schema_faults.is_empty());
        assert_eq!(docx_batch_rcpt.qa_score_0_100, 100);
        let inspected_docx = inspect_docx_bytes(&committed_docx, None).unwrap();
        assert!(inspected_docx.doc.plain_text().contains("Hyperion Corp"));
        assert!(inspected_docx.doc.plain_text().contains("Governed by New York law."));
        assert_eq!(
            inspected_docx.tracked_insertions + inspected_docx.tracked_deletions,
            2
        );

        // 3. Atomic XLSX batch rolls back BYTE-FOR-BYTE when `assert_formulas_clean` catches `#DIV/0!`
        let (rolled_xlsx, xlsx_batch_rcpt) = execute_zcraft_batch(
            "xlsx",
            &xlsx_bytes,
            &ZCraftBatchRequest {
                mode: BatchMode::Atomic,
                verify_schema: true,
                ops: vec![
                    ZCraftBatchOp::EditXlsx(XlsxEditRequest {
                        cell_updates: vec![XlsxCellPatch {
                            cell: "Budget!B2".into(),
                            sheet: None,
                            value: json!(900),
                        }],
                        ..Default::default()
                    }),
                    ZCraftBatchOp::EditXlsx(XlsxEditRequest {
                        cell_updates: vec![XlsxCellPatch {
                            cell: "Budget!B3".into(),
                            sheet: None,
                            value: json!("=1/0"),
                        }],
                        ..Default::default()
                    }),
                    ZCraftBatchOp::AssertFormulasClean,
                ],
            },
        )
        .expect("atomic xlsx rollback batch");
        assert!(!xlsx_batch_rcpt.committed);
        assert!(xlsx_batch_rcpt.rolled_back);
        assert_eq!(xlsx_batch_rcpt.ops_succeeded, 2);
        assert_eq!(xlsx_batch_rcpt.ops_failed, 1);
        assert_eq!(
            rolled_xlsx, xlsx_bytes,
            "Atomic batch rollback MUST preserve original bytes byte-for-byte!"
        );

        // 4. OPC/OOXML schema integrity linter catches dangling .rels targets + missing PNG Content-Types Default
        let mut corrupt_arch = OoxmlArchive::from_bytes(&docx_bytes).unwrap();
        let rels = corrupt_arch.read_entry_utf8("word/_rels/document.xml.rels").unwrap();
        let poisoned_rels = rels.replace(
            "</Relationships>",
            r#"<Relationship Id="rId999" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/missing_logo.png"/></Relationships>"#,
        );
        corrupt_arch
            .write_entry("word/_rels/document.xml.rels", poisoned_rels.as_bytes())
            .unwrap();
        corrupt_arch
            .write_entry("word/media/orphan.png", &[0x89, 0x50, 0x4E, 0x47])
            .unwrap();
        let corrupt_bytes = corrupt_arch.to_bytes().unwrap();

        let corrupt_val = validate_docx_bytes(&corrupt_bytes).unwrap();
        assert!(!corrupt_val.valid);
        assert!(corrupt_val
            .schema_faults
            .iter()
            .any(|f| f.kind == OoxmlFaultKind::DanglingRelationship));
        assert!(corrupt_val
            .schema_faults
            .iter()
            .any(|f| f.kind == OoxmlFaultKind::MissingContentTypeDefault));
    }

    #[test]
    fn upgrade_b_native_charts_excel_validations_and_pptx_transitions() {
        let rev_chart = ChartSpec {
            kind: ChartKind::Column,
            title: Some("Quarterly ARR ($k)".into()),
            categories: vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
            series: vec![
                ChartSeries { name: "Actual".into(), values: vec![120.0, 165.0, 210.0, 290.0] },
                ChartSeries { name: "Plan".into(), values: vec![110.0, 150.0, 200.0, 260.0] },
            ],
            show_legend: true,
            show_values: true,
            ..Default::default()
        };
        let pie_chart = ChartSpec {
            kind: ChartKind::Pie,
            title: Some("Channel Mix".into()),
            categories: vec!["Direct".into(), "Partner".into(), "Self-Serve".into()],
            series: vec![ChartSeries { name: "Mix".into(), values: vec![55.0, 25.0, 20.0] }],
            show_legend: true,
            ..Default::default()
        };
        let trend_chart = ChartSpec {
            kind: ChartKind::Area,
            title: Some("Active Agents".into()),
            categories: vec!["Jan".into(), "Feb".into(), "Mar".into(), "Apr".into()],
            series: vec![ChartSeries { name: "Agents".into(), values: vec![40.0, 82.0, 130.0, 215.0] }],
            show_legend: true,
            ..Default::default()
        };

        // 1. Excel workbook with native editable DrawingML chart + `<dataValidations>` dropdown list
        let (xlsx_bytes, x_rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("Q4 Forecast".into()),
            theme: Some("vermilion_print".into()),
            sheets: vec![SheetSpec {
                name: "Forecast".into(),
                headers: vec!["Quarter".into(), "Actual".into(), "Status".into()],
                rows: vec![
                    vec![json!("Q1"), json!(120), json!("Closed")],
                    vec![json!("Q2"), json!(165), json!("Closed")],
                    vec![json!("Q3"), json!(210), json!("Open")],
                    vec![json!("Total"), json!("=SUM(B2:B4)"), json!("Active")],
                ],
                data_validations: vec![DataValidationSpec {
                    range: "C2:C5".into(),
                    options: vec!["Open".into(), "Active".into(), "Closed".into()],
                    allow_blank: false,
                }],
                charts: vec![rev_chart.clone()],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build xlsx with chart & validation");
        assert_eq!(x_rcpt.chart_count, 1);
        assert_eq!(x_rcpt.validation_count, 1);

        let x_val = validate_xlsx_bytes(&xlsx_bytes).expect("validate xlsx");
        assert!(x_val.valid, "xlsx errors: {:?}, faults: {:?}", x_val.errors, x_val.schema_faults);
        assert!(x_val.schema_faults.is_empty());

        let x_arch = OoxmlArchive::from_bytes(&xlsx_bytes).unwrap();
        let sheet1_xml = x_arch.read_entry_utf8("xl/worksheets/sheet1.xml").unwrap();
        assert!(sheet1_xml.contains("<dataValidations count=\"1\">"));
        assert!(sheet1_xml.contains("Open,Active,Closed"));
        assert!(sheet1_xml.contains("<drawing r:id=\"rIdDraw1\"/>"));
        assert!(x_arch.contains("xl/charts/chart1.xml"));
        assert!(x_arch.contains("xl/drawings/drawing1.xml"));

        // Verify XLSX -> PDF -> PNG renders the chart cleanly!
        let (x_pdf, x_pdf_rcpt) = xlsx_to_pdf_bytes(&xlsx_bytes, Some("vermilion_print"), None).unwrap();
        assert!(x_pdf_rcpt.pages >= 1);
        let x_pngs = render_pdf_pages_to_png(x_pdf, Some("1"), Some(96.0)).unwrap();
        assert!(x_pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. PowerPoint deck with native editable Column/Pie/Area charts + Fade & Office 365 Morph transitions
        let (pptx_bytes, p_rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Board Review".into()),
            theme: Some("obsidian_vermilion".into()),
            default_transition: Some(SlideTransitionKind::Fade),
            slides: vec![
                SlideSpec {
                    layout: Some(SlideLayoutKind::Chart),
                    title: "Revenue Growth".into(),
                    chart: Some(rev_chart.clone()),
                    bullets: vec!["Exceeded Q4 plan by 11.5%.".into(), "Zero churn in enterprise tier.".into()],
                    transition: Some(SlideTransitionKind::Morph),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Chart),
                    title: "Distribution & Momentum".into(),
                    chart: Some(pie_chart),
                    transition: Some(SlideTransitionKind::Push),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Chart),
                    title: "Agent Adoption".into(),
                    chart: Some(trend_chart),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build pptx with charts & transitions");
        assert_eq!(p_rcpt.chart_count, 3);
        let p_val = validate_pptx_bytes(&pptx_bytes).expect("validate pptx");
        assert!(p_val.valid, "pptx errors: {:?}, faults: {:?}", p_val.errors, p_val.schema_faults);
        assert!(p_val.schema_faults.is_empty());

        let parsed_deck = parse_pptx_deck(&pptx_bytes).unwrap();
        assert_eq!(parsed_deck.slides[0].charts.len(), 1);
        assert_eq!(parsed_deck.slides[0].charts[0].chart.kind, ChartKind::Column);
        assert_eq!(parsed_deck.slides[0].transition.as_deref(), Some("morph"));
        assert_eq!(parsed_deck.slides[1].charts[0].chart.kind, ChartKind::Pie);
        assert_eq!(parsed_deck.slides[1].transition.as_deref(), Some("push"));
        assert_eq!(parsed_deck.slides[2].charts[0].chart.kind, ChartKind::Area);
        assert_eq!(parsed_deck.slides[2].transition.as_deref(), Some("fade"));

        // Verify PPTX -> krilla PDF -> hayro PNG rasterizes every native chart cleanly!
        let (p_pdf, p_pdf_rcpt) = pptx_to_pdf_bytes(&pptx_bytes, Some("obsidian_vermilion")).unwrap();
        assert_eq!(p_pdf_rcpt.pages, 3);
        let p_pngs = render_pdf_pages_to_png(p_pdf, Some("1-3"), Some(96.0)).unwrap();
        assert_eq!(p_pngs.len(), 3);
        for png in &p_pngs {
            assert!(png.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }

        // 3. Direct PDF report with native ZCraftBlock::Chart renders cleanly
        let (rep_pdf, rep_rcpt) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Charted PDF Report".into()),
            blocks: vec![
                ZCraftBlock::Heading { level: 1, text: "Revenue Trajectory".into() },
                ZCraftBlock::Chart { chart: rev_chart },
            ],
            ..Default::default()
        })
        .expect("build pdf with chart");
        assert!(rep_rcpt.pages >= 1);
        assert!(validate_pdf_bytes(&rep_pdf, true).unwrap().valid);
    }

    #[test]
    fn upgrade_c_svg_to_native_drawingml_shapes_and_pdf_png_preview() {
        let arch_svg = r##"
<svg viewBox="0 0 800 360" xmlns="http://www.w3.org/2000/svg">
  <g transform="translate(20, 20)">
    <rect x="0" y="60" width="180" height="90" rx="12" fill="theme:surface" stroke="theme:accent" stroke-width="2"/>
    <text x="90" y="112" font-size="16" font-weight="bold" text-anchor="middle" fill="theme:ink">Zenko Core</text>
    <line x1="180" y1="105" x2="290" y2="105" stroke="theme:accent" stroke-width="2.5" marker-end="url(#arrow)"/>
    <circle cx="360" cy="105" r="56" fill="theme:accent" stroke="theme:ink" stroke-width="1.5"/>
    <text x="360" y="110" font-size="14" font-weight="bold" text-anchor="middle" fill="white">ZCraft</text>
    <line x1="416" y1="105" x2="520" y2="105" stroke="theme:accent" stroke-width="2.5" data-arrow="true"/>
    <polygon points="520,105 610,55 700,105 610,155" fill="theme:surface" stroke="theme:border" stroke-width="2"/>
    <text x="610" y="110" font-size="14" text-anchor="middle" fill="theme:ink">OOXML</text>
    <path d="M 90 170 Q 360 250 610 170" fill="none" stroke="theme:muted" stroke-width="2"/>
  </g>
</svg>
"##;

        let (pptx_bytes, rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("SVG Vector Architecture Deck".into()),
            theme: Some("obsidian_vermilion".into()),
            slides: vec![SlideSpec {
                layout: Some(SlideLayoutKind::SvgCanvas),
                title: "Native Editable Vector Pipeline".into(),
                svg: Some(arch_svg.to_string()),
                bullets: vec![
                    "Compiled directly to DrawingML shapes".into(),
                    "Every node & arrow editable in PowerPoint".into(),
                ],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build pptx with svg");

        assert!(
            rcpt.svg_elements_compiled >= 9,
            "expected >=9 compiled SVG primitives, got {}",
            rcpt.svg_elements_compiled
        );

        let val = validate_pptx_bytes(&pptx_bytes).expect("validate svg pptx");
        assert!(val.valid, "errors: {:?}, faults: {:?}", val.errors, val.schema_faults);
        assert!(val.schema_faults.is_empty());

        // Inspect actual PPTX XML to prove native DrawingML shapes (`roundRect`, `ellipse`, `<p:cxnSp>`, `<a:custGeom>`)!
        let arch = OoxmlArchive::from_bytes(&pptx_bytes).unwrap();
        let s1_xml = arch.read_entry_utf8("ppt/slides/slide1.xml").unwrap();
        assert!(s1_xml.contains(r#"prst="roundRect""#), "missing native roundRect");
        assert!(s1_xml.contains(r#"prst="ellipse""#), "missing native ellipse");
        assert!(s1_xml.contains("<p:cxnSp>"), "missing native connector line");
        assert!(s1_xml.contains(r#"<a:tailEnd type="triangle""#), "missing connector arrowhead");
        assert!(s1_xml.contains("<a:custGeom>"), "missing native custGeom polygon/path");

        // Verify parsed deck sees connectors, ellipse, and custom polygons cleanly
        let deck = parse_pptx_deck(&pptx_bytes).unwrap();
        assert!(deck.slides[0].shapes.iter().any(|s| s.is_connector && s.arrow_end));
        assert!(deck.slides[0].shapes.iter().any(|s| s.geom_kind.as_deref() == Some("ellipse")));
        assert!(deck.slides[0].shapes.iter().any(|s| !s.custom_points.is_empty()));

        // Verify pure-Rust PPTX -> krilla PDF -> hayro PNG preview renders cleanly!
        let (pdf_bytes, pdf_rcpt) = pptx_to_pdf_bytes(&pptx_bytes, Some("obsidian_vermilion")).unwrap();
        assert_eq!(pdf_rcpt.pages, 1);
        let pngs = render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(96.0)).unwrap();
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn upgrade_d_unified_markdown_ingestion_epub_ipynb_html_rss_eml_exif_and_chunking() {
        // 1. EPUB e-book (built with OoxmlArchive: container.xml + OPF spine + 2 XHTML chapters)
        let mut epub = OoxmlArchive::new();
        epub.write_entry(
            "META-INF/container.xml",
            br#"<?xml version="1.0"?><container version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ).unwrap();
        epub.write_entry(
            "OEBPS/content.opf",
            br#"<?xml version="1.0"?><package><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Zenko Field Guide</dc:title><dc:creator>Zenko Labs</dc:creator></metadata><manifest><item id="ch1" href="ch1.xhtml"/><item id="ch2" href="ch2.xhtml"/></manifest><spine><itemref idref="ch1"/><itemref idref="ch2"/></spine></package>"#,
        ).unwrap();
        epub.write_entry(
            "OEBPS/ch1.xhtml",
            br#"<html><body><h1>Chapter 1</h1><p>Welcome to <strong>pure-Rust</strong> ingestion.</p></body></html>"#,
        ).unwrap();
        epub.write_entry(
            "OEBPS/ch2.xhtml",
            br#"<html><body><h2>Chapter 2</h2><ul><li>Zero regex</li><li>Bounded chunks</li></ul></body></html>"#,
        ).unwrap();
        let epub_bytes = epub.to_bytes().unwrap();
        let epub_res = convert_bytes_to_markdown("guide.epub", &epub_bytes, 0, None).unwrap();
        assert_eq!(epub_res.converter, "epub");
        assert_eq!(epub_res.title.as_deref(), Some("Zenko Field Guide"));
        assert!(epub_res.markdown.contains("# Chapter 1"));
        assert!(epub_res.markdown.contains("**pure-Rust**"));
        assert!(epub_res.markdown.contains("- Zero regex"));

        // 2. Jupyter `.ipynb` notebook (markdown + code + text output + ignored base64 image)
        let nb_json = json!({
            "metadata": { "kernelspec": { "language": "python" } },
            "cells": [
                { "cell_type": "markdown", "source": ["# Experiment 1\n", "Evaluating throughput."] },
                {
                    "cell_type": "code",
                    "source": ["x = 21 * 2\n", "print(x)"],
                    "outputs": [
                        { "output_type": "stream", "text": ["42\n"] },
                        { "output_type": "display_data", "data": { "image/png": "iVBORw0KGgoAAAANSUhEUg==" } }
                    ]
                }
            ]
        });
        let nb_res = convert_bytes_to_markdown(
            "analysis.ipynb",
            serde_json::to_string(&nb_json).unwrap().as_bytes(),
            0,
            None,
        )
        .unwrap();
        assert_eq!(nb_res.converter, "ipynb");
        assert!(nb_res.markdown.contains("```python\nx = 21 * 2\nprint(x)\n```"));
        assert!(nb_res.markdown.contains("42"));
        assert!(!nb_res.markdown.contains("iVBORw0K"));

        // 3. HTML page -> clean Markdown (strips <script>/<style>, preserves table & links)
        let html = br#"<html><head><title>Spec</title><style>body{color:red}</style><script>alert(1)</script></head><body><h1>API</h1><p>Read <a href="https://zenko.dev">docs</a>.</p><table><tr><th>Key</th><th>Val</th></tr><tr><td>Mode</td><td>Fast</td></tr></table></body></html>"#;
        let html_res = convert_bytes_to_markdown("page.html", html, 0, None).unwrap();
        assert_eq!(html_res.converter, "html");
        assert_eq!(html_res.title.as_deref(), Some("Spec"));
        assert!(!html_res.markdown.contains("alert(1)"));
        assert!(html_res.markdown.contains("[docs](https://zenko.dev)"));
        assert!(html_res.markdown.contains("| Mode | Fast |"));

        // 4. RSS 2.0 feed -> structured digest
        let rss = br#"<?xml version="1.0"?><rss version="2.0"><channel><title>Zenko Release Feed</title><item><title>v0.1.246</title><link>https://zenko.dev/r/246</link><pubDate>Mon, 21 Dec 2026</pubDate><description>Unified <b>Markdown</b> hub.</description></item></channel></rss>"#;
        let rss_res = convert_bytes_to_markdown("releases.rss", rss, 0, None).unwrap();
        assert_eq!(rss_res.converter, "rss_atom");
        assert!(rss_res.markdown.contains("# Zenko Release Feed"));
        assert!(rss_res.markdown.contains("## [v0.1.246](https://zenko.dev/r/246)"));

        // 5. RFC-5322 `.eml` email with multipart + quoted-printable
        let eml = concat!(
            "From: alice@zenko.dev\r\n",
            "To: bob@zenko.dev\r\n",
            "Subject: Q4 Sign-Off\r\n",
            "Content-Type: multipart/alternative; boundary=\"zbound\"\r\n",
            "\r\n",
            "--zbound\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "Content-Transfer-Encoding: quoted-printable\r\n",
            "\r\n",
            "Budget approved =3D 100%.\r\n",
            "--zbound--\r\n"
        );
        let eml_res = convert_bytes_to_markdown("note.eml", eml.as_bytes(), 0, None).unwrap();
        assert_eq!(eml_res.converter, "eml");
        assert_eq!(eml_res.title.as_deref(), Some("Q4 Sign-Off"));
        assert!(eml_res.markdown.contains("Budget approved = 100%."));

        // 6. Binary PNG IHDR + tEXt metadata & synthetic JPEG SOF0 + EXIF TIFF IFD0 Make/Model!
        let (pdf_b, _) = build_pdf_bytes(&PdfCreateSpec {
            markdown: Some("# Hi".into()),
            ..Default::default()
        })
        .unwrap();
        let rendered_png = render_pdf_pages_to_png(pdf_b, Some("1"), Some(72.0)).unwrap();
        let png_meta = convert_bytes_to_markdown("slide.png", &rendered_png[0].png_bytes, 0, None).unwrap();
        assert_eq!(png_meta.converter, "image_meta");
        assert_eq!(png_meta.format, "png");
        assert!(png_meta.metadata.contains_key("width_px"));

        // Build minimal JPEG with APP1 Exif (little-endian TIFF IFD0: Make="ZenkoCam") + SOF0 640x480
        let mut jpeg: Vec<u8> = vec![0xFF, 0xD8];
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II"); // little endian
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
        // Entry: tag 0x010F (Make), type 2 (ASCII), count 9 ("ZenkoCam\0"), offset = 8 + 2 + 12 + 4 = 26
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&9u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        tiff.extend_from_slice(b"ZenkoCam\0");
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(&app1);
        // SOF0 640x480
        jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        jpeg.extend_from_slice(&480u16.to_be_bytes());
        jpeg.extend_from_slice(&640u16.to_be_bytes());
        jpeg.extend_from_slice(&[0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);

        let jpg_meta = convert_bytes_to_markdown("photo.jpg", &jpeg, 0, None).unwrap();
        assert_eq!(jpg_meta.format, "jpeg");
        assert_eq!(jpg_meta.metadata.get("width_px").map(String::as_str), Some("640"));
        assert_eq!(jpg_meta.metadata.get("height_px").map(String::as_str), Some("480"));
        assert_eq!(jpg_meta.metadata.get("exif_make").map(String::as_str), Some("ZenkoCam"));

        // 7. Bounded chunked reading (`offset_chars` + `max_chars`)
        let long_text = "A".repeat(400) + &"B".repeat(400);
        let c1 = convert_bytes_to_markdown("big.txt", long_text.as_bytes(), 0, Some(300)).unwrap();
        assert!(c1.truncated);
        assert_eq!(c1.returned_chars, 300);
        assert_eq!(c1.next_offset_chars, Some(300));
        let c2 = convert_bytes_to_markdown("big.txt", long_text.as_bytes(), 300, Some(600)).unwrap();
        assert!(!c2.truncated);
        assert_eq!(c2.returned_chars, 500);

        // 8. Verify Heckbert 1-2-5 nice-number axis scaling, Rgb8 hex round-trip, & named SVG colors
        assert_eq!(nice_axis_ceil(290.0, 4), 400.0);
        assert_eq!(nice_axis_ceil(18.0, 4), 20.0);
        assert_eq!(nice_axis_ceil(0.0, 4), 10.0);
        let c = constants::Rgb8::from_hex("#ea5829").unwrap();
        assert_eq!(c.to_hex(), "EA5829");
        assert_eq!(constants::Rgb8::from_hex("#fff").unwrap().to_hex(), "FFFFFF");
        assert!(lookup_svg_named_color("crimson").is_some());
        assert!(is_extended_ingest_ext("epub"));
        assert!(is_convertible_to_md_ext("ipynb"));
    }

    #[test]
    fn wave1_spatial_pdf_xycut_artifacts_tables_scanned_and_rag_chunks() {
        // Build a synthetic 3-page PDF using lopdf directly to test EVERY Marker-inspired spatial algorithm:
        // - Page 1: Running header ("ACME Q4 REPORT"), 20pt H1 Title, 2-column body (intentionally interleaved
        //   out-of-order in raw PDF stream to prove XY-Cut recovers true left-then-right reading order!),
        //   plus footer ("Page 1 / 3").
        // - Page 2: Running header, 14pt H2 Table Section, 3x3 aligned tabular spans, footer ("Page 2 / 3").
        // - Page 3: Pure scanned image XObject with 0 text -> must trigger `needs_vision_ocr_pages: [3]`!
        let mut doc = LopdfDoc::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
            (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
            (b"BaseFont".to_vec(), Object::Name(b"Helvetica".to_vec())),
        ]));
        let img_id = doc.add_object(Stream::new(
            Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"XObject".to_vec())),
                (b"Subtype".to_vec(), Object::Name(b"Image".to_vec())),
                (b"Width".to_vec(), Object::Integer(2)),
                (b"Height".to_vec(), Object::Integer(2)),
                (b"ColorSpace".to_vec(), Object::Name(b"DeviceRGB".to_vec())),
                (b"BitsPerComponent".to_vec(), Object::Integer(8)),
            ]),
            vec![0u8; 12],
        ));
        let resources_id = doc.add_object(Dictionary::from_iter([
            (
                b"Font".to_vec(),
                Object::Dictionary(Dictionary::from_iter([(b"F1".to_vec(), Object::Reference(font_id))])),
            ),
            (
                b"XObject".to_vec(),
                Object::Dictionary(Dictionary::from_iter([(b"Im1".to_vec(), Object::Reference(img_id))])),
            ),
        ]));

        // Page 1: Interleave left & right column lines in raw stream!
        let p1_stream = concat!(
            "BT /F1 9 Tf 1 0 0 1 54 765 Tm (ACME Q4 REPORT) Tj ET\n",
            "BT /F1 20 Tf 1 0 0 1 54 700 Tm (Quarterly Engineering Review) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 640 Tm (LEFT_COL_LINE_1 Alpha system) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 330 640 Tm (RIGHT_COL_LINE_1 Beta metrics) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 622 Tm (LEFT_COL_LINE_2 stays together) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 330 622 Tm (RIGHT_COL_LINE_2 stays together) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 604 Tm (LEFT_COL_LINE_3 ends column one) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 330 604 Tm (RIGHT_COL_LINE_3 ends column two) Tj ET\n",
            "BT /F1 9 Tf 1 0 0 1 260 28 Tm (Page 1 / 3) Tj ET\n"
        );
        // Page 2: Repeating header/footer + H2 + 3-column table!
        let p2_stream = concat!(
            "BT /F1 9 Tf 1 0 0 1 54 765 Tm (ACME Q4 REPORT) Tj ET\n",
            "BT /F1 14 Tf 1 0 0 1 54 700 Tm (Performance Summary) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 650 Tm (Metric) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 240 650 Tm (Target) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 400 650 Tm (Actual) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 630 Tm (Latency) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 240 630 Tm (50ms) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 400 630 Tm (12ms) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 54 610 Tm (Accuracy) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 240 610 Tm (95%) Tj ET\n",
            "BT /F1 10 Tf 1 0 0 1 400 610 Tm (99%) Tj ET\n",
            "BT /F1 9 Tf 1 0 0 1 260 28 Tm (Page 2 / 3) Tj ET\n"
        );
        // Page 3: Pure scanned image XObject (0 text!)
        let p3_stream = "q 400 0 0 400 100 200 cm /Im1 Do Q\n";

        let mut kids = Vec::new();
        for s in [p1_stream, p2_stream, p3_stream] {
            let cid = doc.add_object(Stream::new(Dictionary::new(), s.as_bytes().to_vec()));
            let pid = doc.add_object(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Page".to_vec())),
                (b"Parent".to_vec(), Object::Reference(pages_id)),
                (
                    b"MediaBox".to_vec(),
                    Object::Array(vec![
                        Object::Integer(0),
                        Object::Integer(0),
                        Object::Integer(612),
                        Object::Integer(792),
                    ]),
                ),
                (b"Resources".to_vec(), Object::Reference(resources_id)),
                (b"Contents".to_vec(), Object::Reference(cid)),
            ]));
            kids.push(Object::Reference(pid));
        }

        doc.objects.insert(
            pages_id,
            Object::Dictionary(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Pages".to_vec())),
                (b"Kids".to_vec(), Object::Array(kids)),
                (b"Count".to_vec(), Object::Integer(3)),
            ])),
        );
        let catalog_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Catalog".to_vec())),
            (b"Pages".to_vec(), Object::Reference(pages_id)),
        ]));
        doc.trailer.set(b"Root", Object::Reference(catalog_id));
        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).unwrap();

        let report = extract_pdf_spatial(&pdf_bytes, &PdfSpatialOptions::default())
            .expect("spatial pdf extraction");

        // 1. Multi-column XY-Cut reading order: ALL LEFT_COL lines must precede RIGHT_COL lines!
        assert_eq!(report.multi_column_pages, vec![1]);
        let left3 = report.markdown.find("LEFT_COL_LINE_3").expect("left3");
        let right1 = report.markdown.find("RIGHT_COL_LINE_1").expect("right1");
        assert!(
            left3 < right1,
            "XY-Cut must finish left column before right column!\n{}",
            report.markdown
        );

        // 2. Running header ("ACME Q4 REPORT") & page numbers ("Page N / 3") stripped cleanly!
        assert!(report.artifacts_stripped >= 4, "artifacts={}", report.artifacts_stripped);
        assert!(!report.markdown.contains("ACME Q4 REPORT"));
        assert!(!report.markdown.contains("Page 1 / 3"));

        // 3. Font-size heading hierarchy inferred (`# Quarterly Engineering Review`, `## Performance Summary`)
        assert!(report.markdown.contains("# Quarterly Engineering Review"));
        assert!(report.markdown.contains("## Performance Summary"));

        // 4. Coordinate-cluster table reconstructed as clean GFM table!
        assert_eq!(report.tables_reconstructed, 1);
        assert!(report.markdown.contains("| Metric | Target | Actual |"));
        assert!(report.markdown.contains("| Latency | 50ms | 12ms |"));

        // 5. Scanned image-only Page 3 flagged for Vision LLM escalation!
        assert_eq!(report.needs_vision_ocr_pages, vec![3]);

        // 6. Heading-aware grounded RAG chunks emitted cleanly!
        assert!(report.chunks.len() >= 2);
        assert!(report
            .chunks
            .iter()
            .any(|c| c.heading_path.iter().any(|h| h.contains("Performance Summary"))
                && c.page_start == 2
                && c.bbox.w > 100.0));
    }

    #[test]
    fn wave2_rich_inline_spans_toc_bookmarks_checkboxes_and_data_templates() {
        // 1. Unit-test zero-regex inline span parser (bold, italic, code, strike, safe links, footnotes, snake_case safety)
        let spans = parse_inline_spans(
            "Use **bold**, *italic*, `cargo_test`, ~~legacy~~, [Zenko Docs](https://zenko.dev), [bad](javascript:alert(1)), and ref[^1] on my_snake_var.",
            InlineStyle::default(),
        );
        assert!(spans.iter().any(|s| s.style.bold && s.text == "bold"));
        assert!(spans.iter().any(|s| s.style.italic && s.text == "italic"));
        assert!(spans.iter().any(|s| s.style.code && s.text == "cargo_test"));
        assert!(spans.iter().any(|s| s.style.strike && s.text == "legacy"));
        assert!(spans.iter().any(|s| {
            s.style.link_url.as_deref() == Some("https://zenko.dev") && s.text == "Zenko Docs"
        }));
        assert!(
            !spans
                .iter()
                .any(|s| s.style.link_url.as_deref().is_some_and(|u| u.starts_with("javascript:"))),
            "unsafe URI scheme must be stripped"
        );
        assert!(spans.iter().any(|s| s.style.superscript && s.text == "[1]"));
        assert!(spans.iter().any(|s| !s.style.italic && s.text.contains("my_snake_var")));

        // 2. Compile full publication PDF with cover_page + 2-pass TOC + bookmarks + clickable links + checkboxes + footnotes + variables + landscape A4 + asymmetric margins + custom footer!
        let md = r#"
# Executive Summary

Prepared for **{{client}}** using *pure Rust* and `krilla` without ~~Chromium~~ headless bloat[^1]. See [Zenko Portal](https://zenko.dev) for live telemetry.

## Release Checklist

- [x] **Wave 1** Spatial XY-Cut & RAG chunks shipped
- [x] **Wave 2** Inline rich text, `toc: true`, and clickable URI links
- [ ] Wave 3 OpenPDF toolkit

## Line Items

{{#each items}}
- **{{name}}**: `{{amount}}`
{{/each}}

<!-- pagebreak -->

# Financial Breakdown

| Item | Notes | Status |
| --- | --- | --- |
| Core Engine | Uses `krilla` + **TrueType** | [Active](https://zenko.dev/status) |

[^1]: Verified with zero Node.js, Python, or Chromium dependencies.
"#;

        let spec = PdfCreateSpec {
            title: Some("Q4 Report — {{client}}".into()),
            subtitle: Some("Automated Data-Driven Publication PDF".into()),
            author: Some("Zenko ZCraft".into()),
            subject: Some("Wave 2 Verification".into()),
            header_text: Some("{{client}} Confidential".into()),
            footer_text: Some("{{client}}  ·  Page {{page}} / {{total}}".into()),
            theme: Some("vermilion_print".into()),
            page_size: Some("a4".into()),
            orientation: Some("landscape".into()),
            margins: Some(PdfMargins {
                top: 48.0,
                right: 42.0,
                bottom: 48.0,
                left: 60.0,
            }),
            page_numbers: true,
            toc: true,
            cover_page: true,
            markdown: Some(md.into()),
            variables: Some(json!({
                "client": "Orion Aerospace",
                "items": [
                    { "name": "PDF Engine", "amount": "$0/mo" },
                    { "name": "Office Suite", "amount": "$0/mo" }
                ]
            })),
            ..Default::default()
        };

        let (pdf_bytes, rcpt) = build_pdf_bytes(&spec).expect("build wave2 pdf");
        // Cover (1) + TOC (1) + Body (2 pages due to pagebreak) = 4 pages!
        assert_eq!(rcpt.pages, 4, "expected cover + toc + 2 body pages");
        assert_eq!(rcpt.bookmarks_count, 4, "4 headings in native PDF Outline");
        assert_eq!(rcpt.toc_entries, 4, "4 entries in 2-pass TOC");
        assert!(
            rcpt.links_count >= 6,
            "expected 4 TOC internal jumps + >=2 clickable URI links, got {}",
            rcpt.links_count
        );

        // Verify structural PDF integrity, Outlines catalog entry, URI annotations, landscape dimensions & rendered PNG!
        let doc = LopdfDoc::load_mem(&pdf_bytes).expect("lopdf load");
        let root_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        let catalog = doc.get_dictionary(root_id).unwrap();
        assert!(
            catalog.get(b"Outlines").is_ok(),
            "native PDF /Outlines bookmark tree must be embedded in Catalog"
        );
        let raw_ascii = String::from_utf8_lossy(&pdf_bytes);
        assert!(
            raw_ascii.contains("https://zenko.dev"),
            "clickable URI link action must be present in PDF"
        );

        // Check landscape A4 orientation (width ~841.89 > height ~595.28)
        let inspected = inspect_pdf_bytes(&pdf_bytes, None).expect("inspect wave2 pdf");
        assert!(inspected.pages[0].width_pt > inspected.pages[0].height_pt);
        let text = inspected.plain_text();
        assert!(text.contains("Orion Aerospace"), "variables must render in title/body");
        assert!(text.contains("Table of Contents"));
        assert!(text.contains("PDF Engine"));
        assert!(!text.contains("{{client}}"));

        // Verify pure-Rust hayro PNG rasterization succeeds on Cover + TOC + Body
        let pngs = render_pdf_pages_to_png(pdf_bytes, Some("1-3"), Some(96.0)).expect("hayro png");
        assert_eq!(pngs.len(), 3);

        // 3. Also verify data-driven `variables` directly inside `create_docx` and `create_pptx`!
        let (docx_bytes, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Brief for {{client}}".into()),
            markdown: Some("# Checklist\n\n- [x] Done for {{client}}\n- [ ] Next step".into()),
            variables: Some(json!({ "client": "Helios Labs" })),
            ..Default::default()
        })
        .expect("docx with variables");
        let docx_md = docx_to_markdown(&docx_bytes).expect("docx_to_markdown");
        assert!(docx_md.contains("Helios Labs"));
        assert!(!docx_md.contains("{{client}}"));

        let (pptx_bytes, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Deck for {{client}}".into()),
            markdown: Some("# {{client}} Roadmap\n\n- [x] Pure Rust\n- [ ] Ship v0.1.250".into()),
            variables: Some(json!({ "client": "Helios Labs" })),
            ..Default::default()
        })
        .expect("pptx with variables");
        let pptx_md = pptx_to_markdown(&pptx_bytes).expect("pptx_to_markdown");
        assert!(pptx_md.contains("Helios Labs"));
        assert!(!pptx_md.contains("{{client}}"));
    }

    #[test]
    fn wave3_openpdf_toolkit_organize_compress_redact_images_stamp_and_sanitize() {
        // Build a synthetic 3-page uncompressed PDF with sensitive Info metadata & secret token
        let mut doc = LopdfDoc::with_version("1.7");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
            (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
            (b"BaseFont".to_vec(), Object::Name(b"Helvetica".to_vec())),
        ]));
        let resources_id = doc.add_object(Dictionary::from_iter([(
            b"Font".to_vec(),
            Object::Dictionary(Dictionary::from_iter([(
                b"F1".to_vec(),
                Object::Reference(font_id),
            )])),
        )]));

        let repeated_padding = "Revenue report line item for Q4 verification. ".repeat(25);
        let streams = [
            format!("BT /F1 12 Tf 54 720 Td (PAGE_ONE SSN 123-45-6789 {repeated_padding}) Tj ET\n"),
            format!("BT /F1 12 Tf 54 720 Td (PAGE_TWO SecretProjectAlpha {repeated_padding}) Tj ET\n"),
            format!("BT /F1 12 Tf 54 720 Td (PAGE_THREE Public Summary {repeated_padding}) Tj ET\n"),
        ];
        let mut kids = Vec::new();
        for s in streams {
            let cid = doc.add_object(Stream::new(Dictionary::new(), s.into_bytes()));
            let pid = doc.add_object(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Page".to_vec())),
                (b"Parent".to_vec(), Object::Reference(pages_id)),
                (
                    b"MediaBox".to_vec(),
                    Object::Array(vec![
                        Object::Integer(0),
                        Object::Integer(0),
                        Object::Integer(612),
                        Object::Integer(792),
                    ]),
                ),
                (b"Resources".to_vec(), Object::Reference(resources_id)),
                (b"Contents".to_vec(), Object::Reference(cid)),
            ]));
            kids.push(Object::Reference(pid));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Pages".to_vec())),
                (b"Kids".to_vec(), Object::Array(kids)),
                (b"Count".to_vec(), Object::Integer(3)),
            ])),
        );
        let xmp_id = doc.add_object(Stream::new(
            Dictionary::from_iter([(b"Type".to_vec(), Object::Name(b"Metadata".to_vec()))]),
            b"<x:xmpmeta>Hidden Creator Tool</x:xmpmeta>".to_vec(),
        ));
        let catalog_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Catalog".to_vec())),
            (b"Pages".to_vec(), Object::Reference(pages_id)),
            (b"Metadata".to_vec(), Object::Reference(xmp_id)),
            (b"OpenAction".to_vec(), Object::Dictionary(Dictionary::new())),
        ]));
        let info_id = doc.add_object(Dictionary::from_iter([
            (b"Title".to_vec(), Object::String(b"Report SecretProjectAlpha".to_vec(), StringFormat::Literal)),
            (b"Author".to_vec(), Object::String(b"Jane Doe".to_vec(), StringFormat::Literal)),
            (b"Creator".to_vec(), Object::String(b"Internal Tool".to_vec(), StringFormat::Literal)),
        ]));
        doc.trailer.set(b"Root", Object::Reference(catalog_id));
        doc.trailer.set(b"Info", Object::Reference(info_id));
        let mut raw_pdf = Vec::new();
        doc.save_to(&mut raw_pdf).unwrap();

        // 1. Compress: uncompressed streams shrink substantially via FlateDecode
        let (compressed, comp_rcpt) = compress_pdf_bytes(&raw_pdf, false).expect("compress");
        assert!(comp_rcpt.streams_compressed >= 3);
        assert!(comp_rcpt.after_bytes < comp_rcpt.before_bytes);
        assert!(comp_rcpt.savings_pct > 20.0, "savings={}", comp_rcpt.savings_pct);

        // 2. Destructive Redact: scrub SSN + SecretProjectAlpha from BOTH content streams & Info!
        let (redacted, red_rcpt) = redact_pdf_bytes(
            &compressed,
            &["123-45-6789".into(), "secretprojectalpha".into()],
            Some("[REDACTED]"),
            true,
        )
        .expect("redact");
        assert_eq!(red_rcpt.pages_modified, 2);
        assert_eq!(red_rcpt.info_fields_scrubbed, 1);
        let red_inspected = inspect_pdf_bytes(&redacted, None).expect("inspect redacted");
        let red_text = red_inspected.plain_text();
        assert!(!red_text.contains("123-45-6789"));
        assert!(!red_text.contains("SecretProjectAlpha"));
        assert!(red_text.contains("[REDACTED]"));
        assert!(!red_inspected.metadata.title.unwrap_or_default().contains("SecretProjectAlpha"));

        // 3. Organize: reorder [3, 1], delete page 2, rotate page 1 by 90 deg
        let mut rots = BTreeMap::new();
        rots.insert(1u32, 90i64);
        let (organized, org_rcpt) =
            organize_pdf_bytes(&redacted, Some(&[3, 1]), &rots, &[2]).expect("organize");
        assert_eq!(org_rcpt.output_pages, 2);
        assert_eq!(org_rcpt.rotated_pages, 1);
        assert_eq!(org_rcpt.deleted_pages, 1);
        let org_doc = LopdfDoc::load_mem(&organized).expect("load organized");
        assert!(org_doc.extract_text(&[1]).unwrap_or_default().contains("PAGE_THREE"));
        assert!(org_doc.extract_text(&[2]).unwrap_or_default().contains("PAGE_ONE"));
        let p2_id = *org_doc.get_pages().get(&2).unwrap();
        assert_eq!(
            org_doc.get_dictionary(p2_id).unwrap().get(b"Rotate").unwrap().as_i64().unwrap(),
            90
        );

        // 4. Stamp: Bates numbering EXH-0001..EXH-0002 + header + page numbers
        let (stamped, stamp_rcpt) = stamp_pdf_bytes(
            &organized,
            &PdfStampRequest {
                header_text: Some("EXHIBIT PACK {{bates}}".into()),
                bates_prefix: Some("EXH-".into()),
                bates_start: 1,
                bates_digits: 4,
                page_numbers: true,
                ..Default::default()
            },
        )
        .expect("stamp");
        assert_eq!(stamp_rcpt.pages_stamped, 2);
        assert_eq!(stamp_rcpt.bates_range.as_deref(), Some("EXH-0001..EXH-0002"));
        let stamped_text = inspect_pdf_bytes(&stamped, None).unwrap().plain_text();
        assert!(stamped_text.contains("EXH-0001"));
        assert!(stamped_text.contains("EXH-0002"));

        // 5. Sanitize: strips Author/Creator, XMP Metadata, and OpenAction active hook!
        let (sanitized, san_rcpt) = sanitize_pdf_bytes(&stamped).expect("sanitize");
        assert!(san_rcpt.info_keys_removed >= 2);
        assert!(san_rcpt.xmp_metadata_stripped);
        assert!(san_rcpt.active_actions_stripped >= 1);
        let san_insp = inspect_pdf_bytes(&sanitized, None).expect("inspect sanitized");
        assert!(san_insp.metadata.author.is_none());
        assert!(san_insp.metadata.creator.is_none());

        // 6. Images -> PDF: rasterize page 1 to PNG and pack 2 PNGs into a fresh multi-page PDF!
        let pngs = render_pdf_pages_to_png(sanitized, Some("1"), Some(72.0)).expect("hayro png");
        let p1_png = pngs[0].png_bytes.clone();
        let (img_pdf, img_rcpt) = images_to_pdf_bytes(
            &[
                ImagePageInput {
                    bytes: p1_png.clone(),
                    ext: "png".into(),
                    caption: Some("Scan Exhibit A".into()),
                },
                ImagePageInput {
                    bytes: p1_png,
                    ext: "png".into(),
                    caption: Some("Scan Exhibit B".into()),
                },
            ],
            Some("a4"),
            true,
            Some("vermilion_print"),
        )
        .expect("images_to_pdf");
        assert_eq!(img_rcpt.pages, 2);
        assert_eq!(img_rcpt.images_embedded, 2);
        let img_insp = inspect_pdf_bytes(&img_pdf, None).expect("inspect img pdf");
        assert_eq!(img_insp.metadata.page_count, 2);
        assert!(img_insp.plain_text().contains("Scan Exhibit A"));
    }

    #[test]
    fn wave4_pdfcraft_search_annotations_encrypt_forms_bookmarks_labels_and_arlington() {
        // Build a 3-page PDF using Helvetica literal text so spatial coordinates are exact
        let mut doc = LopdfDoc::with_version("1.7");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
            (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
            (b"BaseFont".to_vec(), Object::Name(b"Helvetica".to_vec())),
        ]));
        let res_id = doc.add_object(Dictionary::from_iter([(
            b"Font".to_vec(),
            Object::Dictionary(Dictionary::from_iter([(
                b"F1".to_vec(),
                Object::Reference(font_id),
            )])),
        )]));
        let page_streams = [
            "BT /F1 12 Tf 54 720 Td (Preface: Master Indemnity Agreement) Tj ET\n",
            "BT /F1 12 Tf 54 700 Td (Clause 4.2 covers mutual indemnity obligations.) Tj ET\n",
            "BT /F1 12 Tf 54 700 Td (Appendix A: Signer Intake Form) Tj ET\n",
        ];
        let mut kids = Vec::new();
        for s in page_streams {
            let cid = doc.add_object(Stream::new(Dictionary::new(), s.as_bytes().to_vec()));
            let pid = doc.add_object(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Page".to_vec())),
                (b"Parent".to_vec(), Object::Reference(pages_id)),
                (
                    b"MediaBox".to_vec(),
                    Object::Array(vec![
                        Object::Integer(0),
                        Object::Integer(0),
                        Object::Integer(612),
                        Object::Integer(792),
                    ]),
                ),
                (b"Resources".to_vec(), Object::Reference(res_id)),
                (b"Contents".to_vec(), Object::Reference(cid)),
            ]));
            kids.push(Object::Reference(pid));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(Dictionary::from_iter([
                (b"Type".to_vec(), Object::Name(b"Pages".to_vec())),
                (b"Kids".to_vec(), Object::Array(kids)),
                (b"Count".to_vec(), Object::Integer(3)),
            ])),
        );
        let cat_id = doc.add_object(Dictionary::from_iter([
            (b"Type".to_vec(), Object::Name(b"Catalog".to_vec())),
            (b"Pages".to_vec(), Object::Reference(pages_id)),
        ]));
        doc.trailer.set(b"Root", Object::Reference(cat_id));
        let mut base_pdf = Vec::new();
        doc.save_to(&mut base_pdf).unwrap();

        // 1. Coordinate-grounded `search_pdf_bytes`
        let hits = search_pdf_bytes(&base_pdf, "indemnity", false, None).expect("search_pdf");
        assert_eq!(hits.total_hits, 2);
        assert_eq!(hits.hits[0].page, 1);
        assert_eq!(hits.hits[1].page, 2);
        assert!(hits.hits[1].bbox.w > 20.0);

        // 2. Auto-highlight via `find_text` + explicit sticky note -> list back via `list_pdf_annotations_bytes`
        let (annotated, ann_rcpt) = annotate_pdf_bytes(
            &base_pdf,
            &[
                PdfAnnotationSpec {
                    kind: PdfAnnotationKind::Highlight,
                    page: None,
                    find_text: Some("indemnity".into()),
                    rect: None,
                    contents: Some("Legal review required".into()),
                    author: Some("Zenko Legal".into()),
                    color: Some("#EA5829".into()),
                },
                PdfAnnotationSpec {
                    kind: PdfAnnotationKind::Note,
                    page: Some(2),
                    find_text: None,
                    rect: Some([500.0, 90.0, 24.0, 24.0]),
                    contents: Some("Confirm cap amount".into()),
                    author: Some("Counsel".into()),
                    color: None,
                },
            ],
        )
        .expect("annotate");
        assert_eq!(ann_rcpt.annotations_added, 3);
        let listed = list_pdf_annotations_bytes(&annotated).expect("list_annotations");
        assert_eq!(listed.len(), 3);
        assert!(listed.iter().any(|a| a.subtype == "Highlight" && a.author.as_deref() == Some("Zenko Legal")));
        assert!(listed.iter().any(|a| a.subtype == "Text" && a.contents.as_deref() == Some("Confirm cap amount")));

        // 3. Author interactive AcroForm fields (`text`, `checkbox`, `dropdown`) + roundtrip fill!
        let (with_forms, form_rcpt) = add_pdf_form_fields_bytes(
            &annotated,
            &[
                PdfFormFieldSpec {
                    name: "signer_name".into(),
                    kind: PdfFormFieldKind::Text,
                    page: 3,
                    rect: [54.0, 140.0, 220.0, 22.0],
                    default_value: None,
                    options: vec![],
                    required: true,
                    readonly: false,
                },
                PdfFormFieldSpec {
                    name: "accepted".into(),
                    kind: PdfFormFieldKind::Checkbox,
                    page: 3,
                    rect: [54.0, 175.0, 16.0, 16.0],
                    default_value: Some("false".into()),
                    options: vec![],
                    required: false,
                    readonly: false,
                },
                PdfFormFieldSpec {
                    name: "jurisdiction".into(),
                    kind: PdfFormFieldKind::Dropdown,
                    page: 3,
                    rect: [54.0, 205.0, 180.0, 22.0],
                    default_value: Some("US".into()),
                    options: vec!["US".into(), "EU".into(), "UK".into()],
                    required: false,
                    readonly: false,
                },
            ],
        )
        .expect("add_form_fields");
        assert_eq!(form_rcpt.fields_added, 3);
        let listed_fields = list_pdf_forms_bytes(&with_forms).expect("list_forms");
        assert_eq!(listed_fields.len(), 3);
        let mut fill_vals = BTreeMap::new();
        fill_vals.insert("signer_name".into(), "Ada Lovelace".into());
        fill_vals.insert("accepted".into(), "true".into());
        let (filled_forms, filled_n, missing) = fill_pdf_forms(&with_forms, &fill_vals).expect("fill");
        assert_eq!(filled_n, 2);
        assert!(missing.is_empty());

        // 4. Bookmarks CRUD + Logical `/PageLabels` (i, 1, A-1)
        let (with_bm, bm_rcpt) = set_pdf_bookmarks_bytes(
            &filled_forms,
            &[
                PdfBookmarkSpec { title: "Preface".into(), page: 1, level: 1 },
                PdfBookmarkSpec { title: "Indemnity Clause".into(), page: 2, level: 1 },
                PdfBookmarkSpec { title: "Appendix A".into(), page: 3, level: 1 },
            ],
        )
        .expect("set_bookmarks");
        assert_eq!(bm_rcpt.bookmarks_written, 3);
        let read_bm = list_pdf_bookmarks_bytes(&with_bm).expect("list_bookmarks");
        assert_eq!(read_bm.len(), 3);
        assert_eq!(read_bm[1].title, "Indemnity Clause");
        assert_eq!(read_bm[1].page, 2);

        let (with_labels, lbl_rcpt) = set_pdf_page_labels_bytes(
            &with_bm,
            &[
                PdfPageLabelRange {
                    start_page: 1,
                    style: PdfPageLabelStyle::RomanLower,
                    prefix: None,
                    start_at: 1,
                },
                PdfPageLabelRange {
                    start_page: 2,
                    style: PdfPageLabelStyle::Decimal,
                    prefix: None,
                    start_at: 1,
                },
                PdfPageLabelRange {
                    start_page: 3,
                    style: PdfPageLabelStyle::Decimal,
                    prefix: Some("A-".into()),
                    start_at: 1,
                },
            ],
        )
        .expect("set_page_labels");
        assert_eq!(lbl_rcpt.ranges_applied, 3);

        // 5. Arlington structural audit passes cleanly with 0 dangling refs, 6 annots, 3 bookmarks
        let val = validate_pdf_bytes(&with_labels, false).expect("validate arlington");
        assert!(val.arlington_checks_passed, "arlington errors: {:?}", val.errors);
        assert_eq!(val.dangling_refs, 0);
        assert_eq!(val.annotation_count, 6);
        assert_eq!(val.bookmark_count, 3);

        // 6. PDF 2.0 AES-256 Password Protect -> reject wrong password -> unlock cleanly!
        let (locked, prot_rcpt) = protect_pdf_bytes(
            &with_labels,
            &PdfProtectRequest {
                user_password: "open-sesame".into(),
                owner_password: "admin-secret".into(),
                allow_print: true,
                allow_copy: false,
                allow_modify: false,
                allow_annotate: true,
            },
        )
        .expect("protect_pdf");
        assert!(prot_rcpt.encrypted);
        assert!(LopdfDoc::load_mem(&locked).unwrap().is_encrypted());
        assert!(unlock_pdf_bytes(&locked, "wrong-password").is_err());

        let (unlocked, unl_rcpt) = unlock_pdf_bytes(&locked, "open-sesame").expect("unlock_pdf");
        assert!(unl_rcpt.was_encrypted);
        assert_eq!(unl_rcpt.pages, 3);
        assert!(!LopdfDoc::load_mem(&unlocked).unwrap().is_encrypted());
        assert!(inspect_pdf_bytes(&unlocked, None).unwrap().plain_text().contains("Indemnity"));
    }

    #[test]
    fn wave5_gridcraft_formulas_numfmt_transform_pivot_and_ods() {
        // 1. Verify Excel numfmt rendering + O(1) 1900 serial date calendar math
        assert_eq!(format_excel_number(12345.678, "$#,##0.00"), "$12,345.68");
        assert_eq!(format_excel_number(0.145, "0.0%"), "14.5%");
        assert_eq!(format_excel_number(-2500.5, "$#,##0.00;($#,##0.00)"), "($2,500.50)");
        let d_serial = ymd_to_excel_serial(2026, 3, 15);
        assert_eq!(excel_serial_to_ymd(d_serial), (2026, 3, 15));
        assert_eq!(format_excel_number(d_serial as f64, "yyyy-mm-dd"), "2026-03-15");

        // 2. Build a sales workbook testing 90+ formulas (`SUMIFS`, `COUNTIFS`, `AVERAGEIFS`,
        //    `SUMPRODUCT`, `LET`, `SWITCH`, `DATE`, `EOMONTH`, `TEXTJOIN`, `TEXT`, `RANK`, `PERCENTILE`, `IFNA`)
        let (xlsx_bytes, rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("Sales Analytics".into()),
            sheets: vec![
                SheetSpec {
                    name: "Sales".into(),
                    headers: vec![
                        "Region".into(),
                        "Quarter".into(),
                        "Rep".into(),
                        "Units".into(),
                        "Revenue".into(),
                    ],
                    rows: vec![
                        vec![json!("North"), json!("Q1"), json!("Ada"), json!(10), json!(1200)],
                        vec![json!("North"), json!("Q2"), json!("Ada"), json!(15), json!(1800)],
                        vec![json!("South"), json!("Q1"), json!("Grace"), json!(8), json!(950)],
                        vec![json!("South"), json!("Q2"), json!("Grace"), json!(20), json!(2400)],
                        vec![json!("North"), json!("Q1"), json!("Ada"), json!(10), json!(1200)], // duplicate!
                        vec![json!("West"), json!("Q1"), json!("Linus"), json!(5), json!(500)],
                    ],
                    column_formats: vec![
                        "general".into(),
                        "general".into(),
                        "general".into(),
                        "integer".into(),
                        "currency".into(),
                    ],
                    ..Default::default()
                },
                SheetSpec {
                    name: "KPIs".into(),
                    headers: vec!["Metric".into(), "Formula".into()],
                    rows: vec![
                        vec![json!("North Q1 Rev"), json!("=SUMIFS(Sales!E2:E7,Sales!A2:A7,\"North\",Sales!B2:B7,\"Q1\")")],
                        vec![json!("North Count"), json!("=COUNTIFS(Sales!A2:A7,\"North\",Sales!E2:E7,\">=1500\")")],
                        vec![json!("South Avg"), json!("=AVERAGEIFS(Sales!E2:E7,Sales!A2:A7,\"South\")")],
                        vec![json!("Weighted"), json!("=SUMPRODUCT(Sales!D2:D7,Sales!E2:E7)")],
                        vec![json!("LetCalc"), json!("=LET(x,12,y,x*3,y+4)")],
                        vec![json!("Switch"), json!("=SWITCH(\"Q2\",\"Q1\",1,\"Q2\",2,0)")],
                        vec![json!("DateFmt"), json!("=TEXT(DATE(2026,6,15),\"yyyy-mm-dd\")")],
                        vec![json!("EndMonthDay"), json!("=DAY(EOMONTH(DATE(2026,2,10),0))")],
                        vec![json!("Joined"), json!("=TEXTJOIN(\"-\",TRUE,\"Zenko\",\"\",\"ZCraft\")")],
                        vec![json!("RankTop"), json!("=RANK(2400,Sales!E2:E7)")],
                        vec![json!("P50"), json!("=PERCENTILE(Sales!E2:E7,0.5)")],
                        vec![json!("IfNaGuard"), json!("=IFNA(VLOOKUP(\"Missing\",Sales!A2:E7,5,FALSE),999)")],
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build wave5 xlsx");
        assert!(rcpt.formula_report.zero_errors, "formula errors: {:?}", rcpt.formula_report.errors);
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B2"), Some(&CellValue::Number(2400.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B3"), Some(&CellValue::Number(1.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B4"), Some(&CellValue::Number(1675.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B6"), Some(&CellValue::Number(40.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B7"), Some(&CellValue::Number(2.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B8"), Some(&CellValue::Text("2026-06-15".into())));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B9"), Some(&CellValue::Number(28.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B10"), Some(&CellValue::Text("Zenko-ZCraft".into())));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B11"), Some(&CellValue::Number(1.0)));
        assert_eq!(rcpt.formula_report.evaluated_cells.get("KPIs!B13"), Some(&CellValue::Number(999.0)));

        // Verify numfmt renders `$1,200.00` inside Markdown & targeted range slice!
        let md = xlsx_to_markdown(&xlsx_bytes).expect("xlsx->md");
        assert!(md.contains("$1,200.00"), "expected formatted currency in markdown:\n{md}");
        let slice = read_xlsx_range_bytes(&xlsx_bytes, "Sales!A1:E3").expect("read_range");
        assert_eq!(slice.row_count, 3);
        assert_eq!(slice.rows[1][4], "$1,200.00");

        // 3. Deterministic transform: deduplicate + filter Revenue >= 950 + sort Revenue desc into `CleanSales`
        let (tx_bytes, tx_rcpt) = transform_xlsx_bytes(
            &xlsx_bytes,
            &XlsxTransformRequest {
                sheet: Some("Sales".into()),
                target_sheet: Some("CleanSales".into()),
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
                deduplicate_columns: Some(vec!["Region".into(), "Quarter".into(), "Rep".into()]),
                deduplicate_all: false,
                limit: None,
            },
        )
        .expect("transform_xlsx");
        assert_eq!(tx_rcpt.rows_before, 6);
        assert_eq!(tx_rcpt.rows_filtered_out, 1); // West 500 filtered out
        assert_eq!(tx_rcpt.duplicates_removed, 1); // duplicate North Q1 removed
        assert_eq!(tx_rcpt.rows_after, 4);
        let clean_top = read_xlsx_range_bytes(&tx_bytes, "CleanSales!A1:E5").expect("read CleanSales");
        assert_eq!(clean_top.rows[1][0], "South"); // 2400 first!

        // 4. Live Pivot cross-tab (`Region` x `Quarter`, `sum` of `Revenue`, live `=SUMIFS` formulas!)
        let (piv_bytes, piv_rcpt) = pivot_xlsx_bytes(
            &tx_bytes,
            &XlsxPivotRequest {
                source_sheet: Some("CleanSales".into()),
                target_sheet: Some("RevPivot".into()),
                row_field: "Region".into(),
                col_field: Some("Quarter".into()),
                value_field: "Revenue".into(),
                agg: "sum".into(),
                live_formulas: true,
            },
        )
        .expect("pivot_xlsx");
        assert_eq!(piv_rcpt.row_groups, 2); // North, South
        assert_eq!(piv_rcpt.col_groups, 2); // Q1, Q2
        assert!(piv_rcpt.formula_report.zero_errors, "pivot formula errors: {:?}", piv_rcpt.formula_report.errors);
        assert!((piv_rcpt.grand_total - 6350.0).abs() < 1e-6, "got grand_total={}", piv_rcpt.grand_total);
        let piv_slice = read_xlsx_range_bytes(&piv_bytes, "RevPivot!A1:D4").expect("read RevPivot");
        assert!(piv_slice.formulas.values().any(|f| f.contains("SUMIFS")));
        assert!(validate_xlsx_bytes(&piv_bytes).expect("validate pivot xlsx").valid);

        // 5. Pure-Rust LibreOffice `.ods` spreadsheet ingestion -> GFM Markdown!
        let mut ods_zip = OoxmlArchive::new();
        let ods_content = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">"#,
            r#"<office:body><office:spreadsheet>"#,
            r#"<table:table table:name="Budget">"#,
            r#"<table:table-row><table:table-cell><text:p>Dept</text:p></table:table-cell><table:table-cell><text:p>Spend</text:p></table:table-cell></table:table-row>"#,
            r#"<table:table-row><table:table-cell><text:p>Engineering</text:p></table:table-cell><table:table-cell office:value="42000"><text:p>$42,000</text:p></table:table-cell></table:table-row>"#,
            r#"</table:table></office:spreadsheet></office:body></office:document-content>"#,
        );
        ods_zip.write_entry("content.xml", ods_content.as_bytes()).unwrap();
        let ods_bytes = ods_zip.to_bytes().unwrap();
        let ods_md = convert_bytes_to_markdown("budget.ods", &ods_bytes, 0, None).expect("ods->md");
        assert_eq!(ods_md.converter, "ods");
        assert!(ods_md.markdown.contains("# Budget"));
        assert!(ods_md.markdown.contains("Engineering"));
        assert!(ods_md.markdown.contains("$42,000"));
    }

    #[test]
    fn wave6_wordcraft_review_mail_merge_rich_docx_and_odt_rtf_tex() {
        // 1. Rich DOCX creation with inline bold/italic/code/strike/hyperlink, native Word TOC & footnotes!
        let (rich_docx, rcpt) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Master Agreement".into()),
            toc: true,
            markdown: Some(
                "# Scope\n\nSee **Zenko Docs** at [Zenko](https://zenko.dev) for `v0.1.253` ~~draft~~ specs[^1].\n\n## Payment\n\nStandard payment terms are Net 30 days.\n\n[^1]: Verified by Legal.\n".into(),
            ),
            ..Default::default()
        })
        .expect("build rich docx");
        assert!(rcpt.has_toc);
        assert_eq!(rcpt.hyperlinks_count, 1);
        assert_eq!(rcpt.footnotes_count, 1);
        assert!(validate_docx_bytes(&rich_docx).expect("validate rich docx").valid);
        let rich_archive = OoxmlArchive::from_bytes(&rich_docx).unwrap();
        let doc_xml = rich_archive.read_entry_utf8("word/document.xml").unwrap();
        assert!(doc_xml.contains("<w:hyperlink"));
        assert!(doc_xml.contains("<w:footnoteReference"));
        assert!(doc_xml.contains("TOC \\o \"1-3\""));
        assert!(rich_archive.contains("word/footnotes.xml"));
        assert!(rich_archive.contains("word/settings.xml"));

        // 2. Redline by two authors + review_docx (`list`, `accept_by_author`, `reject_all`, comment resolution!)
        let (rl1, _) = redline_docx_bytes(
            &rich_docx,
            &DocxRedlineRequest {
                selector: None,
                find: Some("Net 30 days".into()),
                replace: "Net 45 days".into(),
                author: "Legal".into(),
                timestamp_iso: Some("2026-12-21T00:00:00Z".into()),
                comment: Some("Extended per CFO".into()),
            },
        )
        .expect("redline 1");

        let (_, list_rcpt) = review_docx_bytes(
            &rl1,
            &DocxReviewRequest {
                mode: "list".into(),
                ..Default::default()
            },
        )
        .expect("review list");
        assert!(list_rcpt.insertions_found >= 1);
        assert!(list_rcpt.deletions_found >= 1);
        assert_eq!(list_rcpt.comments.len(), 1);

        // Reject all restores original "Net 30 days" cleanly!
        let (rejected_docx, rej_rcpt) = review_docx_bytes(
            &rl1,
            &DocxReviewRequest {
                mode: "reject_all".into(),
                remove_comments: true,
                ..Default::default()
            },
        )
        .expect("review reject_all");
        assert_eq!(rej_rcpt.remaining_insertions, 0);
        assert_eq!(rej_rcpt.remaining_deletions, 0);
        assert_eq!(rej_rcpt.comments_removed, 1);
        assert!(inspect_docx_bytes(&rejected_docx, None).unwrap().doc.plain_text().contains("Net 30 days"));

        // Accept by author Legal locks in "Net 45 days" cleanly!
        let (accepted_docx, acc_rcpt) = review_docx_bytes(
            &rl1,
            &DocxReviewRequest {
                mode: "accept_by_author".into(),
                author: Some("Legal".into()),
                remove_comments: true,
                ..Default::default()
            },
        )
        .expect("review accept_by_author");
        assert_eq!(acc_rcpt.remaining_insertions, 0);
        assert_eq!(acc_rcpt.remaining_deletions, 0);
        assert!(inspect_docx_bytes(&accepted_docx, None).unwrap().doc.plain_text().contains("Net 45 days"));
        assert!(validate_docx_bytes(&accepted_docx).unwrap().valid);

        // 3. Bulk CSV/JSON Mail Merge (`zip_docx` + `merged_pdf`)!
        let (tpl_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Offer Letter".into()),
            markdown: Some("Hello {{name}},\n\nWelcome to {{team}} with salary {{salary}}.".into()),
            ..Default::default()
        })
        .expect("tpl docx");
        let records = csv_to_merge_records("name,team,salary\nAda Lovelace,Core,$220k\nGrace Hopper,Compilers,$235k\n")
            .expect("csv records");
        let (zip_bytes, zip_rcpt) = mail_merge_docx_bytes(
            &tpl_docx,
            &MailMergeRequest {
                records: records.clone(),
                output_mode: "zip_docx".into(),
                filename_field: Some("name".into()),
                ..Default::default()
            },
        )
        .expect("mail_merge zip_docx");
        assert_eq!(zip_rcpt.files_generated, 2);
        assert_eq!(zip_rcpt.filenames, vec!["ada_lovelace.docx", "grace_hopper.docx"]);
        let merged_zip = OoxmlArchive::from_bytes(&zip_bytes).unwrap();
        let ada_docx = merged_zip.read_entry("ada_lovelace.docx").unwrap();
        assert!(inspect_docx_bytes(&ada_docx, None).unwrap().doc.plain_text().contains("Ada Lovelace"));

        let (merged_pdf, pdf_rcpt) = mail_merge_docx_bytes(
            &tpl_docx,
            &MailMergeRequest {
                records,
                output_mode: "merged_pdf".into(),
                filename_field: Some("name".into()),
                ..Default::default()
            },
        )
        .expect("mail_merge merged_pdf");
        assert_eq!(pdf_rcpt.files_generated, 1);
        assert_eq!(inspect_pdf_bytes(&merged_pdf, None).unwrap().metadata.page_count, 2);

        // 4. Pure-Rust `.odt`, `.rtf`, & `.tex` ingestion -> Markdown!
        let mut odt_zip = OoxmlArchive::new();
        let odt_xml = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">"#,
            r#"<office:body><office:text><text:h text:outline-level="1">ODT Spec</text:h><text:p>Pure Rust OpenDocument parsing.</text:p></office:text></office:body></office:document-content>"#,
        );
        odt_zip.write_entry("content.xml", odt_xml.as_bytes()).unwrap();
        let odt_res = convert_bytes_to_markdown("spec.odt", &odt_zip.to_bytes().unwrap(), 0, None).expect("odt->md");
        assert_eq!(odt_res.converter, "odt");
        assert!(odt_res.markdown.contains("# ODT Spec"));

        let rtf_sample = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\pard Hello \b Zenko\b0\par Second line\emdash clean.}";
        let rtf_res = convert_bytes_to_markdown("memo.rtf", rtf_sample, 0, None).expect("rtf->md");
        assert_eq!(rtf_res.converter, "rtf");
        assert!(rtf_res.markdown.contains("Hello Zenko"));
        assert!(rtf_res.markdown.contains("Second line—clean."));

        let tex_sample = br"\documentclass{article}\title{Rust Paper}\begin{document}\maketitle\section{Intro}This is \textbf{fast} and \textit{clean}.\begin{itemize}\item One\item Two\end{itemize}\end{document}";
        let tex_res = convert_bytes_to_markdown("paper.tex", tex_sample, 0, None).expect("tex->md");
        assert_eq!(tex_res.converter, "latex");
        assert!(tex_res.markdown.contains("# Rust Paper"));
        assert!(tex_res.markdown.contains("## Intro"));
        assert!(tex_res.markdown.contains("**fast**"));
        assert!(tex_res.markdown.contains("- One"));
    }

    #[test]
    fn wave7_deckcraft_organize_handouts_notes_pdf_inline_and_animations() {
        let (deck_bytes, rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Q4 Architecture Review".into()),
            author: Some("Zenko Engineering".into()),
            default_animation: Some(SlideAnimationKind::Fade),
            slides: vec![
                SlideSpec {
                    layout: Some(SlideLayoutKind::Title),
                    title: "Q4 Architecture Review".into(),
                    subtitle: Some("Pure-Rust **ZCraft** Deck".into()),
                    notes: Some("Welcome stakeholders and outline the Q4 milestones.".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Bullets),
                    title: "Core Highlights".into(),
                    bullets: vec![
                        "Zero-dependency **pure Rust** rendering via `krilla`.".into(),
                        "Strict *60/30/10* visual discipline.".into(),
                        "Sub-10ms OOXML round-trip latency.".into(),
                    ],
                    animation: Some(SlideAnimationKind::FlyIn),
                    animate_by_paragraph: true,
                    notes: Some("Emphasize zero LibreOffice dependency.".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Section),
                    title: "Discardable Draft Slide".into(),
                    subtitle: Some("Will be removed by organize_pptx".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Bullets),
                    title: "Next Quarter Roadmap".into(),
                    bullets: vec!["Ship Wave 7".into(), "Benchmark across 100+ docs".into()],
                    notes: Some("Close with Q1 timeline.".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build wave7 deck");

        assert_eq!(rcpt.slide_count, 4);
        assert!(rcpt.animations_count >= 4, "expected per-paragraph + default animations, got {}", rcpt.animations_count);
        assert!(validate_pptx_bytes(&deck_bytes).expect("validate wave7").valid);

        let arch = OoxmlArchive::from_bytes(&deck_bytes).unwrap();
        let s2_xml = arch.read_entry_utf8("ppt/slides/slide2.xml").unwrap();
        assert!(s2_xml.contains("<p:timing>"));
        assert!(s2_xml.contains("presetID=\"2\""));
        assert!(s2_xml.contains("<p:pRg st=\"1\" end=\"1\"/>"));
        assert!(s2_xml.contains(r#"b="1""#));
        assert!(s2_xml.contains(r#"i="1""#));
        assert!(s2_xml.contains("Liberation Mono"));

        let master_before = arch.read_entry("ppt/slideMasters/slideMaster1.xml").unwrap().to_vec();
        let theme_before = arch.read_entry("ppt/theme/theme1.xml").unwrap().to_vec();

        let (org_bytes, org_rcpt) = organize_pptx_bytes(
            &deck_bytes,
            &PptxOrganizeRequest {
                slide_order: Some(vec![4, 1, 2]),
                duplicate_slides: vec![2],
                delete_slides: vec![3],
            },
        )
        .expect("organize_pptx");
        assert_eq!(org_rcpt.original_slides, 4);
        assert_eq!(org_rcpt.output_slides, 4);
        assert_eq!(org_rcpt.slides_duplicated, 1);
        assert_eq!(org_rcpt.slides_deleted, 1);
        assert!(validate_pptx_bytes(&org_bytes).expect("validate organized").valid);

        let org_arch = OoxmlArchive::from_bytes(&org_bytes).unwrap();
        assert_eq!(org_arch.read_entry("ppt/slideMasters/slideMaster1.xml").unwrap(), master_before.as_slice());
        assert_eq!(org_arch.read_entry("ppt/theme/theme1.xml").unwrap(), theme_before.as_slice());

        let parsed = parse_pptx_deck(&org_bytes).expect("parse organized");
        assert_eq!(parsed.slides.len(), 4);
        assert_eq!(parsed.slides[0].title_text().as_deref(), Some("Next Quarter Roadmap"));
        assert_eq!(parsed.slides[1].title_text().as_deref(), Some("Q4 Architecture Review"));
        assert_eq!(parsed.slides[2].title_text().as_deref(), Some("Core Highlights"));
        assert_eq!(parsed.slides[3].title_text().as_deref(), Some("Core Highlights"));
        assert!(parsed.slides[3].notes.as_deref().unwrap_or("").contains("zero LibreOffice"));

        let (notes_pdf, notes_rcpt) =
            pptx_to_pdf_with_mode(&org_bytes, Some("vermilion_print"), PptxPdfExportMode::NotesPages)
                .expect("notes_pages pdf");
        assert_eq!(notes_rcpt.pages, 4);
        assert!(inspect_pdf_bytes(&notes_pdf, None).unwrap().plain_text().contains("SPEAKER NOTES"));

        let (h2_pdf, h2_rcpt) =
            pptx_to_pdf_with_mode(&org_bytes, None, PptxPdfExportMode::Handouts2).expect("handouts_2");
        assert_eq!(h2_rcpt.pages, 2);
        assert_eq!(inspect_pdf_bytes(&h2_pdf, None).unwrap().metadata.page_count, 2);

        let (_, h3_rcpt) =
            pptx_to_pdf_with_mode(&org_bytes, None, PptxPdfExportMode::Handouts3).expect("handouts_3");
        assert_eq!(h3_rcpt.pages, 2);

        let (_, h4_rcpt) =
            pptx_to_pdf_with_mode(&org_bytes, None, PptxPdfExportMode::Handouts4).expect("handouts_4");
        assert_eq!(h4_rcpt.pages, 1);

        let (_, h6_rcpt) =
            pptx_to_pdf_with_mode(&org_bytes, None, PptxPdfExportMode::Handouts6).expect("handouts_6");
        assert_eq!(h6_rcpt.pages, 1);
    }

    #[test]
    fn step1_native_raster_image_embedding_docx_and_pptx() {
        // 1. Produce a real valid PNG via pure-Rust PDF->PNG rasterizer (zero external fixtures)
        let (seed_pdf, _) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Sample Visual".into()),
            markdown: Some("# Architecture Diagram\n\nRendered via pure-Rust hayro.".into()),
            ..Default::default()
        })
        .expect("seed pdf");
        let pngs = render_pdf_pages_to_png(seed_pdf, Some("1"), Some(72.0)).expect("seed png");
        let png_bytes = &pngs[0].png_bytes;
        let parsed_img = parse_raster_image_bytes(png_bytes).expect("parse png header");
        assert_eq!(parsed_img.format, RasterImageFormat::Png);
        assert!(parsed_img.width_px > 100 && parsed_img.height_px > 100);

        let tmp_dir = std::env::temp_dir().join(format!(
            "zcraft_step1_media_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let img_path = tmp_dir.join("diagram.png");
        std::fs::write(&img_path, png_bytes).unwrap();
        let img_str = img_path.display().to_string();

        // 2. Embed into DOCX via Markdown `![Caption](path)` + verify OPC schema & media part
        let (docx_bytes, docx_rcpt) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Visual Architecture Memo".into()),
            markdown: Some(format!(
                "# Visual Spec\n\n![System Architecture]({img_str})\n\nFollow-up analysis."
            )),
            ..Default::default()
        })
        .expect("build_docx with image");
        assert_eq!(docx_rcpt.images_embedded, 1);
        let docx_val = validate_docx_bytes(&docx_bytes).expect("validate docx with image");
        assert!(docx_val.valid, "docx errors: {:?}", docx_val.errors);
        let docx_arch = OoxmlArchive::from_bytes(&docx_bytes).unwrap();
        assert!(docx_arch.contains("word/media/image1.png"));
        let docx_xml = docx_arch.read_entry_utf8("word/document.xml").unwrap();
        assert!(docx_xml.contains("<w:drawing>"));
        assert!(docx_xml.contains(r#"r:embed="rIdImg1""#));
        assert!(docx_arch
            .read_entry_utf8("[Content_Types].xml")
            .unwrap()
            .contains(r#"Extension="png""#));
        let docx_schema = audit_ooxml_schema(&docx_arch, "docx");
        assert!(docx_schema.schema_valid, "docx schema faults: {:?}", docx_schema.faults);

        // 3. Embed into PPTX via SlideSpec.image (both full-frame and split with bullets)
        let (pptx_bytes, pptx_rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Visual Deck".into()),
            slides: vec![
                SlideSpec {
                    title: "Full Frame Diagram".into(),
                    image: Some(img_str.clone()),
                    image_caption: Some("Figure 1: Native Pure-Rust Raster Slide".into()),
                    ..Default::default()
                },
                SlideSpec {
                    title: "Split Image & Insights".into(),
                    image: Some(img_str.clone()),
                    image_caption: Some("Figure 2: Side-by-side".into()),
                    bullets: vec!["Zero LibreOffice".into(), "Exact EMU aspect fit".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build_pptx with images");
        assert_eq!(pptx_rcpt.images_embedded, 2);
        let pptx_val = validate_pptx_bytes(&pptx_bytes).expect("validate pptx with images");
        assert!(pptx_val.valid, "pptx errors: {:?}", pptx_val.errors);
        let pptx_arch = OoxmlArchive::from_bytes(&pptx_bytes).unwrap();
        assert!(pptx_arch.contains("ppt/media/image1.png"));
        assert!(pptx_arch.contains("ppt/media/image2.png"));
        let pptx_schema = audit_ooxml_schema(&pptx_arch, "pptx");
        assert!(pptx_schema.schema_valid, "pptx schema faults: {:?}", pptx_schema.faults);

        // 4. Parse deck back, assert ParsedSlideImage loaded, and render PPTX -> PDF -> PNG!
        let parsed_deck = parse_pptx_deck(&pptx_bytes).expect("parse deck with images");
        assert_eq!(parsed_deck.slides[0].images.len(), 1);
        assert_eq!(parsed_deck.slides[1].images.len(), 1);
        assert_eq!(parsed_deck.slides[0].images[0].bytes, *png_bytes);

        let (pdf_bytes, pdf_rcpt) =
            pptx_to_pdf_bytes(&pptx_bytes, Some("vermilion_print")).expect("pptx_to_pdf with images");
        assert_eq!(pdf_rcpt.pages, 2);
        let slide_pngs =
            render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(72.0)).expect("render slide 1 png");
        assert!(slide_pngs[0].png_bytes.len() > 2_000);

        // 5. Also verify edit_pptx add_slides embeds images cleanly with valid OPC schema!
        let (edited_pptx, _) = edit_pptx_bytes(
            &pptx_bytes,
            &PptxEditRequest {
                add_slides: vec![SlideSpec {
                    title: "Appended Visual".into(),
                    image: Some(img_str),
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
        .expect("edit_pptx add image slide");
        let edited_arch = OoxmlArchive::from_bytes(&edited_pptx).unwrap();
        assert!(edited_arch.contains("ppt/media/image3.png"));
        let edited_schema = audit_ooxml_schema(&edited_arch, "pptx");
        assert!(edited_schema.schema_valid, "edited schema faults: {:?}", edited_schema.faults);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn step3_zcraft_stress_and_corrupt_input_resilience() {
        // 1. 5,000-row Excel transform + live SUMIFS pivot stress test
        let regions = ["NA", "EMEA", "APAC", "LATAM"];
        let quarters = ["Q1", "Q2", "Q3", "Q4"];
        let mut rows: Vec<Vec<serde_json::Value>> = Vec::with_capacity(5_000);
        for i in 0..5_000usize {
            // Create intentional duplicate keys across the second half (2500..5000) to verify deduplication at scale
            let key = i % 2_500;
            let region = regions[key % 4];
            let quarter = quarters[(key / 4) % 4];
            let rev = ((key % 10) as f64 + 1.0) * 100.0; // 100..=1000
            rows.push(vec![
                json!(region),
                json!(quarter),
                json!(format!("Rep-{key:04}")),
                json!(rev),
            ]);
        }
        let (big_xlsx, big_rcpt) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("5000-Row Stress Workbook".into()),
            sheets: vec![SheetSpec {
                name: "Ledger".into(),
                headers: vec!["Region".into(), "Quarter".into(), "Rep".into(), "Revenue".into()],
                rows,
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build 5000-row xlsx");
        assert_eq!(big_rcpt.sheet_count, 1);

        let (tx_xlsx, tx_rcpt) = transform_xlsx_bytes(
            &big_xlsx,
            &XlsxTransformRequest {
                sheet: Some("Ledger".into()),
                target_sheet: Some("Filtered".into()),
                has_header: true,
                filters: vec![XlsxFilterSpec {
                    column: "Revenue".into(),
                    op: "gte".into(),
                    value: Some("200".into()),
                }],
                sort_by: vec![XlsxSortSpec {
                    column: "Revenue".into(),
                    descending: true,
                }],
                deduplicate_columns: Some(vec![
                    "Region".into(),
                    "Quarter".into(),
                    "Rep".into(),
                ]),
                deduplicate_all: false,
                limit: None,
            },
        )
        .expect("transform 5000-row xlsx");
        assert_eq!(tx_rcpt.rows_before, 5_000);
        assert!(tx_rcpt.duplicates_removed > 0);
        assert_eq!(tx_rcpt.rows_after, 2_250); // 2500 unique reps * 9/10 with rev >= 200

        let (piv_xlsx, piv_rcpt) = pivot_xlsx_bytes(
            &tx_xlsx,
            &XlsxPivotRequest {
                source_sheet: Some("Filtered".into()),
                target_sheet: Some("Summary".into()),
                row_field: "Region".into(),
                col_field: Some("Quarter".into()),
                value_field: "Revenue".into(),
                agg: "sum".into(),
                live_formulas: true,
            },
        )
        .expect("pivot 2250-row filtered sheet");
        assert_eq!(piv_rcpt.row_groups, 4);
        assert_eq!(piv_rcpt.col_groups, 4);
        assert!(piv_rcpt.grand_total > 1_000_000.0);
        assert!(piv_rcpt.formula_report.zero_errors);
        assert!(validate_xlsx_bytes(&piv_xlsx).expect("validate stressed xlsx").valid);

        // 2. Multi-author Word tracked changes: accept author A, reject author B + remove comments
        let (base_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Multi-Author MSA".into()),
            markdown: Some(
                "Payment terms are Net 30 days.\n\nLiability cap is 12 months of fees.".into(),
            ),
            ..Default::default()
        })
        .expect("build base docx");
        let (rl_legal, _) = redline_docx_bytes(
            &base_docx,
            &DocxRedlineRequest {
                selector: None,
                find: Some("Net 30 days".into()),
                replace: "Net 45 days".into(),
                author: "Legal".into(),
                timestamp_iso: Some("2026-12-21T00:00:00Z".into()),
                comment: Some("Extended payment window per Legal policy.".into()),
            },
        )
        .expect("redline legal");
        let (rl_both, _) = redline_docx_bytes(
            &rl_legal,
            &DocxRedlineRequest {
                selector: None,
                find: Some("12 months".into()),
                replace: "6 months".into(),
                author: "Finance".into(),
                timestamp_iso: Some("2026-12-21T00:05:00Z".into()),
                comment: Some("Finance requested tighter cap.".into()),
            },
        )
        .expect("redline finance");

        let (after_legal, rev1) = review_docx_bytes(
            &rl_both,
            &DocxReviewRequest {
                mode: "accept_by_author".into(),
                author: Some("Legal".into()),
                remove_comments: false,
                resolve_comment_ids: Vec::new(),
            },
        )
        .expect("accept legal only");
        assert_eq!(rev1.insertions_accepted, 1);
        assert_eq!(rev1.deletions_accepted, 1);
        assert_eq!(rev1.remaining_insertions, 1); // Finance's ins remains
        assert_eq!(rev1.remaining_deletions, 1); // Finance's del remains

        let (final_docx, rev2) = review_docx_bytes(
            &after_legal,
            &DocxReviewRequest {
                mode: "reject_by_author".into(),
                author: Some("Finance".into()),
                remove_comments: true,
                resolve_comment_ids: Vec::new(),
            },
        )
        .expect("reject finance & clear comments");
        assert_eq!(rev2.insertions_rejected, 1);
        assert_eq!(rev2.deletions_rejected, 1);
        assert_eq!(rev2.remaining_insertions, 0);
        assert_eq!(rev2.remaining_deletions, 0);
        assert_eq!(rev2.comments_removed, 2);
        let final_md = docx_to_markdown(&final_docx).expect("final docx md");
        assert!(final_md.contains("Net 45 days"), "Legal acceptance lost: {final_md}");
        assert!(final_md.contains("12 months"), "Finance rejection failed: {final_md}");
        assert!(!final_md.contains("6 months"), "Finance rejected text leaked: {final_md}");
        assert!(validate_docx_bytes(&final_docx).expect("validate multi-author final").valid);

        // 3. Corrupt, truncated & out-of-range inputs must NEVER panic
        let corrupt_payloads: &[&[u8]] = &[
            b"",
            b"not a valid document\x00\xff\xfe",
            b"PK\x03\x04\x14\x00\x00\x00\x08\x00truncated",
            b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\n",
            b"\x89PNG\r\n\x1a\ntruncated",
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF",
            b"GIF89a\x00\x00",
            b"RIFF\x10\x00\x00\x00WEBPVP8X",
        ];
        for payload in corrupt_payloads {
            assert!(inspect_pdf_bytes(payload, None).is_err());
            assert!(inspect_docx_bytes(payload, None).is_err());
            assert!(inspect_xlsx_bytes(payload, None).is_err());
            assert!(inspect_pptx_bytes(payload, None).is_err());
            assert!(digest_zip_archive_bytes(payload, None).is_err());
            assert!(parse_raster_image_bytes(payload).is_none());
        }
        assert!(parse_page_ranges("0", 3).is_err());
        assert!(parse_page_ranges("1-99", 3).is_err());
        assert!(parse_page_ranges("5-2", 10).is_err());

        let (seed_pdf, _) = build_pdf_bytes(&PdfCreateSpec {
            markdown: Some("# Only Page 1".into()),
            ..Default::default()
        })
        .expect("seed pdf");
        assert!(organize_pdf_bytes(&seed_pdf, Some(&[99]), &BTreeMap::new(), &[]).is_err());
        assert!(organize_pdf_bytes(&seed_pdf, None, &BTreeMap::new(), &[1]).is_err());
    }

    #[test]
    fn track1_perf_font_cache_zero_copy_view_and_parallel_render() {
        // 1. FontBundle process-wide cache reuses the exact same Arc<Vec<u8>> font bytes
        let fb1 = fonts::FontBundle::load_system().expect("load fonts 1");
        let fb2 = fonts::FontBundle::load_system().expect("load fonts 2");
        assert!(std::sync::Arc::ptr_eq(&fb1.regular.bytes, &fb2.regular.bytes));
        assert!(std::sync::Arc::ptr_eq(&fb1.mono.bytes, &fb2.mono.bytes));

        // 2. O(1) ASCII + Unicode glyph width measurement & linear O(N) wrapping
        let w_ascii = fb1.regular.measure_width_pt(12.0, "Hello Zenko ZCraft");
        let w_unicode = fb1.regular.measure_width_pt(12.0, "Hello — Zenko™");
        assert!(w_ascii > 60.0 && w_unicode > 60.0);
        let wrapped = fb1.regular.wrap_text(
            12.0,
            "Pure Rust typography with precomputed glyph advances wraps cleanly across multiple lines.",
            160.0,
        );
        assert!(wrapped.len() >= 3);
        for line in &wrapped {
            assert!(
                fb1.regular.measure_width_pt(12.0, line) <= 165.0,
                "line exceeded wrap limit: `{line}`"
            );
        }
        let wrapped_code = fb1
            .mono
            .wrap_code(10.0, "let super_long_identifier_name = compute_fast_metrics(1234567890);", 120.0);
        assert!(wrapped_code.len() >= 2);

        // 3. Zero-copy OoxmlArchiveView matches OoxmlArchive entry-for-entry
        let (docx_bytes, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Zero Copy View Check".into()),
            markdown: Some("# Section\n\nBody paragraph.".into()),
            ..Default::default()
        })
        .expect("docx");
        let owned = OoxmlArchive::from_bytes(&docx_bytes).expect("owned");
        let view = OoxmlArchiveView::from_bytes(&docx_bytes).expect("view");
        assert_eq!(owned.entry_names(), view.entry_names());
        assert_eq!(
            owned.read_entry_utf8("word/document.xml").unwrap(),
            view.read_entry_utf8("word/document.xml").unwrap()
        );
        assert!(audit_ooxml_schema(&view, "docx").schema_valid);

        // 4. Bounded parallel multi-page hayro render preserves exact page order [1, 2, 3, 4]
        let (multi_pdf, multi_rcpt) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("4-Page Parallel Render".into()),
            markdown: Some(
                "# Page 1\n\nAlpha\n\n<!-- pagebreak -->\n\n# Page 2\n\nBeta\n\n<!-- pagebreak -->\n\n# Page 3\n\nGamma\n\n<!-- pagebreak -->\n\n# Page 4\n\nDelta"
                    .into(),
            ),
            ..Default::default()
        })
        .expect("4-page pdf");
        assert_eq!(multi_rcpt.pages, 4);
        let pngs = render_pdf_pages_to_png(multi_pdf, Some("1-4"), Some(72.0)).expect("parallel render");
        let page_nums: Vec<u32> = pngs.iter().map(|p| p.page).collect();
        assert_eq!(page_nums, vec![1, 2, 3, 4]);
        for p in &pngs {
            assert!(p.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(p.byte_len > 1_000);
        }
    }

    #[test]
    fn track2_tagged_pdf_visual_diff_qr_docx_images_template_pptx_and_flex_layout() {
        // 1. Native Tagged PDF/UA-1 + PDF/A-2b + PDF/A-2b+UA-1 with QRCode + Card + Columns
        let flex_blocks = vec![
            ZCraftBlock::Heading {
                level: 1,
                text: "Accessible Invoice #2026-099".into(),
            },
            ZCraftBlock::Columns {
                columns: vec![
                    vec![ZCraftBlock::Card {
                        title: Some("Billed To".into()),
                        subtitle: Some("Zenko Labs Inc.".into()),
                        accent_bar: true,
                        blocks: vec![
                            ZCraftBlock::Paragraph {
                                text: "Enterprise Pure-Rust Document Suite".into(),
                                bold: false,
                                italic: false,
                                muted: false,
                            },
                            ZCraftBlock::KeyValue {
                                pairs: vec![
                                    ("Amount Due".into(), "$14,800.00".into()),
                                    ("Terms".into(), "Net 30".into()),
                                ],
                            },
                        ],
                    }],
                    vec![
                        ZCraftBlock::QrCode {
                            data: "https://zenko.dev/invoices/2026-099".into(),
                            label: Some("Scan to Verify".into()),
                            size_pt: Some(88.0),
                        },
                        ZCraftBlock::Paragraph {
                            text: "ISO/IEC 18004 Level-M pure-Rust QR".into(),
                            bold: false,
                            italic: true,
                            muted: true,
                        },
                    ],
                ],
                ratios: vec![1.7, 1.0],
                gap_pt: Some(16.0),
            },
        ];

        for profile in ["pdf_a2b", "pdf_a3b", "pdf_ua1", "pdf_a2b_ua1"] {
            let (pdf_bytes, rcpt) = build_pdf_bytes(&PdfCreateSpec {
                title: Some("Invoice #2026-099".into()),
                author: Some("Zenko".into()),
                conformance: Some(profile.into()),
                blocks: flex_blocks.clone(),
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("profile `{profile}` failed: {e}"));
            assert!(pdf_bytes.starts_with(b"%PDF-"));
            assert_eq!(rcpt.conformance, profile);
            assert_eq!(rcpt.tagged, profile.contains("ua1"));
            let val = validate_pdf_bytes(&pdf_bytes, true).expect("validate tagged pdf");
            assert!(val.valid, "profile `{profile}` validation errors: {:?}", val.errors);
        }

        // 2. Pure-Rust QR code matrix + PNG encoding
        let qr = encode_qr_matrix("https://zenko.dev/zcraft").expect("qr matrix");
        assert!(qr.version >= 1 && qr.size >= 21);
        let qr_png = qr_matrix_to_png(&qr, 4, 4, constants::Rgb8::new(15, 15, 18), constants::Rgb8::new(255, 255, 255))
            .expect("qr png");
        assert!(qr_png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 3. Visual Pixel Diff: identical == 100% vs modified < 100% with diff_bboxes + Vermilion heatmap PNG
        let (pdf_v1, _) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Contract v1".into()),
            blocks: flex_blocks.clone(),
            ..Default::default()
        })
        .expect("pdf v1");
        let same_diff = visual_diff_pdf_bytes(pdf_v1.clone(), pdf_v1.clone(), Some("1"), Some(96.0), 8)
            .expect("same vdiff");
        assert!(same_diff.identical);
        assert_eq!(same_diff.overall_similarity_pct, 100.0);
        assert!(same_diff.pages[0].diff_bboxes.is_empty());

        let (pdf_v2, _) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Contract v2 — Updated Total $99,999".into()),
            markdown: Some("# Contract v2\n\nCompletely different summary clause.".into()),
            ..Default::default()
        })
        .expect("pdf v2");
        let changed_diff = visual_diff_pdf_bytes(pdf_v1, pdf_v2, Some("1"), Some(96.0), 8)
            .expect("changed vdiff");
        assert!(!changed_diff.identical);
        assert!(changed_diff.overall_similarity_pct < 100.0);
        assert!(changed_diff.pages[0].changed_pixels > 100);
        assert!(!changed_diff.pages[0].diff_bboxes.is_empty());
        assert!(changed_diff.pages[0].heatmap_png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 4. DOCX Flex Layout + QR Code + Embedded Media surviving docx_to_pdf_bytes!
        let (docx_bytes, docx_rcpt) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Flex Invoice DOCX".into()),
            blocks: flex_blocks,
            ..Default::default()
        })
        .expect("flex docx");
        assert!(docx_rcpt.images_embedded >= 1, "QR code should embed as image in DOCX");
        let docx_val = validate_docx_bytes(&docx_bytes).expect("validate flex docx");
        assert!(docx_val.valid, "flex docx errors: {:?}", docx_val.errors);

        let (inspected, media_map) = inspect_docx_with_media(&docx_bytes, None).expect("inspect docx media");
        assert!(inspected.media_count >= 1);
        // Embedded top-level image test: build a DOCX with a top-level QR + image and verify docx_to_pdf renders it!
        let (docx_top_img, docx_top_rcpt) = build_docx_bytes(&DocxCreateSpec {
            title: Some("DOCX With Embedded Image".into()),
            blocks: vec![
                ZCraftBlock::Heading { level: 1, text: "Visual Memo".into() },
                ZCraftBlock::QrCode {
                    data: "https://zenko.dev/verify/docx-media".into(),
                    label: Some("Embedded DOCX QR".into()),
                    size_pt: Some(96.0),
                },
            ],
            ..Default::default()
        })
        .expect("docx top img");
        assert_eq!(docx_top_rcpt.images_embedded, 1);
        let (top_summary, top_media) = inspect_docx_with_media(&docx_top_img, None).expect("top media");
        assert!(!top_media.is_empty(), "expected extracted word/media bytes");
        assert!(top_summary.doc.blocks.iter().any(|b| matches!(b, ZCraftBlock::Image { path, .. } if path.starts_with("mem://word/media/"))));
        let (docx_pdf, docx_pdf_rcpt) = docx_to_pdf_bytes(&docx_top_img, None, None).expect("docx->pdf with image");
        assert!(docx_pdf_rcpt.pages >= 1);
        let docx_pngs = render_pdf_pages_to_png(docx_pdf, Some("1"), Some(96.0)).expect("render docx pdf");
        assert!(docx_pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        let _ = media_map;

        // 5. Corporate PPTX SlideMaster & Theme Cloning
        let (tpl_base, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Corporate Brand Master".into()),
            theme: Some("executive_slate".into()),
            aspect: Some("4:3".into()),
            slides: vec![SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                title: "Master Cover".into(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("template pptx");
        // Inject a distinctive corporate marker into template theme1.xml to prove byte-for-byte cloning!
        let mut tpl_arch = OoxmlArchive::from_bytes(&tpl_base).expect("open tpl");
        let theme_xml = tpl_arch.read_entry_utf8("ppt/theme/theme1.xml").unwrap();
        let branded_theme = theme_xml.replace("Zenko603010", "AcmeCorporateBrandPalette");
        tpl_arch.write_entry("ppt/theme/theme1.xml", branded_theme.as_bytes()).unwrap();
        let branded_tpl_bytes = tpl_arch.to_bytes().unwrap();

        let (cloned_pptx, cloned_rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Q4 Board Deck".into()),
            slides: vec![
                SlideSpec {
                    layout: Some(SlideLayoutKind::Title),
                    title: "Q4 Board Deck".into(),
                    subtitle: Some("Cloned Brand Master".into()),
                    ..Default::default()
                },
                SlideSpec {
                    layout: Some(SlideLayoutKind::Bullets),
                    title: "Key Wins".into(),
                    bullets: vec!["Inherited corporate theme".into(), "Inherited 4:3 aspect".into()],
                    ..Default::default()
                },
            ],
            template_pptx: Some(branded_tpl_bytes),
            ..Default::default()
        })
        .expect("cloned pptx");
        assert!(cloned_rcpt.cloned_template);
        assert_eq!(cloned_rcpt.aspect, "4:3");
        let cloned_view = OoxmlArchiveView::from_bytes(&cloned_pptx).expect("open cloned");
        assert!(
            cloned_view
                .read_entry_utf8("ppt/theme/theme1.xml")
                .unwrap()
                .contains("AcmeCorporateBrandPalette"),
            "cloned PPTX must preserve corporate theme byte-for-byte!"
        );
        let schema = audit_ooxml_schema(&cloned_view, "pptx");
        assert!(schema.schema_valid, "cloned PPTX OPC faults: {:?}", schema.faults);
        let pptx_val = validate_pptx_bytes(&cloned_pptx).expect("validate cloned pptx");
        assert!(pptx_val.valid, "cloned PPTX validation errors: {:?}", pptx_val.errors);
    }

    #[test]
    fn track3_latex_omml_math_smart_diagrams_and_streaming_excel() {
        // 1. Pure-Rust LaTeX <-> OMML bidirectional round-trip + DOCX & PDF rendering
        let quadratic = r"x = \frac{-b \pm \sqrt{b^{2} - 4ac}}{2a}";
        let omml = latex_to_omml(quadratic, true);
        assert!(omml.contains("<m:oMathPara") && omml.contains("<m:f>") && omml.contains("<m:rad>"));
        let back_latex = omml_to_latex(&omml);
        assert!(
            back_latex.contains(r"\frac{") && back_latex.contains(r"\sqrt{"),
            "unexpected OMML->LaTeX output: `{back_latex}`"
        );
        let uni = latex_to_unicode(r"\sum_{i=1}^{n} \alpha_{i}^{2} \le \infty");
        assert!(uni.contains('∑') && uni.contains('α') && uni.contains('≤') && uni.contains('∞'));

        // Currency must NOT be treated as inline math, whereas `$E = mc^2$` MUST!
        assert!(split_first_inline_math("Budget is $5,000 for Q1 and $12.50 per unit.").is_none());
        let inline_hit = split_first_inline_math("Einstein proved $E = mc^{2}$ in 1905.");
        assert_eq!(
            inline_hit,
            Some(("Einstein proved ", "E = mc^{2}", " in 1905."))
        );

        let math_md = "# Physics & Finance\n\nEnergy obeys $E = mc^{2}$ while revenue hit $5,000.\n\n$$\nx = \\frac{-b \\pm \\sqrt{b^{2} - 4ac}}{2a}\n$$\n";
        let (math_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Math Specification".into()),
            markdown: Some(math_md.into()),
            blocks: vec![ZCraftBlock::Equation {
                latex: r"\sum_{i=1}^{n} x_{i}^{2}".into(),
                label: Some("1".into()),
            }],
            ..Default::default()
        })
        .expect("build math docx");
        let math_docx_val = validate_docx_bytes(&math_docx).expect("validate math docx");
        assert!(math_docx_val.valid, "math docx errors: {:?}", math_docx_val.errors);
        let math_view = OoxmlArchiveView::from_bytes(&math_docx).expect("open math docx");
        let doc_xml = math_view.read_entry_utf8("word/document.xml").unwrap();
        assert!(doc_xml.contains("<m:oMathPara") && doc_xml.contains("<m:f>"));
        assert!(doc_xml.contains("$5,000"), "currency must survive untouched");

        // Round-trip OMML -> LaTeX back out of DOCX via docx_to_markdown!
        let rt_md = docx_to_markdown(&math_docx).expect("math docx->md");
        assert!(
            rt_md.contains(r"\frac{") && rt_md.contains(r"\sqrt{"),
            "expected LaTeX round-trip in docx_to_markdown: {rt_md}"
        );

        // PDF equation layout (stacked fraction + Unicode math + Tagged PDF/UA-1!)
        let (math_pdf, math_pdf_rcpt) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("Math Specification PDF".into()),
            conformance: Some("pdf_ua1".into()),
            markdown: Some(math_md.into()),
            blocks: vec![ZCraftBlock::Equation {
                latex: r"\sum_{i=1}^{n} \alpha_{i} x_{i}^{2} \approx \beta".into(),
                label: Some("2".into()),
            }],
            ..Default::default()
        })
        .expect("build math pdf");
        assert!(math_pdf_rcpt.tagged);
        let math_pngs = render_pdf_pages_to_png(math_pdf, Some("1"), Some(96.0)).expect("render math pdf");
        assert!(math_pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. Smart PPTX Diagram Layouts (Timeline, Process, Funnel, Matrix2x2)
        let (diag_pptx, diag_rcpt) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Smart Diagrams Deck".into()),
            default_animation: Some(SlideAnimationKind::Fade),
            slides: vec![
                SlideSpec {
                    title: "2026 Product Roadmap".into(),
                    diagram: Some(SlideDiagramSpec {
                        kind: SlideDiagramKind::Timeline,
                        items: vec![
                            SlideDiagramItem { title: "Q1 Core".into(), metric: Some("v0.1".into()), detail: Some("PDF + OOXML IR".into()) },
                            SlideDiagramItem { title: "Q2 Visual".into(), metric: Some("v0.2".into()), detail: Some("Hayro PNG + Charts".into()) },
                            SlideDiagramItem { title: "Q3 Enterprise".into(), metric: Some("v0.3".into()), detail: Some("PDF/UA-1 + Visual Diff".into()) },
                            SlideDiagramItem { title: "Q4 Scale".into(), metric: Some("v1.0".into()), detail: Some("Math + Streaming + MCP".into()) },
                        ],
                    }),
                    ..Default::default()
                },
                SlideSpec {
                    title: "Document Pipeline".into(),
                    diagram: Some(SlideDiagramSpec {
                        kind: SlideDiagramKind::Process,
                        items: vec![
                            SlideDiagramItem { title: "Ingest".into(), metric: Some("18 formats".into()), detail: Some("Zero-regex parser".into()) },
                            SlideDiagramItem { title: "Transform".into(), metric: Some("O(1) RAM".into()), detail: Some("Surgical OOXML".into()) },
                            SlideDiagramItem { title: "Verify".into(), metric: Some("0-100 QA".into()), detail: Some("OPC + Arlington".into()) },
                        ],
                    }),
                    ..Default::default()
                },
                SlideSpec {
                    title: "Conversion Funnel".into(),
                    diagram: Some(SlideDiagramSpec {
                        kind: SlideDiagramKind::Funnel,
                        items: vec![
                            SlideDiagramItem { title: "Visitors".into(), metric: Some("100,000".into()), detail: Some("Organic + Direct".into()) },
                            SlideDiagramItem { title: "Signups".into(), metric: Some("18,400".into()), detail: Some("18.4% conversion".into()) },
                            SlideDiagramItem { title: "Active".into(), metric: Some("6,200".into()), detail: Some("Weekly teams".into()) },
                            SlideDiagramItem { title: "Enterprise".into(), metric: Some("420".into()), detail: Some("Annual contracts".into()) },
                        ],
                    }),
                    ..Default::default()
                },
                SlideSpec {
                    title: "Priority Matrix".into(),
                    diagram: Some(SlideDiagramSpec {
                        kind: SlideDiagramKind::Matrix2x2,
                        items: vec![
                            SlideDiagramItem { title: "Quick Wins".into(), metric: Some("High Impact".into()), detail: Some("Font cache & zero-copy".into()) },
                            SlideDiagramItem { title: "Big Bets".into(), metric: Some("Strategic".into()), detail: Some("Pure-Rust Math + MCP".into()) },
                            SlideDiagramItem { title: "Fill-ins".into(), metric: Some("Low Effort".into()), detail: Some("Extra themes".into()) },
                            SlideDiagramItem { title: "Defer".into(), metric: Some("Low ROI".into()), detail: Some("Legacy macros".into()) },
                        ],
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build smart diagram pptx");
        assert_eq!(diag_rcpt.slide_count, 4);
        assert!(diag_rcpt.layout_audit.zero_overflows, "diagram overflows: {:?}", diag_rcpt.layout_audit.overflows);
        assert!(diag_rcpt.layout_audit.zero_overlaps, "diagram overlaps: {:?}", diag_rcpt.layout_audit.overlaps);
        let diag_val = validate_pptx_bytes(&diag_pptx).expect("validate diagram pptx");
        assert!(diag_val.valid, "diagram pptx errors: {:?}", diag_val.errors);
        let (diag_pdf, diag_pdf_rcpt) = pptx_to_pdf_bytes(&diag_pptx, Some("obsidian_vermilion")).expect("diagram pptx->pdf");
        assert_eq!(diag_pdf_rcpt.pages, 4);
        let diag_pngs = render_pdf_pages_to_png(diag_pdf, Some("1"), Some(72.0)).expect("diagram png");
        assert!(diag_pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 3. Streaming Large-Excel Reader (10,000 rows, bounded 64 KiB DEFLATE chunks, early-exit & filter!)
        let mut big_rows = Vec::with_capacity(10_000);
        for r in 1..=10_000u32 {
            let region = match r % 4 {
                0 => "EMEA",
                1 => "AMER",
                2 => "APAC",
                _ => "LATAM",
            };
            big_rows.push(vec![
                json!(format!("ORD-{r:05}")),
                json!(region),
                json!(f64::from(r) * 1.5),
            ]);
        }
        let (big_xlsx, _) = build_xlsx_bytes(&XlsxCreateSpec {
            title: Some("10k Streaming Ledger".into()),
            sheets: vec![SheetSpec {
                name: "Orders".into(),
                headers: vec!["OrderID".into(), "Region".into(), "Amount".into()],
                rows: big_rows,
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build 10k xlsx");

        // Early-exit window read (offset 50, max 25): should NOT scan all 10,001 rows!
        let early = stream_xlsx_rows_bytes(
            &big_xlsx,
            &XlsxStreamRequest {
                sheet: Some("Orders".into()),
                offset_row: 50,
                max_rows: Some(25),
                filter_contains: None,
                include_header: true,
                count_all_rows: false,
            },
        )
        .expect("early stream");
        assert_eq!(early.headers, vec!["OrderID", "Region", "Amount"]);
        assert_eq!(early.rows_returned, 25);
        assert!(early.has_more);
        assert_eq!(early.next_offset_row, Some(75));
        assert!(
            early.rows_scanned < 200,
            "early-exit streaming should stop immediately, scanned {}",
            early.rows_scanned
        );
        assert_eq!(early.rows[0].cells[0], "ORD-00050");

        // Filtered streaming read across all 10,000 rows (`EMEA` + `ORD-099`)
        let filtered = stream_xlsx_rows_bytes(
            &big_xlsx,
            &XlsxStreamRequest {
                sheet: Some("Orders".into()),
                offset_row: 0,
                max_rows: Some(50),
                filter_contains: Some("ORD-0999".into()),
                include_header: true,
                count_all_rows: true,
            },
        )
        .expect("filtered stream");
        assert_eq!(filtered.rows_scanned, 10_001);
        assert_eq!(filtered.rows_returned, 10); // ORD-09990 .. ORD-09999
        assert!(!filtered.has_more);
    }

    #[test]
    fn declarative_template_catalog_compiles_all_12_presets_and_recommends_deterministically() {
        let all = list_templates(None, None);
        assert_eq!(all.len(), 12);
        let themes = list_zcraft_themes();
        assert!(themes.iter().any(|t| t.is_default_print && t.id == DEFAULT_PRINT_THEME_ID));
        assert!(themes.iter().any(|t| t.is_default_deck && t.id == DEFAULT_DECK_THEME_ID));

        // 1. Token-intersection recommender picks the right template without regex/if-else
        let inv_rec = recommend_templates("create a billing invoice for client payment", Some(TemplateFormat::Pdf), 1);
        assert_eq!(inv_rec.first().map(|t| t.id.as_str()), Some("invoice"));
        let pitch_rec = recommend_templates("series A investor startup pitch slides", Some(TemplateFormat::Pptx), 1);
        assert_eq!(pitch_rec.first().map(|t| t.id.as_str()), Some("pitch_deck"));
        let rfc_rec = recommend_templates("architecture RFC technical spec", Some(TemplateFormat::Docx), 1);
        assert_eq!(rfc_rec.first().map(|t| t.id.as_str()), Some("technical_spec"));

        // 2. Compile & validate EVERY built-in template across its supported formats!
        for desc in ZCRAFT_TEMPLATE_CATALOG {
            if desc.supports(TemplateFormat::Pdf) {
                let pdf_spec = compile_pdf_from_template(desc.id, None, PdfCreateSpec::default())
                    .unwrap_or_else(|e| panic!("pdf template `{}` failed: {e}", desc.id));
                assert_eq!(pdf_spec.theme.as_deref(), Some(DEFAULT_PRINT_THEME_ID));
                let (pdf_bytes, rcpt) = build_pdf_bytes(&pdf_spec)
                    .unwrap_or_else(|e| panic!("build pdf `{}` failed: {e}", desc.id));
                assert!(rcpt.pages >= 1);
                let val = validate_pdf_bytes(&pdf_bytes, false).expect("validate template pdf");
                assert!(val.valid, "template `{}` PDF errors: {:?}", desc.id, val.errors);
            }
            if desc.supports(TemplateFormat::Docx) {
                let docx_spec = compile_docx_from_template(desc.id, None, DocxCreateSpec::default())
                    .unwrap_or_else(|e| panic!("docx template `{}` failed: {e}", desc.id));
                assert_eq!(docx_spec.theme.as_deref(), Some(DEFAULT_PRINT_THEME_ID));
                let (docx_bytes, _) = build_docx_bytes(&docx_spec)
                    .unwrap_or_else(|e| panic!("build docx `{}` failed: {e}", desc.id));
                let val = validate_docx_bytes(&docx_bytes).expect("validate template docx");
                assert!(val.valid, "template `{}` DOCX errors: {:?}", desc.id, val.errors);
            }
            if desc.supports(TemplateFormat::Pptx) {
                let pptx_spec = compile_pptx_from_template(desc.id, None, PptxCreateSpec::default())
                    .unwrap_or_else(|e| panic!("pptx template `{}` failed: {e}", desc.id));
                assert_eq!(pptx_spec.theme.as_deref(), Some(DEFAULT_DECK_THEME_ID));
                let (pptx_bytes, rcpt) = build_pptx_bytes(&pptx_spec)
                    .unwrap_or_else(|e| panic!("build pptx `{}` failed: {e}", desc.id));
                assert!(rcpt.layout_audit.zero_overflows, "template `{}` overflows: {:?}", desc.id, rcpt.layout_audit.overflows);
                assert!(rcpt.layout_audit.zero_overlaps, "template `{}` overlaps: {:?}", desc.id, rcpt.layout_audit.overlaps);
                let val = validate_pptx_bytes(&pptx_bytes).expect("validate template pptx");
                assert!(val.valid, "template `{}` PPTX errors: {:?}", desc.id, val.errors);
            }
        }

        // 3. Theme override + custom user data override work cleanly
        let custom_data = json!({
            "invoice_number": "INV-CUSTOM-999",
            "client_name": "Helios Quantum",
            "total_due": "$42,000.00"
        });
        let spec = compile_pdf_from_template(
            "invoice",
            Some(&custom_data),
            PdfCreateSpec {
                theme: Some("executive_slate".into()),
                conformance: Some("pdf_a2b_ua1".into()),
                ..Default::default()
            },
        )
        .expect("custom invoice");
        assert_eq!(spec.theme.as_deref(), Some("executive_slate"));
        let (bytes, rcpt) = build_pdf_bytes(&spec).expect("build custom invoice");
        assert!(rcpt.tagged);
        let inspected = inspect_pdf_bytes(&bytes, None).expect("inspect custom invoice");
        let plain = inspected.plain_text();
        assert!(plain.contains("INV-CUSTOM-999") && plain.contains("Helios Quantum"));
    }

    #[test]
    fn fast_png_encoder_and_shared_arc_render_matches_spec_on_multislide_deck() {
        let pptx_spec = compile_pptx_from_template("pitch_deck", None, PptxCreateSpec::default())
            .expect("compile pitch_deck");
        let (pptx_bytes, rcpt) = build_pptx_bytes(&pptx_spec).expect("build pitch_deck");
        assert_eq!(rcpt.slide_count, 6);

        let (pdf_bytes, _) = pptx_to_pdf_bytes(&pptx_bytes, None).expect("pptx to pdf");
        let shared = std::sync::Arc::new(pdf_bytes);
        let (total, frames) =
            render_pdf_arc_pages_to_png(shared, Some("1-6"), Some(100.0)).expect("render 1-6");
        assert_eq!(total, 6);
        assert_eq!(frames.len(), 6);
        for (idx, frame) in frames.iter().enumerate() {
            assert_eq!(frame.page, (idx + 1) as u32);
            assert!(frame.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            // Strict third-party PNG decode via `krilla::image::Image::from_png` proves spec compliance.
            let decoded = krilla::image::Image::from_png(frame.png_bytes.clone().into(), true)
                .expect("fast PNG must decode strictly");
            assert_eq!(decoded.size().0, u32::from(frame.width_px));
            assert_eq!(decoded.size().1, u32::from(frame.height_px));
        }
    }

    #[test]
    fn watermarked_pdf_passes_standard_qa_and_fails_strict_pdf_a() {
        let spec = compile_pdf_from_template("invoice", None, PdfCreateSpec::default())
            .expect("compile invoice");
        let (pdf_bytes, _) = build_pdf_bytes(&spec).expect("build invoice");
        let (watermarked, _) = watermark_pdf_bytes(&pdf_bytes, "REVIEW", None).expect("watermark");

        let standard_qa =
            run_zcraft_qa_gate("pdf", &watermarked, false, false).expect("standard qa");
        assert!(
            standard_qa.passed && standard_qa.score_0_100 == 100,
            "standard PDF 1.7 watermark must pass QA cleanly: {:?}",
            standard_qa
        );

        let pdf_a_qa = run_zcraft_qa_gate("pdf", &watermarked, true, false).expect("pdf_a qa");
        assert!(
            !pdf_a_qa.passed,
            "strict PDF/A must still reject unembedded Standard-14 overlay fonts"
        );
    }

    #[test]
    fn compress_pdf_deduplicates_duplicate_embedded_streams_after_merge() {
        let spec = compile_pdf_from_template("invoice", None, PdfCreateSpec::default())
            .expect("compile invoice");
        let (single_pdf, _) = build_pdf_bytes(&spec).expect("build single invoice");

        // Merging two copies duplicates the embedded TrueType font streams and content streams.
        let (merged_pdf, merge_rcpt) =
            merge_pdf_bytes(&[single_pdf.as_slice(), single_pdf.as_slice()]).expect("merge 2x");
        assert_eq!(merge_rcpt.total_pages, 2);

        let (compressed_pdf, comp_rcpt) =
            compress_pdf_bytes(&merged_pdf, false).expect("compress merged");
        assert!(
            comp_rcpt.streams_deduplicated >= 1,
            "expected duplicate font/content streams to be deduplicated: {:?}",
            comp_rcpt
        );
        assert!(
            comp_rcpt.after_bytes < comp_rcpt.before_bytes,
            "expected compressed merged PDF to shrink ({} -> {})",
            comp_rcpt.before_bytes,
            comp_rcpt.after_bytes
        );
        assert!(
            comp_rcpt.savings_pct >= 20.0,
            "expected >=20% savings from stream dedup on merged PDF, got {}%",
            comp_rcpt.savings_pct
        );

        let val = validate_pdf_bytes(&compressed_pdf, false).expect("validate deduplicated pdf");
        assert!(val.valid, "deduplicated PDF validation errors: {:?}", val.errors);
        assert_eq!(val.page_count, 2);

        let frames = render_pdf_pages_to_png(compressed_pdf, Some("1-2"), Some(96.0))
            .expect("render deduplicated pdf");
        assert_eq!(frames.len(), 2);
        for frame in frames {
            assert!(frame.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }

    #[test]
    fn docx_inspect_and_preview_preserve_theme_cards_columns_callouts_and_pptx_notes() {
        let blocks = vec![
            ZCraftBlock::Callout {
                title: Some("Architecture Note".into()),
                text: "All rendering stays pure Rust with zero LibreOffice dependencies.".into(),
            },
            ZCraftBlock::CodeBlock {
                language: Some("rust".into()),
                code: "fn verify() -> bool {\n    true\n}".into(),
            },
            ZCraftBlock::Card {
                title: Some("Executive Summary".into()),
                subtitle: Some("Q4 Infrastructure Review".into()),
                accent_bar: true,
                blocks: vec![ZCraftBlock::Paragraph {
                    text: "Latency dropped 91% after zero-copy caching.".into(),
                    bold: false,
                    italic: false,
                    muted: false,
                }],
            },
            ZCraftBlock::Columns {
                columns: vec![
                    vec![ZCraftBlock::Card {
                        title: Some("Left Metric".into()),
                        subtitle: None,
                        accent_bar: true,
                        blocks: vec![ZCraftBlock::Paragraph {
                            text: "Peak RAM stayed under 60 MB.".into(),
                            bold: false,
                            italic: false,
                            muted: false,
                        }],
                    }],
                    vec![ZCraftBlock::QrCode {
                        data: "https://zenko.dev/zcraft/fidelity".into(),
                        label: Some("Scan verification".into()),
                        size_pt: Some(84.0),
                    }],
                ],
                ratios: vec![0.6, 0.4],
                gap_pt: Some(14.0),
            },
        ];

        let (slate_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Fidelity Report".into()),
            theme: Some("executive_slate".into()),
            blocks,
            ..Default::default()
        })
        .expect("build slate docx");

        let (summary, media) =
            inspect_docx_with_media(&slate_docx, None).expect("inspect slate docx");
        assert_eq!(summary.detected_theme.as_deref(), Some("executive_slate"));
        assert!(
            summary
                .doc
                .blocks
                .iter()
                .any(|b| matches!(b, ZCraftBlock::Callout { title: Some(t), .. } if t == "Architecture Note")),
            "expected Callout block reconstructed: {:?}",
            summary.doc.blocks
        );
        assert!(
            summary
                .doc
                .blocks
                .iter()
                .any(|b| matches!(b, ZCraftBlock::CodeBlock { code, .. } if code.contains("fn verify()"))),
            "expected CodeBlock reconstructed: {:?}",
            summary.doc.blocks
        );
        assert!(
            summary
                .doc
                .blocks
                .iter()
                .any(|b| matches!(b, ZCraftBlock::Card { title: Some(t), accent_bar: true, .. } if t == "Executive Summary")),
            "expected Card block reconstructed: {:?}",
            summary.doc.blocks
        );
        assert!(
            summary.doc.blocks.iter().any(|b| matches!(
                b,
                ZCraftBlock::Columns { columns, .. }
                    if columns.len() == 2
                        && columns[0].iter().any(|c| matches!(c, ZCraftBlock::Card { .. }))
                        && columns[1].iter().any(|c| matches!(c, ZCraftBlock::Image { .. }))
            )),
            "expected Columns with nested Card + Image reconstructed: {:?}",
            summary.doc.blocks
        );
        assert!(
            !media.is_empty(),
            "expected QR image nested inside Columns cell to be extracted into media map"
        );

        let (preview_pdf, rcpt) =
            docx_to_pdf_bytes(&slate_docx, None, None).expect("high-fidelity docx->pdf");
        assert_eq!(rcpt.theme, "executive_slate");
        assert!(rcpt.pages >= 1);
        let pngs =
            render_pdf_pages_to_png(preview_pdf, Some("1"), Some(96.0)).expect("render docx pdf");
        assert!(pngs[0].png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // Verify dark `obsidian_vermilion` theme is also detected accurately.
        let (dark_docx, _) = build_docx_bytes(&DocxCreateSpec {
            title: Some("Dark Brief".into()),
            theme: Some("obsidian_vermilion".into()),
            blocks: vec![ZCraftBlock::Paragraph {
                text: "Obsidian dark canvas.".into(),
                bold: false,
                italic: false,
                muted: false,
            }],
            ..Default::default()
        })
        .expect("build dark docx");
        let dark_summary = inspect_docx_bytes(&dark_docx, None).expect("inspect dark docx");
        assert_eq!(
            dark_summary.detected_theme.as_deref(),
            Some("obsidian_vermilion")
        );

        // Verify PPTX inspector exposes slide speaker notes text on `SlideMetaSummary`.
        let (pptx_bytes, _) = build_pptx_bytes(&PptxCreateSpec {
            title: Some("Speaker Notes Deck".into()),
            slides: vec![SlideSpec {
                layout: Some(SlideLayoutKind::Title),
                title: "Opening".into(),
                notes: Some("Emphasize zero-copy caching and pure-Rust rendering.".into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build pptx with notes");
        let pptx_summary = inspect_pptx_bytes(&pptx_bytes, None).expect("inspect pptx notes");
        assert_eq!(pptx_summary.slides.len(), 1);
        assert!(pptx_summary.slides[0].has_notes);
        assert_eq!(
            pptx_summary.slides[0].notes.as_deref(),
            Some("Emphasize zero-copy caching and pure-Rust rendering.")
        );
    }

    #[test]
    fn wave1_panics_zip_bombs_depth_and_template_bombs_are_bounded() {
        // 1. Non-ASCII 6-byte string must NOT panic in Rgb8::from_hex
        assert_eq!(crate::constants::Rgb8::from_hex("日本"), None);
        assert_eq!(crate::constants::Rgb8::from_hex("ééé"), None);
        assert_eq!(
            crate::constants::Rgb8::from_hex("#ea5829"),
            Some(crate::constants::Rgb8::new(234, 88, 41))
        );

        // 2. PDF search matching the very last 2 characters of a long line must NOT panic
        let (pdf_bytes, _) = build_pdf_bytes(&PdfCreateSpec {
            title: Some("End-Of-Line Search Test".into()),
            blocks: vec![ZCraftBlock::Paragraph {
                text: "This is a long sentence ending with unique token ZZ".into(),
                bold: false,
                italic: false,
                muted: false,
            }],
            ..Default::default()
        })
        .expect("build search pdf");
        let hits = search_pdf_bytes(&pdf_bytes, "ZZ", true, Some(10)).expect("search end of line");
        assert!(!hits.hits.is_empty(), "expected end-of-line match without panic");

        // 3. Narrow line chart with long category labels must NOT panic on clamp
        let (chart_pdf, _) = build_pdf_bytes(&PdfCreateSpec {
            blocks: vec![ZCraftBlock::Columns {
                columns: vec![
                    vec![ZCraftBlock::Chart {
                        chart: ChartSpec {
                            kind: ChartKind::Line,
                            title: Some("Narrow".into()),
                            categories: vec!["VeryLongCategoryName".into()],
                            series: vec![ChartSeries {
                                name: "S".into(),
                                values: vec![10.0],
                            }],
                            ..Default::default()
                        },
                    }],
                    vec![ZCraftBlock::Paragraph {
                        text: "Right".into(),
                        bold: false,
                        italic: false,
                        muted: false,
                    }],
                    vec![ZCraftBlock::Paragraph {
                        text: "Col3".into(),
                        bold: false,
                        italic: false,
                        muted: false,
                    }],
                    vec![ZCraftBlock::Paragraph {
                        text: "Col4".into(),
                        bold: false,
                        italic: false,
                        muted: false,
                    }],
                ],
                ratios: vec![0.1, 0.3, 0.3, 0.3],
                gap_pt: Some(10.0),
            }],
            ..Default::default()
        })
        .expect("narrow chart must not panic");
        assert!(!chart_pdf.is_empty());

        // 4. Deeply nested LaTeX & OMML must not stack-overflow
        let deep_latex = format!("{}x{}", "{".repeat(200), "}".repeat(200));
        let _ = latex_to_omml(&deep_latex, false);
        let deep_omml = format!("{}<m:t>x</m:t>{}", "<m:e>".repeat(200), "</m:e>".repeat(200));
        let _ = omml_to_latex(&deep_omml);

        // 5. Exponential nested `{{#each}}` template bomb must stay bounded & fast
        let bomb = "{{#each a}}{{#each a}}{{#each a}}{{#each a}}{{#each a}}{{#each a}}X{{/each}}{{/each}}{{/each}}{{/each}}{{/each}}{{/each}}";
        let vars = json!({ "a": [1,2,3,4,5,6,7,8,9,10] });
        let rendered = render_template(bomb, &vars);
        assert!(rendered.rendered.len() <= crate::constants::MAX_TEMPLATE_OUTPUT_BYTES);

        // 6. Formula parser deep nesting & lookup range cap must return errors instead of crashing
        let mut wb = WorkbookModel {
            title: None,
            sheets: vec![SheetGrid {
                name: "S".into(),
                cells: BTreeMap::from([
                    (
                        CellCoord::new(0, 0),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some(format!("{}1{}", "(".repeat(120), ")".repeat(120))),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(1, 0),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some(r#"VLOOKUP("x", A1:Z50000, 2, FALSE)"#.into()),
                            ..Default::default()
                        },
                    ),
                ]),
                ..Default::default()
            }],
            ..Default::default()
        };
        let check = evaluate_workbook_formulas(&mut wb, false);
        assert!(check.errors.len() >= 2, "expected bounded formula errors: {:?}", check.errors);
    }

    #[test]
    fn wave2_engine_correctness_pdf_docx_pptx_xlsx_charts_ipynb_and_presets() {
        // 1. Jupyter `.ipynb` `text/plain` outputs must NOT be dropped by broken JSON pointer
        let nb = json!({
            "nbformat": 4,
            "metadata": { "kernelspec": { "language": "python" } },
            "cells": [{
                "cell_type": "code",
                "source": ["print(42)\n"],
                "outputs": [{
                    "output_type": "execute_result",
                    "data": { "text/plain": ["42"] }
                }]
            }]
        })
        .to_string();
        let ingested =
            convert_bytes_to_markdown("demo.ipynb", nb.as_bytes(), 0, None).expect("ingest ipynb");
        assert!(
            ingested.markdown.contains("42"),
            "expected Jupyter text/plain output in markdown: {}",
            ingested.markdown
        );

        // 2. Charts with no title emit exactly ONE `<c:autoTitleDeleted` element (valid ECMA-376)
        let chart_xml = render_chart_space_xml(
            &ChartSpec {
                kind: ChartKind::Column,
                title: None,
                categories: vec!["Q1".into(), "Q2".into()],
                series: vec![ChartSeries {
                    name: "Net".into(),
                    values: vec![10.0, 20.0],
                }],
                ..Default::default()
            },
            resolve_theme(None),
        );
        assert_eq!(chart_xml.matches("autoTitleDeleted").count(), 1);

        // 3. `numfmt` must NOT misclassify `#,##0 USD` or `0.00 ms` as dates
        assert_eq!(format_excel_number(1250.0, "#,##0 USD"), "1,250 USD");
        assert_eq!(format_excel_number(4.5, "0.00 ms"), "4.50 ms");

        // 4. Formula engine: `IFERROR(MissingSheet!A1, 99)`, left-associative `2^3^2 == 64`,
        //    and `COUNTIF(A1:A3, ">10")` must NOT count text headers as > 10!
        let mut wb = WorkbookModel {
            title: None,
            sheets: vec![SheetGrid {
                name: "Data".into(),
                cells: BTreeMap::from([
                    (
                        CellCoord::new(0, 0),
                        CellData {
                            value: CellValue::Text("Revenue".into()),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(1, 0),
                        CellData {
                            value: CellValue::Number(5.0),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(2, 0),
                        CellData {
                            value: CellValue::Number(25.0),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(0, 1),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some("IFERROR(MissingSheet!A1, 99)".into()),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(1, 1),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some("2^3^2".into()),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(2, 1),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some(r#"COUNTIF(A1:A3, ">10")"#.into()),
                            ..Default::default()
                        },
                    ),
                ]),
                ..Default::default()
            }],
            ..Default::default()
        };
        let eval = evaluate_workbook_formulas(&mut wb, true);
        assert!(eval.errors.is_empty(), "unexpected formula errors: {:?}", eval.errors);
        assert_eq!(
            wb.sheets[0].cells.get(&CellCoord::new(0, 1)).map(|c| &c.value),
            Some(&CellValue::Number(99.0))
        );
        assert_eq!(
            wb.sheets[0].cells.get(&CellCoord::new(1, 1)).map(|c| &c.value),
            Some(&CellValue::Number(64.0))
        );
        assert_eq!(
            wb.sheets[0].cells.get(&CellCoord::new(2, 1)).map(|c| &c.value),
            Some(&CellValue::Number(1.0))
        );

        // 5. SVG `<defs><style>...</style><clipPath><rect/></clipPath></defs>` must not leak clip rect
        let svg = r##"<svg viewBox="0 0 100 100"><defs><style>.a{fill:red}</style><clipPath id="c"><rect x="0" y="0" width="50" height="50"/></clipPath></defs><circle cx="50" cy="50" r="20" fill="#ea5829"/></svg>"##;
        let canvas = parse_svg_canvas(svg, resolve_theme(None));
        assert_eq!(
            canvas.primitives.len(),
            1,
            "nested <defs><clipPath><rect/> must not render visibly: {:?}",
            canvas.primitives
        );

        // 6. Template preset defaults keep page/slide numbers ON and honor explicit `null` omission
        let inv_spec = compile_pdf_from_template(
            "invoice",
            Some(&json!({ "payment_url": null, "notes": null })),
            PdfCreateSpec::default(),
        )
        .expect("compile invoice with null payment_url");
        assert!(inv_spec.page_numbers, "default PdfCreateSpec should preserve page_numbers=true");
        assert!(
            !inv_spec.blocks.iter().any(|b| matches!(b, ZCraftBlock::QrCode { .. })),
            "explicit payment_url: null should not leak sample payment QR"
        );
        let deck_spec =
            compile_pptx_from_template("pitch_deck", None, PptxCreateSpec::default())
                .expect("compile pitch_deck");
        assert!(deck_spec.slide_numbers, "default PptxCreateSpec should preserve slide_numbers=true");

        // 7. XLSX numeric XML persistence preserves sub-1e-10 scientific precision
        let (xlsx_bytes, _) = build_xlsx_bytes(&XlsxCreateSpec {
            sheets: vec![SheetSpec {
                name: "Prec".into(),
                rows: vec![vec![json!(1.25e-12)]],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("build precision xlsx");
        let parsed_wb = parse_xlsx_workbook(&xlsx_bytes).expect("parse precision xlsx");
        match parsed_wb.sheets[0].cells.get(&CellCoord::new(0, 0)).map(|c| &c.value) {
            Some(CellValue::Number(v)) => assert!((*v - 1.25e-12).abs() < 1e-16, "got {v}"),
            other => panic!("expected preserved float, got {other:?}"),
        }
    }

    #[test]
    fn wave3_constants_mime_unicode_metrics_and_sparse_formula_fast_path() {
        // 1. Centralized MIME lookup serves inline SVG/PNG/PDF/DOCX accurately under `nosniff`
        assert_eq!(lookup_document_mime("svg"), "image/svg+xml");
        assert_eq!(lookup_document_mime("png"), "image/png");
        assert_eq!(lookup_document_mime("pdf"), "application/pdf");
        assert_eq!(lookup_document_mime("docx"), "application/vnd.openxmlformats-officedocument.wordprocessingml.document");
        assert_eq!(lookup_document_mime("unknown_bin"), "application/octet-stream");
        assert_eq!(lookup_image_mime("svg"), Some("image/svg+xml"));

        // 2. Latin-1 & typographic punctuation width measurement (em-dash, euro, bullets, smart quotes)
        let bundle = crate::fonts::FontBundle::load_system().expect("load system fonts");
        let w_plain = bundle.regular.measure_width_pt(11.0, "Q4 Margin 100");
        let w_typo = bundle
            .regular
            .measure_width_pt(11.0, "Q4 · Margin — €100 • “99%”");
        assert!(
            w_typo > w_plain,
            "typographic glyphs must measure wider than short plain string ({w_typo} <= {w_plain})"
        );

        // 3. Sparse range SUM fast-path skips absent cells while returning exact totals
        let mut wb = WorkbookModel {
            title: None,
            sheets: vec![SheetGrid {
                name: "Sparse".into(),
                cells: BTreeMap::from([
                    (
                        CellCoord::new(0, 0),
                        CellData {
                            value: CellValue::Number(12.5),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(499, 0),
                        CellData {
                            value: CellValue::Number(87.5),
                            ..Default::default()
                        },
                    ),
                    (
                        CellCoord::new(0, 1),
                        CellData {
                            value: CellValue::Empty,
                            formula: Some("SUM(A1:A500)".into()),
                            ..Default::default()
                        },
                    ),
                ]),
                ..Default::default()
            }],
            ..Default::default()
        };
        let eval = evaluate_workbook_formulas(&mut wb, true);
        assert!(eval.errors.is_empty(), "sparse SUM errors: {:?}", eval.errors);
        assert_eq!(
            wb.sheets[0].cells.get(&CellCoord::new(0, 1)).map(|c| &c.value),
            Some(&CellValue::Number(100.0))
        );
    }
}
