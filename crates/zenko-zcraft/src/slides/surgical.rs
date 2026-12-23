//! Lossless surgical `.pptx` editor (preserving SlideMasters, SlideLayouts, Themes, Charts,
//! Media, and untouched slides byte-for-byte!), cross-run template filler, and 100% pure-Rust
//! PPTX -> PDF (`krilla`) / Markdown converters.

use crate::constants::{
    DocumentTheme, PPTX_PDF_EXPORT_MODES, Rgb8, lookup_image_mime, ooxml_ns, resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::media::{decode_krilla_image, load_embeddable_image};
use crate::ooxml::{
    OoxmlArchive, OoxmlArchiveView, XmlEvent, decode_xml_entities, escape_xml, scan_xml_events,
};
use crate::pdf::PdfBuildReceipt;
use crate::slides::create::{
    render_notes_rels, render_notes_slide_xml, render_slide_rels, render_slide_xml,
};
use crate::slides::inspect::{parse_pptx_from_archive, slide_rels_path};
use crate::slides::layout_solver::{SlideLayoutAudit, audit_deck_layout, fit_paragraphs_to_box};
use crate::slides::model::{ParsedSlide, SlideAspect, SlideBox, SlideSpec};
use crate::template::render_template;
use crate::word::inspect::{extract_xml_attr, local_name};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
        let mut next_media_num = find_next_media_number(&archive);
        let mut added_nums = Vec::with_capacity(req.add_slides.len());
        let mut added_notes_nums = Vec::new();
        let mut added_media_exts: BTreeSet<String> = BTreeSet::new();

        for (offset, s_spec) in req.add_slides.iter().enumerate() {
            let s_num = next_slide_num;
            next_slide_num += 1;
            let has_notes = s_spec
                .notes
                .as_deref()
                .is_some_and(|n| !n.trim().is_empty());
            let loaded_img = s_spec.image.as_deref().and_then(load_embeddable_image);
            let embedded_img_meta = if let Some(ref img) = loaded_img {
                let m_num = next_media_num;
                next_media_num += 1;
                let ext = img.format.ext();
                let file_name = format!("image{m_num}.{ext}");
                added_media_exts.insert(ext.to_string());
                archive.write_entry(&format!("ppt/media/{file_name}"), &img.bytes)?;
                Some((file_name, img.width_px, img.height_px))
            } else {
                None
            };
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
                embedded_img_meta
                    .as_ref()
                    .map(|(f, w, h)| (f.as_str(), *w, *h)),
                s_spec.transition,
                s_spec.animation,
            );
            let s_path = format!("ppt/slides/slide{s_num}.xml");
            archive.write_entry(&s_path, rendered.xml.as_bytes())?;
            archive.write_entry(
                &format!("ppt/slides/_rels/slide{s_num}.xml.rels"),
                render_slide_rels(
                    has_notes,
                    s_num,
                    None,
                    embedded_img_meta.as_ref().map(|(f, _, _)| f.as_str()),
                )
                .as_bytes(),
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
        register_added_slides(&mut archive, &added_nums, &added_notes_nums, &added_media_exts)?;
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

    let byte_len = out_bytes.len();
    Ok((
        out_bytes,
        PptxEditReceipt {
            bytes: byte_len,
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

    let byte_len = out_bytes.len();
    Ok((
        out_bytes,
        PptxTemplateReceipt {
            bytes: byte_len,
            slides_touched,
            substitutions: total_subs,
            untouched_parts_preserved: untouched,
            unresolved_keys: unresolved,
            layout_audit,
        },
    ))
}

// ── Lossless Slide Organizer (Reorder / Duplicate / Delete) ──────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PptxOrganizeRequest {
    /// Optional 1-based slide order (e.g. `[3, 1, 2]`; repeating an index duplicates that slide)
    #[serde(default)]
    pub slide_order: Option<Vec<usize>>,
    /// Optional 1-based slide indices to duplicate immediately after their original
    #[serde(default)]
    pub duplicate_slides: Vec<usize>,
    /// Optional 1-based slide indices to delete
    #[serde(default)]
    pub delete_slides: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxOrganizeReceipt {
    pub bytes: usize,
    pub original_slides: usize,
    pub output_slides: usize,
    pub slides_duplicated: usize,
    pub slides_deleted: usize,
    pub untouched_parts_preserved: usize,
    pub layout_audit: SlideLayoutAudit,
}

/// Losslessly reorders, duplicates, and/or deletes slides in a `.pptx` deck while preserving
/// SlideMasters, SlideLayouts, Themes, Charts, Media, and untouched slides byte-for-byte!
pub fn organize_pptx_bytes(
    source_bytes: &[u8],
    req: &PptxOrganizeRequest,
) -> ZCraftResult<(Vec<u8>, PptxOrganizeReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts_before = archive.entry_names().len();
    let pres_xml = archive.read_entry_utf8("ppt/presentation.xml").map_err(|_| {
        ZCraftError::format(
            "invalid PPTX package: missing `ppt/presentation.xml`",
            "Verify the file is a valid `.pptx` presentation.",
        )
    })?;
    let pres_rels_xml = archive
        .read_entry_utf8("ppt/_rels/presentation.xml.rels")
        .unwrap_or_default();

    // Map rId -> target slide path and collect ordered `(sldId, rId)` list from `<p:sldIdLst>`
    let mut rel_targets: HashMap<String, String> = HashMap::new();
    for ev in scan_xml_events(&pres_rels_xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "Relationship"
            && let (Some(id), Some(target)) = (
                extract_xml_attr(attrs_raw, "Id"),
                extract_xml_attr(attrs_raw, "Target"),
            )
        {
            rel_targets.insert(id, target);
        }
    }

    let mut orig_entries: Vec<(u32, String, String)> = Vec::new(); // (id, rId, slide_xml_path)
    let mut max_sld_id = 256u32;
    for ev in scan_xml_events(&pres_xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "sldId"
            && let Some(rid) = extract_xml_attr(attrs_raw, "r:id")
                .or_else(|| extract_xml_attr(attrs_raw, "id"))
        {
            let id_num = extract_xml_attr(attrs_raw, "id")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(max_sld_id + 1);
            max_sld_id = max_sld_id.max(id_num);
            let target = rel_targets
                .get(&rid)
                .map(|t| {
                    let clean = t.trim().trim_start_matches('/');
                    if clean.starts_with("ppt/") {
                        clean.to_string()
                    } else {
                        format!("ppt/{clean}")
                    }
                })
                .unwrap_or_else(|| format!("ppt/slides/slide{}.xml", orig_entries.len() + 1));
            orig_entries.push((id_num, rid, target));
        }
    }

    let original_slides = orig_entries.len();
    if original_slides == 0 {
        return Err(ZCraftError::format(
            "presentation contains 0 slides",
            "Provide a `.pptx` deck with at least one slide.",
        ));
    }

    // Build target 0-based index sequence
    let delete_set: BTreeSet<usize> = req.delete_slides.iter().copied().collect();
    let dup_set: BTreeSet<usize> = req.duplicate_slides.iter().copied().collect();

    let mut desired_indices: Vec<usize> = if let Some(ref order) = req.slide_order {
        let mut seq = Vec::with_capacity(order.len());
        for &p1 in order {
            if p1 == 0 || p1 > original_slides {
                return Err(ZCraftError::invalid_arg(
                    format!("slide_order index `{p1}` out of range (1..={original_slides})"),
                    format!("Use 1-based slide indices within 1..={original_slides}."),
                ));
            }
            if !delete_set.contains(&p1) {
                seq.push(p1 - 1);
                if dup_set.contains(&p1) {
                    seq.push(p1 - 1);
                }
            }
        }
        seq
    } else {
        let mut seq = Vec::with_capacity(original_slides + dup_set.len());
        for p1 in 1..=original_slides {
            if delete_set.contains(&p1) {
                continue;
            }
            seq.push(p1 - 1);
            if dup_set.contains(&p1) {
                seq.push(p1 - 1);
            }
        }
        seq
    };

    // Validate explicit delete/duplicate bounds
    for &p1 in delete_set.iter().chain(dup_set.iter()) {
        if p1 == 0 || p1 > original_slides {
            return Err(ZCraftError::invalid_arg(
                format!("slide index `{p1}` out of range (1..={original_slides})"),
                format!("Use 1-based slide indices within 1..={original_slides}."),
            ));
        }
    }
    if desired_indices.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "organize_pptx cannot delete all slides",
            "Keep at least 1 slide in the presentation.",
        ));
    }

    let mut used_orig: BTreeSet<usize> = BTreeSet::new();
    let mut final_sld_ids: Vec<(u32, String)> = Vec::with_capacity(desired_indices.len());
    let mut next_slide_num = find_next_slide_number(&archive);
    let mut cloned_slide_nums: Vec<(usize, String)> = Vec::new();
    let mut cloned_notes_nums: Vec<usize> = Vec::new();
    let mut slides_duplicated = 0usize;
    let mut parts_touched = 1usize; // ppt/presentation.xml

    for orig_idx in desired_indices.drain(..) {
        let (orig_id, ref orig_rid, ref orig_path) = orig_entries[orig_idx];
        if used_orig.insert(orig_idx) {
            final_sld_ids.push((orig_id, orig_rid.clone()));
        } else {
            // Clone slide XML + slide rels + optional notesSlide cleanly!
            let new_num = next_slide_num;
            next_slide_num += 1;
            max_sld_id += 1;
            let new_rid = format!("rIdZCraftDup{new_num}");
            let new_slide_path = format!("ppt/slides/slide{new_num}.xml");

            let slide_bytes = archive.read_entry(orig_path)?.to_vec();
            archive.write_entry(&new_slide_path, &slide_bytes)?;

            let orig_rels_path = slide_rels_path(orig_path);
            let new_rels_path = format!("ppt/slides/_rels/slide{new_num}.xml.rels");
            if archive.contains(&orig_rels_path) {
                let mut rels_str = archive.read_entry_utf8(&orig_rels_path)?;
                // If original slide links to a notesSlide, clone the notesSlide too so notes stay independent!
                if let Some(orig_notes_target) = find_notes_target_in_rels(&rels_str) {
                    let norm_notes = normalize_slide_rel_target(&orig_notes_target);
                    if archive.contains(&norm_notes) {
                        let notes_bytes = archive.read_entry(&norm_notes)?.to_vec();
                        let new_notes_path = format!("ppt/notesSlides/notesSlide{new_num}.xml");
                        archive.write_entry(&new_notes_path, &notes_bytes)?;
                        archive.write_entry(
                            &format!("ppt/notesSlides/_rels/notesSlide{new_num}.xml.rels"),
                            render_notes_rels(new_num).as_bytes(),
                        )?;
                        let new_notes_rel = format!("../notesSlides/notesSlide{new_num}.xml");
                        rels_str = rels_str.replace(&orig_notes_target, &new_notes_rel);
                        cloned_notes_nums.push(new_num);
                    }
                }
                archive.write_entry(&new_rels_path, rels_str.as_bytes())?;
            } else {
                archive.write_entry(
                    &new_rels_path,
                    render_slide_rels(false, new_num, None, None).as_bytes(),
                )?;
            }

            cloned_slide_nums.push((new_num, new_rid.clone()));
            final_sld_ids.push((max_sld_id, new_rid));
            slides_duplicated += 1;
        }
    }

    // Rewrite `<p:sldIdLst>...</p:sldIdLst>` in `ppt/presentation.xml`
    let mut new_lst = String::from("<p:sldIdLst>");
    for (sid, rid) in &final_sld_ids {
        new_lst.push_str(&format!(r#"<p:sldId id="{sid}" r:id="{rid}"/>"#));
    }
    new_lst.push_str("</p:sldIdLst>");

    let patched_pres = if let Some(s) = pres_xml.find("<p:sldIdLst")
        && let Some(e_rel) = pres_xml[s..].find("</p:sldIdLst>")
    {
        let end = s + e_rel + "</p:sldIdLst>".len();
        format!("{}{}{}", &pres_xml[..s], new_lst, &pres_xml[end..])
    } else {
        return Err(ZCraftError::format(
            "invalid `ppt/presentation.xml`: missing `<p:sldIdLst>`",
            "Verify the `.pptx` presentation structure.",
        ));
    };
    archive.write_entry("ppt/presentation.xml", patched_pres.as_bytes())?;

    // Register cloned slides & cloned notes in rels + `[Content_Types].xml`
    if !cloned_slide_nums.is_empty() {
        let mut rels = pres_rels_xml;
        if let Some(pos) = rels.rfind("</Relationships>") {
            let mut insert = String::new();
            for (num, rid) in &cloned_slide_nums {
                insert.push_str(&format!(
                    r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{num}.xml"/>"#
                ));
            }
            rels.insert_str(pos, &insert);
            archive.write_entry("ppt/_rels/presentation.xml.rels", rels.as_bytes())?;
            parts_touched += 1;
        }
        if archive.contains("[Content_Types].xml") {
            let mut ct = archive.read_entry_utf8("[Content_Types].xml")?;
            if let Some(pos) = ct.rfind("</Types>") {
                let mut insert = String::new();
                for (num, _) in &cloned_slide_nums {
                    let part = format!("/ppt/slides/slide{num}.xml");
                    if !ct.contains(&part) {
                        insert.push_str(&format!(
                            r#"<Override PartName="{part}" ContentType="{}"/>"#,
                            ooxml_ns::CT_SLIDE
                        ));
                    }
                }
                for &num in &cloned_notes_nums {
                    let part = format!("/ppt/notesSlides/notesSlide{num}.xml");
                    if !ct.contains(&part) {
                        insert.push_str(&format!(
                            r#"<Override PartName="{part}" ContentType="{}"/>"#,
                            ooxml_ns::CT_NOTES_SLIDE
                        ));
                    }
                }
                ct.insert_str(pos, &insert);
                archive.write_entry("[Content_Types].xml", ct.as_bytes())?;
                parts_touched += 1;
            }
        }
    }

    let slides_deleted = original_slides.saturating_sub(used_orig.len());
    let out_bytes = archive.to_bytes()?;
    let byte_len = out_bytes.len();
    let fonts = FontBundle::load_system()?;
    let final_deck = parse_pptx_from_archive(&archive)?;
    let layout_audit = audit_deck_layout(&final_deck, &fonts);

    Ok((
        out_bytes,
        PptxOrganizeReceipt {
            bytes: byte_len,
            original_slides,
            output_slides: final_sld_ids.len(),
            slides_duplicated,
            slides_deleted,
            untouched_parts_preserved: total_parts_before.saturating_sub(parts_touched),
            layout_audit,
        },
    ))
}

fn find_notes_target_in_rels(rels_xml: &str) -> Option<String> {
    for ev in scan_xml_events(rels_xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "Relationship"
            && extract_xml_attr(attrs_raw, "Type").is_some_and(|t| t.contains("notesSlide"))
            && let Some(target) = extract_xml_attr(attrs_raw, "Target")
        {
            return Some(target);
        }
    }
    None
}

fn normalize_slide_rel_target(target: &str) -> String {
    let trimmed = target.trim();
    if let Some(rest) = trimmed.strip_prefix("../") {
        format!("ppt/{rest}")
    } else if let Some(rest) = trimmed.strip_prefix('/') {
        rest.to_string()
    } else if trimmed.starts_with("ppt/") {
        trimmed.to_string()
    } else {
        format!("ppt/slides/{trimmed}")
    }
}

// ── Pure-Rust PPTX -> PDF (`krilla`, Slides / Notes Pages / Handout Grids) ───

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PptxPdfExportMode {
    #[default]
    Slides,
    NotesPages,
    Handouts2,
    Handouts3,
    Handouts4,
    Handouts6,
}

impl PptxPdfExportMode {
    pub fn parse(raw: Option<&str>) -> ZCraftResult<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("slides") => Ok(Self::Slides),
            Some("notes_pages" | "notes") => Ok(Self::NotesPages),
            Some("handouts_2" | "2up") => Ok(Self::Handouts2),
            Some("handouts_3" | "3up") => Ok(Self::Handouts3),
            Some("handouts_4" | "4up") => Ok(Self::Handouts4),
            Some("handouts_6" | "6up") => Ok(Self::Handouts6),
            Some(other) => Err(ZCraftError::invalid_arg(
                format!("unsupported PPTX PDF export_mode `{other}`"),
                format!("Valid export modes: {}", PPTX_PDF_EXPORT_MODES.join(", ")),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slides => "slides",
            Self::NotesPages => "notes_pages",
            Self::Handouts2 => "handouts_2",
            Self::Handouts3 => "handouts_3",
            Self::Handouts4 => "handouts_4",
            Self::Handouts6 => "handouts_6",
        }
    }
}

/// Renders every slide of a `.pptx` deck directly onto exact-aspect `krilla` PDF pages
/// (zero LibreOffice, zero Poppler) using real parsed shape bounding boxes and TrueType wrapping.
pub fn pptx_to_pdf_bytes(
    pptx_bytes: &[u8],
    theme_name: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    pptx_to_pdf_with_mode(pptx_bytes, theme_name, PptxPdfExportMode::Slides)
}

/// Renders a `.pptx` deck to PDF in full-slide, Speaker Notes Pages, or 2/3/4/6-up Handout Grid
/// layout using affine `krilla::geom::Transform` scaling (zero duplicated slide-drawing code!).
pub fn pptx_to_pdf_with_mode(
    pptx_bytes: &[u8],
    theme_name: Option<&str>,
    mode: PptxPdfExportMode,
) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let archive = OoxmlArchiveView::from_bytes(pptx_bytes)?;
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

    let mut blocks_rendered = 0usize;
    let mut pages_written = 0usize;

    let page_size_label = match mode {
        PptxPdfExportMode::Slides => {
            let settings = PageSettings::from_wh(sw, sh).ok_or_else(|| {
                ZCraftError::layout(
                    format!("invalid slide dimensions {sw}x{sh} pt"),
                    "Use positive slide canvas dimensions such as 960x540 (16:9) or 720x540 (4:3).",
                )
            })?;
            for slide in &deck.slides {
                let mut page = document.start_page_with(settings.clone());
                let mut surface = page.surface();
                blocks_rendered += draw_slide_on_surface(&mut surface, slide, sw, sh, theme, &fonts);
                surface.finish();
                page.finish();
                pages_written += 1;
            }
            if (sw - 720.0).abs() < 20.0 {
                "slide_4_3".to_string()
            } else {
                "slide_16_9".to_string()
            }
        }
        PptxPdfExportMode::NotesPages => {
            let (pw, ph) = (612.0_f32, 792.0_f32);
            let settings = PageSettings::from_wh(pw, ph)
                .ok_or_else(|| ZCraftError::layout("invalid letter page size", "Retry export."))?;
            let margin = 44.0_f32;
            let slot_w = pw - 2.0 * margin;
            let slot_h = (slot_w * (sh / sw)).min(340.0);
            let scale = (slot_w / sw).min(slot_h / sh);
            let draw_w = sw * scale;
            let draw_h = sh * scale;
            let slide_x = (pw - draw_w) * 0.5;
            let slide_y = margin + 18.0;

            for (idx, slide) in deck.slides.iter().enumerate() {
                let mut page = document.start_page_with(settings.clone());
                let mut surface = page.surface();
                draw_filled_rect(&mut surface, 0.0, 0.0, pw, ph, Rgb8::new(255, 255, 255), 1.0);

                // Top header bar
                draw_page_label(
                    &mut surface,
                    &fonts,
                    margin,
                    margin + 4.0,
                    &format!(
                        "{}  ·  Slide {} / {}",
                        deck.title.as_deref().unwrap_or("Presentation Notes"),
                        idx + 1,
                        deck.slides.len()
                    ),
                    theme.ink_muted,
                    9.5,
                );

                // Framed scaled slide thumbnail
                draw_scaled_slide_thumbnail(
                    &mut surface,
                    slide,
                    sw,
                    sh,
                    slide_x,
                    slide_y,
                    scale,
                    theme,
                    &fonts,
                    &mut blocks_rendered,
                );
                draw_stroked_rect(&mut surface, slide_x, slide_y, draw_w, draw_h, 0.8, theme.border);

                // Speaker Notes section below
                let notes_y = slide_y + draw_h + 24.0;
                let notes_h = (ph - margin - 24.0 - notes_y).max(120.0);
                draw_filled_rect(&mut surface, margin, notes_y, slot_w, notes_h, theme.surface_alt, 1.0);
                draw_stroked_rect(&mut surface, margin, notes_y, slot_w, notes_h, 0.6, theme.border);
                draw_filled_rect(&mut surface, margin, notes_y, slot_w, 3.0, theme.accent, 1.0);
                draw_page_label(
                    &mut surface,
                    &fonts,
                    margin + 12.0,
                    notes_y + 20.0,
                    "SPEAKER NOTES",
                    theme.accent,
                    8.5,
                );

                let notes_text = slide.notes.as_deref().unwrap_or("").trim();
                if !notes_text.is_empty() {
                    let lines = fonts
                        .face(FontRole::Regular)
                        .wrap_text(10.5, notes_text, (slot_w - 24.0).max(80.0));
                    let mut ty = notes_y + 40.0;
                    for line in lines {
                        if ty > notes_y + notes_h - 10.0 {
                            break;
                        }
                        surface.set_stroke(None);
                        surface.set_fill(Some(make_fill(theme.ink_primary, 1.0)));
                        surface.draw_text(
                            Point::from_xy(margin + 12.0, ty),
                            fonts.face(FontRole::Regular).krilla.clone(),
                            10.5,
                            &line,
                            false,
                            TextDirection::Auto,
                        );
                        ty += 15.0;
                    }
                } else {
                    // Clean ruled note-taking lines when speaker notes are empty
                    let mut ly = notes_y + 44.0;
                    while ly < notes_y + notes_h - 14.0 {
                        draw_filled_rect(&mut surface, margin + 12.0, ly, slot_w - 24.0, 0.5, theme.border, 0.8);
                        ly += 24.0;
                    }
                }

                surface.finish();
                page.finish();
                pages_written += 1;
            }
            "letter_notes".to_string()
        }
        PptxPdfExportMode::Handouts2
        | PptxPdfExportMode::Handouts3
        | PptxPdfExportMode::Handouts4
        | PptxPdfExportMode::Handouts6 => {
            let (pw, ph) = (612.0_f32, 792.0_f32);
            let settings = PageSettings::from_wh(pw, ph)
                .ok_or_else(|| ZCraftError::layout("invalid letter page size", "Retry export."))?;
            let (per_page, cols, rows_per_page, ruled_notes_col) = match mode {
                PptxPdfExportMode::Handouts2 => (2usize, 1usize, 2usize, false),
                PptxPdfExportMode::Handouts3 => (3usize, 1usize, 3usize, true),
                PptxPdfExportMode::Handouts4 => (4usize, 2usize, 2usize, false),
                PptxPdfExportMode::Handouts6 => (6usize, 2usize, 3usize, false),
                _ => (4, 2, 2, false),
            };
            let margin = 38.0_f32;
            let header_h = 26.0_f32;
            let footer_h = 20.0_f32;
            let gap_x = 18.0_f32;
            let gap_y = 22.0_f32;
            let avail_w = pw - 2.0 * margin;
            let avail_h = ph - 2.0 * margin - header_h - footer_h;
            let total_handout_pages = deck.slides.len().div_ceil(per_page);

            for (page_idx, chunk) in deck.slides.chunks(per_page).enumerate() {
                let mut page = document.start_page_with(settings.clone());
                let mut surface = page.surface();
                draw_filled_rect(&mut surface, 0.0, 0.0, pw, ph, Rgb8::new(255, 255, 255), 1.0);

                draw_page_label(
                    &mut surface,
                    &fonts,
                    margin,
                    margin + 12.0,
                    &format!(
                        "{}  ·  Handout Page {} / {}",
                        deck.title.as_deref().unwrap_or("Presentation Handout"),
                        page_idx + 1,
                        total_handout_pages
                    ),
                    theme.ink_muted,
                    9.0,
                );

                let cell_w = (avail_w - gap_x * (cols.saturating_sub(1) as f32)) / (cols as f32);
                let cell_h =
                    (avail_h - gap_y * (rows_per_page.saturating_sub(1) as f32)) / (rows_per_page as f32);

                for (slot_idx, slide) in chunk.iter().enumerate() {
                    let global_slide_num = page_idx * per_page + slot_idx + 1;
                    let r = slot_idx / cols;
                    let c = slot_idx % cols;
                    let cell_x = margin + (c as f32) * (cell_w + gap_x);
                    let cell_y = margin + header_h + (r as f32) * (cell_h + gap_y);

                    let thumb_max_w = if ruled_notes_col {
                        cell_w * 0.54
                    } else {
                        cell_w
                    };
                    let thumb_max_h = (cell_h - 16.0).max(40.0);
                    let scale = (thumb_max_w / sw).min(thumb_max_h / sh);
                    let draw_w = sw * scale;
                    let draw_h = sh * scale;
                    let tx = if ruled_notes_col {
                        cell_x
                    } else {
                        cell_x + (cell_w - draw_w) * 0.5
                    };
                    let ty = cell_y + (thumb_max_h - draw_h) * 0.5;

                    draw_scaled_slide_thumbnail(
                        &mut surface,
                        slide,
                        sw,
                        sh,
                        tx,
                        ty,
                        scale,
                        theme,
                        &fonts,
                        &mut blocks_rendered,
                    );
                    draw_stroked_rect(&mut surface, tx, ty, draw_w, draw_h, 0.75, theme.border);
                    draw_page_label(
                        &mut surface,
                        &fonts,
                        tx,
                        ty + draw_h + 12.0,
                        &format!("Slide {global_slide_num}"),
                        theme.ink_muted,
                        8.0,
                    );

                    if ruled_notes_col {
                        let line_x = cell_x + draw_w + 18.0;
                        let line_w = (cell_x + cell_w - line_x).max(60.0);
                        for line_i in 0..6 {
                            let ly = ty + 20.0 + (line_i as f32) * ((draw_h - 24.0) / 5.0).max(16.0);
                            if ly <= ty + draw_h + 4.0 {
                                draw_filled_rect(
                                    &mut surface,
                                    line_x,
                                    ly,
                                    line_w,
                                    0.6,
                                    theme.border,
                                    0.9,
                                );
                            }
                        }
                    }
                }

                surface.finish();
                page.finish();
                pages_written += 1;
            }
            format!("letter_{}", mode.as_str())
        }
    };

    let pdf_bytes = document.finish().map_err(|e| {
        ZCraftError::layout(
            format!("krilla PPTX->PDF render failed: {e:?}"),
            "Check slide geometry and font availability.",
        )
    })?;
    let byte_len = pdf_bytes.len();

    Ok((
        pdf_bytes,
        PdfBuildReceipt {
            pages: pages_written,
            bytes: byte_len,
            blocks_rendered,
            theme: theme.id.to_string(),
            page_size: page_size_label,
            fonts_embedded: vec![fonts.regular.path.clone(), fonts.bold.path.clone()],
            bookmarks_count: 0,
            links_count: 0,
            toc_entries: 0,
            conformance: "standard".to_string(),
            tagged: false,
            layout_warnings: Vec::new(),
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn draw_scaled_slide_thumbnail(
    surface: &mut krilla::surface::Surface<'_>,
    slide: &ParsedSlide,
    sw: f32,
    sh: f32,
    tx: f32,
    ty: f32,
    scale: f32,
    theme: &DocumentTheme,
    fonts: &FontBundle,
    blocks_rendered: &mut usize,
) {
    surface.push_transform(&Transform::from_translate(tx, ty));
    surface.push_transform(&Transform::from_scale(scale, scale));
    *blocks_rendered += draw_slide_on_surface(surface, slide, sw, sh, theme, fonts);
    surface.pop();
    surface.pop();
}

fn draw_page_label(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    x: f32,
    y: f32,
    text: &str,
    color: Rgb8,
    size_pt: f32,
) {
    surface.set_stroke(None);
    surface.set_fill(Some(make_fill(color, 1.0)));
    surface.draw_text(
        Point::from_xy(x, y),
        fonts.face(FontRole::Bold).krilla.clone(),
        size_pt,
        text,
        false,
        TextDirection::Auto,
    );
}

fn draw_slide_on_surface(
    surface: &mut krilla::surface::Surface<'_>,
    slide: &ParsedSlide,
    sw: f32,
    sh: f32,
    theme: &DocumentTheme,
    fonts: &FontBundle,
) -> usize {
    let mut blocks_rendered = 0usize;

    // 1. Canvas background (strict 60%)
    draw_filled_rect(surface, 0.0, 0.0, sw, sh, theme.page_bg, 1.0);
    // 2. Top subtle accent stripe (strict 10%)
    draw_filled_rect(surface, 0.0, 0.0, sw, 4.0, theme.accent, 1.0);

    // 3. Shapes at exact parsed `(x, y, w, h)` geometry
    for shape in &slide.shapes {
        let b = shape.bounds;
        if b.w <= 0.5 || b.h <= 0.5 {
            continue;
        }
        if shape.paragraphs.is_empty() {
            if render_non_text_vector_shape(surface, shape, theme) {
                blocks_rendered += 1;
            }
            continue;
        }

        if shape.is_card {
            draw_filled_rect(surface, b.x, b.y, b.w, b.h, theme.surface, 1.0);
            draw_stroked_rect(surface, b.x, b.y, b.w, b.h, 1.0, theme.border);
        }

        let role = match (
            shape.is_mono,
            shape.is_title
                || shape.name.starts_with("MetricCard")
                || shape.name == "Kicker"
                || shape.name.ends_with("Title"),
        ) {
            (true, _) => FontRole::Mono,
            (false, true) => FontRole::Bold,
            (false, false) => FontRole::Regular,
        };
        let color = match shape.name.as_str() {
            "Kicker" | "LeftTitle" | "RightTitle" | "Attribution" => theme.accent,
            "Subtitle" | "FooterSlideNum" | "AuthorMeta" | "Takeaways" | "CodeNotes" => {
                theme.ink_muted
            }
            _ => theme.ink_primary,
        };

        let req_pt = match (shape.font_size_pt > 4.0, shape.is_title) {
            (true, _) => shape.font_size_pt,
            (false, true) => 26.0,
            (false, false) => 16.0,
        };

        let fit = fit_paragraphs_to_box(
            fonts,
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
            draw_filled_rect(surface, b.x, ry, b.w, row_h, bg, 1.0);
            draw_stroked_rect(surface, b.x, ry, b.w, row_h, 0.6, theme.border);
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
            surface,
            fonts,
            theme,
            &slide_chart.chart,
            b.x,
            b.y,
            b.w,
            b.h,
        );
        blocks_rendered += 1;
    }

    // 6. Embedded DrawingML Pictures (<p:pic>) rendered natively via krilla
    for pic in &slide.images {
        let b = pic.bounds;
        if b.w <= 1.0 || b.h <= 1.0 || pic.bytes.is_empty() {
            continue;
        }
        if let Some(k_img) = decode_krilla_image(pic.bytes.clone())
            && let Some(sz) = Size::from_wh(b.w, b.h)
        {
            surface.push_transform(&Transform::from_translate(b.x, b.y));
            surface.draw_image(k_img, sz);
            surface.pop();
            blocks_rendered += 1;
        }
    }

    blocks_rendered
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

fn extract_slide_part_number(slide_xml_path: &str, fallback_index: usize) -> usize {
    slide_xml_path
        .rsplit('/')
        .next()
        .and_then(|f| f.strip_prefix("slide"))
        .and_then(|s| s.strip_suffix(".xml"))
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(fallback_index + 1)
}

fn find_next_notes_number(archive: &OoxmlArchive) -> usize {
    let mut max_num = 0usize;
    for name in archive.entry_names() {
        if let Some(rest) = name.strip_prefix("ppt/notesSlides/notesSlide")
            && let Some(num_str) = rest.strip_suffix(".xml")
            && let Ok(n) = num_str.parse::<usize>()
        {
            max_num = max_num.max(n);
        }
    }
    max_num + 1
}

fn find_existing_notes_target(rels_xml: &str) -> Option<String> {
    for ev in scan_xml_events(rels_xml) {
        let attrs_raw = match ev {
            XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw }
                if local_name(name) == "Relationship" =>
            {
                attrs_raw
            }
            _ => continue,
        };
        if let Some(ty) = extract_xml_attr(attrs_raw, "Type")
            && ty.ends_with("/notesSlide")
            && let Some(target) = extract_xml_attr(attrs_raw, "Target")
        {
            return Some(target);
        }
    }
    None
}

fn apply_slide_notes_update(
    archive: &mut OoxmlArchive,
    slide_index: usize,
    slide_xml_path: &str,
    notes: &str,
) -> ZCraftResult<()> {
    let slide_part_num = extract_slide_part_number(slide_xml_path, slide_index);
    let s_rels_path = slide_rels_path(slide_xml_path);

    // Reuse the slide's existing linked notesSlide target if present (prevents overwriting another
    // slide's notes on reordered decks!), otherwise allocate a fresh non-colliding notesSlideN.
    let existing_target = if archive.contains(&s_rels_path)
        && let Ok(rels_xml) = archive.read_entry_utf8(&s_rels_path)
    {
        find_existing_notes_target(&rels_xml)
    } else {
        None
    };

    let (notes_num, notes_path, notes_rel_target) = if let Some(target) = existing_target {
        let file_name = target.rsplit('/').next().unwrap_or("notesSlide1.xml");
        let parsed_n = file_name
            .strip_prefix("notesSlide")
            .and_then(|s| s.strip_suffix(".xml"))
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(slide_part_num);
        (
            parsed_n,
            format!("ppt/notesSlides/{file_name}"),
            target,
        )
    } else {
        let next_n = find_next_notes_number(archive);
        (
            next_n,
            format!("ppt/notesSlides/notesSlide{next_n}.xml"),
            format!("../notesSlides/notesSlide{next_n}.xml"),
        )
    };

    archive.write_entry(
        &notes_path,
        render_notes_slide_xml(notes, slide_index + 1).as_bytes(),
    )?;
    let notes_file = notes_path.rsplit('/').next().unwrap_or("notesSlide1.xml");
    archive.write_entry(
        &format!("ppt/notesSlides/_rels/{notes_file}.rels"),
        render_notes_rels(slide_part_num).as_bytes(),
    )?;

    if archive.contains(&s_rels_path) {
        let mut rels = archive.read_entry_utf8(&s_rels_path)?;
        if !rels.contains("notesSlide")
            && let Some(pos) = rels.rfind("</Relationships>")
        {
            rels.insert_str(
                pos,
                &format!(
                    r#"<Relationship Id="rIdZCraftNotes{notes_num}" Type="{rel_notes}" Target="{notes_rel_target}"/>"#,
                    rel_notes = ooxml_ns::REL_TYPE_NOTES_SLIDE,
                ),
            );
            archive.write_entry(&s_rels_path, rels.as_bytes())?;
        }
    } else {
        archive.write_entry(
            &s_rels_path,
            render_slide_rels(true, notes_num, None, None).as_bytes(),
        )?;
    }

    if archive.contains("[Content_Types].xml") {
        let mut ct = archive.read_entry_utf8("[Content_Types].xml")?;
        let part = format!("/{notes_path}");
        if !ct.contains(&part)
            && let Some(pos) = ct.rfind("</Types>")
        {
            ct.insert_str(
                pos,
                &format!(
                    r#"<Override PartName="{part}" ContentType="{ct_notes}"/>"#,
                    ct_notes = ooxml_ns::CT_NOTES_SLIDE,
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

fn find_next_media_number(archive: &OoxmlArchive) -> usize {
    let mut max_num = 0usize;
    for name in archive.entry_names() {
        if let Some(rest) = name.strip_prefix("ppt/media/image")
            && let Some((num_str, _)) = rest.split_once('.')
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
    added_media_exts: &BTreeSet<String>,
) -> ZCraftResult<()> {
    // 1. ppt/presentation.xml — compute max existing `p:sldId` so added IDs never collide!
    let mut pres = archive.read_entry_utf8("ppt/presentation.xml")?;
    let mut max_sld_id: u32 = 255;
    for ev in scan_xml_events(&pres) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "sldId"
            && let Some(id_val) = extract_xml_attr(attrs_raw, "id")
                .and_then(|s| s.parse::<u32>().ok())
        {
            max_sld_id = max_sld_id.max(id_val);
        }
    }
    if let Some(pos) = pres.rfind("</p:sldIdLst>") {
        let mut insert = String::new();
        for (i, &n) in added_slide_nums.iter().enumerate() {
            let next_id = max_sld_id.saturating_add((i + 1) as u32);
            insert.push_str(&format!(
                r#"<p:sldId id="{next_id}" r:id="rIdZCraftSlide{n}"/>"#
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
        if !added_media_exts.is_empty()
            && let Some(types_open_end) = ct.find("<Types").and_then(|s| ct[s..].find('>').map(|e| s + e + 1))
        {
            let mut defaults_insert = String::new();
            for ext in added_media_exts {
                let marker = format!(r#"Extension="{ext}""#);
                if !ct.contains(&marker)
                    && let Some(mime) = lookup_image_mime(ext)
                {
                    defaults_insert.push_str(&format!(
                        r#"<Default Extension="{ext}" ContentType="{mime}"/>"#
                    ));
                }
            }
            if !defaults_insert.is_empty() {
                ct.insert_str(types_open_end, &defaults_insert);
            }
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VectorRenderKind {
    Connector,
    CustomPath,
    Ellipse,
    AccentBar,
    StyledRect,
    None,
}

impl VectorRenderKind {
    fn classify(shape: &crate::slides::model::ParsedShape) -> Self {
        match () {
            _ if shape.is_connector => Self::Connector,
            _ if !shape.custom_points.is_empty() => Self::CustomPath,
            _ if shape.geom_kind.as_deref() == Some("ellipse") => Self::Ellipse,
            _ if shape.name.starts_with("Accent") || shape.name.contains("MetricBar") => {
                Self::AccentBar
            }
            _ if shape.fill_hex.is_some() || shape.stroke_hex.is_some() => Self::StyledRect,
            _ => Self::None,
        }
    }
}

fn render_non_text_vector_shape(
    surface: &mut krilla::surface::Surface<'_>,
    shape: &crate::slides::model::ParsedShape,
    theme: &crate::constants::DocumentTheme,
) -> bool {
    let b = shape.bounds;
    match VectorRenderKind::classify(shape) {
        VectorRenderKind::Connector => {
            let stroke_col = shape
                .stroke_hex
                .as_deref()
                .and_then(Rgb8::from_hex)
                .unwrap_or(theme.accent);
            let lw = shape.stroke_width_pt.max(0.75);
            let (x1, x2) = match shape.flip_h {
                true => (b.x + b.w, b.x),
                false => (b.x, b.x + b.w),
            };
            let (y1, y2) = match shape.flip_v {
                true => (b.y + b.h, b.y),
                false => (b.y, b.y + b.h),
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
                let (ux, uy) = (dx / len, dy / len);
                let sz = (lw * 4.0).clamp(5.0, 12.0);
                let (bx, by) = (x2 - ux * sz, y2 - uy * sz);
                let (px, py) = (-uy * (sz * 0.45), ux * (sz * 0.45));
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
            true
        }
        VectorRenderKind::CustomPath => {
            let mut pb = PathBuilder::new();
            for (i, &(nx, ny)) in shape.custom_points.iter().enumerate() {
                let (px, py) = (b.x + nx * b.w, b.y + ny * b.h);
                match i {
                    0 => pb.move_to(px, py),
                    _ => pb.line_to(px, py),
                }
            }
            if shape.custom_closed {
                pb.close();
            }
            if let Some(path) = pb.finish() {
                let fill_c = shape.fill_hex.as_deref().and_then(Rgb8::from_hex);
                let stroke_c = shape.stroke_hex.as_deref().and_then(Rgb8::from_hex);
                surface.set_fill(
                    shape
                        .custom_closed
                        .then_some(fill_c)
                        .flatten()
                        .map(|c| make_fill(c, 1.0)),
                );
                surface.set_stroke(
                    stroke_c.map(|c| make_stroke(c, shape.stroke_width_pt.max(0.75))),
                );
                if fill_c.is_some() || stroke_c.is_some() {
                    surface.draw_path(&path);
                }
            }
            true
        }
        VectorRenderKind::Ellipse => {
            let (cx, cy, rx, ry) = (b.x + b.w * 0.5, b.y + b.h * 0.5, b.w * 0.5, b.h * 0.5);
            let steps = 36usize;
            let mut pb = PathBuilder::new();
            for s in 0..=steps {
                let ang = std::f32::consts::TAU * (s as f32 / steps as f32);
                let (px, py) = (cx + rx * ang.cos(), cy + ry * ang.sin());
                match s {
                    0 => pb.move_to(px, py),
                    _ => pb.line_to(px, py),
                }
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let fill_c = shape.fill_hex.as_deref().and_then(Rgb8::from_hex);
                let stroke_c = shape.stroke_hex.as_deref().and_then(Rgb8::from_hex);
                surface.set_fill(fill_c.map(|c| make_fill(c, 1.0)));
                surface.set_stroke(
                    stroke_c.map(|c| make_stroke(c, shape.stroke_width_pt.max(0.75))),
                );
                if fill_c.is_some() || stroke_c.is_some() {
                    surface.draw_path(&path);
                }
            }
            true
        }
        VectorRenderKind::AccentBar => {
            draw_filled_rect(surface, b.x, b.y, b.w, b.h, theme.accent, 1.0);
            false
        }
        VectorRenderKind::StyledRect => {
            if let Some(fc) = shape.fill_hex.as_deref().and_then(Rgb8::from_hex) {
                draw_filled_rect(surface, b.x, b.y, b.w, b.h, fc, 1.0);
            }
            if let Some(sc) = shape.stroke_hex.as_deref().and_then(Rgb8::from_hex) {
                draw_stroked_rect(
                    surface,
                    b.x,
                    b.y,
                    b.w,
                    b.h,
                    shape.stroke_width_pt.max(0.75),
                    sc,
                );
            }
            true
        }
        VectorRenderKind::None => false,
    }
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
