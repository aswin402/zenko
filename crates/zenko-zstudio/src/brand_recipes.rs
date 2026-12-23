//! Reusable 60/30/10 Brand Kits, 8 Curated Multi-Scene Motion Recipes, Multi-Aspect Social
//! Responsive Reflow (`16:9` -> `9:16` -> `1:1`), and Website HTML -> Branded Promo Compiler
//! (inspired by OpenMotion `BrandKit`/`MOTION.md` & HyperFrames `capture`, 100% pure Rust).

use crate::captions::CaptionStyle;
use crate::constants::{Rgba8, resolve_canvas_preset};
use crate::deck_video::{CompiledDeckVideoPlan, split_text_to_caption_cues};
use crate::diagram::{DiagramEdgeSpec, DiagramNodeSpec, DiagramSpec};
use crate::error::{ZStudioError, ZStudioResult};
use crate::scene::{
    AudioVisualizerStyle, BackgroundSpec, BoxStyle, DeviceFrameKind, FlexAlign, FlexJustify,
    ImageFit, SceneNode, TerminalEntry, TextAlign,
};
use crate::timeline::{EntrancePreset, MotionSceneSpec, SceneTransitionKind, StudioMotionSpec};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zenko_zcraft::constants::DocumentTheme;

/// Motion personality tone stored inside a Brand Kit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrandMotionTone {
    #[default]
    Snappy,
    Editorial,
    Playful,
    Minimal,
}

impl BrandMotionTone {
    pub const fn default_transition(self) -> SceneTransitionKind {
        match self {
            Self::Snappy => SceneTransitionKind::WipeLeft,
            Self::Editorial => SceneTransitionKind::Crossfade,
            Self::Playful => SceneTransitionKind::Iris,
            Self::Minimal => SceneTransitionKind::BlurDissolve,
        }
    }

    pub const fn default_entrance(self) -> EntrancePreset {
        match self {
            Self::Snappy => EntrancePreset::SlideIn,
            Self::Editorial => EntrancePreset::FadeUp,
            Self::Playful => EntrancePreset::SpringPop,
            Self::Minimal => EntrancePreset::FadeUp,
        }
    }
}

/// Reusable 60/30/10 Brand Kit persisted under `hub:zstudio/brand_kits/<slug>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandKitSpec {
    pub id: String,
    pub name: String,
    #[serde(default = "default_brand_bg")]
    pub bg: String,
    #[serde(default = "default_brand_surface")]
    pub surface: String,
    #[serde(default = "default_brand_fg")]
    pub fg: String,
    #[serde(default = "default_brand_muted")]
    pub muted: String,
    #[serde(default = "default_brand_accent")]
    pub accent: String,
    #[serde(default = "default_brand_border")]
    pub border: String,
    #[serde(default = "default_brand_radius")]
    pub corner_radius: f32,
    #[serde(default)]
    pub motion_tone: BrandMotionTone,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub logo_svg: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

fn default_brand_bg() -> String {
    "#0a0a0b".into()
}
fn default_brand_surface() -> String {
    "#141417".into()
}
fn default_brand_fg() -> String {
    "#f5f5f6".into()
}
fn default_brand_muted() -> String {
    "#a1a1aa".into()
}
fn default_brand_accent() -> String {
    "#ea5829".into()
}
fn default_brand_border() -> String {
    "#27272a".into()
}
fn default_brand_radius() -> f32 {
    14.0
}

impl BrandKitSpec {
    /// Selects the closest built-in Zenko theme (dark vs light) matching this brand's background
    /// luminance, so fallback tokens always maintain high WCAG contrast.
    pub fn closest_theme_id(&self) -> &'static str {
        let probe = DocumentTheme {
            id: "probe",
            label: "probe",
            page_bg: zenko_zcraft::constants::Rgb8::new(10, 10, 11),
            surface: zenko_zcraft::constants::Rgb8::new(20, 20, 23),
            surface_alt: zenko_zcraft::constants::Rgb8::new(28, 28, 32),
            border: zenko_zcraft::constants::Rgb8::new(39, 39, 42),
            ink_primary: zenko_zcraft::constants::Rgb8::new(245, 245, 246),
            ink_muted: zenko_zcraft::constants::Rgb8::new(161, 161, 170),
            accent: zenko_zcraft::constants::Rgb8::new(234, 88, 41),
            accent_on_fill: zenko_zcraft::constants::Rgb8::new(255, 255, 255),
            paint_page_bg: true,
        };
        let bg = Rgba8::resolve(&self.bg, &probe).unwrap_or(Rgba8::new(10, 10, 11, 255));
        let luma = 0.2126 * f32::from(bg.r) + 0.7152 * f32::from(bg.g) + 0.0722 * f32::from(bg.b);
        if luma < 128.0 {
            "obsidian_vermilion"
        } else {
            "vermilion_print"
        }
    }
}

/// Extracted webpage summary + 60/30/10 Brand Kit parsed with zero regexes from raw HTML/CSS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedWebBrand {
    pub brand: BrandKitSpec,
    pub page_title: String,
    pub description: String,
    pub headings: Vec<String>,
}

/// Zero-regex HTML/CSS scanner that derives a clean 60/30/10 `BrandKitSpec` + headline/feature
/// summary directly from a fetched website HTML document or local Tailwind/CSS file.
pub fn extract_brand_from_html_or_css(
    source: &str,
    slug: &str,
    source_url: Option<String>,
) -> ExtractedWebBrand {
    let page_title = extract_tag_text(source, "title")
        .or_else(|| extract_tag_text(source, "h1"))
        .unwrap_or_else(|| slug.to_string());
    let description = extract_meta_content(source, "description")
        .or_else(|| extract_meta_content(source, "og:description"))
        .unwrap_or_else(|| format!("Built with {page_title}"));

    let mut headings = Vec::new();
    for tag in ["h1", "h2", "h3"] {
        for h in extract_all_tag_texts(source, tag, 6) {
            if h.len() >= 3 && h.len() <= 90 && !headings.contains(&h) {
                headings.push(h);
            }
            if headings.len() >= 6 {
                break;
            }
        }
    }

    // Collect candidate hex colors from `<meta name="theme-color">`, CSS vars, and inline hex literals
    let mut accent: Option<Rgba8> = extract_meta_content(source, "theme-color")
        .as_deref()
        .and_then(parse_hex_rgba);
    let mut bg: Option<Rgba8> = None;

    for hex in scan_hex_colors(source, 96) {
        let max_c = hex.r.max(hex.g).max(hex.b);
        let min_c = hex.r.min(hex.g).min(hex.b);
        let chroma = max_c - min_c;
        if chroma >= 70 && accent.is_none() {
            accent = Some(hex);
        } else if chroma <= 28 && bg.is_none() && (max_c <= 36 || min_c >= 232) {
            bg = Some(hex);
        }
        if accent.is_some() && bg.is_some() {
            break;
        }
    }

    let bg_c = bg.unwrap_or(Rgba8::new(10, 10, 11, 255));
    let accent_c = accent.unwrap_or(Rgba8::new(234, 88, 41, 255));
    let luma = 0.2126 * f32::from(bg_c.r) + 0.7152 * f32::from(bg_c.g) + 0.0722 * f32::from(bg_c.b);
    let is_dark = luma < 128.0;
    let surface_c = if is_dark {
        Rgba8::new(bg_c.r.saturating_add(12), bg_c.g.saturating_add(12), bg_c.b.saturating_add(14), 255)
    } else {
        Rgba8::new(bg_c.r.saturating_sub(10), bg_c.g.saturating_sub(10), bg_c.b.saturating_sub(8), 255)
    };
    let fg_c = if is_dark {
        Rgba8::new(245, 245, 246, 255)
    } else {
        Rgba8::new(18, 18, 22, 255)
    };
    let muted_c = if is_dark {
        Rgba8::new(161, 161, 170, 255)
    } else {
        Rgba8::new(98, 100, 110, 255)
    };
    let border_c = if is_dark {
        Rgba8::new(39, 39, 44, 255)
    } else {
        Rgba8::new(220, 220, 226, 255)
    };

    let brand = BrandKitSpec {
        id: sanitize_slug(slug),
        name: page_title.clone(),
        bg: bg_c.to_hex_rgb(),
        surface: surface_c.to_hex_rgb(),
        fg: fg_c.to_hex_rgb(),
        muted: muted_c.to_hex_rgb(),
        accent: accent_c.to_hex_rgb(),
        border: border_c.to_hex_rgb(),
        corner_radius: 14.0,
        motion_tone: BrandMotionTone::Snappy,
        tagline: Some(description.clone()),
        logo_svg: None,
        source_url,
    };

    ExtractedWebBrand {
        brand,
        page_title,
        description,
        headings,
    }
}

/// Applies a `BrandKitSpec` cleanly to a `StudioMotionSpec` (background, theme polarity,
/// and motion tone transitions/entrances when scenes didn't override them).
pub fn apply_brand_kit_to_motion(spec: &mut StudioMotionSpec, brand: &BrandKitSpec) {
    if spec.theme.is_none() {
        spec.theme = Some(brand.closest_theme_id().to_string());
    }
    if spec.background.is_none() {
        spec.background = Some(BackgroundSpec::Solid {
            color: brand.bg.clone(),
        });
    }
    for (idx, sc) in spec.scenes.iter_mut().enumerate() {
        if idx > 0 && matches!(sc.transition_in, SceneTransitionKind::Crossfade) {
            sc.transition_in = brand.motion_tone.default_transition();
        }
        if matches!(sc.entrance, EntrancePreset::FadeUp) {
            sc.entrance = brand.motion_tone.default_entrance();
        }
    }
}

// ── 8 Curated Multi-Scene Motion Recipes (`MOTION.md` in Pure Rust) ──────────

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StudioRecipeDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_preset: &'static str,
    pub scene_count: usize,
}

pub const STUDIO_RECIPES: &[StudioRecipeDescriptor] = &[
    StudioRecipeDescriptor {
        id: "product_launch",
        label: "Product Launch Promo",
        description: "4-scene launch reel: Hero hook -> Browser device mockup + Spotlight -> Animated KPI counter -> Launch CTA",
        default_preset: "hd_720p",
        scene_count: 4,
    },
    StudioRecipeDescriptor {
        id: "feature_demo",
        label: "Software Feature Walkthrough",
        description: "3-scene demo: Feature headline -> macOS/Browser mockup with Spotlight callout -> Live terminal verification",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "changelog_reel",
        label: "Release Changelog Reel",
        description: "3-scene release clip: Version announcement -> Staggered release highlights -> Benchmark delta counter",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "explainer_voiceover",
        label: "Architecture Explainer + Karaoke",
        description: "3-scene explainer: Concept intro -> Pure-Rust Sugiyama architecture diagram -> Audio visualizer + takeaway",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "data_story",
        label: "Data & Metrics Story",
        description: "3-scene data clip: Headline stat -> Animated KPI counter crescendo -> Multi-metric dashboard card",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "code_walkthrough",
        label: "Code Walkthrough Clip",
        description: "3-scene dev clip: Hook card -> Syntax-highlighted code showcase -> Terminal test pass",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "comparison_battle",
        label: "Before vs After Comparison",
        description: "3-scene battle clip: Problem framing -> Side-by-side comparison card -> Speedup counter verdict",
        default_preset: "hd_720p",
        scene_count: 3,
    },
    StudioRecipeDescriptor {
        id: "social_hook",
        label: "Vertical Social Hook (Shorts/Reels)",
        description: "3-scene 9:16 vertical clip with safe-zone layout, KineticSlam captions, iPhone mockup & CTA",
        default_preset: "portrait_reel",
        scene_count: 3,
    },
];

pub fn list_studio_recipes(query: Option<&str>) -> Vec<StudioRecipeDescriptor> {
    let q = query.map(|s| s.trim().to_ascii_lowercase());
    STUDIO_RECIPES
        .iter()
        .copied()
        .filter(|r| match q.as_deref() {
            None | Some("") => true,
            Some(pat) => {
                r.id.contains(pat)
                    || r.label.to_ascii_lowercase().contains(pat)
                    || r.description.to_ascii_lowercase().contains(pat)
            }
        })
        .collect()
}

/// Compiles a named multi-scene recipe (`product_launch`, `feature_demo`, `changelog_reel`,
/// `explainer_voiceover`, `data_story`, `code_walkthrough`, `comparison_battle`, `social_hook`)
/// into a `CompiledDeckVideoPlan` (`StudioMotionSpec` + default per-scene narration scripts).
pub fn compile_studio_recipe(
    recipe_id: &str,
    data: Option<&Value>,
    brand: Option<&BrandKitSpec>,
    preset_override: Option<&str>,
    theme_override: Option<String>,
) -> ZStudioResult<CompiledDeckVideoPlan> {
    let key = recipe_id.trim().to_ascii_lowercase();
    let desc = STUDIO_RECIPES
        .iter()
        .find(|r| r.id == key)
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                format!("unknown studio recipe `{recipe_id}`"),
                "Call `list_recipes` or use: product_launch, feature_demo, changelog_reel, explainer_voiceover, data_story, code_walkthrough, comparison_battle, social_hook.",
            )
        })?;

    let get_str = |field: &str, fallback: &str| -> String {
        data.and_then(|v| v.get(field))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| fallback.to_string())
    };
    let get_num = |field: &str, fallback: f64| -> f64 {
        data.and_then(|v| v.get(field))
            .and_then(Value::as_f64)
            .unwrap_or(fallback)
    };
    let get_list = |field: &str, defaults: &[&str]| -> Vec<String> {
        data.and_then(|v| v.get(field))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| defaults.iter().map(|s| (*s).to_string()).collect())
    };

    let brand_name = brand.map(|b| b.name.as_str()).unwrap_or("Zenko Studio");
    let title = get_str("title", brand_name);
    let subtitle = get_str(
        "subtitle",
        brand
            .and_then(|b| b.tagline.as_deref())
            .unwrap_or("100% Native Rust Visual & Motion Engine"),
    );
    let url = get_str(
        "url",
        brand
            .and_then(|b| b.source_url.as_deref())
            .unwrap_or("https://zenko.dev"),
    );
    let metric_label = get_str("metric_label", "Render Speedup");
    let metric_to = get_num("metric_to", 14.5);
    let metric_prefix = get_str("metric_prefix", "");
    let metric_suffix = get_str("metric_suffix", "x faster");
    let cta = get_str("cta", "Try it locally today");
    let screenshot_b64 = data
        .and_then(|v| v.get("screenshot_base64"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let preset_id = preset_override.unwrap_or(desc.default_preset);
    let (w, h) = resolve_canvas_preset(preset_id)
        .map(|p| (p.width, p.height))
        .unwrap_or((1280, 720));
    let is_portrait = h > w;

    let mut scenes = Vec::new();
    let mut scripts: Vec<Option<String>> = Vec::new();

    match key.as_str() {
        "product_launch" => {
            let s1 = format!("Introducing {title}. {subtitle}.");
            scenes.push(MotionSceneSpec {
                id: Some("hero".into()),
                duration_sec: Some(2.6),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "LAUNCH", "title": title, "subtitle": subtitle, "tag": url })),
                entrance: EntrancePreset::FadeUp,
                captions: split_text_to_caption_cues(&s1, 2.6),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = "Built for speed, clarity, and instant local previews.".to_string();
            let inner_child = if let Some(b64) = screenshot_b64 {
                SceneNode::Image {
                    png_base64: Some(b64),
                    fit: ImageFit::Cover,
                    style: BoxStyle::default(),
                }
            } else {
                SceneNode::Column {
                    gap: Some(14.0),
                    align: FlexAlign::Start,
                    justify: FlexJustify::Center,
                    style: BoxStyle { padding: Some(20.0), ..Default::default() },
                    children: vec![
                        SceneNode::Badge { text: "LIVE PREVIEW".into(), accent: true, size: Some(12.0), style: BoxStyle::default() },
                        SceneNode::Text {
                            text: title.clone(),
                            size: Some(36.0),
                            bold: true,
                            italic: false,
                            mono: false,
                            color: Some("fg".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.15),
                            max_lines: Some(2),
                            letter_spacing: None,
                            style: BoxStyle { fit_text: true, ..Default::default() },
                        },
                        SceneNode::Text {
                            text: subtitle.clone(),
                            size: Some(18.0),
                            bold: false,
                            italic: false,
                            mono: false,
                            color: Some("muted".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.4),
                            max_lines: Some(3),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                    ],
                }
            };
            scenes.push(MotionSceneSpec {
                id: Some("mockup".into()),
                duration_sec: Some(3.0),
                transition_in: SceneTransitionKind::WipeLeft,
                entrance: EntrancePreset::SpringPop,
                root: Some(SceneNode::DeviceMockup {
                    frame: if is_portrait { DeviceFrameKind::IphonePro } else { DeviceFrameKind::BrowserFrame },
                    title: Some(title.clone()),
                    url: Some(url.clone()),
                    style: BoxStyle::default(),
                    children: vec![inner_child],
                }),
                captions: split_text_to_caption_cues(&s2, 3.0),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("Delivering {metric_prefix}{metric_to:.1}{metric_suffix} out of the box.");
            scenes.push(MotionSceneSpec {
                id: Some("metric".into()),
                duration_sec: Some(2.6),
                transition_in: SceneTransitionKind::Iris,
                entrance: EntrancePreset::FadeUp,
                root: Some(SceneNode::Column {
                    gap: Some(18.0),
                    align: FlexAlign::Center,
                    justify: FlexJustify::Center,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::AnimatedCounter {
                            from: 0.0,
                            to: metric_to,
                            progress: Some(1.0),
                            prefix: Some(metric_prefix),
                            suffix: Some(metric_suffix),
                            decimals: Some(1),
                            thousands_sep: true,
                            label: Some(metric_label),
                            size: Some(72.0),
                            accent: true,
                            style: BoxStyle { id: Some("kpi".into()), width: Some((w as f32 * 0.65).min(620.0)), ..Default::default() },
                        },
                        SceneNode::AudioVisualizer {
                            style_kind: AudioVisualizerStyle::Bars,
                            bars: Some(24),
                            values: Vec::new(),
                            accent: true,
                            mirror: true,
                            style: BoxStyle { width: Some((w as f32 * 0.55).min(480.0)), height: Some(64.0), ..Default::default() },
                        },
                    ],
                }),
                captions: split_text_to_caption_cues(&s3, 2.6),
                ..Default::default()
            });
            scripts.push(Some(s3));

            let s4 = format!("{cta} at {url}.");
            scenes.push(MotionSceneSpec {
                id: Some("cta".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::BlurDissolve,
                template: Some("quote_card".into()),
                data: Some(json!({ "quote": cta, "author": title, "role": url })),
                entrance: EntrancePreset::FadeUp,
                captions: split_text_to_caption_cues(&s4, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s4));
        }
        "feature_demo" => {
            let s1 = format!("Feature spotlight: {title}.");
            scenes.push(MotionSceneSpec {
                id: Some("intro".into()),
                duration_sec: Some(2.4),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "DEMO", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = "Zero setup friction — spotlighting the exact workflow in action.".to_string();
            let focus_label = get_str("spotlight_label", "Key Action");
            scenes.push(MotionSceneSpec {
                id: Some("spotlight".into()),
                duration_sec: Some(3.0),
                transition_in: SceneTransitionKind::WipeLeft,
                root: Some(SceneNode::DeviceMockup {
                    frame: DeviceFrameKind::MacosWindow,
                    title: Some(title.clone()),
                    url: None,
                    style: BoxStyle::default(),
                    children: vec![if let Some(b64) = screenshot_b64 {
                        SceneNode::Image { png_base64: Some(b64), fit: ImageFit::Contain, style: BoxStyle::default() }
                    } else {
                        SceneNode::Terminal {
                            title: Some("zenko".into()),
                            prompt: Some("$".into()),
                            entries: vec![TerminalEntry {
                                command: get_str("command", "zenko verify --all"),
                                output: Some(get_str("output", "All checks passed in 0.8s")),
                                accent_output: true,
                            }],
                            font_size: Some(15.0),
                            style: BoxStyle::default(),
                        }
                    }],
                }),
                layers: vec![SceneNode::SpotlightCallout {
                    target_x: (w as f32) * 0.14,
                    target_y: (h as f32) * 0.28,
                    target_w: (w as f32) * 0.72,
                    target_h: (h as f32) * 0.36,
                    dim_opacity: Some(0.48),
                    label: Some(focus_label),
                    ring_width: Some(2.8),
                    style: BoxStyle::default(),
                }],
                captions: split_text_to_caption_cues(&s2, 3.0),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("{cta}.");
            scenes.push(MotionSceneSpec {
                id: Some("verify".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::Crossfade,
                template: Some("terminal_card".into()),
                data: Some(json!({ "title": title, "commands": [{ "command": get_str("command", "just verify"), "output": cta, "accent_output": true }] })),
                captions: split_text_to_caption_cues(&s3, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        "changelog_reel" => {
            let version = get_str("version", "v1.0");
            let highlights = get_list("highlights", &["Pure-Rust rendering", "Zero external runtimes", "Instant WebUI playback"]);
            let s1 = format!("{title} {version} is live.");
            scenes.push(MotionSceneSpec {
                id: Some("ver".into()),
                duration_sec: Some(2.2),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": version, "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.2),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = format!("Highlights: {}.", highlights.join(", "));
            scenes.push(MotionSceneSpec {
                id: Some("list".into()),
                duration_sec: Some(3.2),
                transition_in: SceneTransitionKind::SlideUp,
                entrance: EntrancePreset::StaggerChildren,
                template: Some("changelog_card".into()),
                data: Some(json!({ "version": version, "title": title, "highlights": highlights })),
                captions: split_text_to_caption_cues(&s2, 3.2),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("{metric_label}: {metric_prefix}{metric_to:.1}{metric_suffix}.");
            scenes.push(MotionSceneSpec {
                id: Some("delta".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::ClockWipe,
                root: Some(SceneNode::AnimatedCounter {
                    from: 0.0,
                    to: metric_to,
                    progress: Some(1.0),
                    prefix: Some(metric_prefix),
                    suffix: Some(metric_suffix),
                    decimals: Some(1),
                    thousands_sep: true,
                    label: Some(metric_label),
                    size: Some(68.0),
                    accent: true,
                    style: BoxStyle::default(),
                }),
                captions: split_text_to_caption_cues(&s3, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        "explainer_voiceover" => {
            let s1 = format!("How {title} works under the hood.");
            scenes.push(MotionSceneSpec {
                id: Some("intro".into()),
                duration_sec: Some(2.4),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "EXPLAINER", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = "Each stage compiles deterministically from declarative input to crisp output.".to_string();
            scenes.push(MotionSceneSpec {
                id: Some("diagram".into()),
                duration_sec: Some(3.2),
                transition_in: SceneTransitionKind::Crossfade,
                entrance: EntrancePreset::DrawOn,
                diagram: Some(DiagramSpec {
                    title: Some(format!("{title} Pipeline")),
                    nodes: vec![
                        DiagramNodeSpec { id: "in".into(), label: "Declarative Spec".into(), subtitle: None, shape: None, accent: false, fields: Vec::new() },
                        DiagramNodeSpec { id: "core".into(), label: "Pure-Rust Engine".into(), subtitle: None, shape: None, accent: true, fields: Vec::new() },
                        DiagramNodeSpec { id: "out".into(), label: "Verified Media".into(), subtitle: None, shape: None, accent: false, fields: Vec::new() },
                    ],
                    edges: vec![
                        DiagramEdgeSpec { from: "in".into(), to: "core".into(), label: Some("compile".into()), dashed: false, accent: false, bidirectional: false },
                        DiagramEdgeSpec { from: "core".into(), to: "out".into(), label: Some("render".into()), dashed: false, accent: true, bidirectional: false },
                    ],
                    ..Default::default()
                }),
                captions: split_text_to_caption_cues(&s2, 3.2),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("{cta}.");
            scenes.push(MotionSceneSpec {
                id: Some("summary".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::BlurDissolve,
                root: Some(SceneNode::Column {
                    gap: Some(18.0),
                    align: FlexAlign::Center,
                    justify: FlexJustify::Center,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::AudioVisualizer {
                            style_kind: AudioVisualizerStyle::RadialRing,
                            bars: Some(24),
                            values: Vec::new(),
                            accent: true,
                            mirror: false,
                            style: BoxStyle { width: Some(180.0), height: Some(180.0), ..Default::default() },
                        },
                        SceneNode::Text {
                            text: cta.clone(),
                            size: Some(34.0),
                            bold: true,
                            italic: false,
                            mono: false,
                            color: Some("fg".into()),
                            align: TextAlign::Center,
                            line_height: Some(1.2),
                            max_lines: Some(2),
                            letter_spacing: None,
                            style: BoxStyle { fit_text: true, ..Default::default() },
                        },
                    ],
                }),
                captions: split_text_to_caption_cues(&s3, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        "data_story" => {
            let s1 = format!("{title}: key metrics at a glance.");
            scenes.push(MotionSceneSpec {
                id: Some("hook".into()),
                duration_sec: Some(2.2),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "METRICS", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.2),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = format!("{metric_label} reached {metric_prefix}{metric_to:.1}{metric_suffix}.");
            scenes.push(MotionSceneSpec {
                id: Some("counter".into()),
                duration_sec: Some(2.6),
                transition_in: SceneTransitionKind::Iris,
                root: Some(SceneNode::AnimatedCounter {
                    from: 0.0,
                    to: metric_to,
                    progress: Some(1.0),
                    prefix: Some(metric_prefix),
                    suffix: Some(metric_suffix),
                    decimals: Some(1),
                    thousands_sep: true,
                    label: Some(metric_label),
                    size: Some(74.0),
                    accent: true,
                    style: BoxStyle::default(),
                }),
                captions: split_text_to_caption_cues(&s2, 2.6),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = "Full dashboard breakdown verified in real time.".to_string();
            scenes.push(MotionSceneSpec {
                id: Some("dash".into()),
                duration_sec: Some(2.8),
                transition_in: SceneTransitionKind::SlideLeft,
                template: Some("kpi_dashboard".into()),
                data: data.cloned(),
                captions: split_text_to_caption_cues(&s3, 2.8),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        "code_walkthrough" => {
            let s1 = format!("Code walkthrough: {title}.");
            scenes.push(MotionSceneSpec {
                id: Some("title".into()),
                duration_sec: Some(2.0),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "CODE", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.0),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = "Clean, type-safe implementation with zero runtime bloat.".to_string();
            scenes.push(MotionSceneSpec {
                id: Some("code".into()),
                duration_sec: Some(3.2),
                transition_in: SceneTransitionKind::WipeLeft,
                template: Some("code_showcase".into()),
                data: data.cloned(),
                captions: split_text_to_caption_cues(&s2, 3.2),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = "Verified end-to-end with zero warnings.".to_string();
            scenes.push(MotionSceneSpec {
                id: Some("term".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::SlideUp,
                template: Some("terminal_card".into()),
                data: data.cloned(),
                captions: split_text_to_caption_cues(&s3, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        "comparison_battle" => {
            let s1 = format!("{title}: side-by-side comparison.");
            scenes.push(MotionSceneSpec {
                id: Some("intro".into()),
                duration_sec: Some(2.2),
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "COMPARE", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.2),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = "Comparing architecture, speed, and memory footprint directly.".to_string();
            scenes.push(MotionSceneSpec {
                id: Some("versus".into()),
                duration_sec: Some(3.0),
                transition_in: SceneTransitionKind::Flip,
                template: Some("comparison_card".into()),
                data: data.cloned(),
                captions: split_text_to_caption_cues(&s2, 3.0),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("Result: {metric_prefix}{metric_to:.1}{metric_suffix}.");
            scenes.push(MotionSceneSpec {
                id: Some("verdict".into()),
                duration_sec: Some(2.4),
                transition_in: SceneTransitionKind::Iris,
                root: Some(SceneNode::AnimatedCounter {
                    from: 0.0,
                    to: metric_to,
                    progress: Some(1.0),
                    prefix: Some(metric_prefix),
                    suffix: Some(metric_suffix),
                    decimals: Some(1),
                    thousands_sep: true,
                    label: Some(metric_label),
                    size: Some(68.0),
                    accent: true,
                    style: BoxStyle::default(),
                }),
                captions: split_text_to_caption_cues(&s3, 2.4),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
        _ => {
            // `social_hook` — portrait 9:16 safe-zone-aware vertical reel
            let s1 = format!("{title}!");
            scenes.push(MotionSceneSpec {
                id: Some("hook".into()),
                duration_sec: Some(2.0),
                entrance: EntrancePreset::SpringPop,
                template: Some("og_card".into()),
                data: Some(json!({ "eyebrow": "SHORT", "title": title, "subtitle": subtitle })),
                captions: split_text_to_caption_cues(&s1, 2.0),
                ..Default::default()
            });
            scripts.push(Some(s1));

            let s2 = format!("{subtitle}.");
            scenes.push(MotionSceneSpec {
                id: Some("phone".into()),
                duration_sec: Some(2.6),
                transition_in: SceneTransitionKind::WipeUp,
                root: Some(SceneNode::DeviceMockup {
                    frame: DeviceFrameKind::IphonePro,
                    title: Some(title.clone()),
                    url: Some(url.clone()),
                    style: BoxStyle::default(),
                    children: vec![SceneNode::AnimatedCounter {
                        from: 0.0,
                        to: metric_to,
                        progress: Some(1.0),
                        prefix: Some(metric_prefix),
                        suffix: Some(metric_suffix),
                        decimals: Some(1),
                        thousands_sep: true,
                        label: Some(metric_label),
                        size: Some(54.0),
                        accent: true,
                        style: BoxStyle::default(),
                    }],
                }),
                captions: split_text_to_caption_cues(&s2, 2.6),
                ..Default::default()
            });
            scripts.push(Some(s2));

            let s3 = format!("{cta}!");
            scenes.push(MotionSceneSpec {
                id: Some("cta".into()),
                duration_sec: Some(2.0),
                transition_in: SceneTransitionKind::Iris,
                template: Some("quote_card".into()),
                data: Some(json!({ "quote": cta, "author": title, "role": url })),
                captions: split_text_to_caption_cues(&s3, 2.0),
                ..Default::default()
            });
            scripts.push(Some(s3));
        }
    }

    let mut motion = StudioMotionSpec {
        preset: Some(preset_id.to_string()),
        width: Some(w),
        height: Some(h),
        fps: Some(24),
        theme: theme_override.or_else(|| brand.map(|b| b.closest_theme_id().to_string())),
        title: Some(title),
        padding: Some(if is_portrait { 72.0 } else { 48.0 }),
        caption_style: if is_portrait {
            CaptionStyle::KineticSlam
        } else {
            CaptionStyle::KaraokePill
        },
        auto_sfx: true,
        scenes,
        ..Default::default()
    };
    if let Some(b) = brand {
        apply_brand_kit_to_motion(&mut motion, b);
    }

    Ok(CompiledDeckVideoPlan {
        motion,
        narration_scripts: scripts,
    })
}

// ── Multi-Aspect Responsive Social Reflow (`16:9` -> `9:16` -> `1:1`) ────────

/// Reflows a `StudioMotionSpec` cleanly for a target preset (`hd_1080p`, `hd_720p`,
/// `portrait_reel`, `square`, `og_card`) — adjusting dimensions, safe-zone padding,
/// portrait column stacking, `fit_text`, and social caption styles automatically!
pub fn reflow_motion_spec_for_preset(spec: &StudioMotionSpec, preset_id: &str) -> StudioMotionSpec {
    let mut out = spec.clone();
    let (w, h) = resolve_canvas_preset(preset_id)
        .map(|p| (p.width, p.height))
        .unwrap_or((1280, 720));
    out.preset = Some(preset_id.to_string());
    out.width = Some(w);
    out.height = Some(h);

    let portrait = h > w;
    if portrait {
        out.padding = Some(out.padding.unwrap_or(48.0).max(72.0));
        if matches!(out.caption_style, CaptionStyle::LowerThird) {
            out.caption_style = CaptionStyle::KaraokePill;
        }
    }
    for sc in &mut out.scenes {
        if let Some(root) = sc.root.as_mut() {
            reflow_node_recursive(root, portrait);
        }
    }
    out
}

fn reflow_node_recursive(node: &mut SceneNode, portrait: bool) {
    match node {
        SceneNode::Row {
            gap,
            align,
            justify,
            style,
            children,
        } => {
            for ch in children.iter_mut() {
                reflow_node_recursive(ch, portrait);
            }
            if portrait && children.len() >= 2 {
                let taken = std::mem::take(children);
                *node = SceneNode::Column {
                    gap: *gap,
                    align: *align,
                    justify: *justify,
                    style: style.clone(),
                    children: taken,
                };
            }
        }
        SceneNode::Grid {
            columns, children, ..
        } => {
            if portrait && *columns > 1 {
                *columns = 1;
            }
            for ch in children {
                reflow_node_recursive(ch, portrait);
            }
        }
        SceneNode::Column { children, .. }
        | SceneNode::Stack { children, .. }
        | SceneNode::Card { children, .. }
        | SceneNode::DeviceMockup { children, .. } => {
            for ch in children {
                reflow_node_recursive(ch, portrait);
            }
        }
        SceneNode::Text { style, .. } => {
            if portrait {
                style.fit_text = true;
            }
        }
        _ => {}
    }
}

/// Compiles a fetched webpage (`ExtractedWebBrand` + optional screenshot base64) into a
/// ready-to-render branded product promo `CompiledDeckVideoPlan`.
pub fn compile_website_to_motion_spec(
    extracted: &ExtractedWebBrand,
    screenshot_base64: Option<String>,
    preset_override: Option<&str>,
) -> ZStudioResult<CompiledDeckVideoPlan> {
    let mut payload = json!({
        "title": extracted.page_title,
        "subtitle": extracted.description,
        "url": extracted.brand.source_url.as_deref().unwrap_or("https://zenko.dev"),
        "highlights": if extracted.headings.is_empty() {
            vec![extracted.page_title.clone()]
        } else {
            extracted.headings.clone()
        },
        "cta": format!("Explore {}", extracted.page_title),
    });
    if let Some(b64) = screenshot_base64
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("screenshot_base64".into(), Value::String(b64));
    }
    compile_studio_recipe(
        "product_launch",
        Some(&payload),
        Some(&extracted.brand),
        preset_override,
        None,
    )
}

// ── Zero-Regex HTML / Hex Scanners ───────────────────────────────────────────

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(32);
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 36 {
            break;
        }
    }
    let clean = out.trim_matches('-');
    if clean.is_empty() {
        "brand".to_string()
    } else {
        clean.to_string()
    }
}

fn extract_tag_text(html: &str, tag: &str) -> Option<String> {
    extract_all_tag_texts(html, tag, 1).into_iter().next()
}

fn extract_all_tag_texts(html: &str, tag: &str, limit: usize) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while out.len() < limit {
        let Some(rel_start) = lower[cursor..].find(&open_pat) else {
            break;
        };
        let tag_start = cursor + rel_start;
        let after_name = tag_start + open_pat.len();
        let next_b = lower.as_bytes().get(after_name).copied().unwrap_or(b' ');
        if !matches!(next_b, b'>' | b' ' | b'\t' | b'\n' | b'\r') {
            cursor = after_name;
            continue;
        }
        let Some(rel_gt) = lower[after_name..].find('>') else {
            break;
        };
        let content_start = after_name + rel_gt + 1;
        let Some(rel_close) = lower[content_start..].find(&close_pat) else {
            break;
        };
        let raw_inner = &html[content_start..content_start + rel_close];
        let clean = strip_html_tags_and_collapse(raw_inner);
        if !clean.is_empty() {
            out.push(clean);
        }
        cursor = content_start + rel_close + close_pat.len();
    }
    out
}

fn extract_meta_content(html: &str, name_key: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let needle = name_key.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<meta") {
        let start = cursor + rel;
        let Some(rel_end) = lower[start..].find('>') else {
            break;
        };
        let tag_raw = &html[start..start + rel_end + 1];
        let tag_low = &lower[start..start + rel_end + 1];
        if tag_low.contains(&needle)
            && let Some(content) = extract_attr_value(tag_raw, "content")
            && !content.trim().is_empty()
        {
            return Some(content.trim().to_string());
        }
        cursor = start + rel_end + 1;
    }
    None
}

fn extract_attr_value(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let pat = format!("{attr}=");
    let pos = lower.find(&pat)?;
    let rest = tag[pos + pat.len()..].trim_start();
    let first = rest.chars().next()?;
    if first == '"' || first == '\'' {
        let inner = &rest[1..];
        let end = inner.find(first)?;
        Some(inner[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn strip_html_tags_and_collapse(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    let mut prev_ws = true;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => {
                if c.is_whitespace() {
                    if !prev_ws {
                        out.push(' ');
                        prev_ws = true;
                    }
                } else {
                    out.push(c);
                    prev_ws = false;
                }
            }
            _ => {}
        }
    }
    out.trim().to_string()
}

fn parse_hex_rgba(raw: &str) -> Option<Rgba8> {
    let hex = raw.trim().trim_start_matches('#');
    if !hex.is_ascii() {
        return None;
    }
    match hex.len() {
        6 => Some(Rgba8::new(
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            255,
        )),
        3 => {
            let b = hex.as_bytes();
            let nib = |c: u8| -> Option<u8> {
                match c {
                    b'0'..=b'9' => Some(c - b'0'),
                    b'a'..=b'f' => Some(c - b'a' + 10),
                    b'A'..=b'F' => Some(c - b'A' + 10),
                    _ => None,
                }
            };
            Some(Rgba8::new(
                nib(b[0])? * 17,
                nib(b[1])? * 17,
                nib(b[2])? * 17,
                255,
            ))
        }
        _ => None,
    }
}

fn scan_hex_colors(text: &str, max_results: usize) -> Vec<Rgba8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() && out.len() < max_results {
        if bytes[i] == b'#' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_hexdigit() && end - start < 8 {
                end += 1;
            }
            let len = end - start;
            if (len == 6 || len == 3)
                && let Ok(s) = std::str::from_utf8(&bytes[start..end])
                && let Some(c) = parse_hex_rgba(s)
            {
                out.push(c);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}
