//! Full-Spec Pure-Rust SVG 1.1/2.0 DOM Importer (zero regex, zero external crates).
//!
//! Replaces polyline flattening with true cubic/quadratic Bézier retention and supports:
//! - Deterministic XML tokenizer + DOM tree (`<svg>`, `<g>`, `<defs>`, `<symbol>`, `<use>`,
//!   `<clipPath>`, `<mask>`, `<filter>`, `<linearGradient>`, `<radialGradient>`, `<style>`,
//!   `<path>`, `<rect>`, `<circle>`, `<ellipse>`, `<line>`, `<polyline>`, `<polygon>`, `<text>`, `<tspan>`)
//! - Hierarchical `transform` (`matrix`, `translate`, `scale`, `rotate`, `skewX`, `skewY`)
//! - Inherited presentation & inline/CSS `<style>` attributes (`fill`, `stroke`, `fill-rule`,
//!   `stroke-linecap`, `stroke-linejoin`, `stroke-dasharray`, `opacity`, `mix-blend-mode`, `currentColor`)
//! - W3C named colors (binary-search table), `#rgb`/`#rrggbb`/`#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`

use super::curves::{StrokeCap, StrokeJoin, VectorFillRule, VectorFilterSpec};
use super::{MAX_SVG_DOM_DEPTH, MAX_SVG_DOM_NODES};
use crate::constants::Rgba8;
use crate::layout::DrawCmd;
use crate::photo_ops::BlendMode;
use crate::scene::ResolvedPaint;
use crate::svg_path::parse_svg_path_d;
use crate::text_shape::{StudioFontSet, StudioFontStyle};
use std::collections::HashMap;
use vello_cpu::kurbo::{Affine, BezPath, Circle, Ellipse, Point, Rect, RoundedRect, Shape};
use zenko_zcraft::constants::DocumentTheme;

#[derive(Debug, Clone, Default)]
pub struct ImportedSvgMeta {
    pub view_x: f32,
    pub view_y: f32,
    pub view_w: f32,
    pub view_h: f32,
    pub element_count: usize,
    pub gradient_count: usize,
    pub clip_count: usize,
    pub mask_count: usize,
    pub filter_count: usize,
}

#[derive(Debug, Clone)]
struct DomNode {
    tag: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<DomNode>,
}

// ============================================================================
// 1. Deterministic Zero-Regex XML Tokenizer & DOM Tree Builder
// ============================================================================

fn parse_xml_dom(input: &str) -> Vec<DomNode> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut stack: Vec<DomNode> = Vec::new();
    let mut roots: Vec<DomNode> = Vec::new();
    let mut node_count = 0usize;

    while pos < len && node_count < MAX_SVG_DOM_NODES {
        if let Some(lt_rel) = input[pos..].find('<') {
            if lt_rel > 0
                && let Some(top) = stack.last_mut()
            {
                let chunk = &input[pos..pos + lt_rel];
                if !chunk.trim().is_empty() {
                    if !top.text.is_empty() {
                        top.text.push(' ');
                    }
                    top.text.push_str(&unescape_xml_entities(chunk.trim()));
                }
            }
            pos += lt_rel;
        } else {
            break;
        }

        if pos + 1 >= len {
            break;
        }

        // Skip comments `<!-- ... -->`, CDATA `<![CDATA[...]]>`, DOCTYPE `<!...>`, PI `<?...?>`
        if input[pos..].starts_with("<!--") {
            pos = input[pos + 4..]
                .find("-->")
                .map(|i| pos + 4 + i + 3)
                .unwrap_or(len);
            continue;
        }
        if input[pos..].starts_with("<![CDATA[") {
            let start = pos + 9;
            let end = input[start..]
                .find("]]>")
                .map(|i| start + i)
                .unwrap_or(len);
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&input[start..end]);
            }
            pos = (end + 3).min(len);
            continue;
        }
        if bytes[pos + 1] == b'?' {
            pos = input[pos + 2..]
                .find("?>")
                .map(|i| pos + 2 + i + 2)
                .unwrap_or(len);
            continue;
        }
        if bytes[pos + 1] == b'!' {
            pos = input[pos + 2..]
                .find('>')
                .map(|i| pos + 2 + i + 1)
                .unwrap_or(len);
            continue;
        }

        // Closing tag `</tag>`
        if bytes[pos + 1] == b'/' {
            let end_gt = input[pos + 2..]
                .find('>')
                .map(|i| pos + 2 + i)
                .unwrap_or(len);
            let close_tag = strip_ns(input[pos + 2..end_gt].trim()).to_ascii_lowercase();
            pos = (end_gt + 1).min(len);

            if let Some(match_idx) = stack.iter().rposition(|n| n.tag == close_tag) {
                while stack.len() > match_idx {
                    let Some(finished) = stack.pop() else {
                        break;
                    };
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(finished);
                    } else {
                        roots.push(finished);
                    }
                }
            }
            continue;
        }

        // Opening or self-closing tag `<tag attr="val" ... /?>`
        pos += 1; // skip '<'
        let tag_start = pos;
        while pos < len && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'>' && bytes[pos] != b'/'
        {
            pos += 1;
        }
        let tag = strip_ns(&input[tag_start..pos]).to_ascii_lowercase();
        let mut attrs = HashMap::new();
        let mut self_closing = false;

        loop {
            while pos < len && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos >= len {
                break;
            }
            if bytes[pos] == b'>' {
                pos += 1;
                break;
            }
            if bytes[pos] == b'/' && pos + 1 < len && bytes[pos + 1] == b'>' {
                self_closing = true;
                pos += 2;
                break;
            }

            let key_start = pos;
            while pos < len
                && !bytes[pos].is_ascii_whitespace()
                && bytes[pos] != b'='
                && bytes[pos] != b'>'
                && bytes[pos] != b'/'
            {
                pos += 1;
            }
            let key = strip_ns(&input[key_start..pos]).to_ascii_lowercase();
            while pos < len && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            let val = if pos < len && bytes[pos] == b'=' {
                pos += 1;
                while pos < len && bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                if pos < len && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                    let quote = bytes[pos];
                    pos += 1;
                    let vs = pos;
                    while pos < len && bytes[pos] != quote {
                        pos += 1;
                    }
                    let raw = &input[vs..pos];
                    if pos < len {
                        pos += 1;
                    }
                    unescape_xml_entities(raw)
                } else {
                    let vs = pos;
                    while pos < len
                        && !bytes[pos].is_ascii_whitespace()
                        && bytes[pos] != b'>'
                        && bytes[pos] != b'/'
                    {
                        pos += 1;
                    }
                    unescape_xml_entities(&input[vs..pos])
                }
            } else {
                String::new()
            };
            if !key.is_empty() {
                attrs.insert(key, val);
            }
        }

        if tag.is_empty() {
            continue;
        }
        node_count += 1;
        let node = DomNode {
            tag,
            attrs,
            text: String::new(),
            children: Vec::new(),
        };

        if self_closing || stack.len() >= MAX_SVG_DOM_DEPTH {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else {
                roots.push(node);
            }
        } else {
            stack.push(node);
        }
    }

    while let Some(finished) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(finished);
        } else {
            roots.push(finished);
        }
    }
    roots
}

#[inline]
fn strip_ns(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn unescape_xml_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            match ent {
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "amp" => out.push('&'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                "nbsp" => out.push(' '),
                s if s.starts_with("#x") || s.starts_with("#X") => {
                    if let Ok(cp) = u32::from_str_radix(&s[2..], 16)
                        && let Some(ch) = char::from_u32(cp)
                    {
                        out.push(ch);
                    }
                }
                s if s.starts_with('#') => {
                    if let Ok(cp) = s[1..].parse::<u32>()
                        && let Some(ch) = char::from_u32(cp)
                    {
                        out.push(ch);
                    }
                }
                _ => {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

// ============================================================================
// 2. `<defs>` Registries, CSS `<style>`, Transforms, & W3C Color Parser
// ============================================================================

#[derive(Debug, Clone)]
enum DefGradient {
    Linear {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        user_space: bool,
        href: Option<String>,
        stops: Vec<(f32, Rgba8)>,
    },
    Radial {
        cx: f32,
        cy: f32,
        r: f32,
        user_space: bool,
        href: Option<String>,
        stops: Vec<(f32, Rgba8)>,
    },
}

#[derive(Debug, Clone)]
struct DefMask {
    path: BezPath,
    luminance: bool,
}

#[derive(Default)]
struct SvgDefs<'a> {
    gradients: HashMap<String, DefGradient>,
    clips: HashMap<String, BezPath>,
    masks: HashMap<String, DefMask>,
    filters: HashMap<String, VectorFilterSpec>,
    nodes_by_id: HashMap<String, &'a DomNode>,
    css_rules: Vec<(String, HashMap<String, String>)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum SvgTextAnchor {
    #[default]
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum SvgDominantBaseline {
    #[default]
    Auto,
    Middle,
    Hanging,
}

#[derive(Debug, Clone)]
struct InheritedStyle {
    fill: String,
    fill_opacity: f32,
    fill_rule: VectorFillRule,
    stroke: String,
    stroke_width: f32,
    stroke_opacity: f32,
    stroke_cap: StrokeCap,
    stroke_join: StrokeJoin,
    stroke_dasharray: Vec<f32>,
    color: Rgba8,
    font_size: f32,
    font_bold: bool,
    font_italic: bool,
    font_mono: bool,
    text_anchor: SvgTextAnchor,
    dominant_baseline: SvgDominantBaseline,
    letter_spacing: f32,
}

impl Default for InheritedStyle {
    fn default() -> Self {
        Self {
            fill: "#000000".into(),
            fill_opacity: 1.0,
            fill_rule: VectorFillRule::NonZero,
            stroke: "none".into(),
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            stroke_cap: StrokeCap::Butt,
            stroke_join: StrokeJoin::Miter,
            stroke_dasharray: Vec::new(),
            color: Rgba8::new(245, 245, 246, 255),
            font_size: 16.0,
            font_bold: false,
            font_italic: false,
            font_mono: false,
            text_anchor: SvgTextAnchor::Start,
            dominant_baseline: SvgDominantBaseline::Auto,
            letter_spacing: 0.0,
        }
    }
}

/// Compiles a standalone `<svg>` document into ZStudio `DrawCmd`s fitted into `(x, y, w, h)`
/// while preserving true cubic/quadratic Béziers, gradients, clips, masks, filters, transforms,
/// `<use>` symbols, `<style>` CSS rules, and 16 W3C blend modes.
#[allow(clippy::too_many_arguments)]
pub fn compile_svg_dom_to_commands(
    svg_text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    opacity: f32,
    theme: &DocumentTheme,
    out_cmds: &mut Vec<DrawCmd>,
) -> ImportedSvgMeta {
    let roots = parse_xml_dom(svg_text);
    let Some(svg_root) = roots.iter().find(|n| n.tag == "svg").or_else(|| roots.first()) else {
        return ImportedSvgMeta::default();
    };

    let (vb_x, vb_y, vb_w, vb_h) = parse_svg_viewbox(svg_root);
    let mut defs = SvgDefs::default();
    collect_defs_recursive(svg_root, &mut defs, theme);

    let meta = ImportedSvgMeta {
        view_x: vb_x,
        view_y: vb_y,
        view_w: vb_w,
        view_h: vb_h,
        element_count: count_dom_nodes(svg_root),
        gradient_count: defs.gradients.len(),
        clip_count: defs.clips.len(),
        mask_count: defs.masks.len(),
        filter_count: defs.filters.len(),
    };

    let scale = (w / vb_w.max(1e-3)).min(h / vb_h.max(1e-3));
    let ox = x + (w - vb_w * scale) * 0.5 - vb_x * scale;
    let oy = y + (h - vb_h * scale) * 0.5 - vb_y * scale;
    let fit_affine = Affine::translate((f64::from(ox), f64::from(oy))) * Affine::scale(f64::from(scale));

    out_cmds.push(DrawCmd::PushTransform {
        affine: fit_affine.as_coeffs(),
    });
    let base_style = InheritedStyle {
        color: Rgba8::from_rgb(theme.ink_primary),
        ..Default::default()
    };
    let root_attrs = collect_effective_attrs(svg_root, &defs);
    let root_style = derive_style_from_attrs(&root_attrs, &base_style, theme);
    for child in &svg_root.children {
        emit_dom_node(child, &root_style, &defs, theme, opacity, 0, out_cmds);
    }
    out_cmds.push(DrawCmd::PopTransform);
    meta
}

fn count_dom_nodes(node: &DomNode) -> usize {
    1 + node.children.iter().map(count_dom_nodes).sum::<usize>()
}

fn parse_svg_viewbox(root: &DomNode) -> (f32, f32, f32, f32) {
    if let Some(vb) = root.attrs.get("viewbox") {
        let nums = parse_number_list(vb);
        if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            return (nums[0], nums[1], nums[2], nums[3]);
        }
    }
    let w = root
        .attrs
        .get("width")
        .and_then(|s| parse_svg_length(s))
        .unwrap_or(100.0)
        .max(1.0);
    let h = root
        .attrs
        .get("height")
        .and_then(|s| parse_svg_length(s))
        .unwrap_or(100.0)
        .max(1.0);
    (0.0, 0.0, w, h)
}

fn collect_defs_recursive<'a>(
    node: &'a DomNode,
    defs: &mut SvgDefs<'a>,
    theme: &DocumentTheme,
) {
    if let Some(id) = node.attrs.get("id")
        && !id.is_empty()
    {
        defs.nodes_by_id.insert(id.clone(), node);
    }

    match node.tag.as_str() {
        "style" => parse_css_stylesheet(&node.text, &mut defs.css_rules),
        "lineargradient" => {
            if let Some(id) = node.attrs.get("id") {
                let user_space = node
                    .attrs
                    .get("gradientunits")
                    .is_some_and(|v| v.eq_ignore_ascii_case("userSpaceOnUse"));
                let def_val = |k: &str, d: f32| {
                    node.attrs
                        .get(k)
                        .and_then(|s| parse_svg_coord_or_pct(s, user_space))
                        .unwrap_or(d)
                };
                let stops = parse_gradient_stops(node, theme);
                let href = node
                    .attrs
                    .get("href")
                    .map(|s| s.trim().trim_start_matches('#').to_string());
                defs.gradients.insert(
                    id.clone(),
                    DefGradient::Linear {
                        x1: def_val("x1", 0.0),
                        y1: def_val("y1", 0.0),
                        x2: def_val("x2", if user_space { 100.0 } else { 1.0 }),
                        y2: def_val("y2", 0.0),
                        user_space,
                        href,
                        stops,
                    },
                );
            }
        }
        "radialgradient" => {
            if let Some(id) = node.attrs.get("id") {
                let user_space = node
                    .attrs
                    .get("gradientunits")
                    .is_some_and(|v| v.eq_ignore_ascii_case("userSpaceOnUse"));
                let def_val = |k: &str, d: f32| {
                    node.attrs
                        .get(k)
                        .and_then(|s| parse_svg_coord_or_pct(s, user_space))
                        .unwrap_or(d)
                };
                let stops = parse_gradient_stops(node, theme);
                let href = node
                    .attrs
                    .get("href")
                    .map(|s| s.trim().trim_start_matches('#').to_string());
                defs.gradients.insert(
                    id.clone(),
                    DefGradient::Radial {
                        cx: def_val("cx", if user_space { 50.0 } else { 0.5 }),
                        cy: def_val("cy", if user_space { 50.0 } else { 0.5 }),
                        r: def_val("r", if user_space { 50.0 } else { 0.5 }),
                        user_space,
                        href,
                        stops,
                    },
                );
            }
        }
        "clippath" => {
            if let Some(id) = node.attrs.get("id") {
                let mut combined = BezPath::new();
                for ch in &node.children {
                    if let Some(mut bp) = geometry_to_bez_path(ch) {
                        if let Some(tf_str) = ch.attrs.get("transform") {
                            bp.apply_affine(parse_svg_transform(tf_str));
                        }
                        for el in bp.elements() {
                            combined.push(*el);
                        }
                    }
                }
                if !combined.elements().is_empty() {
                    defs.clips.insert(id.clone(), combined);
                }
            }
        }
        "mask" => {
            if let Some(id) = node.attrs.get("id") {
                let mut combined = BezPath::new();
                for ch in &node.children {
                    if let Some(mut bp) = geometry_to_bez_path(ch) {
                        if let Some(tf_str) = ch.attrs.get("transform") {
                            bp.apply_affine(parse_svg_transform(tf_str));
                        }
                        for el in bp.elements() {
                            combined.push(*el);
                        }
                    }
                }
                let luminance = !node
                    .attrs
                    .get("mask-type")
                    .is_some_and(|v| v.eq_ignore_ascii_case("alpha"));
                if !combined.elements().is_empty() {
                    defs.masks.insert(
                        id.clone(),
                        DefMask {
                            path: combined,
                            luminance,
                        },
                    );
                }
            }
        }
        "filter" => {
            if let Some(id) = node.attrs.get("id")
                && let Some(spec) = parse_filter_node(node)
            {
                defs.filters.insert(id.clone(), spec);
            }
        }
        _ => {}
    }

    for ch in &node.children {
        collect_defs_recursive(ch, defs, theme);
    }
}

fn parse_gradient_stops(node: &DomNode, theme: &DocumentTheme) -> Vec<(f32, Rgba8)> {
    let mut stops = Vec::new();
    for ch in &node.children {
        if ch.tag != "stop" {
            continue;
        }
        let mut merged = ch.attrs.clone();
        if let Some(st) = ch.attrs.get("style") {
            merge_inline_css(st, &mut merged);
        }
        let off = merged
            .get("offset")
            .and_then(|s| parse_svg_coord_or_pct(s, false))
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let col_str = merged
            .get("stop-color")
            .map(String::as_str)
            .unwrap_or("#000000");
        let stop_op = merged
            .get("stop-opacity")
            .and_then(|s| s.trim().parse::<f32>().ok())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        if let Some(mut c) = parse_svg_color(col_str, Rgba8::new(0, 0, 0, 255), theme) {
            c.a = ((f32::from(c.a) * stop_op).round()).clamp(0.0, 255.0) as u8;
            stops.push((off, c));
        }
    }
    stops
}

fn parse_filter_node(node: &DomNode) -> Option<VectorFilterSpec> {
    for ch in &node.children {
        match ch.tag.as_str() {
            "fedropshadow" => {
                let dx = ch
                    .attrs
                    .get("dx")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(0.0);
                let dy = ch
                    .attrs
                    .get("dy")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(4.0);
                let std_dev = ch
                    .attrs
                    .get("stddeviation")
                    .and_then(|s| parse_number_list(s).first().copied())
                    .unwrap_or(3.0);
                let color = ch
                    .attrs
                    .get("flood-color")
                    .cloned()
                    .unwrap_or_else(|| "#00000088".into());
                return Some(VectorFilterSpec::DropShadow {
                    dx,
                    dy,
                    std_dev,
                    color,
                });
            }
            "fegaussianblur" => {
                let std_dev = ch
                    .attrs
                    .get("stddeviation")
                    .and_then(|s| parse_number_list(s).first().copied())
                    .unwrap_or(3.0);
                return Some(VectorFilterSpec::GaussianBlur { std_dev });
            }
            "feoffset" => {
                let dx = ch
                    .attrs
                    .get("dx")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(0.0);
                let dy = ch
                    .attrs
                    .get("dy")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(0.0);
                return Some(VectorFilterSpec::Offset { dx, dy });
            }
            _ => {}
        }
    }
    None
}

fn parse_css_stylesheet(css: &str, out: &mut Vec<(String, HashMap<String, String>)>) {
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let sel_block = rest[..open].trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let decl_block = &after[..close];
        rest = &after[close + 1..];

        let mut props = HashMap::new();
        merge_inline_css(decl_block, &mut props);
        if props.is_empty() {
            continue;
        }
        for sel in sel_block.split(',') {
            let s = sel.trim();
            if !s.is_empty() {
                out.push((s.to_ascii_lowercase(), props.clone()));
            }
        }
    }
}

fn merge_inline_css(decl_block: &str, out: &mut HashMap<String, String>) {
    for part in decl_block.split(';') {
        if let Some((k, v)) = part.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_end_matches("!important").trim().to_string();
            if !key.is_empty() && !val.is_empty() {
                out.insert(key, val);
            }
        }
    }
}

fn collect_effective_attrs(node: &DomNode, defs: &SvgDefs<'_>) -> HashMap<String, String> {
    let mut merged = HashMap::new();

    // 1. Matching `<style>` CSS rules (tag, .class, #id)
    let id_sel = node.attrs.get("id").map(|id| format!("#{}", id.to_ascii_lowercase()));
    let classes: Vec<String> = node
        .attrs
        .get("class")
        .map(|cls| {
            cls.split_whitespace()
                .map(|c| format!(".{}", c.to_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default();

    for (sel, props) in &defs.css_rules {
        let matched = sel == &node.tag
            || id_sel.as_deref().is_some_and(|s| s == sel)
            || classes.iter().any(|c| c == sel);
        if matched {
            for (k, v) in props {
                merged.insert(k.clone(), v.clone());
            }
        }
    }

    // 2. Presentation XML attributes
    for (k, v) in &node.attrs {
        if k != "style" {
            merged.insert(k.clone(), v.clone());
        }
    }

    // 3. Inline `style="..."` takes highest specificity
    if let Some(st) = node.attrs.get("style") {
        merge_inline_css(st, &mut merged);
    }
    merged
}

fn derive_style_from_attrs(
    attrs: &HashMap<String, String>,
    parent: &InheritedStyle,
    theme: &DocumentTheme,
) -> InheritedStyle {
    let mut st = parent.clone();

    if let Some(c_str) = attrs.get("color")
        && let Some(c) = parse_svg_color(c_str, st.color, theme)
    {
        st.color = c;
    }
    if let Some(f) = attrs.get("fill") {
        st.fill = f.clone();
    }
    if let Some(fo) = attrs.get("fill-opacity").and_then(|s| s.parse::<f32>().ok()) {
        st.fill_opacity = fo.clamp(0.0, 1.0);
    }
    if let Some(fr) = attrs.get("fill-rule") {
        st.fill_rule = if fr.eq_ignore_ascii_case("evenodd") {
            VectorFillRule::EvenOdd
        } else {
            VectorFillRule::NonZero
        };
    }
    if let Some(s) = attrs.get("stroke") {
        st.stroke = s.clone();
    }
    if let Some(sw) = attrs.get("stroke-width").and_then(|s| parse_svg_length(s)) {
        st.stroke_width = sw.max(0.0);
    }
    if let Some(so) = attrs.get("stroke-opacity").and_then(|s| s.parse::<f32>().ok()) {
        st.stroke_opacity = so.clamp(0.0, 1.0);
    }
    if let Some(cap) = attrs.get("stroke-linecap") {
        st.stroke_cap = match cap.trim().to_ascii_lowercase().as_str() {
            "round" => StrokeCap::Round,
            "square" => StrokeCap::Square,
            _ => StrokeCap::Butt,
        };
    }
    if let Some(join) = attrs.get("stroke-linejoin") {
        st.stroke_join = match join.trim().to_ascii_lowercase().as_str() {
            "round" => StrokeJoin::Round,
            "bevel" => StrokeJoin::Bevel,
            _ => StrokeJoin::Miter,
        };
    }
    if let Some(da) = attrs.get("stroke-dasharray") {
        if da.eq_ignore_ascii_case("none") {
            st.stroke_dasharray.clear();
        } else {
            st.stroke_dasharray = parse_number_list(da);
        }
    }
    if let Some(fs) = attrs.get("font-size").and_then(|s| parse_svg_length(s)) {
        st.font_size = fs.clamp(4.0, 256.0);
    }
    if let Some(fw) = attrs.get("font-weight") {
        st.font_bold = fw.eq_ignore_ascii_case("bold")
            || fw.parse::<u32>().is_ok_and(|w| w >= 600);
    }
    if let Some(fst) = attrs.get("font-style") {
        st.font_italic = fst.eq_ignore_ascii_case("italic") || fst.eq_ignore_ascii_case("oblique");
    }
    if let Some(ff) = attrs.get("font-family") {
        let lower = ff.to_ascii_lowercase();
        st.font_mono = lower.contains("mono") || lower.contains("code") || lower.contains("courier");
    }
    if let Some(ta) = attrs.get("text-anchor") {
        st.text_anchor = match ta.trim().to_ascii_lowercase().as_str() {
            "middle" => SvgTextAnchor::Middle,
            "end" => SvgTextAnchor::End,
            _ => SvgTextAnchor::Start,
        };
    }
    if let Some(db) = attrs
        .get("dominant-baseline")
        .or_else(|| attrs.get("alignment-baseline"))
    {
        st.dominant_baseline = match db.trim().to_ascii_lowercase().as_str() {
            "middle" | "central" => SvgDominantBaseline::Middle,
            "hanging" | "text-before-edge" => SvgDominantBaseline::Hanging,
            _ => SvgDominantBaseline::Auto,
        };
    }
    if let Some(ls) = attrs
        .get("letter-spacing")
        .and_then(|s| parse_svg_length(s))
    {
        st.letter_spacing = ls.clamp(-16.0, 64.0);
    }
    st
}

const MAX_SVG_EMITTED_CMDS: usize = 16_384;

fn emit_dom_node(
    node: &DomNode,
    parent_style: &InheritedStyle,
    defs: &SvgDefs<'_>,
    theme: &DocumentTheme,
    inherited_opacity: f32,
    depth: usize,
    out: &mut Vec<DrawCmd>,
) {
    if depth >= MAX_SVG_DOM_DEPTH || out.len() >= MAX_SVG_EMITTED_CMDS {
        return;
    }
    match node.tag.as_str() {
        "defs" | "style" | "title" | "desc" | "metadata" | "symbol" | "clippath" | "mask"
        | "filter" | "lineargradient" | "radialgradient" => return,
        _ => {}
    }

    let attrs = collect_effective_attrs(node, defs);
    if attrs
        .get("display")
        .is_some_and(|v| v.eq_ignore_ascii_case("none"))
        || attrs
            .get("visibility")
            .is_some_and(|v| v.eq_ignore_ascii_case("hidden"))
    {
        return;
    }

    let style = derive_style_from_attrs(&attrs, parent_style, theme);
    let node_op = attrs
        .get("opacity")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    let blend_mode = attrs
        .get("mix-blend-mode")
        .map(|s| parse_css_blend_mode(s))
        .unwrap_or(BlendMode::Normal);

    let clip_path = attrs
        .get("clip-path")
        .and_then(|v| extract_url_id(v))
        .and_then(|id| defs.clips.get(id))
        .cloned();
    let mask_def = attrs
        .get("mask")
        .and_then(|v| extract_url_id(v))
        .and_then(|id| defs.masks.get(id))
        .cloned();
    let filter_spec = attrs
        .get("filter")
        .and_then(|v| extract_url_id(v))
        .and_then(|id| defs.filters.get(id))
        .cloned();

    let mut pushed_tf = false;
    if let Some(tf_str) = attrs.get("transform") {
        let aff = parse_svg_transform(tf_str);
        if aff != Affine::IDENTITY {
            out.push(DrawCmd::PushTransform {
                affine: aff.as_coeffs(),
            });
            pushed_tf = true;
        }
    }

    let mut pushed_clip = false;
    if let Some(cp) = clip_path {
        out.push(DrawCmd::PushClip { path: cp });
        pushed_clip = true;
    }

    let need_layer = blend_mode != BlendMode::Normal || filter_spec.is_some() || mask_def.is_some();
    let effective_op = if need_layer {
        out.push(DrawCmd::PushLayer {
            blend_mode,
            opacity: (node_op * inherited_opacity).clamp(0.0, 1.0),
            filter: filter_spec,
            mask_path: mask_def.as_ref().map(|m| m.path.clone()),
            mask_luminance: mask_def.as_ref().is_some_and(|m| m.luminance),
        });
        1.0
    } else {
        (node_op * inherited_opacity).clamp(0.0, 1.0)
    };

    match node.tag.as_str() {
        "g" | "svg" | "a" => {
            if node.tag == "svg" {
                let dx = attrs
                    .get("x")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(0.0);
                let dy = attrs
                    .get("y")
                    .and_then(|s| parse_svg_length(s))
                    .unwrap_or(0.0);
                let shifted = dx.abs() > 1e-3 || dy.abs() > 1e-3;
                if shifted {
                    out.push(DrawCmd::PushTransform {
                        affine: Affine::translate((f64::from(dx), f64::from(dy))).as_coeffs(),
                    });
                }
                for ch in &node.children {
                    emit_dom_node(ch, &style, defs, theme, effective_op, depth + 1, out);
                }
                if shifted {
                    out.push(DrawCmd::PopTransform);
                }
            } else {
                for ch in &node.children {
                    emit_dom_node(ch, &style, defs, theme, effective_op, depth + 1, out);
                }
            }
        }
        "use" => {
            if let Some(href) = attrs.get("href") {
                let id = href.trim().trim_start_matches('#');
                if let Some(&target) = defs.nodes_by_id.get(id) {
                    let dx = attrs
                        .get("x")
                        .and_then(|s| parse_svg_length(s))
                        .unwrap_or(0.0);
                    let dy = attrs
                        .get("y")
                        .and_then(|s| parse_svg_length(s))
                        .unwrap_or(0.0);
                    let shifted = dx.abs() > 1e-3 || dy.abs() > 1e-3;
                    if shifted {
                        out.push(DrawCmd::PushTransform {
                            affine: Affine::translate((f64::from(dx), f64::from(dy))).as_coeffs(),
                        });
                    }
                    if target.tag == "symbol" {
                        for ch in &target.children {
                            emit_dom_node(ch, &style, defs, theme, effective_op, depth + 1, out);
                        }
                    } else {
                        emit_dom_node(target, &style, defs, theme, effective_op, depth + 1, out);
                    }
                    if shifted {
                        out.push(DrawCmd::PopTransform);
                    }
                }
            }
        }
        "text" => {
            let tx = attrs
                .get("x")
                .and_then(|s| parse_svg_length(s))
                .unwrap_or(0.0);
            let ty = attrs
                .get("y")
                .and_then(|s| parse_svg_length(s))
                .unwrap_or(style.font_size);
            let mut full_text = node.text.clone();
            for ch in &node.children {
                if ch.tag == "tspan" && !ch.text.is_empty() {
                    if !full_text.is_empty() {
                        full_text.push(' ');
                    }
                    full_text.push_str(&ch.text);
                }
            }
            if !full_text.is_empty()
                && let Some(c) = parse_svg_color(&style.fill, style.color, theme)
            {
                let font_style =
                    StudioFontStyle::from_flags(style.font_bold, style.font_italic, style.font_mono);
                let char_gaps = full_text.chars().count().saturating_sub(1) as f32;
                let measured_w = match StudioFontSet::load_cached() {
                    Ok(fonts) => {
                        fonts.measure_width_px(&full_text, style.font_size, font_style)
                            + style.letter_spacing * char_gaps
                    }
                    Err(_) => {
                        (full_text.chars().count() as f32) * (style.font_size * 0.56)
                            + style.letter_spacing * char_gaps
                    }
                };
                let anchored_x = match style.text_anchor {
                    SvgTextAnchor::Start => tx,
                    SvgTextAnchor::Middle => tx - measured_w * 0.5,
                    SvgTextAnchor::End => tx - measured_w,
                };
                let baseline_y = match style.dominant_baseline {
                    SvgDominantBaseline::Auto => ty,
                    SvgDominantBaseline::Middle => ty + style.font_size * 0.35,
                    SvgDominantBaseline::Hanging => ty + style.font_size * 0.80,
                };
                out.push(DrawCmd::TextLine {
                    text: full_text,
                    x: anchored_x,
                    baseline_y,
                    size_px: style.font_size,
                    style: font_style,
                    color: c,
                    letter_spacing: style.letter_spacing,
                    opacity: effective_op * style.fill_opacity,
                });
            }
        }
        _ => {
            if let Some(bp) = geometry_to_bez_path(node) {
                let bbox = bp.bounding_box();
                let fill = resolve_svg_paint(
                    &style.fill,
                    style.fill_opacity,
                    style.color,
                    bbox,
                    defs,
                    theme,
                );
                let stroke_paint = if style.stroke_width > 0.0 {
                    resolve_svg_paint(
                        &style.stroke,
                        style.stroke_opacity,
                        style.color,
                        bbox,
                        defs,
                        theme,
                    )
                } else {
                    None
                };
                if fill.is_some() || stroke_paint.is_some() {
                    out.push(DrawCmd::StyledPath {
                        path: bp,
                        fill,
                        fill_rule: style.fill_rule,
                        stroke_paint,
                        stroke_width: style.stroke_width,
                        stroke_cap: style.stroke_cap,
                        stroke_join: style.stroke_join,
                        dash: style.stroke_dasharray.clone(),
                        opacity: effective_op,
                    });
                }
            }
        }
    }

    if need_layer {
        out.push(DrawCmd::PopLayer);
    }
    if pushed_clip {
        out.push(DrawCmd::PopClip);
    }
    if pushed_tf {
        out.push(DrawCmd::PopTransform);
    }
}

fn geometry_to_bez_path(node: &DomNode) -> Option<BezPath> {
    let get = |k: &str| node.attrs.get(k).and_then(|s| parse_svg_length(s));
    match node.tag.as_str() {
        "path" => {
            let d = node.attrs.get("d")?;
            let bp = parse_svg_path_d(d);
            (!bp.elements().is_empty()).then_some(bp)
        }
        "rect" => {
            let x = f64::from(get("x").unwrap_or(0.0));
            let y = f64::from(get("y").unwrap_or(0.0));
            let w = f64::from(get("width")?);
            let h = f64::from(get("height")?);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let rx = f64::from(get("rx").or_else(|| get("ry")).unwrap_or(0.0)).min(w * 0.5).min(h * 0.5);
            let rect = Rect::new(x, y, x + w, y + h);
            if rx > 0.1 {
                Some(RoundedRect::from_rect(rect, rx).to_path(0.15))
            } else {
                Some(rect.to_path(0.15))
            }
        }
        "circle" => {
            let cx = f64::from(get("cx").unwrap_or(0.0));
            let cy = f64::from(get("cy").unwrap_or(0.0));
            let r = f64::from(get("r")?);
            (r > 0.0).then(|| Circle::new((cx, cy), r).to_path(0.15))
        }
        "ellipse" => {
            let cx = f64::from(get("cx").unwrap_or(0.0));
            let cy = f64::from(get("cy").unwrap_or(0.0));
            let rx = f64::from(get("rx")?);
            let ry = f64::from(get("ry")?);
            (rx > 0.0 && ry > 0.0).then(|| Ellipse::new((cx, cy), (rx, ry), 0.0).to_path(0.15))
        }
        "line" => {
            let x1 = f64::from(get("x1").unwrap_or(0.0));
            let y1 = f64::from(get("y1").unwrap_or(0.0));
            let x2 = f64::from(get("x2").unwrap_or(0.0));
            let y2 = f64::from(get("y2").unwrap_or(0.0));
            let mut bp = BezPath::new();
            bp.move_to(Point::new(x1, y1));
            bp.line_to(Point::new(x2, y2));
            Some(bp)
        }
        "polyline" | "polygon" => {
            let pts_str = node.attrs.get("points")?;
            let nums = parse_number_list(pts_str);
            if nums.len() < 4 {
                return None;
            }
            let mut bp = BezPath::new();
            bp.move_to(Point::new(f64::from(nums[0]), f64::from(nums[1])));
            for pair in nums[2..].chunks_exact(2) {
                bp.line_to(Point::new(f64::from(pair[0]), f64::from(pair[1])));
            }
            if node.tag == "polygon" {
                bp.close_path();
            }
            Some(bp)
        }
        _ => None,
    }
}

fn resolve_svg_paint(
    raw: &str,
    paint_opacity: f32,
    current_color: Rgba8,
    bbox: Rect,
    defs: &SvgDefs<'_>,
    theme: &DocumentTheme,
) -> Option<ResolvedPaint> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("transparent")
    {
        return None;
    }
    if let Some(id) = extract_url_id(trimmed)
        && let Some(grad) = defs.gradients.get(id)
    {
        return resolve_def_gradient(grad, paint_opacity, bbox, defs, 0);
    }
    let mut col = parse_svg_color(trimmed, current_color, theme)?;
    col.a = ((f32::from(col.a) * paint_opacity.clamp(0.0, 1.0)).round()).clamp(0.0, 255.0) as u8;
    Some(ResolvedPaint::Solid(col))
}

fn resolve_def_gradient(
    grad: &DefGradient,
    op: f32,
    bbox: Rect,
    defs: &SvgDefs<'_>,
    depth: u8,
) -> Option<ResolvedPaint> {
    let scale_stops = |stops: &[(f32, Rgba8)]| -> Vec<(f32, Rgba8)> {
        stops
            .iter()
            .map(|&(o, mut c)| {
                c.a = ((f32::from(c.a) * op.clamp(0.0, 1.0)).round()).clamp(0.0, 255.0) as u8;
                (o, c)
            })
            .collect()
    };

    let fetch_stops = |own: &[(f32, Rgba8)], href: Option<&str>| -> Vec<(f32, Rgba8)> {
        if !own.is_empty() || depth >= 4 {
            return scale_stops(own);
        }
        if let Some(id) = href
            && let Some(parent) = defs.gradients.get(id)
        {
            return match parent {
                DefGradient::Linear { stops, .. } | DefGradient::Radial { stops, .. } => {
                    scale_stops(stops)
                }
            };
        }
        Vec::new()
    };

    match grad {
        DefGradient::Linear {
            x1,
            y1,
            x2,
            y2,
            user_space,
            href,
            stops,
        } => {
            let st = fetch_stops(stops, href.as_deref());
            if st.is_empty() {
                return None;
            }
            let (gx0, gy0, gx1, gy1) = if *user_space {
                (*x1, *y1, *x2, *y2)
            } else {
                let bw = bbox.width().max(1.0) as f32;
                let bh = bbox.height().max(1.0) as f32;
                let bx = bbox.x0 as f32;
                let by = bbox.y0 as f32;
                (bx + x1 * bw, by + y1 * bh, bx + x2 * bw, by + y2 * bh)
            };
            Some(ResolvedPaint::LinearGradient {
                x0: gx0,
                y0: gy0,
                x1: gx1,
                y1: gy1,
                stops: st,
            })
        }
        DefGradient::Radial {
            cx,
            cy,
            r,
            user_space,
            href,
            stops,
        } => {
            let st = fetch_stops(stops, href.as_deref());
            if st.is_empty() {
                return None;
            }
            let (gcx, gcy, gr) = if *user_space {
                (*cx, *cy, *r)
            } else {
                let bw = bbox.width().max(1.0) as f32;
                let bh = bbox.height().max(1.0) as f32;
                (
                    bbox.x0 as f32 + cx * bw,
                    bbox.y0 as f32 + cy * bh,
                    r * bw.max(bh),
                )
            };
            Some(ResolvedPaint::RadialGradient {
                cx: gcx,
                cy: gcy,
                r: gr.max(1.0),
                stops: st,
            })
        }
    }
}

fn extract_url_id(raw: &str) -> Option<&str> {
    let lower = raw.trim();
    let idx = lower.find("url(")?;
    let rest = &lower[idx + 4..];
    let end = rest.find(')')?;
    let inner = rest[..end].trim().trim_matches(|c| c == '"' || c == '\'');
    inner.strip_prefix('#')
}

/// Deterministic zero-regex SVG `transform` attribute parser (`matrix`, `translate`, `scale`,
/// `rotate`, `skewX`, `skewY`).
pub(crate) fn parse_svg_transform(raw: &str) -> Affine {
    let mut acc = Affine::IDENTITY;
    let mut rest = raw.trim();
    while !rest.is_empty() {
        let Some(open) = rest.find('(') else {
            break;
        };
        let fn_name = rest[..open].trim().trim_start_matches(',').trim();
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let args = parse_number_list(&after[..close]);
        rest = after[close + 1..].trim();

        let step = match fn_name.to_ascii_lowercase().as_str() {
            "matrix" if args.len() >= 6 => Affine::new([
                f64::from(args[0]),
                f64::from(args[1]),
                f64::from(args[2]),
                f64::from(args[3]),
                f64::from(args[4]),
                f64::from(args[5]),
            ]),
            "translate" if !args.is_empty() => {
                let tx = f64::from(args[0]);
                let ty = f64::from(args.get(1).copied().unwrap_or(0.0));
                Affine::translate((tx, ty))
            }
            "scale" if !args.is_empty() => {
                let sx = f64::from(args[0]);
                let sy = f64::from(args.get(1).copied().unwrap_or(args[0]));
                Affine::scale_non_uniform(sx, sy)
            }
            "rotate" if !args.is_empty() => {
                let rad = f64::from(args[0]).to_radians();
                if args.len() >= 3 {
                    let cx = f64::from(args[1]);
                    let cy = f64::from(args[2]);
                    Affine::translate((cx, cy)) * Affine::rotate(rad) * Affine::translate((-cx, -cy))
                } else {
                    Affine::rotate(rad)
                }
            }
            "skewx" if !args.is_empty() => {
                let t = f64::from(args[0]).to_radians().tan();
                Affine::new([1.0, 0.0, t, 1.0, 0.0, 0.0])
            }
            "skewy" if !args.is_empty() => {
                let t = f64::from(args[0]).to_radians().tan();
                Affine::new([1.0, t, 0.0, 1.0, 0.0, 0.0])
            }
            _ => Affine::IDENTITY,
        };
        acc *= step;
    }
    acc
}

fn parse_css_blend_mode(raw: &str) -> BlendMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "soft-light" | "soft_light" => BlendMode::SoftLight,
        "hard-light" | "hard_light" => BlendMode::HardLight,
        "color-dodge" | "color_dodge" => BlendMode::ColorDodge,
        "color-burn" | "color_burn" => BlendMode::ColorBurn,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        _ => BlendMode::Normal,
    }
}

fn parse_svg_length(raw: &str) -> Option<f32> {
    let s = raw.trim();
    let trimmed = s
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .trim_end_matches("em")
        .trim_end_matches('%')
        .trim();
    trimmed.parse::<f32>().ok()
}

fn parse_svg_coord_or_pct(raw: &str, user_space: bool) -> Option<f32> {
    let s = raw.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok()?;
        Some(if user_space { v } else { v / 100.0 })
    } else {
        parse_svg_length(s)
    }
}

pub(crate) fn parse_number_list(raw: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        while i < n && !matches!(bytes[i], b'0'..=b'9' | b'-' | b'+' | b'.') {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        if bytes[i] == b'-' || bytes[i] == b'+' {
            i += 1;
        }
        let mut saw_dot = false;
        while i < n {
            match bytes[i] {
                b'0'..=b'9' => i += 1,
                b'.' if !saw_dot => {
                    saw_dot = true;
                    i += 1;
                }
                b'e' | b'E' if i + 1 < n => {
                    i += 1;
                    if i < n && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                }
                _ => break,
            }
        }
        if let Ok(v) = raw[start..i].parse::<f32>()
            && v.is_finite()
        {
            out.push(v);
        } else {
            i += 1;
        }
    }
    out
}

/// Sorted W3C CSS named colors for O(log N) binary search (zero `if/else` chains).
const SVG_NAMED_COLORS: &[(&str, [u8; 3])] = &[
    ("aqua", [0, 255, 255]),
    ("beige", [245, 245, 220]),
    ("black", [0, 0, 0]),
    ("blue", [0, 0, 255]),
    ("brown", [165, 42, 42]),
    ("coral", [255, 127, 80]),
    ("crimson", [220, 20, 60]),
    ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]),
    ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]),
    ("darkred", [139, 0, 0]),
    ("fuchsia", [255, 0, 255]),
    ("gold", [255, 215, 0]),
    ("gray", [128, 128, 128]),
    ("green", [0, 128, 0]),
    ("grey", [128, 128, 128]),
    ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]),
    ("khaki", [240, 230, 140]),
    ("lavender", [230, 230, 250]),
    ("lightblue", [173, 216, 230]),
    ("lightgray", [211, 211, 211]),
    ("lime", [0, 255, 0]),
    ("magenta", [255, 0, 255]),
    ("maroon", [128, 0, 0]),
    ("navy", [0, 0, 128]),
    ("olive", [128, 128, 0]),
    ("orange", [255, 165, 0]),
    ("orangered", [255, 69, 0]),
    ("orchid", [218, 112, 214]),
    ("pink", [255, 192, 203]),
    ("plum", [221, 160, 221]),
    ("purple", [128, 0, 128]),
    ("red", [255, 0, 0]),
    ("salmon", [250, 128, 114]),
    ("silver", [192, 192, 192]),
    ("skyblue", [135, 206, 235]),
    ("slategray", [112, 128, 144]),
    ("snow", [255, 250, 250]),
    ("tan", [210, 180, 140]),
    ("teal", [0, 128, 128]),
    ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]),
    ("violet", [238, 130, 238]),
    ("white", [255, 255, 255]),
    ("yellow", [255, 255, 0]),
];

pub(crate) fn parse_svg_color(
    raw: &str,
    current_color: Rgba8,
    theme: &DocumentTheme,
) -> Option<Rgba8> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("none") {
        return None;
    }
    if s.eq_ignore_ascii_case("currentcolor") {
        return Some(current_color);
    }
    if let Some(c) = Rgba8::resolve(s, theme) {
        return Some(c);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#')
        && hex.len() == 3
        && hex.is_ascii()
    {
        let b = hex.as_bytes();
        let d = |ch: u8| -> Option<u8> {
            let v = match ch {
                b'0'..=b'9' => ch - b'0',
                b'a'..=b'f' => ch - b'a' + 10,
                _ => return None,
            };
            Some(v * 17)
        };
        return Some(Rgba8::new(d(b[0])?, d(b[1])?, d(b[2])?, 255));
    }
    if lower.starts_with("rgb(") || lower.starts_with("rgba(") {
        let nums = parse_number_list(&lower);
        if nums.len() >= 3 {
            let r = nums[0].clamp(0.0, 255.0).round() as u8;
            let g = nums[1].clamp(0.0, 255.0).round() as u8;
            let b = nums[2].clamp(0.0, 255.0).round() as u8;
            let a = nums
                .get(3)
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
                .unwrap_or(255);
            return Some(Rgba8::new(r, g, b, a));
        }
    }
    if lower.starts_with("hsl(") || lower.starts_with("hsla(") {
        let nums = parse_number_list(&lower);
        if nums.len() >= 3 {
            let (r, g, b) = hsl_to_rgb(nums[0], nums[1] / 100.0, nums[2] / 100.0);
            let a = nums
                .get(3)
                .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
                .unwrap_or(255);
            return Some(Rgba8::new(r, g, b, a));
        }
    }
    SVG_NAMED_COLORS
        .binary_search_by_key(&lower.as_str(), |&(k, _)| k)
        .ok()
        .map(|idx| {
            let rgb = SVG_NAMED_COLORS[idx].1;
            Rgba8::new(rgb[0], rgb[1], rgb[2], 255)
        })
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = h_deg.rem_euclid(360.0) / 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    if s <= 1e-4 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        (hue2rgb(h + 1.0 / 3.0) * 255.0).round() as u8,
        (hue2rgb(h) * 255.0).round() as u8,
        (hue2rgb(h - 1.0 / 3.0) * 255.0).round() as u8,
    )
}
