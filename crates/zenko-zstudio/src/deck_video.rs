//! ZCraft-to-ZStudio Bridge: converts `.pptx` slide decks (with speaker notes -> auto captions &
//! narration scripts!), `.pdf` documents, or `.md` briefs directly into animated `StudioMotionSpec`s.

use crate::error::{ZStudioError, ZStudioResult};
use crate::scene::{
    BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, ImageFit, SceneNode, TextAlign,
};
use crate::timeline::{CaptionCue, EntrancePreset, MotionSceneSpec, SceneTransitionKind, StudioMotionSpec};
use serde::{Deserialize, Serialize};
use serde_json::json;
use zenko_zcraft::constants::MAX_RENDER_PAGES;
use zenko_zcraft::{
    RenderedPagePng, inspect_pdf_bytes, inspect_pptx_bytes, pptx_to_pdf_bytes,
    render_pdf_pages_to_png,
};

fn render_pdf_pages_chunked(
    pdf_bytes: &[u8],
    total_pages: usize,
    max_pages: usize,
    dpi: f32,
) -> ZStudioResult<Vec<RenderedPagePng>> {
    let target = total_pages.min(max_pages).max(1);
    let chunk_size = MAX_RENDER_PAGES.max(1);
    let mut all = Vec::with_capacity(target);
    let mut start = 1usize;
    while start <= target {
        let end = (start + chunk_size - 1).min(target);
        let range = if start == end {
            start.to_string()
        } else {
            format!("{start}-{end}")
        };
        let mut batch = render_pdf_pages_to_png(pdf_bytes.to_vec(), Some(&range), Some(dpi))
            .map_err(|e| ZStudioError::render(format!("failed to rasterize pages {range}: {e}")))?;
        all.append(&mut batch);
        start = end + 1;
    }
    Ok(all)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckToVideoOptions {
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u16>,
    #[serde(default)]
    pub sec_per_slide: Option<f32>,
    #[serde(default)]
    pub transition: SceneTransitionKind,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default = "default_true")]
    pub burn_notes_captions: bool,
    #[serde(default)]
    pub max_slides: Option<usize>,
}

impl Default for DeckToVideoOptions {
    fn default() -> Self {
        Self {
            width: Some(1280),
            height: Some(720),
            fps: Some(24),
            sec_per_slide: None,
            transition: SceneTransitionKind::Crossfade,
            theme: None,
            burn_notes_captions: true,
            max_slides: Some(24),
        }
    }
}

/// Output of compiling a presentation/document into a motion timeline + per-scene narration scripts.
pub struct CompiledDeckVideoPlan {
    pub motion: StudioMotionSpec,
    /// Optional per-scene spoken narration script (extracted from PPTX speaker notes or Markdown).
    pub narration_scripts: Vec<Option<String>>,
}

/// Converts a `.pptx` deck into a full multi-scene `StudioMotionSpec` (reusing pure-Rust
/// `pptx_to_pdf_bytes` + `render_pdf_pages_to_png` + speaker notes -> captions & narration).
pub fn compile_pptx_to_motion_spec(
    pptx_bytes: &[u8],
    opts: &DeckToVideoOptions,
) -> ZStudioResult<CompiledDeckVideoPlan> {
    let summary = inspect_pptx_bytes(pptx_bytes, None)
        .map_err(|e| ZStudioError::render(format!("failed to inspect PPTX: {e}")))?;
    let (pdf_bytes, _) = pptx_to_pdf_bytes(pptx_bytes, None)
        .map_err(|e| ZStudioError::render(format!("failed to compile PPTX to PDF frames: {e}")))?;
    let max_slides = opts.max_slides.unwrap_or(24).clamp(1, 32);
    let total_slides = summary.slides.len().max(1);
    let rendered = render_pdf_pages_chunked(&pdf_bytes, total_slides, max_slides, 96.0)?;
    if rendered.is_empty() {
        return Err(ZStudioError::render("deck produced 0 rasterized slides"));
    }

    let w = opts.width.unwrap_or(1280);
    let h = opts.height.unwrap_or(720);
    let mut scenes = Vec::with_capacity(rendered.len());
    let mut scripts = Vec::with_capacity(rendered.len());

    for (idx, frame) in rendered.into_iter().enumerate() {
        let notes = summary
            .slides
            .get(idx)
            .and_then(|s| s.notes.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let dur = opts.sec_per_slide.unwrap_or_else(|| {
            notes.as_deref().map_or(3.0, estimate_speech_duration_sec)
        });
        let captions = if opts.burn_notes_captions {
            notes
                .as_deref()
                .map(|n| split_text_to_caption_cues(n, dur))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let png_b64 = encode_base64(&frame.png_bytes);
        scenes.push(MotionSceneSpec {
            id: Some(format!("slide-{}", idx + 1)),
            duration_sec: Some(dur),
            entrance: if idx == 0 {
                EntrancePreset::FadeUp
            } else {
                EntrancePreset::None
            },
            transition_in: if idx == 0 {
                SceneTransitionKind::Cut
            } else {
                opts.transition
            },
            transition_sec: Some(0.45),
            layers: vec![SceneNode::Image {
                png_base64: Some(png_b64),
                fit: ImageFit::Contain,
                style: BoxStyle {
                    x: Some(0.0),
                    y: Some(0.0),
                    width: Some(w as f32),
                    height: Some(h as f32),
                    ..Default::default()
                },
            }],
            captions,
            ..Default::default()
        });
        scripts.push(notes);
    }

    Ok(CompiledDeckVideoPlan {
        motion: StudioMotionSpec {
            width: Some(w),
            height: Some(h),
            fps: opts.fps.or(Some(24)),
            theme: opts.theme.clone(),
            title: summary
                .doc
                .metadata
                .title
                .or_else(|| Some("Presentation Video".into())),
            background: Some(BackgroundSpec::Solid { color: "bg".into() }),
            padding: Some(0.0),
            scenes,
            ..Default::default()
        },
        narration_scripts: scripts,
    })
}

/// Converts a `.pdf` document's pages into a multi-scene `StudioMotionSpec`.
pub fn compile_pdf_to_motion_spec(
    pdf_bytes: &[u8],
    title: Option<String>,
    opts: &DeckToVideoOptions,
) -> ZStudioResult<CompiledDeckVideoPlan> {
    let doc_info = inspect_pdf_bytes(pdf_bytes, title.clone())
        .map_err(|e| ZStudioError::render(format!("failed to inspect PDF: {e}")))?;
    let max_slides = opts.max_slides.unwrap_or(24).clamp(1, 32);
    let total_pages = (doc_info.metadata.page_count as usize).max(1);
    let rendered = render_pdf_pages_chunked(pdf_bytes, total_pages, max_slides, 100.0)?;
    if rendered.is_empty() {
        return Err(ZStudioError::render("PDF produced 0 rasterized pages"));
    }
    let w = opts.width.unwrap_or(1280);
    let h = opts.height.unwrap_or(720);
    let dur = opts.sec_per_slide.unwrap_or(3.0);
    let mut scenes = Vec::with_capacity(rendered.len());
    let mut scripts = Vec::with_capacity(rendered.len());

    for (idx, frame) in rendered.into_iter().enumerate() {
        let png_b64 = encode_base64(&frame.png_bytes);
        scenes.push(MotionSceneSpec {
            id: Some(format!("page-{}", idx + 1)),
            duration_sec: Some(dur),
            entrance: if idx == 0 {
                EntrancePreset::FadeUp
            } else {
                EntrancePreset::None
            },
            transition_in: if idx == 0 {
                SceneTransitionKind::Cut
            } else {
                opts.transition
            },
            transition_sec: Some(0.4),
            layers: vec![SceneNode::Image {
                png_base64: Some(png_b64),
                fit: ImageFit::Contain,
                style: BoxStyle {
                    x: Some(0.0),
                    y: Some(0.0),
                    width: Some(w as f32),
                    height: Some(h as f32),
                    ..Default::default()
                },
            }],
            ..Default::default()
        });
        scripts.push(None);
    }

    Ok(CompiledDeckVideoPlan {
        motion: StudioMotionSpec {
            width: Some(w),
            height: Some(h),
            fps: opts.fps.or(Some(24)),
            theme: opts.theme.clone(),
            title: title.or_else(|| Some("PDF Showcase".into())),
            background: Some(BackgroundSpec::Solid { color: "bg".into() }),
            padding: Some(0.0),
            scenes,
            ..Default::default()
        },
        narration_scripts: scripts,
    })
}

/// Converts a Markdown brief/article into a structured multi-scene explainer video plan
/// (splits by `#`/`##` sections, rendering code fences as `code_showcase` & sections as cards).
pub fn compile_markdown_to_motion_spec(
    markdown: &str,
    opts: &DeckToVideoOptions,
) -> ZStudioResult<CompiledDeckVideoPlan> {
    let mut sections: Vec<(String, Vec<String>, Option<(String, String)>)> = Vec::new();
    let mut cur_title = "Overview".to_string();
    let mut cur_lines: Vec<String> = Vec::new();
    let mut cur_code: Option<(String, String)> = None;
    let mut in_fence = false;
    let mut fence_lang = String::new();
    let mut fence_buf = String::new();

    for raw in markdown.lines() {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_fence {
                in_fence = false;
                if cur_code.is_none() && !fence_buf.trim().is_empty() {
                    cur_code = Some((fence_lang.clone(), fence_buf.trim_end().to_string()));
                }
                fence_buf.clear();
            } else {
                in_fence = true;
                fence_lang = rest.trim().to_string();
                fence_buf.clear();
            }
            continue;
        }
        if in_fence {
            fence_buf.push_str(raw);
            fence_buf.push('\n');
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("# ").or_else(|| trimmed.strip_prefix("## ")) {
            if !cur_lines.is_empty() || cur_code.is_some() {
                sections.push((cur_title, std::mem::take(&mut cur_lines), cur_code.take()));
            }
            cur_title = h.trim().to_string();
            continue;
        }
        if !trimmed.is_empty() {
            let clean = trimmed
                .trim_start_matches("- ")
                .trim_start_matches("* ")
                .trim_start_matches("• ")
                .to_string();
            cur_lines.push(clean);
        }
    }
    if !cur_lines.is_empty() || cur_code.is_some() || sections.is_empty() {
        sections.push((cur_title, cur_lines, cur_code));
    }

    let max_slides = opts.max_slides.unwrap_or(16).clamp(1, 24);
    sections.truncate(max_slides);

    let w = opts.width.unwrap_or(1280);
    let h = opts.height.unwrap_or(720);
    let mut scenes = Vec::with_capacity(sections.len());
    let mut scripts = Vec::with_capacity(sections.len());

    for (idx, (title, bullets, code_opt)) in sections.into_iter().enumerate() {
        let spoken = if bullets.is_empty() {
            title.clone()
        } else {
            format!("{title}. {}", bullets.join(". "))
        };
        let dur = opts
            .sec_per_slide
            .unwrap_or_else(|| estimate_speech_duration_sec(&spoken));
        let captions = if opts.burn_notes_captions {
            split_text_to_caption_cues(&spoken, dur)
        } else {
            Vec::new()
        };

        if idx == 0 && code_opt.is_none() {
            let subtitle = bullets
                .first()
                .cloned()
                .unwrap_or_else(|| "Generated natively by Zenko ZStudio".into());
            scenes.push(MotionSceneSpec {
                id: Some("cover".into()),
                duration_sec: Some(dur),
                template: Some("og_card".into()),
                data: Some(json!({
                    "eyebrow": "ZENKO ZSTUDIO",
                    "title": title,
                    "subtitle": subtitle
                })),
                entrance: EntrancePreset::FadeUp,
                transition_in: SceneTransitionKind::Cut,
                captions,
                ..Default::default()
            });
        } else if let Some((lang, code)) = code_opt {
            scenes.push(MotionSceneSpec {
                id: Some(format!("sec-{idx}")),
                duration_sec: Some(dur),
                template: Some("code_showcase".into()),
                data: Some(json!({
                    "title": title,
                    "subtitle": bullets.first().cloned().unwrap_or_default(),
                    "language": if lang.is_empty() { "rust".to_string() } else { lang },
                    "code": code
                })),
                entrance: EntrancePreset::SpringPop,
                transition_in: opts.transition,
                transition_sec: Some(0.4),
                captions,
                ..Default::default()
            });
        } else {
            let bullet_nodes: Vec<SceneNode> = bullets
                .into_iter()
                .take(5)
                .map(|line| SceneNode::Text {
                    text: format!("▸  {line}"),
                    size: Some(21.0),
                    bold: false,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.45),
                    max_lines: Some(2),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                })
                .collect();
            scenes.push(MotionSceneSpec {
                id: Some(format!("sec-{idx}")),
                duration_sec: Some(dur),
                entrance: EntrancePreset::FadeUp,
                transition_in: opts.transition,
                transition_sec: Some(0.4),
                root: Some(SceneNode::Card {
                    eyebrow: Some(format!("SECTION {:02}", idx + 1)),
                    title: Some(title),
                    subtitle: None,
                    accent_bar: true,
                    gap: Some(18.0),
                    style: BoxStyle {
                        padding: Some(44.0),
                        ..Default::default()
                    },
                    children: vec![SceneNode::Column {
                        gap: Some(14.0),
                        align: FlexAlign::Stretch,
                        justify: FlexJustify::Start,
                        style: BoxStyle::default(),
                        children: bullet_nodes,
                    }],
                }),
                captions,
                ..Default::default()
            });
        }
        scripts.push(Some(spoken));
    }

    Ok(CompiledDeckVideoPlan {
        motion: StudioMotionSpec {
            width: Some(w),
            height: Some(h),
            fps: opts.fps.or(Some(24)),
            theme: opts.theme.clone(),
            title: Some("Markdown Video Brief".into()),
            background: Some(BackgroundSpec::DotGrid {
                color: "bg".into(),
                dot_color: "border".into(),
                spacing: 28.0,
                dot_radius: 1.2,
            }),
            padding: Some(52.0),
            scenes,
            ..Default::default()
        },
        narration_scripts: scripts,
    })
}

/// Estimates natural spoken duration at ~2.5 words/sec, clamped cleanly to `[2.5s, 14.0s]`.
pub fn estimate_speech_duration_sec(text: &str) -> f32 {
    let words = text.split_whitespace().count();
    ((words as f32) / 2.5 + 0.8).clamp(2.5, 14.0)
}

/// Splits narration text into readable 10-word timed subtitle cues across `duration_sec`.
pub fn split_text_to_caption_cues(text: &str, duration_sec: f32) -> Vec<CaptionCue> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let chunks: Vec<String> = words.chunks(10).map(|c| c.join(" ")).collect();
    let usable = (duration_sec - 0.2).max(0.5);
    let step = usable / (chunks.len() as f32);
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| CaptionCue {
            start_sec: 0.1 + (i as f32) * step,
            end_sec: 0.1 + ((i + 1) as f32) * step - 0.04,
            text: chunk,
        })
        .collect()
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn default_true() -> bool {
    true
}
