//! Lossless surgical `.pptx` editor (preserving SlideMasters, SlideLayouts, Themes, Charts,
//! Media, and untouched slides byte-for-byte!), cross-run template filler, and 100% pure-Rust
//! PPTX -> PDF (`krilla`) / Markdown converters.

use crate::constants::{Rgb8, resolve_theme};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::ooxml::{OoxmlArchive, decode_xml_entities, escape_xml};
use crate::pdf::PdfBuildReceipt;
use crate::slides::create::{
    render_notes_rels, render_notes_slide_xml, render_slide_rels, render_slide_xml,
};
use crate::slides::inspect::{parse_pptx_from_archive, slide_rels_path};
use crate::slides::layout_solver::{SlideLayoutAudit, audit_deck_layout, fit_paragraphs_to_box};
use crate::slides::model::{SlideAspect, SlideBox, SlideSpec};
use crate::template::render_template;
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PptxEditRequest {
    /// Optional slide selector (`slide[0].title`, `slide[1].body`, `slide[2].shape[3]`, `slide[0].notes`)
    #[serde(default)]
    pub selector: Option<String>,
    /// Replacement text when using `selector`
    #[serde(default)]
    pub text: Option<String>,
    /// Optional literal substring to find across coalesced `<a:r><a:t>` runs
    #[serde(default)]
    pub find: Option<String>,
    /// Replacement string for `find`
    #[serde(default)]
    pub replace: Option<String>,
    /// Optional 0-based slide index restricting `find`/`replace`
    #[serde(default)]
    pub slide_index: Option<usize>,
    /// Optional speaker notes updates (`slide_index` -> `notes text`)
    #[serde(default)]
    pub notes_updates: BTreeMap<usize, String>,
    /// Optional new slides appended cleanly using the existing SlideMaster/Layout
    #[serde(default)]
    pub add_slides: Vec<SlideSpec>,
    /// Optional theme for newly added slides
    #[serde(default)]
    pub theme: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxEditReceipt {
    pub bytes: usize,
    pub slides_modified: usize,
    pub paragraphs_modified: usize,
    pub slides_added: usize,
    pub notes_updated: usize,
    pub untouched_parts_preserved: usize,
    pub layout_audit: SlideLayoutAudit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxTemplateReceipt {
    pub bytes: usize,
    pub slides_touched: usize,
    pub substitutions: usize,
    pub untouched_parts_preserved: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_keys: Vec<String>,
    pub layout_audit: SlideLayoutAudit,
}

/// Surgically edits a `.pptx` deck while keeping SlideMasters, SlideLayouts, Themes, Charts,
/// Media, and untouched slides **byte-for-byte intact**.
pub fn edit_pptx_bytes(
    source_bytes: &[u8],
    req: &PptxEditRequest,
) -> ZCraftResult<(Vec<u8>, PptxEditReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts_before = archive.entry_names().len();
    let deck = parse_pptx_from_archive(&archive)?;
    if deck.slides.is_empty() && req.add_slides.is_empty() {
        return Err(ZCraftError::format(
            "presentation contains 0 slides",
            "Provide a valid `.pptx` deck or supply `add_slides`.",
        ));
    }

    let mut touched_parts: BTreeSet<String> = BTreeSet::new();
    let mut slides_modified_set: BTreeSet<usize> = BTreeSet::new();
    let mut paragraphs_modified = 0usize;
    let mut notes_updated = 0usize;

    // 1. Selector-based edit (`slide[N].title`, `slide[N].body`, `slide[N].shape[K]`, `slide[N].notes`)
    if let Some(ref sel) = req.selector {
        let replacement = req.text.as_deref().ok_or_else(|| {
            ZCraftError::invalid_arg(
                "selector edit requires `text`",
                "Provide `text` alongside `selector` (e.g. `slide[0].title`).",
            )
        })?;
        let (s_idx, target) = parse_slide_selector(sel)?;
        let slide = deck.slides.get(s_idx).ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!("slide[{s_idx}] out of range (deck has {} slides)", deck.slides.len()),
                "Use 0-based slide indices within the deck bounds.",
            )
        })?;
        match target {
            SlideChildTarget::Notes => {
                apply_slide_notes_update(&mut archive, slide.index, &slide.xml_path, replacement)?;
                touched_parts.insert(format!("ppt/notesSlides/notesSlide{}.xml", slide.index + 1));
                notes_updated += 1;
                slides_modified_set.insert(s_idx);
            }
            SlideChildTarget::Title | SlideChildTarget::Body | SlideChildTarget::ShapeIndex(_) => {
                let xml = archive.read_entry_utf8(&slide.xml_path)?;
                let (updated, changed) = replace_shape_text_in_slide_xml(&xml, target, replacement)?;
                if changed > 0 {
                    archive.write_entry(&slide.xml_path, updated.as_bytes())?;
                    touched_parts.insert(slide.xml_path.clone());
                    slides_modified_set.insert(s_idx);
                    paragraphs_modified += changed;
                }
            }
        }
    }

    // 2. Cross-run literal find/replace across targeted or all slides
    if let Some(ref find_str) = req.find
        && !find_str.is_empty()
    {
        let replace_str = req.replace.as_deref().unwrap_or("");
        for slide in &deck.slides {
            if req.slide_index.is_some_and(|only| only != slide.index) {
                continue;
            }
            let xml = archive.read_entry_utf8(&slide.xml_path)?;
            let (updated, changed) =
                transform_drawingml_paragraphs(&xml, |plain| {
                    if plain.contains(find_str.as_str()) {
                        Some(plain.replace(find_str.as_str(), replace_str))
                    } else {
                        None
                    }
                });
            if changed > 0 {
                archive.write_entry(&slide.xml_path, updated.as_bytes())?;
                touched_parts.insert(slide.xml_path.clone());
                slides_modified_set.insert(slide.index);
                paragraphs_modified += changed;
            }
        }
    }

    // 3. Speaker notes map updates
    for (&s_idx, notes_text) in &req.notes_updates {
        let slide = deck.slides.get(s_idx).ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!("notes_updates slide index {s_idx} out of range"),
                "Use 0-based slide indices.",
            )
        })?;
        apply_slide_notes_update(&mut archive, slide.index, &slide.xml_path, notes_text)?;
        touched_parts.insert(format!("ppt/notesSlides/notesSlide{}.xml", slide.index + 1));
        notes_updated += 1;
        slides_modified_set.insert(s_idx);
    }

    // 4. Append new slides cleanly preserving existing SlideMasters/Layouts/Themes!
    let mut slides_added = 0usize;
    if !req.add_slides.is_empty() {
        let fonts = FontBundle::load_system()?;
        let theme = resolve_theme(req.theme.as_deref());
        let aspect = if (deck.slide_width_pt - 720.0).abs() < 20.0 {
            SlideAspect::Standard4x3
        } else {
            SlideAspect::Widescreen16x9
        };
        let total_after = deck.slides.len() + req.add_slides.len();
        let mut next_slide_num = find_next_slide_number(&archive);
        let mut added_nums = Vec::with_capacity(req.add_slides.len());
        let mut added_notes_nums = Vec::new();

        for (offset, s_spec) in req.add_slides.iter().enumerate() {
            let s_num = next_slide_num;
            next_slide_num += 1;
            let has_notes = s_spec
                .notes
                .as_deref()
                .is_some_and(|n| !n.trim().is_empty());
            let rendered = render_slide_xml(
                deck.slides.len() + offset,
                total_after,
                s_spec,
                aspect,
                theme,
                &fonts,
                deck.author.as_deref(),
                true,
                false,
                s_spec.transition,
            );
            let s_path = format!("ppt/slides/slide{s_num}.xml");
            archive.write_entry(&s_path, rendered.xml.as_bytes())?;
            archive.write_entry(
                &format!("ppt/slides/_rels/slide{s_num}.xml.rels"),
                render_slide_rels(has_notes, s_num, None).as_bytes(),
            )?;
            if has_notes && let Some(ref notes) = s_spec.notes {
                archive.write_entry(
                    &format!("ppt/notesSlides/notesSlide{s_num}.xml"),
                    render_notes_slide_xml(notes, s_num).as_bytes(),
                )?;
                archive.write_entry(
                    &format!("ppt/notesSlides/_rels/notesSlide{s_num}.xml.rels"),
                    render_notes_rels(s_num).as_bytes(),
                )?;
                added_notes_nums.push(s_num);
            }
            added_nums.push(s_num);
            slides_added += 1;
        }
        register_added_slides(&mut archive, &added_nums, &added_notes_nums)?;
        touched_parts.insert("ppt/presentation.xml".into());
        touched_parts.insert("ppt/_rels/presentation.xml.rels".into());
        touched_parts.insert("[Content_Types].xml".into());
    }

    if slides_modified_set.is_empty() && slides_added == 0 {
        return Err(ZCraftError::invalid_arg(
            "edit_pptx matched 0 slides or paragraphs",
            "Specify a valid `selector` (`slide[0].title`), matching `find`/`replace`, `notes_updates`, or `add_slides`.",
        ));
    }

    let out_bytes = archive.to_bytes()?;
    let fonts = FontBundle::load_system()?;
    let final_deck = parse_pptx_from_archive(&archive)?;
    let layout_audit = audit_deck_layout(&final_deck, &fonts);
    let untouched = total_parts_before.saturating_sub(touched_parts.len());

    Ok((
        out_bytes.clone(),
        PptxEditReceipt {
            bytes: out_bytes.len(),
            slides_modified: slides_modified_set.len(),
            paragraphs_modified,
            slides_added,
            notes_updated,
            untouched_parts_preserved: untouched,
            layout_audit,
        },
    ))
}

/// Renders `{{var}}`, `{{#if}}`, and `{{#each}}` placeholders across all slides and notes in a
/// `.pptx` deck, coalescing split PowerPoint XML runs while preserving SlideMasters, Themes,
/// Charts, and Media byte-for-byte.
pub fn fill_pptx_template_bytes(
    source_bytes: &[u8],
    variables: &Value,
) -> ZCraftResult<(Vec<u8>, PptxTemplateReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts_before = archive.entry_names().len();
    let deck = parse_pptx_from_archive(&archive)?;

    let mut touched_parts = BTreeSet::new();
    let mut slides_touched = 0usize;
    let mut total_subs = 0usize;
    let mut unresolved: Vec<String> = Vec::new();

    for slide in &deck.slides {
        let mut slide_subs = 0usize;
        if let Ok(xml) = archive.read_entry_utf8(&slide.xml_path) {
            let (updated, changed) = transform_drawingml_paragraphs(&xml, |plain| {
                if !plain.contains("{{") {
                    return None;
                }
                let res = render_template(plain, variables);
                for u in res.unresolved_keys {
                    if !unresolved.contains(&u) {
                        unresolved.push(u);
                    }
                }
                if res.substitutions > 0 && res.rendered != plain {
                    slide_subs += res.substitutions;
                    Some(res.rendered)
                } else {
                    None
                }
            });
            if changed > 0 {
                archive.write_entry(&slide.xml_path, updated.as_bytes())?;
                touched_parts.insert(slide.xml_path.clone());
                slides_touched += 1;
                total_subs += slide_subs;
            }
        }
        if let Some(ref notes_path) = slide.notes_xml_path
            && let Ok(n_xml) = archive.read_entry_utf8(notes_path)
        {
            let mut n_subs = 0usize;
            let (updated, changed) = transform_drawingml_paragraphs(&n_xml, |plain| {
                if !plain.contains("{{") {
                    return None;
                }
                let res = render_template(plain, variables);
                for u in res.unresolved_keys {
                    if !unresolved.contains(&u) {
                        unresolved.push(u);
                    }
                }
                if res.substitutions > 0 && res.rendered != plain {
                    n_subs += res.substitutions;
                    Some(res.rendered)
                } else {
                    None
                }
            });
            if changed > 0 {
                archive.write_entry(notes_path, updated.as_bytes())?;
                touched_parts.insert(notes_path.clone());
                total_subs += n_subs;
            }
        }
    }

    let out_bytes = archive.to_bytes()?;
    let fonts = FontBundle::load_system()?;
    let final_deck = parse_pptx_from_archive(&archive)?;
    let layout_audit = audit_deck_layout(&final_deck, &fonts);
    let untouched = total_parts_before.saturating_sub(touched_parts.len());

    Ok((
        out_bytes.clone(),
        PptxTemplateReceipt {
            bytes: out_bytes.len(),
            slides_touched,
            substitutions: total_subs,
            untouched_parts_preserved: untouched,
            unresolved_keys: unresolved,
            layout_audit,
        },
    ))
}

// ── Pure-Rust PPTX -> PDF (`krilla`) & Markdown Converters ───────────────────

/// Renders every slide of a `.pptx` deck directly onto exact-aspect `krilla` PDF pages
/// (zero LibreOffice, zero Poppler) using real parsed shape bounding boxes and TrueType wrapping.
pub fn pptx_to_pdf_bytes(
    pptx_bytes: &[u8],
    theme_name: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let archive = OoxmlArchive::from_bytes(pptx_bytes)?;
    let deck = parse_pptx_from_archive(&archive)?;
    if deck.slides.is_empty() {
        return Err(ZCraftError::format(
            "cannot render 0-slide PPTX to PDF",
            "Ensure the presentation contains at least one slide.",
        ));
    }

    let theme = resolve_theme(theme_name);
    let fonts = FontBundle::load_system()?;
    let sw = if deck.slide_width_pt > 100.0 {
        deck.slide_width_pt
    } else {
        960.0
    };
    let sh = if deck.slide_height_pt > 100.0 {
        deck.slide_height_pt
    } else {
        540.0
    };

    let mut document = Document::new();
    let mut meta = Metadata::new().creator("Zenko ZCraft Slides".to_string());
    if let Some(ref t) = deck.title {
        meta = meta.title(t.clone());
    }
    if let Some(ref a) = deck.author {
        meta = meta.authors(vec![a.clone()]);
    }
    document.set_metadata(meta);

    let settings = PageSettings::from_wh(sw, sh).ok_or_else(|| {
        ZCraftError::layout(
            format!("invalid slide dimensions {sw}x{sh} pt"),
            "Use positive slide canvas dimensions such as 960x540 (16:9) or 720x540 (4:3).",
        )
    })?;
    let mut blocks_rendered = 0usize;

    for slide in &deck.slides {
        let mut page = document.start_page_with(settings.clone());
        let mut surface = page.surface();

        // 1. Canvas background (strict 60%)
        draw_filled_rect(&mut surface, 0.0, 0.0, sw, sh, theme.page_bg, 1.0);
        // 2. Top subtle accent stripe (strict 10%)
        draw_filled_rect(&mut surface, 0.0, 0.0, sw, 4.0, theme.accent, 1.0);

        // 3. Shapes at exact parsed `(x, y, w, h)` geometry
        for shape in &slide.shapes {
            let b = shape.bounds;
            if b.w <= 0.5 || b.h <= 0.5 {
                continue;
            }
            if shape.paragraphs.is_empty() {
                if shape.is_connector {
                    let stroke_col = shape
                        .stroke_hex
                        .as_deref()
                        .and_then(parse_hex_rgb8)
                        .unwrap_or(theme.accent);
                    let lw = if shape.stroke_width_pt > 0.2 {
                        shape.stroke_width_pt
                    } else {
                        1.5
                    };
                    let (x1, x2) = if shape.flip_h {
                        (b.x + b.w, b.x)
                    } else {
                        (b.x, b.x + b.w)
                    };
                    let (y1, y2) = if shape.flip_v {
                        (b.y + b.h, b.y)
                    } else {
                        (b.y, b.y + b.h)
                    };
                    let mut pb = PathBuilder::new();
                    pb.move_to(x1, y1);
                    pb.line_to(x2, y2);
                    if let Some(path) = pb.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(make_stroke(stroke_col, lw)));
                        surface.draw_path(&path);
                    }
                    if shape.arrow_end {
                        let dx = x2 - x1;
                        let dy = y2 - y1;
                        let len = (dx * dx + dy * dy).sqrt().max(1.0);
                        let ux = dx / len;
                        let uy = dy / len;
                        let sz = (lw * 4.0).clamp(5.0, 12.0);
                        let bx = x2 - ux * sz;
                        let by = y2 - uy * sz;
                        let px = -uy * (sz * 0.45);
                        let py = ux * (sz * 0.45);
                        let mut apb = PathBuilder::new();
                        apb.move_to(x2, y2);
                        apb.line_to(bx + px, by + py);
                        apb.line_to(bx - px, by - py);
                        apb.close();
                        if let Some(apath) = apb.finish() {
                            surface.set_stroke(None);
                            surface.set_fill(Some(make_fill(stroke_col, 1.0)));
                            surface.draw_path(&apath);
                        }
                    }
                    blocks_rendered += 1;
                } else if !shape.custom_points.is_empty() {
                    let mut pb = PathBuilder::new();
                    for (i, &(nx, ny)) in shape.custom_points.iter().enumerate() {
                        let px = b.x + nx * b.w;
                        let py = b.y + ny * b.h;
                        if i == 0 {
                            pb.move_to(px, py);
                        } else {
                            pb.line_to(px, py);
                        }
                    }
                    if shape.custom_closed {
                        pb.close();
                    }
                    if let Some(path) = pb.finish() {
                        let fill_c = shape.fill_hex.as_deref().and_then(parse_hex_rgb8);
                        let stroke_c = shape.stroke_hex.as_deref().and_then(parse_hex_rgb8);
                        surface.set_fill(if shape.custom_closed {
                            fill_c.map(|c| make_fill(c, 1.0))
                        } else {
                            None
                        });
                        surface.set_stroke(stroke_c.map(|c| {
                            make_stroke(c, shape.stroke_width_pt.max(0.75))
                        }));
                        if fill_c.is_some() || stroke_c.is_some() {
                            surface.draw_path(&path);
                        }
                    }
                    blocks_rendered += 1;
                } else if shape.geom_kind.as_deref() == Some("ellipse") {
                    let cx = b.x + b.w * 0.5;
                    let cy = b.y + b.h * 0.5;
                    let rx = b.w * 0.5;
                    let ry = b.h * 0.5;
                    let steps = 36usize;
                    let mut pb = PathBuilder::new();
                    for s in 0..=steps {
                        let ang = std::f32::consts::TAU * (s as f32 / steps as f32);
                        let px = cx + rx * ang.cos();
                        let py = cy + ry * ang.sin();
                        if s == 0 {
                            pb.move_to(px, py);
                        } else {
                            pb.line_to(px, py);
                        }
                    }
                    pb.close();
                    if let Some(path) = pb.finish() {
                        let fill_c = shape.fill_hex.as_deref().and_then(parse_hex_rgb8);
                        let stroke_c = shape.stroke_hex.as_deref().and_then(parse_hex_rgb8);
                        surface.set_fill(fill_c.map(|c| make_fill(c, 1.0)));
                        surface.set_stroke(stroke_c.map(|c| {
                            make_stroke(c, shape.stroke_width_pt.max(0.75))
                        }));
                        if fill_c.is_some() || stroke_c.is_some() {
                            surface.draw_path(&path);
                        }
                    }
                    blocks_rendered += 1;
                } else if shape.name.starts_with("Accent") || shape.name.contains("MetricBar") {
                    draw_filled_rect(&mut surface, b.x, b.y, b.w, b.h, theme.accent, 1.0);
                } else if shape.fill_hex.is_some() || shape.stroke_hex.is_some() {
                    if let Some(fc) = shape.fill_hex.as_deref().and_then(parse_hex_rgb8) {
                        draw_filled_rect(&mut surface, b.x, b.y, b.w, b.h, fc, 1.0);
                    }
                    if let Some(sc) = shape.stroke_hex.as_deref().and_then(parse_hex_rgb8) {
                        draw_stroked_rect(
                            &mut surface,
                            b.x,
                            b.y,
                            b.w,
                            b.h,
                            shape.stroke_width_pt.max(0.75),
                            sc,
                        );
                    }
                    blocks_rendered += 1;
                }
                continue;
            }

            if shape.is_card {
                draw_filled_rect(&mut surface, b.x, b.y, b.w, b.h, theme.surface, 1.0);
                draw_stroked_rect(&mut surface, b.x, b.y, b.w, b.h, 1.0, theme.border);
            }

            let role = match (shape.is_mono, shape.is_title || shape.name.starts_with("MetricCard") || shape.name == "Kicker" || shape.name.ends_with("Title")) {
                (true, _) => FontRole::Mono,
                (false, true) => FontRole::Bold,
                (false, false) => FontRole::Regular,
            };
            let color = if shape.name == "Kicker"
                || shape.name == "LeftTitle"
                || shape.name == "RightTitle"
                || shape.name == "Attribution"
            {
                theme.accent
            } else if shape.name == "Subtitle"
                || shape.name == "FooterSlideNum"
                || shape.name == "AuthorMeta"
                || shape.name == "Takeaways"
                || shape.name == "CodeNotes"
            {
                theme.ink_muted
            } else {
                theme.ink_primary
            };

            let req_pt = if shape.font_size_pt > 4.0 {
                shape.font_size_pt
            } else if shape.is_title {
                26.0
            } else {
                16.0
            };

            let fit = fit_paragraphs_to_box(
                &fonts,
                role,
                &shape.paragraphs,
                b,
                10.0,
                6.0,
                req_pt,
                8.0,
                if shape.is_mono { 1.22 } else { 1.26 },
                6.0,
                shape.is_mono,
            );

            let mut cursor_y = b.y + 6.0 + fit.fitted_font_pt * 0.85;
            let max_y = b.bottom() - 4.0;
            for lines in &fit.wrapped_paragraphs {
                for line in lines {
                    if cursor_y > max_y + 2.0 {
                        break;
                    }
                    if !line.is_empty() {
                        let tx = if shape.name == "FooterSlideNum" {
                            let tw = fonts.face(role).measure_width_pt(fit.fitted_font_pt, line);
                            (b.right() - 6.0 - tw).max(b.x)
                        } else {
                            b.x + 10.0
                        };
                        surface.set_stroke(None);
                        surface.set_fill(Some(make_fill(color, 1.0)));
                        surface.draw_text(
                            Point::from_xy(tx, cursor_y),
                            fonts.face(role).krilla.clone(),
                            fit.fitted_font_pt,
                            line,
                            false,
                            TextDirection::Auto,
                        );
                    }
                    cursor_y += fit.line_height_pt;
                }
                cursor_y += 5.0;
            }
            blocks_rendered += 1;
        }

        // 4. DrawingML Tables
        for tbl in &slide.tables {
            if tbl.rows.is_empty() {
                continue;
            }
            let b = if tbl.bounds.w > 20.0 && tbl.bounds.h > 20.0 {
                tbl.bounds
            } else {
                SlideBox::new(48.0, 130.0, sw - 96.0, sh - 186.0)
            };
            let cols = tbl.rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let col_w = b.w / cols as f32;
            let row_h = (b.h / tbl.rows.len() as f32).clamp(22.0, 42.0);
            let mut ry = b.y;
            for (r_idx, row) in tbl.rows.iter().enumerate() {
                if ry + row_h > b.bottom() + 4.0 {
                    break;
                }
                let (bg, fg, role) = if r_idx == 0 {
                    (theme.accent, theme.accent_on_fill, FontRole::Bold)
                } else if r_idx % 2 == 0 {
                    (theme.surface_alt, theme.ink_primary, FontRole::Regular)
                } else {
                    (theme.surface, theme.ink_primary, FontRole::Regular)
                };
                draw_filled_rect(&mut surface, b.x, ry, b.w, row_h, bg, 1.0);
                draw_stroked_rect(&mut surface, b.x, ry, b.w, row_h, 0.6, theme.border);
                for (c_idx, cell) in row.iter().take(cols).enumerate() {
                    let cx = b.x + (c_idx as f32) * col_w + 8.0;
                    let lines = fonts.face(role).wrap_text(11.5, cell, (col_w - 14.0).max(20.0));
                    if let Some(first_line) = lines.first()
                        && !first_line.is_empty()
                    {
                        surface.set_stroke(None);
                        surface.set_fill(Some(make_fill(fg, 1.0)));
                        surface.draw_text(
                            Point::from_xy(cx, ry + row_h * 0.62),
                            fonts.face(role).krilla.clone(),
                            11.5,
                            first_line,
                            false,
                            TextDirection::Auto,
                        );
                    }
                }
                ry += row_h;
            }
            blocks_rendered += 1;
        }

        // 5. Native DrawingML Charts rendered cleanly in pure-Rust krilla vector graphics!
        for slide_chart in &slide.charts {
            let b = if slide_chart.bounds.w > 40.0 && slide_chart.bounds.h > 40.0 {
                slide_chart.bounds
            } else {
                SlideBox::new(48.0, 128.0, sw - 96.0, sh - 184.0)
            };
            crate::charts::draw_chart_on_surface(
                &mut surface,
                &fonts,
                theme,
                &slide_chart.chart,
                b.x,
                b.y,
                b.w,
                b.h,
            );
            blocks_rendered += 1;
        }

        surface.finish();
        page.finish();
    }

    let pdf_bytes = document.finish().map_err(|e| {
        ZCraftError::layout(
            format!("krilla PPTX->PDF render failed: {e:?}"),
            "Check slide geometry and font availability.",
        )
    })?;

    Ok((
        pdf_bytes.clone(),
        PdfBuildReceipt {
            pages: deck.slides.len(),
            bytes: pdf_bytes.len(),
            blocks_rendered,
            theme: theme.id.to_string(),
            page_size: if (sw - 720.0).abs() < 20.0 {
                "slide_4_3".to_string()
            } else {
                "slide_16_9".to_string()
            },
            fonts_embedded: vec![fonts.regular.path.clone(), fonts.bold.path.clone()],
            layout_warnings: Vec::new(),
        },
    ))
}

pub fn pptx_to_markdown(pptx_bytes: &[u8]) -> ZCraftResult<String> {
    let deck = crate::slides::inspect::parse_pptx_deck(pptx_bytes)?;
    let mut out = String::new();
    for (idx, slide) in deck.slides.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n---\n\n");
        }
        let title = slide
            .title_text()
            .unwrap_or_else(|| format!("Slide {}", idx + 1));
        out.push_str(&format!("# {title}\n\n"));

        for shape in &slide.shapes {
            if shape.is_title || shape.name == "FooterSlideNum" || shape.paragraphs.is_empty() {
                continue;
            }
            if shape.is_mono {
                out.push_str("```\n");
                out.push_str(&shape.paragraphs.join("\n"));
                out.push_str("\n```\n\n");
            } else {
                for p in &shape.paragraphs {
                    let clean = p.trim_start_matches('•').trim();
                    out.push_str(&format!("- {clean}\n"));
                }
                out.push('\n');
            }
        }
        for tbl in &slide.tables {
            if let Some((hdr, body)) = tbl.rows.split_first() {
                out.push_str("| ");
                out.push_str(&hdr.join(" | "));
                out.push_str(" |\n| ");
                out.push_str(&vec!["---"; hdr.len()].join(" | "));
                out.push_str(" |\n");
                for row in body {
                    out.push_str("| ");
                    out.push_str(&row.join(" | "));
                    out.push_str(" |\n");
                }
                out.push('\n');
            }
        }
        if let Some(ref notes) = slide.notes {
            out.push_str(&format!("> Notes: {notes}\n\n"));
        }
    }
    Ok(out)
}

// ── Internal PresentationML Selector & Cross-Run Coalescer Helpers ───────────

#[derive(Debug, Clone, Copy)]
enum SlideChildTarget {
    Title,
    Body,
    ShapeIndex(usize),
    Notes,
}

fn parse_slide_selector(raw: &str) -> ZCraftResult<(usize, SlideChildTarget)> {
    let clean = raw.trim();
    let rest = clean
        .strip_prefix("slide[")
        .ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!("invalid slide selector `{clean}`"),
                "Use `slide[N].title`, `slide[N].body`, `slide[N].shape[K]`, or `slide[N].notes`.",
            )
        })?;
    let (idx_str, after) = rest.split_once(']').ok_or_else(|| {
        ZCraftError::invalid_arg(
            format!("missing `]` in slide selector `{clean}`"),
            "Use `slide[0].title` or `slide[1].body`.",
        )
    })?;
    let s_idx: usize = idx_str.parse().map_err(|_| {
        ZCraftError::invalid_arg(
            format!("invalid slide index `{idx_str}` in `{clean}`"),
            "Slide indices are 0-based non-negative integers.",
        )
    })?;
    let child = after.trim().trim_start_matches('.').to_ascii_lowercase();
    let target = if child.is_empty() || child == "title" {
        SlideChildTarget::Title
    } else if child == "body" || child == "body[0]" {
        SlideChildTarget::Body
    } else if child == "notes" {
        SlideChildTarget::Notes
    } else if let Some(inner) = child.strip_prefix("shape[").and_then(|s| s.strip_suffix(']')) {
        let k: usize = inner.parse().map_err(|_| {
            ZCraftError::invalid_arg(
                format!("invalid shape index in `{clean}`"),
                "Use `slide[N].shape[K]` with 0-based integer `K`.",
            )
        })?;
        SlideChildTarget::ShapeIndex(k)
    } else {
        return Err(ZCraftError::invalid_arg(
            format!("unsupported slide child `{child}` in `{clean}`"),
            "Supported targets: `title`, `body`, `shape[K]`, `notes`.",
        ));
    };
    Ok((s_idx, target))
}

fn replace_shape_text_in_slide_xml(
    xml: &str,
    target: SlideChildTarget,
    replacement: &str,
) -> ZCraftResult<(String, usize)> {
    // Walk `<p:sp>...</p:sp>` blocks deterministically without regex
    let mut out = String::with_capacity(xml.len() + replacement.len());
    let mut cursor = 0usize;
    let mut text_shape_idx = 0usize;
    let mut modified_paras = 0usize;

    while let Some(rel_start) = xml[cursor..].find("<p:sp>") {
        let start = cursor + rel_start;
        let Some(rel_end) = xml[start..].find("</p:sp>") else {
            break;
        };
        let end = start + rel_end + "</p:sp>".len();
        out.push_str(&xml[cursor..start]);
        let sp_block = &xml[start..end];

        let has_tx = sp_block.contains("<p:txBody>");
        let is_title = sp_block.contains(r#"name="Title""#)
            || sp_block.contains(r#"name="Quote""#)
            || sp_block.contains(r#"type="title""#)
            || sp_block.contains(r#"type="ctrTitle""#);
        let is_body = sp_block.contains(r#"name="Body""#)
            || sp_block.contains(r#"name="Subtitle""#)
            || sp_block.contains(r#"name="LeftBody""#)
            || (!is_title && has_tx && !sp_block.contains(r#"name="FooterSlideNum""#));

        let matched = if !has_tx {
            false
        } else {
            let cur_idx = text_shape_idx;
            text_shape_idx += 1;
            match target {
                SlideChildTarget::Title => is_title && modified_paras == 0,
                SlideChildTarget::Body => is_body && modified_paras == 0,
                SlideChildTarget::ShapeIndex(k) => cur_idx == k,
                SlideChildTarget::Notes => false,
            }
        };

        if matched {
            let new_lines: Vec<&str> = replacement.lines().collect();
            let mut line_idx = 0usize;
            let (patched_sp, changed) = transform_drawingml_paragraphs(sp_block, |_old| {
                if line_idx == 0 {
                    line_idx += 1;
                    Some(new_lines.first().copied().unwrap_or(replacement).to_string())
                } else if line_idx < new_lines.len() {
                    let s = new_lines[line_idx].to_string();
                    line_idx += 1;
                    Some(s)
                } else {
                    None
                }
            });
            modified_paras += changed;
            out.push_str(&patched_sp);
        } else {
            out.push_str(sp_block);
        }
        cursor = end;
    }

    out.push_str(&xml[cursor..]);
    Ok((out, modified_paras))
}

/// Coalesces `<a:r><a:t>` runs inside every `<a:p>...</a:p>` block, passes the combined plain
/// text to `transform`, and rewrites ONLY modified paragraphs while preserving `<a:pPr>` and the
/// first run's `<a:rPr>` formatting cleanly.
fn transform_drawingml_paragraphs<F>(xml: &str, mut transform: F) -> (String, usize)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut out = String::with_capacity(xml.len());
    let mut cursor = 0usize;
    let mut changed = 0usize;

    while let Some(rel_start) = find_a_p_start(&xml[cursor..]) {
        let start = cursor + rel_start;
        let Some(rel_end) = xml[start..].find("</a:p>") else {
            break;
        };
        let end = start + rel_end + "</a:p>".len();
        out.push_str(&xml[cursor..start]);

        let para_xml = &xml[start..end];
        let plain = extract_a_t_text(para_xml);
        if let Some(new_text) = transform(&plain) {
            out.push_str(&rebuild_a_p_preserving_props(para_xml, &new_text));
            changed += 1;
        } else {
            out.push_str(para_xml);
        }
        cursor = end;
    }

    out.push_str(&xml[cursor..]);
    (out, changed)
}

fn find_a_p_start(slice: &str) -> Option<usize> {
    let mut search = 0usize;
    while let Some(pos) = slice[search..].find("<a:p") {
        let abs = search + pos;
        let next = slice.as_bytes().get(abs + 4).copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
            return Some(abs);
        }
        search = abs + 4;
    }
    None
}

fn extract_a_t_text(para_xml: &str) -> String {
    let mut text = String::new();
    let mut pos = 0usize;
    while let Some(rel) = para_xml[pos..].find("<a:t") {
        let start = pos + rel;
        let Some(gt_rel) = para_xml[start..].find('>') else {
            break;
        };
        let open_end = start + gt_rel;
        if para_xml.as_bytes().get(open_end.saturating_sub(1)) == Some(&b'/') {
            pos = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        let Some(close_rel) = para_xml[body_start..].find("</a:t>") else {
            break;
        };
        let raw = &para_xml[body_start..body_start + close_rel];
        text.push_str(&decode_xml_entities(raw));
        pos = body_start + close_rel + "</a:t>".len();
    }
    text
}

fn rebuild_a_p_preserving_props(para_xml: &str, new_text: &str) -> String {
    let open_tag_end = para_xml.find('>').map_or(0, |i| i + 1);
    let open_tag = &para_xml[..open_tag_end];

    let p_pr = extract_element_slice(para_xml, "<a:pPr", "</a:pPr>").unwrap_or("");
    let r_pr = extract_element_slice(para_xml, "<a:rPr", "</a:rPr>").unwrap_or("");

    format!(
        "{open_tag}{p_pr}<a:r>{r_pr}<a:t>{}</a:t></a:r></a:p>",
        escape_xml(new_text)
    )
}

fn extract_element_slice<'a>(xml: &'a str, open_prefix: &str, close_tag: &str) -> Option<&'a str> {
    let start = xml.find(open_prefix)?;
    let gt = xml[start..].find('>')? + start;
    if xml.as_bytes().get(gt.saturating_sub(1)) == Some(&b'/') {
        return Some(&xml[start..=gt]);
    }
    let close = xml[gt + 1..].find(close_tag)? + gt + 1 + close_tag.len();
    Some(&xml[start..close])
}

fn apply_slide_notes_update(
    archive: &mut OoxmlArchive,
    slide_index: usize,
    slide_xml_path: &str,
    notes: &str,
) -> ZCraftResult<()> {
    let s_num = slide_index + 1;
    let notes_path = format!("ppt/notesSlides/notesSlide{s_num}.xml");
    archive.write_entry(&notes_path, render_notes_slide_xml(notes, s_num).as_bytes())?;
    archive.write_entry(
        &format!("ppt/notesSlides/_rels/notesSlide{s_num}.xml.rels"),
        render_notes_rels(s_num).as_bytes(),
    )?;

    let s_rels_path = slide_rels_path(slide_xml_path);
    if archive.contains(&s_rels_path) {
        let mut rels = archive.read_entry_utf8(&s_rels_path)?;
        if !rels.contains("notesSlide")
            && let Some(pos) = rels.rfind("</Relationships>")
        {
            rels.insert_str(
                pos,
                &format!(
                    r#"<Relationship Id="rIdZCraftNotes{s_num}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{s_num}.xml"/>"#
                ),
            );
            archive.write_entry(&s_rels_path, rels.as_bytes())?;
        }
    } else {
        archive.write_entry(&s_rels_path, render_slide_rels(true, s_num, None).as_bytes())?;
    }

    if archive.contains("[Content_Types].xml") {
        let mut ct = archive.read_entry_utf8("[Content_Types].xml")?;
        let part = format!("/ppt/notesSlides/notesSlide{s_num}.xml");
        if !ct.contains(&part)
            && let Some(pos) = ct.rfind("</Types>")
        {
            ct.insert_str(
                pos,
                &format!(
                    r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>"#
                ),
            );
            archive.write_entry("[Content_Types].xml", ct.as_bytes())?;
        }
    }
    Ok(())
}

fn find_next_slide_number(archive: &OoxmlArchive) -> usize {
    let mut max_num = 0usize;
    for name in archive.entry_names() {
        if let Some(rest) = name.strip_prefix("ppt/slides/slide")
            && let Some(num_str) = rest.strip_suffix(".xml")
            && let Ok(n) = num_str.parse::<usize>()
        {
            max_num = max_num.max(n);
        }
    }
    max_num + 1
}

fn register_added_slides(
    archive: &mut OoxmlArchive,
    added_slide_nums: &[usize],
    added_notes_nums: &[usize],
) -> ZCraftResult<()> {
    // 1. ppt/presentation.xml
    let mut pres = archive.read_entry_utf8("ppt/presentation.xml")?;
    if let Some(pos) = pres.rfind("</p:sldIdLst>") {
        let mut insert = String::new();
        for &n in added_slide_nums {
            insert.push_str(&format!(
                r#"<p:sldId id="{}" r:id="rIdZCraftSlide{n}"/>"#,
                500 + n
            ));
        }
        pres.insert_str(pos, &insert);
        archive.write_entry("ppt/presentation.xml", pres.as_bytes())?;
    }

    // 2. ppt/_rels/presentation.xml.rels
    let rels_path = "ppt/_rels/presentation.xml.rels";
    if archive.contains(rels_path) {
        let mut rels = archive.read_entry_utf8(rels_path)?;
        if let Some(pos) = rels.rfind("</Relationships>") {
            let mut insert = String::new();
            for &n in added_slide_nums {
                insert.push_str(&format!(
                    r#"<Relationship Id="rIdZCraftSlide{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{n}.xml"/>"#
                ));
            }
            rels.insert_str(pos, &insert);
            archive.write_entry(rels_path, rels.as_bytes())?;
        }
    }

    // 3. [Content_Types].xml
    if archive.contains("[Content_Types].xml") {
        let mut ct = archive.read_entry_utf8("[Content_Types].xml")?;
        if let Some(pos) = ct.rfind("</Types>") {
            let mut insert = String::new();
            for &n in added_slide_nums {
                let part = format!("/ppt/slides/slide{n}.xml");
                if !ct.contains(&part) {
                    insert.push_str(&format!(
                        r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
                    ));
                }
            }
            for &n in added_notes_nums {
                let part = format!("/ppt/notesSlides/notesSlide{n}.xml");
                if !ct.contains(&part) {
                    insert.push_str(&format!(
                        r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>"#
                    ));
                }
            }
            ct.insert_str(pos, &insert);
            archive.write_entry("[Content_Types].xml", ct.as_bytes())?;
        }
    }
    Ok(())
}

// ── Krilla Drawing Helpers ───────────────────────────────────────────────────

fn parse_hex_rgb8(hex: &str) -> Option<Rgb8> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Rgb8::new(r, g, b))
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    pb.finish()
}

fn make_fill(c: Rgb8, opacity: f32) -> Fill {
    Fill {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn make_stroke(c: Rgb8, width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        width,
        miter_limit: 4.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        opacity: NormalizedF32::ONE,
        dash: None,
    }
}

fn draw_filled_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Rgb8,
    opacity: f32,
) {
    if let Some(path) = rect_path(x, y, w, h) {
        surface.set_stroke(None);
        surface.set_fill(Some(make_fill(color, opacity)));
        surface.draw_path(&path);
    }
}

fn draw_stroked_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    width: f32,
    color: Rgb8,
) {
    if let Some(path) = rect_path(x, y, w, h) {
        surface.set_fill(None);
        surface.set_stroke(Some(make_stroke(color, width)));
        surface.draw_path(&path);
    }
}
