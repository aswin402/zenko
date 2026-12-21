//! Deterministic TrueType font-metric bounding-box overflow solver & AABB overlap detector.
//!
//! Uses real glyph advance widths from `FontBundle` (`ttf-parser`) to:
//! 1. Compute exact wrapped line count & vertical height inside any DrawingML `SlideBox`.
//! 2. Auto-fit text down to `min_font_pt` (0.5 pt precision) before emitting `.pptx` XML so text
//!    never clips or spills past shape boundaries.
//! 3. Audit any existing `.pptx` deck for remaining text overflows and overlapping bounding boxes.

use crate::fonts::{FontBundle, FontRole};
use crate::slides::model::{DeckModel, ParsedShape, SlideBox};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FittedTextLayout {
    pub requested_font_pt: f32,
    pub fitted_font_pt: f32,
    pub line_height_pt: f32,
    pub wrapped_paragraphs: Vec<Vec<String>>,
    pub total_height_pt: f32,
    pub overflow_pt: f32,
    pub auto_fitted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideOverflowDiag {
    pub slide_index: usize,
    pub shape_name: String,
    pub bounds_pt: SlideBox,
    pub requested_font_pt: f32,
    pub fitted_font_pt: f32,
    pub overflow_pt: f32,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideOverlapDiag {
    pub slide_index: usize,
    pub shape_a: String,
    pub shape_b: String,
    pub overlap_area_pt2: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideLayoutAudit {
    pub zero_overflows: bool,
    pub zero_overlaps: bool,
    pub auto_fitted_count: usize,
    pub overflow_count: usize,
    pub overlap_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overflows: Vec<SlideOverflowDiag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlaps: Vec<SlideOverlapDiag>,
}

/// Computes exact wrapped layout for `paragraphs` inside `box_pt`, automatically scaling font size
/// down in deterministic 0.5 pt increments from `requested_font_pt` to `min_font_pt` until it fits.
pub fn fit_paragraphs_to_box(
    fonts: &FontBundle,
    role: FontRole,
    paragraphs: &[String],
    box_pt: SlideBox,
    pad_x: f32,
    pad_y: f32,
    requested_font_pt: f32,
    min_font_pt: f32,
    line_height_ratio: f32,
    para_gap_pt: f32,
    is_code: bool,
) -> FittedTextLayout {
    let font = fonts.face(role);
    let inner_w = (box_pt.w - 2.0 * pad_x).max(24.0);
    let inner_h = (box_pt.h - 2.0 * pad_y).max(14.0);
    let floor_pt = min_font_pt.min(requested_font_pt).max(6.0);

    let measure = |pt: f32| -> (Vec<Vec<String>>, f32, f32) {
        let lh = pt * line_height_ratio;
        let gap = para_gap_pt * (pt / requested_font_pt.max(1.0)).clamp(0.55, 1.0);
        let mut wrapped = Vec::with_capacity(paragraphs.len());
        let mut total_h = 0.0_f32;
        for (idx, p) in paragraphs.iter().enumerate() {
            let lines = match is_code {
                true => font.wrap_code(pt, p, inner_w),
                false => font.wrap_text(pt, p, inner_w),
            };
            total_h += (lines.len().max(1) as f32) * lh;
            if idx + 1 < paragraphs.len() {
                total_h += gap;
            }
            wrapped.push(lines);
        }
        (wrapped, lh, total_h)
    };

    // Fast path: check requested font size first
    let (wrapped0, lh0, h0) = measure(requested_font_pt);
    if h0 <= inner_h + 0.5 {
        return FittedTextLayout {
            requested_font_pt,
            fitted_font_pt: requested_font_pt,
            line_height_pt: lh0,
            wrapped_paragraphs: wrapped0,
            total_height_pt: h0,
            overflow_pt: 0.0,
            auto_fitted: false,
        };
    }

    // Binary search over half-point steps `[floor_steps .. req_steps]` for largest fitting size
    let lo_steps = (floor_pt * 2.0).ceil() as i32;
    let hi_steps = (requested_font_pt * 2.0).floor() as i32;
    let mut best_steps = lo_steps;
    let mut low = lo_steps;
    let mut high = hi_steps - 1;

    while low <= high {
        let mid = low + (high - low) / 2;
        let pt = (mid as f32) * 0.5;
        let (_, _, h) = measure(pt);
        if h <= inner_h + 0.5 {
            best_steps = mid;
            low = mid + 1;
        } else {
            high = mid - 1;
        }
    }

    let fitted_pt = (best_steps as f32) * 0.5;
    let (wrapped, lh, total_h) = measure(fitted_pt);
    let overflow_pt = (total_h - inner_h).max(0.0);

    FittedTextLayout {
        requested_font_pt,
        fitted_font_pt: fitted_pt,
        line_height_pt: lh,
        wrapped_paragraphs: wrapped,
        total_height_pt: total_h,
        overflow_pt: (overflow_pt * 100.0).round() / 100.0,
        auto_fitted: (requested_font_pt - fitted_pt).abs() >= 0.25,
    }
}

/// Checks pairwise AABB intersections among text-bearing shapes on a slide (ignoring decorative
/// zero-text background cards that intentionally enclose foreground text boxes).
pub fn check_shape_overlaps(slide_index: usize, shapes: &[ParsedShape]) -> Vec<SlideOverlapDiag> {
    let mut overlaps = Vec::new();
    let content_shapes: Vec<&ParsedShape> = shapes
        .iter()
        .filter(|s| {
            !s.paragraphs.is_empty()
                && s.bounds.w > 10.0
                && s.bounds.h > 10.0
                && !s.name.starts_with("Bg")
                && !s.name.starts_with("Accent")
                && !s.name.starts_with("Svg")
        })
        .collect();

    for i in 0..content_shapes.len() {
        for j in (i + 1)..content_shapes.len() {
            let a = content_shapes[i];
            let b = content_shapes[j];
            let area = a.bounds.overlap_area(b.bounds, 2.0);
            if area > 12.0 {
                overlaps.push(SlideOverlapDiag {
                    slide_index,
                    shape_a: a.name.clone(),
                    shape_b: b.name.clone(),
                    overlap_area_pt2: (area * 100.0).round() / 100.0,
                });
            }
        }
    }
    overlaps
}

/// Runs a full deterministic glyph-metric overflow + AABB overlap audit across a parsed `DeckModel`.
pub fn audit_deck_layout(deck: &DeckModel, fonts: &FontBundle) -> SlideLayoutAudit {
    let mut overflows = Vec::new();
    let mut overlaps = Vec::new();

    for slide in &deck.slides {
        overlaps.extend(check_shape_overlaps(slide.index, &slide.shapes));

        for shape in &slide.shapes {
            if shape.paragraphs.is_empty()
                || shape.bounds.w <= 12.0
                || shape.bounds.h <= 10.0
                || shape.name.starts_with("Svg")
            {
                continue;
            }
            let role = match (shape.is_mono, shape.is_title) {
                (true, _) => FontRole::Mono,
                (false, true) => FontRole::Bold,
                (false, false) => FontRole::Regular,
            };
            let font_pt = if shape.font_size_pt > 4.0 {
                shape.font_size_pt
            } else if shape.is_title {
                26.0
            } else {
                16.0
            };
            // Evaluate at the shape's ACTUAL declared font size (min == requested) to detect true clipping!
            let fit = fit_paragraphs_to_box(
                fonts,
                role,
                &shape.paragraphs,
                shape.bounds,
                6.0,
                4.0,
                font_pt,
                font_pt,
                1.25,
                4.0,
                shape.is_mono,
            );
            if fit.overflow_pt > 4.0 {
                let suggested = fit_paragraphs_to_box(
                    fonts,
                    role,
                    &shape.paragraphs,
                    shape.bounds,
                    6.0,
                    4.0,
                    font_pt,
                    9.0,
                    1.25,
                    4.0,
                    shape.is_mono,
                );
                overflows.push(SlideOverflowDiag {
                    slide_index: slide.index,
                    shape_name: shape.name.clone(),
                    bounds_pt: shape.bounds,
                    requested_font_pt: font_pt,
                    fitted_font_pt: suggested.fitted_font_pt,
                    overflow_pt: fit.overflow_pt,
                    recommendation: if suggested.overflow_pt <= 1.0 {
                        format!(
                            "Reduce font size on slide {} (`{}`) from {:.1}pt to {:.1}pt or tighten copy.",
                            slide.index + 1,
                            shape.name,
                            font_pt,
                            suggested.fitted_font_pt
                        )
                    } else {
                        format!(
                            "Content on slide {} (`{}`) exceeds box by {:.1}pt even at 9pt; split across 2 slides.",
                            slide.index + 1,
                            shape.name,
                            suggested.overflow_pt
                        )
                    },
                });
            }
        }
    }

    SlideLayoutAudit {
        zero_overflows: overflows.is_empty(),
        zero_overlaps: overlaps.is_empty(),
        auto_fitted_count: 0,
        overflow_count: overflows.len(),
        overlap_count: overlaps.len(),
        overflows,
        overlaps,
    }
}
