//! CLI handler for `zenko zcraft` — Pure-Rust Office & PDF productivity subcommands.

use crate::cli::ZCraftCmd;
use anyhow::{Context, Result};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;
use zenko_zcraft::{
    CellAlign, DetailLevel, PdfCreateSpec, ZCraftBlock, build_pdf_bytes, diff_document_texts,
    fill_pdf_forms, inspect_pdf_bytes, list_pdf_forms_bytes, merge_pdf_bytes,
    render_pdf_pages_to_png, split_pdf_bytes, validate_pdf_bytes, watermark_pdf_bytes,
};

pub fn run_zcraft(action: ZCraftCmd, json_out: bool) -> Result<()> {
    match action {
        ZCraftCmd::Inspect { file, detail } => {
            let bytes = std::fs::read(&file)
                .with_context(|| format!("failed to read `{}`", file.display()))?;
            let doc = inspect_pdf_bytes(&bytes, Some(file.display().to_string()))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let view = doc.to_view_json(DetailLevel::parse(Some(&detail)));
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
            theme,
            page_size,
            watermark,
            no_page_numbers,
        } => {
            let markdown = match (from_md, text) {
                (Some(path), extra) => {
                    let body = std::fs::read_to_string(&path)
                        .with_context(|| format!("failed to read `{}`", path.display()))?;
                    Some(match extra {
                        Some(t) if !t.trim().is_empty() => format!("{body}\n\n{t}"),
                        _ => body,
                    })
                }
                (None, extra) => extra,
            };
            let spec = PdfCreateSpec {
                title,
                subtitle,
                author,
                subject: None,
                header_text: header,
                theme: Some(theme),
                page_size: Some(page_size),
                margin_pt: None,
                page_numbers: !no_page_numbers,
                watermark,
                markdown,
                blocks: Vec::new(),
            };
            let (bytes, receipt) = build_pdf_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?;
            write_parent_and_file(&output, &bytes)?;
            let out = json!({
                "output": output.display().to_string(),
                "receipt": receipt,
            });
            print_value(&out, json_out);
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
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("page");
            let rendered = render_pdf_pages_to_png(src, pages.as_deref(), Some(dpi))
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
        ZCraftCmd::Verify { input, pdf_a } => {
            let src = std::fs::read(&input)
                .with_context(|| format!("failed to read `{}`", input.display()))?;
            let report =
                validate_pdf_bytes(&src, pdf_a).map_err(|e| anyhow::anyhow!("{e}"))?;
            print_value(&serde_json::to_value(&report)?, json_out);
        }
        ZCraftCmd::Diff { file_a, file_b } => {
            let text_a = read_plain_for_diff(&file_a)?;
            let text_b = read_plain_for_diff(&file_b)?;
            let report = diff_document_texts(&text_a, &text_b);
            print_value(&serde_json::to_value(&report)?, json_out);
        }
        ZCraftCmd::Bench => {
            run_stage1_bench(json_out)?;
        }
    }
    Ok(())
}

fn read_plain_for_diff(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("failed to read `{}`", path.display()))?;
    let is_pdf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        let doc = inspect_pdf_bytes(&bytes, Some(path.display().to_string()))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(doc.plain_text())
    } else {
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn run_stage1_bench(json_out: bool) -> Result<()> {
    let rows: Vec<Vec<String>> = (1..=40)
        .map(|i| {
            vec![
                format!("ROW-{i:03}"),
                format!("Pure-Rust ZCraft benchmark entry #{i}"),
                format!("{:.2} ms", (i as f64) * 0.35),
            ]
        })
        .collect();
    let spec = PdfCreateSpec {
        title: Some("Zenko ZCraft Benchmark".into()),
        subtitle: Some("Stage 1 Pure-Rust Latency & Throughput Proof".into()),
        author: Some("Zenko".into()),
        subject: Some("Benchmark".into()),
        header_text: Some("Zenko ZCraft".into()),
        theme: Some("vermilion_print".into()),
        page_size: Some("a4".into()),
        margin_pt: None,
        page_numbers: true,
        watermark: Some("BENCH".into()),
        markdown: Some("# Summary\n\nMeasuring krilla PDF build, lopdf ops, and hayro CPU rasterization.".into()),
        blocks: vec![ZCraftBlock::Table {
            caption: Some("40-Row Multi-Page Table".into()),
            headers: vec!["ID".into(), "Item".into(), "Metric".into()],
            rows,
            alignments: vec![CellAlign::Left, CellAlign::Left, CellAlign::Right],
        }],
    };

    let t0 = Instant::now();
    let (pdf_bytes, create_rcpt) = build_pdf_bytes(&spec).map_err(|e| anyhow::anyhow!("{e}"))?;
    let create_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let doc = inspect_pdf_bytes(&pdf_bytes, None).map_err(|e| anyhow::anyhow!("{e}"))?;
    let inspect_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let pngs = render_pdf_pages_to_png(pdf_bytes.clone(), Some("1"), Some(144.0))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let render_ms = t2.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let (merged, merge_rcpt) =
        merge_pdf_bytes(&[&pdf_bytes, &pdf_bytes]).map_err(|e| anyhow::anyhow!("{e}"))?;
    let merge_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let t4 = Instant::now();
    let (_split, _) = split_pdf_bytes(&merged, "1-2").map_err(|e| anyhow::anyhow!("{e}"))?;
    let split_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let report = validate_pdf_bytes(&pdf_bytes, true).map_err(|e| anyhow::anyhow!("{e}"))?;
    let validate_ms = t5.elapsed().as_secs_f64() * 1000.0;

    let summary = json!({
        "pages_created": create_rcpt.pages,
        "pdf_bytes": create_rcpt.bytes,
        "inspected_pages": doc.metadata.page_count,
        "preview_png_bytes": pngs.first().map_or(0, |p| p.byte_len),
        "merged_pages": merge_rcpt.total_pages,
        "pdf_a_valid": report.valid,
        "timings_ms": {
            "create_pdf": (create_ms * 100.0).round() / 100.0,
            "inspect_pdf": (inspect_ms * 100.0).round() / 100.0,
            "render_png_144dpi": (render_ms * 100.0).round() / 100.0,
            "merge_2x": (merge_ms * 100.0).round() / 100.0,
            "split_1_2": (split_ms * 100.0).round() / 100.0,
            "validate_pdf_a": (validate_ms * 100.0).round() / 100.0,
        }
    });
    print_value(&summary, json_out);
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
