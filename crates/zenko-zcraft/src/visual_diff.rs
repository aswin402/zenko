//! Pure-Rust visual pixel-diff & overlay heatmap engine powered directly by `hayro 0.10`
//! (`vello_cpu::Pixmap`) — zero external image/PDFium/Poppler crates, zero `.unwrap()`.
//!
//! Compares two PDFs (or any DOCX/XLSX/PPTX converted to PDF via pure Rust) page-by-page,
//! computes exact similarity percentages, detects connected diff bounding boxes, and emits
//! a high-contrast Zenko Vermilion (`#ea5829`) visual diff heatmap PNG.

use crate::constants::{
    MAX_PREVIEW_DPI, MAX_RENDER_PAGES, MIN_PREVIEW_DPI, PDF_POINTS_PER_INCH,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::parse_page_ranges;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::Pixmap;
use hayro::vello_cpu::color::PremulRgba8;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const DEFAULT_VISUAL_DIFF_DPI: f32 = 110.0;
const DIFF_TILE_PX: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualDiffPageReport {
    pub page: u32,
    pub width_px: u16,
    pub height_px: u16,
    pub total_pixels: usize,
    pub changed_pixels: usize,
    pub similarity_pct: f64,
    /// Bounding boxes `[x, y, w, h]` in pixels enclosing changed visual regions.
    pub diff_bboxes: Vec<[u32; 4]>,
    #[serde(skip_serializing)]
    pub heatmap_png: Vec<u8>,
    pub heatmap_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualDiffReport {
    pub pages_a: u32,
    pub pages_b: u32,
    pub pages_compared: usize,
    pub overall_similarity_pct: f64,
    pub identical: bool,
    pub pages: Vec<VisualDiffPageReport>,
}

/// Visually compares two PDF byte buffers page-by-page via pure-Rust `hayro` rasterization.
pub fn visual_diff_pdf_bytes(
    pdf_a_bytes: Vec<u8>,
    pdf_b_bytes: Vec<u8>,
    page_range_spec: Option<&str>,
    dpi: Option<f32>,
    pixel_threshold: u8,
) -> ZCraftResult<VisualDiffReport> {
    let pdf_a = Pdf::new(Arc::new(pdf_a_bytes)).map_err(|e| {
        ZCraftError::format(
            format!("visual_diff failed to parse document A PDF: {e:?}"),
            "Ensure document A is a valid unencrypted PDF.",
        )
    })?;
    let pdf_b = Pdf::new(Arc::new(pdf_b_bytes)).map_err(|e| {
        ZCraftError::format(
            format!("visual_diff failed to parse document B PDF: {e:?}"),
            "Ensure document B is a valid unencrypted PDF.",
        )
    })?;

    let pages_a_list = pdf_a.pages();
    let pages_b_list = pdf_b.pages();
    let pages_a = pages_a_list.len() as u32;
    let pages_b = pages_b_list.len() as u32;
    let max_pages = pages_a.max(pages_b);
    if max_pages == 0 {
        return Err(ZCraftError::format(
            "both documents contain 0 pages",
            "Provide non-empty PDF or Office documents.",
        ));
    }

    let selected = match page_range_spec.filter(|s| !s.trim().is_empty()) {
        Some(spec) => parse_page_ranges(spec, max_pages)?,
        None => (1..=max_pages.min(MAX_RENDER_PAGES as u32)).collect(),
    };
    if selected.len() > MAX_RENDER_PAGES {
        return Err(ZCraftError::security(
            format!(
                "visual_diff requested {} pages (cap: {MAX_RENDER_PAGES})",
                selected.len()
            ),
            format!("Pass `pages` covering at most {MAX_RENDER_PAGES} pages (e.g. `1-4`)."),
        ));
    }

    let clamped_dpi = dpi
        .unwrap_or(DEFAULT_VISUAL_DIFF_DPI)
        .clamp(MIN_PREVIEW_DPI, MAX_PREVIEW_DPI);
    let scale = clamped_dpi / PDF_POINTS_PER_INCH;
    let cache_a = RenderCache::new();
    let cache_b = RenderCache::new();
    let interp = InterpreterSettings::default();
    let r_set = RenderSettings::default();
    let p_set = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };

    let mut page_reports = Vec::with_capacity(selected.len());
    let mut sum_total_px: usize = 0;
    let mut sum_changed_px: usize = 0;

    for page_num in selected {
        let idx = (page_num - 1) as usize;
        let pix_a = pages_a_list
            .get(idx)
            .map(|p| render(p, &cache_a, &interp, &r_set, &p_set));
        let pix_b = pages_b_list
            .get(idx)
            .map(|p| render(p, &cache_b, &interp, &r_set, &p_set));

        let report = diff_pixmaps(page_num, pix_a.as_ref(), pix_b.as_ref(), pixel_threshold)?;
        sum_total_px = sum_total_px.saturating_add(report.total_pixels);
        sum_changed_px = sum_changed_px.saturating_add(report.changed_pixels);
        page_reports.push(report);
    }

    let overall_similarity = if sum_total_px == 0 {
        100.0
    } else {
        let same = sum_total_px.saturating_sub(sum_changed_px) as f64;
        ((same / sum_total_px as f64) * 10_000.0).round() / 100.0
    };
    let compared_all_pages = pages_a == pages_b && page_reports.len() == pages_a as usize;
    let identical = compared_all_pages && sum_changed_px == 0;

    Ok(VisualDiffReport {
        pages_a,
        pages_b,
        pages_compared: page_reports.len(),
        overall_similarity_pct: overall_similarity,
        identical,
        pages: page_reports,
    })
}

/// Converts PDF/DOCX/XLSX/PPTX inputs to PDFs (if needed) and runs `visual_diff_pdf_bytes`.
pub fn visual_diff_documents_bytes(
    ext_a: &str,
    bytes_a: &[u8],
    ext_b: &str,
    bytes_b: &[u8],
    page_range_spec: Option<&str>,
    dpi: Option<f32>,
    pixel_threshold: u8,
) -> ZCraftResult<VisualDiffReport> {
    let pdf_a = normalize_to_pdf(ext_a, bytes_a)?;
    let pdf_b = normalize_to_pdf(ext_b, bytes_b)?;
    visual_diff_pdf_bytes(pdf_a, pdf_b, page_range_spec, dpi, pixel_threshold)
}

fn normalize_to_pdf(ext: &str, bytes: &[u8]) -> ZCraftResult<Vec<u8>> {
    match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "pdf" => Ok(bytes.to_vec()),
        "docx" => Ok(crate::word::docx_to_pdf_bytes(bytes, None, None)?.0),
        "xlsx" => Ok(crate::sheets::xlsx_to_pdf_bytes(bytes, None, None)?.0),
        "pptx" => Ok(crate::slides::pptx_to_pdf_bytes(bytes, None)?.0),
        other => Err(ZCraftError::invalid_arg(
            format!("visual_diff supports pdf/docx/xlsx/pptx (got `.{other}`)"),
            "Compare two PDF, DOCX, XLSX, or PPTX documents.",
        )),
    }
}

fn diff_pixmaps(
    page: u32,
    pix_a: Option<&Pixmap>,
    pix_b: Option<&Pixmap>,
    threshold: u8,
) -> ZCraftResult<VisualDiffPageReport> {
    let w = pix_a
        .map_or(0, Pixmap::width)
        .max(pix_b.map_or(0, Pixmap::width))
        .max(1);
    let h = pix_a
        .map_or(0, Pixmap::height)
        .max(pix_b.map_or(0, Pixmap::height))
        .max(1);
    let wu = usize::from(w);
    let hu = usize::from(h);
    let total_pixels = wu * hu;

    let tiles_x = wu.div_ceil(DIFF_TILE_PX);
    let tiles_y = hu.div_ceil(DIFF_TILE_PX);
    let mut dirty_tiles = vec![false; tiles_x * tiles_y];

    let mut heatmap = Pixmap::new(w, h);
    let hm_buf = heatmap.data_mut();
    let white = PremulRgba8::from_u8_array([255, 255, 255, 255]);
    // Active default theme accent (Zenko Vermilion) highlight for changed pixels
    let accent = crate::constants::resolve_theme(None).accent;
    let vermilion = PremulRgba8::from_u8_array([accent.r, accent.g, accent.b, 255]);

    let wa = pix_a.map_or(0, |p| usize::from(p.width()));
    let ha = pix_a.map_or(0, |p| usize::from(p.height()));
    let da = pix_a.map(Pixmap::data);
    let wb = pix_b.map_or(0, |p| usize::from(p.width()));
    let hb = pix_b.map_or(0, |p| usize::from(p.height()));
    let db = pix_b.map(Pixmap::data);

    let mut changed_pixels = 0usize;
    for y in 0..hu {
        let ty = y / DIFF_TILE_PX;
        let row_off = y * wu;
        for x in 0..wu {
            let pa = if x < wa && y < ha {
                da.and_then(|s| s.get(y * wa + x)).copied().unwrap_or(white)
            } else {
                white
            };
            let pb = if x < wb && y < hb {
                db.and_then(|s| s.get(y * wb + x)).copied().unwrap_or(white)
            } else {
                white
            };
            let dr = pa.r.abs_diff(pb.r);
            let dg = pa.g.abs_diff(pb.g);
            let db_c = pa.b.abs_diff(pb.b);
            let da_c = pa.a.abs_diff(pb.a);
            let max_delta = dr.max(dg).max(db_c).max(da_c);

            if max_delta > threshold {
                changed_pixels += 1;
                hm_buf[row_off + x] = vermilion;
                dirty_tiles[ty * tiles_x + (x / DIFF_TILE_PX)] = true;
            } else {
                // Soft desaturated backdrop so changed Vermilion regions pop cleanly
                let lum = ((u16::from(pb.r) * 77 + u16::from(pb.g) * 150 + u16::from(pb.b) * 29)
                    >> 8) as u8;
                let soft = 255u8.saturating_sub((255u8.saturating_sub(lum)) / 2);
                hm_buf[row_off + x] = PremulRgba8::from_u8_array([soft, soft, soft, 255]);
            }
        }
    }

    let diff_bboxes = cluster_dirty_tiles(&dirty_tiles, tiles_x, tiles_y, wu, hu);
    // Draw crisp 1px Vermilion bounding boxes around clustered diff regions on the heatmap
    for &[bx, by, bw, bh] in &diff_bboxes {
        let x0 = (bx as usize).min(wu.saturating_sub(1));
        let y0 = (by as usize).min(hu.saturating_sub(1));
        let x1 = ((bx + bw) as usize).min(wu.saturating_sub(1));
        let y1 = ((by + bh) as usize).min(hu.saturating_sub(1));
        for x in x0..=x1 {
            hm_buf[y0 * wu + x] = vermilion;
            hm_buf[y1 * wu + x] = vermilion;
        }
        for y in y0..=y1 {
            hm_buf[y * wu + x0] = vermilion;
            hm_buf[y * wu + x1] = vermilion;
        }
    }

    let heatmap_png = heatmap.into_png().map_err(|e| {
        ZCraftError::layout(
            format!("visual_diff heatmap PNG encoding failed on page {page}: {e}"),
            "Retry with a lower DPI.",
        )
    })?;
    let heatmap_bytes = heatmap_png.len();
    let similarity_pct = if total_pixels == 0 {
        100.0
    } else {
        let same = total_pixels.saturating_sub(changed_pixels) as f64;
        ((same / total_pixels as f64) * 10_000.0).round() / 100.0
    };

    Ok(VisualDiffPageReport {
        page,
        width_px: w,
        height_px: h,
        total_pixels,
        changed_pixels,
        similarity_pct,
        diff_bboxes,
        heatmap_png,
        heatmap_bytes,
    })
}

/// Deterministic BFS connected-component clustering over 16x16 dirty tiles (capped at 32 regions).
fn cluster_dirty_tiles(
    dirty: &[bool],
    tx_count: usize,
    ty_count: usize,
    img_w: usize,
    img_h: usize,
) -> Vec<[u32; 4]> {
    let mut visited = vec![false; dirty.len()];
    let mut boxes = Vec::new();
    let mut queue = Vec::new();

    for sy in 0..ty_count {
        for sx in 0..tx_count {
            let start = sy * tx_count + sx;
            if !dirty[start] || visited[start] {
                continue;
            }
            visited[start] = true;
            queue.clear();
            queue.push((sx, sy));
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx, sx, sy, sy);
            let mut q_idx = 0usize;
            while q_idx < queue.len() {
                let (cx, cy) = queue[q_idx];
                q_idx += 1;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as isize + dx;
                        let ny = cy as isize + dy;
                        if nx >= 0
                            && ny >= 0
                            && (nx as usize) < tx_count
                            && (ny as usize) < ty_count
                        {
                            let nidx = (ny as usize) * tx_count + (nx as usize);
                            if dirty[nidx] && !visited[nidx] {
                                visited[nidx] = true;
                                queue.push((nx as usize, ny as usize));
                            }
                        }
                    }
                }
            }
            let px_x = (min_x * DIFF_TILE_PX) as u32;
            let px_y = (min_y * DIFF_TILE_PX) as u32;
            let px_x1 = ((max_x + 1) * DIFF_TILE_PX).min(img_w) as u32;
            let px_y1 = ((max_y + 1) * DIFF_TILE_PX).min(img_h) as u32;
            boxes.push([px_x, px_y, px_x1.saturating_sub(px_x), px_y1.saturating_sub(px_y)]);
            if boxes.len() >= 32 {
                return boxes;
            }
        }
    }
    boxes
}
