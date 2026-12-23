//! Deferred `zstudio` Tool — 100% Pure-Rust Browserless Visual Media Engine (Phase 1).
//!
//! Capabilities (zero Chromium, zero Node.js, zero Python, zero external runtimes):
//! - `list_templates`: Discover all 8 declarative 60/30/10 ZStudio card/code/dashboard templates
//! - `list_presets`: List named canvas dimension presets (`og_card`, `hd_1080p`, `square`, `diagram`, etc.) & themes
//! - `render_template`: Compile & render any ZStudio template directly to `.png`, `.webp`, or `.svg`
//! - `create_diagram`: Deterministic pure-Rust Sugiyama layered graph & multi-diagram engine (`flowchart`, `architecture`, `sequence`, `state`, `erd`, `mindmap`) -> `.svg`, `.png`, or `.webp`
//! - `create_svg`: Compile a typed Scene Graph IR into crisp standalone SVG 1.1/2.0
//! - `create_image`: Direct SIMD `vello_cpu` + `rustybuzz` OpenType rasterization -> `.png` or `.webp`

use crate::jail::{format_display_rel_path, resolve_workspace_or_hub_path};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    HUB_SUBDIR_ZSTUDIO, Result, RiskLevel, TOOL_ZSTUDIO, Tool, ToolConcurrency, ToolContext,
    ToolExposure, ToolOutput, ToolSet, ToolSpec, ZCRAFT_VISION_MAX_IMAGE_BYTES, ZSTUDIO_ACTIONS,
    ZStudioAction, ZenkoError, is_zstudio_args_mutating,
};
use zenko_zcraft::constants::DOCUMENT_THEMES;
use zenko_zstudio::{
    CANVAS_PRESETS, DIAGRAM_KIND_NAMES, DiagramSpec, STUDIO_ANIM_FORMATS, STUDIO_IMAGE_FORMATS,
    STUDIO_TEMPLATES, StudioAnimFormat, StudioCanvasSpec, StudioImageFormat, StudioMotionSpec,
    ZStudioError, list_studio_templates, render_motion_storyboard, render_studio_animation,
    render_studio_diagram, render_studio_scene, render_studio_template,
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
        ToolSpec {
            name: TOOL_ZSTUDIO.into(),
            description: "100% pure-Rust browserless visual media & motion graphics studio (ZStudio): generate crisp SVG, PNG, and WebP graphics, syntax-highlighted code/terminal cards, KPI dashboards, social OG cards, Sugiyama diagrams, multi-scene animations (GIF, APNG, Animated WebP, Animated SVG), and 3x3 Storyboard QA contact sheets.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ZSTUDIO_ACTIONS,
                        "description": "Studio action: `list_templates`, `list_presets`, `render_template`, `create_diagram`, `create_svg`, `create_image`, `render_storyboard`, or `create_animation`."
                    },
                    "output": {
                        "type": "string",
                        "description": "Optional output path (defaults to `hub:zstudio/<slug>_<timestamp>.<ext>`). Extension infers format (`svg`, `png`, `webp`, `gif`)."
                    },
                    "format": {
                        "type": "string",
                        "enum": ["svg", "png", "webp", "gif", "apng", "animated_svg"],
                        "description": "Explicit output format (`svg`, `png`, `webp` for stills; `gif`, `apng`, `webp`, `animated_svg` for animations)."
                    },
                    "fps": { "type": "integer", "description": "Animation frames per second (1..=60, default 24)." },
                    "scenes": {
                        "type": "array",
                        "items": { "type": "object" },
                        "description": "Ordered motion scenes for `create_animation` / `render_storyboard` (`duration_sec`, `template`, `data`, `diagram`, `root`, `layers`, `entrance`, `transition_in`, `transition_sec`, `tracks`, `captions`)."
                    },
                    "cols": { "type": "integer", "description": "Storyboard contact sheet columns (1..=5, default 3)." },
                    "rows": { "type": "integer", "description": "Storyboard contact sheet rows (1..=5, default 3)." },
                    "template": {
                        "type": "string",
                        "enum": templates,
                        "description": "Named 60/30/10 template for `render_template` (or optional shortcut on `create_image`/`create_svg`)."
                    },
                    "data": {
                        "type": "object",
                        "description": "Structured template payload (e.g. `title`, `subtitle`, `code`, `filename`, `metrics`, `commands`, `highlights`)."
                    },
                    "preset": {
                        "type": "string",
                        "enum": presets,
                        "description": "Named canvas dimension preset (`og_card`, `hd_1080p`, `hd_720p`, `square`, `portrait_reel`, `diagram`, etc.)."
                    },
                    "theme": {
                        "type": "string",
                        "enum": themes,
                        "description": "Shared Zenko 60/30/10 theme ID (defaults to `obsidian_vermilion`)."
                    },
                    "width": { "type": "integer", "description": "Explicit pixel width (32..=4096)." },
                    "height": { "type": "integer", "description": "Explicit pixel height (32..=4096)." },
                    "title": { "type": "string", "description": "Canvas or diagram title." },
                    "subtitle": { "type": "string", "description": "Optional diagram subtitle." },
                    "background": { "type": "object", "description": "Background spec (`kind`: `solid|linear_gradient|radial_gradient|dot_grid|line_grid`)." },
                    "padding": { "type": "number", "description": "Outer canvas padding in pixels." },
                    "root": { "type": "object", "description": "Root `SceneNode` tree (`kind`: `row|column|grid|stack|card|spacer|text|badge|stat_tile|progress_bar|code_block|terminal|rect|circle|ellipse|line|path|chart|qr_code|svg_embed|image`)." },
                    "layers": { "type": "array", "items": { "type": "object" }, "description": "Optional absolute/overlay `SceneNode` layers." },
                    "kind": {
                        "type": "string",
                        "enum": DIAGRAM_KIND_NAMES,
                        "description": "Diagram kind for `create_diagram`."
                    },
                    "direction": {
                        "type": "string",
                        "enum": ["top_down", "left_right", "bottom_up", "right_left"],
                        "description": "Sugiyama graph ranking direction for `create_diagram`."
                    },
                    "nodes": { "type": "array", "items": { "type": "object" }, "description": "Diagram nodes (`id`, `label`, `subtitle`, `shape`, `accent`, `fields`)." },
                    "edges": { "type": "array", "items": { "type": "object" }, "description": "Diagram edges (`from`, `to`, `label`, `dashed`, `accent`, `bidirectional`)." },
                    "groups": { "type": "array", "items": { "type": "object" }, "description": "Optional architecture clusters (`id`, `label`, `nodes`)." },
                    "actors": { "type": "array", "items": { "type": "string" }, "description": "Sequence diagram actors." },
                    "messages": { "type": "array", "items": { "type": "object" }, "description": "Sequence diagram messages (`from`, `to`, `label`, `dashed`, `accent`)." },
                    "query": { "type": "string", "description": "Optional filter string for `list_templates`." },
                    "save_to_vault": { "type": "boolean", "description": "Mirror a copy to `hub:zstudio/` (default true)." },
                    "attach_preview": { "type": "boolean", "description": "Attach PNG/WebP output to tool response for multimodal visual verification (default true when <= 3 MiB)." }
                },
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
            ZStudioAction::RenderTemplate => handle_render_template(ctx, &args).await,
            ZStudioAction::CreateDiagram => handle_create_diagram(ctx, &args).await,
            ZStudioAction::CreateSvg => handle_create_scene(ctx, &args, StudioImageFormat::Svg).await,
            ZStudioAction::CreateImage => {
                let fmt = resolve_format(&args, StudioImageFormat::Png);
                handle_create_scene(ctx, &args, fmt).await
            }
            ZStudioAction::CreateAnimation => handle_create_animation(ctx, &args).await,
            ZStudioAction::RenderStoryboard => handle_render_storyboard(ctx, &args).await,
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
        obj.remove("action");
        obj.remove("output");
        obj.remove("format");
        obj.remove("save_to_vault");
        obj.remove("attach_preview");
        obj.remove("cols");
        obj.remove("rows");
    }
    serde_json::from_value(motion_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid motion specification: {e}"),
            "Provide `scenes: [{ duration_sec, template, data, entrance, transition_in, tracks, captions }]`.",
        )
    })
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
    let spec = parse_motion_spec(args)?;
    let cols = args.get("cols").and_then(Value::as_u64).map(|v| v as usize);
    let rows = args.get("rows").and_then(Value::as_u64).map(|v| v as usize);
    let stem = format!(
        "{}-storyboard",
        spec.title.as_deref().unwrap_or("motion")
    );

    let (bytes, receipt) =
        tokio::task::spawn_blocking(move || render_motion_storyboard(&spec, cols, rows))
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
