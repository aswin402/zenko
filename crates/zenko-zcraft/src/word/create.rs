//! Standards-compliant ECMA-376 `.docx` compiler built directly on `OoxmlArchive` (zero extra deps).
//!
//! Emits clean OOXML with:
//! - Strict 60/30/10 theme styling (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`)
//! - Real `word/styles.xml` (Heading1–4 with `keepNext`), `word/numbering.xml` (bullet + decimal lists)
//! - Exact DXA (twips = pt * 20) page geometry, margins, dual-width table grid + cell widths (`w:tblGrid` + `w:tcW`)
//! - Optional running header (`word/header1.xml`) and native `PAGE` / `NUMPAGES` footer (`word/footer1.xml`)

use crate::constants::{
    DEFAULT_MARGIN_PT, DocumentTheme, QR_INK_DARK, QR_QUIET_LIGHT, Rgb8, lookup_image_mime,
    ooxml_ns, resolve_page_size, resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{CellAlign, ZCraftBlock, parse_markdown_to_blocks_rich};
use crate::math::{latex_to_omml, split_first_inline_math};
use crate::media::{
    EmbeddedRasterImage, fit_image_no_upscale_pt, load_embeddable_image, parse_raster_image_bytes,
};
use crate::ooxml::{OoxmlArchive, escape_xml};
use crate::pdf::inline::{InlineStyle, parse_inline_spans};
use crate::qr::{encode_qr_matrix, qr_matrix_to_png};
use crate::slides::model::pt_to_emu;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxCreateSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub header_text: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub page_size: Option<String>,
    #[serde(default = "default_true")]
    pub page_numbers: bool,
    /// Emit a native Word `TOC \o "1-3" \h \z \u` field + `updateFields` setting
    #[serde(default)]
    pub toc: bool,
    #[serde(default)]
    pub markdown: Option<String>,
    #[serde(default)]
    pub blocks: Vec<ZCraftBlock>,
    #[serde(default)]
    pub variables: Option<serde_json::Value>,
}

fn default_true() -> bool {
    true
}

impl Default for DocxCreateSpec {
    fn default() -> Self {
        Self {
            title: None,
            subtitle: None,
            author: None,
            subject: None,
            header_text: None,
            theme: None,
            page_size: None,
            page_numbers: true,
            toc: false,
            markdown: None,
            blocks: Vec::new(),
            variables: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxBuildReceipt {
    pub bytes: usize,
    pub blocks_rendered: usize,
    pub theme: String,
    pub page_size: String,
    pub has_header: bool,
    pub has_footer: bool,
    pub has_toc: bool,
    pub hyperlinks_count: usize,
    pub footnotes_count: usize,
    pub images_embedded: usize,
}

#[derive(Default)]
struct DocxRichState {
    hyperlinks: Vec<(String, String)>,
    footnote_ids: BTreeMap<String, u32>,
    footnotes: Vec<(u32, String)>,
    /// `(rId, target_rel_to_word, raw_bytes)` e.g. `("rIdImg1", "media/image1.png", ...)`
    images: Vec<(String, String, Vec<u8>)>,
    media_exts: BTreeSet<String>,
}

impl DocxRichState {
    fn register_link(&mut self, url: &str) -> String {
        if let Some((existing_id, _)) = self.hyperlinks.iter().find(|(_, u)| u == url) {
            return existing_id.clone();
        }
        let rid = format!("rIdLink{}", self.hyperlinks.len() + 1);
        self.hyperlinks.push((rid.clone(), url.to_string()));
        rid
    }

    fn register_image(&mut self, img: EmbeddedRasterImage) -> (u32, String, String) {
        let num = (self.images.len() + 1) as u32;
        let ext = img.format.ext();
        let file_name = format!("image{num}.{ext}");
        let rel_target = format!("media/{file_name}");
        let rid = format!("rIdImg{num}");
        self.media_exts.insert(ext.to_string());
        self.images.push((rid.clone(), rel_target, img.bytes));
        (num, rid, file_name)
    }
}

pub fn build_docx_bytes(spec: &DocxCreateSpec) -> ZCraftResult<(Vec<u8>, DocxBuildReceipt)> {
    let resolved_spec: std::borrow::Cow<'_, DocxCreateSpec> = match spec.variables.as_ref() {
        Some(vars) => {
            let mut s = spec.clone();
            let apply = |opt: &mut Option<String>| {
                if let Some(val) = opt.as_deref() {
                    *opt = Some(crate::template::render_template(val, vars).rendered);
                }
            };
            apply(&mut s.title);
            apply(&mut s.subtitle);
            apply(&mut s.author);
            apply(&mut s.subject);
            apply(&mut s.header_text);
            apply(&mut s.markdown);
            std::borrow::Cow::Owned(s)
        }
        None => std::borrow::Cow::Borrowed(spec),
    };
    let spec = resolved_spec.as_ref();
    let theme = resolve_theme(spec.theme.as_deref());
    let page = resolve_page_size(spec.page_size.as_deref().unwrap_or("letter")).ok_or_else(|| {
        ZCraftError::invalid_arg(
            format!("unknown page_size `{}`", spec.page_size.as_deref().unwrap_or("")),
            "Supported presets: `letter`, `a4`, `legal`, `a5`, `letter_landscape`, `a4_landscape`.",
        )
    })?;

    let mut state = DocxRichState::default();
    let mut blocks = spec.blocks.clone();
    if let Some(md) = spec.markdown.as_deref().filter(|s| !s.trim().is_empty()) {
        let (parsed_blocks, parsed_footnotes) = parse_markdown_to_blocks_rich(md);
        blocks.extend(parsed_blocks);
        for (label, text) in parsed_footnotes {
            let wid = (state.footnotes.len() + 1) as u32;
            state.footnote_ids.insert(label, wid);
            state.footnotes.push((wid, text));
        }
    }

    let page_w_dxa = pt_to_dxa(page.width_pt);
    let page_h_dxa = pt_to_dxa(page.height_pt);
    let margin_dxa = pt_to_dxa(DEFAULT_MARGIN_PT);
    let content_w_dxa = page_w_dxa.saturating_sub(margin_dxa * 2).max(2880);

    let has_header = spec
        .header_text
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_footer = spec.page_numbers;

    let mut body = String::with_capacity(8192);
    render_cover_banner(&mut body, spec, theme);
    if spec.toc {
        render_word_toc_field(&mut body, theme);
    }
    for block in &blocks {
        render_block(&mut body, block, theme, content_w_dxa, &mut state);
    }

    let has_footnotes = !state.footnotes.is_empty();
    let has_settings = spec.toc;

    let mut sect_refs = String::new();
    if has_header {
        sect_refs.push_str(r#"<w:headerReference w:type="default" r:id="rId3"/>"#);
    }
    if has_footer {
        sect_refs.push_str(r#"<w:footerReference w:type="default" r:id="rId4"/>"#);
    }
    let orient_attr = match page.width_pt > page.height_pt {
        true => r#" w:orient="landscape""#,
        false => "",
    };
    let page_bg_xml = match theme.paint_page_bg {
        true => format!(r#"<w:background w:color="{}"/>"#, hex_rgb(theme.page_bg)),
        false => String::new(),
    };

    let document_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:wp="{ns_wp}" xmlns:a="{ns_a}" xmlns:pic="{ns_pic}" xmlns:m="{ns_m}">"#,
            "{page_bg_xml}<w:body>{body}",
            r#"<w:sectPr>{sect_refs}<w:pgSz w:w="{page_w_dxa}" w:h="{page_h_dxa}"{orient_attr}/>"#,
            r#"<w:pgMar w:top="{margin_dxa}" w:right="{margin_dxa}" w:bottom="{margin_dxa}" w:left="{margin_dxa}" w:header="720" w:footer="720" w:gutter="0"/>"#,
            r#"</w:sectPr></w:body></w:document>"#
        ),
        ns_wp = ooxml_ns::NS_WP_DRAWING,
        ns_a = ooxml_ns::NS_DRAWINGML_MAIN,
        ns_pic = ooxml_ns::NS_DRAWINGML_PIC,
        ns_m = ooxml_ns::NS_OFFICE_MATH,
        page_bg_xml = page_bg_xml,
        body = body,
        sect_refs = sect_refs,
        page_w_dxa = page_w_dxa,
        page_h_dxa = page_h_dxa,
        orient_attr = orient_attr,
        margin_dxa = margin_dxa,
    );

    let mut archive = OoxmlArchive::new();
    archive.write_entry(
        "[Content_Types].xml",
        content_types_xml(
            has_header,
            has_footer,
            has_footnotes,
            has_settings,
            &state.media_exts,
        )
        .as_bytes(),
    )?;
    archive.write_entry("_rels/.rels", root_rels_xml().as_bytes())?;
    archive.write_entry("docProps/core.xml", core_props_xml(spec).as_bytes())?;
    archive.write_entry("docProps/app.xml", APP_PROPS_XML.as_bytes())?;
    archive.write_entry("word/document.xml", document_xml.as_bytes())?;
    archive.write_entry(
        "word/_rels/document.xml.rels",
        document_rels_xml(
            has_header,
            has_footer,
            has_footnotes,
            has_settings,
            &state.hyperlinks,
            &state.images,
        )
        .as_bytes(),
    )?;
    archive.write_entry("word/styles.xml", styles_xml(theme).as_bytes())?;
    archive.write_entry("word/numbering.xml", numbering_xml(theme).as_bytes())?;
    if has_header {
        let hdr = header_xml(spec.header_text.as_deref().unwrap_or(""), theme);
        archive.write_entry("word/header1.xml", hdr.as_bytes())?;
    }
    if has_footer {
        let ftr = footer_xml(theme);
        archive.write_entry("word/footer1.xml", ftr.as_bytes())?;
    }
    if has_footnotes {
        archive.write_entry(
            "word/footnotes.xml",
            footnotes_xml(&state.footnotes, theme).as_bytes(),
        )?;
    }
    if has_settings {
        archive.write_entry("word/settings.xml", SETTINGS_UPDATE_FIELDS_XML.as_bytes())?;
    }
    for (_, rel_target, img_bytes) in &state.images {
        archive.write_entry(&format!("word/{rel_target}"), img_bytes)?;
    }

    let bytes = archive.to_bytes()?;
    let receipt = DocxBuildReceipt {
        bytes: bytes.len(),
        blocks_rendered: blocks.len(),
        theme: theme.id.to_string(),
        page_size: page.id.to_string(),
        has_header,
        has_footer,
        has_toc: spec.toc,
        hyperlinks_count: state.hyperlinks.len(),
        footnotes_count: state.footnotes.len(),
        images_embedded: state.images.len(),
    };
    Ok((bytes, receipt))
}

fn render_word_toc_field(out: &mut String, theme: &DocumentTheme) {
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    let accent = hex_rgb(theme.accent);
    out.push_str(&format!(
        concat!(
            r#"<w:p><w:pPr><w:keepNext/><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="4" w:color="{accent}"/></w:pBdr><w:spacing w:before="160" w:after="100"/></w:pPr>"#,
            r#"<w:r><w:rPr><w:b/><w:color w:val="{ink}"/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr><w:t>Table of Contents</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:spacing w:after="200"/></w:pPr>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/></w:r>"#,
            r#"<w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h \z \u </w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:rPr><w:i/><w:color w:val="{muted}"/><w:sz w:val="19"/></w:rPr><w:t>Update fields in Word/LibreOffice to refresh page numbers.</w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        ),
        accent = accent,
        ink = ink,
        muted = muted,
    ));
}

/// Renders inline Markdown (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[label](url)`,
/// `[^fn]`) into native OOXML `<w:r>` / `<w:hyperlink>` / `<w:footnoteReference>` elements.
fn render_rich_runs_xml(
    text: &str,
    base: InlineStyle,
    default_color: &str,
    sz_half_pt: u32,
    theme: &DocumentTheme,
    state: &mut DocxRichState,
) -> String {
    // Emit native inline ECMA-376 OMML (`<m:oMath>`) for inline `$...$` equations
    if let Some((before, latex, after)) = split_first_inline_math(text) {
        let mut combined = String::with_capacity(text.len() * 2 + 64);
        if !before.is_empty() {
            combined.push_str(&render_rich_runs_xml_plain(
                before,
                base.clone(),
                default_color,
                sz_half_pt,
                theme,
                state,
            ));
        }
        combined.push_str(&latex_to_omml(latex, false));
        if !after.is_empty() {
            combined.push_str(&render_rich_runs_xml(
                after,
                base,
                default_color,
                sz_half_pt,
                theme,
                state,
            ));
        }
        return combined;
    }
    render_rich_runs_xml_plain(text, base, default_color, sz_half_pt, theme, state)
}

fn render_rich_runs_xml_plain(
    text: &str,
    base: InlineStyle,
    default_color: &str,
    sz_half_pt: u32,
    theme: &DocumentTheme,
    state: &mut DocxRichState,
) -> String {
    let accent = hex_rgb(theme.accent);
    let surface = hex_rgb(theme.surface);
    let spans = parse_inline_spans(text, base);
    let mut out = String::with_capacity(text.len() + 64);

    for span in spans {
        if span.style.superscript
            && let Some(inner_id) = span
                .text
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
            && let Some(&wid) = state.footnote_ids.get(inner_id)
        {
            out.push_str(&format!(
                r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/><w:color w:val="{accent}"/><w:sz w:val="{sz_half_pt}"/></w:rPr><w:footnoteReference w:id="{wid}"/></w:r>"#
            ));
            continue;
        }

        let mut rpr = String::new();
        if span.style.bold {
            rpr.push_str("<w:b/>");
        }
        if span.style.italic {
            rpr.push_str("<w:i/>");
        }
        if span.style.strike {
            rpr.push_str("<w:strike/>");
        }
        if span.style.superscript {
            rpr.push_str(r#"<w:vertAlign w:val="superscript"/>"#);
        }
        if span.style.code {
            rpr.push_str(r#"<w:rFonts w:ascii="Liberation Mono" w:hAnsi="Liberation Mono" w:cs="Liberation Mono"/>"#);
            rpr.push_str(&format!(
                r#"<w:shd w:val="clear" w:color="auto" w:fill="{surface}"/>"#
            ));
        }

        let color = if span.style.link_url.is_some() {
            rpr.push_str(r#"<w:u w:val="single"/>"#);
            accent.as_str()
        } else {
            default_color
        };
        let sz = if span.style.code {
            sz_half_pt.saturating_sub(2).max(14)
        } else {
            sz_half_pt
        };
        rpr.push_str(&format!(
            r#"<w:color w:val="{color}"/><w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/>"#
        ));

        let run_xml = format!(
            r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
            escape_xml(&span.text)
        );

        if let Some(ref url) = span.style.link_url {
            let rid = state.register_link(url);
            out.push_str(&format!(
                r#"<w:hyperlink r:id="{rid}" w:history="1">{run_xml}</w:hyperlink>"#
            ));
        } else {
            out.push_str(&run_xml);
        }
    }
    out
}

fn render_cover_banner(out: &mut String, spec: &DocxCreateSpec, theme: &DocumentTheme) {
    let Some(title) = spec.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    let accent = hex_rgb(theme.accent);
    let border = hex_rgb(theme.border);

    out.push_str(&format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Title"/><w:pBdr><w:top w:val="single" w:sz="18" w:space="6" w:color="{accent}"/></w:pBdr><w:spacing w:after="100"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{ink}"/><w:sz w:val="44"/><w:szCs w:val="44"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
        escape_xml(title)
    ));

    if let Some(sub) = spec.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Subtitle"/><w:spacing w:after="100"/></w:pPr><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
            escape_xml(sub)
        ));
    }

    let mut meta_parts = Vec::new();
    if let Some(a) = spec.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        meta_parts.push(a);
    }
    if let Some(s) = spec.subject.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        meta_parts.push(s);
    }
    if !meta_parts.is_empty() {
        let joined = meta_parts.join("  ·  ");
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="8" w:color="{border}"/></w:pBdr><w:spacing w:after="240"/></w:pPr><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="18"/><w:szCs w:val="18"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
            escape_xml(&joined)
        ));
    }
}

fn render_block(
    out: &mut String,
    block: &ZCraftBlock,
    theme: &DocumentTheme,
    content_w_dxa: u32,
    state: &mut DocxRichState,
) {
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    let accent = hex_rgb(theme.accent);
    let surface = hex_rgb(theme.surface);
    let border = hex_rgb(theme.border);

    match block {
        ZCraftBlock::Heading { level, text } => {
            let lvl = (*level).clamp(1, 4);
            let style = format!("Heading{lvl}");
            let sz = match lvl {
                1 => 32,
                2 => 26,
                3 => 22,
                _ => 20,
            };
            let bdr = match lvl {
                1 => format!(
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="8" w:space="4" w:color="{accent}"/></w:pBdr>"#
                ),
                _ => String::new(),
            };
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="{style}"/><w:keepNext/>{bdr}<w:spacing w:before="220" w:after="100"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{ink}"/><w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                escape_xml(text)
            ));
        }
        ZCraftBlock::Paragraph {
            text,
            bold,
            italic,
            muted: is_muted,
        } => {
            let color = match is_muted {
                true => muted.as_str(),
                false => ink.as_str(),
            };
            let runs = render_rich_runs_xml(
                text,
                InlineStyle {
                    bold: *bold,
                    italic: *italic,
                    ..Default::default()
                },
                color,
                21,
                theme,
                state,
            );
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:spacing w:after="140" w:line="276" w:lineRule="auto"/></w:pPr>{runs}</w:p>"#
            ));
        }
        ZCraftBlock::BulletList { items } => {
            for item in items {
                let runs = render_rich_runs_xml(
                    item,
                    InlineStyle::default(),
                    &ink,
                    21,
                    theme,
                    state,
                );
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:after="80" w:line="264" w:lineRule="auto"/></w:pPr>{runs}</w:p>"#
                ));
            }
        }
        ZCraftBlock::OrderedList { items } => {
            for item in items {
                let runs = render_rich_runs_xml(
                    item,
                    InlineStyle::default(),
                    &ink,
                    21,
                    theme,
                    state,
                );
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr><w:spacing w:after="80" w:line="264" w:lineRule="auto"/></w:pPr>{runs}</w:p>"#
                ));
            }
        }
        ZCraftBlock::TaskList { items } => {
            for item in items {
                let mark = if item.checked { "☑ " } else { "☐ " };
                let mark_color = if item.checked { &accent } else { &muted };
                let runs = render_rich_runs_xml(
                    &item.text,
                    InlineStyle::default(),
                    &ink,
                    21,
                    theme,
                    state,
                );
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:ind w:left="360"/><w:spacing w:after="80" w:line="264" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{mark_color}"/><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr><w:t xml:space="preserve">{mark}</w:t></w:r>{runs}</w:p>"#
                ));
            }
        }
        ZCraftBlock::Callout { title, text } => {
            let mut inner = String::new();
            if let Some(t) = title.as_deref().filter(|s| !s.trim().is_empty()) {
                inner.push_str(&format!(
                    r#"<w:r><w:rPr><w:b/><w:color w:val="{accent}"/><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr><w:t xml:space="preserve">{}: </w:t></w:r>"#,
                    escape_xml(t)
                ));
            }
            inner.push_str(&render_rich_runs_xml(
                text,
                InlineStyle::default(),
                &ink,
                21,
                theme,
                state,
            ));
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="{surface}"/><w:pBdr><w:left w:val="single" w:sz="24" w:space="10" w:color="{accent}"/></w:pBdr><w:ind w:left="220" w:right="180"/><w:spacing w:before="120" w:after="160" w:line="276" w:lineRule="auto"/></w:pPr>{inner}</w:p>"#
            ));
        }
        ZCraftBlock::CodeBlock { language, code } => {
            if let Some(lang) = language.as_deref().filter(|s| !s.trim().is_empty()) {
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:keepNext/><w:spacing w:before="100" w:after="20"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{muted}"/><w:sz w:val="16"/><w:szCs w:val="16"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                    escape_xml(&lang.to_ascii_uppercase())
                ));
            }
            let lines: Vec<&str> = code.split('\n').collect();
            let mut runs = String::new();
            for (idx, line) in lines.iter().enumerate() {
                if idx > 0 {
                    runs.push_str("<w:r><w:br/></w:r>");
                }
                runs.push_str(&format!(
                    r#"<w:r><w:rPr><w:rFonts w:ascii="Liberation Mono" w:hAnsi="Liberation Mono" w:cs="Liberation Mono"/><w:color w:val="{ink}"/><w:sz w:val="18"/><w:szCs w:val="18"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
                    escape_xml(line)
                ));
            }
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="{surface}"/><w:pBdr><w:top w:val="single" w:sz="4" w:space="6" w:color="{border}"/><w:bottom w:val="single" w:sz="4" w:space="6" w:color="{border}"/><w:left w:val="single" w:sz="4" w:space="8" w:color="{border}"/><w:right w:val="single" w:sz="4" w:space="8" w:color="{border}"/></w:pBdr><w:ind w:left="140" w:right="140"/><w:spacing w:after="160" w:line="252" w:lineRule="auto"/></w:pPr>{runs}</w:p>"#
            ));
        }
        ZCraftBlock::KeyValue { pairs } => {
            if pairs.is_empty() {
                return;
            }
            let headers = vec!["Metric".to_string(), "Value".to_string()];
            let rows: Vec<Vec<String>> = pairs
                .iter()
                .map(|(k, v)| vec![k.clone(), v.clone()])
                .collect();
            render_table_xml(
                out,
                None,
                &headers,
                &rows,
                &[CellAlign::Left, CellAlign::Right],
                content_w_dxa,
                theme,
                state,
            );
        }
        ZCraftBlock::Table {
            caption,
            headers,
            rows,
            alignments,
        } => {
            render_table_xml(
                out,
                caption.as_deref(),
                headers,
                rows,
                alignments,
                content_w_dxa,
                theme,
                state,
            );
        }
        ZCraftBlock::Divider => {
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="{border}"/></w:pBdr><w:spacing w:before="100" w:after="140"/></w:pPr></w:p>"#
            ));
        }
        ZCraftBlock::PageBreak => {
            out.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        ZCraftBlock::Image {
            path,
            caption,
            max_width_pt,
            max_height_pt,
        } => {
            if let Some(img) = load_embeddable_image(path) {
                let content_w_pt = (content_w_dxa as f32 / 20.0).max(144.0);
                let lim_w = max_width_pt.unwrap_or(content_w_pt).clamp(36.0, content_w_pt);
                let lim_h = max_height_pt.unwrap_or(360.0).clamp(36.0, 640.0);
                let (draw_w_pt, draw_h_pt) =
                    fit_image_no_upscale_pt(img.width_px, img.height_px, lim_w, lim_h);
                emit_inline_image_xml(
                    out,
                    img,
                    draw_w_pt,
                    draw_h_pt,
                    caption.as_deref(),
                    &muted,
                    state,
                );
            } else {
                let label = caption.as_deref().unwrap_or(path);
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:after="120"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="{muted}"/><w:sz w:val="18"/></w:rPr><w:t>[Image: {}]</w:t></w:r></w:p>"#,
                    escape_xml(label)
                ));
            }
        }
        ZCraftBlock::QrCode {
            data,
            label,
            size_pt,
        } => {
            let dim = size_pt.unwrap_or(92.0).clamp(48.0, 220.0);
            if let Ok(qr) = encode_qr_matrix(data)
                && let Ok(png) = qr_matrix_to_png(&qr, 6, 4, QR_INK_DARK, QR_QUIET_LIGHT)
                && let Some(img) = parse_raster_image_bytes(&png)
            {
                emit_inline_image_xml(out, img, dim, dim, label.as_deref(), &muted, state);
            } else {
                out.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:after="120"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="{muted}"/><w:sz w:val="18"/></w:rPr><w:t>[QR: {}]</w:t></w:r></w:p>"#,
                    escape_xml(data)
                ));
            }
        }
        ZCraftBlock::Card {
            title,
            subtitle,
            accent_bar,
            blocks,
        } => {
            let inner_w_dxa = content_w_dxa.saturating_sub(360).max(1440);
            let mut inner = String::new();
            if let Some(t) = title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                inner.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:before="40" w:after="60"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{ink}"/><w:sz w:val="23"/><w:szCs w:val="23"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                    escape_xml(t)
                ));
            }
            if let Some(sub) = subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                inner.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:after="80"/></w:pPr><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="18"/><w:szCs w:val="18"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                    escape_xml(sub)
                ));
            }
            for child in blocks {
                render_block(&mut inner, child, theme, inner_w_dxa, state);
            }
            if !inner.ends_with("</w:p>") {
                inner.push_str("<w:p/>");
            }
            let left_bdr = if *accent_bar {
                format!(r#"<w:left w:val="single" w:sz="24" w:space="0" w:color="{accent}"/>"#)
            } else {
                format!(r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#)
            };
            out.push_str(&format!(
                concat!(
                    r#"<w:tbl><w:tblPr><w:tblW w:w="{content_w_dxa}" w:type="dxa"/>"#,
                    r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#,
                    r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#,
                    r#"{left_bdr}<w:right w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#,
                    r#"</w:tblBorders><w:tblCellMar><w:top w:w="120" w:type="dxa"/><w:left w:w="180" w:type="dxa"/>"#,
                    r#"<w:bottom w:w="120" w:type="dxa"/><w:right w:w="180" w:type="dxa"/></w:tblCellMar></w:tblPr>"#,
                    r#"<w:tblGrid><w:gridCol w:w="{content_w_dxa}"/></w:tblGrid>"#,
                    r#"<w:tr><w:trPr><w:cantSplit/></w:trPr><w:tc><w:tcPr><w:tcW w:w="{content_w_dxa}" w:type="dxa"/>"#,
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="{surface}"/></w:tcPr>{inner}</w:tc></w:tr></w:tbl>"#,
                    r#"<w:p><w:pPr><w:spacing w:after="100"/></w:pPr></w:p>"#
                ),
                content_w_dxa = content_w_dxa,
                border = border,
                left_bdr = left_bdr,
                surface = surface,
                inner = inner,
            ));
        }
        ZCraftBlock::Columns {
            columns,
            ratios,
            gap_pt,
        } => {
            if columns.is_empty() {
                return;
            }
            let n = columns.len().min(4);
            let mut weights = Vec::with_capacity(n);
            for i in 0..n {
                weights.push(ratios.get(i).copied().filter(|w| *w > 0.01).unwrap_or(1.0));
            }
            let sum_w: f32 = weights.iter().sum::<f32>().max(0.01);
            let half_gap_dxa = pt_to_dxa(gap_pt.unwrap_or(14.0).clamp(4.0, 48.0) * 0.5);
            let mut col_widths = Vec::with_capacity(n);
            let mut assigned = 0u32;
            for (i, w) in weights.iter().enumerate() {
                let cw = if i + 1 == n {
                    content_w_dxa.saturating_sub(assigned).max(720)
                } else {
                    let v = ((content_w_dxa as f32) * (*w / sum_w)).round() as u32;
                    v.max(720)
                };
                assigned = assigned.saturating_add(cw);
                col_widths.push(cw);
            }
            let mut grid = String::new();
            for &cw in &col_widths {
                grid.push_str(&format!(r#"<w:gridCol w:w="{cw}"/>"#));
            }
            out.push_str(&format!(
                concat!(
                    r#"<w:tbl><w:tblPr><w:tblW w:w="{content_w_dxa}" w:type="dxa"/>"#,
                    r#"<w:tblBorders><w:top w:val="none"/><w:bottom w:val="none"/><w:left w:val="none"/>"#,
                    r#"<w:right w:val="none"/><w:insideH w:val="none"/><w:insideV w:val="none"/></w:tblBorders>"#,
                    r#"</w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>"#
                ),
                content_w_dxa = content_w_dxa,
                grid = grid,
            ));
            for (col_idx, col_blocks) in columns.iter().take(n).enumerate() {
                let cw = col_widths[col_idx];
                let pad_l = if col_idx == 0 { 0 } else { half_gap_dxa };
                let pad_r = if col_idx + 1 == n { 0 } else { half_gap_dxa };
                let inner_w = cw.saturating_sub(pad_l + pad_r).max(720);
                let mut cell_xml = String::new();
                for child in col_blocks {
                    render_block(&mut cell_xml, child, theme, inner_w, state);
                }
                if !cell_xml.ends_with("</w:p>") {
                    cell_xml.push_str("<w:p/>");
                }
                out.push_str(&format!(
                    concat!(
                        r#"<w:tc><w:tcPr><w:tcW w:w="{cw}" w:type="dxa"/><w:vAlign w:val="top"/>"#,
                        r#"<w:tcMar><w:top w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/>"#,
                        r#"<w:left w:w="{pad_l}" w:type="dxa"/><w:right w:w="{pad_r}" w:type="dxa"/></w:tcMar></w:tcPr>"#,
                        r#"{cell_xml}</w:tc>"#
                    ),
                    cw = cw,
                    pad_l = pad_l,
                    pad_r = pad_r,
                    cell_xml = cell_xml,
                ));
            }
            out.push_str(r#"</w:tr></w:tbl><w:p><w:pPr><w:spacing w:after="100"/></w:pPr></w:p>"#);
        }
        ZCraftBlock::Equation { latex, label } => {
            let omml = latex_to_omml(latex, true);
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:jc w:val="center"/><w:shd w:val="clear" w:color="auto" w:fill="{surface}"/><w:pBdr><w:left w:val="single" w:sz="18" w:space="10" w:color="{accent}"/></w:pBdr><w:spacing w:before="120" w:after="140"/></w:pPr>{omml}"#
            ));
            if let Some(lbl) = label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                out.push_str(&format!(
                    r#"<w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">   ({})</w:t></w:r>"#,
                    escape_xml(lbl)
                ));
            }
            out.push_str("</w:p>");
        }
        ZCraftBlock::Chart { chart } => {
            let mut headers = vec!["Category".to_string()];
            headers.extend(chart.series.iter().map(|s| s.name.clone()));
            let n_rows = chart
                .categories
                .len()
                .max(chart.series.iter().map(|s| s.values.len()).max().unwrap_or(0));
            let mut rows = Vec::with_capacity(n_rows);
            for i in 0..n_rows {
                let mut r = vec![chart
                    .categories
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("#{}", i + 1))];
                for s in &chart.series {
                    r.push(
                        s.values
                            .get(i)
                            .map(|v| format!("{v}"))
                            .unwrap_or_default(),
                    );
                }
                rows.push(r);
            }
            render_table_xml(
                out,
                chart.title.as_deref(),
                &headers,
                &rows,
                &[],
                content_w_dxa,
                theme,
                state,
            );
        }
    }
}

fn emit_inline_image_xml(
    out: &mut String,
    img: EmbeddedRasterImage,
    draw_w_pt: f32,
    draw_h_pt: f32,
    caption: Option<&str>,
    muted: &str,
    state: &mut DocxRichState,
) {
    let cx = pt_to_emu(draw_w_pt);
    let cy = pt_to_emu(draw_h_pt);
    let (num, rid, file_name) = state.register_image(img);
    let alt = escape_xml(
        caption
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&file_name),
    );
    out.push_str(&format!(
        concat!(
            r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="100" w:after="60"/></w:pPr><w:r><w:drawing>"#,
            r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#,
            r#"<wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>"#,
            r#"<wp:docPr id="{num}" name="{alt}" descr="{alt}"/>"#,
            r#"<wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
            r#"<a:graphic><a:graphicData uri="{ns_pic}">"#,
            r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{num}" name="{file_name}"/><pic:cNvPicPr/></pic:nvPicPr>"#,
            r#"<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
            r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>"#,
            r#"</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
        ),
        cx = cx,
        cy = cy,
        num = num,
        alt = alt,
        ns_pic = ooxml_ns::NS_DRAWINGML_PIC,
        file_name = escape_xml(&file_name),
        rid = rid,
    ));
    if let Some(cap) = caption.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:after="140"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="{muted}"/><w:sz w:val="18"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
            escape_xml(cap)
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_table_xml(
    out: &mut String,
    caption: Option<&str>,
    headers: &[String],
    rows: &[Vec<String>],
    alignments: &[CellAlign],
    content_w_dxa: u32,
    theme: &DocumentTheme,
    state: &mut DocxRichState,
) {
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    let accent = hex_rgb(theme.accent);
    let surface = hex_rgb(theme.surface);
    let surface_alt = hex_rgb(theme.surface_alt);
    let border = hex_rgb(theme.border);
    let cols = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));
    if cols == 0 {
        return;
    }
    if let Some(cap) = caption.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:keepNext/><w:spacing w:before="100" w:after="60"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="{muted}"/><w:sz w:val="19"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
            escape_xml(cap)
        ));
    }

    let col_w = (content_w_dxa / (cols as u32)).max(720);
    let mut grid = String::new();
    for _ in 0..cols {
        grid.push_str(&format!(r#"<w:gridCol w:w="{col_w}"/>"#));
    }

    out.push_str(&format!(
        concat!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="{content_w_dxa}" w:type="dxa"/>"#,
            r#"<w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#,
            r#"<w:bottom w:val="single" w:sz="6" w:space="0" w:color="{border}"/>"#,
            r#"<w:left w:val="none"/><w:right w:val="none"/>"#,
            r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="{border}"/>"#,
            r#"<w:insideV w:val="none"/>"#,
            r#"</w:tblBorders>"#,
            r#"<w:tblCellMar><w:top w:w="80" w:type="dxa"/><w:left w:w="120" w:type="dxa"/><w:bottom w:w="80" w:type="dxa"/><w:right w:w="120" w:type="dxa"/></w:tblCellMar>"#,
            r#"</w:tblPr><w:tblGrid>{grid}</w:tblGrid>"#
        ),
        content_w_dxa = content_w_dxa,
        border = border,
        grid = grid,
    ));

    if !headers.is_empty() {
        out.push_str("<w:tr><w:trPr><w:tblHeader/><w:cantSplit/></w:trPr>");
        for c in 0..cols {
            let text = headers.get(c).map_or("", String::as_str);
            let jc = align_jc(alignments.get(c).copied().unwrap_or(CellAlign::Left));
            let runs = render_rich_runs_xml(
                text,
                InlineStyle {
                    bold: true,
                    ..Default::default()
                },
                &ink,
                19,
                theme,
                state,
            );
            out.push_str(&format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="{col_w}" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{surface}"/><w:tcBorders><w:bottom w:val="single" w:sz="12" w:space="0" w:color="{accent}"/></w:tcBorders></w:tcPr><w:p><w:pPr><w:jc w:val="{jc}"/><w:spacing w:after="0"/></w:pPr>{runs}</w:p></w:tc>"#
            ));
        }
        out.push_str("</w:tr>");
    }

    for (r_idx, row) in rows.iter().enumerate() {
        out.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
        let fill = match r_idx % 2 == 1 {
            true => format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{surface_alt}"/>"#),
            false => String::new(),
        };
        for c in 0..cols {
            let text = row.get(c).map_or("", String::as_str);
            let jc = align_jc(alignments.get(c).copied().unwrap_or(CellAlign::Left));
            let runs = render_rich_runs_xml(
                text,
                InlineStyle::default(),
                &ink,
                19,
                theme,
                state,
            );
            out.push_str(&format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="{col_w}" w:type="dxa"/>{fill}</w:tcPr><w:p><w:pPr><w:jc w:val="{jc}"/><w:spacing w:after="0"/></w:pPr>{runs}</w:p></w:tc>"#
            ));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl><w:p><w:pPr><w:spacing w:after=\"100\"/></w:pPr></w:p>");
}

fn align_jc(a: CellAlign) -> &'static str {
    match a {
        CellAlign::Left => "left",
        CellAlign::Center => "center",
        CellAlign::Right => "right",
    }
}

fn pt_to_dxa(pt: f32) -> u32 {
    (pt * 20.0).round().max(0.0) as u32
}

fn hex_rgb(c: Rgb8) -> String {
    format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

fn content_types_xml(
    has_header: bool,
    has_footer: bool,
    has_footnotes: bool,
    has_settings: bool,
    media_exts: &BTreeSet<String>,
) -> String {
    let hdr = match has_header {
        true => r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#,
        false => "",
    };
    let ftr = match has_footer {
        true => r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#,
        false => "",
    };
    let ftn = match has_footnotes {
        true => format!(
            r#"<Override PartName="/word/footnotes.xml" ContentType="{}"/>"#,
            ooxml_ns::CT_FOOTNOTES
        ),
        false => String::new(),
    };
    let set = match has_settings {
        true => format!(
            r#"<Override PartName="/word/settings.xml" ContentType="{}"/>"#,
            ooxml_ns::CT_SETTINGS
        ),
        false => String::new(),
    };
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
            "{media_defaults}",
            r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
            r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
            r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#,
            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
            r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#,
            "{hdr}{ftr}{ftn}{set}</Types>"
        ),
        media_defaults = media_defaults,
        hdr = hdr,
        ftr = ftr,
        ftn = ftn,
        set = set,
    )
}

fn root_rels_xml() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>"#,
        r#"</Relationships>"#
    )
    .to_string()
}

fn document_rels_xml(
    has_header: bool,
    has_footer: bool,
    has_footnotes: bool,
    has_settings: bool,
    hyperlinks: &[(String, String)],
    images: &[(String, String, Vec<u8>)],
) -> String {
    let hdr = match has_header {
        true => r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        false => "",
    };
    let ftr = match has_footer {
        true => r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        false => "",
    };
    let ftn = match has_footnotes {
        true => format!(
            r#"<Relationship Id="rId5" Type="{}" Target="footnotes.xml"/>"#,
            ooxml_ns::REL_TYPE_FOOTNOTES
        ),
        false => String::new(),
    };
    let set = match has_settings {
        true => format!(
            r#"<Relationship Id="rId6" Type="{}" Target="settings.xml"/>"#,
            ooxml_ns::REL_TYPE_SETTINGS
        ),
        false => String::new(),
    };
    let mut links_xml = String::new();
    for (rid, url) in hyperlinks {
        links_xml.push_str(&format!(
            r#"<Relationship Id="{rid}" Type="{}" Target="{}" TargetMode="External"/>"#,
            ooxml_ns::REL_TYPE_HYPERLINK,
            escape_xml(url)
        ));
    }
    let mut images_xml = String::new();
    for (rid, rel_target, _) in images {
        images_xml.push_str(&format!(
            r#"<Relationship Id="{rid}" Type="{}" Target="{rel_target}"/>"#,
            ooxml_ns::REL_TYPE_IMAGE
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
            "{hdr}{ftr}{ftn}{set}{links_xml}{images_xml}</Relationships>"
        ),
        hdr = hdr,
        ftr = ftr,
        ftn = ftn,
        set = set,
        links_xml = links_xml,
        images_xml = images_xml,
    )
}

fn footnotes_xml(footnotes: &[(u32, String)], theme: &DocumentTheme) -> String {
    let muted = hex_rgb(theme.ink_muted);
    let mut items = String::new();
    for (wid, text) in footnotes {
        items.push_str(&format!(
            r#"<w:footnote w:id="{wid}"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/><w:sz w:val="16"/></w:rPr><w:footnoteRef/></w:r><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve"> {}</w:t></w:r></w:p></w:footnote>"#,
            escape_xml(text)
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#,
            "{items}</w:footnotes>"
        ),
        items = items,
    )
}

const SETTINGS_UPDATE_FIELDS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:updateFields w:val="true"/>"#,
    r#"</w:settings>"#
);

fn core_props_xml(spec: &DocxCreateSpec) -> String {
    let title = escape_xml(spec.title.as_deref().unwrap_or(""));
    let author = escape_xml(spec.author.as_deref().unwrap_or("Zenko ZCraft"));
    let subject = escape_xml(spec.subject.as_deref().unwrap_or(""));
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
            r#"<dc:title>{title}</dc:title><dc:subject>{subject}</dc:subject><dc:creator>{author}</dc:creator>"#,
            r#"</cp:coreProperties>"#
        ),
        title = title,
        subject = subject,
        author = author,
    )
}

const APP_PROPS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
    r#"<Application>Zenko ZCraft</Application></Properties>"#
);

fn styles_xml(theme: &DocumentTheme) -> String {
    let ink = hex_rgb(theme.ink_primary);
    let muted = hex_rgb(theme.ink_muted);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Liberation Sans" w:hAnsi="Liberation Sans" w:cs="Liberation Sans"/><w:color w:val="{ink}"/><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
            r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:sz w:val="44"/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:rPr><w:color w:val="{muted}"/><w:sz w:val="24"/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/></w:pPr><w:rPr><w:b/><w:sz w:val="22"/></w:rPr></w:style>"#,
            r#"<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/></w:pPr><w:rPr><w:b/><w:sz w:val="20"/></w:rPr></w:style>"#,
            r#"</w:styles>"#
        ),
        ink = ink,
        muted = muted,
    )
}

fn numbering_xml(theme: &DocumentTheme) -> String {
    let accent = hex_rgb(theme.accent);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="540" w:hanging="270"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/></w:rPr></w:lvl></w:abstractNum>"#,
            r#"<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="540" w:hanging="270"/></w:pPr><w:rPr><w:b/><w:color w:val="{accent}"/></w:rPr></w:lvl></w:abstractNum>"#,
            r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
            r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#,
            r#"</w:numbering>"#
        ),
        accent = accent,
    )
}

fn header_xml(text: &str, theme: &DocumentTheme) -> String {
    let muted = hex_rgb(theme.ink_muted);
    let border = hex_rgb(theme.border);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="4" w:space="4" w:color="{border}"/></w:pBdr></w:pPr>"#,
            r#"<w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="17"/></w:rPr><w:t>{text}</w:t></w:r></w:p></w:hdr>"#
        ),
        border = border,
        muted = muted,
        text = escape_xml(text),
    )
}

fn footer_xml(theme: &DocumentTheme) -> String {
    let muted = hex_rgb(theme.ink_muted);
    let border = hex_rgb(theme.border);
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:p><w:pPr><w:jc w:val="right"/><w:pBdr><w:top w:val="single" w:sz="4" w:space="4" w:color="{border}"/></w:pBdr></w:pPr>"#,
            r#"<w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="17"/></w:rPr><w:t xml:space="preserve">Page </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="17"/></w:rPr><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"<w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="17"/></w:rPr><w:t xml:space="preserve"> / </w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> NUMPAGES </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:rPr><w:color w:val="{muted}"/><w:sz w:val="17"/></w:rPr><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            r#"</w:p></w:ftr>"#
        ),
        border = border,
        muted = muted,
    )
}
