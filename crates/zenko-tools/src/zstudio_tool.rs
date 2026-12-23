//! Deferred `zstudio` Tool — 100% Pure-Rust Browserless Visual Media, Motion & Video Engine.
//!
//! Capabilities (zero Chromium, zero Node.js, zero Python, zero external runtimes):
//! - `list_templates`: Discover all 8 declarative 60/30/10 ZStudio card/code/dashboard templates
//! - `list_presets`: List named canvas dimension presets (`og_card`, `hd_1080p`, `square`, `diagram`, etc.) & themes
//! - `render_template`: Compile & render any ZStudio template directly to `.png`, `.webp`, or `.svg`
//! - `create_diagram`: Deterministic pure-Rust Sugiyama layered graph & multi-diagram engine (`flowchart`, `architecture`, `sequence`, `state`, `erd`, `mindmap`) -> `.svg`, `.png`, or `.webp`
//! - `create_svg`: Compile a typed Scene Graph IR into crisp standalone SVG 1.1/2.0
//! - `create_image`: Direct SIMD `vello_cpu` + `rustybuzz` OpenType rasterization -> `.png` or `.webp`
//! - `render_storyboard`: 3x3 keyframe contact sheet PNG + deterministic Motion QA report
//! - `create_animation`: Multi-scene spring/bezier animations -> GIF, APNG, Animated WebP, Animated SVG
//! - `create_video`: Fast-start H.264 `.mp4` (100% pure-Rust Baseline fallback + optional host `ffmpeg` + local Kokoro TTS voiceover sync) & `.webm`
//! - `deck_to_video`: Compile ZCraft `.pptx` decks (with speaker notes), `.pdf` docs, or `.md` briefs into animated video + captions + optional Kokoro voiceover

use crate::jail::{
    format_display_rel_path, resolve_readable_path_for_session, resolve_workspace_or_hub_path,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    HUB_SUBDIR_ZSTUDIO, Result, RiskLevel, TOOL_ZSTUDIO, Tool, ToolConcurrency, ToolContext,
    ToolExposure, ToolOutput, ToolSet, ToolSpec, VOICE_KOKORO_DEFAULT_MODEL_ID,
    VOICE_KOKORO_DEFAULT_VOICE, ZCRAFT_VISION_MAX_IMAGE_BYTES, ZSTUDIO_ACTIONS, ZStudioAction,
    ZenkoError, is_zstudio_args_mutating,
};
use zenko_providers::{
    is_local_voice_model_installed, strip_markdown_for_speech, synthesize_native_tts,
};
use zenko_zcraft::constants::{DOCUMENT_THEMES, MAX_DOC_FILE_BYTES};
use zenko_zstudio::{
    BrandKitSpec, CANVAS_PRESETS, CaptionStyle, DIAGRAM_KIND_NAMES, DeckToVideoOptions,
    DiagramSpec, STUDIO_ANIM_FORMATS, STUDIO_IMAGE_FORMATS, STUDIO_RECIPES, STUDIO_TEMPLATES,
    STUDIO_VIDEO_FORMATS, SafeZoneProfile, SceneTransitionKind, SfxEvent, StudioAnimFormat,
    StudioCanvasSpec, StudioImageFormat, StudioMotionSpec, StudioVideoFormat, VideoEncoderMode,
    ZStudioError, analyze_reference_gif_bytes, analyze_reference_rgba_sequence, analyze_wav_audio,
    apply_brand_kit_to_motion, compare_png_renders, compile_markdown_to_motion_spec,
    compile_pdf_to_motion_spec, compile_pptx_to_motion_spec, compile_studio_recipe,
    compile_website_to_motion_spec, concat_scene_wav_tracks, decode_png_to_rgba8,
    extract_brand_from_html_or_css, ffmpeg_is_available, list_studio_recipes,
    list_studio_templates, mix_voice_bgm_and_sfx, parse_srt, parse_vtt,
    reflow_motion_spec_for_preset, render_motion_storyboard_with_safe_zone, render_snapshot_frames,
    render_studio_animation, render_studio_diagram, render_studio_scene, render_studio_template,
    render_studio_video, sanitize_slug, serialize_srt, split_text_to_caption_cues,
    wav_duration_sec,
};

pub struct ZStudioTool;

impl ZStudioTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ZStudioTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ZStudioTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_zstudio_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        let presets: Vec<&str> = CANVAS_PRESETS.iter().map(|p| p.id).collect();
        let templates: Vec<&str> = STUDIO_TEMPLATES.iter().map(|t| t.id).collect();
        let themes: Vec<&str> = DOCUMENT_THEMES.iter().map(|t| t.id).collect();
        let props: serde_json::Map<String, Value> = [
            ("action", json!({ "type": "string", "enum": ZSTUDIO_ACTIONS, "description": "Studio action: `list_templates`, `list_presets`, `render_template`, `create_diagram`, `create_svg`, `create_image`, `render_storyboard`, `create_animation`, `create_video`, or `deck_to_video`." })),
            ("output", json!({ "type": "string", "description": "Optional output path (defaults to `hub:zstudio/<slug>_<timestamp>.<ext>`). Extension infers format (`svg`, `png`, `webp`, `gif`, `mp4`, `webm`)." })),
            ("format", json!({ "type": "string", "enum": ["svg", "png", "webp", "gif", "apng", "animated_svg", "mp4", "webm"], "description": "Explicit output format (`svg`, `png`, `webp` for stills; `gif`, `apng`, `webp`, `animated_svg` for animations; `mp4`, `webm` for videos)." })),
            ("encoder", json!({ "type": "string", "enum": ["auto", "pure_rust", "ffmpeg"], "description": "Video encoder mode (`auto` uses host ffmpeg when available and pure-Rust H.264 Baseline MP4 otherwise; `pure_rust` forces zero-external-dep pure-Rust MP4)." })),
            ("voiceover", json!({ "type": "boolean", "description": "Synthesize local Kokoro TTS narration audio per scene and auto-sync scene durations (gracefully falls back to silent + captions if Kokoro weights are not downloaded)." })),
            ("narration", json!({ "description": "Optional narration text (`string` for scene 0 or `string[]` mapped 1:1 to scenes) used for Kokoro TTS voiceover and/or burned captions." })),
            ("voice", json!({ "type": "string", "description": "Optional Kokoro voice ID (default `af_heart`)." })),
            ("speech_rate", json!({ "type": "number", "description": "Optional Kokoro speech rate multiplier (0.5..=2.0, default 1.0)." })),
            ("path", json!({ "type": "string", "description": "Input `.pptx`, `.pdf`, or `.md` path for `deck_to_video` (supports workspace, `hub:`, and `artifact:`)." })),
            ("markdown", json!({ "type": "string", "description": "Inline Markdown brief for `deck_to_video` when `path` is omitted." })),
            ("sec_per_slide", json!({ "type": "number", "description": "Override duration per slide/page in seconds for `deck_to_video`." })),
            ("transition", json!({ "type": "string", "enum": ["cut", "crossfade", "slide_left", "slide_up", "zoom_in", "wipe_left", "wipe_up", "clock_wipe", "iris", "flip", "blur_dissolve"], "description": "Default inter-slide transition for `deck_to_video` (default `crossfade`)." })),
            ("motion_blur_samples", json!({ "type": "integer", "description": "Optional temporal motion blur sub-frame samples (`1` = off, `2..=8` = smooth shutter blur)." })),
            ("shutter_angle_deg", json!({ "type": "number", "description": "Optional camera shutter angle in degrees (`0..=360`, default `180`)." })),
            ("burn_notes_captions", json!({ "type": "boolean", "description": "Burn PPTX speaker notes / Markdown narration as lower-third captions (default true)." })),
            ("max_slides", json!({ "type": "integer", "description": "Max slides/pages to compile in `deck_to_video` (1..=32, default 24)." })),
            ("fps", json!({ "type": "integer", "description": "Animation or video frames per second (1..=60, default 24)." })),
            ("scenes", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered motion scenes for `create_animation` / `create_video` / `render_storyboard` (`duration_sec`, `template`, `data`, `diagram`, `root`, `layers`, `entrance`, `transition_in`, `transition_sec`, `tracks`, `captions`)." })),
            ("cols", json!({ "type": "integer", "description": "Storyboard contact sheet columns (1..=5, default 3)." })),
            ("rows", json!({ "type": "integer", "description": "Storyboard contact sheet rows (1..=5, default 3)." })),
            ("template", json!({ "type": "string", "enum": templates, "description": "Named 60/30/10 template for `render_template` (or optional shortcut on `create_image`/`create_svg`)." })),
            ("data", json!({ "type": "object", "description": "Structured template payload (e.g. `title`, `subtitle`, `code`, `filename`, `metrics`, `commands`, `highlights`)." })),
            ("preset", json!({ "type": "string", "enum": presets, "description": "Named canvas dimension preset (`og_card`, `hd_1080p`, `hd_720p`, `square`, `portrait_reel`, `diagram`, etc.)." })),
            ("theme", json!({ "type": "string", "enum": themes, "description": "Shared Zenko 60/30/10 theme ID (defaults to `obsidian_vermilion`)." })),
            ("width", json!({ "type": "integer", "description": "Explicit pixel width (32..=4096)." })),
            ("height", json!({ "type": "integer", "description": "Explicit pixel height (32..=4096)." })),
            ("title", json!({ "type": "string", "description": "Canvas or diagram title." })),
            ("subtitle", json!({ "type": "string", "description": "Optional diagram subtitle." })),
            ("background", json!({ "type": "object", "description": "Background spec (`kind`: `solid|linear_gradient|radial_gradient|dot_grid|line_grid`)." })),
            ("padding", json!({ "type": "number", "description": "Outer canvas padding in pixels." })),
            ("root", json!({ "type": "object", "description": "Root `SceneNode` tree (`kind`: `row|column|grid|stack|card|spacer|text|badge|stat_tile|progress_bar|code_block|terminal|rect|circle|ellipse|line|path|chart|qr_code|svg_embed|image|animated_counter|device_mockup|spotlight_callout|audio_visualizer`)." })),
            ("caption_style", json!({ "type": "string", "enum": ["lower_third", "karaoke_pill", "kinetic_slam"], "description": "Burned caption style (`lower_third`, word-highlighted `karaoke_pill`, or Reels/Shorts `kinetic_slam`)." })),
            ("bgm_path", json!({ "type": "string", "description": "Optional `.wav` background music path mixed under voiceover with automatic sidechain ducking & LUFS normalization." })),
            ("bgm_base_db", json!({ "type": "number", "description": "Base BGM gain in dB (default `-16.0`)." })),
            ("bgm_duck_db", json!({ "type": "number", "description": "Sidechain BGM duck amount under speech in dB (default `-12.0`)." })),
            ("auto_sfx", json!({ "type": "boolean", "description": "Synthesize subtle procedural transition `whoosh` and `pop` SFX automatically (default false)." })),
            ("sfx_events", json!({ "type": "array", "items": { "type": "object" }, "description": "Explicit procedural SFX cues (`kind`: `whoosh|pop|click|chime|sub_drop|riser`, `time_sec`, `gain_db`)." })),
            ("snap_to_beats", json!({ "type": "boolean", "description": "When `bgm_path` is provided, snap scene cuts gently to the detected beat grid." })),
            ("srt_path", json!({ "type": "string", "description": "Optional `.srt` or `.vtt` subtitle file imported onto timeline captions." })),
            ("export_srt", json!({ "type": "boolean", "description": "Write a sibling `.srt` subtitle file alongside the rendered video." })),
            ("recipe", json!({ "type": "string", "enum": STUDIO_RECIPES.iter().map(|r| r.id).collect::<Vec<_>>(), "description": "Named multi-scene recipe for `render_recipe`." })),
            ("brand_kit", json!({ "type": "string", "description": "Reusable Brand Kit slug stored under `hub:zstudio/brand_kits/<slug>.json`." })),
            ("op", json!({ "type": "string", "enum": ["list", "get", "save", "extract"], "description": "Operation for `brand_kit` (`list`, `get`, `save`, `extract`)." })),
            ("variants", json!({ "type": "array", "items": { "type": "string" }, "description": "Multi-aspect reflow presets exported in one pass (e.g. `[\"hd_720p\", \"portrait_reel\", \"square\"]`)." })),
            ("safe_zone", json!({ "type": "string", "enum": ["auto", "none", "youtube_16x9", "tiktok_9x16", "reels_9x16", "youtube_shorts_9x16", "square_1x1"], "description": "Platform safe-zone profile for `render_storyboard` QA audit." })),
            ("at_sec", json!({ "type": "array", "items": { "type": "number" }, "description": "Arbitrary timestamp list (seconds) for `snapshot_frames`." })),
            ("crop", json!({ "type": "array", "items": { "type": "integer" }, "description": "Optional `[x, y, width, height]` pixel crop for `snapshot_frames`." })),
            ("path_a", json!({ "type": "string", "description": "First PNG render path for `compare_renders`." })),
            ("path_b", json!({ "type": "string", "description": "Second PNG render path for `compare_renders`." })),
            ("url", json!({ "type": "string", "description": "Public `https://` website URL for `website_to_video` or `brand_kit` (`op: extract`)." })),
            ("html", json!({ "type": "string", "description": "Optional inline HTML/CSS string for `website_to_video` or `brand_kit` (`op: extract`)." })),
            ("screenshot_path", json!({ "type": "string", "description": "Optional local PNG screenshot path embedded inside `website_to_video` browser mockup." })),
            ("layers", json!({ "type": "array", "items": { "type": "object" }, "description": "Optional absolute/overlay `SceneNode` layers." })),
            ("kind", json!({ "type": "string", "enum": DIAGRAM_KIND_NAMES, "description": "Diagram kind for `create_diagram`." })),
            ("direction", json!({ "type": "string", "enum": ["top_down", "left_right", "bottom_up", "right_left"], "description": "Sugiyama graph ranking direction for `create_diagram`." })),
            ("nodes", json!({ "type": "array", "items": { "type": "object" }, "description": "Diagram nodes (`id`, `label`, `subtitle`, `shape`, `accent`, `fields`)." })),
            ("edges", json!({ "type": "array", "items": { "type": "object" }, "description": "Diagram edges (`from`, `to`, `label`, `dashed`, `accent`, `bidirectional`)." })),
            ("groups", json!({ "type": "array", "items": { "type": "object" }, "description": "Optional architecture clusters (`id`, `label`, `nodes`)." })),
            ("actors", json!({ "type": "array", "items": { "type": "string" }, "description": "Sequence diagram actors." })),
            ("messages", json!({ "type": "array", "items": { "type": "object" }, "description": "Sequence diagram messages (`from`, `to`, `label`, `dashed`, `accent`)." })),
            ("query", json!({ "type": "string", "description": "Optional filter string for `list_templates`." })),
            ("save_to_vault", json!({ "type": "boolean", "description": "Mirror a copy to `hub:zstudio/` (default true)." })),
            ("attach_preview", json!({ "type": "boolean", "description": "Attach PNG/WebP output to tool response for multimodal visual verification (default true when <= 3 MiB)." })),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        ToolSpec {
            name: TOOL_ZSTUDIO.into(),
            description: "100% pure-Rust browserless visual media, motion graphics & video studio (ZStudio): generate crisp SVG, PNG, and WebP graphics, syntax-highlighted code/terminal cards, KPI dashboards, social OG cards, Sugiyama diagrams, multi-scene animations (GIF, APNG, Animated WebP, Animated SVG), 3x3 Storyboard QA sheets, fast-start H.264 MP4/WebM videos with optional local Kokoro TTS voiceover, and ZCraft PPTX/PDF/Markdown deck-to-video compilation.".into(),
            parameters: json!({
                "type": "object",
                "properties": props,
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args.get("action").and_then(Value::as_str).unwrap_or("");
        let Some(action) = ZStudioAction::parse(raw_action) else {
            return Ok(error_output(&ZStudioError::invalid_arg(
                format!("unknown zstudio action `{raw_action}`"),
                format!("Valid actions: {}", ZSTUDIO_ACTIONS.join(", ")),
            )));
        };

        let res = match action {
            ZStudioAction::ListTemplates => Ok(handle_list_templates(&args)),
            ZStudioAction::ListPresets => Ok(handle_list_presets()),
            ZStudioAction::ListRecipes => Ok(handle_list_recipes(&args)),
            ZStudioAction::RenderTemplate => handle_render_template(ctx, &args).await,
            ZStudioAction::RenderRecipe => handle_render_recipe(ctx, &args).await,
            ZStudioAction::CreateDiagram => handle_create_diagram(ctx, &args).await,
            ZStudioAction::CreateSvg => handle_create_scene(ctx, &args, StudioImageFormat::Svg).await,
            ZStudioAction::CreateImage => {
                let fmt = resolve_format(&args, StudioImageFormat::Png);
                handle_create_scene(ctx, &args, fmt).await
            }
            ZStudioAction::CreateAnimation => handle_create_animation(ctx, &args).await,
            ZStudioAction::RenderStoryboard => handle_render_storyboard(ctx, &args).await,
            ZStudioAction::SnapshotFrames => handle_snapshot_frames(ctx, &args).await,
            ZStudioAction::CompareRenders => handle_compare_renders(ctx, &args).await,
            ZStudioAction::CreateVideo => handle_create_video(ctx, &args).await,
            ZStudioAction::DeckToVideo => handle_deck_to_video(ctx, &args).await,
            ZStudioAction::WebsiteToVideo => handle_website_to_video(ctx, &args).await,
            ZStudioAction::BrandKit => handle_brand_kit(ctx, &args).await,
            ZStudioAction::AnalyzeAudio => handle_analyze_audio(ctx, &args).await,
            ZStudioAction::AnalyzeReference => handle_analyze_reference(ctx, &args).await,
        };

        match res {
            Ok(out) => Ok(out),
            Err(err) => Ok(error_output(&err)),
        }
    }
}

fn error_output(err: &ZStudioError) -> ToolOutput {
    ToolOutput::err(
        json!({
            "success": false,
            "error": err.to_string(),
        })
        .to_string(),
    )
}

fn handle_list_templates(args: &Value) -> ToolOutput {
    let query = args.get("query").and_then(Value::as_str);
    let templates = list_studio_templates(query);
    ToolOutput::ok(
        json!({
            "success": true,
            "action": "list_templates",
            "count": templates.len(),
            "templates": templates,
        })
        .to_string(),
    )
}

fn handle_list_recipes(args: &Value) -> ToolOutput {
    let query = args.get("query").and_then(Value::as_str);
    let recipes = list_studio_recipes(query);
    ToolOutput::ok(
        json!({
            "success": true,
            "action": "list_recipes",
            "count": recipes.len(),
            "recipes": recipes,
        })
        .to_string(),
    )
}

fn handle_list_presets() -> ToolOutput {
    let presets: Vec<Value> = CANVAS_PRESETS
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "label": p.label,
                "width": p.width,
                "height": p.height,
                "aspect": p.aspect,
            })
        })
        .collect();
    let themes: Vec<Value> = DOCUMENT_THEMES
        .iter()
        .map(|t| json!({ "id": t.id, "label": t.label }))
        .collect();
    ToolOutput::ok(
        json!({
            "success": true,
            "action": "list_presets",
            "presets": presets,
            "themes": themes,
            "diagram_kinds": DIAGRAM_KIND_NAMES,
            "formats": STUDIO_IMAGE_FORMATS,
            "animation_formats": STUDIO_ANIM_FORMATS,
            "video_formats": STUDIO_VIDEO_FORMATS,
            "ffmpeg_available": ffmpeg_is_available(),
        })
        .to_string(),
    )
}

async fn handle_render_template(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let tpl_id = args
        .get("template")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required parameter `template`",
                "Call `list_templates` or pass one of: og_card, code_showcase, terminal_card, kpi_dashboard, architecture_poster, quote_card, comparison_card, changelog_card.",
            )
        })?
        .to_string();
    let fmt = resolve_format(args, StudioImageFormat::Png);
    let data = args.get("data").cloned();
    let theme = args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned);
    let preset = args.get("preset").and_then(Value::as_str).map(ToOwned::to_owned);

    let tpl_for_block = tpl_id.clone();
    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_template(&tpl_for_block, data.as_ref(), theme, preset, fmt)
    })
    .await
    .map_err(|e| ZStudioError::render(format!("zstudio worker join failed: {e}")))??;

    finalize_studio_artifact(ctx, args, "render_template", &tpl_id, fmt, bytes, receipt).await
}

async fn handle_create_diagram(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let mut diag_val = args.clone();
    if let Some(obj) = diag_val.as_object_mut() {
        obj.remove("action");
        obj.remove("output");
        obj.remove("format");
        obj.remove("save_to_vault");
        obj.remove("attach_preview");
    }
    let spec: DiagramSpec = serde_json::from_value(diag_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid diagram specification: {e}"),
            "Provide `kind` (`flowchart|architecture|sequence|state|erd|mindmap`) with `nodes`+`edges` or `actors`+`messages`.",
        )
    })?;
    let stem = spec
        .title
        .as_deref()
        .unwrap_or(spec.kind.as_str())
        .to_string();
    let fmt = resolve_format(args, StudioImageFormat::Svg);

    let (bytes, receipt) =
        tokio::task::spawn_blocking(move || render_studio_diagram(&spec, fmt))
            .await
            .map_err(|e| ZStudioError::render(format!("zstudio worker join failed: {e}")))??;

    finalize_studio_artifact(ctx, args, "create_diagram", &stem, fmt, bytes, receipt).await
}

async fn handle_create_scene(
    ctx: &ToolContext,
    args: &Value,
    default_fmt: StudioImageFormat,
) -> std::result::Result<ToolOutput, ZStudioError> {
    // Allow shorthand `template` directly on `create_image` / `create_svg`.
    if args
        .get("template")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        return handle_render_template(ctx, args).await;
    }

    let mut scene_val = args.clone();
    if let Some(obj) = scene_val.as_object_mut() {
        obj.remove("action");
        obj.remove("output");
        obj.remove("format");
        obj.remove("save_to_vault");
        obj.remove("attach_preview");
    }
    let spec: StudioCanvasSpec = serde_json::from_value(scene_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid studio scene specification: {e}"),
            "Provide `root` and/or `layers` with valid `SceneNode` kinds (`row`, `column`, `grid`, `card`, `text`, `code_block`, `chart`, etc.).",
        )
    })?;
    let stem = spec.title.as_deref().unwrap_or("studio").to_string();
    let fmt = if matches!(default_fmt, StudioImageFormat::Svg) {
        StudioImageFormat::Svg
    } else {
        resolve_format(args, default_fmt)
    };
    let action_name = if matches!(fmt, StudioImageFormat::Svg) {
        "create_svg"
    } else {
        "create_image"
    };

    let (bytes, receipt) =
        tokio::task::spawn_blocking(move || render_studio_scene(&spec, fmt))
            .await
            .map_err(|e| ZStudioError::render(format!("zstudio worker join failed: {e}")))??;

    finalize_studio_artifact(ctx, args, action_name, &stem, fmt, bytes, receipt).await
}

fn parse_motion_spec(args: &Value) -> std::result::Result<StudioMotionSpec, ZStudioError> {
    let mut motion_val = args.clone();
    if let Some(obj) = motion_val.as_object_mut() {
        for key in [
            "action",
            "output",
            "format",
            "encoder",
            "voiceover",
            "narration",
            "voice",
            "speech_rate",
            "bgm_path",
            "bgm_base_db",
            "bgm_duck_db",
            "sfx_events",
            "srt_path",
            "export_srt",
            "recipe",
            "brand_kit",
            "op",
            "variants",
            "safe_zone",
            "at_sec",
            "crop",
            "path_a",
            "path_b",
            "url",
            "html",
            "screenshot_path",
            "save_to_vault",
            "attach_preview",
            "cols",
            "rows",
        ] {
            obj.remove(key);
        }
    }
    serde_json::from_value(motion_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid motion specification: {e}"),
            "Provide `scenes: [{ duration_sec, template, data, entrance, transition_in, tracks, captions }]`.",
        )
    })
}

fn extract_narration_overrides(args: &Value, scene_count: usize) -> Vec<Option<String>> {
    let mut out = vec![None; scene_count];
    match args.get("narration") {
        Some(Value::String(s)) => {
            let cleaned = s.trim();
            if !cleaned.is_empty() && !out.is_empty() {
                out[0] = Some(cleaned.to_string());
            }
        }
        Some(Value::Array(arr)) => {
            for (i, item) in arr.iter().enumerate().take(scene_count) {
                if let Some(s) = item.as_str().map(str::trim).filter(|t| !t.is_empty()) {
                    out[i] = Some(s.to_string());
                }
            }
        }
        _ => {}
    }
    out
}

struct VoiceoverBuildOutcome {
    wav_bytes: Option<Vec<u8>>,
    voiceover_status: &'static str,
    voiceover_note: Option<String>,
}

async fn synthesize_scene_voiceover(
    ctx: &ToolContext,
    args: &Value,
    spec: &mut StudioMotionSpec,
    scripts: &[Option<String>],
) -> VoiceoverBuildOutcome {
    let explicit_voiceover = args.get("voiceover").and_then(Value::as_bool);
    let has_scripts = scripts.iter().any(|s| s.as_deref().is_some_and(|t| !t.trim().is_empty()));
    let want_voiceover = match explicit_voiceover {
        Some(false) => false,
        Some(true) => has_scripts,
        None => args.get("narration").is_some() && has_scripts,
    };

    // Always ensure burned captions exist when explicit narration text was passed and a scene has none.
    let burn_captions = args
        .get("burn_notes_captions")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if burn_captions {
        for (scene, script) in spec.scenes.iter_mut().zip(scripts.iter()) {
            if scene.captions.is_empty()
                && let Some(text) = script.as_deref().filter(|t| !t.trim().is_empty())
            {
                let dur = scene.duration_sec.unwrap_or(3.0).clamp(0.4, 30.0);
                scene.captions = split_text_to_caption_cues(text, dur);
            }
        }
    }

    if !want_voiceover {
        return VoiceoverBuildOutcome {
            wav_bytes: None,
            voiceover_status: "disabled",
            voiceover_note: None,
        };
    }

    let models_root = ctx.data_dir.join("models").join("voice");
    if !is_local_voice_model_installed(&models_root, VOICE_KOKORO_DEFAULT_MODEL_ID) {
        return VoiceoverBuildOutcome {
            wav_bytes: None,
            voiceover_status: "fallback_silent_captioned",
            voiceover_note: Some(format!(
                "Local Kokoro TTS model `{VOICE_KOKORO_DEFAULT_MODEL_ID}` is not installed under `{}`; rendered video with burned captions instead. Install Kokoro in Voice Settings to enable local voiceover.",
                models_root.display()
            )),
        };
    }

    let voice = args
        .get("voice")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(VOICE_KOKORO_DEFAULT_VOICE)
        .to_string();
    let rate = args
        .get("speech_rate")
        .and_then(Value::as_f64)
        .map(|v| (v as f32).clamp(0.5, 2.0))
        .unwrap_or(1.0);

    let mut segments: Vec<(Option<Vec<u8>>, f64)> = Vec::with_capacity(spec.scenes.len());
    let mut synthesized_count = 0usize;
    let mut first_error: Option<String> = None;

    for (idx, scene) in spec.scenes.iter_mut().enumerate() {
        let base_dur = scene.duration_sec.unwrap_or(3.0).clamp(0.4, 30.0);
        let raw_script = scripts
            .get(idx)
            .and_then(|o| o.as_deref())
            .map(strip_markdown_for_speech);
        let cleaned = raw_script
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(spoken) = cleaned {
            match synthesize_native_tts(
                models_root.clone(),
                VOICE_KOKORO_DEFAULT_MODEL_ID.to_string(),
                spoken.to_string(),
                voice.clone(),
                rate,
                120,
            )
            .await
            {
                Ok(audio) => {
                    let wav_dur = wav_duration_sec(&audio.bytes).unwrap_or(base_dur as f64);
                    let synced_dur = (wav_dur + 0.35).max(base_dur as f64).min(30.0);
                    scene.duration_sec = Some(synced_dur as f32);
                    if burn_captions {
                        scene.captions = split_text_to_caption_cues(spoken, synced_dur as f32);
                    }
                    synthesized_count += 1;
                    segments.push((Some(audio.bytes), synced_dur));
                }
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err.to_string());
                    }
                    segments.push((None, base_dur as f64));
                }
            }
        } else {
            segments.push((None, base_dur as f64));
        }
    }

    if synthesized_count == 0 {
        return VoiceoverBuildOutcome {
            wav_bytes: None,
            voiceover_status: "fallback_silent_captioned",
            voiceover_note: first_error.map(|e| format!("Kokoro TTS fallback to silent+captions: {e}")),
        };
    }

    match concat_scene_wav_tracks(&segments, 24_000) {
        Some(stitched) => VoiceoverBuildOutcome {
            wav_bytes: Some(stitched),
            voiceover_status: "kokoro_local_synced",
            voiceover_note: None,
        },
        None => VoiceoverBuildOutcome {
            wav_bytes: None,
            voiceover_status: "fallback_silent_captioned",
            voiceover_note: Some("Audio track stitch produced empty WAV; rendered silent+captions.".into()),
        },
    }
}

fn resolve_video_format(args: &Value, fallback: StudioVideoFormat) -> StudioVideoFormat {
    if let Some(fmt_str) = args.get("format").and_then(Value::as_str)
        && let Some(parsed) = StudioVideoFormat::from_name_or_ext(fmt_str)
    {
        return parsed;
    }
    if let Some(out_str) = args.get("output").and_then(Value::as_str)
        && let Some(ext) = Path::new(out_str).extension().and_then(|e| e.to_str())
        && let Some(parsed) = StudioVideoFormat::from_name_or_ext(ext)
    {
        return parsed;
    }
    fallback
}

fn resolve_video_encoder_mode(args: &Value) -> VideoEncoderMode {
    args.get("encoder")
        .and_then(Value::as_str)
        .and_then(VideoEncoderMode::parse)
        .unwrap_or(VideoEncoderMode::Auto)
}

async fn read_jailed_media_bytes(
    ctx: &ToolContext,
    raw_path: &str,
) -> std::result::Result<(PathBuf, Vec<u8>), ZStudioError> {
    let resolved = resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        raw_path,
        true,
    )
    .map_err(|e| {
        ZStudioError::invalid_arg(
            format!("media path `{raw_path}` rejected: {e}"),
            "Provide a valid path inside workspace, `hub:`, or `artifact:`.",
        )
    })?;
    let meta = tokio::fs::metadata(&resolved).await?;
    if meta.len() > MAX_DOC_FILE_BYTES {
        return Err(ZStudioError::invalid_arg(
            "input media exceeds 32 MiB cap",
            "Trim or resample the audio/subtitle file under 32 MiB.",
        ));
    }
    let bytes = tokio::fs::read(&resolved).await?;
    Ok((resolved, bytes))
}

async fn handle_analyze_audio(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_path = args
        .get("path")
        .or_else(|| args.get("bgm_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `path` (`.wav` file) for `analyze_audio`",
                "Pass `path: \"hub:zstudio/track.wav\"`.",
            )
        })?;
    let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
    let report = tokio::task::spawn_blocking(move || analyze_wav_audio(&bytes))
        .await
        .map_err(|e| ZStudioError::render(format!("audio analyzer worker failed: {e}")))??;
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "analyze_audio",
            "path": display,
            "analysis": report,
        })
        .to_string(),
    ))
}

async fn prepare_audio_and_subtitles(
    ctx: &ToolContext,
    args: &Value,
    spec: &mut StudioMotionSpec,
    voiceover_wav: Option<Vec<u8>>,
) -> std::result::Result<(Option<Vec<u8>>, Option<String>), ZStudioError> {
    if let Some(style_val) = args.get("caption_style")
        && let Ok(parsed) = serde_json::from_value::<CaptionStyle>(style_val.clone())
    {
        spec.caption_style = parsed;
    }

    // Import optional external .srt / .vtt subtitles onto scene captions
    if let Some(srt_raw) = args
        .get("srt_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (srt_resolved, srt_bytes) = read_jailed_media_bytes(ctx, srt_raw).await?;
        let text = String::from_utf8_lossy(&srt_bytes);
        let cues = if srt_resolved
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("vtt"))
        {
            parse_vtt(&text)
        } else {
            parse_srt(&text)
        };
        spec.apply_global_captions(&cues);
    }

    // Load optional BGM WAV & optionally snap scene cuts onto its real beat grid
    let bgm_wav = if let Some(bgm_raw) = args
        .get("bgm_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, bgm_raw).await?;
        Some(bytes)
    } else {
        None
    };

    let want_snap = spec.snap_to_beats
        || args
            .get("snap_to_beats")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    if want_snap && let Some(ref bgm_bytes) = bgm_wav {
        let bgm_clone = bgm_bytes.clone();
        if let Ok(Ok(analysis)) =
            tokio::task::spawn_blocking(move || analyze_wav_audio(&bgm_clone)).await
        {
            spec.snap_scenes_to_beats(&analysis.beat_times_sec);
        }
    }

    // Gather procedural SFX events (auto transition/entrance + explicit cues)
    let mut sfx: Vec<SfxEvent> = args
        .get("sfx_events")
        .and_then(|v| serde_json::from_value::<Vec<SfxEvent>>(v.clone()).ok())
        .unwrap_or_default();
    let want_auto_sfx = spec.auto_sfx
        || args
            .get("auto_sfx")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    if want_auto_sfx {
        sfx.extend(spec.build_auto_sfx_events());
    }

    // Compute total duration from compiled scene durations
    let total_dur_sec: f64 = spec
        .scenes
        .iter()
        .map(|s| f64::from(s.duration_sec.unwrap_or(2.5).clamp(0.25, 30.0)))
        .sum::<f64>()
        .max(0.5);

    let bgm_base_db = args
        .get("bgm_base_db")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(-16.0);
    let bgm_duck_db = args
        .get("bgm_duck_db")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(-12.0);

    let final_wav = if bgm_wav.is_some() || !sfx.is_empty() {
        let vo_move = voiceover_wav;
        let bgm_move = bgm_wav;
        let mixed = tokio::task::spawn_blocking(move || {
            mix_voice_bgm_and_sfx(
                vo_move.as_deref(),
                bgm_move.as_deref(),
                &sfx,
                total_dur_sec,
                bgm_base_db,
                bgm_duck_db,
            )
        })
        .await
        .map_err(|e| ZStudioError::render(format!("audio mix worker failed: {e}")))??;
        Some(mixed)
    } else {
        voiceover_wav
    };

    let srt_export = if args.get("export_srt").and_then(Value::as_bool).unwrap_or(false) {
        let cues = spec.collect_global_captions();
        if cues.is_empty() {
            None
        } else {
            Some(serialize_srt(&cues))
        }
    } else {
        None
    };

    Ok((final_wav, srt_export))
}

#[allow(clippy::too_many_arguments)]
async fn finalize_video_output(
    ctx: &ToolContext,
    args: &Value,
    action_name: &str,
    stem: &str,
    fmt: StudioVideoFormat,
    bytes: Vec<u8>,
    receipt: zenko_zstudio::StudioVideoReceipt,
    voiceover: VoiceoverBuildOutcome,
    srt_text: Option<String>,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(stem, fmt.extension()));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let srt_display = if let Some(srt) = srt_text {
        let srt_path = out_path.with_extension("srt");
        let _ = write_output_with_vault(ctx, args, &srt_path, srt.as_bytes()).await;
        Some(format_display_rel_path(
            &srt_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &srt_path.display().to_string(),
        ))
    } else {
        None
    };

    let payload = json!({
        "success": true,
        "action": action_name,
        "output": display_out,
        "vault_path": vault_ref,
        "srt_output": srt_display,
        "format": receipt.format,
        "mime_type": fmt.mime_type(),
        "encoder_used": receipt.encoder_used,
        "width": receipt.width,
        "height": receipt.height,
        "fps": receipt.fps,
        "total_frames": receipt.total_frames,
        "duration_sec": receipt.duration_sec,
        "scene_count": receipt.scene_count,
        "has_audio": receipt.has_audio,
        "voiceover_status": voiceover.voiceover_status,
        "voiceover_note": voiceover.voiceover_note,
        "bytes": receipt.bytes,
    })
    .to_string();

    let mut output = ToolOutput::ok(payload);
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": false,
    }));
    Ok(output)
}

async fn handle_create_video(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let mut spec = parse_motion_spec(args)?;
    if let Some(brand) = load_optional_brand_kit(ctx, args).await? {
        apply_brand_kit_to_motion(&mut spec, &brand);
    }
    let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
    let encoder_mode = resolve_video_encoder_mode(args);
    let stem = spec.title.as_deref().unwrap_or("video").to_string();

    let scripts = extract_narration_overrides(args, spec.scenes.len());
    let voiceover = synthesize_scene_voiceover(ctx, args, &mut spec, &scripts).await;
    let (wav_for_render, srt_text) =
        prepare_audio_and_subtitles(ctx, args, &mut spec, voiceover.wav_bytes.clone()).await?;

    if let Some(variants) = extract_variants_list(args) {
        return render_multi_aspect_variants(
            ctx,
            args,
            "create_video",
            &stem,
            &spec,
            &variants,
            fmt,
            encoder_mode,
            wav_for_render.as_deref(),
            voiceover,
        )
        .await;
    }

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_video(&spec, fmt, encoder_mode, wav_for_render.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("zstudio video worker failed: {e}")))??;

    finalize_video_output(
        ctx,
        args,
        "create_video",
        &stem,
        fmt,
        bytes,
        receipt,
        voiceover,
        srt_text,
    )
    .await
}

fn extract_variants_list(args: &Value) -> Option<Vec<String>> {
    let arr = args.get("variants").and_then(Value::as_array)?;
    let list: Vec<String> = arr
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(4)
        .map(ToOwned::to_owned)
        .collect();
    if list.is_empty() { None } else { Some(list) }
}

#[allow(clippy::too_many_arguments)]
async fn render_multi_aspect_variants(
    ctx: &ToolContext,
    args: &Value,
    action_name: &str,
    stem: &str,
    base_spec: &StudioMotionSpec,
    variants: &[String],
    fmt: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
    voiceover: VoiceoverBuildOutcome,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let mut rendered_items = Vec::with_capacity(variants.len());
    let mut primary_out_path: Option<PathBuf> = None;
    let mut primary_vault: Option<String> = None;
    let mut primary_display: Option<String> = None;
    let mut total_bytes = 0usize;

    for preset_id in variants {
        let reflowed = reflow_motion_spec_for_preset(base_spec, preset_id);
        let wav_owned = audio_wav.map(ToOwned::to_owned);
        let (bytes, receipt) = tokio::task::spawn_blocking(move || {
            render_studio_video(&reflowed, fmt, encoder_mode, wav_owned.as_deref())
        })
        .await
        .map_err(|e| ZStudioError::render(format!("variant `{preset_id}` render failed: {e}")))??;

        let variant_stem = format!("{stem}-{preset_id}");
        let raw_out = default_vault_output(&variant_stem, fmt.extension());
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

        total_bytes += bytes.len();
        if primary_out_path.is_none() {
            primary_out_path = Some(out_path);
            primary_vault = vault_ref.clone();
            primary_display = Some(display_out.clone());
        }
        rendered_items.push(json!({
            "preset": preset_id,
            "output": display_out,
            "vault_path": vault_ref,
            "width": receipt.width,
            "height": receipt.height,
            "duration_sec": receipt.duration_sec,
            "encoder_used": receipt.encoder_used,
            "bytes": receipt.bytes,
        }));
    }

    let payload = json!({
        "success": true,
        "action": action_name,
        "output": primary_display,
        "vault_path": primary_vault,
        "format": fmt.extension(),
        "voiceover_status": voiceover.voiceover_status,
        "voiceover_note": voiceover.voiceover_note,
        "variant_count": rendered_items.len(),
        "variants": rendered_items,
    })
    .to_string();

    let mut output = ToolOutput::ok(payload);
    output.metadata = Some(json!({
        "path": primary_out_path.map(|p| p.display().to_string()),
        "hub_path": primary_vault,
        "bytes": total_bytes,
        "vision_attached": false,
    }));
    Ok(output)
}

fn brand_kits_dir(ctx: &ToolContext) -> PathBuf {
    ctx.hub_dir.join(HUB_SUBDIR_ZSTUDIO).join("brand_kits")
}

async fn load_optional_brand_kit(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<Option<BrandKitSpec>, ZStudioError> {
    let Some(raw) = args
        .get("brand_kit")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let slug = sanitize_slug(raw);
    let path = brand_kits_dir(ctx).join(format!("{slug}.json"));
    let text = tokio::fs::read_to_string(&path).await.map_err(|_| {
        ZStudioError::invalid_arg(
            format!("brand kit `{slug}` not found under hub:zstudio/brand_kits/"),
            "Run `brand_kit` with `op: \"list\"` or `op: \"save\"` first.",
        )
    })?;
    let kit: BrandKitSpec = serde_json::from_str(&text)
        .map_err(|e| ZStudioError::render(format!("corrupt brand kit JSON `{slug}`: {e}")))?;
    Ok(Some(kit))
}

fn validate_public_http_url(raw: &str) -> std::result::Result<url::Url, ZStudioError> {
    let parsed = url::Url::parse(raw.trim()).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid URL `{raw}`: {e}"),
            "Provide a valid public `https://` or `http://` URL.",
        )
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ZStudioError::invalid_arg(
            "only `http://` and `https://` URLs are permitted",
            "Use a public web URL.",
        ));
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let blocked = host.is_empty()
        || host == "localhost"
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "127.0.0.1"
        || host == "::1"
        || host == "[::1]"
        || host == "0.0.0.0"
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || (host.starts_with("172.")
            && host
                .split('.')
                .nth(1)
                .and_then(|o| o.parse::<u8>().ok())
                .is_some_and(|n| (16..=31).contains(&n)));
    if blocked {
        return Err(ZStudioError::invalid_arg(
            format!("refusing private/loopback URL host `{host}`"),
            "Provide a public website URL or pass inline `html` / jailed `path` instead.",
        ));
    }
    Ok(parsed)
}

async fn fetch_public_html_capped(raw_url: &str) -> std::result::Result<String, ZStudioError> {
    let parsed = validate_public_http_url(raw_url)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(4))
        .user_agent("Zenko-ZStudio/1.0 (+https://github.com/aswin402/zenko)")
        .build()
        .map_err(|e| ZStudioError::render(format!("HTTP client init failed: {e}")))?;
    let resp = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| ZStudioError::render(format!("failed to fetch URL: {e}")))?;
    if !resp.status().is_success() {
        return Err(ZStudioError::render(format!(
            "URL returned HTTP {}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZStudioError::render(format!("failed reading HTTP body: {e}")))?;
    let capped = &bytes[..bytes.len().min(512 * 1024)];
    Ok(String::from_utf8_lossy(capped).into_owned())
}

async fn handle_brand_kit(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let op = args
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();
    let dir = brand_kits_dir(ctx);

    match op.as_str() {
        "list" => {
            let mut kits = Vec::new();
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                while let Ok(Some(entry)) = rd.next_entry().await {
                    if entry.path().extension().and_then(|e| e.to_str()) == Some("json")
                        && let Ok(raw) = tokio::fs::read_to_string(entry.path()).await
                        && let Ok(kit) = serde_json::from_str::<BrandKitSpec>(&raw)
                    {
                        kits.push(kit);
                    }
                }
            }
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "brand_kit",
                    "op": "list",
                    "count": kits.len(),
                    "brand_kits": kits,
                })
                .to_string(),
            ))
        }
        "get" => {
            let kit = load_optional_brand_kit(ctx, args).await?.ok_or_else(|| {
                ZStudioError::invalid_arg(
                    "missing `brand_kit` slug for `op: get`",
                    "Pass `brand_kit: \"acme\"`.",
                )
            })?;
            Ok(ToolOutput::ok(
                json!({ "success": true, "action": "brand_kit", "op": "get", "brand_kit": kit })
                    .to_string(),
            ))
        }
        "save" => {
            let kit_val = args.get("data").unwrap_or(args);
            let mut kit: BrandKitSpec = serde_json::from_value(kit_val.clone()).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid BrandKitSpec: {e}"),
                    "Provide `data: { id, name, bg, surface, fg, muted, accent, border, motion_tone }`.",
                )
            })?;
            kit.id = sanitize_slug(&kit.id);
            tokio::fs::create_dir_all(&dir).await?;
            let path = dir.join(format!("{}.json", kit.id));
            let json_bytes = serde_json::to_vec_pretty(&kit)
                .map_err(|e| ZStudioError::render(format!("serialize brand kit failed: {e}")))?;
            tokio::fs::write(&path, json_bytes).await?;
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "brand_kit",
                    "op": "save",
                    "vault_path": format!("hub:{HUB_SUBDIR_ZSTUDIO}/brand_kits/{}.json", kit.id),
                    "brand_kit": kit,
                })
                .to_string(),
            ))
        }
        "extract" => {
            let (source_text, source_url, default_slug) = if let Some(inline_html) =
                args.get("html").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
            {
                (inline_html.to_string(), args.get("url").and_then(Value::as_str).map(ToOwned::to_owned), "extracted".to_string())
            } else if let Some(raw_path) =
                args.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
            {
                let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
                let stem = resolved
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("brand")
                    .to_string();
                (String::from_utf8_lossy(&bytes).into_owned(), None, stem)
            } else if let Some(raw_url) =
                args.get("url").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
            {
                let html = fetch_public_html_capped(raw_url).await?;
                let host = url::Url::parse(raw_url)
                    .ok()
                    .and_then(|u| u.host_str().map(ToOwned::to_owned))
                    .unwrap_or_else(|| "web-brand".into());
                (html, Some(raw_url.to_string()), host)
            } else {
                return Err(ZStudioError::invalid_arg(
                    "missing `url`, `html`, or `path` for `brand_kit` extract",
                    "Provide `url: \"https://example.com\"`, local CSS/HTML `path`, or inline `html`.",
                ));
            };
            let slug = args
                .get("brand_kit")
                .and_then(Value::as_str)
                .map(sanitize_slug)
                .unwrap_or_else(|| sanitize_slug(&default_slug));
            let extracted = extract_brand_from_html_or_css(&source_text, &slug, source_url);
            tokio::fs::create_dir_all(&dir).await?;
            let path = dir.join(format!("{}.json", extracted.brand.id));
            let json_bytes = serde_json::to_vec_pretty(&extracted.brand)
                .map_err(|e| ZStudioError::render(format!("serialize brand kit failed: {e}")))?;
            tokio::fs::write(&path, json_bytes).await?;
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "brand_kit",
                    "op": "extract",
                    "vault_path": format!("hub:{HUB_SUBDIR_ZSTUDIO}/brand_kits/{}.json", extracted.brand.id),
                    "extracted": extracted,
                })
                .to_string(),
            ))
        }
        other => Err(ZStudioError::invalid_arg(
            format!("unknown brand_kit op `{other}`"),
            "Valid ops: `list`, `get`, `save`, `extract`.",
        )),
    }
}

async fn handle_render_recipe(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let recipe_id = args
        .get("recipe")
        .or_else(|| args.get("template"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `recipe` for `render_recipe`",
                "Call `list_recipes` or pass one of: product_launch, feature_demo, changelog_reel, explainer_voiceover, data_story, code_walkthrough, comparison_battle, social_hook.",
            )
        })?
        .to_string();

    let brand = load_optional_brand_kit(ctx, args).await?;
    let preset = args.get("preset").and_then(Value::as_str);
    let theme = args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned);
    let mut plan = compile_studio_recipe(&recipe_id, args.get("data"), brand.as_ref(), preset, theme)?;
    if let Some(fps) = args.get("fps").and_then(Value::as_u64) {
        plan.motion.fps = Some(fps as u16);
    }

    let overrides = extract_narration_overrides(args, plan.motion.scenes.len());
    let mut scripts = plan.narration_scripts;
    scripts.resize(plan.motion.scenes.len(), None);
    for (slot, ov) in scripts.iter_mut().zip(overrides.into_iter()) {
        if ov.is_some() {
            *slot = ov;
        }
    }

    let stem = plan
        .motion
        .title
        .clone()
        .unwrap_or_else(|| recipe_id.clone());
    let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
    let encoder_mode = resolve_video_encoder_mode(args);
    let voiceover = synthesize_scene_voiceover(ctx, args, &mut plan.motion, &scripts).await;
    let (wav_for_render, srt_text) =
        prepare_audio_and_subtitles(ctx, args, &mut plan.motion, voiceover.wav_bytes.clone())
            .await?;

    if let Some(variants) = extract_variants_list(args) {
        return render_multi_aspect_variants(
            ctx,
            args,
            "render_recipe",
            &stem,
            &plan.motion,
            &variants,
            fmt,
            encoder_mode,
            wav_for_render.as_deref(),
            voiceover,
        )
        .await;
    }

    let motion = plan.motion;
    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_video(&motion, fmt, encoder_mode, wav_for_render.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("recipe render worker failed: {e}")))??;

    finalize_video_output(
        ctx,
        args,
        "render_recipe",
        &stem,
        fmt,
        bytes,
        receipt,
        voiceover,
        srt_text,
    )
    .await
}

async fn handle_snapshot_frames(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let mut spec = parse_motion_spec(args)?;
    if let Some(brand) = load_optional_brand_kit(ctx, args).await? {
        apply_brand_kit_to_motion(&mut spec, &brand);
    }
    let at_sec: Vec<f64> = args
        .get("at_sec")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let crop = args
        .get("crop")
        .and_then(Value::as_array)
        .and_then(|a| {
            if a.len() == 4 {
                Some((
                    a[0].as_u64()? as u32,
                    a[1].as_u64()? as u32,
                    a[2].as_u64()? as u32,
                    a[3].as_u64()? as u32,
                ))
            } else {
                None
            }
        });
    let stem = spec.title.as_deref().unwrap_or("snapshot").to_string();
    let snaps = tokio::task::spawn_blocking(move || render_snapshot_frames(&spec, &at_sec, crop))
        .await
        .map_err(|e| ZStudioError::render(format!("snapshot worker failed: {e}")))??;

    let mut entries = Vec::with_capacity(snaps.len());
    let mut first_path: Option<PathBuf> = None;
    let mut first_vault: Option<String> = None;
    let mut first_display: Option<String> = None;
    let mut first_bytes = 0usize;

    for (idx, snap) in snaps.into_iter().enumerate() {
        let raw_out = if idx == 0
            && let Some(explicit) = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            explicit.to_string()
        } else {
            default_vault_output(&format!("{stem}-snap-{}", idx + 1), "png")
        };
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &snap.png_bytes).await?;
        let display =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
        if first_path.is_none() {
            first_path = Some(out_path);
            first_vault = vault_ref.clone();
            first_display = Some(display.clone());
            first_bytes = snap.png_bytes.len();
        }
        entries.push(json!({
            "time_sec": snap.time_sec,
            "width": snap.width,
            "height": snap.height,
            "bytes": snap.png_bytes.len(),
            "output": display,
            "vault_path": vault_ref,
        }));
    }

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vision_attached =
        attach_preview && first_bytes > 0 && first_bytes <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    let mut output = ToolOutput::ok(
        json!({
            "success": true,
            "action": "snapshot_frames",
            "output": first_display,
            "vault_path": first_vault,
            "count": entries.len(),
            "snapshots": entries,
        })
        .to_string(),
    );
    output.metadata = Some(json!({
        "path": first_path.map(|p| p.display().to_string()),
        "hub_path": first_vault,
        "bytes": first_bytes,
        "vision_attached": vision_attached,
    }));
    Ok(output)
}

async fn handle_compare_renders(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_a = args
        .get("path_a")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `path_a` for `compare_renders`",
                "Pass `path_a` and `path_b` pointing to two PNG renders.",
            )
        })?;
    let raw_b = args
        .get("path_b")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `path_b` for `compare_renders`",
                "Pass `path_a` and `path_b` pointing to two PNG renders.",
            )
        })?;
    let (_, bytes_a) = read_jailed_media_bytes(ctx, raw_a).await?;
    let (_, bytes_b) = read_jailed_media_bytes(ctx, raw_b).await?;

    let (report, heatmap_png) =
        tokio::task::spawn_blocking(move || compare_png_renders(&bytes_a, &bytes_b))
            .await
            .map_err(|e| ZStudioError::render(format!("compare_renders worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output("visual-diff", "png"));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &heatmap_png).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vision_attached = attach_preview
        && !heatmap_png.is_empty()
        && heatmap_png.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    let mut output = ToolOutput::ok(
        json!({
            "success": true,
            "action": "compare_renders",
            "output": display_out,
            "vault_path": vault_ref,
            "diff": report,
            "bytes": heatmap_png.len(),
        })
        .to_string(),
    );
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": heatmap_png.len(),
        "vision_attached": vision_attached,
    }));
    Ok(output)
}

async fn handle_analyze_reference(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_path = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `path` (`.gif`, `.png`, or `.mp4`) for `analyze_reference`",
                "Pass `path: \"hub:zstudio/reference.gif\"` or an `.mp4` / `.png` file.",
            )
        })?;
    let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let resolved_clone = resolved.clone();

    let report = tokio::task::spawn_blocking(move || match ext.as_str() {
        "gif" => analyze_reference_gif_bytes(&bytes),
        "png" => {
            let (w, h, rgba) = decode_png_to_rgba8(&bytes)?;
            Ok(analyze_reference_rgba_sequence(&[rgba], &[0.0], 1.0, w, h))
        }
        "mp4" | "webm" | "mov" => {
            if !ffmpeg_is_available() {
                return Err(ZStudioError::invalid_arg(
                    "analyzing `.mp4`/`.webm` requires host `ffmpeg` (pure-Rust analyzer supports `.gif` and `.png` directly)",
                    "Pass a `.gif` or `.png`, or install `ffmpeg` for `.mp4` sampling.",
                ));
            }
            let tmp_dir = std::env::temp_dir().join(format!(
                "zenko_ref_analyze_{}_{}",
                std::process::id(),
                Utc::now().timestamp_millis()
            ));
            let _ = std::fs::create_dir_all(&tmp_dir);
            let pattern = tmp_dir.join("f_%04d.png");
            let status = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&resolved_clone)
                .args(["-vf", "fps=2,scale=320:-2", "-frames:v", "60"])
                .arg(&pattern)
                .status()
                .map_err(|e| ZStudioError::render(format!("ffmpeg sampler failed: {e}")))?;
            if !status.success() {
                let _ = std::fs::remove_dir_all(&tmp_dir);
                return Err(ZStudioError::render("ffmpeg failed to sample reference video frames"));
            }
            let mut png_paths: Vec<PathBuf> = std::fs::read_dir(&tmp_dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
                .collect();
            png_paths.sort();
            let mut frames = Vec::with_capacity(png_paths.len());
            let mut timestamps = Vec::with_capacity(png_paths.len());
            let mut w = 320u32;
            let mut h = 180u32;
            for (idx, p) in png_paths.iter().enumerate() {
                if let Ok(b) = std::fs::read(p)
                    && let Ok((fw, fh, rgba)) = decode_png_to_rgba8(&b)
                {
                    w = fw;
                    h = fh;
                    frames.push(rgba);
                    timestamps.push((idx as f64) * 0.5);
                }
            }
            let _ = std::fs::remove_dir_all(&tmp_dir);
            if frames.is_empty() {
                return Err(ZStudioError::render("reference video yielded 0 decodable frames"));
            }
            let dur = (frames.len() as f64) * 0.5;
            Ok(analyze_reference_rgba_sequence(&frames, &timestamps, dur, w, h))
        }
        other => Err(ZStudioError::invalid_arg(
            format!("unsupported reference format `.{other}`"),
            "Supported formats: `.gif`, `.png`, `.mp4`, `.webm`, `.mov`.",
        )),
    })
    .await
    .map_err(|e| ZStudioError::render(format!("reference analyzer failed: {e}")))??;

    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "analyze_reference",
            "path": display,
            "reference": report,
        })
        .to_string(),
    ))
}

async fn handle_website_to_video(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let (html_text, source_url, default_slug) = if let Some(inline_html) =
        args.get("html").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
    {
        (
            inline_html.to_string(),
            args.get("url").and_then(Value::as_str).map(ToOwned::to_owned),
            "site-promo".to_string(),
        )
    } else if let Some(raw_url) =
        args.get("url").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
    {
        let html = fetch_public_html_capped(raw_url).await?;
        let host = url::Url::parse(raw_url)
            .ok()
            .and_then(|u| u.host_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "website".into());
        (html, Some(raw_url.to_string()), host)
    } else {
        return Err(ZStudioError::invalid_arg(
            "missing required `url` or inline `html` for `website_to_video`",
            "Pass `url: \"https://example.com\"` (and optional `screenshot_path` PNG).",
        ));
    };

    let screenshot_b64 = if let Some(sp) = args
        .get("screenshot_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, png_bytes) = read_jailed_media_bytes(ctx, sp).await?;
        Some(encode_base64_minimal(&png_bytes))
    } else {
        None
    };

    let extracted = extract_brand_from_html_or_css(&html_text, &default_slug, source_url);
    let preset = args.get("preset").and_then(Value::as_str);
    let mut plan = compile_website_to_motion_spec(&extracted, screenshot_b64, preset)?;
    if let Some(fps) = args.get("fps").and_then(Value::as_u64) {
        plan.motion.fps = Some(fps as u16);
    }

    let overrides = extract_narration_overrides(args, plan.motion.scenes.len());
    let mut scripts = plan.narration_scripts;
    scripts.resize(plan.motion.scenes.len(), None);
    for (slot, ov) in scripts.iter_mut().zip(overrides.into_iter()) {
        if ov.is_some() {
            *slot = ov;
        }
    }

    let stem = extracted.brand.id.clone();
    let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
    let encoder_mode = resolve_video_encoder_mode(args);
    let voiceover = synthesize_scene_voiceover(ctx, args, &mut plan.motion, &scripts).await;
    let (wav_for_render, srt_text) =
        prepare_audio_and_subtitles(ctx, args, &mut plan.motion, voiceover.wav_bytes.clone())
            .await?;

    if let Some(variants) = extract_variants_list(args) {
        return render_multi_aspect_variants(
            ctx,
            args,
            "website_to_video",
            &stem,
            &plan.motion,
            &variants,
            fmt,
            encoder_mode,
            wav_for_render.as_deref(),
            voiceover,
        )
        .await;
    }

    let motion = plan.motion;
    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_video(&motion, fmt, encoder_mode, wav_for_render.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("website_to_video worker failed: {e}")))??;

    finalize_video_output(
        ctx,
        args,
        "website_to_video",
        &stem,
        fmt,
        bytes,
        receipt,
        voiceover,
        srt_text,
    )
    .await
}

fn encode_base64_minimal(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

async fn handle_deck_to_video(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let transition = args
        .get("transition")
        .and_then(|v| serde_json::from_value::<SceneTransitionKind>(v.clone()).ok())
        .unwrap_or(SceneTransitionKind::Crossfade);
    let opts = DeckToVideoOptions {
        width: args.get("width").and_then(Value::as_u64).map(|v| v as u32),
        height: args.get("height").and_then(Value::as_u64).map(|v| v as u32),
        fps: args.get("fps").and_then(Value::as_u64).map(|v| v as u16),
        sec_per_slide: args
            .get("sec_per_slide")
            .and_then(Value::as_f64)
            .map(|v| v as f32),
        transition,
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        burn_notes_captions: args
            .get("burn_notes_captions")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        max_slides: args
            .get("max_slides")
            .and_then(Value::as_u64)
            .map(|v| v as usize),
    };

    let (mut plan, default_stem) = if let Some(raw_path) = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            raw_path,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("input path `{raw_path}` rejected: {e}"),
                "Provide a valid `.pptx`, `.pdf`, or `.md` path inside workspace, `hub:`, or `artifact:`.",
            )
        })?;
        let meta = tokio::fs::metadata(&resolved).await?;
        if meta.len() > MAX_DOC_FILE_BYTES {
            return Err(ZStudioError::invalid_arg(
                "input document exceeds 32 MiB cap",
                "Split or compress the document before compiling to video.",
            ));
        }
        let file_bytes = tokio::fs::read(&resolved).await?;
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let stem = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("deck-video")
            .to_string();
        let title_hint = stem.clone();
        let compiled = tokio::task::spawn_blocking(move || match ext.as_str() {
            "pptx" => compile_pptx_to_motion_spec(&file_bytes, &opts),
            "pdf" => compile_pdf_to_motion_spec(&file_bytes, Some(title_hint), &opts),
            "md" | "markdown" | "txt" => {
                let text = String::from_utf8_lossy(&file_bytes);
                compile_markdown_to_motion_spec(&text, &opts)
            }
            other => Err(ZStudioError::invalid_arg(
                format!("unsupported `deck_to_video` input extension `.{other}`"),
                "Supported inputs: `.pptx`, `.pdf`, `.md`, `.markdown`, or inline `markdown` parameter.",
            )),
        })
        .await
        .map_err(|e| ZStudioError::render(format!("deck_to_video compile worker failed: {e}")))??;
        (compiled, stem)
    } else if let Some(md) = args
        .get("markdown")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let md_owned = md.to_string();
        let compiled = tokio::task::spawn_blocking(move || {
            compile_markdown_to_motion_spec(&md_owned, &opts)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("deck_to_video markdown worker failed: {e}")))??;
        let stem = compiled
            .motion
            .title
            .clone()
            .unwrap_or_else(|| "brief-video".into());
        (compiled, stem)
    } else {
        return Err(ZStudioError::invalid_arg(
            "missing required `path` (`.pptx`/`.pdf`/`.md`) or `markdown` input for `deck_to_video`",
            "Pass `path: \"hub:zcraft/deck.pptx\"` or inline `markdown: \"# Slide 1\\n...\"`.",
        ));
    };

    // Merge optional explicit `narration` overrides over extracted speaker notes.
    let overrides = extract_narration_overrides(args, plan.motion.scenes.len());
    let mut scripts = plan.narration_scripts;
    scripts.resize(plan.motion.scenes.len(), None);
    for (slot, ov) in scripts.iter_mut().zip(overrides.into_iter()) {
        if ov.is_some() {
            *slot = ov;
        }
    }

    // Check if caller explicitly requested an animation container (gif/webp/apng/animated_svg).
    let explicit_anim = args
        .get("format")
        .and_then(Value::as_str)
        .and_then(StudioAnimFormat::from_name_or_ext)
        .or_else(|| {
            args.get("output")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
                .and_then(StudioAnimFormat::from_name_or_ext)
        });

    if let Some(anim_fmt) = explicit_anim {
        let motion = plan.motion;
        let (bytes, receipt) =
            tokio::task::spawn_blocking(move || render_studio_animation(&motion, anim_fmt))
                .await
                .map_err(|e| ZStudioError::render(format!("deck animation worker failed: {e}")))??;
        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&default_stem, anim_fmt.extension()));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

        let payload = json!({
            "success": true,
            "action": "deck_to_video",
            "output": display_out,
            "vault_path": vault_ref,
            "format": receipt.format,
            "mime_type": anim_fmt.mime_type(),
            "width": receipt.width,
            "height": receipt.height,
            "fps": receipt.fps,
            "total_frames": receipt.total_frames,
            "duration_sec": receipt.duration_sec,
            "scene_count": receipt.scene_count,
            "bytes": receipt.bytes,
        })
        .to_string();
        let mut output = ToolOutput::ok(payload);
        output.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": bytes.len(),
            "vision_attached": false,
        }));
        return Ok(output);
    }

    let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
    let encoder_mode = resolve_video_encoder_mode(args);
    let voiceover = synthesize_scene_voiceover(ctx, args, &mut plan.motion, &scripts).await;
    let (wav_for_render, srt_text) =
        prepare_audio_and_subtitles(ctx, args, &mut plan.motion, voiceover.wav_bytes.clone())
            .await?;
    let motion = plan.motion;

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_video(&motion, fmt, encoder_mode, wav_for_render.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("deck_to_video render worker failed: {e}")))??;

    finalize_video_output(
        ctx,
        args,
        "deck_to_video",
        &default_stem,
        fmt,
        bytes,
        receipt,
        voiceover,
        srt_text,
    )
    .await
}

async fn handle_create_animation(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let spec = parse_motion_spec(args)?;
    let fmt = resolve_anim_format(args, StudioAnimFormat::Webp);
    let stem = spec.title.as_deref().unwrap_or("animation").to_string();

    let (bytes, receipt) =
        tokio::task::spawn_blocking(move || render_studio_animation(&spec, fmt))
            .await
            .map_err(|e| ZStudioError::render(format!("zstudio animation worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let payload = json!({
        "success": true,
        "action": "create_animation",
        "output": display_out,
        "vault_path": vault_ref,
        "format": receipt.format,
        "mime_type": fmt.mime_type(),
        "width": receipt.width,
        "height": receipt.height,
        "fps": receipt.fps,
        "total_frames": receipt.total_frames,
        "duration_sec": receipt.duration_sec,
        "scene_count": receipt.scene_count,
        "bytes": receipt.bytes,
    })
    .to_string();

    let mut output = ToolOutput::ok(payload);
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": false,
    }));
    Ok(output)
}

async fn handle_render_storyboard(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let mut spec = parse_motion_spec(args)?;
    if let Some(brand) = load_optional_brand_kit(ctx, args).await? {
        apply_brand_kit_to_motion(&mut spec, &brand);
    }
    let cols = args.get("cols").and_then(Value::as_u64).map(|v| v as usize);
    let rows = args.get("rows").and_then(Value::as_u64).map(|v| v as usize);
    let safe_zone = args
        .get("safe_zone")
        .and_then(Value::as_str)
        .and_then(SafeZoneProfile::parse)
        .unwrap_or(SafeZoneProfile::Auto);
    let stem = format!(
        "{}-storyboard",
        spec.title.as_deref().unwrap_or("motion")
    );

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_motion_storyboard_with_safe_zone(&spec, cols, rows, safe_zone)
    })
    .await
    .map_err(|e| ZStudioError::render(format!("zstudio storyboard worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, "png"));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let payload = json!({
        "success": true,
        "action": "render_storyboard",
        "output": display_out,
        "vault_path": vault_ref,
        "format": "png",
        "mime_type": "image/png",
        "width": receipt.width,
        "height": receipt.height,
        "cols": receipt.cols,
        "rows": receipt.rows,
        "sampled_frames": receipt.sampled_frames,
        "bytes": receipt.bytes,
        "qa": receipt.qa,
    })
    .to_string();

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vision_attached = attach_preview && !bytes.is_empty() && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    let mut output = ToolOutput::ok(payload);
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": vision_attached,
    }));
    Ok(output)
}

fn resolve_anim_format(args: &Value, fallback: StudioAnimFormat) -> StudioAnimFormat {
    if let Some(fmt_str) = args.get("format").and_then(Value::as_str)
        && let Some(parsed) = StudioAnimFormat::from_name_or_ext(fmt_str)
    {
        return parsed;
    }
    if let Some(out_str) = args.get("output").and_then(Value::as_str)
        && let Some(ext) = Path::new(out_str).extension().and_then(|e| e.to_str())
        && let Some(parsed) = StudioAnimFormat::from_name_or_ext(ext)
    {
        return parsed;
    }
    fallback
}

async fn finalize_studio_artifact(
    ctx: &ToolContext,
    args: &Value,
    action_name: &str,
    default_stem: &str,
    fmt: StudioImageFormat,
    bytes: Vec<u8>,
    receipt: zenko_zstudio::StudioRenderReceipt,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(default_stem, fmt.extension()));

    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let payload = json!({
        "success": true,
        "action": action_name,
        "output": display_out,
        "vault_path": vault_ref,
        "format": receipt.format,
        "mime_type": fmt.mime_type(),
        "width": receipt.width,
        "height": receipt.height,
        "bytes": receipt.bytes,
        "theme": receipt.theme,
        "audit": receipt.audit,
    })
    .to_string();

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut output = ToolOutput::ok(payload);
    let vision_attached = attach_preview
        && matches!(fmt, StudioImageFormat::Png | StudioImageFormat::Webp)
        && !bytes.is_empty()
        && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": vision_attached,
    }));
    Ok(output)
}

fn resolve_format(args: &Value, fallback: StudioImageFormat) -> StudioImageFormat {
    if let Some(fmt_str) = args.get("format").and_then(Value::as_str)
        && let Some(parsed) = StudioImageFormat::from_name_or_ext(fmt_str)
    {
        return parsed;
    }
    if let Some(out_str) = args.get("output").and_then(Value::as_str)
        && let Some(ext) = Path::new(out_str).extension().and_then(|e| e.to_str())
        && let Some(parsed) = StudioImageFormat::from_name_or_ext(ext)
    {
        return parsed;
    }
    fallback
}

fn default_vault_output(stem_hint: &str, ext: &str) -> String {
    let mut slug = String::with_capacity(48);
    let mut prev_dash = false;
    for ch in stem_hint.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let clean = slug.trim_matches('-');
    let final_stem = if clean.is_empty() { "studio" } else { clean };
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    format!("hub:{HUB_SUBDIR_ZSTUDIO}/{final_stem}_{ts}.{ext}")
}

fn resolve_output_path(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZStudioError> {
    resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, raw, false).map_err(|e: ZenkoError| {
        ZStudioError::invalid_arg(
            format!("output path `{raw}` rejected: {e}"),
            "Use a relative workspace path or `hub:zstudio/<filename>`.",
        )
    })
}

async fn write_output_with_vault(
    ctx: &ToolContext,
    args: &Value,
    out_path: &Path,
    bytes: &[u8],
) -> std::result::Result<Option<String>, ZStudioError> {
    if let Some(parent) = out_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let is_symlink = tokio::fs::symlink_metadata(out_path)
        .await
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_symlink {
        return Err(ZStudioError::invalid_arg(
            "refusing to overwrite symlink output path",
            "Write to a regular file path inside workspace or hub:zstudio/.",
        ));
    }
    tokio::fs::write(out_path, bytes).await?;

    let save_to_vault = args
        .get("save_to_vault")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vault_dir = ctx.hub_dir.join(HUB_SUBDIR_ZSTUDIO);
    let file_name = out_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("studio.png");

    if out_path.starts_with(&vault_dir) {
        let rel = out_path
            .strip_prefix(&vault_dir)
            .unwrap_or_else(|_| Path::new(file_name));
        return Ok(Some(format!("hub:{HUB_SUBDIR_ZSTUDIO}/{}", rel.display())));
    }
    if !save_to_vault {
        return Ok(None);
    }

    let safe_name: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_name.is_empty() || safe_name == "." || safe_name == ".." {
        return Ok(None);
    }
    if tokio::fs::create_dir_all(&vault_dir).await.is_ok()
        && let Ok(hub_canon) = std::fs::canonicalize(&ctx.hub_dir)
        && let Ok(vault_canon) = std::fs::canonicalize(&vault_dir)
        && vault_canon.starts_with(&hub_canon)
    {
        let vault_target = vault_canon.join(&safe_name);
        let target_is_symlink = tokio::fs::symlink_metadata(&vault_target)
            .await
            .is_ok_and(|m| m.file_type().is_symlink());
        if !target_is_symlink && tokio::fs::write(&vault_target, bytes).await.is_ok() {
            return Ok(Some(format!("hub:{HUB_SUBDIR_ZSTUDIO}/{safe_name}")));
        }
    }
    Ok(None)
}
