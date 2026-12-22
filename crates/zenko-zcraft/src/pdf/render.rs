//! 100% pure-Rust CPU PDF -> PNG rasterizer powered by `hayro 0.10` (`#![forbid(unsafe_code)]`).
//! Zero Poppler (`pdftoppm`), zero LibreOffice (`soffice`), zero Chromium subprocesses.
//!
//! Uses bounded `std::thread::scope` parallelism (<= 4 workers) for multi-page renders to keep
//! peak RGBA pixmap RAM bounded while delivering multi-core speedups with zero extra crates.

use crate::constants::{
    DEFAULT_PREVIEW_DPI, MAX_PREVIEW_DPI, MAX_RENDER_PAGES, MIN_PREVIEW_DPI, PDF_POINTS_PER_INCH,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::parse_page_ranges;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const MAX_PARALLEL_RENDER_WORKERS: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedPagePng {
    pub page: u32,
    pub width_px: u16,
    pub height_px: u16,
    #[serde(skip_serializing)]
    pub png_bytes: Vec<u8>,
    pub byte_len: usize,
}

/// Renders requested 1-based page numbers (default: page 1) of a PDF into PNG byte buffers.
pub fn render_pdf_pages_to_png(
    pdf_bytes: Vec<u8>,
    page_range_spec: Option<&str>,
    dpi: Option<f32>,
) -> ZCraftResult<Vec<RenderedPagePng>> {
    let data = Arc::new(pdf_bytes);
    let pdf = Pdf::new(data.clone()).map_err(|e| {
        ZCraftError::format(
            format!("hayro failed to load PDF for rendering: {e:?}"),
            "Verify the file is a valid unencrypted PDF.",
        )
    })?;

    let pages = pdf.pages();
    let total = pages.len() as u32;
    if total == 0 {
        return Err(ZCraftError::format(
            "PDF has 0 pages to render",
            "Ensure the PDF contains at least one page.",
        ));
    }

    let selected = match page_range_spec.filter(|s| !s.trim().is_empty()) {
        Some(spec) => parse_page_ranges(spec, total)?,
        None => vec![1],
    };
    if selected.len() > MAX_RENDER_PAGES {
        return Err(ZCraftError::security(
            format!(
                "requested {} preview pages (cap: {MAX_RENDER_PAGES})",
                selected.len()
            ),
            format!("Render at most {MAX_RENDER_PAGES} pages per call (e.g. `pages: \"1-3\"`)."),
        ));
    }

    let clamped_dpi = dpi
        .unwrap_or(DEFAULT_PREVIEW_DPI)
        .clamp(MIN_PREVIEW_DPI, MAX_PREVIEW_DPI);
    let scale = clamped_dpi / PDF_POINTS_PER_INCH;

    // Fast path for single-page previews: zero thread-spawn overhead.
    if selected.len() <= 1 {
        return render_page_slice(&pdf, &selected, scale);
    }

    // Bounded multi-core path for multi-page previews (2..=8 pages, <= 4 workers).
    let worker_count = selected.len().min(MAX_PARALLEL_RENDER_WORKERS);
    let chunk_size = selected.len().div_ceil(worker_count);
    let chunks: Vec<&[u32]> = selected.chunks(chunk_size).collect();

    let chunk_results: Vec<ZCraftResult<Vec<RenderedPagePng>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                let shared_data = Arc::clone(&data);
                scope.spawn(move || {
                    let local_pdf = Pdf::new(shared_data).map_err(|e| {
                        ZCraftError::format(
                            format!("hayro worker failed to open PDF: {e:?}"),
                            "Verify the file is a valid unencrypted PDF.",
                        )
                    })?;
                    render_page_slice(&local_pdf, chunk, scale)
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|h| match h.join() {
                Ok(res) => res,
                Err(_) => Err(ZCraftError::layout(
                    "PDF render worker thread panicked unexpectedly",
                    "Retry rendering with a lower DPI (e.g. 110).",
                )),
            })
            .collect()
    });

    let mut rendered = Vec::with_capacity(selected.len());
    for res in chunk_results {
        rendered.extend(res?);
    }
    Ok(rendered)
}

fn render_page_slice(
    pdf: &Pdf,
    page_nums: &[u32],
    scale: f32,
) -> ZCraftResult<Vec<RenderedPagePng>> {
    let pages = pdf.pages();
    let cache = RenderCache::new();
    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings::default();
    let pixmap_settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };

    let mut rendered = Vec::with_capacity(page_nums.len());
    for &page_num in page_nums {
        let Some(page) = pages.get((page_num - 1) as usize) else {
            continue;
        };
        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );
        let width_px = pixmap.width();
        let height_px = pixmap.height();
        let png_bytes = pixmap.into_png().map_err(|e| {
            ZCraftError::layout(
                format!("PNG encoding failed on page {page_num}: {e}"),
                "Retry with a lower DPI (e.g. 144).",
            )
        })?;
        let byte_len = png_bytes.len();
        rendered.push(RenderedPagePng {
            page: page_num,
            width_px,
            height_px,
            png_bytes,
            byte_len,
        });
    }
    Ok(rendered)
}
