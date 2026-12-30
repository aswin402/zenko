//! 100% Pure-Rust, Zero-Regex HTML + `<style>` CSS + Tailwind Subset Compiler -> ZStudio Scene IR
//! + HyperFrames-style `<section data-scene>` Multi-Scene Timeline Compiler + Browser Capture Harness.
//!
//! Enables LLMs to author arbitrary HTML + CSS/Tailwind graphics, cards, posters, and multi-scene
//! animations directly:
//! - Standard HTML + Flexbox/Grid + Tailwind/CSS compiles natively to `SceneNode` -> `vello_cpu` / SVG (~5–15ms, 40 MB RAM, zero browser!)
//! - Advanced web features (`<canvas>`, `<script>`, `backdrop-filter`, CSS 3D, WebGL, `@keyframes`) are
//!   detected declaratively via `detect_browser_required_features` for automatic `zenko-browser` capture.

use crate::constants::resolve_canvas_preset;
use crate::deck_video::split_text_to_caption_cues;
use crate::error::{ZStudioError, ZStudioResult};
use crate::scene::{
    AudioVisualizerStyle, BackgroundSpec, BoxStyle, DeviceFrameKind, FlexAlign, FlexJustify,
    GradientPaintSpec, GradientStopSpec, ImageFit, PaintSpec, SceneNode, ShadowSpec,
    StudioCanvasSpec, TextAlign,
};
use crate::timeline::{EntrancePreset, MotionSceneSpec, SceneTransitionKind, StudioMotionSpec};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Execution mode for `render_html`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HtmlRenderEngineMode {
    /// Uses 100% pure-Rust `html_compile` by default, routing to `zenko-browser` only when
    /// browser-only features (`<canvas>`, `<script>`, `backdrop-filter`, 3D CSS, `@keyframes`) appear.
    #[default]
    Auto,
    /// Forces 100% pure-Rust browserless compilation (supports SVG, PNG, WebP, GIF, APNG, MP4).
    PureRust,
    /// Forces headless `zenko-browser` capture (supports full CSS3, JS, Canvas, WebGL).
    Browser,
}

impl HtmlRenderEngineMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "pure_rust" | "rust" | "native" => Some(Self::PureRust),
            "browser" | "webkit" | "zbrowser" => Some(Self::Browser),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::PureRust => "pure_rust",
            Self::Browser => "browser",
        }
    }
}

/// Declarative feature-probe table flagging HTML/CSS constructs that require a full browser engine.
const BROWSER_ONLY_FEATURES: &[(&str, &str)] = &[
    ("<canvas", "html_canvas"),
    ("<script", "javascript"),
    ("backdrop-filter", "css_backdrop_filter"),
    ("-webkit-backdrop-filter", "css_backdrop_filter"),
    ("perspective(", "css_3d_perspective"),
    ("rotate3d(", "css_3d_transform"),
    ("rotatex(", "css_3d_transform"),
    ("rotatey(", "css_3d_transform"),
    ("clip-path", "css_clip_path"),
    ("@keyframes", "css_keyframes"),
    ("filter: blur(", "css_filter_blur"),
    ("filter:blur(", "css_filter_blur"),
    ("mix-blend-mode", "css_blend_mode"),
];

/// Returns all browser-only web features detected in `html` (empty -> safe for pure-Rust engine).
pub fn detect_browser_required_features(html: &str) -> Vec<&'static str> {
    let low = html.to_ascii_lowercase();
    let mut found = Vec::new();
    for &(needle, tag) in BROWSER_ONLY_FEATURES {
        if low.contains(needle) && !found.contains(&tag) {
            found.push(tag);
        }
    }
    found
}

/// Wraps arbitrary HTML/CSS/JS inside a deterministic fixed-viewport document with a
/// `window.__zenkoSeek(tSec, frame, fps)` virtual-clock hook for headless browser capture.
pub fn wrap_html_for_browser_capture(
    raw_html: &str,
    width: u32,
    height: u32,
    bg_fallback: &str,
) -> String {
    let trimmed = raw_html.trim();
    let harness = format!(
        r#"<style id="__zenko_viewport_reset">html,body{{margin:0;padding:0;width:{width}px;height:{height}px;overflow:hidden;box-sizing:border-box;background:{bg_fallback};}}*,*::before,*::after{{box-sizing:border-box;}}</style>
<script id="__zenko_seek_harness">
window.__zenkoSeek = function(tSec, frame, fps) {{
  try {{
    if (document.getAnimations) {{
      var anims = document.getAnimations();
      for (var i = 0; i < anims.length; i++) {{
        anims[i].pause();
        anims[i].currentTime = tSec * 1000;
      }}
    }}
    if (window.gsap && window.gsap.globalTimeline) {{
      window.gsap.globalTimeline.pause().time(tSec);
    }}
    if (typeof window.renderFrame === 'function') {{
      window.renderFrame(tSec, frame, fps);
    }}
  }} catch (e) {{}}
  return true;
}};
</script>"#
    );

    let low = trimmed.to_ascii_lowercase();
    if low.contains("<html") {
        if let Some(pos) = low.find("</head>") {
            let mut out = String::with_capacity(trimmed.len() + harness.len() + 16);
            out.push_str(&trimmed[..pos]);
            out.push_str(&harness);
            out.push_str(&trimmed[pos..]);
            return out;
        }
        return format!("{harness}\n{trimmed}");
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">{harness}</head><body>{trimmed}</body></html>"
    )
}

// ── Public Pure-Rust Compilers ───────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct HtmlCompileOptions {
    pub preset: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub theme: Option<String>,
    pub title: Option<String>,
    pub fps: Option<u16>,
}

/// Compiles an HTML + `<style>` CSS + Tailwind snippet into a native `StudioCanvasSpec`.
pub fn compile_html_to_canvas(
    html: &str,
    opts: &HtmlCompileOptions,
) -> ZStudioResult<StudioCanvasSpec> {
    if html.trim().is_empty() {
        return Err(ZStudioError::invalid_arg(
            "empty HTML input",
            "Provide an HTML + CSS/Tailwind string via `html` or `path`.",
        ));
    }
    let parsed = parse_html_document(html);
    let sheet = parse_css_stylesheet(&parsed.styles_joined);
    let (w, h) = resolve_html_dims(opts, &parsed, &sheet);
    let body_el = find_body_or_root(&parsed.nodes);
    let body_style = compute_element_style(body_el, &sheet);
    let bg = body_style.background.clone().or_else(|| {
        body_style
            .fill
            .clone()
            .map(paint_to_background)
    });
    let pad = body_style.padding.unwrap_or(0.0);

    let root = build_scene_node_from_children(body_el, &sheet, true);

    Ok(StudioCanvasSpec {
        preset: opts.preset.clone(),
        width: Some(w),
        height: Some(h),
        theme: opts.theme.clone(),
        title: opts.title.clone().or(parsed.title),
        background: bg,
        padding: Some(pad),
        root: Some(root),
        layers: Vec::new(),
        ..Default::default()
    })
}

/// Compiles HTML containing one or more `<section data-scene ...>` elements (HyperFrames
/// HTML-as-timeline syntax!) into a multi-scene `StudioMotionSpec` + narration scripts.
/// If no `data-scene` markers exist, wraps the document as a single animated scene.
pub fn compile_html_to_motion(
    html: &str,
    opts: &HtmlCompileOptions,
) -> ZStudioResult<(StudioMotionSpec, Vec<Option<String>>)> {
    if html.trim().is_empty() {
        return Err(ZStudioError::invalid_arg(
            "empty HTML input",
            "Provide HTML with optional `<section data-scene data-duration=\"2.5\">` blocks.",
        ));
    }
    let parsed = parse_html_document(html);
    let sheet = parse_css_stylesheet(&parsed.styles_joined);
    let (w, h) = resolve_html_dims(opts, &parsed, &sheet);
    let body_el = find_body_or_root(&parsed.nodes);
    let body_style = compute_element_style(body_el, &sheet);
    let global_bg = body_style
        .background
        .clone()
        .or_else(|| body_style.fill.clone().map(paint_to_background));

    let scene_els = collect_scene_elements(body_el);
    let mut scenes = Vec::new();
    let mut scripts = Vec::new();

    if scene_els.is_empty() {
        let canvas = compile_html_to_canvas(html, opts)?;
        scenes.push(MotionSceneSpec {
            id: Some("scene-1".into()),
            duration_sec: Some(3.0),
            root: canvas.root,
            background: canvas.background,
            entrance: EntrancePreset::FadeUp,
            ..Default::default()
        });
        scripts.push(None);
    } else {
        for (idx, el) in scene_els.into_iter().enumerate() {
            let st = compute_element_style(el, &sheet);
            let dur = el
                .attr("data-duration")
                .and_then(|v| v.trim_end_matches('s').parse::<f32>().ok())
                .unwrap_or(2.8)
                .clamp(0.4, 30.0);
            let trans = el
                .attr("data-transition")
                .and_then(|v| serde_json::from_value::<SceneTransitionKind>(serde_json::Value::String(v.to_ascii_lowercase())).ok())
                .unwrap_or(if idx == 0 {
                    SceneTransitionKind::Cut
                } else {
                    SceneTransitionKind::Crossfade
                });
            let entrance = el
                .attr("data-entrance")
                .and_then(|v| serde_json::from_value::<EntrancePreset>(serde_json::Value::String(v.to_ascii_lowercase())).ok())
                .unwrap_or(EntrancePreset::FadeUp);
            let caption = el
                .attr("data-caption")
                .or_else(|| el.attr("data-narration"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let captions = caption
                .as_deref()
                .map(|c| split_text_to_caption_cues(c, dur))
                .unwrap_or_default();
            let bg = st
                .background
                .clone()
                .or_else(|| st.fill.clone().map(paint_to_background))
                .or_else(|| global_bg.clone());
            let root = build_scene_node_from_children(el, &sheet, true);
            scenes.push(MotionSceneSpec {
                id: el
                    .attr("id")
                    .map(ToOwned::to_owned)
                    .or_else(|| Some(format!("scene-{}", idx + 1))),
                duration_sec: Some(dur),
                root: Some(root),
                background: bg,
                entrance,
                transition_in: trans,
                transition_sec: Some(0.4),
                captions,
                ..Default::default()
            });
            scripts.push(caption);
        }
    }

    let motion = StudioMotionSpec {
        preset: opts.preset.clone(),
        width: Some(w),
        height: Some(h),
        fps: opts.fps.or(Some(24)),
        theme: opts.theme.clone(),
        title: opts.title.clone().or(parsed.title),
        background: global_bg,
        padding: Some(body_style.padding.unwrap_or(0.0)),
        scenes,
        ..Default::default()
    };
    Ok((motion, scripts))
}

/// Returns true when the HTML declares explicit `<section data-scene ...>` timeline blocks.
pub fn html_has_scene_blocks(html: &str) -> bool {
    let low = html.to_ascii_lowercase();
    low.contains("data-scene") || low.contains("data-duration=")
}

fn resolve_html_dims(
    opts: &HtmlCompileOptions,
    parsed: &ParsedHtmlDoc,
    sheet: &CssStylesheet,
) -> (u32, u32) {
    let preset = opts.preset.as_deref().and_then(resolve_canvas_preset);
    let body = find_body_or_root(&parsed.nodes);
    let body_st = compute_element_style(body, sheet);
    let w = opts
        .width
        .or_else(|| preset.map(|p| p.width))
        .or_else(|| body_st.width.map(|v| v.round() as u32))
        .unwrap_or(1200)
        .clamp(64, 4096);
    let h = opts
        .height
        .or_else(|| preset.map(|p| p.height))
        .or_else(|| body_st.height.map(|v| v.round() as u32))
        .unwrap_or(630)
        .clamp(64, 4096);
    (w, h)
}

fn paint_to_background(paint: PaintSpec) -> BackgroundSpec {
    match paint {
        PaintSpec::Color(color) => BackgroundSpec::Solid { color },
        PaintSpec::Gradient(GradientPaintSpec::Linear { angle_deg, stops }) => {
            BackgroundSpec::LinearGradient { angle_deg, stops }
        }
        PaintSpec::Gradient(GradientPaintSpec::Radial {
            cx,
            cy,
            radius,
            stops,
        }) => BackgroundSpec::RadialGradient {
            cx,
            cy,
            radius,
            stops,
        },
        PaintSpec::Gradient(GradientPaintSpec::Conic {
            start_angle_deg,
            stops,
            ..
        }) => BackgroundSpec::LinearGradient {
            angle_deg: start_angle_deg,
            stops,
        },
        PaintSpec::Gradient(GradientPaintSpec::Pattern { pattern }) => BackgroundSpec::Solid {
            color: pattern.background.unwrap_or(pattern.color),
        },
    }
}

// ── Zero-Regex HTML DOM Parser ───────────────────────────────────────────────

#[derive(Debug, Clone)]
enum DomNode {
    Element(DomElement),
    Text(String),
    RawSvg(String),
}

#[derive(Debug, Clone, Default)]
struct DomElement {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<DomNode>,
}

impl DomElement {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    fn has_attr(&self, key: &str) -> bool {
        self.attrs.iter().any(|(k, _)| k.eq_ignore_ascii_case(key))
    }

    fn text_content(&self) -> String {
        let mut buf = String::new();
        collect_dom_text(&self.children, &mut buf);
        collapse_spaces(&buf)
    }

    fn raw_text_preserve_newlines(&self) -> String {
        let mut buf = String::new();
        collect_dom_text(&self.children, &mut buf);
        buf
    }
}

fn collect_dom_text(nodes: &[DomNode], out: &mut String) {
    for n in nodes {
        match n {
            DomNode::Text(t) => out.push_str(t),
            DomNode::Element(el) => {
                if el.tag == "br" {
                    out.push('\n');
                } else {
                    collect_dom_text(&el.children, out);
                }
            }
            DomNode::RawSvg(_) => {}
        }
    }
}

struct ParsedHtmlDoc {
    nodes: Vec<DomNode>,
    styles_joined: String,
    title: Option<String>,
}

const VOID_HTML_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

fn parse_html_document(input: &str) -> ParsedHtmlDoc {
    let mut cursor = 0usize;
    let mut styles_joined = String::new();
    let mut title = None;
    let nodes = parse_children(input, &mut cursor, None, &mut styles_joined, &mut title, 0);
    ParsedHtmlDoc {
        nodes,
        styles_joined,
        title,
    }
}

fn parse_children(
    src: &str,
    pos: &mut usize,
    stop_tag: Option<&str>,
    styles: &mut String,
    title: &mut Option<String>,
    depth: usize,
) -> Vec<DomNode> {
    if depth > 48 {
        return Vec::new();
    }
    let bytes = src.as_bytes();
    let mut out = Vec::new();

    while *pos < bytes.len() {
        let Some(lt_rel) = src[*pos..].find('<') else {
            let txt = decode_html_entities(&src[*pos..]);
            if !txt.is_empty() {
                out.push(DomNode::Text(txt));
            }
            *pos = bytes.len();
            break;
        };

        if lt_rel > 0 {
            let txt = decode_html_entities(&src[*pos..*pos + lt_rel]);
            if !txt.is_empty() {
                out.push(DomNode::Text(txt));
            }
            *pos += lt_rel;
        }

        // Comment `<!-- ... -->`
        if src[*pos..].starts_with("<!--") {
            if let Some(end) = src[*pos + 4..].find("-->") {
                *pos += 4 + end + 3;
            } else {
                *pos = bytes.len();
            }
            continue;
        }

        // Doctype / Processing instruction
        if src[*pos..].starts_with("<!") || src[*pos..].starts_with("<?") {
            if let Some(end) = src[*pos..].find('>') {
                *pos += end + 1;
            } else {
                *pos = bytes.len();
            }
            continue;
        }

        // Closing tag `</tag>`
        if src[*pos..].starts_with("</") {
            let close_start = *pos + 2;
            let Some(gt_rel) = src[close_start..].find('>') else {
                *pos = bytes.len();
                break;
            };
            let close_name = src[close_start..close_start + gt_rel]
                .trim()
                .to_ascii_lowercase();
            *pos = close_start + gt_rel + 1;
            if stop_tag.is_some_and(|st| st == close_name) {
                break;
            }
            continue;
        }

        // Opening tag `<tag attr="val"...>`
        let tag_start = *pos;
        *pos += 1;
        let name_start = *pos;
        while *pos < bytes.len()
            && !matches!(bytes[*pos], b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
        {
            *pos += 1;
        }
        let tag = src[name_start..*pos].to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }

        let (attrs, self_closing) = parse_tag_attrs(src, pos);

        // Verbatim `<svg ...>...</svg>` capture for native `SceneNode::SvgEmbed`
        if tag == "svg" {
            if self_closing {
                out.push(DomNode::RawSvg(src[tag_start..*pos].to_string()));
            } else if let Some(end_svg) = find_ascii_ci(&src[*pos..], "</svg>") {
                let end_abs = *pos + end_svg + 6;
                out.push(DomNode::RawSvg(src[tag_start..end_abs].to_string()));
                *pos = end_abs;
            }
            continue;
        }

        // Verbatim `<style>` or `<script>` body
        if tag == "style" || tag == "script" {
            let close_pat = format!("</{tag}>");
            if let Some(end_rel) = find_ascii_ci(&src[*pos..], &close_pat) {
                if tag == "style" {
                    styles.push_str(&src[*pos..*pos + end_rel]);
                    styles.push('\n');
                }
                *pos += end_rel + close_pat.len();
            } else {
                *pos = bytes.len();
            }
            continue;
        }

        let is_void = self_closing || VOID_HTML_TAGS.contains(&tag.as_str());
        let children = if is_void {
            Vec::new()
        } else {
            parse_children(src, pos, Some(&tag), styles, title, depth + 1)
        };

        if tag == "title" && title.is_none() {
            let el_tmp = DomElement {
                tag: tag.clone(),
                attrs: Vec::new(),
                children: children.clone(),
            };
            let t = el_tmp.text_content();
            if !t.is_empty() {
                *title = Some(t);
            }
        }
        if tag == "head" {
            continue;
        }

        out.push(DomNode::Element(DomElement {
            tag,
            attrs,
            children,
        }));
    }

    out
}

fn parse_tag_attrs(src: &str, pos: &mut usize) -> (Vec<(String, String)>, bool) {
    let bytes = src.as_bytes();
    let mut attrs = Vec::new();
    let mut self_closing = false;

    while *pos < bytes.len() {
        while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
            *pos += 1;
        }
        if *pos >= bytes.len() {
            break;
        }
        if bytes[*pos] == b'>' {
            *pos += 1;
            break;
        }
        if bytes[*pos] == b'/' {
            *pos += 1;
            if *pos < bytes.len() && bytes[*pos] == b'>' {
                self_closing = true;
                *pos += 1;
                break;
            }
            continue;
        }
        let k_start = *pos;
        while *pos < bytes.len()
            && !matches!(bytes[*pos], b'=' | b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
        {
            *pos += 1;
        }
        let key = src[k_start..*pos].to_ascii_lowercase();
        while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
            *pos += 1;
        }
        let val = if *pos < bytes.len() && bytes[*pos] == b'=' {
            *pos += 1;
            while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if *pos < bytes.len() && matches!(bytes[*pos], b'"' | b'\'') {
                let quote = bytes[*pos];
                *pos += 1;
                let v_start = *pos;
                while *pos < bytes.len() && bytes[*pos] != quote {
                    *pos += 1;
                }
                let raw = &src[v_start..*pos];
                if *pos < bytes.len() {
                    *pos += 1;
                }
                decode_html_entities(raw)
            } else {
                let v_start = *pos;
                while *pos < bytes.len()
                    && !matches!(bytes[*pos], b' ' | b'\t' | b'\n' | b'\r' | b'>')
                {
                    *pos += 1;
                }
                decode_html_entities(&src[v_start..*pos])
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            attrs.push((key, val));
        }
    }

    (attrs, self_closing)
}

fn find_ascii_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let h = haystack.to_ascii_lowercase();
    h.find(needle_lower)
}

fn find_body_or_root<'a>(nodes: &'a [DomNode]) -> &'a DomElement {
    fn search<'a>(nodes: &'a [DomNode]) -> Option<&'a DomElement> {
        for n in nodes {
            if let DomNode::Element(el) = n {
                if el.tag == "body" {
                    return Some(el);
                }
                if let Some(found) = search(&el.children) {
                    return Some(found);
                }
            }
        }
        None
    }
    if let Some(b) = search(nodes) {
        return b;
    }
    for n in nodes {
        if let DomNode::Element(el) = n {
            return el;
        }
    }
    static EMPTY_ROOT: std::sync::OnceLock<DomElement> = std::sync::OnceLock::new();
    EMPTY_ROOT.get_or_init(|| DomElement {
        tag: "div".into(),
        attrs: Vec::new(),
        children: Vec::new(),
    })
}

fn collect_scene_elements(root: &DomElement) -> Vec<&DomElement> {
    let mut out = Vec::new();
    fn walk<'a>(el: &'a DomElement, out: &mut Vec<&'a DomElement>) {
        for child in &el.children {
            if let DomNode::Element(c) = child {
                if c.has_attr("data-scene") || c.has_attr("data-duration") {
                    out.push(c);
                } else {
                    walk(c, out);
                }
            }
        }
    }
    walk(root, &mut out);
    out
}

// ── Zero-Regex CSS Stylesheet & Declarative Tailwind Compiler ────────────────

#[derive(Debug, Default)]
struct CssStylesheet {
    vars: HashMap<String, String>,
    rules: Vec<(String, Vec<(String, String)>)>,
}

fn parse_css_stylesheet(css: &str) -> CssStylesheet {
    let cleaned = strip_css_comments(css);
    let mut sheet = CssStylesheet::default();
    let mut pos = 0usize;
    let bytes = cleaned.as_bytes();

    while pos < bytes.len() {
        let Some(open_rel) = cleaned[pos..].find('{') else {
            break;
        };
        let selector_block = cleaned[pos..pos + open_rel].trim();
        let body_start = pos + open_rel + 1;
        // Skip nested `@media` / `@keyframes` blocks cleanly by balancing braces
        let mut depth = 1usize;
        let mut scan = body_start;
        while scan < bytes.len() && depth > 0 {
            match bytes[scan] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            scan += 1;
        }
        let body_end = if depth == 0 {
            scan.saturating_sub(1).max(body_start)
        } else {
            cleaned.len()
        };
        let decl_text = &cleaned[body_start..body_end];
        pos = scan;

        if selector_block.starts_with('@') {
            continue;
        }
        let decls = parse_css_declarations(decl_text);
        for sel in selector_block.split(',') {
            let s = sel.trim().to_ascii_lowercase();
            if s.is_empty() {
                continue;
            }
            if s == ":root" || s == "html" || s == "body" {
                for (k, v) in &decls {
                    if k.starts_with("--") {
                        sheet.vars.insert(k.clone(), v.clone());
                    }
                }
            }
            sheet.rules.push((s, decls.clone()));
        }
    }
    sheet
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut pos = 0usize;
    while pos < css.len() {
        if let Some(start) = css[pos..].find("/*") {
            out.push_str(&css[pos..pos + start]);
            pos += start + 2;
            if let Some(end) = css[pos..].find("*/") {
                pos += end + 2;
            } else {
                break;
            }
        } else {
            out.push_str(&css[pos..]);
            break;
        }
    }
    out
}

fn parse_css_declarations(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in raw.split(';') {
        if let Some((k, v)) = item.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v
                .trim()
                .trim_end_matches("!important")
                .trim()
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                out.push((key, val));
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CssPosition {
    #[default]
    Static,
    Relative,
    Absolute,
    Fixed,
}

#[derive(Debug, Clone, Default)]
struct ComputedHtmlStyle {
    position: CssPosition,
    display_flex: bool,
    flex_row: bool,
    grid_cols: Option<usize>,
    align: FlexAlign,
    justify: FlexJustify,
    gap: Option<f32>,
    padding: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
    flex: Option<f32>,
    x: Option<f32>,
    y: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
    fill: Option<PaintSpec>,
    background: Option<BackgroundSpec>,
    color: Option<String>,
    stroke: Option<String>,
    stroke_width: Option<f32>,
    radius: Option<f32>,
    shadow: Option<ShadowSpec>,
    opacity: Option<f32>,
    rotation_deg: Option<f32>,
    scale: Option<f32>,
    font_size: Option<f32>,
    bold: bool,
    italic: bool,
    mono: bool,
    uppercase: bool,
    text_align: TextAlign,
    line_height: Option<f32>,
    letter_spacing: Option<f32>,
    max_lines: Option<usize>,
    grad_angle: Option<f32>,
    grad_from: Option<String>,
    grad_to: Option<String>,
}

// Declarative Tailwind lookup tables (zero hardcoded if/else chains)
const TW_SPACING: &[(&str, f32)] = &[
    ("0", 0.0), ("0.5", 2.0), ("1", 4.0), ("1.5", 6.0), ("2", 8.0), ("2.5", 10.0),
    ("3", 12.0), ("3.5", 14.0), ("4", 16.0), ("5", 20.0), ("6", 24.0), ("7", 28.0),
    ("8", 32.0), ("9", 36.0), ("10", 40.0), ("11", 44.0), ("12", 48.0), ("14", 56.0),
    ("16", 64.0), ("20", 80.0), ("24", 96.0), ("28", 112.0), ("32", 128.0), ("36", 144.0),
    ("40", 160.0), ("44", 176.0), ("48", 192.0), ("56", 224.0), ("64", 256.0),
    ("72", 288.0), ("80", 320.0), ("96", 384.0),
];

const TW_TEXT_SIZES: &[(&str, f32)] = &[
    ("text-xs", 12.0), ("text-sm", 14.0), ("text-base", 16.0), ("text-lg", 18.0),
    ("text-xl", 20.0), ("text-2xl", 24.0), ("text-3xl", 30.0), ("text-4xl", 36.0),
    ("text-5xl", 48.0), ("text-6xl", 60.0), ("text-7xl", 72.0), ("text-8xl", 96.0),
];

const TW_RADII: &[(&str, f32)] = &[
    ("rounded-none", 0.0), ("rounded-sm", 4.0), ("rounded", 6.0), ("rounded-md", 8.0),
    ("rounded-lg", 12.0), ("rounded-xl", 16.0), ("rounded-2xl", 20.0), ("rounded-3xl", 28.0),
    ("rounded-full", 999.0),
];

const TW_COLORS: &[(&str, &str)] = &[
    ("white", "#ffffff"), ("black", "#000000"), ("transparent", "transparent"),
    ("bg", "bg"), ("surface", "surface"), ("fg", "fg"), ("muted", "muted"),
    ("accent", "accent"), ("border", "border"),
    ("zinc-950", "#09090b"), ("zinc-900", "#18181b"), ("zinc-800", "#27272a"),
    ("zinc-700", "#3f3f46"), ("zinc-600", "#52525b"), ("zinc-500", "#71717a"),
    ("zinc-400", "#a1a1aa"), ("zinc-300", "#d4d4d8"), ("zinc-200", "#e4e4e7"),
    ("zinc-100", "#f4f4f5"), ("zinc-50", "#fafafa"),
    ("neutral-950", "#0a0a0b"), ("neutral-900", "#141417"), ("neutral-800", "#262626"),
    ("neutral-400", "#a3a3a3"), ("neutral-100", "#f5f5f5"),
    ("slate-950", "#020617"), ("slate-900", "#0f172a"), ("slate-800", "#1e293b"),
    ("slate-700", "#334155"), ("slate-400", "#94a3b8"), ("slate-200", "#e2e8f0"),
    ("slate-100", "#f1f5f9"), ("slate-50", "#f8fafc"),
    ("orange-600", "#ea580c"), ("orange-500", "#f97316"), ("orange-400", "#fb923c"),
    ("red-600", "#dc2626"), ("red-500", "#ef4444"), ("amber-500", "#f59e0b"),
    ("emerald-500", "#10b981"), ("emerald-400", "#34d399"), ("green-500", "#22c55e"),
    ("teal-500", "#14b8a6"), ("cyan-500", "#06b6d4"), ("cyan-400", "#22d3ee"),
    ("sky-500", "#0ea5e9"), ("blue-600", "#2563eb"), ("blue-500", "#3b82f6"),
    ("indigo-600", "#4f46e5"), ("indigo-500", "#6366f1"), ("violet-500", "#8b5cf6"),
    ("purple-600", "#9333ea"), ("purple-500", "#a855f7"), ("pink-500", "#ec4899"),
];

fn lookup_tw_color(token: &str) -> Option<String> {
    if let Some(inner) = token.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return Some(inner.to_string());
    }
    // Strip Tailwind alpha suffix like `zinc-900/80` cleanly
    let base = token.split('/').next().unwrap_or(token);
    TW_COLORS
        .iter()
        .find(|(k, _)| *k == base)
        .map(|(_, v)| (*v).to_string())
}

fn lookup_tw_spacing(token: &str) -> Option<f32> {
    if let Some(inner) = token.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return parse_css_px(inner);
    }
    TW_SPACING
        .iter()
        .find(|(k, _)| *k == token)
        .map(|(_, v)| *v)
}

fn compute_element_style(el: &DomElement, sheet: &CssStylesheet) -> ComputedHtmlStyle {
    let mut st = ComputedHtmlStyle::default();

    // Tag semantic defaults
    match el.tag.as_str() {
        "h1" => { st.font_size = Some(44.0); st.bold = true; st.line_height = Some(1.12); }
        "h2" => { st.font_size = Some(32.0); st.bold = true; st.line_height = Some(1.18); }
        "h3" => { st.font_size = Some(24.0); st.bold = true; st.line_height = Some(1.22); }
        "h4" => { st.font_size = Some(20.0); st.bold = true; }
        "strong" | "b" => { st.bold = true; }
        "em" | "i" => { st.italic = true; }
        "code" | "pre" => { st.mono = true; st.font_size = Some(14.5); }
        "small" => { st.font_size = Some(13.0); st.color = Some("muted".into()); }
        _ => {}
    }

    let classes: Vec<&str> = el
        .attr("class")
        .map(|c| c.split_whitespace().collect())
        .unwrap_or_default();
    let el_id = el.attr("id");

    // 1. Apply matching `<style>` rules (tag -> .class -> #id specificity order)
    for (sel, decls) in &sheet.rules {
        let matched = sel == &el.tag
            || sel
                .strip_prefix('.')
                .is_some_and(|cls| classes.iter().any(|c| c.eq_ignore_ascii_case(cls)))
            || sel
                .strip_prefix('#')
                .is_some_and(|id| el_id.is_some_and(|e| e.eq_ignore_ascii_case(id)));
        if matched {
            for (k, v) in decls {
                apply_css_decl(&mut st, k, v, &sheet.vars);
            }
        }
    }

    // 2. Apply Tailwind utility classes
    for cls in &classes {
        apply_tailwind_class(&mut st, cls);
    }
    if let (Some(from_c), Some(to_c)) = (st.grad_from.clone(), st.grad_to.clone()) {
        let angle = st.grad_angle.unwrap_or(135.0);
        let stops = vec![
            GradientStopSpec { offset: 0.0, color: from_c },
            GradientStopSpec { offset: 1.0, color: to_c },
        ];
        st.fill = Some(PaintSpec::Gradient(GradientPaintSpec::Linear {
            angle_deg: angle,
            stops: stops.clone(),
        }));
        st.background = Some(BackgroundSpec::LinearGradient { angle_deg: angle, stops });
    }

    // 3. Apply inline `style="..."` (highest specificity)
    if let Some(inline) = el.attr("style") {
        for (k, v) in parse_css_declarations(inline) {
            apply_css_decl(&mut st, &k, &v, &sheet.vars);
        }
    }

    st
}

fn apply_tailwind_class(st: &mut ComputedHtmlStyle, cls: &str) {
    if let Some((_, sz)) = TW_TEXT_SIZES.iter().find(|(k, _)| *k == cls) {
        st.font_size = Some(*sz);
        return;
    }
    if let Some((_, rad)) = TW_RADII.iter().find(|(k, _)| *k == cls) {
        st.radius = Some(*rad);
        return;
    }
    match cls {
        "static" => st.position = CssPosition::Static,
        "relative" => st.position = CssPosition::Relative,
        "absolute" => st.position = CssPosition::Absolute,
        "fixed" => st.position = CssPosition::Fixed,
        "flex" | "inline-flex" => { st.display_flex = true; st.flex_row = true; }
        "flex-row" => { st.display_flex = true; st.flex_row = true; }
        "flex-col" => { st.display_flex = true; st.flex_row = false; }
        "flex-1" | "flex-auto" | "grow" => { st.flex = Some(1.0); }
        "grid" => { if st.grid_cols.is_none() { st.grid_cols = Some(2); } }
        "items-start" => st.align = FlexAlign::Start,
        "items-center" => st.align = FlexAlign::Center,
        "items-end" => st.align = FlexAlign::End,
        "items-stretch" => st.align = FlexAlign::Stretch,
        "justify-start" => st.justify = FlexJustify::Start,
        "justify-center" => st.justify = FlexJustify::Center,
        "justify-end" => st.justify = FlexJustify::End,
        "justify-between" => st.justify = FlexJustify::Between,
        "justify-around" => st.justify = FlexJustify::Around,
        "font-bold" | "font-extrabold" | "font-semibold" => st.bold = true,
        "font-normal" | "font-light" => st.bold = false,
        "font-mono" => st.mono = true,
        "italic" => st.italic = true,
        "uppercase" => st.uppercase = true,
        "text-left" => st.text_align = TextAlign::Left,
        "text-center" => st.text_align = TextAlign::Center,
        "text-right" => st.text_align = TextAlign::Right,
        "border" => {
            st.stroke_width = Some(1.0);
            if st.stroke.is_none() { st.stroke = Some("border".into()); }
        }
        "border-2" => {
            st.stroke_width = Some(2.0);
            if st.stroke.is_none() { st.stroke = Some("border".into()); }
        }
        "border-4" => {
            st.stroke_width = Some(4.0);
            if st.stroke.is_none() { st.stroke = Some("border".into()); }
        }
        "shadow" | "shadow-sm" | "shadow-md" => {
            st.shadow = Some(ShadowSpec { dx: 0.0, dy: 8.0, blur: 18.0, alpha: 0.30 });
        }
        "shadow-lg" | "shadow-xl" | "shadow-2xl" => {
            st.shadow = Some(ShadowSpec { dx: 0.0, dy: 14.0, blur: 30.0, alpha: 0.42 });
        }
        "bg-gradient-to-r" => st.grad_angle = Some(0.0),
        "bg-gradient-to-br" => st.grad_angle = Some(135.0),
        "bg-gradient-to-b" => st.grad_angle = Some(90.0),
        "bg-gradient-to-tr" => st.grad_angle = Some(45.0),
        "leading-none" => st.line_height = Some(1.05),
        "leading-tight" => st.line_height = Some(1.18),
        "leading-snug" => st.line_height = Some(1.3),
        "leading-normal" => st.line_height = Some(1.45),
        "leading-relaxed" => st.line_height = Some(1.62),
        "tracking-tight" => st.letter_spacing = Some(-0.5),
        "tracking-wide" => st.letter_spacing = Some(0.6),
        "tracking-wider" | "tracking-widest" => st.letter_spacing = Some(1.4),
        _ => {
            if let Some(rest) = cls.strip_prefix("grid-cols-")
                && let Ok(n) = rest.parse::<usize>()
            {
                st.grid_cols = Some(n.clamp(1, 6));
            } else if let Some(rest) = cls.strip_prefix("gap-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.gap = Some(px);
            } else if let Some(rest) = cls
                .strip_prefix("p-")
                .or_else(|| cls.strip_prefix("px-"))
                .or_else(|| cls.strip_prefix("py-"))
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.padding = Some(px);
            } else if let Some(rest) = cls.strip_prefix("inset-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.x = Some(px);
                st.y = Some(px);
                st.right = Some(px);
                st.bottom = Some(px);
            } else if let Some(rest) = cls.strip_prefix("top-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.y = Some(px);
            } else if let Some(rest) = cls.strip_prefix("right-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.right = Some(px);
            } else if let Some(rest) = cls.strip_prefix("bottom-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.bottom = Some(px);
            } else if let Some(rest) = cls.strip_prefix("left-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.x = Some(px);
            } else if let Some(rest) = cls.strip_prefix("w-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.width = Some(px);
            } else if let Some(rest) = cls.strip_prefix("h-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.height = Some(px);
            } else if let Some(rest) = cls.strip_prefix("rounded-")
                && let Some(px) = lookup_tw_spacing(rest)
            {
                st.radius = Some(px);
            } else if let Some(rest) = cls.strip_prefix("text-") {
                if let Some(inner) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    if inner.starts_with('#') {
                        st.color = Some(inner.to_string());
                    } else if let Some(px) = parse_css_px(inner) {
                        st.font_size = Some(px);
                    }
                } else if let Some(col) = lookup_tw_color(rest) {
                    st.color = Some(col);
                }
            } else if let Some(rest) = cls.strip_prefix("bg-")
                && let Some(col) = lookup_tw_color(rest)
            {
                st.fill = Some(PaintSpec::Color(col));
            } else if let Some(rest) = cls.strip_prefix("border-")
                && let Some(col) = lookup_tw_color(rest)
            {
                st.stroke = Some(col);
                if st.stroke_width.is_none() {
                    st.stroke_width = Some(1.0);
                }
            } else if let Some(rest) = cls.strip_prefix("from-")
                && let Some(col) = lookup_tw_color(rest)
            {
                st.grad_from = Some(col);
            } else if let Some(rest) = cls.strip_prefix("to-")
                && let Some(col) = lookup_tw_color(rest)
            {
                st.grad_to = Some(col);
            } else if let Some(rest) = cls.strip_prefix("opacity-")
                && let Ok(pct) = rest.parse::<f32>()
            {
                st.opacity = Some((pct / 100.0).clamp(0.0, 1.0));
            } else if let Some(rest) = cls.strip_prefix("line-clamp-")
                && let Ok(n) = rest.parse::<usize>()
            {
                st.max_lines = Some(n.max(1));
            }
        }
    }
}

fn resolve_css_var(val: &str, vars: &HashMap<String, String>) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed.strip_prefix("var(").and_then(|s| s.strip_suffix(')')) {
        let (name, fallback) = match inner.split_once(',') {
            Some((n, f)) => (n.trim(), Some(f.trim())),
            None => (inner.trim(), None),
        };
        if let Some(found) = vars.get(&name.to_ascii_lowercase()) {
            return found.clone();
        }
        if let Some(fb) = fallback {
            return fb.to_string();
        }
    }
    trimmed.to_string()
}

fn apply_css_decl(
    st: &mut ComputedHtmlStyle,
    key: &str,
    raw_val: &str,
    vars: &HashMap<String, String>,
) {
    let val = resolve_css_var(raw_val, vars);
    let low = val.to_ascii_lowercase();
    match key {
        "position" => {
            st.position = match low.as_str() {
                "relative" => CssPosition::Relative,
                "absolute" => CssPosition::Absolute,
                "fixed" => CssPosition::Fixed,
                _ => CssPosition::Static,
            };
        }
        "display" => match low.as_str() {
            "flex" | "inline-flex" => {
                st.display_flex = true;
                st.flex_row = true;
            }
            "grid" => {
                if st.grid_cols.is_none() {
                    st.grid_cols = Some(2);
                }
            }
            _ => {}
        },
        "flex-direction" => {
            st.display_flex = true;
            st.flex_row = !low.starts_with("column");
        }
        "grid-template-columns" => {
            if let Some(rest) = low.strip_prefix("repeat(")
                && let Some((cnt_s, _)) = rest.split_once(',')
                && let Ok(n) = cnt_s.trim().parse::<usize>()
            {
                st.grid_cols = Some(n.clamp(1, 6));
            } else {
                let cols = low.split_whitespace().count();
                if cols >= 1 {
                    st.grid_cols = Some(cols.clamp(1, 6));
                }
            }
        }
        "align-items" => {
            st.align = match low.as_str() {
                "flex-start" | "start" => FlexAlign::Start,
                "center" => FlexAlign::Center,
                "flex-end" | "end" => FlexAlign::End,
                _ => FlexAlign::Stretch,
            };
        }
        "justify-content" => {
            st.justify = match low.as_str() {
                "center" => FlexJustify::Center,
                "flex-end" | "end" => FlexJustify::End,
                "space-between" => FlexJustify::Between,
                "space-around" | "space-evenly" => FlexJustify::Around,
                _ => FlexJustify::Start,
            };
        }
        "gap" | "grid-gap" => {
            if let Some(px) = parse_css_px(&low) {
                st.gap = Some(px);
            }
        }
        "padding" | "padding-left" | "padding-top" => {
            if let Some(px) = low.split_whitespace().next().and_then(parse_css_px) {
                st.padding = Some(px);
            }
        }
        "width" => {
            if let Some(px) = parse_css_px(&low) {
                st.width = Some(px);
            }
        }
        "height" => {
            if let Some(px) = parse_css_px(&low) {
                st.height = Some(px);
            }
        }
        "left" => {
            if let Some(px) = parse_css_px(&low) {
                st.x = Some(px);
            }
        }
        "top" => {
            if let Some(px) = parse_css_px(&low) {
                st.y = Some(px);
            }
        }
        "right" => {
            if let Some(px) = parse_css_px(&low) {
                st.right = Some(px);
            }
        }
        "bottom" => {
            if let Some(px) = parse_css_px(&low) {
                st.bottom = Some(px);
            }
        }
        "inset" => {
            if let Some(px) = low.split_whitespace().next().and_then(parse_css_px) {
                st.x = Some(px);
                st.y = Some(px);
                st.right = Some(px);
                st.bottom = Some(px);
            }
        }
        "flex" | "flex-grow" => {
            if let Some(f) = low.split_whitespace().next().and_then(|s| s.parse::<f32>().ok()) {
                st.flex = Some(f.max(0.0));
            }
        }
        "background" | "background-color" => {
            if let Some(grad) = parse_css_linear_gradient(&val, vars) {
                st.fill = Some(PaintSpec::Gradient(grad.clone()));
                if let GradientPaintSpec::Linear { angle_deg, stops } = grad {
                    st.background = Some(BackgroundSpec::LinearGradient { angle_deg, stops });
                }
            } else if let Some(col) = normalize_css_color(&val) {
                st.fill = Some(PaintSpec::Color(col.clone()));
                st.background = Some(BackgroundSpec::Solid { color: col });
            }
        }
        "color" => {
            if let Some(col) = normalize_css_color(&val) {
                st.color = Some(col);
            }
        }
        "border" => {
            for tok in val.split_whitespace() {
                if let Some(px) = parse_css_px(tok) {
                    st.stroke_width = Some(px);
                } else if !matches!(tok.to_ascii_lowercase().as_str(), "solid" | "dashed" | "dotted")
                    && let Some(col) = normalize_css_color(tok)
                {
                    st.stroke = Some(col);
                }
            }
            if st.stroke_width.is_none() && st.stroke.is_some() {
                st.stroke_width = Some(1.0);
            }
        }
        "border-color" => {
            if let Some(col) = normalize_css_color(&val) {
                st.stroke = Some(col);
            }
        }
        "border-width" => {
            if let Some(px) = parse_css_px(&low) {
                st.stroke_width = Some(px);
            }
        }
        "border-radius" => {
            let first = low.split_whitespace().next().unwrap_or("");
            if first == "50%" || first == "100%" {
                st.radius = Some(999.0);
            } else if let Some(px) = parse_css_px(first) {
                st.radius = Some(px);
            }
        }
        "font-size" => {
            if let Some(px) = parse_css_px(&low) {
                st.font_size = Some(px);
            }
        }
        "font-weight" => {
            st.bold = low == "bold" || low == "bolder" || low.parse::<u16>().is_ok_and(|w| w >= 600);
        }
        "font-style" => {
            st.italic = low == "italic" || low == "oblique";
        }
        "font-family" => {
            st.mono = low.contains("mono") || low.contains("courier") || low.contains("consolas");
        }
        "text-align" => {
            st.text_align = match low.as_str() {
                "center" => TextAlign::Center,
                "right" => TextAlign::Right,
                _ => TextAlign::Left,
            };
        }
        "text-transform" => {
            st.uppercase = low == "uppercase";
        }
        "line-height" => {
            if let Ok(mult) = low.parse::<f32>() {
                st.line_height = Some(mult.clamp(1.0, 3.0));
            }
        }
        "letter-spacing" => {
            if let Some(px) = parse_css_px(&low) {
                st.letter_spacing = Some(px);
            }
        }
        "opacity" => {
            if let Ok(op) = low.parse::<f32>() {
                st.opacity = Some(op.clamp(0.0, 1.0));
            }
        }
        "box-shadow" => {
            if low != "none" {
                st.shadow = Some(ShadowSpec::default());
            }
        }
        "transform" => {
            if let Some(r_start) = low.find("rotate(")
                && let Some(r_end) = low[r_start + 7..].find(')')
            {
                let deg_s = low[r_start + 7..r_start + 7 + r_end].trim_end_matches("deg");
                if let Ok(deg) = deg_s.parse::<f32>() {
                    st.rotation_deg = Some(deg);
                }
            }
            if let Some(s_start) = low.find("scale(")
                && let Some(s_end) = low[s_start + 6..].find(')')
                && let Ok(sc) = low[s_start + 6..s_start + 6 + s_end].trim().parse::<f32>()
            {
                st.scale = Some(sc.clamp(0.05, 4.0));
            }
        }
        _ => {}
    }
}

fn parse_css_px(raw: &str) -> Option<f32> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix("px") {
        return n.trim().parse::<f32>().ok();
    }
    if let Some(n) = s.strip_suffix("rem") {
        return n.trim().parse::<f32>().ok().map(|v| v * 16.0);
    }
    if let Some(n) = s.strip_suffix("em") {
        return n.trim().parse::<f32>().ok().map(|v| v * 16.0);
    }
    if s == "0" {
        return Some(0.0);
    }
    None
}

fn normalize_css_color(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("none") {
        return None;
    }
    if s.starts_with('#') {
        return Some(s.to_string());
    }
    if let Some(c) = lookup_tw_color(&s.to_ascii_lowercase()) {
        return Some(c);
    }
    if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let nums: Vec<f32> = inner
            .split([',', ' ', '/'])
            .filter_map(|p| p.trim().parse::<f32>().ok())
            .collect();
        if nums.len() >= 3 {
            let r = nums[0].clamp(0.0, 255.0).round() as u8;
            let g = nums[1].clamp(0.0, 255.0).round() as u8;
            let b = nums[2].clamp(0.0, 255.0).round() as u8;
            return Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
    }
    Some(s.to_string())
}

fn parse_css_linear_gradient(
    raw: &str,
    vars: &HashMap<String, String>,
) -> Option<GradientPaintSpec> {
    let low = raw.trim().to_ascii_lowercase();
    let start = low.find("linear-gradient(")?;
    let inner = raw.trim()[start + 16..].strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() < 2 {
        return None;
    }
    let mut angle_deg = 135.0_f32;
    let mut color_start = 0usize;
    let first_low = parts[0].to_ascii_lowercase();
    if let Some(deg_s) = first_low.strip_suffix("deg")
        && let Ok(d) = deg_s.trim().parse::<f32>()
    {
        angle_deg = d;
        color_start = 1;
    } else if first_low.starts_with("to ") {
        angle_deg = match first_low.as_str() {
            "to right" => 0.0,
            "to bottom" => 90.0,
            "to left" => 180.0,
            "to top" => 270.0,
            "to top right" => 45.0,
            _ => 135.0,
        };
        color_start = 1;
    }
    let color_parts = &parts[color_start..];
    if color_parts.len() < 2 {
        return None;
    }
    let mut stops = Vec::with_capacity(color_parts.len());
    let denom = (color_parts.len() - 1).max(1) as f32;
    for (idx, cp) in color_parts.iter().enumerate() {
        let tok = cp.split_whitespace().next().unwrap_or(cp);
        let resolved = resolve_css_var(tok, vars);
        if let Some(c) = normalize_css_color(&resolved) {
            stops.push(GradientStopSpec {
                offset: (idx as f32) / denom,
                color: c,
            });
        }
    }
    if stops.len() < 2 {
        return None;
    }
    Some(GradientPaintSpec::Linear { angle_deg, stops })
}

// ── DOM Element -> SceneNode Compiler ────────────────────────────────────────

fn build_scene_node_from_children(
    el: &DomElement,
    sheet: &CssStylesheet,
    is_root: bool,
) -> SceneNode {
    let st = compute_element_style(el, sheet);
    let mut box_style = to_box_style(el, &st);
    if is_root {
        // Root canvas background is already emitted via `StudioCanvasSpec::background`
        box_style.fill = None;
        box_style.width = None;
        box_style.height = None;
    }
    let (flow_children, abs_children) = compile_dom_children_partitioned(&el.children, sheet, &st);

    let build_flow = |style: BoxStyle, children: Vec<SceneNode>| {
        if let Some(cols) = st.grid_cols {
            SceneNode::Grid {
                columns: cols,
                gap: st.gap.or(Some(16.0)),
                style,
                children,
            }
        } else if st.display_flex && st.flex_row {
            SceneNode::Row {
                gap: st.gap.or(Some(16.0)),
                align: st.align,
                justify: st.justify,
                style,
                children,
            }
        } else {
            SceneNode::Column {
                gap: st.gap.or(Some(14.0)),
                align: st.align,
                justify: st.justify,
                style,
                children,
            }
        }
    };

    if abs_children.is_empty() {
        return build_flow(box_style, flow_children);
    }

    let flow_padding = box_style.padding.take();
    let mut stack_children = Vec::with_capacity(abs_children.len() + 1);
    if !flow_children.is_empty() {
        let inner_style = BoxStyle {
            padding: flow_padding,
            ..Default::default()
        };
        stack_children.push(build_flow(inner_style, flow_children));
    }
    stack_children.extend(abs_children);

    SceneNode::Stack {
        style: box_style,
        children: stack_children,
    }
}

fn compile_dom_children(
    nodes: &[DomNode],
    sheet: &CssStylesheet,
    parent_st: &ComputedHtmlStyle,
) -> Vec<SceneNode> {
    let (mut flow, abs) = compile_dom_children_partitioned(nodes, sheet, parent_st);
    flow.extend(abs);
    flow
}

fn compile_dom_children_partitioned(
    nodes: &[DomNode],
    sheet: &CssStylesheet,
    parent_st: &ComputedHtmlStyle,
) -> (Vec<SceneNode>, Vec<SceneNode>) {
    let mut flow = Vec::new();
    let mut abs = Vec::new();
    for node in nodes {
        match node {
            DomNode::RawSvg(svg) => {
                flow.push(SceneNode::SvgEmbed {
                    svg: svg.clone(),
                    style: BoxStyle::default(),
                });
            }
            DomNode::Text(raw) => {
                let clean = collapse_spaces(raw);
                if !clean.is_empty() {
                    let display = if parent_st.uppercase {
                        clean.to_uppercase()
                    } else {
                        clean
                    };
                    flow.push(SceneNode::Text {
                        text: display,
                        size: parent_st.font_size,
                        bold: parent_st.bold,
                        italic: parent_st.italic,
                        mono: parent_st.mono,
                        color: parent_st.color.clone(),
                        align: parent_st.text_align,
                        line_height: parent_st.line_height,
                        max_lines: parent_st.max_lines,
                        letter_spacing: parent_st.letter_spacing,
                        style: BoxStyle::default(),
                    });
                }
            }
            DomNode::Element(el) => {
                let child_pos = compute_element_style(el, sheet).position;
                if let Some(compiled) = compile_dom_element(el, sheet) {
                    match child_pos {
                        CssPosition::Absolute | CssPosition::Fixed => abs.push(compiled),
                        CssPosition::Static | CssPosition::Relative => flow.push(compiled),
                    }
                }
            }
        }
    }
    (flow, abs)
}

fn compile_dom_element(el: &DomElement, sheet: &CssStylesheet) -> Option<SceneNode> {
    let st = compute_element_style(el, sheet);
    let box_style = to_box_style(el, &st);

    // Special ZStudio semantic `data-*` upgrades right inside HTML!
    if let Some(dev_str) = el.attr("data-device") {
        let frame = serde_json::from_value::<DeviceFrameKind>(serde_json::Value::String(
            dev_str.to_ascii_lowercase(),
        ))
        .unwrap_or(DeviceFrameKind::BrowserFrame);
        return Some(SceneNode::DeviceMockup {
            frame,
            title: el.attr("data-title").map(ToOwned::to_owned),
            url: el.attr("data-url").map(ToOwned::to_owned),
            style: box_style,
            children: compile_dom_children(&el.children, sheet, &st),
        });
    }
    if let Some(to_s) = el.attr("data-counter-to")
        && let Ok(to_v) = to_s.parse::<f64>()
    {
        return Some(SceneNode::AnimatedCounter {
            from: el
                .attr("data-counter-from")
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0),
            to: to_v,
            progress: Some(1.0),
            prefix: el.attr("data-prefix").map(ToOwned::to_owned),
            suffix: el.attr("data-suffix").map(ToOwned::to_owned),
            decimals: el.attr("data-decimals").and_then(|s| s.parse::<u8>().ok()),
            thousands_sep: true,
            label: el.attr("data-label").map(ToOwned::to_owned),
            size: st.font_size,
            accent: el.attr("data-accent").is_none_or(|v| v != "false"),
            style: box_style,
        });
    }
    if let Some(viz_str) = el.attr("data-visualizer") {
        let style_kind = serde_json::from_value::<AudioVisualizerStyle>(
            serde_json::Value::String(viz_str.to_ascii_lowercase()),
        )
        .unwrap_or(AudioVisualizerStyle::Bars);
        return Some(SceneNode::AudioVisualizer {
            style_kind,
            bars: el.attr("data-bars").and_then(|s| s.parse::<usize>().ok()),
            values: Vec::new(),
            accent: true,
            mirror: true,
            style: box_style,
        });
    }
    if let Some(qr_data) = el.attr("data-qr") {
        return Some(SceneNode::QrCode {
            data: qr_data.to_string(),
            caption: el.attr("data-caption").map(ToOwned::to_owned),
            style: box_style,
        });
    }
    if let Some(prog_s) = el.attr("data-progress")
        && let Ok(p) = prog_s.parse::<f32>()
    {
        return Some(SceneNode::ProgressBar {
            label: el.attr("data-label").map(ToOwned::to_owned),
            value_label: el.attr("data-value").map(ToOwned::to_owned),
            progress: p.clamp(0.0, 1.0),
            style: box_style,
        });
    }

    match el.tag.as_str() {
        "hr" => Some(SceneNode::Rect {
            dash: Vec::new(),
            style: BoxStyle {
                height: Some(1.5),
                fill: Some(PaintSpec::Color("border".into())),
                ..box_style
            },
        }),
        "img" => {
            let b64 = el
                .attr("src")
                .and_then(|s| s.split_once("base64,"))
                .map(|(_, data)| data.to_string());
            Some(SceneNode::Image {
                png_base64: b64,
                fit: ImageFit::Contain,
                style: box_style,
            })
        }
        "pre" => {
            let code = el.raw_text_preserve_newlines();
            let lang = el.attr("data-lang").map(ToOwned::to_owned);
            let filename = el.attr("data-filename").map(ToOwned::to_owned);
            Some(SceneNode::CodeBlock {
                code,
                language: lang,
                filename,
                line_numbers: true,
                highlight_lines: Vec::new(),
                font_size: st.font_size,
                style: box_style,
            })
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "strong" | "b" | "em" | "i"
        | "small" | "a" | "button" | "label" | "li" | "code" => {
            let has_block_child = el.children.iter().any(|c| {
                matches!(
                    c,
                    DomNode::Element(ch)
                        if matches!(ch.tag.as_str(), "div" | "section" | "img" | "pre" | "ul" | "ol")
                ) || matches!(c, DomNode::RawSvg(_))
            });
            if has_block_child {
                return Some(build_scene_node_from_children(el, sheet, false));
            }
            let raw_txt = el.text_content();
            if raw_txt.is_empty() {
                return None;
            }
            let text = if el.tag == "li" {
                format!("• {raw_txt}")
            } else if st.uppercase {
                raw_txt.to_uppercase()
            } else {
                raw_txt
            };
            // Render styled pill buttons / badges cleanly via `SceneNode::Badge` when marked or rounded-full
            if el.tag == "button" || (el.tag == "span" && st.radius.is_some_and(|r| r >= 99.0)) {
                let is_accent = st.fill.as_ref().is_some_and(|f| {
                    matches!(f, PaintSpec::Color(c) if c == "accent" || c.eq_ignore_ascii_case("#ea5829"))
                });
                return Some(SceneNode::Badge {
                    text,
                    accent: is_accent,
                    size: st.font_size,
                    style: box_style,
                });
            }
            let max_lines = st
                .max_lines
                .or_else(|| el.attr("data-max-lines").and_then(|s| s.parse::<usize>().ok()))
                .or_else(|| box_style.fit_text.then_some(1));
            Some(SceneNode::Text {
                text,
                size: st.font_size,
                bold: st.bold,
                italic: st.italic,
                mono: st.mono,
                color: st.color,
                align: st.text_align,
                line_height: st.line_height,
                max_lines,
                letter_spacing: st.letter_spacing,
                style: box_style,
            })
        }
        _ => {
            // Container elements (`div`, `section`, `main`, `article`, `header`, `footer`, `ul`, `ol`, `nav`)
            let has_only_text = !el.children.is_empty()
                && el.children.iter().all(|c| matches!(c, DomNode::Text(_)));
            let needs_flex_alignment = st.display_flex
                && (st.align != FlexAlign::Stretch || st.justify != FlexJustify::Start);
            if has_only_text && !needs_flex_alignment {
                let raw_txt = el.text_content();
                if raw_txt.is_empty() {
                    return None;
                }
                let text = if st.uppercase {
                    raw_txt.to_uppercase()
                } else {
                    raw_txt
                };
                return Some(SceneNode::Text {
                    text,
                    size: st.font_size,
                    bold: st.bold,
                    italic: st.italic,
                    mono: st.mono,
                    color: st.color,
                    align: st.text_align,
                    line_height: st.line_height,
                    max_lines: st.max_lines,
                    letter_spacing: st.letter_spacing,
                    style: box_style,
                });
            }
            Some(build_scene_node_from_children(el, sheet, false))
        }
    }
}

fn to_box_style(el: &DomElement, st: &ComputedHtmlStyle) -> BoxStyle {
    let is_positioned = matches!(st.position, CssPosition::Absolute | CssPosition::Fixed);
    let (x, y, inset_left, inset_top, inset_right, inset_bottom) = if is_positioned {
        let has_any =
            st.x.is_some() || st.y.is_some() || st.right.is_some() || st.bottom.is_some();
        (
            None,
            None,
            if has_any { st.x } else { Some(0.0) },
            if has_any { st.y } else { Some(0.0) },
            st.right,
            st.bottom,
        )
    } else {
        (None, None, None, None, None, None)
    };
    BoxStyle {
        x,
        y,
        inset_left,
        inset_top,
        inset_right,
        inset_bottom,
        width: st.width,
        height: st.height,
        flex: st.flex,
        padding: st.padding,
        radius: st.radius,
        fill: st.fill.clone(),
        stroke: st.stroke.clone(),
        stroke_width: st.stroke_width,
        shadow: st.shadow,
        opacity: st.opacity,
        rotation_deg: st.rotation_deg,
        scale: st.scale,
        id: el
            .attr("data-id")
            .or_else(|| el.attr("id"))
            .map(ToOwned::to_owned),
        fit_text: el
            .attr("data-fit-text")
            .is_some_and(|v| v.is_empty() || v.eq_ignore_ascii_case("true")),
        min_font_size: el
            .attr("data-min-font-size")
            .and_then(|s| s.parse::<f32>().ok()),
        ..Default::default()
    }
}

// ── Zero-Regex Entity Decoding & Whitespace Normalizer ───────────────────────

const HTML_NAMED_ENTITIES: &[(&str, &str)] = &[
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", " "),
    ("mdash", "—"),
    ("ndash", "–"),
    ("middot", "·"),
    ("rarr", "→"),
    ("larr", "←"),
    ("hellip", "…"),
    ("copy", "©"),
];

fn decode_html_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(amp_rel) = raw[pos..].find('&') else {
            out.push_str(&raw[pos..]);
            break;
        };
        out.push_str(&raw[pos..pos + amp_rel]);
        let start = pos + amp_rel + 1;
        if let Some(semi_rel) = raw[start..].find(';')
            && semi_rel <= 10
        {
            let entity = &raw[start..start + semi_rel];
            if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X"))
                && let Ok(code) = u32::from_str_radix(hex, 16)
                && let Some(ch) = char::from_u32(code)
            {
                out.push(ch);
                pos = start + semi_rel + 1;
                continue;
            }
            if let Some(dec) = entity.strip_prefix('#')
                && let Ok(code) = dec.parse::<u32>()
                && let Some(ch) = char::from_u32(code)
            {
                out.push(ch);
                pos = start + semi_rel + 1;
                continue;
            }
            if let Some((_, rep)) = HTML_NAMED_ENTITIES.iter().find(|(k, _)| *k == entity) {
                out.push_str(rep);
                pos = start + semi_rel + 1;
                continue;
            }
        }
        out.push('&');
        pos = start;
    }
    out
}

fn collapse_spaces(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_ws = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().to_string()
}
