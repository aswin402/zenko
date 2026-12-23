//! Standards-compliant ECMA-376 `.pptx` (PresentationML) compiler built directly over
//! `OoxmlArchive` + deterministic TrueType font-metric bounding-box auto-fitting (`layout_solver`).
//!
//! Zero external crates, zero regex, zero `.unwrap()`.

use crate::charts::render_chart_space_xml;
use crate::constants::{DocumentTheme, Rgb8, lookup_image_mime, ooxml_ns, resolve_theme};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::ir::{ZCraftBlock, parse_markdown_to_blocks};
use crate::media::{fit_image_contain_pt, load_embeddable_image};
use crate::ooxml::{OoxmlArchive, OoxmlArchiveView, XmlEvent, escape_xml, scan_xml_events};
use crate::slides::layout_solver::{
    SlideLayoutAudit, SlideOverflowDiag, check_shape_overlaps, fit_paragraphs_to_box,
};
use crate::slides::model::{
    ParsedShape, PptxCreateSpec, SlideAnimationKind, SlideAspect, SlideBox, SlideDiagramKind,
    SlideDiagramSpec, SlideLayoutKind, SlideSpec, SlideTableSpec, SlideTransitionKind, pt_to_emu,
};
use crate::pdf::inline::{InlineStyle, parse_inline_spans};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxBuildReceipt {
    pub bytes: usize,
    pub slide_count: usize,
    pub chart_count: usize,
    pub svg_elements_compiled: usize,
    pub images_embedded: usize,
    pub animations_count: usize,
    pub aspect: String,
    pub theme: String,
    pub notes_slides: usize,
    pub cloned_template: bool,
    pub layout_audit: SlideLayoutAudit,
}

fn hex_rgb(c: Rgb8) -> String {
    c.to_hex()
}

/// Converts Markdown into a structured sequence of `SlideSpec`s without regex.
/// Slides split on `---` dividers or top-level `#` / `##` headings.
pub fn markdown_to_slides(md: &str, default_title: Option<&str>) -> Vec<SlideSpec> {
    let blocks = parse_markdown_to_blocks(md);
    let mut slides: Vec<SlideSpec> = Vec::new();
    let mut cur = SlideSpec::default();
    let mut has_content = false;

    for block in blocks {
        match block {
            ZCraftBlock::Divider => {
                if has_content {
                    slides.push(std::mem::take(&mut cur));
                    has_content = false;
                }
            }
            ZCraftBlock::Heading { level, text } => {
                if has_content && level <= 2 {
                    slides.push(std::mem::take(&mut cur));
                }
                if cur.title.is_empty() {
                    cur.title = text;
                    if level == 1 && slides.is_empty() {
                        cur.layout = Some(SlideLayoutKind::Title);
                    }
                } else if cur.subtitle.is_none() {
                    cur.subtitle = Some(text);
                } else {
                    cur.bullets.push(text);
                }
                has_content = true;
            }
            ZCraftBlock::Paragraph { text, .. } => {
                if cur.subtitle.is_none()
                    && matches!(cur.layout, Some(SlideLayoutKind::Title))
                    && cur.bullets.is_empty()
                {
                    cur.subtitle = Some(text);
                } else {
                    cur.bullets.push(text);
                }
                has_content = true;
            }
            ZCraftBlock::BulletList { items } | ZCraftBlock::OrderedList { items } => {
                cur.bullets.extend(items);
                has_content = true;
            }
            ZCraftBlock::TaskList { items } => {
                for item in items {
                    let prefix = if item.checked { "✓ " } else { "○ " };
                    cur.bullets.push(format!("{prefix}{}", item.text));
                }
                has_content = true;
            }
            ZCraftBlock::Table { headers, rows, .. } => {
                cur.table = Some(SlideTableSpec { headers, rows });
                cur.layout = Some(SlideLayoutKind::Table);
                has_content = true;
            }
            ZCraftBlock::CodeBlock { language, code } => {
                cur.code = Some(code);
                cur.code_language = language;
                cur.layout = Some(SlideLayoutKind::Code);
                has_content = true;
            }
            ZCraftBlock::Callout { title, text } => {
                cur.quote = Some(text);
                cur.quote_author = title;
                if cur.bullets.is_empty() && cur.table.is_none() {
                    cur.layout = Some(SlideLayoutKind::Quote);
                }
                has_content = true;
            }
            ZCraftBlock::KeyValue { pairs } => {
                for (k, v) in pairs {
                    cur.metrics.push(crate::slides::model::SlideMetric {
                        label: k,
                        value: v,
                        delta: None,
                    });
                }
                cur.layout = Some(SlideLayoutKind::Metrics);
                has_content = true;
            }
            ZCraftBlock::Chart { chart } => {
                cur.chart = Some(chart);
                cur.layout = Some(SlideLayoutKind::Chart);
                has_content = true;
            }
            ZCraftBlock::Image { path, caption, .. } => {
                if cur.image.is_some() {
                    slides.push(std::mem::take(&mut cur));
                }
                if cur.title.is_empty()
                    && let Some(ref cap) = caption
                    && !cap.trim().is_empty()
                {
                    cur.title = cap.clone();
                }
                cur.image = Some(path);
                cur.image_caption = caption;
                cur.layout = Some(SlideLayoutKind::Image);
                has_content = true;
            }
            ZCraftBlock::QrCode { data, label, .. } => {
                cur.bullets.push(match label {
                    Some(lbl) => format!("{lbl}: {data}"),
                    None => format!("QR: {data}"),
                });
                has_content = true;
            }
            ZCraftBlock::Card { title, subtitle, blocks: inner, .. } => {
                if let Some(t) = title {
                    cur.bullets.push(format!("**{t}**"));
                }
                if let Some(sub) = subtitle {
                    cur.bullets.push(sub);
                }
                for child in inner {
                    if let ZCraftBlock::Paragraph { text, .. } = child {
                        cur.bullets.push(text);
                    }
                }
                has_content = true;
            }
            ZCraftBlock::Columns { columns, .. } => {
                if columns.len() == 2 && cur.left_items.is_empty() && cur.right_items.is_empty() {
                    for b in &columns[0] {
                        if let ZCraftBlock::Paragraph { text, .. } | ZCraftBlock::Heading { text, .. } = b {
                            cur.left_items.push(text.clone());
                        }
                    }
                    for b in &columns[1] {
                        if let ZCraftBlock::Paragraph { text, .. } | ZCraftBlock::Heading { text, .. } = b {
                            cur.right_items.push(text.clone());
                        }
                    }
                    cur.layout = Some(SlideLayoutKind::TwoColumn);
                    has_content = true;
                }
            }
            ZCraftBlock::Equation { latex, .. } => {
                cur.bullets.push(crate::math::latex_to_unicode(&latex));
                has_content = true;
            }
            ZCraftBlock::PageBreak => {
                if has_content {
                    slides.push(std::mem::take(&mut cur));
                    has_content = false;
                }
            }
        }
    }

    if has_content {
        slides.push(cur);
    }

    if slides.is_empty()
        && let Some(t) = default_title
        && !t.trim().is_empty()
    {
        slides.push(SlideSpec {
            layout: Some(SlideLayoutKind::Title),
            title: t.trim().to_string(),
            ..Default::default()
        });
    }
    slides
}

pub fn build_pptx_bytes(spec: &PptxCreateSpec) -> ZCraftResult<(Vec<u8>, PptxBuildReceipt)> {
    let resolved_spec: std::borrow::Cow<'_, PptxCreateSpec> = match spec.variables.as_ref() {
        Some(vars) => {
            let mut s = spec.clone();
            let apply_opt = |opt: &mut Option<String>| {
                if let Some(val) = opt.as_deref() {
                    *opt = Some(crate::template::render_template(val, vars).rendered);
                }
            };
            apply_opt(&mut s.title);
            apply_opt(&mut s.subtitle);
            apply_opt(&mut s.author);
            apply_opt(&mut s.markdown);
            for slide in &mut s.slides {
                slide.title = crate::template::render_template(&slide.title, vars).rendered;
                apply_opt(&mut slide.kicker);
                apply_opt(&mut slide.subtitle);
                apply_opt(&mut slide.notes);
                for b in &mut slide.bullets {
                    *b = crate::template::render_template(b, vars).rendered;
                }
            }
            std::borrow::Cow::Owned(s)
        }
        None => std::borrow::Cow::Borrowed(spec),
    };
    let spec = resolved_spec.as_ref();
    let mut slides = spec.slides.clone();
    if slides.is_empty()
        && let Some(ref md) = spec.markdown
    {
        slides = markdown_to_slides(md, spec.title.as_deref());
    }
    if slides.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "create_pptx requires at least one slide in `slides` or non-empty `markdown`",
            "Pass `slides: [{ \"title\": \"Deck Title\", \"bullets\": [...] }]` or `markdown`.",
        ));
    }

    let mut aspect = SlideAspect::parse(spec.aspect.as_deref());
    let theme = resolve_theme(spec.theme.as_deref());
    let fonts = FontBundle::load_system()?;

    let mut archive = OoxmlArchive::new();
    let mut media_exts: BTreeSet<String> = BTreeSet::new();
    let mut next_image_num = 1usize;
    let template_manifest = match spec.template_pptx.as_deref() {
        Some(tpl_bytes) => {
            let manifest = clone_template_masters_and_theme(
                tpl_bytes,
                &mut archive,
                &mut media_exts,
                &mut next_image_num,
            )?;
            if spec.aspect.is_none()
                && let Some(tpl_aspect) = manifest.detected_aspect
            {
                aspect = tpl_aspect;
            }
            Some(manifest)
        }
        None => None,
    };
    let slide_layout_rel_target = template_manifest
        .as_ref()
        .and_then(|m| m.first_layout_rel_target.as_deref())
        .unwrap_or("../slideLayouts/slideLayout1.xml");
    let slide_count = slides.len();
    let mut notes_indices: Vec<usize> = Vec::new();
    let mut next_chart_num = 1usize;
    let initial_image_num = next_image_num;
    let mut total_svg_elements = 0usize;
    let mut total_animations = 0usize;
    let mut total_auto_fitted = 0usize;
    let mut all_overflows: Vec<SlideOverflowDiag> = Vec::new();
    let mut all_overlaps = Vec::new();

    for (idx, slide_spec) in slides.iter().enumerate() {
        let slide_num = idx + 1;
        let has_notes = slide_spec
            .notes
            .as_deref()
            .is_some_and(|n| !n.trim().is_empty());
        let chart_num = slide_spec.chart.as_ref().map(|_| {
            let n = next_chart_num;
            next_chart_num += 1;
            n
        });
        let loaded_img = slide_spec
            .image
            .as_deref()
            .and_then(load_embeddable_image);
        let embedded_img_meta = if let Some(ref img) = loaded_img {
            let img_num = next_image_num;
            next_image_num += 1;
            let ext = img.format.ext();
            let file_name = format!("image{img_num}.{ext}");
            media_exts.insert(ext.to_string());
            archive.write_entry(&format!("ppt/media/{file_name}"), &img.bytes)?;
            Some((file_name, img.width_px, img.height_px))
        } else {
            None
        };
        let effective_transition = slide_spec.transition.or(spec.default_transition);
        let effective_animation = slide_spec.animation.or(spec.default_animation);

        let rendered = render_slide_xml(
            idx,
            slide_count,
            slide_spec,
            aspect,
            theme,
            &fonts,
            spec.author.as_deref(),
            spec.slide_numbers,
            chart_num.is_some(),
            embedded_img_meta
                .as_ref()
                .map(|(f, w, h)| (f.as_str(), *w, *h)),
            effective_transition,
            effective_animation,
        );
        total_auto_fitted += rendered.auto_fitted;
        total_svg_elements += rendered.svg_elements;
        total_animations += rendered.animations_count;
        all_overflows.extend(rendered.overflows);
        all_overlaps.extend(check_shape_overlaps(idx, &rendered.audit_shapes));

        archive.write_entry(
            &format!("ppt/slides/slide{slide_num}.xml"),
            rendered.xml.as_bytes(),
        )?;
        archive.write_entry(
            &format!("ppt/slides/_rels/slide{slide_num}.xml.rels"),
            render_slide_rels_with_layout(
                slide_layout_rel_target,
                has_notes,
                slide_num,
                chart_num,
                embedded_img_meta.as_ref().map(|(f, _, _)| f.as_str()),
            )
            .as_bytes(),
        )?;

        if let (Some(c_num), Some(chart_spec)) = (chart_num, slide_spec.chart.as_ref()) {
            let chart_xml = render_chart_space_xml(chart_spec, theme);
            archive.write_entry(&format!("ppt/charts/chart{c_num}.xml"), chart_xml.as_bytes())?;
        }

        if has_notes && let Some(ref notes) = slide_spec.notes {
            notes_indices.push(slide_num);
            archive.write_entry(
                &format!("ppt/notesSlides/notesSlide{slide_num}.xml"),
                render_notes_slide_xml(notes, slide_num).as_bytes(),
            )?;
            archive.write_entry(
                &format!("ppt/notesSlides/_rels/notesSlide{slide_num}.xml.rels"),
                render_notes_rels(slide_num).as_bytes(),
            )?;
        }
    }

    let chart_count = next_chart_num - 1;
    let images_embedded = next_image_num.saturating_sub(initial_image_num);
    let cloned_template = template_manifest.as_ref().is_some_and(|m| m.cloned);
    archive.write_entry(
        "[Content_Types].xml",
        render_content_types(
            slide_count,
            &notes_indices,
            chart_count,
            &media_exts,
            template_manifest.as_ref(),
        )
        .as_bytes(),
    )?;
    archive.write_entry("_rels/.rels", render_root_rels().as_bytes())?;
    archive.write_entry(
        "docProps/core.xml",
        render_core_props(spec.title.as_deref(), spec.author.as_deref()).as_bytes(),
    )?;
    archive.write_entry("docProps/app.xml", render_app_props(slide_count).as_bytes())?;
    archive.write_entry(
        "ppt/presentation.xml",
        render_presentation_xml(slide_count, aspect, template_manifest.as_ref()).as_bytes(),
    )?;
    archive.write_entry(
        "ppt/_rels/presentation.xml.rels",
        render_presentation_rels(slide_count, template_manifest.as_ref()).as_bytes(),
    )?;
    if !cloned_template {
        archive.write_entry("ppt/theme/theme1.xml", render_theme_xml(theme).as_bytes())?;
        archive.write_entry(
            "ppt/slideMasters/slideMaster1.xml",
            render_slide_master_xml(theme).as_bytes(),
        )?;
        archive.write_entry(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            render_slide_master_rels().as_bytes(),
        )?;
        archive.write_entry(
            "ppt/slideLayouts/slideLayout1.xml",
            render_slide_layout_xml().as_bytes(),
        )?;
        archive.write_entry(
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            render_slide_layout_rels().as_bytes(),
        )?;
    }

    let bytes = archive.to_bytes()?;
    let audit = SlideLayoutAudit {
        zero_overflows: all_overflows.is_empty(),
        zero_overlaps: all_overlaps.is_empty(),
        auto_fitted_count: total_auto_fitted,
        overflow_count: all_overflows.len(),
        overlap_count: all_overlaps.len(),
        overflows: all_overflows,
        overlaps: all_overlaps,
    };

    let byte_len = bytes.len();
    Ok((
        bytes,
        PptxBuildReceipt {
            bytes: byte_len,
            slide_count,
            chart_count,
            svg_elements_compiled: total_svg_elements,
            images_embedded,
            animations_count: total_animations,
            aspect: aspect.as_str().to_string(),
            theme: theme.id.to_string(),
            notes_slides: notes_indices.len(),
            cloned_template,
            layout_audit: audit,
        },
    ))
}

pub(crate) struct RenderedSlideXml {
    pub xml: String,
    pub auto_fitted: usize,
    pub svg_elements: usize,
    pub animations_count: usize,
    pub overflows: Vec<SlideOverflowDiag>,
    pub audit_shapes: Vec<ParsedShape>,
}

struct SlideCanvas<'a> {
    slide_index: usize,
    theme: &'a DocumentTheme,
    fonts: &'a FontBundle,
    shapes_xml: String,
    audit_shapes: Vec<ParsedShape>,
    overflows: Vec<SlideOverflowDiag>,
    auto_fitted: usize,
    svg_elements: usize,
    anim_targets: Vec<(u32, usize)>,
    next_id: u32,
}

impl<'a> SlideCanvas<'a> {
    fn new(slide_index: usize, theme: &'a DocumentTheme, fonts: &'a FontBundle) -> Self {
        Self {
            slide_index,
            theme,
            fonts,
            shapes_xml: String::new(),
            audit_shapes: Vec::new(),
            overflows: Vec::new(),
            auto_fitted: 0,
            svg_elements: 0,
            anim_targets: Vec::new(),
            next_id: 2,
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn emit_rect(&mut self, name: &str, bounds: SlideBox, fill: Rgb8, border: Option<Rgb8>) {
        let id = self.alloc_id();
        self.shapes_xml
            .push_str(&render_rect_xml(id, name, bounds, fill, border));
    }

    fn emit_table(&mut self, bounds: SlideBox, tbl: &SlideTableSpec) {
        let id = self.alloc_id();
        self.shapes_xml
            .push_str(&render_table_frame_xml(id, bounds, tbl, self.theme));
    }

    fn emit_chart_frame(&mut self, bounds: SlideBox, rid: &str, name: &str) {
        let id = self.alloc_id();
        self.shapes_xml
            .push_str(&render_chart_frame_xml(id, bounds, rid, name));
    }

    fn emit_picture(&mut self, bounds: SlideBox, rid: &str, name: &str) {
        let id = self.alloc_id();
        self.shapes_xml
            .push_str(&render_picture_xml(id, bounds, rid, name));
        self.anim_targets.push((id, 1));
    }

    fn emit_svg(&mut self, svg: &str, bounds: SlideBox) {
        let compiled = crate::slides::svg_compile::compile_svg_to_drawingml(
            svg,
            bounds,
            self.theme,
            &mut self.next_id,
        );
        self.shapes_xml.push_str(&compiled.shapes_xml);
        self.svg_elements += compiled.element_count;
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_textbox(
        &mut self,
        name: &str,
        bounds: SlideBox,
        role: FontRole,
        paragraphs: &[String],
        req_pt: f32,
        min_pt: f32,
        color: Rgb8,
        fill: Option<Rgb8>,
        border: Option<Rgb8>,
        align: &str,
        bold: bool,
        bullet_prefix: bool,
        is_title: bool,
    ) {
        let is_mono = matches!(role, FontRole::Mono);
        let display_paras: Vec<String> = paragraphs
            .iter()
            .map(|p| {
                if bullet_prefix && !p.trim_start().starts_with('•') {
                    format!("•  {p}")
                } else {
                    p.clone()
                }
            })
            .collect();

        let fit = fit_paragraphs_to_box(
            self.fonts,
            role,
            &display_paras,
            bounds,
            10.0,
            6.0,
            req_pt,
            min_pt,
            if is_mono { 1.22 } else { 1.26 },
            6.0,
            is_mono,
        );
        if fit.auto_fitted {
            self.auto_fitted += 1;
        }
        if fit.overflow_pt > 2.0 {
            self.overflows.push(SlideOverflowDiag {
                slide_index: self.slide_index,
                shape_name: name.to_string(),
                bounds_pt: bounds,
                requested_font_pt: req_pt,
                fitted_font_pt: fit.fitted_font_pt,
                overflow_pt: fit.overflow_pt,
                recommendation: format!(
                    "Slide {} (`{name}`) exceeds box height by {:.1}pt even at {:.1}pt; tighten text or split slide.",
                    self.slide_index + 1,
                    fit.overflow_pt,
                    fit.fitted_font_pt
                ),
            });
        }

        let id = self.alloc_id();
        self.shapes_xml.push_str(&render_shape_xml(
            id,
            name,
            bounds,
            &display_paras,
            fit.fitted_font_pt,
            color,
            self.theme.accent,
            fill,
            border,
            align,
            bold,
            is_mono,
        ));
        if matches!(
            name,
            "Body" | "LeftBody" | "RightBody" | "CodePanel" | "Quote" | "Takeaways"
        ) || name.starts_with("MetricCard")
            || name.starts_with("DiagramItem")
        {
            self.anim_targets.push((id, display_paras.len()));
        }
        self.audit_shapes.push(ParsedShape {
            shape_id: id,
            name: name.to_string(),
            bounds,
            is_title,
            is_mono,
            is_card: fill.is_some(),
            is_accent_fill: fill == Some(self.theme.accent),
            font_size_pt: fit.fitted_font_pt,
            paragraphs: display_paras,
            ..Default::default()
        });
    }

    fn emit_header(&mut self, spec: &SlideSpec, margin: f32, content_w: f32) {
        let title_y = if let Some(ref kicker) = spec.kicker {
            self.emit_textbox(
                "Kicker",
                SlideBox::new(margin, 22.0, content_w, 22.0),
                FontRole::Bold,
                std::slice::from_ref(kicker),
                11.0,
                9.0,
                self.theme.accent,
                None,
                None,
                "l",
                true,
                false,
                false,
            );
            46.0
        } else {
            32.0
        };

        self.emit_textbox(
            "Title",
            SlideBox::new(margin, title_y, content_w, 68.0),
            FontRole::Bold,
            std::slice::from_ref(&spec.title),
            28.0,
            16.0,
            self.theme.ink_primary,
            None,
            None,
            "l",
            true,
            false,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_smart_diagram(
    canvas: &mut SlideCanvas<'_>,
    diag: &SlideDiagramSpec,
    theme: &DocumentTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    if diag.items.is_empty() {
        return;
    }
    match diag.kind {
        SlideDiagramKind::Timeline => {
            let count = diag.items.len().clamp(1, 5);
            let gap = 16.0_f32;
            let col_w = (w - gap * ((count - 1) as f32)) / (count as f32);
            let rail_y = y + 36.0;
            canvas.emit_rect(
                "DiagramTimelineRail",
                SlideBox::new(x + 12.0, rail_y, (w - 24.0).max(20.0), 3.0),
                theme.accent,
                None,
            );
            for (i, item) in diag.items.iter().take(count).enumerate() {
                let cx = x + (i as f32) * (col_w + gap);
                // Numbered milestone pill sitting cleanly on the timeline rail
                let badge_w = 42.0_f32;
                canvas.emit_textbox(
                    &format!("DiagramBadge{i}"),
                    SlideBox::new(cx, rail_y - 16.0, badge_w, 32.0),
                    FontRole::Bold,
                    &[format!("{:02}", i + 1)],
                    13.0,
                    10.0,
                    theme.accent_on_fill,
                    Some(theme.accent),
                    None,
                    "ctr",
                    true,
                    false,
                    false,
                );
                let mut lines = vec![format!("**{}**", item.title)];
                if let Some(ref m) = item.metric {
                    lines.push(m.clone());
                }
                if let Some(ref d) = item.detail {
                    lines.push(d.clone());
                }
                canvas.emit_textbox(
                    &format!("DiagramItem{i}"),
                    SlideBox::new(cx, rail_y + 28.0, col_w, (h - 68.0).max(110.0)),
                    FontRole::Regular,
                    &lines,
                    14.0,
                    9.5,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    false,
                    false,
                    false,
                );
            }
        }
        SlideDiagramKind::Process => {
            let count = diag.items.len().clamp(1, 5);
            let arrow_gap = 22.0_f32;
            let step_w = (w - arrow_gap * ((count - 1) as f32)) / (count as f32);
            let card_y = y + 18.0;
            let card_h = (h - 36.0).max(140.0);
            for (i, item) in diag.items.iter().take(count).enumerate() {
                let cx = x + (i as f32) * (step_w + arrow_gap);
                canvas.emit_rect(
                    &format!("DiagramStepTop{i}"),
                    SlideBox::new(cx, card_y, step_w, 5.0),
                    theme.accent,
                    None,
                );
                let mut lines = vec![format!("**{:02}  {}**", i + 1, item.title)];
                if let Some(ref m) = item.metric {
                    lines.push(m.clone());
                }
                if let Some(ref d) = item.detail {
                    lines.push(d.clone());
                }
                canvas.emit_textbox(
                    &format!("DiagramItem{i}"),
                    SlideBox::new(cx, card_y + 7.0, step_w, card_h - 7.0),
                    FontRole::Regular,
                    &lines,
                    14.5,
                    9.5,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    false,
                    false,
                    false,
                );
                if i + 1 < count {
                    let ax = cx + step_w + 4.0;
                    let ay = card_y + card_h * 0.48;
                    canvas.emit_rect(
                        &format!("DiagramConn{i}"),
                        SlideBox::new(ax, ay, arrow_gap - 8.0, 3.0),
                        theme.accent,
                        None,
                    );
                }
            }
        }
        SlideDiagramKind::Funnel => {
            let count = diag.items.len().clamp(1, 6);
            let gap = 10.0_f32;
            let row_h = ((h - gap * ((count - 1) as f32)) / (count as f32)).clamp(38.0, 74.0);
            for (i, item) in diag.items.iter().take(count).enumerate() {
                let frac = if count <= 1 {
                    1.0
                } else {
                    1.0 - 0.52 * (i as f32 / (count - 1) as f32)
                };
                let bar_w = (w * frac).max(220.0);
                let bx = x + (w - bar_w) * 0.5;
                let by = y + (i as f32) * (row_h + gap);
                canvas.emit_rect(
                    &format!("DiagramFunnelBar{i}"),
                    SlideBox::new(bx, by, 5.0, row_h),
                    theme.accent,
                    None,
                );
                let mut summary = format!("**{}**", item.title);
                if let Some(ref m) = item.metric {
                    summary.push_str(&format!("   ·   {m}"));
                }
                let mut lines = vec![summary];
                if let Some(ref d) = item.detail {
                    lines.push(d.clone());
                }
                canvas.emit_textbox(
                    &format!("DiagramItem{i}"),
                    SlideBox::new(bx + 7.0, by, bar_w - 7.0, row_h),
                    FontRole::Regular,
                    &lines,
                    14.0,
                    9.5,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "ctr",
                    false,
                    false,
                    false,
                );
            }
        }
        SlideDiagramKind::Matrix2x2 => {
            let gap_x = 18.0_f32;
            let gap_y = 16.0_f32;
            let cell_w = (w - gap_x) * 0.5;
            let cell_h = (h - gap_y) * 0.5;
            for (i, item) in diag.items.iter().take(4).enumerate() {
                let col = i % 2;
                let row = i / 2;
                let cx = x + (col as f32) * (cell_w + gap_x);
                let cy = y + (row as f32) * (cell_h + gap_y);
                canvas.emit_rect(
                    &format!("DiagramQuadRail{i}"),
                    SlideBox::new(cx, cy, cell_w, 4.0),
                    if i == 0 { theme.accent } else { theme.border },
                    None,
                );
                let mut lines = vec![format!("**{}**", item.title)];
                if let Some(ref m) = item.metric {
                    lines.push(m.clone());
                }
                if let Some(ref d) = item.detail {
                    lines.push(d.clone());
                }
                canvas.emit_textbox(
                    &format!("DiagramItem{i}"),
                    SlideBox::new(cx, cy + 6.0, cell_w, cell_h - 6.0),
                    FontRole::Regular,
                    &lines,
                    14.5,
                    9.5,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    false,
                    false,
                    false,
                );
            }
        }
    }
}

pub(crate) fn render_slide_xml(
    slide_index: usize,
    total_slides: usize,
    spec: &SlideSpec,
    aspect: SlideAspect,
    theme: &DocumentTheme,
    fonts: &FontBundle,
    deck_author: Option<&str>,
    slide_numbers: bool,
    has_chart: bool,
    embedded_image: Option<(&str, u32, u32)>,
    transition: Option<SlideTransitionKind>,
    animation: Option<SlideAnimationKind>,
) -> RenderedSlideXml {
    let (sw, sh) = aspect.size_pt();
    let layout = spec.resolved_layout(slide_index);
    let mut canvas = SlideCanvas::new(slide_index, theme, fonts);

    // Subtle 4pt top accent stripe (strict 10% accent discipline)
    canvas.emit_rect("AccentTopBar", SlideBox::new(0.0, 0.0, sw, 4.0), theme.accent, None);

    let margin = 48.0_f32;
    let content_w = sw - 2.0 * margin;

    match layout {
        SlideLayoutKind::Title => {
            canvas.emit_rect(
                "AccentHeroRail",
                SlideBox::new(margin, 128.0, 6.0, 224.0),
                theme.accent,
                None,
            );
            if let Some(ref kicker) = spec.kicker {
                canvas.emit_textbox(
                    "Kicker",
                    SlideBox::new(margin + 24.0, 124.0, content_w - 24.0, 30.0),
                    FontRole::Bold,
                    std::slice::from_ref(kicker),
                    13.0,
                    10.0,
                    theme.accent,
                    None,
                    None,
                    "l",
                    true,
                    false,
                    false,
                );
            }
            canvas.emit_textbox(
                "Title",
                SlideBox::new(margin + 24.0, 158.0, content_w - 24.0, 130.0),
                FontRole::Bold,
                std::slice::from_ref(&spec.title),
                40.0,
                22.0,
                theme.ink_primary,
                None,
                None,
                "l",
                true,
                false,
                true,
            );
            if let Some(ref sub) = spec.subtitle {
                canvas.emit_textbox(
                    "Subtitle",
                    SlideBox::new(margin + 24.0, 294.0, content_w - 24.0, 76.0),
                    FontRole::Regular,
                    std::slice::from_ref(sub),
                    19.0,
                    12.0,
                    theme.ink_muted,
                    None,
                    None,
                    "l",
                    false,
                    false,
                    false,
                );
            }
            if let Some(author) = deck_author.filter(|a| !a.trim().is_empty()) {
                let meta = vec![author.to_string()];
                canvas.emit_textbox(
                    "AuthorMeta",
                    SlideBox::new(margin + 24.0, sh - 66.0, content_w * 0.65, 28.0),
                    FontRole::Regular,
                    &meta,
                    12.0,
                    10.0,
                    theme.ink_muted,
                    None,
                    None,
                    "l",
                    false,
                    false,
                    false,
                );
            }
        }
        SlideLayoutKind::Section => {
            canvas.emit_rect(
                "AccentSectionBar",
                SlideBox::new(margin, 200.0, 72.0, 5.0),
                theme.accent,
                None,
            );
            canvas.emit_textbox(
                "Title",
                SlideBox::new(margin, 218.0, content_w, 110.0),
                FontRole::Bold,
                std::slice::from_ref(&spec.title),
                36.0,
                20.0,
                theme.ink_primary,
                None,
                None,
                "l",
                true,
                false,
                true,
            );
            if let Some(ref sub) = spec.subtitle {
                canvas.emit_textbox(
                    "Subtitle",
                    SlideBox::new(margin, 336.0, content_w * 0.85, 68.0),
                    FontRole::Regular,
                    std::slice::from_ref(sub),
                    17.0,
                    12.0,
                    theme.ink_muted,
                    None,
                    None,
                    "l",
                    false,
                    false,
                    false,
                );
            }
        }
        SlideLayoutKind::Bullets => {
            canvas.emit_header(spec, margin, content_w);
            let body_box = SlideBox::new(margin, 128.0, content_w, sh - 184.0);
            let items = if spec.bullets.is_empty() {
                spec.subtitle.iter().cloned().collect::<Vec<_>>()
            } else {
                spec.bullets.clone()
            };
            if !items.is_empty() {
                canvas.emit_textbox(
                    "Body",
                    body_box,
                    FontRole::Regular,
                    &items,
                    18.0,
                    11.0,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    false,
                    true,
                    false,
                );
            }
        }
        SlideLayoutKind::TwoColumn => {
            canvas.emit_header(spec, margin, content_w);
            let gap = 22.0_f32;
            let col_w = (content_w - gap) * 0.5;
            let top_y = 128.0_f32;
            let col_h = sh - 184.0;

            let left_header = spec
                .left_title
                .clone()
                .unwrap_or_else(|| "Column A".to_string());
            canvas.emit_textbox(
                "LeftTitle",
                SlideBox::new(margin, top_y, col_w, 34.0),
                FontRole::Bold,
                std::slice::from_ref(&left_header),
                16.0,
                11.0,
                theme.accent,
                None,
                None,
                "l",
                true,
                false,
                false,
            );
            canvas.emit_textbox(
                "LeftBody",
                SlideBox::new(margin, top_y + 38.0, col_w, col_h - 38.0),
                FontRole::Regular,
                &spec.left_items,
                16.0,
                10.5,
                theme.ink_primary,
                Some(theme.surface),
                Some(theme.border),
                "l",
                false,
                true,
                false,
            );

            let right_x = margin + col_w + gap;
            let right_header = spec
                .right_title
                .clone()
                .unwrap_or_else(|| "Column B".to_string());
            canvas.emit_textbox(
                "RightTitle",
                SlideBox::new(right_x, top_y, col_w, 34.0),
                FontRole::Bold,
                std::slice::from_ref(&right_header),
                16.0,
                11.0,
                theme.accent,
                None,
                None,
                "l",
                true,
                false,
                false,
            );
            canvas.emit_textbox(
                "RightBody",
                SlideBox::new(right_x, top_y + 38.0, col_w, col_h - 38.0),
                FontRole::Regular,
                &spec.right_items,
                16.0,
                10.5,
                theme.ink_primary,
                Some(theme.surface),
                Some(theme.border),
                "l",
                false,
                true,
                false,
            );
        }
        SlideLayoutKind::Metrics => {
            canvas.emit_header(spec, margin, content_w);
            let count = spec.metrics.len().clamp(1, 4);
            let gap = 18.0_f32;
            let card_w = (content_w - gap * ((count - 1) as f32)) / (count as f32);
            let card_y = 148.0_f32;
            let card_h = 188.0_f32;

            for (i, metric) in spec.metrics.iter().take(4).enumerate() {
                let cx = margin + (i as f32) * (card_w + gap);
                canvas.emit_rect(
                    &format!("BgMetricBar{i}"),
                    SlideBox::new(cx, card_y, card_w, 4.0),
                    theme.accent,
                    None,
                );
                let mut lines = vec![metric.label.clone(), metric.value.clone()];
                if let Some(ref d) = metric.delta {
                    lines.push(d.clone());
                }
                canvas.emit_textbox(
                    &format!("MetricCard{i}"),
                    SlideBox::new(cx, card_y + 6.0, card_w, card_h - 6.0),
                    FontRole::Bold,
                    &lines,
                    22.0,
                    11.0,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    true,
                    false,
                    false,
                );
            }
            if !spec.bullets.is_empty() {
                canvas.emit_textbox(
                    "Takeaways",
                    SlideBox::new(
                        margin,
                        card_y + card_h + 20.0,
                        content_w,
                        sh - (card_y + card_h + 72.0),
                    ),
                    FontRole::Regular,
                    &spec.bullets,
                    15.0,
                    10.5,
                    theme.ink_muted,
                    None,
                    None,
                    "l",
                    false,
                    true,
                    false,
                );
            }
        }
        SlideLayoutKind::Table => {
            canvas.emit_header(spec, margin, content_w);
            if let Some(ref tbl) = spec.table {
                canvas.emit_table(SlideBox::new(margin, 130.0, content_w, sh - 186.0), tbl);
            }
        }
        SlideLayoutKind::Chart => {
            canvas.emit_header(spec, margin, content_w);
            let chart_name = spec
                .chart
                .as_ref()
                .and_then(|c| c.title.as_deref())
                .unwrap_or("DataChart");
            if has_chart {
                if spec.bullets.is_empty() {
                    canvas.emit_chart_frame(
                        SlideBox::new(margin, 128.0, content_w, sh - 184.0),
                        "rIdChart1",
                        chart_name,
                    );
                } else {
                    let gap = 20.0_f32;
                    let chart_w = (content_w - gap) * 0.64;
                    let side_w = content_w - gap - chart_w;
                    canvas.emit_chart_frame(
                        SlideBox::new(margin, 128.0, chart_w, sh - 184.0),
                        "rIdChart1",
                        chart_name,
                    );
                    canvas.emit_textbox(
                        "Body",
                        SlideBox::new(margin + chart_w + gap, 128.0, side_w, sh - 184.0),
                        FontRole::Regular,
                        &spec.bullets,
                        15.0,
                        10.0,
                        theme.ink_primary,
                        Some(theme.surface),
                        Some(theme.border),
                        "l",
                        false,
                        true,
                        false,
                    );
                }
            }
        }
        SlideLayoutKind::SvgCanvas => {
            canvas.emit_header(spec, margin, content_w);
            if let Some(ref svg_src) = spec.svg {
                if spec.bullets.is_empty() {
                    canvas.emit_svg(svg_src, SlideBox::new(margin, 128.0, content_w, sh - 184.0));
                } else {
                    let gap = 20.0_f32;
                    let svg_w = (content_w - gap) * 0.65;
                    let side_w = content_w - gap - svg_w;
                    canvas.emit_svg(svg_src, SlideBox::new(margin, 128.0, svg_w, sh - 184.0));
                    canvas.emit_textbox(
                        "Body",
                        SlideBox::new(margin + svg_w + gap, 128.0, side_w, sh - 184.0),
                        FontRole::Regular,
                        &spec.bullets,
                        15.0,
                        10.0,
                        theme.ink_primary,
                        Some(theme.surface),
                        Some(theme.border),
                        "l",
                        false,
                        true,
                        false,
                    );
                }
            }
        }
        SlideLayoutKind::Image => {
            canvas.emit_header(spec, margin, content_w);
            let caption_opt = spec
                .image_caption
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let frame_h = sh - if caption_opt.is_some() { 214.0 } else { 184.0 };
            let frame = if spec.bullets.is_empty() {
                SlideBox::new(margin, 128.0, content_w, frame_h)
            } else {
                let gap = 20.0_f32;
                let img_w = (content_w - gap) * 0.62;
                let side_w = content_w - gap - img_w;
                canvas.emit_textbox(
                    "Body",
                    SlideBox::new(margin + img_w + gap, 128.0, side_w, sh - 184.0),
                    FontRole::Regular,
                    &spec.bullets,
                    15.0,
                    10.0,
                    theme.ink_primary,
                    Some(theme.surface),
                    Some(theme.border),
                    "l",
                    false,
                    true,
                    false,
                );
                SlideBox::new(margin, 128.0, img_w, frame_h)
            };

            if let Some((media_file, w_px, h_px)) = embedded_image {
                let (draw_w, draw_h) = fit_image_contain_pt(w_px, h_px, frame.w, frame.h);
                let ix = frame.x + (frame.w - draw_w) * 0.5;
                let iy = frame.y + (frame.h - draw_h) * 0.5;
                canvas.emit_picture(SlideBox::new(ix, iy, draw_w, draw_h), "rIdImg1", media_file);
            } else {
                let fallback = vec![format!(
                    "[Image: {}]",
                    caption_opt
                        .or(spec.image.as_deref())
                        .unwrap_or("unavailable")
                )];
                canvas.emit_textbox(
                    "ImagePlaceholder",
                    frame,
                    FontRole::Regular,
                    &fallback,
                    14.0,
                    10.0,
                    theme.ink_muted,
                    Some(theme.surface),
                    Some(theme.border),
                    "ctr",
                    false,
                    false,
                    false,
                );
            }

            if let Some(cap) = caption_opt {
                let cap_lines = vec![cap.to_string()];
                canvas.emit_textbox(
                    "ImageCaption",
                    SlideBox::new(frame.x, frame.y + frame.h + 8.0, frame.w, 26.0),
                    FontRole::Regular,
                    &cap_lines,
                    11.5,
                    9.0,
                    theme.ink_muted,
                    None,
                    None,
                    "ctr",
                    false,
                    false,
                    false,
                );
            }
        }
        SlideLayoutKind::Diagram => {
            canvas.emit_header(spec, margin, content_w);
            if let Some(ref diag) = spec.diagram {
                render_smart_diagram(&mut canvas, diag, theme, margin, 128.0, content_w, sh - 184.0);
            }
        }
        SlideLayoutKind::Code => {
            canvas.emit_header(spec, margin, content_w);
            let code_lines: Vec<String> = spec
                .code
                .as_deref()
                .unwrap_or("")
                .lines()
                .map(ToOwned::to_owned)
                .collect();
            let code_h = if spec.bullets.is_empty() {
                sh - 184.0
            } else {
                (sh - 196.0) * 0.65
            };
            canvas.emit_textbox(
                "CodePanel",
                SlideBox::new(margin, 128.0, content_w, code_h),
                FontRole::Mono,
                &code_lines,
                13.0,
                8.5,
                theme.ink_primary,
                Some(theme.surface),
                Some(theme.border),
                "l",
                false,
                false,
                false,
            );
            if !spec.bullets.is_empty() {
                canvas.emit_textbox(
                    "CodeNotes",
                    SlideBox::new(margin, 140.0 + code_h, content_w, sh - (196.0 + code_h)),
                    FontRole::Regular,
                    &spec.bullets,
                    14.5,
                    10.0,
                    theme.ink_muted,
                    None,
                    None,
                    "l",
                    false,
                    true,
                    false,
                );
            }
        }
        SlideLayoutKind::Quote => {
            canvas.emit_rect(
                "AccentQuoteRail",
                SlideBox::new(margin, 140.0, 6.0, 230.0),
                theme.accent,
                None,
            );
            let quote_text = spec.quote.clone().unwrap_or_else(|| spec.title.clone());
            canvas.emit_textbox(
                "Quote",
                SlideBox::new(margin + 28.0, 142.0, content_w - 28.0, 190.0),
                FontRole::Bold,
                std::slice::from_ref(&quote_text),
                28.0,
                14.0,
                theme.ink_primary,
                None,
                None,
                "l",
                true,
                false,
                true,
            );
            if let Some(ref attr) = spec.quote_author {
                let line = format!("— {attr}");
                canvas.emit_textbox(
                    "Attribution",
                    SlideBox::new(margin + 28.0, 342.0, content_w - 28.0, 42.0),
                    FontRole::Regular,
                    std::slice::from_ref(&line),
                    15.0,
                    11.0,
                    theme.accent,
                    None,
                    None,
                    "l",
                    false,
                    false,
                    false,
                );
            }
        }
    }

    if slide_numbers {
        let num_str = format!("{} / {}", slide_index + 1, total_slides);
        canvas.emit_textbox(
            "FooterSlideNum",
            SlideBox::new(sw - margin - 72.0, sh - 38.0, 72.0, 22.0),
            FontRole::Regular,
            std::slice::from_ref(&num_str),
            10.5,
            9.0,
            theme.ink_muted,
            None,
            None,
            "r",
            false,
            false,
            false,
        );
    }

    let transition_xml = transition.map(render_transition_xml).unwrap_or_default();
    let (timing_xml, animations_count) = match animation {
        Some(anim) if !canvas.anim_targets.is_empty() => {
            render_timing_xml(anim, &canvas.anim_targets, spec.animate_by_paragraph)
        }
        _ => (String::new(), 0),
    };
    let bg_hex = hex_rgb(theme.page_bg);
    let xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:cSld>"#,
            r#"<p:bg><p:bgPr><a:solidFill><a:srgbClr val="{bg_hex}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#,
            r#"<p:spTree>"#,
            r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
            r#"<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
            r#"{shapes_xml}"#,
            r#"</p:spTree></p:cSld>"#,
            r#"<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>"#,
            r#"{transition_xml}{timing_xml}"#,
            r#"</p:sld>"#
        ),
        bg_hex = bg_hex,
        shapes_xml = canvas.shapes_xml,
        transition_xml = transition_xml,
        timing_xml = timing_xml
    );

    RenderedSlideXml {
        xml,
        auto_fitted: canvas.auto_fitted,
        svg_elements: canvas.svg_elements,
        animations_count,
        overflows: canvas.overflows,
        audit_shapes: canvas.audit_shapes,
    }
}

/// Emits standards-compliant ECMA-376 `<p:timing>` entrance animations targeting content shapes
/// (or individual paragraphs when `by_paragraph == true`).
fn render_timing_xml(
    anim: SlideAnimationKind,
    targets: &[(u32, usize)],
    by_paragraph: bool,
) -> (String, usize) {
    let (preset_id, preset_subtype) = anim.ecma_preset();
    let dur_ms = match anim {
        SlideAnimationKind::Appear => "1",
        SlideAnimationKind::Fade => "500",
        SlideAnimationKind::FlyIn | SlideAnimationKind::Wipe => "600",
    };

    let mut next_tn_id = 3u32;
    let mut steps_xml = String::new();
    let mut anim_count = 0usize;

    let mut push_step = |spid: u32, para_idx: Option<usize>| {
        let par1 = next_tn_id;
        let par2 = next_tn_id + 1;
        let par3 = next_tn_id + 2;
        let set_id = next_tn_id + 3;
        let eff_id = next_tn_id + 4;
        next_tn_id += 5;
        anim_count += 1;

        let tgt_xml = match para_idx {
            Some(pi) => format!(
                r#"<p:spTgt spid="{spid}"><p:txEl><p:pRg st="{pi}" end="{pi}"/></p:txEl></p:spTgt>"#
            ),
            None => format!(r#"<p:spTgt spid="{spid}"/>"#),
        };
        let eff_xml = match anim {
            SlideAnimationKind::Appear => String::new(),
            SlideAnimationKind::Fade => format!(
                r#"<p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="{eff_id}" dur="{dur_ms}"/><p:tgtEl>{tgt_xml}</p:tgtEl></p:cBhvr></p:animEffect>"#
            ),
            SlideAnimationKind::FlyIn => format!(
                r#"<p:animEffect transition="in" filter="slide(fromBottom)"><p:cBhvr><p:cTn id="{eff_id}" dur="{dur_ms}"/><p:tgtEl>{tgt_xml}</p:tgtEl></p:cBhvr></p:animEffect>"#
            ),
            SlideAnimationKind::Wipe => format!(
                r#"<p:animEffect transition="in" filter="wipe(right)"><p:cBhvr><p:cTn id="{eff_id}" dur="{dur_ms}"/><p:tgtEl>{tgt_xml}</p:tgtEl></p:cBhvr></p:animEffect>"#
            ),
        };

        steps_xml.push_str(&format!(
            concat!(
                r#"<p:par><p:cTn id="{par1}" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst>"#,
                r#"<p:par><p:cTn id="{par2}" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>"#,
                r#"<p:par><p:cTn id="{par3}" presetID="{preset_id}" presetClass="entr" presetSubtype="{preset_subtype}" fill="hold" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>"#,
                r#"<p:set><p:cBhvr><p:cTn id="{set_id}" dur="1" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst></p:cTn><p:tgtEl>{tgt_xml}</p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set>"#,
                r#"{eff_xml}"#,
                r#"</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"#
            ),
            par1 = par1,
            par2 = par2,
            par3 = par3,
            preset_id = preset_id,
            preset_subtype = preset_subtype,
            set_id = set_id,
            tgt_xml = tgt_xml,
            eff_xml = eff_xml,
        ));
    };

    for &(spid, para_count) in targets {
        if by_paragraph && para_count > 1 {
            for pi in 0..para_count {
                push_step(spid, Some(pi));
            }
        } else {
            push_step(spid, None);
        }
    }

    let xml = format!(
        concat!(
            r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst>"#,
            r#"<p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{steps_xml}</p:childTnLst></p:cTn>"#,
            r#"<p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst>"#,
            r#"<p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst>"#,
            r#"</p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#
        ),
        steps_xml = steps_xml,
    );
    (xml, anim_count)
}

fn render_rect_xml(
    id: u32,
    name: &str,
    bounds: SlideBox,
    fill: Rgb8,
    border: Option<Rgb8>,
) -> String {
    let x = pt_to_emu(bounds.x);
    let y = pt_to_emu(bounds.y);
    let cx = pt_to_emu(bounds.w);
    let cy = pt_to_emu(bounds.h);
    let fill_hex = hex_rgb(fill);
    let ln_xml = match border {
        Some(b) => format!(r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:ln>"#, hex_rgb(b)),
        None => r#"<a:ln><a:noFill/></a:ln>"#.to_string(),
    };
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
            r#"<a:solidFill><a:srgbClr val="{fill_hex}"/></a:solidFill>{ln_xml}</p:spPr></p:sp>"#
        ),
        id = id,
        name = escape_xml(name),
        x = x,
        y = y,
        cx = cx,
        cy = cy,
        fill_hex = fill_hex,
        ln_xml = ln_xml,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_shape_xml(
    id: u32,
    name: &str,
    bounds: SlideBox,
    paragraphs: &[String],
    font_pt: f32,
    color: Rgb8,
    accent: Rgb8,
    fill: Option<Rgb8>,
    border: Option<Rgb8>,
    align: &str,
    bold: bool,
    is_mono: bool,
) -> String {
    let x = pt_to_emu(bounds.x);
    let y = pt_to_emu(bounds.y);
    let cx = pt_to_emu(bounds.w);
    let cy = pt_to_emu(bounds.h);
    let sz_hundredths = (font_pt * 100.0).round() as u32;
    let color_hex = hex_rgb(color);
    let accent_hex = hex_rgb(accent);
    let font_face = if is_mono {
        "Liberation Mono"
    } else {
        "Liberation Sans"
    };
    let bold_attr = if bold { r#" b="1""# } else { "" };

    let fill_xml = match fill {
        Some(f) => format!(r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#, hex_rgb(f)),
        None => r#"<a:noFill/>"#.to_string(),
    };
    let border_xml = match border {
        Some(b) => format!(r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:ln>"#, hex_rgb(b)),
        None => r#"<a:ln><a:noFill/></a:ln>"#.to_string(),
    };

    let mut paras_xml = String::new();
    for p in paragraphs {
        if is_mono {
            paras_xml.push_str(&format!(
                concat!(
                    r#"<a:p><a:pPr algn="{align}"><a:spcAft><a:spcPts val="600"/></a:spcAft></a:pPr>"#,
                    r#"<a:r><a:rPr lang="en-US" sz="{sz}"{bold_attr} dirty="0">"#,
                    r#"<a:solidFill><a:srgbClr val="{color_hex}"/></a:solidFill>"#,
                    r#"<a:latin typeface="{font_face}"/></a:rPr>"#,
                    r#"<a:t>{text}</a:t></a:r></a:p>"#
                ),
                align = align,
                sz = sz_hundredths,
                bold_attr = bold_attr,
                color_hex = color_hex,
                font_face = font_face,
                text = escape_xml(p),
            ));
        } else {
            let spans = parse_inline_spans(
                p,
                InlineStyle {
                    bold,
                    ..Default::default()
                },
            );
            let mut runs_xml = String::new();
            for sp in spans {
                let b_a = if sp.style.bold { r#" b="1""# } else { "" };
                let i_a = if sp.style.italic { r#" i="1""# } else { "" };
                let u_a = if sp.style.link_url.is_some() {
                    r#" u="sng""#
                } else {
                    ""
                };
                let s_a = if sp.style.strike {
                    r#" strike="sngStrike""#
                } else {
                    ""
                };
                let r_face = if sp.style.code {
                    "Liberation Mono"
                } else {
                    font_face
                };
                let r_color = if sp.style.code || sp.style.link_url.is_some() {
                    accent_hex.as_str()
                } else {
                    color_hex.as_str()
                };
                let r_sz = if sp.style.code {
                    sz_hundredths.saturating_sub(150).max(800)
                } else {
                    sz_hundredths
                };
                runs_xml.push_str(&format!(
                    r#"<a:r><a:rPr lang="en-US" sz="{r_sz}"{b_a}{i_a}{u_a}{s_a} dirty="0"><a:solidFill><a:srgbClr val="{r_color}"/></a:solidFill><a:latin typeface="{r_face}"/></a:rPr><a:t>{}</a:t></a:r>"#,
                    escape_xml(&sp.text)
                ));
            }
            if runs_xml.is_empty() {
                runs_xml.push_str(r#"<a:endParaRPr lang="en-US"/>"#);
            }
            paras_xml.push_str(&format!(
                r#"<a:p><a:pPr algn="{align}"><a:spcAft><a:spcPts val="600"/></a:spcAft></a:pPr>{runs_xml}</a:p>"#
            ));
        }
    }
    if paras_xml.is_empty() {
        paras_xml.push_str(r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#);
    }

    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 3500"/></a:avLst></a:prstGeom>"#,
            r#"{fill_xml}{border_xml}</p:spPr>"#,
            r#"<p:txBody><a:bodyPr wrap="square" lIns="127000" tIns="76200" rIns="127000" bIns="76200" anchor="t"><a:noAutofit/></a:bodyPr>"#,
            r#"<a:lstStyle/>{paras_xml}</p:txBody></p:sp>"#
        ),
        id = id,
        name = escape_xml(name),
        x = x,
        y = y,
        cx = cx,
        cy = cy,
        fill_xml = fill_xml,
        border_xml = border_xml,
        paras_xml = paras_xml,
    )
}

fn render_table_frame_xml(
    id: u32,
    bounds: SlideBox,
    table: &SlideTableSpec,
    theme: &DocumentTheme,
) -> String {
    let col_count = table
        .headers
        .len()
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(1))
        .max(1);
    let col_w_emu = pt_to_emu(bounds.w / col_count as f32);
    let total_rows = table.rows.len() + usize::from(!table.headers.is_empty());
    let row_h_emu = pt_to_emu((bounds.h / total_rows.max(1) as f32).clamp(24.0, 44.0));

    let mut grid_cols = String::new();
    for _ in 0..col_count {
        grid_cols.push_str(&format!(r#"<a:gridCol w="{col_w_emu}"/>"#));
    }

    let ink = hex_rgb(theme.ink_primary);
    let surface = hex_rgb(theme.surface);
    let surface_alt = hex_rgb(theme.surface_alt);
    let accent = hex_rgb(theme.accent);
    let accent_fg = hex_rgb(theme.accent_on_fill);

    let mut rows_xml = String::new();
    if !table.headers.is_empty() {
        rows_xml.push_str(&format!(r#"<a:tr h="{row_h_emu}">"#));
        for c in 0..col_count {
            let text = table.headers.get(c).map(String::as_str).unwrap_or("");
            rows_xml.push_str(&render_table_cell_xml(text, &accent, &accent_fg, 1300, true));
        }
        rows_xml.push_str("</a:tr>");
    }

    for (r_idx, row) in table.rows.iter().enumerate() {
        let fill = if r_idx % 2 == 1 { &surface_alt } else { &surface };
        rows_xml.push_str(&format!(r#"<a:tr h="{row_h_emu}">"#));
        for c in 0..col_count {
            let text = row.get(c).map(String::as_str).unwrap_or("");
            rows_xml.push_str(&render_table_cell_xml(text, fill, &ink, 1200, false));
        }
        rows_xml.push_str("</a:tr>");
    }

    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="DataTable"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">"#,
            r#"<a:tbl><a:tblPr firstRow="1" bandRow="1"/><a:tblGrid>{grid_cols}</a:tblGrid>{rows_xml}</a:tbl>"#,
            r#"</a:graphicData></a:graphic></p:graphicFrame>"#
        ),
        id = id,
        x = pt_to_emu(bounds.x),
        y = pt_to_emu(bounds.y),
        cx = pt_to_emu(bounds.w),
        cy = pt_to_emu(bounds.h),
        grid_cols = grid_cols,
        rows_xml = rows_xml,
    )
}

fn render_table_cell_xml(
    text: &str,
    fill_hex: &str,
    ink_hex: &str,
    sz: u32,
    bold: bool,
) -> String {
    let bold_attr = if bold { r#" b="1""# } else { "" };
    format!(
        concat!(
            r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="{sz}"{bold_attr}>"#,
            r#"<a:solidFill><a:srgbClr val="{ink_hex}"/></a:solidFill><a:latin typeface="Liberation Sans"/></a:rPr>"#,
            r#"<a:t>{text}</a:t></a:r></a:p></a:txBody>"#,
            r#"<a:tcPr anchor="ctr"><a:solidFill><a:srgbClr val="{fill_hex}"/></a:solidFill></a:tcPr></a:tc>"#
        ),
        sz = sz,
        bold_attr = bold_attr,
        ink_hex = ink_hex,
        text = escape_xml(text),
        fill_hex = fill_hex,
    )
}

fn render_chart_frame_xml(id: u32, bounds: SlideBox, rid: &str, name: &str) -> String {
    format!(
        concat!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="{name}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
            r#"<p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></p:xfrm>"#,
            r#"<a:graphic><a:graphicData uri="{ns_chart}">"#,
            r#"<c:chart xmlns:c="{ns_chart}" xmlns:r="{doc_rels}" r:id="{rid}"/>"#,
            r#"</a:graphicData></a:graphic></p:graphicFrame>"#
        ),
        id = id,
        name = escape_xml(name),
        x = pt_to_emu(bounds.x),
        y = pt_to_emu(bounds.y),
        cx = pt_to_emu(bounds.w),
        cy = pt_to_emu(bounds.h),
        ns_chart = ooxml_ns::NS_DRAWINGML_CHART,
        doc_rels = ooxml_ns::NS_DOC_RELS,
        rid = escape_xml(rid),
    )
}

fn render_picture_xml(id: u32, bounds: SlideBox, rid: &str, name: &str) -> String {
    format!(
        concat!(
            r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="{name}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>"#,
            r#"<p:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#
        ),
        id = id,
        name = escape_xml(name),
        rid = escape_xml(rid),
        x = pt_to_emu(bounds.x),
        y = pt_to_emu(bounds.y),
        cx = pt_to_emu(bounds.w),
        cy = pt_to_emu(bounds.h),
    )
}

fn render_transition_xml(kind: SlideTransitionKind) -> String {
    match kind {
        SlideTransitionKind::Fade => r#"<p:transition spd="med"><p:fade/></p:transition>"#.to_string(),
        SlideTransitionKind::Push => r#"<p:transition spd="med"><p:push dir="l"/></p:transition>"#.to_string(),
        SlideTransitionKind::Wipe => r#"<p:transition spd="med"><p:wipe dir="l"/></p:transition>"#.to_string(),
        SlideTransitionKind::Cut => r#"<p:transition spd="fast"><p:cut/></p:transition>"#.to_string(),
        SlideTransitionKind::Split => r#"<p:transition spd="med"><p:split orient="horz" dir="out"/></p:transition>"#.to_string(),
        SlideTransitionKind::Morph => format!(
            concat!(
                r#"<mc:AlternateContent xmlns:mc="{mc}">"#,
                r#"<mc:Choice xmlns:p159="{p159}" Requires="p159">"#,
                r#"<p:transition spd="med"><p159:morph option="byObject"/></p:transition>"#,
                r#"</mc:Choice><mc:Fallback><p:transition spd="med"><p:fade/></p:transition></mc:Fallback></mc:AlternateContent>"#
            ),
            mc = ooxml_ns::NS_MARKUP_COMPAT,
            p159 = ooxml_ns::NS_PRESENTATIONML_2015_MORPH,
        ),
    }
}

pub(crate) fn render_slide_rels(
    has_notes: bool,
    slide_num: usize,
    chart_num: Option<usize>,
    image_file: Option<&str>,
) -> String {
    render_slide_rels_with_layout(
        "../slideLayouts/slideLayout1.xml",
        has_notes,
        slide_num,
        chart_num,
        image_file,
    )
}

fn render_slide_rels_with_layout(
    layout_target: &str,
    has_notes: bool,
    slide_num: usize,
    chart_num: Option<usize>,
    image_file: Option<&str>,
) -> String {
    let notes_rel = if has_notes {
        format!(
            r#"<Relationship Id="rId2" Type="{}" Target="../notesSlides/notesSlide{slide_num}.xml"/>"#,
            ooxml_ns::REL_TYPE_NOTES_SLIDE
        )
    } else {
        String::new()
    };
    let chart_rel = match chart_num {
        Some(cn) => format!(
            r#"<Relationship Id="rIdChart1" Type="{}" Target="../charts/chart{cn}.xml"/>"#,
            ooxml_ns::REL_TYPE_CHART
        ),
        None => String::new(),
    };
    let image_rel = match image_file {
        Some(file) => format!(
            r#"<Relationship Id="rIdImg1" Type="{}" Target="../media/{}"/>"#,
            ooxml_ns::REL_TYPE_IMAGE,
            escape_xml(file)
        ),
        None => String::new(),
    };
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="{pkg_rels}">"#,
            r#"<Relationship Id="rId1" Type="{rel_layout}" Target="{layout_target}"/>"#,
            r#"{notes_rel}{chart_rel}{image_rel}</Relationships>"#
        ),
        pkg_rels = ooxml_ns::NS_PKG_RELS,
        rel_layout = ooxml_ns::REL_TYPE_SLIDE_LAYOUT,
        layout_target = escape_xml(layout_target),
        notes_rel = notes_rel,
        chart_rel = chart_rel,
        image_rel = image_rel,
    )
}

pub(crate) fn render_notes_slide_xml(notes: &str, slide_num: usize) -> String {
    let mut paras = String::new();
    for line in notes.lines() {
        paras.push_str(&format!(
            r#"<a:p><a:r><a:rPr lang="en-US" sz="1200"/><a:t>{}</a:t></a:r></a:p>"#,
            escape_xml(line)
        ));
    }
    if paras.is_empty() {
        paras.push_str(r#"<a:p><a:endParaRPr lang="en-US"/></a:p>"#);
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:cSld><p:spTree>"#,
            r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>"#,
            r#"<p:grpSpPr/>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Notes {slide_num}"/><p:cNvSpPr txBox="1"/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paras}</p:txBody></p:sp>"#,
            r#"</p:spTree></p:cSld></p:notes>"#
        ),
        slide_num = slide_num,
        paras = paras
    )
}

pub(crate) fn render_notes_rels(slide_num: usize) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{slide_num}.xml"/>"#,
            r#"</Relationships>"#
        ),
        slide_num = slide_num
    )
}

struct ClonedTemplateManifest {
    cloned: bool,
    master_paths: Vec<String>,
    layout_paths: Vec<String>,
    theme_paths: Vec<String>,
    first_layout_rel_target: Option<String>,
    detected_aspect: Option<SlideAspect>,
}

/// Clones corporate SlideMasters, SlideLayouts, Themes, and any master/layout-referenced media
/// byte-for-byte from a template `.pptx` while keeping all OPC relationships & Content_Types valid.
fn clone_template_masters_and_theme(
    tpl_bytes: &[u8],
    archive: &mut OoxmlArchive,
    media_exts: &mut BTreeSet<String>,
    next_image_num: &mut usize,
) -> ZCraftResult<ClonedTemplateManifest> {
    let tpl = OoxmlArchiveView::from_bytes(tpl_bytes)?;
    let mut master_paths = Vec::new();
    let mut layout_paths = Vec::new();
    let mut theme_paths = Vec::new();
    let mut rels_paths = Vec::new();

    for name in tpl.entry_names() {
        if name.starts_with("ppt/slideMasters/") {
            if name.ends_with(".xml") && !name.contains("/_rels/") {
                master_paths.push(name.clone());
            } else if name.ends_with(".rels") {
                rels_paths.push(name.clone());
            }
        } else if name.starts_with("ppt/slideLayouts/") {
            if name.ends_with(".xml") && !name.contains("/_rels/") {
                layout_paths.push(name.clone());
            } else if name.ends_with(".rels") {
                rels_paths.push(name.clone());
            }
        } else if name.starts_with("ppt/theme/") {
            if name.ends_with(".xml") && !name.contains("/_rels/") {
                theme_paths.push(name.clone());
            } else if name.ends_with(".rels") {
                rels_paths.push(name.clone());
            }
        }
    }

    if master_paths.is_empty() || layout_paths.is_empty() {
        return Err(ZCraftError::format(
            "template PPTX is missing `ppt/slideMasters/` or `ppt/slideLayouts/`",
            "Pass a valid `.pptx` deck as `template_path`.",
        ));
    }

    master_paths.sort();
    layout_paths.sort();
    theme_paths.sort();
    rels_paths.sort();

    // Detect aspect ratio from template presentation.xml if present
    let detected_aspect = tpl
        .read_entry_utf8("ppt/presentation.xml")
        .ok()
        .and_then(|pres| {
            for ev in scan_xml_events(&pres) {
                if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
                    && crate::word::inspect::local_name(name) == "sldSz"
                {
                    let cx = crate::word::inspect::extract_xml_attr(attrs_raw, "cx")
                        .and_then(|v| v.parse::<i64>().ok())?;
                    let cy = crate::word::inspect::extract_xml_attr(attrs_raw, "cy")
                        .and_then(|v| v.parse::<i64>().ok())?;
                    if cy > 0 {
                        let ratio = cx as f64 / cy as f64;
                        return Some(if ratio < 1.5 {
                            SlideAspect::Standard4x3
                        } else {
                            SlideAspect::Widescreen16x9
                        });
                    }
                }
            }
            None
        });

    let mut referenced_media: BTreeSet<String> = BTreeSet::new();
    for path in master_paths
        .iter()
        .chain(layout_paths.iter())
        .chain(theme_paths.iter())
    {
        if let Ok(raw) = tpl.read_entry(path) {
            archive.write_entry(path, &raw)?;
        }
    }
    for rpath in &rels_paths {
        if let Ok(raw_utf8) = tpl.read_entry_utf8(rpath) {
            for ev in scan_xml_events(&raw_utf8) {
                if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
                    && crate::word::inspect::local_name(name) == "Relationship"
                    && let Some(target) = crate::word::inspect::extract_xml_attr(attrs_raw, "Target")
                {
                    let clean = target.trim().replace('\\', "/");
                    if let Some(rest) = clean.strip_prefix("../media/") {
                        referenced_media.insert(format!("ppt/media/{rest}"));
                    } else if let Some(rest) = clean.strip_prefix("/ppt/media/") {
                        referenced_media.insert(format!("ppt/media/{rest}"));
                    } else if let Some(rest) = clean.strip_prefix("media/") {
                        referenced_media.insert(format!("ppt/media/{rest}"));
                    }
                }
            }
            archive.write_entry(rpath, raw_utf8.as_bytes())?;
        }
    }

    let mut max_tpl_img_num = 0usize;
    for media_path in &referenced_media {
        if let Ok(raw) = tpl.read_entry(media_path) {
            archive.write_entry(media_path, &raw)?;
            if let Some(ext) = media_path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
                media_exts.insert(ext);
            }
            if let Some(rest) = media_path.strip_prefix("ppt/media/image")
                && let Some((n_str, _)) = rest.split_once('.')
                && let Ok(n) = n_str.parse::<usize>()
            {
                max_tpl_img_num = max_tpl_img_num.max(n);
            }
        }
    }
    *next_image_num = (*next_image_num).max(max_tpl_img_num + 1);

    // Prefer a blank layout if named, else first cloned slideLayout
    let chosen_layout = layout_paths
        .iter()
        .find(|p| {
            tpl.read_entry_utf8(p)
                .ok()
                .is_some_and(|xml| xml.contains(r#"type="blank""#))
        })
        .or_else(|| layout_paths.first())
        .cloned();
    let first_layout_rel_target = chosen_layout.map(|p| {
        p.strip_prefix("ppt/")
            .map_or(p.clone(), |r| format!("../{r}"))
    });

    Ok(ClonedTemplateManifest {
        cloned: true,
        master_paths,
        layout_paths,
        theme_paths,
        first_layout_rel_target,
        detected_aspect,
    })
}

fn render_content_types(
    slide_count: usize,
    notes_indices: &[usize],
    chart_count: usize,
    media_exts: &BTreeSet<String>,
    template: Option<&ClonedTemplateManifest>,
) -> String {
    let mut overrides = String::new();
    if let Some(tpl) = template.filter(|m| m.cloned) {
        for p in &tpl.master_paths {
            overrides.push_str(&format!(
                r#"<Override PartName="/{p}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#
            ));
        }
        for p in &tpl.layout_paths {
            overrides.push_str(&format!(
                r#"<Override PartName="/{p}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#
            ));
        }
        for p in &tpl.theme_paths {
            overrides.push_str(&format!(
                r#"<Override PartName="/{p}" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#
            ));
        }
    } else {
        overrides.push_str(concat!(
            r#"<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>"#,
            r#"<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#,
            r#"<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#,
        ));
    }
    for i in 1..=slide_count {
        overrides.push_str(&format!(
            r#"<Override PartName="/ppt/slides/slide{i}.xml" ContentType="{}"/>"#,
            ooxml_ns::CT_SLIDE
        ));
    }
    for &n in notes_indices {
        overrides.push_str(&format!(
            r#"<Override PartName="/ppt/notesSlides/notesSlide{n}.xml" ContentType="{}"/>"#,
            ooxml_ns::CT_NOTES_SLIDE
        ));
    }
    for c in 1..=chart_count {
        overrides.push_str(&format!(
            r#"<Override PartName="/ppt/charts/chart{c}.xml" ContentType="{}"/>"#,
            ooxml_ns::CT_CHART
        ));
    }
    let mut media_defaults = String::new();
    for ext in media_exts {
        if let Some(mime) = lookup_image_mime(ext) {
            media_defaults.push_str(&format!(
                r#"<Default Extension="{ext}" ContentType="{mime}"/>"#
            ));
        }
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"{media_defaults}"#,
            r#"<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>"#,
            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
            r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#,
            r#"{overrides}</Types>"#
        ),
        media_defaults = media_defaults,
        overrides = overrides
    )
}

fn render_root_rels() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>"#,
        r#"</Relationships>"#
    )
    .to_string()
}

fn render_core_props(title: Option<&str>, author: Option<&str>) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
            r#"<dc:title>{title}</dc:title><dc:creator>{author}</dc:creator></cp:coreProperties>"#
        ),
        title = escape_xml(title.unwrap_or("Zenko Presentation")),
        author = escape_xml(author.unwrap_or("Zenko ZCraft")),
    )
}

fn render_app_props(slide_count: usize) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
            r#"<Application>Zenko ZCraft</Application><Slides>{slide_count}</Slides></Properties>"#
        ),
        slide_count = slide_count
    )
}

fn render_presentation_xml(
    slide_count: usize,
    aspect: SlideAspect,
    template: Option<&ClonedTemplateManifest>,
) -> String {
    let (cx, cy) = aspect.size_emu();
    let sz_type = match aspect {
        SlideAspect::Widescreen16x9 => "screen16x9",
        SlideAspect::Standard4x3 => "screen4x3",
    };
    let master_count = template
        .filter(|m| m.cloned)
        .map_or(1, |m| m.master_paths.len().max(1));
    let mut master_ids = String::new();
    for i in 0..master_count {
        master_ids.push_str(&format!(
            r#"<p:sldMasterId id="{}" r:id="rIdM{}"/>"#,
            2_147_483_648u64 + (i as u64),
            i + 1
        ));
    }
    let mut sld_ids = String::new();
    for i in 1..=slide_count {
        sld_ids.push_str(&format!(
            r#"<p:sldId id="{}" r:id="rIdS{i}"/>"#,
            255 + i
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:sldMasterIdLst>{master_ids}</p:sldMasterIdLst>"#,
            r#"<p:sldIdLst>{sld_ids}</p:sldIdLst>"#,
            r#"<p:sldSz cx="{cx}" cy="{cy}" type="{sz_type}"/>"#,
            r#"<p:notesSz cx="6858000" cy="9144000"/>"#,
            r#"</p:presentation>"#
        ),
        master_ids = master_ids,
        sld_ids = sld_ids,
        cx = cx,
        cy = cy,
        sz_type = sz_type,
    )
}

fn render_presentation_rels(
    slide_count: usize,
    template: Option<&ClonedTemplateManifest>,
) -> String {
    let mut rels = String::new();
    if let Some(tpl) = template.filter(|m| m.cloned) {
        for (i, mp) in tpl.master_paths.iter().enumerate() {
            let target = mp.strip_prefix("ppt/").unwrap_or(mp);
            rels.push_str(&format!(
                r#"<Relationship Id="rIdM{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="{}"/>"#,
                i + 1,
                escape_xml(target)
            ));
        }
        for (i, tp) in tpl.theme_paths.iter().enumerate() {
            let target = tp.strip_prefix("ppt/").unwrap_or(tp);
            rels.push_str(&format!(
                r#"<Relationship Id="rIdT{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="{}"/>"#,
                i + 1,
                escape_xml(target)
            ));
        }
    } else {
        rels.push_str(concat!(
            r#"<Relationship Id="rIdM1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
            r#"<Relationship Id="rIdT1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#
        ));
    }
    for i in 1..=slide_count {
        rels.push_str(&format!(
            r#"<Relationship Id="rIdS{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{i}.xml"/>"#
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"{rels}</Relationships>"#
        ),
        rels = rels
    )
}

fn render_theme_xml(theme: &DocumentTheme) -> String {
    let bg = hex_rgb(theme.page_bg);
    let surface = hex_rgb(theme.surface);
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    let accent = hex_rgb(theme.accent);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{label}">"#,
            r#"<a:themeElements>"#,
            r#"<a:clrScheme name="Zenko603010">"#,
            r#"<a:dk1><a:srgbClr val="{ink}"/></a:dk1><a:lt1><a:srgbClr val="{bg}"/></a:lt1>"#,
            r#"<a:dk2><a:srgbClr val="{muted}"/></a:dk2><a:lt2><a:srgbClr val="{surface}"/></a:lt2>"#,
            r#"<a:accent1><a:srgbClr val="{accent}"/></a:accent1><a:accent2><a:srgbClr val="{muted}"/></a:accent2>"#,
            r#"<a:accent3><a:srgbClr val="{surface}"/></a:accent3><a:accent4><a:srgbClr val="{ink}"/></a:accent4>"#,
            r#"<a:accent5><a:srgbClr val="{accent}"/></a:accent5><a:accent6><a:srgbClr val="{muted}"/></a:accent6>"#,
            r#"<a:hlink><a:srgbClr val="{accent}"/></a:hlink><a:folHlink><a:srgbClr val="{muted}"/></a:folHlink>"#,
            r#"</a:clrScheme>"#,
            r#"<a:fontScheme name="ZenkoFonts"><a:majorFont><a:latin typeface="Liberation Sans"/></a:majorFont><a:minorFont><a:latin typeface="Liberation Sans"/></a:minorFont></a:fontScheme>"#,
            r#"<a:fmtScheme name="ZenkoFmt"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>"#,
            r#"</a:themeElements></a:theme>"#
        ),
        label = escape_xml(theme.label),
        ink = ink,
        bg = bg,
        muted = muted,
        surface = surface,
        accent = accent,
    )
}

fn render_slide_master_xml(theme: &DocumentTheme) -> String {
    let bg = hex_rgb(theme.page_bg);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="{bg}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#,
            r#"<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>"#,
            r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#,
            r#"<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>"#,
            r#"</p:sldMaster>"#
        ),
        bg = bg
    )
}

fn render_slide_master_rels() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>"#,
        r#"</Relationships>"#
    )
    .to_string()
}

fn render_slide_layout_xml() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank">"#,
        r#"<p:cSld name="ZenkoBlank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>"#,
        r#"<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>"#,
        r#"</p:sldLayout>"#
    )
    .to_string()
}

fn render_slide_layout_rels() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>"#,
        r#"</Relationships>"#
    )
    .to_string()
}
