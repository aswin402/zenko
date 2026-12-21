//! Zenko ZCraft — 100% pure-Rust, zero-dependency Office & PDF productivity engine.
//!
//! Stage 1 delivers:
//! - Unified addressable IR (`ir::ZCraftDoc`, `NodeSelector`, zero-regex Markdown parser)
//! - Zip-bomb-safe lossless OOXML container + zero-regex XML FSM (`ooxml::OoxmlArchive`)
//! - Exact TrueType/OpenType glyph measurement & cross-platform font discovery (`fonts::FontBundle`)
//! - High-craft multi-page PDF compiler (`pdf::layout`, built on `krilla`)
//! - Structural PDF engine (`pdf::ops`: inspect, merge, split, watermark, AcroForm list & fill)
//! - Pure-Rust CPU PDF -> PNG rasterizer (`pdf::render`, built on `hayro`)
//! - Deterministic structural & PDF/A validator (`pdf::validate`)
//! - Linear-memory Myers/Patience document diffing (`diff`)

pub mod constants;
pub mod diff;
pub mod error;
pub mod fonts;
pub mod ir;
pub mod ooxml;
pub mod pdf;
pub mod template;
pub mod word;

pub use constants::{DEFAULT_THEME_ID, DOCUMENT_THEMES, PAGE_SIZE_PRESETS, resolve_page_size, resolve_theme};
pub use diff::{DiffEntry, DiffKind, DocumentDiffReport, diff_document_texts};
pub use error::{ErrorCategory, ZCraftError, ZCraftErrorReport, ZCraftResult};
pub use ir::{
    CellAlign, DetailLevel, DocumentFormat, NodeSelector, PageSummary, ZCraftBlock, ZCraftDoc,
    ZCraftMetadata, parse_markdown_to_blocks, parse_node_selector, parse_page_ranges,
};
pub use ooxml::{OoxmlArchive, XmlEvent, decode_xml_entities, escape_xml, scan_xml_events};
pub use pdf::{
    FormFieldInfo, PdfBuildReceipt, PdfCreateSpec, PdfMergeReceipt, PdfSplitReceipt,
    PdfValidationReport, PdfWatermarkReceipt, RenderedPagePng, build_pdf_bytes, fill_pdf_forms,
    inspect_pdf_bytes, list_pdf_forms_bytes, merge_pdf_bytes, render_pdf_pages_to_png,
    split_pdf_bytes, validate_pdf_bytes, watermark_pdf_bytes,
};
pub use template::{TemplateRenderResult, render_template};
pub use word::{
    DocxBuildReceipt, DocxCreateSpec, DocxEditReceipt, DocxEditRequest, DocxInspectSummary,
    DocxRedlineReceipt, DocxRedlineRequest, DocxTemplateReceipt, DocxValidationReport,
    build_docx_bytes, docx_to_markdown, docx_to_pdf_bytes, edit_docx_bytes,
    fill_docx_template_bytes, inspect_docx_bytes, redline_docx_bytes, validate_docx_bytes,
};

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Dictionary, Document as LopdfDoc, Object, Stream, StringFormat};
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
}
