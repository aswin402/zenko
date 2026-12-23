//! Round-trip portable JSON blueprint `dump` exporter (inspired by `iOfficeAI/OfficeCLI`).
//!
//! Walks an existing `.docx`, `.xlsx`, or `.pptx` document, strips volatile internal XML IDs
//! (`rsidR`, `paraId`, `textId`), and emits a clean, deterministic, replayable JSON blueprint
//! (`ZCraftBlueprint`) plus an addressable selector node table so agents can inspect, clone,
//! tweak, and rebuild complex documents cleanly without touching raw OOXML.

use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::OoxmlArchiveView;
use crate::ooxml_schema::{OoxmlSchemaReport, audit_ooxml_schema};
use crate::sheets::{CellValue, SheetSpec, XlsxCreateSpec, parse_xlsx_workbook};
use crate::slides::{
    PptxCreateSpec, SlideLayoutKind, SlideSpec, SlideTableSpec, parse_pptx_deck,
};
use crate::word::{DocxCreateSpec, inspect_docx_bytes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftNodeIndexEntry {
    pub selector: String,
    pub kind: String,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftBlueprint {
    pub format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub schema_report: OoxmlSchemaReport,
    /// Portable replayable spec compatible with `create_docx` / `create_xlsx` / `create_pptx`
    pub replay_spec: Value,
    /// Deterministic addressable node map (`p[N]`, `table[T].r[R].c[C]`, `Sheet!A1`, `slide[N].title`)
    pub nodes: Vec<ZCraftNodeIndexEntry>,
}

/// Dumps a `.docx`, `.xlsx`, or `.pptx` file into a portable, replayable `ZCraftBlueprint`.
pub fn dump_document_blueprint(format_ext: &str, bytes: &[u8]) -> ZCraftResult<ZCraftBlueprint> {
    let ext = format_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let schema_report = audit_ooxml_schema(&archive, &ext);

    match ext.as_str() {
        "docx" => dump_docx(bytes, schema_report),
        "xlsx" => dump_xlsx(bytes, schema_report),
        "pptx" => dump_pptx(bytes, schema_report),
        other => Err(ZCraftError::invalid_arg(
            format!("`dump` supports `.docx`, `.xlsx`, and `.pptx` (got `.{other}`)"),
            "Pass a `.docx`, `.xlsx`, or `.pptx` path to `dump`.",
        )),
    }
}

fn dump_docx(bytes: &[u8], schema_report: OoxmlSchemaReport) -> ZCraftResult<ZCraftBlueprint> {
    let summary = inspect_docx_bytes(bytes, None)?;
    let mut nodes = Vec::new();
    let mut p_idx = 0usize;
    let mut t_idx = 0usize;

    for block in &summary.doc.blocks {
        match block {
            crate::ir::ZCraftBlock::Heading { text, .. }
            | crate::ir::ZCraftBlock::Paragraph { text, .. } => {
                nodes.push(ZCraftNodeIndexEntry {
                    selector: format!("p[{p_idx}]"),
                    kind: "paragraph".into(),
                    preview: compact_snip(text, 120),
                });
                p_idx += 1;
            }
            crate::ir::ZCraftBlock::Table { headers, rows, .. } => {
                for (c, h) in headers.iter().enumerate() {
                    nodes.push(ZCraftNodeIndexEntry {
                        selector: format!("table[{t_idx}].r[0].c[{c}]"),
                        kind: "table_header".into(),
                        preview: compact_snip(h, 80),
                    });
                }
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        nodes.push(ZCraftNodeIndexEntry {
                            selector: format!("table[{t_idx}].r[{}].c[{c}]", r + 1),
                            kind: "table_cell".into(),
                            preview: compact_snip(cell, 80),
                        });
                    }
                }
                t_idx += 1;
            }
            _ => {}
        }
    }

    let spec = DocxCreateSpec {
        title: summary.doc.metadata.title.clone(),
        subtitle: None,
        author: summary.doc.metadata.author.clone(),
        subject: summary.doc.metadata.subject.clone(),
        header_text: None,
        theme: None,
        page_size: None,
        page_numbers: true,
        markdown: None,
        blocks: summary.doc.blocks.clone(),
        ..Default::default()
    };

    Ok(ZCraftBlueprint {
        format: "docx".into(),
        title: summary.doc.metadata.title,
        author: summary.doc.metadata.author,
        schema_report,
        replay_spec: serde_json::to_value(spec).unwrap_or_default(),
        nodes,
    })
}

fn dump_xlsx(bytes: &[u8], schema_report: OoxmlSchemaReport) -> ZCraftResult<ZCraftBlueprint> {
    let wb = parse_xlsx_workbook(bytes)?;
    let mut sheet_specs = Vec::with_capacity(wb.sheets.len());
    let mut nodes = Vec::new();

    for sheet in &wb.sheets {
        let (rows_cnt, cols_cnt) = sheet.dimensions();
        let mut headers = Vec::new();
        let mut data_rows = Vec::new();
        let dense_cells = u64::from(rows_cnt).saturating_mul(u64::from(cols_cnt));
        let row_indices: Vec<u32> = if dense_cells <= crate::constants::MAX_DUMP_DENSE_CELLS {
            (0..rows_cnt).collect()
        } else {
            // Guard against sparse sheets (e.g. a lone cell at XFD1048576): emit populated rows only.
            let mut populated = std::collections::BTreeSet::new();
            for coord in sheet.cells.keys() {
                populated.insert(coord.row);
            }
            populated.into_iter().take(2_000).collect()
        };
        let effective_cols = if dense_cells <= crate::constants::MAX_DUMP_DENSE_CELLS {
            cols_cnt
        } else {
            cols_cnt.min(256)
        };

        for r in row_indices {
            let mut row_vals = Vec::with_capacity(usize::from(effective_cols));
            let mut row_strs = Vec::with_capacity(usize::from(effective_cols));
            for c in 0..effective_cols {
                let coord = crate::sheets::CellCoord::new(r, c);
                let cell = sheet.cells.get(&coord);
                let json_val = match cell {
                    Some(cd) if cd.formula.is_some() => {
                        let f = cd.formula.as_deref().unwrap_or("");
                        nodes.push(ZCraftNodeIndexEntry {
                            selector: format!("{}!{}", sheet.name, coord.to_a1()),
                            kind: "formula".into(),
                            preview: format!("={f} => {}", cd.value.display_string()),
                        });
                        Value::String(format!("={f}"))
                    }
                    Some(cd) => match &cd.value {
                        CellValue::Empty => Value::Null,
                        CellValue::Number(n) => json!(n),
                        CellValue::Bool(b) => json!(b),
                        CellValue::Text(s) => Value::String(s.clone()),
                        CellValue::Error(e) => Value::String(e.clone()),
                    },
                    None => Value::Null,
                };
                row_strs.push(
                    cell.map(|cd| cd.value.display_string())
                        .unwrap_or_default(),
                );
                row_vals.push(json_val);
            }
            if r == 0 && sheet.frozen_rows >= 1 {
                headers = row_strs;
            } else {
                data_rows.push(row_vals);
            }
        }

        nodes.push(ZCraftNodeIndexEntry {
            selector: format!("{}!A1:{}", sheet.name, crate::sheets::format_a1(rows_cnt.saturating_sub(1), cols_cnt.saturating_sub(1))),
            kind: "sheet".into(),
            preview: format!("{} rows x {} cols", rows_cnt, cols_cnt),
        });

        sheet_specs.push(SheetSpec {
            name: sheet.name.clone(),
            headers,
            rows: data_rows,
            freeze_header: sheet.frozen_rows >= 1,
            auto_filter: true,
            ..Default::default()
        });
    }

    let spec = XlsxCreateSpec {
        title: wb.title.clone(),
        author: wb.author.clone(),
        theme: None,
        sheets: sheet_specs,
    };

    Ok(ZCraftBlueprint {
        format: "xlsx".into(),
        title: wb.title,
        author: wb.author,
        schema_report,
        replay_spec: serde_json::to_value(spec).unwrap_or_default(),
        nodes,
    })
}

fn dump_pptx(bytes: &[u8], schema_report: OoxmlSchemaReport) -> ZCraftResult<ZCraftBlueprint> {
    let deck = parse_pptx_deck(bytes)?;
    let mut slide_specs = Vec::with_capacity(deck.slides.len());
    let mut nodes = Vec::new();

    for slide in &deck.slides {
        let title = slide.title_text().unwrap_or_default();
        if !title.is_empty() {
            nodes.push(ZCraftNodeIndexEntry {
                selector: format!("slide[{}].title", slide.index),
                kind: "slide_title".into(),
                preview: compact_snip(&title, 100),
            });
        }

        let mut bullets = Vec::new();
        let mut code_lines = Vec::new();
        let mut shape_idx = 0usize;
        for shape in &slide.shapes {
            if shape.paragraphs.is_empty() || shape.name == "FooterSlideNum" {
                continue;
            }
            nodes.push(ZCraftNodeIndexEntry {
                selector: format!("slide[{}].shape[{shape_idx}]", slide.index),
                kind: format!("shape:{}", shape.name),
                preview: compact_snip(&shape.paragraphs.join(" | "), 100),
            });
            shape_idx += 1;

            if shape.is_title && shape.paragraphs.join(" ").trim() == title.trim() {
                continue;
            }
            if shape.is_mono {
                code_lines.extend(shape.paragraphs.clone());
            } else {
                for p in &shape.paragraphs {
                    bullets.push(p.trim_start_matches('•').trim().to_string());
                }
            }
        }

        let table = slide.tables.first().and_then(|t| {
            t.rows.split_first().map(|(h, r)| SlideTableSpec {
                headers: h.clone(),
                rows: r.to_vec(),
            })
        });

        if let Some(ref notes) = slide.notes {
            nodes.push(ZCraftNodeIndexEntry {
                selector: format!("slide[{}].notes", slide.index),
                kind: "notes".into(),
                preview: compact_snip(notes, 100),
            });
        }

        let layout = if table.is_some() {
            SlideLayoutKind::Table
        } else if !code_lines.is_empty() {
            SlideLayoutKind::Code
        } else if slide.index == 0 && bullets.len() <= 1 {
            SlideLayoutKind::Title
        } else {
            SlideLayoutKind::Bullets
        };

        slide_specs.push(SlideSpec {
            layout: Some(layout),
            title,
            subtitle: if layout == SlideLayoutKind::Title {
                bullets.first().cloned()
            } else {
                None
            },
            bullets: if layout == SlideLayoutKind::Title {
                Vec::new()
            } else {
                bullets
            },
            table,
            code: if code_lines.is_empty() {
                None
            } else {
                Some(code_lines.join("\n"))
            },
            notes: slide.notes.clone(),
            ..Default::default()
        });
    }

    let aspect = if (deck.slide_width_pt - 720.0).abs() < 20.0 {
        "4:3"
    } else {
        "16:9"
    };

    let spec = PptxCreateSpec {
        title: deck.title.clone(),
        subtitle: None,
        author: deck.author.clone(),
        theme: None,
        aspect: Some(aspect.to_string()),
        slide_numbers: true,
        default_transition: None,
        markdown: None,
        slides: slide_specs,
        ..Default::default()
    };

    Ok(ZCraftBlueprint {
        format: "pptx".into(),
        title: deck.title,
        author: deck.author,
        schema_report,
        replay_spec: serde_json::to_value(spec).unwrap_or_default(),
        nodes,
    })
}

fn compact_snip(text: &str, max_chars: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, ch) in clean.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}
