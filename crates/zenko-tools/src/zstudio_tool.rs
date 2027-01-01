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
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    BrowserDisplayMode, BrowserEmulateSpec, HUB_SUBDIR_ZSTUDIO, Result, RiskLevel, TOOL_ZSTUDIO,
    Tool, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec,
    VOICE_KOKORO_DEFAULT_MODEL_ID, VOICE_KOKORO_DEFAULT_VOICE, VOICE_MOONSHINE_DEFAULT_MODEL_ID,
    VOICE_WHISPER_DEFAULT_MODEL_ID, ZCRAFT_VISION_MAX_IMAGE_BYTES, ZSTUDIO_ACTIONS, ZStudioAction,
    ZenkoError, is_zstudio_args_mutating,
};
use zenko_providers::{
    is_local_voice_model_installed, strip_markdown_for_speech, synthesize_native_tts,
    transcribe_native_stt,
};
use zenko_zcraft::constants::{
    DEFAULT_DECK_THEME_ID, DOCUMENT_THEMES, MAX_DOC_FILE_BYTES, resolve_theme,
};
use zenko_zstudio::{
    AudioAutomationCurve, AudioEnvelopeCurve, AudioFadeCurve, AudioFxOp, AudioMixBus, AudioMixClip,
    AudioMixSpec, AudioMixTrack, AudioTrackRole, Axis3D, BLEND_MODE_NAMES, BROADCAST_SAMPLE_RATE,
    BlendMode, BrandKitSpec, CANVAS_PRESETS, CaptionStyle, CinemaFxOp, CompiledDsl3D,
    DEFAULT_MIN_SHOT_SEC, DEFAULT_SCENE_CUT_THRESHOLD, DEFAULT_SPOT_WELD_EPS,
    DEFAULT_STUDIO_AUDIO_RATE, DIAGRAM_KIND_NAMES, DeckToVideoOptions, DiagramSpec,
    Export3DFormat, ExportPackPreset, HtmlCompileOptions, HtmlRenderEngineMode, ImageStackMode,
    ImageTraceOptions, LinearImageF32, MATERIAL_PRESET_NAMES, MAX_3D_FUSED_OUTPUTS, MAX_ANIM_DIM,
    MAX_ANIM_FRAMES, MAX_CANVAS_DIM, MIN_CANVAS_DIM, MaskSpec, Material3D, MaterialGraphSpec,
    MeshBakeConfig, MeshBakeMapKind, MulticamAngle, MulticamSwitch, NleAdjustmentClip, NleClip,
    NleColorGrade, NleEditOp, NleEditSpec, NleOverlay, NleVideoTrack, Object3D, PHOTO_LUT_PRESETS,
    PanoramaLayout, PhotoDocumentSpec, PhotoLayerNode, PhotoOp, Primitive3D, ProjectPatchOp,
    ProxyPolicy, SFX_KINDS, SHOWCASE_PRIMITIVES, SOUNDTRACK_KINDS, STUDIO_ANIM_FORMATS,
    STUDIO_IMAGE_FORMATS, STUDIO_RECIPES, STUDIO_TEMPLATES, STUDIO_VIDEO_FORMATS,
    SafeZoneProfile, Scene3DSessionStore, Scene3DSpec, Scene3DTxOp, SceneTransitionKind, SfxEvent,
    SfxKind, SoundtrackKind, StudioAnimFormat, StudioCanvasSpec, StudioImageFormat,
    StudioMotionSpec, StudioPhotoSpec, StudioProjectFile, StudioProjectPayload, StudioVideoFormat,
    SvgOptimizeOptions, Texture2D, TextureLayer3D, TextureLayerKind, TextureStackSpec,
    VideoEncoderMode, ZStudioError, align_transcript_to_forced_words, analyze_part_features,
    analyze_reference_gif_bytes, analyze_reference_rgba_sequence, analyze_wav_audio,
    apply_brand_kit_to_motion, apply_nle_edit_ops, apply_photo_pipeline_f32,
    apply_project_patches, audit_3d_print_dfm, bake_mesh_maps, bake_ops_to_cube_lut,
    compare_png_renders, compile_html_to_canvas, compile_html_to_motion,
    compile_markdown_to_motion_spec, compile_material_preset, compile_multicam_to_nle_clips,
    compile_pdf_to_motion_spec, compile_pptx_to_motion_spec, compile_studio_recipe,
    compile_studio_template, compile_website_to_motion_spec, compile_zstudio_dsl,
    compose_pixmaps_contact_sheet_grid_png, compose_pixmaps_contact_sheet_png,
    compose_texture_stack, compute_part_clearance, concat_scene_wav_tracks, cook_material_graph,
    decode_image_linear_f32, decode_image_rgba, decode_png_to_rgba8, decode_wav_mono_f32,
    decode_wav_stereo_f32, detect_browser_required_features, detect_faces_linear,
    detect_scene_cuts_file, displace_mesh_by_height_map, encode_hdr_rgbe, encode_jpeg_baseline,
    encode_mono_f32_to_wav, encode_pixmaps_to_animated_webp, encode_pixmaps_to_apng,
    encode_pixmaps_to_gif, encode_pixmaps_to_video, encode_rgba8_to_webp, encode_tiff_linear,
    export_animated_scene3d_to_glb, export_motion_to_otio_json, export_nle_to_edl,
    export_nle_to_fcpxml, export_nle_to_otio_json, export_scene3d_to_3mf,
    export_scene3d_to_blueprint_svg, export_scene3d_to_glb, export_scene3d_to_obj,
    export_scene3d_to_step, export_scene3d_to_stl, extract_brand_from_html_or_css,
    extract_color_match_stats, extract_pbr_from_photo, ffmpeg_is_available, flatten_scene3d_public,
    html_has_scene_blocks, import_edl_to_nle_spec, import_fcpxml_to_nle_spec, import_glb_bytes,
    import_obj_str, import_otio_to_nle_spec, import_stl_bytes, inspect_project, lint_assembly, list_studio_recipes,
    list_studio_templates, mix_voice_bgm_and_sfx, optimize_svg, pack_material_export_files,
    parse_srt, parse_vtt, probe_media_metadata, reflow_motion_spec_for_preset, render_audio_mix,
    render_motion_storyboard_with_safe_zone, render_nle_edit, render_photo_document,
    render_scene3d_to_pixmap, render_scene3d_to_png, render_scene3d_to_rgba8, render_scopes_rgba,
    render_snapshot_frames, render_studio_animation, render_studio_diagram, render_studio_scene,
    render_studio_template, render_studio_video, resolve_canvas_preset,
    resolve_showcase_primitive, rgba8_to_premul_pixmap,
    sanitize_slug, section_slice_mesh, serialize_srt, split_text_to_caption_cues,
    sync_audio_gcc_phat, synthesize_sfx_pcm, synthesize_soundtrack_wav, trace_image_to_svg,
    wav_duration_sec,
    words_to_caption_cues, wrap_html_for_browser_capture,
};

pub struct ZStudioTool {
    browser: Option<Arc<zenko_browser::BrowserManager>>,
    scenes_3d: Arc<Scene3DSessionStore>,
}

impl ZStudioTool {
    pub fn new() -> Self {
        Self {
            browser: None,
            scenes_3d: Arc::new(Scene3DSessionStore::new()),
        }
    }

    pub fn with_browser(mut self, browser: Arc<zenko_browser::BrowserManager>) -> Self {
        self.browser = Some(browser);
        self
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
        let mut presets: Vec<&str> = CANVAS_PRESETS.iter().map(|p| p.id).collect();
        for mat_preset in MATERIAL_PRESET_NAMES {
            if !presets.contains(mat_preset) {
                presets.push(*mat_preset);
            }
        }
        let templates: Vec<&str> = STUDIO_TEMPLATES.iter().map(|t| t.id).collect();
        let themes: Vec<&str> = DOCUMENT_THEMES.iter().map(|t| t.id).collect();
        let showcase_primitives: Vec<&str> = SHOWCASE_PRIMITIVES.iter().map(|p| p.0).collect();
        let pack_presets: Vec<&str> = ExportPackPreset::ALL.iter().map(|p| p.1).collect();
        let props: serde_json::Map<String, Value> = [
            ("action", json!({ "type": "string", "enum": ZSTUDIO_ACTIONS, "description": "Studio action: `list_templates`, `list_presets`, `list_recipes`, `render_template`, `render_recipe`, `render_html`, `create_diagram`, `create_svg`, `create_image`, `create_3d`, `create_material`, `bake_mesh`, `texture_3d`, `edit_image`, `patch_project`, `render_storyboard`, `snapshot_frames`, `compare_renders`, `create_animation`, `create_video`, `edit_video`, `deck_to_video`, `website_to_video`, `brand_kit`, `synthesize_voice`, `analyze_audio`, `mix_audio`, `probe_media`, or `analyze_reference`." })),
            ("texture_stack", json!({ "type": "object", "description": "Multi-layer 3D PBR texture stack (`name`, `size`, `height_to_normal_strength`, `layers`: [{`kind`: `fill|procedural|material_graph|decal|paint_strokes|group|anchor`, `projection`, `blend_mode`, `height_blend`, `height_mask`, `masks`: [`edge_wear|cavity_dirt|top_down|dripping_rust|uv_border_distance|material_id_mask|thickness_mask|anchor_micro_detail|grunge_noise|levels`]}]) for `texture_3d`." })),
            ("export_glb", json!({ "type": "boolean", "description": "Also export a fully textured `.glb` with embedded PBR PNG textures in `texture_3d` (default `true`)." })),
            ("mesh_path", json!({ "type": "string", "description": "Workspace or `hub:` `.glb`/`.obj`/`.stl` low-poly mesh path for `bake_mesh`." })),
            ("high_poly_path", json!({ "type": "string", "description": "Optional workspace or `hub:` high-poly `.glb`/`.obj`/`.stl` mesh path for High->Low cage baking in `bake_mesh`." })),
            ("high_poly_script", json!({ "type": "string", "description": "Optional `ZStudio-Pipe` DSL script generating an inline high-poly target mesh for `bake_mesh`." })),
            ("primitive", json!({ "type": "string", "enum": showcase_primitives, "description": "Built-in studio showcase primitive shorthand for `bake_mesh` when no `mesh_path` or `script` is given." })),
            ("bake_maps", json!({ "type": "array", "items": { "type": "string", "enum": ["normal", "world_normal", "ao", "bent_normal", "curvature", "thickness", "position", "height", "id"] }, "description": "Mesh maps to bake in `bake_mesh` (default `[\"normal\", \"ao\", \"curvature\", \"position\"]`)." })),
            ("bake_size", json!({ "type": "integer", "description": "Baked map resolution (`32..=2048`, default `512`) for `bake_mesh`." })),
            ("ao_samples", json!({ "type": "integer", "description": "Hemisphere QMC ray count (`4..=64`, default `24`) for AO & BentNormal in `bake_mesh`." })),
            ("cage_distance", json!({ "type": "number", "description": "Optional High->Low cage raycast offset (`0` = auto `3%` of mesh diagonal) for `bake_mesh`." })),
            ("padding_px", json!({ "type": "integer", "description": "8-neighbor UV seam dilation radius in texels (default `16`, `0` = full canvas) for `bake_mesh`." })),
            ("pull_push", json!({ "type": "boolean", "description": "Apply Kraus-Ertl MIP pull-push infinite gutter padding after 3D across-seam dilation (default `true`)." })),
            ("directx_y", json!({ "type": "boolean", "description": "Invert tangent normal Y channel for DirectX/Unreal (`false` = OpenGL Y+)." })),
            ("displace_height_path", json!({ "type": "string", "description": "Optional workspace or `hub:` height-map PNG to apply 0.1 mm CSR spot-welded geometric displacement and export a displaced `.glb` in `bake_mesh`." })),
            ("displace_strength", json!({ "type": "number", "description": "Geometric displacement amplitude along welded outward normals (default `0.08`) for `bake_mesh`." })),
            ("material_preset", json!({ "type": "string", "enum": MATERIAL_PRESET_NAMES, "description": "Built-in procedural PBR material preset slug for `create_material` or `create_3d` (`brushed_steel`, `worn_painted_metal`, `oxidized_copper`, `brushed_gold`, `carbon_fiber`, `anodized_aluminum`, `oak_wood`, `brick_mortar`, `weathered_concrete`, `mossy_cobblestone`, `pebbled_leather`, `woven_fabric`, `ceramic_tile`, `hammered_iron`)." })),
            ("material_graph", json!({ "type": "object", "description": "Declarative procedural PBR node DAG (`name`, `size`, `seed`, `nodes`: [{`id`, `op`, ...}], `outputs`: {`base_color`, `roughness`, `metallic`, `height`, `normal`, `ao`, `emissive`, `opacity`}) for `create_material`." })),
            ("photo_path", json!({ "type": "string", "description": "Optional workspace or `hub:` photograph path for `create_material` Photo-to-PBR extraction (auto delighting, seamless tiling, height/normal/roughness/AO derivation)." })),
            ("pack_preset", json!({ "type": "string", "enum": pack_presets, "description": "Target engine texture channel-packing preset for `create_material` (default `gltf_orm`; `material_x139` also emits MaterialX 1.39 OpenPBR `.mtlx`)." })),
            ("material_size", json!({ "type": "integer", "description": "Output map resolution (`32..=2048`, default `512`) for `create_material`." })),
            ("material_seed", json!({ "type": "integer", "description": "Deterministic PRNG seed for `create_material` procedural noise/scatter graphs (default `42`)." })),
            ("bit_depth_16", json!({ "type": "boolean", "description": "Encode linear data maps (height/normal/ORM) as true 16-bit PNGs in `create_material` (default `false`, 8-bit Bayer-dithered)." })),
            ("delight_strength", json!({ "type": "number", "description": "De-lighting strength (`0.0..=1.0`, default `0.65`) for `create_material` Photo-to-PBR extraction." })),
            ("make_seamless", json!({ "type": "boolean", "description": "Make `photo_path` seamlessly tileable via half-offset cosine crossfade in `create_material` (default `true`)." })),
            ("normal_strength", json!({ "type": "number", "description": "Height-to-normal Scharr intensity (`0.5..=16.0`, default `4.5`) for `create_material` Photo-to-PBR." })),
            ("render_preview", json!({ "type": "boolean", "description": "Render and attach a studio 3D PBR preview sphere of the cooked material in `create_material` (default `true`)." })),
            ("scene_3d", json!({ "type": "object", "description": "Pure-Rust multi-core tiled 3D PBR + SAH-BVH hybrid raytracing engine spec for `create_3d` (`objects`, `camera` [incl. `spline` Catmull-Rom flythrough], `view`: `iso|front|back|left|right|top|quad|custom`, `shading`: `pbr|path_trace|cel_toon|clay|normal|wireframe`, `environment`: `{preset: studio|daylight|sunset|overcast|night_neon|clean_white|void, intensity, rotation_deg, rotation_xyz_deg, sun_elevation_deg, visible_background, background_blurriness, background_intensity}`, `fog`, `lights` [incl. analytical LTC `rect_area`, `directional`, `point`, `spot`, `hemisphere`, `ambient`], `ground_grid`, `shadow_catcher_ground`, `transparent_bg`, `post`: `{ssaa, shadows, pcss_shadows, raytraced_shadows, raytraced_reflections, raytraced_ao, path_trace_spp, denoise, ssao, bloom_strength, outline_width, tone_mapping: aces_filmic|agx|pbr_neutral|reinhard|linear, chromatic_aberration, film_grain, fxaa, color_grade, dof}`). Physical materials support Fdez-Agüera multi-scattering GGX, `metallic`, `roughness`, `clearcoat`+`clearcoat_roughness`, `anisotropy`, `dispersion`, `specular_intensity`/`specular_color`, `transmission`/`ior`/`thickness`/`attenuation_color`, `sheen`, `iridescence`, `subsurface`, `alpha_cutoff`, `shadow_catcher`, `unlit`, `bump_strength`, `triplanar`, and procedural `fbm_noise`/`voronoi`/`brick`/`fabric`." })),
            ("objects", json!({ "type": "array", "items": { "type": "object" }, "description": "Top-level 3D `Object3D` array shorthand for `create_3d` (`geometry` [incl. `parametric_surface`/`surface_uv`, `sdf_tree`, `boolean_csg`, `import_mesh`, `loft`, `sweep`, `nurbs`, `mesh_ops`], `material` [incl. `paint_uv` declarative UV texture painter], `position`, `pivot`, `rotation_deg`, `scale`, `spin_deg_per_sec`, `bob_amp`, `sway_deg`, `keyframes`, `loop_mode`, `skeleton`, `morph_targets`, `pattern_linear`, `pattern_radial`, `children`)." })),
            ("script", json!({ "type": "string", "description": "Compact `ZStudio-Pipe` parametric 3D DSL for `create_3d` (5x-15x fewer tokens than JSON! Supports `def` macros, `[expr for i in range(n)]`, organic `surface_uv(x,y,z)` & `surface_fn(\"macro\")`, declarative `paint_uv`/`paint_iris`/`paint_stripes`/`paint_chevron`/`paint_ellipse`/`paint_fur`/`paint_stroke`, `loft`/`sweep`/`nurbs`/`thread`, `mirror(\"x\")`, relational `on(base)`/`align(axis,min|center|max,val)`, BVH4 exact CSG `union`/`cut`/`intersect`, CAD ops `bevel`/`shell`/`solidify`/`subsurf`/`extrude_faces`/`inset`/`deform`/`decimate`/`simplify`/`unwrap_uv`, `mat(...)`, `pivot`/`sway`/`kf`/`anim_part`/`part_group`/`kf_group`/`kf_part`/`ik_rig`, `env(...)`, `camera(...)`)." })),
            ("scene_id", json!({ "type": "string", "description": "Optional persistent CoW transactional 3D scene ID for stateful incremental `create_3d` editing (`tx: eval|observe|checkpoint|rollback|undo|reset|inspect`)." })),
            ("tx", json!({ "type": "string", "enum": ["eval", "observe", "checkpoint", "rollback", "undo", "reset", "inspect"], "description": "Transactional CoW 3D scene verb (`eval` merges script/objects, `observe` returns delta-first invariants+contact lint, `checkpoint`/`rollback`/`undo`/`reset` manage O(1) snapshots, `inspect` returns wall-thickness `features`, pairwise `clearance`, plane `section`, and optional 9-check 3D-print `dfm`)." })),
            ("checkpoint", json!({ "type": "string", "description": "Named CoW 3D checkpoint key for `tx: checkpoint|rollback`." })),
            ("strict", json!({ "type": "boolean", "description": "When true on `create_3d` transactional eval, automatically rolls back if any part violates watertight/manifold/outward-winding `MeshInvariants`." })),
            ("delete_parts", json!({ "type": "array", "items": { "type": "string" }, "description": "Optional part names to delete from a persistent `scene_id` 3D scene." })),
            ("out", json!({ "type": "array", "items": { "type": "string" }, "description": "Fused 1-turn multi-output array for `create_3d` (e.g. `[\"hub:zstudio/quad.png\", \"hub:zstudio/model.glb\", \"hub:zstudio/part.3mf\", \"hub:zstudio/part.step\", \"hub:zstudio/drawing.svg\"]`): builds the scene once and exports all requested formats in one call while auto-attaching the preview image." })),
            ("unit_scale_mm", json!({ "type": "number", "description": "Millimeters per 3D world unit for `.3mf`, `.step`, and 3D-print DFM checks (default `10.0`)." })),
            ("dfm", json!({ "type": "boolean", "description": "Run 9-check FDM 3D-printing DFM audit (`printable`, `dimensions_mm`, `overhang_percent`, `min_wall_mm`, `warnings`) on `create_3d` `tx: inspect` or mesh exports (auto-enabled on `.3mf`)." })),
            ("target", json!({ "type": "string", "description": "Part name for `create_3d` `tx: inspect` (returns `MeshInvariants`, symmetry, wall thickness, optional `clearance` vs `other`, and optional `section` slice)." })),
            ("other", json!({ "type": "string", "description": "Second part name for exact BVH pairwise `clearance` in `create_3d` `tx: inspect`." })),
            ("section_axis", json!({ "type": "string", "enum": ["x", "y", "z"], "description": "Cross-section plane axis (`x`, `y`, or `z`) for `create_3d` `tx: inspect`." })),
            ("section_at", json!({ "type": "number", "description": "Coordinate along `section_axis` for `create_3d` `tx: inspect` cross-section slicing." })),
            ("part_animations", json!({ "type": "array", "items": { "type": "object" }, "description": "Named 3D part/node animation tracks for `create_3d` (animates imported `.glb` sub-meshes or named parts with `target` [supports `|` alternation e.g. `\"Head|Ear|Eye\"`], `match_mode`: `contains|exact|prefix|suffix|glob`, `pivot`, `position`, `rotation_deg`, `sway_deg`, `sway_freq`, `bob_amp`, `spin_deg_per_sec`, `keyframes`, `loop_mode`; auto-exported to glTF `animations[]` and MP4/WebM/GIF)." })),
            ("part_groups", json!({ "type": "array", "items": { "type": "object" }, "description": "Hierarchical 3D rig pivot groups (`PartGroup3D`) for `create_3d`: groups multiple named parts/imported `.glb` sub-meshes (`members`, `match_mode`: `contains|exact|prefix|suffix|glob` with `|` alternation) under an optional `parent` group with explicit or auto-centroid `pivot`, keyframes/sway/bob/spin, and exports true nested glTF 2.0 parent-child Empty pivot nodes (`nodes[].children`) + `animations[]`!" })),
            ("skeletons", json!({ "type": "array", "items": { "type": "object" }, "description": "Hierarchical 3D `Skeleton3D` rigs (`name`, `bones`, `ik_chains` FABRIK IK) bound to procedural objects (`Object3D.skeleton`) OR imported `.glb`s (`import_skeleton`), performing automatic 4-bone Linear Blend Skinning and exporting glTF 2.0 `skins[]` + `JOINTS_0`/`WEIGHTS_0` + joint `animations[]`." })),
            ("import_skeleton", json!({ "type": "string", "description": "Optional `Skeleton3D.name` bound onto `import_mesh_path` so imported `.glb` meshes receive automatic 4-bone Linear Blend Skinning, FABRIK IK, and glTF `skins[]` export." })),
            ("environment", json!({ "type": "object", "description": "Procedural HDRI / PMREM sky & studio lighting for `create_3d` (`preset`: `studio|daylight|sunset|overcast|night_neon|clean_white|void`, `intensity`, `rotation_deg`, `sun_elevation_deg`, `sun_azimuth_deg`, `turbidity`, `visible_background`)." })),
            ("fog", json!({ "type": "object", "description": "Atmospheric distance/height fog for `create_3d` (`density`, `start`, `height_falloff`, `base_height`, `color`)." })),
            ("import_mesh_path", json!({ "type": "string", "description": "Optional local workspace or `hub:` `.glb`, `.obj`, or `.stl` file path imported directly as an `Object3D` in `create_3d` (preserves sub-parts & embedded PBR textures, returns full per-part `stats.parts` bounds/centers, and animates natively via `part_groups`, `part_animations`, or `import_skeleton`)." })),
            ("hdr_path", json!({ "type": "string", "description": "Optional local workspace or `hub:` Radiance `.hdr` (RGBE) equirectangular HDRI file baked into Zenko's 64x64 GGX PMREM cubemap for `create_3d`." })),
            ("camera", json!({ "type": "object", "description": "2D virtual camera (`pan_x`, `pan_y`, `zoom`, `rotation_deg`, `shake_amp`, `shake_freq`) for scenes/videos, or 3D camera (`projection`, `fov_deg`, `position`, `target`, `orbit_yaw_deg`, `orbit_pitch_deg`, `dolly`, `turntable_deg_per_sec`, `spline`) for `create_3d`." })),
            ("view", json!({ "type": "string", "enum": ["iso", "front", "back", "left", "right", "top", "quad", "custom"], "description": "Camera view preset for `create_3d` (`quad` renders a Sculta-style 4-view studio contact sheet)." })),
            ("shading", json!({ "type": "string", "enum": ["pbr", "path_trace", "cel_toon", "clay", "normal", "wireframe"], "description": "Shading pipeline for `create_3d` (`pbr` tiled Cook-Torrance GGX + PMREM IBL + optional hybrid BVH rays, `path_trace` 2-bounce Monte Carlo GI + À-trous denoiser, `cel_toon` cartoon+ink outlines, `clay`, `normal`, `wireframe`)." })),
            ("export_mesh_path", json!({ "type": "string", "description": "Optional sibling `.glb`, `.obj`, `.stl`, `.3mf`, `.step`, or blueprint `.svg` 3D export path written alongside a `create_3d` render." })),
            ("time_sec", json!({ "type": "number", "description": "Optional evaluation timestamp in seconds for `create_3d` still renders." })),
            ("text", json!({ "type": "string", "description": "Spoken script text for standalone `synthesize_voice` (produces `.wav` + `.srt` + per-frame lip-sync `mouth_open_per_frame` without creating any dummy video)." })),
            ("model_id", json!({ "type": "string", "description": "Optional local TTS model ID for `synthesize_voice` (defaults to installed Kokoro TTS model)." })),
            ("ops", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered non-destructive 32-bit float linear photo darkroom, zero-ML CV, warp & Cinema VFX ops for `edit_image` (also accepts `document` multi-layer graph with Groups/Masks/Blend-If/2D-EDT Layer Styles, `detect_faces: true`, and `.dng` Bayer RAW input): `liquify`, `puppet_warp`, `perspective_warp`, `relight_3d`, `blur_gallery` [tilt_shift|iris_blur|spin_blur|field_blur], `shadows_highlights` [Bilateral Grid], `retouch` [dodge|burn|sponge_saturate|sponge_desaturate], `smart_cutout`/`remove_background`, `color_to_alpha`, `content_aware_fill`, `poisson_clone`, `seam_carve`/`content_aware_scale`, `focus_stack`, `image_stack`, `panorama_stitch`, `auto_scan_crop`, `tone_recovery`, `hsl_mixer`, `color_wheels`, `clarity_dehaze`, `denoise`, `inpaint`, `lens_correct`, `straighten`, `resize_lanczos`, `smart_sharpen`, `pro_vignette`, `crystal_grain`, `masked_adjust` [shapes: linear_gradient|radial_gradient|luminance_range|color_range|rect|polygon|subject|sky|focus_area|grabcut|faces], `hdr_fuse`, `glow_halation`, `chromatic_aberration`, `digital_glitch`, `turbulent_displace`, `directional_blur`, `radial_zoom_blur`, `ultra_key`, `logo_cutout`, `auto_color_match`, `hsl_secondary`, `light_wrap`, `bt2390_hdr_tone_map`, `resize`, `crop`, `trim`, `rotate`, `flip`, `adjust`, `curves`, `levels`, `auto_levels`, `color_grade`, `lut_cube`, `blur`, `sharpen`, `vignette`, `grain`, `duotone`, `rounded_corners`, `border`, `chroma_key`, `overlay`." })),
            ("bit_depth", json!({ "type": "integer", "enum": [8, 16, 32], "description": "Output bit depth for `edit_image` / `patch_project` photo darkroom renders (`8` default PNG with IGN dithering, `16` for true 16-bit PNG or 16-bit Deflate TIFF, `32` for 32-bit IEEE float linear Deflate TIFF)." })),
            ("jpeg_quality", json!({ "type": "integer", "description": "JPEG output quality (`1..=100`, default `92`) when `format: \"jpg\"`." })),
            ("export_lut_cube", json!({ "type": "boolean", "description": "When true on `edit_image` or `patch_project` photo render, bakes the color grading ops into a sibling Adobe/DaVinci `.cube` 3D LUT file." })),
            ("lut_size", json!({ "type": "integer", "description": "3D LUT cube grid size (`17..=65`, default `33`) when `export_lut_cube: true`." })),
            ("render_scopes", json!({ "type": "boolean", "description": "When true on `edit_image` or `patch_project` photo render, writes a sibling 3-panel 60/30/10 RGB Parade / Luma Waveform / CbCr Vectorscope diagnostic PNG." })),
            ("source_path", json!({ "type": "string", "description": "Source raster image path (PNG/JPEG+EXIF/WebP/GIF) when creating a non-destructive `photo` darkroom project via `patch_project` (`op: create`)." })),
            ("project", json!({ "type": "string", "description": "Project slug or `.zstudio.json` path for `patch_project` (defaults to `hub:zstudio/projects/<slug>.zstudio.json`)." })),
            ("patches", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered surgical patch ops for `patch_project` (`set_theme`, `set_title`, `set_dimensions`, `set_fps`, `set_background`, `set_node`, `replace_node`, `add_layer`, `remove_node`, `add_scene`, `remove_scene`, `update_scene`, `reorder_scenes`, `add_track`, `remove_tracks`, `add_caption`, `clear_captions`, `add_photo_op`, `replace_photo_op`, `remove_photo_op`, `clear_photo_ops`, `set_photo_source`, `nle_edit`)." })),
            ("render", json!({ "type": "boolean", "description": "For `patch_project`: immediately render the created/patched/undone project to an image/SVG/PDF/video in the same call." })),
            ("steps", json!({ "type": "integer", "description": "Number of undo/redo steps for `patch_project` (`op: undo|redo`, default 1)." })),
            ("clips", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered V1 video/GIF/image clips for `edit_video` (`path`, `start_sec`, `end_sec`, `duration_sec`, `speed` [0.25..4.0], `speed_ramp`, `audio_lead_in_sec` [J-cut], `audio_tail_out_sec` [L-cut], `stabilize` [`smoothness`, `edge_mode`: `auto_scale|synthesize_edges`, `max_zoom`], `power_window` [tracked animated Bézier mask], `mute`, `volume_db`, `transition_in` [cut|crossfade|fade_black|wipe_left|wipe_up|slide_left|iris|morph_cut], `transition_sec`, `crop`, `rotate_deg`, `flip_h`, `flip_v`, `grade`, `cinema_fx`, `timeline_start_sec`, `x`, `y`, `width`, `height`, `opacity`, `blend_mode`)." })),
            ("import_otio_path", json!({ "type": "string", "description": "OpenTimelineIO (`.otio`) file path imported directly into `edit_video` or an `nle` project via `patch_project`." })),
            ("import_edl_path", json!({ "type": "string", "description": "CMX 3600 EDL (`.edl`) timeline file imported directly into `edit_video`." })),
            ("import_fcpxml_path", json!({ "type": "string", "description": "Final Cut Pro XML 1.11 (`.fcpxml`) timeline file imported directly into `edit_video` (multi-lane V1+V2)." })),
            ("multicam", json!({ "type": "object", "description": "Multicam angle switching spec for `edit_video`: `{ angles: [{ id, path, sync_offset_sec, grade }], switches: [{ timeline_sec, angle_id, transition_in, transition_sec }], duration_sec }`." })),
            ("adjustment_clips", json!({ "type": "array", "items": { "type": "object" }, "description": "Timeline-wide non-destructive `NleAdjustmentClip` spans for `edit_video` (`timeline_start_sec`, `duration_sec`, `grade`, `cinema_fx`, `opacity`, `blend_mode`, `power_window`)." })),
            ("proxy_policy", json!({ "type": "string", "enum": ["original_only", "prefer_proxy_if_present"], "description": "Optional proxy media switching policy (`prefer_proxy_if_present` uses sibling `<stem>.proxy.mp4` when present)." })),
            ("export_edl", json!({ "type": "boolean", "description": "Export a sibling CMX 3600 `.edl` interchange file alongside `edit_video`." })),
            ("export_fcpxml", json!({ "type": "boolean", "description": "Export a sibling FCPXML 1.11 `.fcpxml` interchange file alongside `edit_video`." })),
            ("nle_ops", json!({ "type": "array", "items": { "type": "object" }, "description": "Non-destructive FilmCraft NLE edit algebra ops applied before `edit_video` render/export (`razor_split`, `ripple_delete`, `lift_delete`, `trim_in`, `trim_out`, `roll_edit`, `slip_edit`, `slide_edit`, `speed_ramp`, `set_transition`, `insert_clip`, `reorder_clips`, `set_grade`, `add_caption`, `clear_captions`)." })),
            ("auto_reframe", json!({ "type": "boolean", "description": "Enable saliency-tracked Auto Reframe (Sobel + skin prior + damped spring pan) when reframing `edit_video` aspect ratios (e.g. 16:9 -> 9:16)." })),
            ("detect_cuts", json!({ "type": "boolean", "description": "Run FilmCraft Scene Edit Detection (32-bin RGB histogram chi-squared + MAD + adaptive median) on `probe_media` or `edit_video`." })),
            ("cut_threshold", json!({ "type": "number", "description": "Scene cut detection threshold (`0.08..=0.95`, default `0.35`)." })),
            ("min_shot_sec", json!({ "type": "number", "description": "Minimum shot duration in seconds between detected scene cuts (default `0.5`)." })),
            ("overlays", json!({ "type": "array", "items": { "type": "object" }, "description": "Timed PNG/WebP or inline ZStudio `canvas` overlays for `edit_video` (`path`|`canvas`, `x`, `y`, `width`, `height`, `start_sec`, `end_sec`, `opacity`)." })),
            ("grade", json!({ "type": "object", "description": "Master color grade for `edit_video` (`preset`, `exposure`, `contrast`, `saturation`, `gamma`, `lut_cube_path`, `lut_cube_text`, `strength`, plus full 32-bit linear darkroom `tone_recovery`, `hsl_mixer`, `color_wheels`, `curves_rgb`)." })),
            ("export_otio", json!({ "type": "boolean", "description": "Export a sibling OpenTimelineIO (`.otio`) timeline file alongside `create_video` or `edit_video` (importable in DaVinci Resolve, Premiere Pro, Kdenlive, Blender)." })),
            ("engine", json!({ "type": "string", "enum": ["auto", "pure_rust", "browser"], "description": "Execution engine for `render_html`: `auto` compiles standard HTML/CSS/Tailwind in pure Rust (~5-15ms, zero browser) and routes `<canvas>`/`<script>`/`backdrop-filter`/3D CSS/`@keyframes` through headless `zenko-browser`; `pure_rust` forces pure-Rust compilation; `browser` forces headless `zenko-browser` capture." })),
            ("duration_sec", json!({ "type": "number", "description": "Total duration in seconds for browser-captured animated `render_html` (when HTML uses JS/CSS animations instead of `<section data-scene data-duration>`)." })),
            ("output", json!({ "type": "string", "description": "Optional output path (defaults to `hub:zstudio/<slug>_<timestamp>.<ext>`). Extension infers format (`svg`, `png`, `webp`, `jpg`, `tiff`, `hdr`, `pdf`, `gif`, `mp4`, `webm`)." })),
            ("format", json!({ "type": "string", "enum": ["svg", "png", "webp", "jpg", "jpeg", "tiff", "hdr", "pdf", "gif", "apng", "animated_svg", "lottie", "mp4", "webm", "webm_alpha", "prores_4444", "mov_alpha", "otio", "edl", "fcpxml", "glb", "obj", "stl", "3mf", "step", "stp", "blueprint_svg", "blueprint", "wav"], "description": "Explicit output format (`svg`, `png`, `webp`, `jpg`, `tiff`, `hdr`, `pdf` for 2D stills & darkroom photos; `glb`, `obj`, `stl`, `3mf`, `step`, `blueprint_svg`, `png`, `webp`, `mp4`, `webm`, `gif`, `apng` for `create_3d`; `wav` for `synthesize_voice`/`mix_audio`; `gif`, `apng`, `webp`, `animated_svg`, `lottie` for animations; `mp4`, `webm`, `webm_alpha` [VP9 yuva420p], `prores_4444` [10-bit ProRes 4444 .mov alpha] for videos; `otio`/`edl`/`fcpxml` for NLE timeline interchange)." })),
            ("encoder", json!({ "type": "string", "enum": ["auto", "pure_rust", "ffmpeg"], "description": "Video encoder mode (`auto` uses host ffmpeg when available and pure-Rust H.264 Baseline MP4 otherwise; `pure_rust` forces zero-external-dep pure-Rust MP4)." })),
            ("voiceover", json!({ "type": "boolean", "description": "Synthesize local Kokoro TTS narration audio per scene and auto-sync scene durations (gracefully falls back to silent + captions if Kokoro weights are not downloaded)." })),
            ("narration", json!({ "description": "Optional narration text (`string` for scene 0 or `string[]` mapped 1:1 to scenes) used for Kokoro TTS voiceover and/or burned captions." })),
            ("voice", json!({ "type": "string", "description": "Optional Kokoro voice ID (default `af_heart`)." })),
            ("speech_rate", json!({ "type": "number", "description": "Optional Kokoro speech rate multiplier (0.5..=2.0, default 1.0)." })),
            ("path", json!({ "type": "string", "description": "Input `.pptx`, `.pdf`, or `.md` path for `deck_to_video` (supports workspace, `hub:`, and `artifact:`)." })),
            ("markdown", json!({ "type": "string", "description": "Inline Markdown brief for `deck_to_video` when `path` is omitted." })),
            ("sec_per_slide", json!({ "type": "number", "description": "Override duration per slide/page in seconds for `deck_to_video`." })),
            ("transition", json!({ "type": "string", "enum": ["cut", "crossfade", "slide_left", "slide_up", "zoom_in", "wipe_left", "wipe_up", "clock_wipe", "iris", "flip", "blur_dissolve"], "description": "Default inter-slide transition for `deck_to_video` (default `crossfade`)." })),
            ("motion_blur_samples", json!({ "type": "integer", "description": "Optional temporal motion blur sub-frame samples (`1` = off, `2..=12` = linear-light adaptive shutter blur)." })),
            ("shutter_angle_deg", json!({ "type": "number", "description": "Optional camera shutter angle in degrees (`0..=360`, default `180`)." })),
            ("shutter_phase_deg", json!({ "type": "number", "description": "Optional shutter phase offset in degrees (`-180..=180`, default `-90` centered)." })),
            ("adaptive_motion_blur", json!({ "type": "boolean", "description": "Use EffectCraft 8-probe adaptive motion blur sampler (default true: static frames render 1 sample)." })),
            ("post_fx", json!({ "type": "array", "items": { "type": "object" }, "description": "Global 32-bit linear-light Cinema VFX & Darkroom post-FX stack for `create_video` / `create_animation` (`glow_halation`, `chromatic_aberration`, `digital_glitch`, `turbulent_displace`, `directional_blur`, `radial_zoom_blur`, `ultra_key`, `logo_cutout`, `auto_color_match`, or `{op: \"darkroom\", photo_op: <PhotoOp>}`). Keyframeable via tracks targeting `\"post_fx\"`." })),
            ("echo", json!({ "type": "object", "description": "Temporal Echo trail compositor (`count`: 1..=16, `delay_sec`, `starting_intensity`, `decay`, `operator`: `add|screen|max|composite_front|composite_back`)." })),
            ("burn_notes_captions", json!({ "type": "boolean", "description": "Burn PPTX speaker notes / Markdown narration as lower-third captions (default true)." })),
            ("max_slides", json!({ "type": "integer", "description": "Max slides/pages to compile in `deck_to_video` (1..=32, default 24)." })),
            ("fps", json!({ "type": "integer", "description": "Animation or video frames per second (1..=60, default 24)." })),
            ("scenes", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered motion scenes for `create_animation` / `create_video` / `render_storyboard` (`duration_sec`, `template`, `data`, `diagram`, `root`, `layers`, `camera`, `post_fx`, `echo`, `responsive_time` [`source_duration_sec`, `protected_intro_sec`, `protected_outro_sec`], `entrance`, `transition_in`, `transition_sec`, `tracks` [with `target_id`, `property` (`opacity|translate_x|translate_y|rotation_deg|scale|scale_x|scale_y|skew_x|skew_y|trim_start|trim_end|trim_offset|split_progress|follow_path|camera_zoom|camera_pan_x|camera_pan_y|camera_rotate|orbit_yaw|orbit_pitch|time3d|perspective_rx|perspective_ry|perspective_z|fx_intensity|fx_radius|fx_amount|fx_threshold|fx_evolution|fx_angle|fx_strength`), `keyframes` (with `roving`), `spatial_keyframes` (with `roving` + Gauss-Legendre arc-length), `curve`, `stagger`, `follow_path_d`, `auto_orient`, `loop_mode`, `expression`], `captions`)." })),
            ("cols", json!({ "type": "integer", "description": "Storyboard contact sheet columns (1..=5, default 3)." })),
            ("rows", json!({ "type": "integer", "description": "Storyboard contact sheet rows (1..=5, default 3)." })),
            ("template", json!({ "type": "string", "enum": templates, "description": "Named 60/30/10 template for `render_template` (or optional shortcut on `create_image`/`create_svg`)." })),
            ("data", json!({ "type": "object", "description": "Structured template payload (e.g. `title`, `subtitle`, `code`, `filename`, `metrics`, `commands`, `highlights`)." })),
            ("preset", json!({ "type": "string", "enum": presets, "description": "Named canvas dimension preset (`og_card`, `hd_1080p`, `hd_720p`, `square`, `portrait_reel`, `diagram`, etc.) OR procedural PBR material preset slug for `create_material`." })),
            ("theme", json!({ "type": "string", "enum": themes, "description": "Shared Zenko 60/30/10 theme ID (defaults to `obsidian_vermilion`)." })),
            ("width", json!({ "type": "integer", "description": "Explicit pixel width (32..=4096)." })),
            ("height", json!({ "type": "integer", "description": "Explicit pixel height (32..=4096)." })),
            ("title", json!({ "type": "string", "description": "Canvas or diagram title." })),
            ("subtitle", json!({ "type": "string", "description": "Optional diagram subtitle." })),
            ("background", json!({ "type": "object", "description": "Background spec (`kind`: `solid|linear_gradient|radial_gradient|dot_grid|line_grid`)." })),
            ("padding", json!({ "type": "number", "description": "Outer canvas padding in pixels." })),
            ("root", json!({ "type": "object", "description": "Root `SceneNode` tree (`kind`: `row|column|grid|stack|card|spacer|text|badge|stat_tile|progress_bar|code_block|terminal|rect|circle|ellipse|line|path` [supports `operators`: `trim_paths|round_corners|pucker_bloat|twist|zig_zag|wiggle_paths|path_repeater`]|`path_boolean|repeater|text_on_path|star|polygon|arc|spiral|arrow|variable_stroke|envelope_warp|shape_blend|text_outline|mesh_gradient|halftone|particles|masked_group|adjustment_layer|track_matte_group|perspective_card|transform_group|split_text` [supports EffectCraft Range & Wiggly `animator`]|`viewport_3d|chart|qr_code|svg_embed|image|animated_counter|device_mockup|spotlight_callout|audio_visualizer`). Nodes support 16 `blend_mode`s, live `filter`, `conic`/`pattern` fills, gradient `stroke_paint`, and `stroke_cap`/`stroke_join`/`fill_rule`." })),
            ("trace_image_path", json!({ "type": "string", "description": "For `create_svg`: raster PNG/JPEG/WebP/GIF path vectorized in pure Rust (Oklab K-Means++ or Otsu monochrome + crack-edge contours + Schneider cubic Bézier refitting) into clean multi-layer SVG." })),
            ("trace", json!({ "type": "object", "description": "Optional Image Trace settings for `trace_image_path` (`colors`: 2..=32, `monochrome`: bool, `speckle_area`, `corner_threshold_deg`, `curve_tolerance_px`, `precision`)." })),
            ("optimize", json!({ "type": "boolean", "description": "For `create_svg`: run pure-Rust SVGO-class optimizer (strips editor metadata/comments, compacts `<path d>`, rounds decimals, minifies `#rrggbb` -> `#rgb`)." })),
            ("optimize_svg_path", json!({ "type": "string", "description": "For `create_svg`: existing `.svg` path to optimize cleanly with Zenko's pure-Rust SVGO optimizer." })),
            ("optimize_precision", json!({ "type": "integer", "description": "Decimal precision (`0..=4`, default `2`) when `optimize` or `optimize_svg_path` is used." })),
            ("caption_style", json!({ "type": "string", "enum": ["lower_third", "karaoke_pill", "kinetic_slam"], "description": "Burned caption style (`lower_third`, word-highlighted `karaoke_pill`, or Reels/Shorts `kinetic_slam`)." })),
            ("bgm_path", json!({ "type": "string", "description": "Optional `.wav` background music path mixed under voiceover with automatic sidechain ducking & LUFS normalization." })),
            ("soundtrack", json!({ "type": "string", "enum": SOUNDTRACK_KINDS, "description": "Built-in 100% pure-Rust procedural soundtrack / ambient audio bed (`warm_ambient`, `lofi_pad`, `purr_lullaby`, `pulse_synth`, `cinematic_swell`, `soft_rain`) muxed directly into MP4/WebM with zero external plugins." })),
            ("bgm_base_db", json!({ "type": "number", "description": "Base BGM gain in dB under voiceover (default `-16.0`; standalone soundtracks normalize cleanly to `-16 LUFS`)." })),
            ("bgm_duck_db", json!({ "type": "number", "description": "Sidechain BGM duck amount under speech in dB (default `-12.0`)." })),
            ("transcribe", json!({ "type": "boolean", "description": "For `analyze_audio`: run local STT transcription + acoustic VAD forced word alignment (`words[]` & `cues[]`, plus optional sibling `.srt` when `export_srt: true`)." })),
            ("tracks", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered 48 kHz stereo audio tracks for `mix_audio` with automatic Plugin Delay Compensation (PDC) (`id`, `bus`, `role`: `voice|music|sfx|ambience`, `gain_db`, `pan` [-1..1], `gain_automation`, `pan_automation` [64-sample block-invariant `{ points: [{ time_sec, value }] }`], `mute`, `solo`, `duck_under_voice_db`, `duck_sensitivity`, `duck_fade_sec`, `fx`, `clips`: `[{ path|soundtrack|sfx, start_sec, source_in_sec, duration_sec, gain_db, pan, speed, maintain_pitch, fade_in_sec, fade_out_sec, fade_curve: constant_gain|constant_power|exponential, loop_clip, fx }]`). Also accepts top-level `soundtrack` + `sfx_events` directly." })),
            ("buses", json!({ "type": "array", "items": { "type": "object" }, "description": "Submix audio buses for `mix_audio` (`id`, `gain_db`, `pan`, `fx`)." })),
            ("fx", json!({ "type": "array", "items": { "type": "object" }, "description": "Broadcast DSP strip ops for single-file `mix_audio` (`parametric_eq`, `compressor`, `gate`, `true_peak_limiter`, `speech_enhance`, `de_esser`, `de_hum`, `de_noise`, `de_reverb`, `stereo_width`, `stereo_reverb`, `stereo_delay`, `multiband_compressor`, `pitch_shift`)." })),
            ("master_fx", json!({ "type": "array", "items": { "type": "object" }, "description": "Master bus DSP ops for `mix_audio` applied before broadcast BS.1770-4 loudness normalization & brick-wall true-peak limiting." })),
            ("sync_to_path", json!({ "type": "string", "description": "Second `.wav` audio file for `mix_audio` two-stage GCC-PHAT-beta waveform sync against `path` (returns exact `offset_sec`, `offset_samples`, `confidence`, `distinctness`, and `polarity_inverted`)." })),
            ("target_lufs", json!({ "type": "number", "description": "Broadcast integrated BS.1770-4 loudness target in LUFS for `mix_audio` (e.g. `-16.0` web/podcast, `-14.0` streaming, `-23.0` EBU R128; set `null` to skip normalization)." })),
            ("true_peak_ceiling_dbtp", json!({ "type": "number", "description": "Brick-wall 4x oversampled True-Peak limiter ceiling in dBTP for `mix_audio` (default `-1.0`)." })),
            ("sample_rate", json!({ "type": "integer", "description": "Output sample rate in Hz for `mix_audio` (default `48000`)." })),
            ("speed", json!({ "type": "number", "description": "Playback speed multiplier (`0.25..=4.0`) for single-file `mix_audio`." })),
            ("maintain_pitch", json!({ "type": "boolean", "description": "Use WSOLA pitch-preserving stereo time-stretch when `speed != 1.0` in `mix_audio` (default true)." })),
            ("auto_sfx", json!({ "type": "boolean", "description": "Synthesize subtle procedural transition `whoosh` and `pop` SFX automatically (default false)." })),
            ("sfx_events", json!({ "type": "array", "items": { "type": "object" }, "description": "Explicit procedural SFX cues (`kind`: `whoosh|pop|click|chime|sub_drop|riser`, `time_sec`, `gain_db`)." })),
            ("snap_to_beats", json!({ "type": "boolean", "description": "When `bgm_path` is provided, snap scene cuts gently to the detected beat grid." })),
            ("srt_path", json!({ "type": "string", "description": "Optional `.srt` or `.vtt` subtitle file imported onto timeline captions." })),
            ("export_srt", json!({ "type": "boolean", "description": "Write a sibling `.srt` subtitle file alongside the rendered video." })),
            ("recipe", json!({ "type": "string", "enum": STUDIO_RECIPES.iter().map(|r| r.id).collect::<Vec<_>>(), "description": "Named multi-scene recipe for `render_recipe`." })),
            ("brand_kit", json!({ "type": "string", "description": "Reusable Brand Kit slug stored under `hub:zstudio/brand_kits/<slug>.json`." })),
            ("op", json!({ "type": "string", "enum": ["list", "get", "save", "extract", "create", "inspect", "patch", "undo", "redo", "render", "delete"], "description": "Sub-operation for `brand_kit` (`list`, `get`, `save`, `extract`) or `patch_project` (`create`, `inspect`, `patch`, `undo`, `redo`, `render`, `delete`, `list`)." })),
            ("variants", json!({ "type": "array", "items": { "type": "string" }, "description": "Multi-aspect reflow presets exported in one pass (e.g. `[\"hd_720p\", \"portrait_reel\", \"square\"]`)." })),
            ("safe_zone", json!({ "type": "string", "enum": ["auto", "none", "youtube_16x9", "tiktok_9x16", "reels_9x16", "youtube_shorts_9x16", "square_1x1"], "description": "Platform safe-zone profile for `render_storyboard` QA audit." })),
            ("at_sec", json!({ "type": "array", "items": { "type": "number" }, "description": "Arbitrary timestamp list (seconds) for `snapshot_frames`." })),
            ("crop", json!({ "type": "array", "items": { "type": "integer" }, "description": "Optional `[x, y, width, height]` pixel crop for `snapshot_frames`." })),
            ("path_a", json!({ "type": "string", "description": "First PNG render path for `compare_renders`." })),
            ("path_b", json!({ "type": "string", "description": "Second PNG render path for `compare_renders`." })),
            ("url", json!({ "type": "string", "description": "Public `https://` website URL for `website_to_video` or `brand_kit` (`op: extract`)." })),
            ("html", json!({ "type": "string", "description": "Inline HTML + `<style>` CSS + Tailwind string for `render_html` (supports single-frame SVG/PNG/WebP and `<section data-scene data-duration data-transition data-entrance data-caption>` animated GIF/APNG/WebP/MP4/WebM), `website_to_video`, or `brand_kit` (`op: extract`)." })),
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
            description: "Pure-Rust 2D/3D creative studio: PBR materials (`create_material`), mesh baking (`bake_mesh`), 3D layer texturing (`texture_3d`), CAD/PBR 3D (`create_3d`, GLB/OBJ/STL/3MF/STEP), SVG/diagrams/HTML, 32f darkroom, NLE video/motion/VFX, 48 kHz audio DSP (`mix_audio`), and TTS (`synthesize_voice`).".into(),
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
            ZStudioAction::RenderHtml => {
                Box::pin(handle_render_html(ctx, self.browser.as_deref(), &args)).await
            }
            ZStudioAction::CreateDiagram => handle_create_diagram(ctx, &args).await,
            ZStudioAction::CreateSvg => handle_create_scene(ctx, &args, StudioImageFormat::Svg).await,
            ZStudioAction::CreateImage => {
                let fmt = resolve_format(&args, StudioImageFormat::Png);
                handle_create_scene(ctx, &args, fmt).await
            }
            ZStudioAction::Create3d => {
                Box::pin(handle_create_3d(ctx, &self.scenes_3d, &args)).await
            }
            ZStudioAction::CreateMaterial => Box::pin(handle_create_material(ctx, &args)).await,
            ZStudioAction::BakeMesh => Box::pin(handle_bake_mesh(ctx, &args)).await,
            ZStudioAction::Texture3d => Box::pin(handle_texture_3d(ctx, &args)).await,
            ZStudioAction::EditImage => handle_edit_image(ctx, &args).await,
            ZStudioAction::PatchProject => handle_patch_project(ctx, raw_action, &args).await,
            ZStudioAction::CreateAnimation => handle_create_animation(ctx, &args).await,
            ZStudioAction::RenderStoryboard => handle_render_storyboard(ctx, &args).await,
            ZStudioAction::SnapshotFrames => handle_snapshot_frames(ctx, &args).await,
            ZStudioAction::CompareRenders => handle_compare_renders(ctx, &args).await,
            ZStudioAction::CreateVideo => handle_create_video(ctx, &args).await,
            ZStudioAction::EditVideo => handle_edit_video(ctx, raw_action, &args).await,
            ZStudioAction::DeckToVideo => handle_deck_to_video(ctx, &args).await,
            ZStudioAction::WebsiteToVideo => handle_website_to_video(ctx, &args).await,
            ZStudioAction::BrandKit => handle_brand_kit(ctx, &args).await,
            ZStudioAction::SynthesizeVoice => handle_synthesize_voice(ctx, &args).await,
            ZStudioAction::AnalyzeAudio => handle_analyze_audio(ctx, &args).await,
            ZStudioAction::MixAudio => handle_mix_audio(ctx, &args).await,
            ZStudioAction::ProbeMedia => handle_probe_media(ctx, &args).await,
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
    // 1. Pure-Rust Bitmap -> Multi-Layer Vector SVG Image Trace (`trace_image_path`)
    if let Some(trace_path) = args
        .get("trace_image_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (src_path, img) = decode_jailed_raster_rgba(ctx, trace_path).await?;
        let trace_opts: ImageTraceOptions = args
            .get("trace")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid `trace` options: {e}"),
                    "Supported fields: `colors`, `monochrome`, `speckle_area`, `corner_threshold_deg`, `curve_tolerance_px`, `precision`.",
                )
            })?
            .unwrap_or_default();

        let trace_res =
            tokio::task::spawn_blocking(move || trace_image_to_svg(&img, &trace_opts))
                .await
                .map_err(|e| ZStudioError::render(format!("image trace worker failed: {e}")))??;

        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}-traced"))
            .unwrap_or_else(|| "traced-vector".into());
        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&stem, "svg"));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let svg_bytes = trace_res.svg.into_bytes();
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &svg_bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

        let mut out = ToolOutput::ok(
            json!({
                "success": true,
                "action": "create_svg",
                "mode": "image_trace",
                "output": display_out,
                "vault_path": vault_ref,
                "format": "svg",
                "mime_type": "image/svg+xml",
                "width": trace_res.width,
                "height": trace_res.height,
                "bytes": svg_bytes.len(),
                "palette": trace_res.palette,
                "layer_count": trace_res.layers.len(),
                "total_paths": trace_res.total_paths,
                "cubic_segments": trace_res.cubic_segments,
            })
            .to_string(),
        );
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": svg_bytes.len(),
            "vision_attached": false,
        }));
        return Ok(out);
    }

    // 2. Standalone SVGO-Class SVG Optimizer (`optimize_svg_path`)
    if let Some(opt_path) = args
        .get("optimize_svg_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (src_path, raw_bytes) = read_jailed_media_bytes(ctx, opt_path).await?;
        let raw_svg = String::from_utf8(raw_bytes).map_err(|_| {
            ZStudioError::invalid_arg(
                "input `.svg` file is not valid UTF-8",
                "Provide a valid UTF-8 SVG file for optimization.",
            )
        })?;
        let precision = args
            .get("optimize_precision")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(2);
        let opt_opts = SvgOptimizeOptions {
            precision,
            ..Default::default()
        };
        let report = tokio::task::spawn_blocking(move || optimize_svg(&raw_svg, &opt_opts))
            .await
            .map_err(|e| ZStudioError::render(format!("svg optimize worker failed: {e}")))?;

        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}-min"))
            .unwrap_or_else(|| "optimized".into());
        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&stem, "svg"));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let out_bytes = report.svg.into_bytes();
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &out_bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

        let mut out = ToolOutput::ok(
            json!({
                "success": true,
                "action": "create_svg",
                "mode": "optimize_svg",
                "output": display_out,
                "vault_path": vault_ref,
                "format": "svg",
                "mime_type": "image/svg+xml",
                "original_bytes": report.original_bytes,
                "optimized_bytes": report.optimized_bytes,
                "reduction_pct": report.reduction_pct,
                "paths_compacted": report.paths_compacted,
                "comments_stripped": report.comments_stripped,
            })
            .to_string(),
        );
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": out_bytes.len(),
            "vision_attached": false,
        }));
        return Ok(out);
    }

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
        for key in [
            "action",
            "output",
            "format",
            "save_to_vault",
            "attach_preview",
            "optimize",
            "optimize_precision",
            "optimize_svg_path",
            "trace_image_path",
            "trace",
        ] {
            obj.remove(key);
        }
    }
    let mut spec: StudioCanvasSpec = serde_json::from_value(scene_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid studio scene specification: {e}"),
            "Provide `root` and/or `layers` with valid `SceneNode` kinds (`row`, `column`, `grid`, `card`, `text`, `star`, `polygon`, `variable_stroke`, `text_outline`, `mesh_gradient`, `svg_embed`, etc.).",
        )
    })?;
    jail_canvas_scene3d_paths(ctx, &mut spec)?;
    let stem = spec.title.as_deref().unwrap_or("studio").to_string();
    let fmt = resolve_format(args, default_fmt);
    let action_name = if matches!(default_fmt, StudioImageFormat::Svg) {
        "create_svg"
    } else {
        "create_image"
    };
    let want_opt = matches!(fmt, StudioImageFormat::Svg)
        && args.get("optimize").and_then(Value::as_bool).unwrap_or(false);
    let opt_prec = args
        .get("optimize_precision")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(2);

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        let (mut bytes, mut receipt) = render_studio_scene(&spec, fmt)?;
        if want_opt
            && let Ok(svg_str) = String::from_utf8(bytes.clone())
        {
            let rep = optimize_svg(
                &svg_str,
                &SvgOptimizeOptions {
                    precision: opt_prec,
                    ..Default::default()
                },
            );
            bytes = rep.svg.into_bytes();
            receipt.bytes = bytes.len();
        }
        Ok::<_, ZStudioError>((bytes, receipt))
    })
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
            "soundtrack",
            "ambient_sound",
            "bgm_base_db",
            "bgm_duck_db",
            "transcribe",
            "tracks",
            "buses",
            "fx",
            "master_fx",
            "sync_to_path",
            "target_lufs",
            "true_peak_ceiling_dbtp",
            "sample_rate",
            "speed",
            "maintain_pitch",
            "import_otio_path",
            "import_edl_path",
            "import_fcpxml_path",
            "multicam",
            "adjustment_clips",
            "proxy_policy",
            "export_edl",
            "export_fcpxml",
            "nle_ops",
            "auto_reframe",
            "detect_cuts",
            "cut_threshold",
            "min_shot_sec",
            "sfx_events",
            "srt_path",
            "export_srt",
            "export_otio",
            "recipe",
            "brand_kit",
            "op",
            "project",
            "patches",
            "render",
            "steps",
            "clips",
            "overlays",
            "grade",
            "variants",
            "safe_zone",
            "at_sec",
            "crop",
            "path_a",
            "path_b",
            "url",
            "html",
            "engine",
            "duration_sec",
            "screenshot_path",
            "save_to_vault",
            "attach_preview",
            "cols",
            "rows",
            "material_preset",
            "material_graph",
            "photo_path",
            "pack_preset",
            "material_size",
            "material_seed",
            "bit_depth_16",
            "delight_strength",
            "make_seamless",
            "normal_strength",
            "render_preview",
            "mesh_path",
            "high_poly_path",
            "high_poly_script",
            "primitive",
            "bake_maps",
            "bake_size",
            "ao_samples",
            "cage_distance",
            "padding_px",
            "pull_push",
            "directx_y",
            "displace_height_path",
            "displace_strength",
            "texture_stack",
            "export_glb",
        ] {
            obj.remove(key);
        }
        // Normalize nested per-scene `transition: "crossfade" | { kind, duration_sec }` into
        // canonical `transition_in` and `transition_sec` fields without losing explicit overrides.
        if let Some(scenes) = obj.get_mut("scenes").and_then(Value::as_array_mut) {
            for scene in scenes {
                if let Some(s_obj) = scene.as_object_mut()
                    && let Some(tr) = s_obj.remove("transition")
                {
                    match tr {
                        Value::String(kind_str) => {
                            s_obj
                                .entry("transition_in")
                                .or_insert(Value::String(kind_str));
                        }
                        Value::Object(tmap) => {
                            if let Some(kind_val) = tmap
                                .get("kind")
                                .or_else(|| tmap.get("type"))
                                .or_else(|| tmap.get("in"))
                            {
                                s_obj
                                    .entry("transition_in")
                                    .or_insert_with(|| kind_val.clone());
                            }
                            if let Some(dur_val) = tmap
                                .get("duration_sec")
                                .or_else(|| tmap.get("duration"))
                                .or_else(|| tmap.get("sec"))
                            {
                                s_obj
                                    .entry("transition_sec")
                                    .or_insert_with(|| dur_val.clone());
                            }
                        }
                        _ => {}
                    }
                }
            }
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
    let bytes_for_analysis = bytes.clone();
    let report = tokio::task::spawn_blocking(move || analyze_wav_audio(&bytes_for_analysis))
        .await
        .map_err(|e| ZStudioError::render(format!("audio analyzer worker failed: {e}")))??;
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);

    let want_transcribe = args
        .get("transcribe")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut response = json!({
        "success": true,
        "action": "analyze_audio",
        "path": display,
        "analysis": report,
    });

    if want_transcribe {
        let models_root = ctx.data_dir.join("models").join("voice");
        let chosen_model = args
            .get("model_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                [
                    VOICE_MOONSHINE_DEFAULT_MODEL_ID,
                    VOICE_WHISPER_DEFAULT_MODEL_ID,
                ]
                .into_iter()
                .find(|id| is_local_voice_model_installed(&models_root, id))
                .map(ToOwned::to_owned)
            });

        match chosen_model {
            Some(model_id) if is_local_voice_model_installed(&models_root, &model_id) => {
                let bytes_for_stt = bytes.clone();
                match transcribe_native_stt(models_root, model_id.clone(), bytes_for_stt, 120).await
                {
                    Ok(stt) => {
                        let transcript = stt.text.trim().to_string();
                        let decoded_mono = tokio::task::spawn_blocking(move || {
                            decode_wav_mono_f32(&bytes)
                        })
                        .await
                        .map_err(|e| {
                            ZStudioError::render(format!("audio decode worker failed: {e}"))
                        })??;
                        let words = align_transcript_to_forced_words(
                            &transcript,
                            &decoded_mono,
                            0.0,
                            decoded_mono.duration_sec(),
                        );
                        let cues = words_to_caption_cues(&words, 6);
                        let export_srt = args
                            .get("export_srt")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let srt_output = if export_srt && !cues.is_empty() {
                            let srt = serialize_srt(&cues);
                            let srt_path = resolved.with_extension("srt");
                            let _ =
                                write_output_with_vault(ctx, args, &srt_path, srt.as_bytes()).await;
                            Some(format_display_rel_path(
                                &srt_path,
                                &ctx.workspace_dir,
                                &ctx.hub_dir,
                                &srt_path.display().to_string(),
                            ))
                        } else {
                            None
                        };
                        if let Some(obj) = response.as_object_mut() {
                            obj.insert("transcription_status".into(), json!("ok"));
                            obj.insert("stt_model".into(), json!(model_id));
                            obj.insert("transcript".into(), json!(transcript));
                            obj.insert("word_count".into(), json!(words.len()));
                            obj.insert("words".into(), json!(words));
                            obj.insert("cues".into(), json!(cues));
                            if let Some(srt_out) = srt_output {
                                obj.insert("srt_output".into(), json!(srt_out));
                            }
                        }
                    }
                    Err(err) => {
                        if let Some(obj) = response.as_object_mut() {
                            obj.insert("transcription_status".into(), json!("error"));
                            obj.insert("transcription_error".into(), json!(err.to_string()));
                        }
                    }
                }
            }
            _ => {
                if let Some(obj) = response.as_object_mut() {
                    obj.insert(
                        "transcription_status".into(),
                        json!("no_local_stt_installed"),
                    );
                    obj.insert(
                        "transcription_note".into(),
                        json!(format!(
                            "No local STT model (`{VOICE_MOONSHINE_DEFAULT_MODEL_ID}` or `{VOICE_WHISPER_DEFAULT_MODEL_ID}`) is installed under `{}`.",
                            models_root.display()
                        )),
                    );
                }
            }
        }
    }

    Ok(ToolOutput::ok(response.to_string()))
}

/// Pure-Rust 48 kHz broadcast stereo audio DSP rack, multi-track & submix bus mixer,
/// WSOLA pitch-preserving time-stretch, BS.1770-4 loudness mastering, and GCC-PHAT-beta sync.
async fn handle_mix_audio(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    // Mode A: Two-stage GCC-PHAT-beta waveform sync (`path` + `sync_to_path`, no render requested)
    if let Some(sync_raw) = args
        .get("sync_to_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && args.get("tracks").is_none()
        && args.get("fx").is_none()
        && args.get("master_fx").is_none()
    {
        let ref_raw = args
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZStudioError::invalid_arg(
                    "missing required reference `path` alongside `sync_to_path`",
                    "Pass both `path` (reference `.wav`) and `sync_to_path` (target `.wav`).",
                )
            })?;
        let (ref_resolved, ref_bytes) = read_jailed_media_bytes(ctx, ref_raw).await?;
        let (tgt_resolved, tgt_bytes) = read_jailed_media_bytes(ctx, sync_raw).await?;
        let sync = tokio::task::spawn_blocking(move || -> std::result::Result<_, ZStudioError> {
            let (reference, _ref_ch) = decode_wav_stereo_f32(&ref_bytes)?;
            let (target, _tgt_ch) = decode_wav_stereo_f32(&tgt_bytes)?;
            Ok(sync_audio_gcc_phat(&reference, &target))
        })
        .await
        .map_err(|e| ZStudioError::render(format!("audio sync worker failed: {e}")))??;

        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "mix_audio",
                "mode": "waveform_sync",
                "reference_path": format_display_rel_path(&ref_resolved, &ctx.workspace_dir, &ctx.hub_dir, ref_raw),
                "target_path": format_display_rel_path(&tgt_resolved, &ctx.workspace_dir, &ctx.hub_dir, sync_raw),
                "sync": sync,
            })
            .to_string(),
        ));
    }

    let sample_rate = args
        .get("sample_rate")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(BROADCAST_SAMPLE_RATE);
    let duration_sec = args.get("duration_sec").and_then(Value::as_f64);
    let target_lufs = match args.get("target_lufs") {
        Some(Value::Null) => None,
        Some(v) => v.as_f64(),
        None => Some(-16.0),
    };
    let true_peak_ceiling_dbtp = args
        .get("true_peak_ceiling_dbtp")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(-1.0);
    let master_fx: Vec<AudioFxOp> = args
        .get("master_fx")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `master_fx` array: {e}"),
                "Each op must be a tagged `AudioFxOp` (`parametric_eq`, `compressor`, `gate`, `true_peak_limiter`, `speech_enhance`, `de_esser`, `de_hum`, `de_noise`, `de_reverb`, `stereo_width`).",
            )
        })?
        .unwrap_or_default();
    let buses: Vec<AudioMixBus> = args
        .get("buses")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `buses` array: {e}"),
                "Provide `buses: [{ id, gain_db, pan, fx }]`.",
            )
        })?
        .unwrap_or_default();

    let mut tracks: Vec<AudioMixTrack> = Vec::new();
    let mut stem = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("audio-mix")
        .to_string();

    if let Some(raw_tracks) = args.get("tracks").and_then(Value::as_array) {
        for (t_idx, raw_t) in raw_tracks.iter().enumerate() {
            let id = raw_t
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("track_{}", t_idx + 1));
            let bus = raw_t
                .get("bus")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let role: AudioTrackRole = raw_t
                .get("role")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid track `{id}` role: {e}"),
                        "Valid track roles: `voice`, `music`, `sfx`, `ambience`.",
                    )
                })?
                .unwrap_or_default();
            let track_fx: Vec<AudioFxOp> = raw_t
                .get("fx")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `fx` on track `{id}`: {e}"),
                        "Use valid `AudioFxOp` entries.",
                    )
                })?
                .unwrap_or_default();

            let raw_clips = raw_t
                .get("clips")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        format!("track `{id}` is missing `clips` array"),
                        "Each track requires `clips: [{ path | soundtrack, start_sec, ... }]`.",
                    )
                })?;

            let mut clips = Vec::with_capacity(raw_clips.len());
            for (c_idx, raw_c) in raw_clips.iter().enumerate() {
                let clip_duration = raw_c.get("duration_sec").and_then(Value::as_f64);
                let wav_bytes = if let Some(clip_path) = raw_c
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let (_resolved, bytes) = read_jailed_media_bytes(ctx, clip_path).await?;
                    bytes
                } else if let Some(st_name) = raw_c
                    .get("soundtrack")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let kind = SoundtrackKind::parse(st_name).ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("unknown soundtrack `{st_name}` on track `{id}` clip {c_idx}"),
                            format!("Valid soundtracks: {}", SOUNDTRACK_KINDS.join(", ")),
                        )
                    })?;
                    let dur = clip_duration.or(duration_sec).unwrap_or(6.0).clamp(0.5, 180.0);
                    let seed = (t_idx as u64)
                        .wrapping_mul(31)
                        .wrapping_add(c_idx as u64)
                        .wrapping_add(1);
                    tokio::task::spawn_blocking(move || {
                        synthesize_soundtrack_wav(kind, dur, sample_rate, seed)
                    })
                    .await
                    .map_err(|e| ZStudioError::render(format!("soundtrack synth failed: {e}")))?
                } else if let Some(sfx_name) = raw_c
                    .get("sfx")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let kind = SfxKind::parse(sfx_name).ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("unknown `sfx` `{sfx_name}` on track `{id}` clip {c_idx}"),
                            format!("Valid SFX: {}", SFX_KINDS.join(", ")),
                        )
                    })?;
                    let seed = (t_idx as u64)
                        .wrapping_mul(53)
                        .wrapping_add(c_idx as u64)
                        .wrapping_add(7);
                    tokio::task::spawn_blocking(move || {
                        let pcm = synthesize_sfx_pcm(kind, sample_rate, seed);
                        encode_mono_f32_to_wav(&pcm, sample_rate)
                    })
                    .await
                    .map_err(|e| ZStudioError::render(format!("sfx synth failed: {e}")))?
                } else {
                    return Err(ZStudioError::invalid_arg(
                        format!("track `{id}` clip {c_idx} requires `path`, `soundtrack`, or `sfx`"),
                        "Provide a workspace/`hub:` `.wav` `path`, procedural `soundtrack`, or procedural `sfx`.",
                    ));
                };

                let fade_curve: AudioFadeCurve = raw_c
                    .get("fade_curve")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|e| {
                        ZStudioError::invalid_arg(
                            format!("invalid `fade_curve` on track `{id}` clip {c_idx}: {e}"),
                            "Valid fade curves: `constant_gain`, `constant_power`, `exponential`.",
                        )
                    })?
                    .unwrap_or_default();
                let clip_fx: Vec<AudioFxOp> = raw_c
                    .get("fx")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|e| {
                        ZStudioError::invalid_arg(
                            format!("invalid clip `fx` on track `{id}` clip {c_idx}: {e}"),
                            "Use valid `AudioFxOp` entries.",
                        )
                    })?
                    .unwrap_or_default();

                clips.push(AudioMixClip {
                    wav_bytes,
                    start_sec: raw_c.get("start_sec").and_then(Value::as_f64).unwrap_or(0.0),
                    source_in_sec: raw_c
                        .get("source_in_sec")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                    duration_sec: clip_duration,
                    gain_db: raw_c.get("gain_db").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    pan: raw_c.get("pan").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    speed: raw_c.get("speed").and_then(Value::as_f64).unwrap_or(1.0),
                    maintain_pitch: raw_c
                        .get("maintain_pitch")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    fade_in_sec: raw_c
                        .get("fade_in_sec")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0) as f32,
                    fade_out_sec: raw_c
                        .get("fade_out_sec")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0) as f32,
                    fade_curve,
                    loop_clip: raw_c
                        .get("loop_clip")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    fx: clip_fx,
                });
            }

            let gain_automation: Option<AudioAutomationCurve> = raw_t
                .get("gain_automation")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `gain_automation` on tracks[{t_idx}]: {e}"),
                        "Provide `{ points: [{ time_sec, value }] }` in dB.",
                    )
                })?;
            let pan_automation: Option<AudioAutomationCurve> = raw_t
                .get("pan_automation")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `pan_automation` on tracks[{t_idx}]: {e}"),
                        "Provide `{ points: [{ time_sec, value }] }` in `-1.0..=1.0`.",
                    )
                })?;

            tracks.push(AudioMixTrack {
                id,
                bus,
                role,
                gain_db: raw_t.get("gain_db").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                pan: raw_t.get("pan").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                gain_automation,
                pan_automation,
                latency_samples: raw_t
                    .get("latency_samples")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize,
                mute: raw_t.get("mute").and_then(Value::as_bool).unwrap_or(false),
                solo: raw_t.get("solo").and_then(Value::as_bool).unwrap_or(false),
                duck_under_voice_db: raw_t
                    .get("duck_under_voice_db")
                    .and_then(Value::as_f64)
                    .map(|v| v as f32),
                duck_sensitivity: raw_t
                    .get("duck_sensitivity")
                    .and_then(Value::as_f64)
                    .map(|v| v as f32)
                    .unwrap_or(0.5),
                duck_fade_sec: raw_t
                    .get("duck_fade_sec")
                    .and_then(Value::as_f64)
                    .map(|v| v as f32)
                    .unwrap_or(0.25),
                fx: track_fx,
                clips,
            });
        }
    } else if let Some(single_path) = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (resolved, bytes) = read_jailed_media_bytes(ctx, single_path).await?;
        if args.get("title").is_none()
            && let Some(s) = resolved.file_stem().and_then(|s| s.to_str())
        {
            stem = format!("{s}-mastered");
        }
        let strip_fx: Vec<AudioFxOp> = args
            .get("fx")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid `fx` array: {e}"),
                    "Provide valid `AudioFxOp` items.",
                )
            })?
            .unwrap_or_default();
        tracks.push(AudioMixTrack {
            id: "main".into(),
            role: AudioTrackRole::Voice,
            gain_db: args.get("gain_db").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            pan: args.get("pan").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            fx: strip_fx,
            clips: vec![AudioMixClip {
                wav_bytes: bytes,
                start_sec: 0.0,
                source_in_sec: args
                    .get("source_in_sec")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
                duration_sec,
                gain_db: 0.0,
                pan: 0.0,
                speed: args.get("speed").and_then(Value::as_f64).unwrap_or(1.0),
                maintain_pitch: args
                    .get("maintain_pitch")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                fade_in_sec: args
                    .get("fade_in_sec")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32,
                fade_out_sec: args
                    .get("fade_out_sec")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32,
                fade_curve: AudioFadeCurve::ConstantPower,
                loop_clip: false,
                fx: Vec::new(),
            }],
            ..Default::default()
        });
    }

    // Also support top-level `sfx_events` and `soundtrack` directly on `mix_audio`
    // (both standalone without `tracks`/`path` AND layered onto an existing mix).
    let parsed_sfx_events: Vec<SfxEvent> = if let Some(raw_ev) = args.get("sfx_events") {
        serde_json::from_value(raw_ev.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `sfx_events` array: {e}"),
                format!(
                    "Provide `sfx_events: [{{ kind: \"{}\", time_sec: 1.0, gain_db: -8.0 }}]`.",
                    SFX_KINDS.join("|")
                ),
            )
        })?
    } else {
        Vec::new()
    };

    if let Some(st_name) = args
        .get("soundtrack")
        .or_else(|| args.get("ambient_sound"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let kind = SoundtrackKind::parse(st_name).ok_or_else(|| {
            ZStudioError::invalid_arg(
                format!("unknown top-level `soundtrack` `{st_name}` for `mix_audio`"),
                format!("Valid soundtracks: {}", SOUNDTRACK_KINDS.join(", ")),
            )
        })?;
        let sfx_end = parsed_sfx_events
            .iter()
            .map(|ev| ev.time_sec + 1.5)
            .fold(0.0_f64, f64::max);
        let dur = duration_sec
            .unwrap_or_else(|| sfx_end.max(6.0))
            .clamp(0.5, 180.0);
        let wav_bytes = tokio::task::spawn_blocking(move || {
            synthesize_soundtrack_wav(kind, dur, sample_rate, 1)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("soundtrack synth failed: {e}")))?;
        let has_voice = tracks.iter().any(|t| matches!(t.role, AudioTrackRole::Voice));
        let st_gain_db = args
            .get("bgm_base_db")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or(if has_voice { -16.0 } else { 0.0 });
        tracks.push(AudioMixTrack {
            id: "soundtrack".into(),
            role: AudioTrackRole::Music,
            gain_db: st_gain_db,
            duck_under_voice_db: if has_voice {
                Some(
                    args.get("bgm_duck_db")
                        .and_then(Value::as_f64)
                        .map(|v| v as f32)
                        .unwrap_or(-12.0),
                )
            } else {
                None
            },
            clips: vec![AudioMixClip {
                wav_bytes,
                start_sec: 0.0,
                source_in_sec: 0.0,
                duration_sec: Some(dur),
                gain_db: 0.0,
                pan: 0.0,
                speed: 1.0,
                maintain_pitch: true,
                fade_in_sec: 0.15,
                fade_out_sec: 0.35,
                fade_curve: AudioFadeCurve::ConstantPower,
                loop_clip: false,
                fx: Vec::new(),
            }],
            ..Default::default()
        });
    }

    if !parsed_sfx_events.is_empty() {
        let sfx_clips = tokio::task::spawn_blocking(move || {
            parsed_sfx_events
                .into_iter()
                .enumerate()
                .map(|(idx, ev)| {
                    let pcm = synthesize_sfx_pcm(
                        ev.kind,
                        sample_rate,
                        (idx as u64).wrapping_mul(37).wrapping_add(11),
                    );
                    AudioMixClip {
                        wav_bytes: encode_mono_f32_to_wav(&pcm, sample_rate),
                        start_sec: ev.time_sec.max(0.0),
                        source_in_sec: 0.0,
                        duration_sec: None,
                        gain_db: ev.gain_db,
                        pan: 0.0,
                        speed: 1.0,
                        maintain_pitch: true,
                        fade_in_sec: 0.0,
                        fade_out_sec: 0.0,
                        fade_curve: AudioFadeCurve::ConstantPower,
                        loop_clip: false,
                        fx: Vec::new(),
                    }
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|e| ZStudioError::render(format!("sfx_events synth failed: {e}")))?;

        tracks.push(AudioMixTrack {
            id: "sfx".into(),
            role: AudioTrackRole::Sfx,
            clips: sfx_clips,
            ..Default::default()
        });
    }

    if tracks.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "missing `tracks`, `path`, `soundtrack`, or `sfx_events` for `mix_audio`",
            "Pass `tracks: [{ id, role, clips: [{ path | soundtrack | sfx }] }]`, single-file `path`, top-level `soundtrack`/`sfx_events`, or `path` + `sync_to_path` for waveform sync.",
        ));
    }

    let mix_spec = AudioMixSpec {
        sample_rate,
        duration_sec,
        target_lufs,
        true_peak_ceiling_dbtp,
        master_fx,
        buses,
        tracks,
    };

    let (wav_bytes, receipt) =
        tokio::task::spawn_blocking(move || render_audio_mix(&mix_spec))
            .await
            .map_err(|e| ZStudioError::render(format!("audio mix worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, "wav"));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &wav_bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let mut output = ToolOutput::ok(
        json!({
            "success": true,
            "action": "mix_audio",
            "output": display_out,
            "vault_path": vault_ref,
            "format": "wav",
            "mime_type": "audio/wav",
            "receipt": receipt,
        })
        .to_string(),
    );
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": wav_bytes.len(),
        "vision_attached": false,
    }));
    Ok(output)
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

    // Compute total duration from compiled scene durations
    let total_dur_sec: f64 = spec
        .scenes
        .iter()
        .map(|s| f64::from(s.duration_sec.unwrap_or(2.5).clamp(0.25, 30.0)))
        .sum::<f64>()
        .max(0.5);

    // Load optional BGM WAV OR synthesize a built-in pure-Rust procedural soundtrack bed!
    let bgm_wav = if let Some(bgm_raw) = args
        .get("bgm_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, bgm_raw).await?;
        Some(bytes)
    } else if let Some(st_kind) = args
        .get("soundtrack")
        .or_else(|| args.get("ambient_sound"))
        .and_then(Value::as_str)
        .and_then(SoundtrackKind::parse)
    {
        let wav = tokio::task::spawn_blocking(move || {
            synthesize_soundtrack_wav(st_kind, total_dur_sec, DEFAULT_STUDIO_AUDIO_RATE, 42)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("soundtrack synth failed: {e}")))?;
        Some(wav)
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
    jail_motion_scene3d_paths(ctx, &mut spec)?;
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

    let want_otio = args
        .get("export_otio")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let spec_for_otio = want_otio.then(|| spec.clone());

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_studio_video(&spec, fmt, encoder_mode, wav_for_render.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("zstudio video worker failed: {e}")))??;

    let mut out = finalize_video_output(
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
    .await?;

    if let Some(otio_spec) = spec_for_otio {
        attach_motion_otio_sibling(ctx, args, &mut out, &otio_spec).await;
    }
    Ok(out)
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

fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                // CGNAT 100.64.0.0/10, benchmark 198.18.0.0/15, reserved 240.0.0.0/4
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (18..=19).contains(&b))
                || a >= 240
                || a == 0
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(IpAddr::V4(mapped));
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (seg0 & 0xffc0) == 0xfec0 // deprecated site-local
        }
    }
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
    let host_raw = parsed.host_str().unwrap_or("");
    let host = host_raw
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    let blocked = host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.parse::<IpAddr>().is_ok_and(is_non_public_ip);
    if blocked {
        return Err(ZStudioError::invalid_arg(
            format!("refusing private/loopback URL host `{host}`"),
            "Provide a public website URL or pass inline `html` / jailed `path` instead.",
        ));
    }
    Ok(parsed)
}

fn public_http_client() -> std::result::Result<&'static reqwest::Client, ZStudioError> {
    static CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Zenko-ZStudio/1.0 (+https://github.com/aswin402/zenko)")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| ZStudioError::render(format!("HTTP client init failed: {e}")))
}

async fn fetch_public_html_capped(raw_url: &str) -> std::result::Result<String, ZStudioError> {
    const MAX_REDIRECTS: usize = 4;
    const MAX_HTML_BYTES: usize = 512 * 1024;
    let client = public_http_client()?;
    let mut current = validate_public_http_url(raw_url)?;
    let mut resp = None;
    for _ in 0..=MAX_REDIRECTS {
        let r = client
            .get(current.clone())
            .send()
            .await
            .map_err(|e| ZStudioError::render(format!("failed to fetch URL: {e}")))?;
        if r.status().is_redirection() {
            let loc = r
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| ZStudioError::render("HTTP redirect missing Location header"))?;
            let next = current
                .join(loc)
                .map_err(|e| ZStudioError::render(format!("invalid redirect URL: {e}")))?;
            current = validate_public_http_url(next.as_str())?;
            continue;
        }
        resp = Some(r);
        break;
    }
    let mut resp = resp.ok_or_else(|| ZStudioError::render("too many HTTP redirects"))?;
    if !resp.status().is_success() {
        return Err(ZStudioError::render(format!(
            "URL returned HTTP {}",
            resp.status()
        )));
    }
    let mut buf = Vec::with_capacity(16 * 1024);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| ZStudioError::render(format!("failed reading HTTP body: {e}")))?
    {
        let remaining = MAX_HTML_BYTES.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        if buf.len() >= MAX_HTML_BYTES {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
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
    // Support inspecting an existing rendered video/GIF file (`path` or `video_path`) as a
    // visual QA 2x2 contact sheet PNG auto-attached to multimodal vision.
    if let Some(raw_media) = args
        .get("video_path")
        .or_else(|| args.get("path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            raw_media,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`path` rejected: {e}"),
                "Provide a valid relative workspace or `hub:` path to an `.mp4`, `.webm`, `.gif`, or `.png` file.",
            )
        })?;
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            let meta = tokio::fs::metadata(&resolved).await?;
            let bytes = meta.len() as usize;
            let attach_preview = args
                .get("attach_preview")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vision_attached =
                attach_preview && bytes > 0 && bytes <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
            let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_media);
            let mut out = ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "snapshot_frames",
                    "source": display,
                    "output": display,
                    "count": 1,
                    "bytes": bytes,
                })
                .to_string(),
            );
            out.metadata = Some(json!({
                "path": resolved.display().to_string(),
                "bytes": bytes,
                "vision_attached": vision_attached,
            }));
            return Ok(out);
        }
        if matches!(ext.as_str(), "mp4" | "webm" | "gif" | "mov" | "mkv" | "apng") {
            let explicit_cols = args.get("cols").and_then(Value::as_u64).map(|v| v.clamp(1, 4) as usize);
            let explicit_rows = args.get("rows").and_then(Value::as_u64).map(|v| v.clamp(1, 4) as usize);
            let requested_at_sec: Vec<f64> = args
                .get("at_sec")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_f64)
                        .filter(|t| t.is_finite() && *t >= 0.0)
                        .take(16)
                        .collect()
                })
                .unwrap_or_default();

            let probe_path_str = resolved.display().to_string();
            let probed_dur = tokio::task::spawn_blocking(move || {
                probe_media_metadata(&probe_path_str)
                    .ok()
                    .and_then(|r| r.duration_sec)
            })
            .await
            .ok()
            .flatten();

            let timestamps: Vec<f64> = if !requested_at_sec.is_empty() {
                let max_t = probed_dur.map(|d| (d - 0.04).max(0.0));
                requested_at_sec
                    .into_iter()
                    .map(|t| match max_t {
                        Some(m) => t.clamp(0.0, m),
                        None => t.max(0.0),
                    })
                    .collect()
            } else {
                let default_n = (explicit_cols.unwrap_or(2) * explicit_rows.unwrap_or(2)).clamp(1, 16);
                match probed_dur {
                    Some(dur) if dur > 0.1 => {
                        if default_n == 1 {
                            vec![dur * 0.5]
                        } else {
                            let start = dur * 0.08;
                            let span = (dur * 0.84).max(0.01);
                            let denom = (default_n - 1) as f64;
                            (0..default_n)
                                .map(|i| start + span * ((i as f64) / denom))
                                .collect()
                        }
                    }
                    _ => Vec::new(),
                }
            };

            let (cols, rows) = match (explicit_cols, explicit_rows) {
                (Some(c), Some(r)) => (c, r),
                (Some(c), None) => {
                    let n = timestamps.len().max(c);
                    (c, n.div_ceil(c).clamp(1, 4))
                }
                (None, Some(r)) => {
                    let n = timestamps.len().max(r);
                    (n.div_ceil(r).clamp(1, 4), r)
                }
                (None, None) => match timestamps.len() {
                    1 => (1, 1),
                    2 => (2, 1),
                    3 => (3, 1),
                    4 | 0 => (2, 2),
                    n => {
                        let c = (n as f64).sqrt().ceil().clamp(1.0, 4.0) as usize;
                        (c, n.div_ceil(c).clamp(1, 4))
                    }
                },
            };

            let stem = resolved
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(&format!("{stem}-frames"), "png"));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            if let Some(parent) = out_path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }

            let mut extracted_frames: Vec<Vec<u8>> = Vec::with_capacity(timestamps.len());
            let mut sampled_times: Vec<f64> = Vec::with_capacity(timestamps.len());
            for &ts in &timestamps {
                let mut frame_png: Option<Vec<u8>> = None;
                for candidate in [ts, (ts - 0.12).max(0.0), 0.0] {
                    let output = tokio::process::Command::new("ffmpeg")
                        .args(["-v", "error", "-ss", &format!("{candidate:.3}"), "-i"])
                        .arg(&resolved)
                        .args([
                            "-frames:v",
                            "1",
                            "-vf",
                            "scale=480:-2:force_original_aspect_ratio=decrease",
                            "-f",
                            "image2pipe",
                            "-vcodec",
                            "png",
                            "-",
                        ])
                        .output()
                        .await
                        .map_err(|e| {
                            ZStudioError::render(format!("ffmpeg video frame extraction failed: {e}"))
                        })?;
                    if output.status.success() && !output.stdout.is_empty() {
                        frame_png = Some(output.stdout);
                        sampled_times.push((candidate * 1000.0).round() / 1000.0);
                        break;
                    }
                    if candidate <= 0.0 {
                        break;
                    }
                }
                if let Some(bytes) = frame_png {
                    extracted_frames.push(bytes);
                }
            }

            let png_bytes = if !extracted_frames.is_empty() {
                let grid_cols = cols;
                let grid_rows = rows;
                let sheet_png = tokio::task::spawn_blocking(move || {
                    let mut pixmaps = Vec::with_capacity(extracted_frames.len());
                    for raw_png in &extracted_frames {
                        let img = decode_image_rgba(raw_png)?;
                        pixmaps.push(rgba8_to_premul_pixmap(
                            img.width,
                            img.height,
                            &img.pixels,
                            img.width,
                            img.height,
                        )?);
                    }
                    compose_pixmaps_contact_sheet_grid_png(&pixmaps, grid_cols, grid_rows)
                })
                .await
                .map_err(|e| ZStudioError::render(format!("contact sheet stitch failed: {e}")))??;
                tokio::fs::write(&out_path, &sheet_png).await?;
                sheet_png
            } else {
                // Fallback when ffprobe couldn't determine duration and no `at_sec` was passed
                let vf_fb = format!(
                    "scale=480:-2:force_original_aspect_ratio=decrease,tile={cols}x{rows}:padding=4:margin=4:color=0x18181c"
                );
                let fb = tokio::process::Command::new("ffmpeg")
                    .args(["-y", "-v", "error", "-i"])
                    .arg(&resolved)
                    .args(["-vf", &vf_fb, "-frames:v", "1"])
                    .arg(&out_path)
                    .status()
                    .await
                    .map_err(|e| {
                        ZStudioError::render(format!("ffmpeg fallback frame extraction failed: {e}"))
                    })?;
                if !fb.success() || !out_path.exists() {
                    return Err(ZStudioError::render(format!(
                        "could not extract visual contact sheet from `{raw_media}`"
                    )));
                }
                tokio::fs::read(&out_path).await?
            };
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &png_bytes).await?;
            let display = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
            let attach_preview = args
                .get("attach_preview")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vision_attached =
                attach_preview && !png_bytes.is_empty() && png_bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
            let mut out = ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "snapshot_frames",
                    "source": raw_media,
                    "output": display,
                    "vault_path": vault_ref,
                    "cols": cols,
                    "rows": rows,
                    "timestamps_sec": sampled_times,
                    "duration_sec": probed_dur,
                    "bytes": png_bytes.len(),
                })
                .to_string(),
            );
            out.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": png_bytes.len(),
                "vision_attached": vision_attached,
            }));
            return Ok(out);
        }
    }

    let mut spec = parse_motion_spec(args)?;
    jail_motion_scene3d_paths(ctx, &mut spec)?;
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

#[derive(Debug, Clone, Copy)]
enum HtmlTargetKind {
    Still(StudioImageFormat),
    Anim(StudioAnimFormat),
    Video(StudioVideoFormat),
}

impl HtmlTargetKind {
    fn is_vector(self) -> bool {
        matches!(
            self,
            Self::Still(StudioImageFormat::Svg | StudioImageFormat::Pdf)
                | Self::Anim(StudioAnimFormat::AnimatedSvg | StudioAnimFormat::Lottie)
        )
    }
}

fn resolve_html_target(args: &Value, is_multi_frame_hint: bool) -> HtmlTargetKind {
    let raw = args
        .get("format")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .or_else(|| {
            args.get("output")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
                .map(|s| s.trim().to_ascii_lowercase())
        });
    match raw.as_deref() {
        Some("svg") => HtmlTargetKind::Still(StudioImageFormat::Svg),
        Some("pdf") => HtmlTargetKind::Still(StudioImageFormat::Pdf),
        Some("png") => HtmlTargetKind::Still(StudioImageFormat::Png),
        Some("webp") => {
            if is_multi_frame_hint {
                HtmlTargetKind::Anim(StudioAnimFormat::Webp)
            } else {
                HtmlTargetKind::Still(StudioImageFormat::Webp)
            }
        }
        Some("gif") => HtmlTargetKind::Anim(StudioAnimFormat::Gif),
        Some("apng") => HtmlTargetKind::Anim(StudioAnimFormat::Apng),
        Some("animated_svg" | "asvg") => HtmlTargetKind::Anim(StudioAnimFormat::AnimatedSvg),
        Some("lottie" | "lottie_json" | "bodymovin") => {
            HtmlTargetKind::Anim(StudioAnimFormat::Lottie)
        }
        Some("mp4" | "m4v") => HtmlTargetKind::Video(StudioVideoFormat::Mp4),
        Some("webm") => HtmlTargetKind::Video(StudioVideoFormat::Webm),
        _ => {
            if is_multi_frame_hint {
                HtmlTargetKind::Video(StudioVideoFormat::Mp4)
            } else {
                HtmlTargetKind::Still(StudioImageFormat::Png)
            }
        }
    }
}

fn resolve_html_target_dims(args: &Value) -> (u32, u32) {
    let preset = args
        .get("preset")
        .and_then(Value::as_str)
        .and_then(resolve_canvas_preset);
    let w = args
        .get("width")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .or_else(|| preset.map(|p| p.width))
        .unwrap_or(1200)
        .clamp(64, 4096);
    let h = args
        .get("height")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .or_else(|| preset.map(|p| p.height))
        .unwrap_or(630)
        .clamp(64, 4096);
    (w, h)
}

const BROWSER_CAPTURE_MAX_FRAMES: u32 = 240;

async fn capture_html_frames_via_browser(
    browser: &zenko_browser::BrowserManager,
    wrapped_html: String,
    width: u32,
    height: u32,
    fps: u16,
    frame_count: u32,
) -> std::result::Result<Vec<Vec<u8>>, ZStudioError> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| ZStudioError::render(format!("ephemeral loopback bind failed: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| ZStudioError::render(format!("ephemeral loopback addr failed: {e}")))?
        .port();

    let body = wrapped_html.into_bytes();
    let mut http_resp = Vec::with_capacity(body.len() + 160);
    http_resp.extend_from_slice(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    );
    http_resp.extend_from_slice(&body);
    let resp_arc = Arc::new(http_resp);

    let server_task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let resp = resp_arc.clone();
            tokio::spawn(async move {
                let mut req_buf = [0u8; 2048];
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(750),
                    stream.read(&mut req_buf),
                )
                .await;
                let _ = stream.write_all(&resp).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    let local_url = format!("http://127.0.0.1:{port}/index.html");
    let ws_name = "zstudio";

    let open_res = browser
        .open(
            Some(BrowserDisplayMode::Headless),
            None,
            None,
            None,
            Some((width, height)),
            None,
        )
        .await;
    if let Err(err) = open_res {
        server_task.abort();
        return Err(ZStudioError::render(format!(
            "zenko-browser headless launch failed: {err}"
        )));
    }

    let _ = browser
        .emulate(
            &BrowserEmulateSpec {
                viewport_width: Some(width),
                viewport_height: Some(height),
                device_scale_factor: Some(1.0),
                ..Default::default()
            },
            Some(ws_name),
        )
        .await;

    let nav_res = browser
        .navigate(&local_url, true, Some(ws_name), true)
        .await;
    let (_final_url, _title, tab_info) = match nav_res {
        Ok(tuple) => tuple,
        Err(err) => {
            server_task.abort();
            return Err(ZStudioError::render(format!(
                "zenko-browser loopback capture blocked or failed (ensure `[browser].allow_localhost = true`): {err}"
            )));
        }
    };

    tokio::time::sleep(std::time::Duration::from_millis(120)).await;

    let safe_frames = frame_count.clamp(1, BROWSER_CAPTURE_MAX_FRAMES.min(MAX_ANIM_FRAMES));
    let safe_fps = fps.clamp(1, 60);
    let mut captured: Vec<Vec<u8>> = Vec::with_capacity(safe_frames as usize);
    let mut capture_err: Option<ZStudioError> = None;

    for idx in 0..safe_frames {
        let t_sec = f64::from(idx) / f64::from(safe_fps);
        let seek_js = format!(
            "window.__zenkoSeek && window.__zenkoSeek({t_sec:.5}, {idx}, {safe_fps})"
        );
        let _ = browser.eval_js(&seek_js, Some(ws_name)).await;
        if safe_frames > 1 {
            tokio::time::sleep(std::time::Duration::from_millis(16)).await;
        }
        match browser.screenshot(false, false, Some(ws_name)).await {
            Ok((png_bytes, _, _, _)) => captured.push(png_bytes),
            Err(err) => {
                capture_err = Some(ZStudioError::render(format!(
                    "zenko-browser screenshot failed at frame {idx}: {err}"
                )));
                break;
            }
        }
    }

    let _ = browser.close_tab(Some(&tab_info.id)).await;
    server_task.abort();

    if let Some(err) = capture_err {
        return Err(err);
    }
    if captured.is_empty() {
        return Err(ZStudioError::render(
            "zenko-browser capture yielded 0 frames",
        ));
    }
    Ok(captured)
}

#[inline(never)]
async fn handle_render_html(
    ctx: &ToolContext,
    browser: Option<&zenko_browser::BrowserManager>,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let (html_text, default_stem) = if let Some(inline_html) = args
        .get("html")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        (
            inline_html.to_string(),
            args.get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("html-render")
                .to_string(),
        )
    } else if let Some(raw_path) = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
        let stem = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("html-render")
            .to_string();
        (String::from_utf8_lossy(&bytes).into_owned(), stem)
    } else {
        return Err(ZStudioError::invalid_arg(
            "missing required `html` string or jailed `.html` `path` for `render_html`",
            "Pass `html: \"<div class='bg-[#0a0a0b] p-8'>...</div>\"` or `path: \"card.html\"`.",
        ));
    };

    let engine_mode = args
        .get("engine")
        .and_then(Value::as_str)
        .and_then(HtmlRenderEngineMode::parse)
        .unwrap_or(HtmlRenderEngineMode::Auto);
    let browser_features = detect_browser_required_features(&html_text);
    let has_scenes = html_has_scene_blocks(&html_text);
    let explicit_duration = args
        .get("duration_sec")
        .and_then(Value::as_f64)
        .map(|d| d.clamp(0.25, 30.0));
    let target = resolve_html_target(args, has_scenes || explicit_duration.is_some());

    if target.is_vector() && matches!(engine_mode, HtmlRenderEngineMode::Browser) {
        return Err(ZStudioError::invalid_arg(
            "vector SVG output is only supported by `engine: \"pure_rust\"` (or `\"auto\"`)",
            "Use `engine: \"pure_rust\"` for crisp SVG or switch `format` to `png`/`webp`/`mp4` for browser capture.",
        ));
    }

    let wants_browser = !target.is_vector()
        && match engine_mode {
            HtmlRenderEngineMode::Browser => true,
            HtmlRenderEngineMode::PureRust => false,
            HtmlRenderEngineMode::Auto => !browser_features.is_empty() && browser.is_some(),
        };

    let mut fallback_note: Option<String> = None;

    if wants_browser {
        match browser {
            Some(bm) => {
                let (width, height) = resolve_html_target_dims(args);
                let fps = args
                    .get("fps")
                    .and_then(Value::as_u64)
                    .map(|v| (v as u16).clamp(1, 30))
                    .unwrap_or(15);
                let dur_sec = explicit_duration.unwrap_or(3.0);
                let frame_count = match target {
                    HtmlTargetKind::Still(_) => 1,
                    HtmlTargetKind::Anim(_) | HtmlTargetKind::Video(_) => {
                        ((dur_sec * f64::from(fps)).round() as u32)
                            .clamp(2, BROWSER_CAPTURE_MAX_FRAMES.min(MAX_ANIM_FRAMES))
                    }
                };
                let theme = resolve_theme(
                    args.get("theme")
                        .and_then(Value::as_str)
                        .or(Some(DEFAULT_DECK_THEME_ID)),
                );
                let bg_hex = format!(
                    "#{:02x}{:02x}{:02x}",
                    theme.page_bg.r, theme.page_bg.g, theme.page_bg.b
                );
                let wrapped = wrap_html_for_browser_capture(&html_text, width, height, &bg_hex);
                match capture_html_frames_via_browser(bm, wrapped, width, height, fps, frame_count)
                    .await
                {
                    Ok(png_frames) => {
                        return finalize_browser_html_capture(
                            ctx,
                            args,
                            &default_stem,
                            target,
                            png_frames,
                            width,
                            height,
                            fps,
                            &browser_features,
                        )
                        .await;
                    }
                    Err(err) if matches!(engine_mode, HtmlRenderEngineMode::Browser) => {
                        return Err(err);
                    }
                    Err(err) => {
                        fallback_note = Some(format!(
                            "Auto-fallback to pure-Rust HTML compiler (browser capture unavailable: {err})"
                        ));
                    }
                }
            }
            None => {
                let msg = "zenko-browser runtime is not attached to this tool registry";
                if matches!(engine_mode, HtmlRenderEngineMode::Browser) {
                    return Err(ZStudioError::render(msg));
                }
                fallback_note = Some(format!("Auto-fallback to pure-Rust HTML compiler ({msg})"));
            }
        }
    }

    // ── Path A: 100% Pure-Rust HTML + CSS + Tailwind Compiler ────────────────
    let opts = HtmlCompileOptions {
        preset: args.get("preset").and_then(Value::as_str).map(ToOwned::to_owned),
        width: args.get("width").and_then(Value::as_u64).map(|v| v as u32),
        height: args.get("height").and_then(Value::as_u64).map(|v| v as u32),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        fps: args.get("fps").and_then(Value::as_u64).map(|v| v as u16),
    };

    match target {
        HtmlTargetKind::Still(fmt) => {
            let html_owned = html_text;
            let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                let canvas = compile_html_to_canvas(&html_owned, &opts)?;
                render_studio_scene(&canvas, fmt)
            })
            .await
            .map_err(|e| ZStudioError::render(format!("render_html worker failed: {e}")))??;

            let mut out = finalize_studio_artifact(
                ctx,
                args,
                "render_html",
                &default_stem,
                fmt,
                bytes,
                receipt,
            )
            .await?;
            annotate_html_engine_fields(
                &mut out,
                "pure_rust",
                &browser_features,
                fallback_note.as_deref(),
            );
            Ok(out)
        }
        HtmlTargetKind::Anim(anim_fmt) => {
            let brand = load_optional_brand_kit(ctx, args).await?;
            let html_owned = html_text;
            let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                let (mut motion, _) = compile_html_to_motion(&html_owned, &opts)?;
                if let Some(ref kit) = brand {
                    apply_brand_kit_to_motion(&mut motion, kit);
                }
                render_studio_animation(&motion, anim_fmt)
            })
            .await
            .map_err(|e| ZStudioError::render(format!("render_html animation worker failed: {e}")))??;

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

            let mut output = ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "render_html",
                    "engine_used": "pure_rust",
                    "browser_features_detected": browser_features,
                    "engine_fallback_note": fallback_note,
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
                .to_string(),
            );
            output.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": bytes.len(),
                "vision_attached": false,
            }));
            Ok(output)
        }
        HtmlTargetKind::Video(vid_fmt) => {
            let html_owned = html_text;
            let (mut motion, mut scripts) = tokio::task::spawn_blocking(move || {
                compile_html_to_motion(&html_owned, &opts)
            })
            .await
            .map_err(|e| ZStudioError::render(format!("render_html compile worker failed: {e}")))??;

            if let Some(brand) = load_optional_brand_kit(ctx, args).await? {
                apply_brand_kit_to_motion(&mut motion, &brand);
            }
            let overrides = extract_narration_overrides(args, motion.scenes.len());
            scripts.resize(motion.scenes.len(), None);
            for (slot, ov) in scripts.iter_mut().zip(overrides.into_iter()) {
                if ov.is_some() {
                    *slot = ov;
                }
            }

            let stem = motion.title.clone().unwrap_or(default_stem);
            let encoder_mode = resolve_video_encoder_mode(args);
            let voiceover = synthesize_scene_voiceover(ctx, args, &mut motion, &scripts).await;
            let (wav_for_render, srt_text) =
                prepare_audio_and_subtitles(ctx, args, &mut motion, voiceover.wav_bytes.clone())
                    .await?;

            if let Some(variants) = extract_variants_list(args) {
                let mut out = render_multi_aspect_variants(
                    ctx,
                    args,
                    "render_html",
                    &stem,
                    &motion,
                    &variants,
                    vid_fmt,
                    encoder_mode,
                    wav_for_render.as_deref(),
                    voiceover,
                )
                .await?;
                annotate_html_engine_fields(
                    &mut out,
                    "pure_rust",
                    &browser_features,
                    fallback_note.as_deref(),
                );
                return Ok(out);
            }

            let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                render_studio_video(&motion, vid_fmt, encoder_mode, wav_for_render.as_deref())
            })
            .await
            .map_err(|e| ZStudioError::render(format!("render_html video worker failed: {e}")))??;

            let mut out = finalize_video_output(
                ctx,
                args,
                "render_html",
                &stem,
                vid_fmt,
                bytes,
                receipt,
                voiceover,
                srt_text,
            )
            .await?;
            annotate_html_engine_fields(
                &mut out,
                "pure_rust",
                &browser_features,
                fallback_note.as_deref(),
            );
            Ok(out)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn finalize_browser_html_capture(
    ctx: &ToolContext,
    args: &Value,
    stem: &str,
    target: HtmlTargetKind,
    png_frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    fps: u16,
    browser_features: &[&'static str],
) -> std::result::Result<ToolOutput, ZStudioError> {
    match target {
        HtmlTargetKind::Still(fmt) => {
            let first_png = png_frames
                .into_iter()
                .next()
                .ok_or_else(|| ZStudioError::render("browser capture returned no frame"))?;
            let bytes = tokio::task::spawn_blocking(move || -> std::result::Result<Vec<u8>, ZStudioError> {
                let (pw, ph, rgba) = decode_png_to_rgba8(&first_png)?;
                match fmt {
                    StudioImageFormat::Png => {
                        if pw == width && ph == height {
                            Ok(first_png)
                        } else {
                            let pm = rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?;
                            pm.into_png()
                                .map_err(|e| ZStudioError::encode(format!("PNG encode failed: {e}")))
                        }
                    }
                    StudioImageFormat::Webp => {
                        if pw == width && ph == height {
                            encode_rgba8_to_webp(pw, ph, &rgba)
                        } else {
                            let pm = rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?;
                            let straight = zenko_zstudio::pixmap_to_straight_rgba8(&pm);
                            encode_rgba8_to_webp(width, height, &straight)
                        }
                    }
                    StudioImageFormat::Jpeg => {
                        let img = if pw == width && ph == height {
                            zenko_zstudio::RgbaImage::from_raw(pw, ph, rgba)?
                        } else {
                            let pm = rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?;
                            zenko_zstudio::RgbaImage::from_raw(
                                width,
                                height,
                                zenko_zstudio::pixmap_to_straight_rgba8(&pm),
                            )?
                        };
                        encode_jpeg_baseline(&img, None)
                    }
                    StudioImageFormat::Tiff | StudioImageFormat::Hdr => {
                        let img = if pw == width && ph == height {
                            zenko_zstudio::RgbaImage::from_raw(pw, ph, rgba)?
                        } else {
                            let pm = rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?;
                            zenko_zstudio::RgbaImage::from_raw(
                                width,
                                height,
                                zenko_zstudio::pixmap_to_straight_rgba8(&pm),
                            )?
                        };
                        let lin = LinearImageF32::from_rgba8(&img);
                        match fmt {
                            StudioImageFormat::Tiff => encode_tiff_linear(&lin, false),
                            _ => encode_hdr_rgbe(&lin),
                        }
                    }
                    StudioImageFormat::Svg | StudioImageFormat::Pdf => Err(ZStudioError::invalid_arg(
                        "vector SVG/PDF cannot be encoded from browser pixel capture",
                        "Use `engine: \"pure_rust\"`.",
                    )),
                }
            })
            .await
            .map_err(|e| ZStudioError::render(format!("browser still decode failed: {e}")))??;

            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(stem, fmt.extension()));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

            let attach_preview = args
                .get("attach_preview")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vision_attached =
                attach_preview && !bytes.is_empty() && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
            let mut output = ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "render_html",
                    "engine_used": "zenko_browser",
                    "browser_features_detected": browser_features,
                    "output": display_out,
                    "vault_path": vault_ref,
                    "format": fmt.extension(),
                    "mime_type": fmt.mime_type(),
                    "width": width,
                    "height": height,
                    "bytes": bytes.len(),
                })
                .to_string(),
            );
            output.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": bytes.len(),
                "vision_attached": vision_attached,
            }));
            Ok(output)
        }
        HtmlTargetKind::Anim(anim_fmt) => {
            let total_frames = png_frames.len() as u32;
            let bytes = tokio::task::spawn_blocking(move || -> std::result::Result<Vec<u8>, ZStudioError> {
                let mut pixmaps = Vec::with_capacity(png_frames.len());
                for png in &png_frames {
                    let (pw, ph, rgba) = decode_png_to_rgba8(png)?;
                    pixmaps.push(rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?);
                }
                match anim_fmt {
                    StudioAnimFormat::Gif => encode_pixmaps_to_gif(&pixmaps, width, height, fps),
                    StudioAnimFormat::Apng => encode_pixmaps_to_apng(&pixmaps, width, height, fps),
                    StudioAnimFormat::Webp => {
                        encode_pixmaps_to_animated_webp(&pixmaps, width, height, fps)
                    }
                    StudioAnimFormat::AnimatedSvg | StudioAnimFormat::Lottie => Err(ZStudioError::invalid_arg(
                        "vector/Lottie animation cannot be encoded from browser pixel capture",
                        "Use `engine: \"pure_rust\"`.",
                    )),
                }
            })
            .await
            .map_err(|e| ZStudioError::render(format!("browser anim encode failed: {e}")))??;

            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(stem, anim_fmt.extension()));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

            let mut output = ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "render_html",
                    "engine_used": "zenko_browser",
                    "browser_features_detected": browser_features,
                    "output": display_out,
                    "vault_path": vault_ref,
                    "format": anim_fmt.extension(),
                    "mime_type": anim_fmt.mime_type(),
                    "width": width,
                    "height": height,
                    "fps": fps,
                    "total_frames": total_frames,
                    "duration_sec": f64::from(total_frames) / f64::from(fps.max(1)),
                    "bytes": bytes.len(),
                })
                .to_string(),
            );
            output.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": bytes.len(),
                "vision_attached": false,
            }));
            Ok(output)
        }
        HtmlTargetKind::Video(vid_fmt) => {
            let total_frames = png_frames.len() as u32;
            let duration_sec = f64::from(total_frames) / f64::from(fps.max(1));
            let encoder_mode = resolve_video_encoder_mode(args);

            // Optional voiceover + BGM/procedural soundtrack + auto/explicit SFX mix for browser-captured video
            let mut voiceover = VoiceoverBuildOutcome {
                wav_bytes: None,
                voiceover_status: "disabled",
                voiceover_note: None,
            };
            let scripts = extract_narration_overrides(args, 1);
            let want_vo = args.get("voiceover").and_then(Value::as_bool).unwrap_or(false)
                || args.get("narration").is_some();
            if want_vo && let Some(spoken) = scripts.first().and_then(|o| o.as_deref()) {
                let models_root = ctx.data_dir.join("models").join("voice");
                if is_local_voice_model_installed(&models_root, VOICE_KOKORO_DEFAULT_MODEL_ID) {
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
                    let cleaned = strip_markdown_for_speech(spoken);
                    if !cleaned.trim().is_empty() {
                        match synthesize_native_tts(
                            models_root,
                            VOICE_KOKORO_DEFAULT_MODEL_ID.to_string(),
                            cleaned,
                            voice,
                            rate,
                            120,
                        )
                        .await
                        {
                            Ok(audio) => {
                                voiceover.wav_bytes = Some(audio.bytes);
                                voiceover.voiceover_status = "kokoro_local_synced";
                            }
                            Err(err) => {
                                voiceover.voiceover_status = "fallback_silent_captioned";
                                voiceover.voiceover_note =
                                    Some(format!("Kokoro TTS fallback: {err}"));
                            }
                        }
                    }
                } else {
                    voiceover.voiceover_status = "fallback_silent_captioned";
                    voiceover.voiceover_note = Some(format!(
                        "Local Kokoro TTS model `{VOICE_KOKORO_DEFAULT_MODEL_ID}` is not installed."
                    ));
                }
            }

            let bgm_wav = if let Some(bgm_raw) = args
                .get("bgm_path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (_, b) = read_jailed_media_bytes(ctx, bgm_raw).await?;
                Some(b)
            } else if let Some(st_kind) = args
                .get("soundtrack")
                .or_else(|| args.get("ambient_sound"))
                .and_then(Value::as_str)
                .and_then(SoundtrackKind::parse)
            {
                let dur = duration_sec.max(0.5);
                let wav = tokio::task::spawn_blocking(move || {
                    synthesize_soundtrack_wav(st_kind, dur, DEFAULT_STUDIO_AUDIO_RATE, 42)
                })
                .await
                .map_err(|e| ZStudioError::render(format!("soundtrack synth failed: {e}")))?;
                Some(wav)
            } else {
                None
            };
            let mut sfx: Vec<SfxEvent> = args
                .get("sfx_events")
                .and_then(|v| serde_json::from_value::<Vec<SfxEvent>>(v.clone()).ok())
                .unwrap_or_default();
            if args.get("auto_sfx").and_then(Value::as_bool).unwrap_or(false) {
                sfx.push(SfxEvent {
                    kind: SfxKind::Whoosh,
                    time_sec: 0.05,
                    gain_db: -12.0,
                });
                if duration_sec >= 2.0 {
                    sfx.push(SfxEvent {
                        kind: SfxKind::Chime,
                        time_sec: (duration_sec * 0.5).min(duration_sec - 0.5),
                        gain_db: -14.0,
                    });
                }
            }
            let vo_move = voiceover.wav_bytes.clone();
            let audio_wav = if vo_move.is_some() || bgm_wav.is_some() || !sfx.is_empty() {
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
                let mixed = tokio::task::spawn_blocking(move || {
                    mix_voice_bgm_and_sfx(
                        vo_move.as_deref(),
                        bgm_wav.as_deref(),
                        &sfx,
                        duration_sec.max(0.5),
                        bgm_base_db,
                        bgm_duck_db,
                    )
                })
                .await
                .map_err(|e| ZStudioError::render(format!("audio mix failed: {e}")))??;
                Some(mixed)
            } else {
                None
            };

            let (bytes, encoder_used, has_audio) = tokio::task::spawn_blocking(move || {
                let mut pixmaps = Vec::with_capacity(png_frames.len());
                for png in &png_frames {
                    let (pw, ph, rgba) = decode_png_to_rgba8(png)?;
                    pixmaps.push(rgba8_to_premul_pixmap(pw, ph, &rgba, width, height)?);
                }
                encode_pixmaps_to_video(
                    &pixmaps,
                    width,
                    height,
                    fps,
                    vid_fmt,
                    encoder_mode,
                    audio_wav.as_deref(),
                )
            })
            .await
            .map_err(|e| ZStudioError::render(format!("browser video encode failed: {e}")))??;

            let receipt = zenko_zstudio::StudioVideoReceipt {
                format: vid_fmt.extension().to_string(),
                encoder_used: encoder_used.to_string(),
                width,
                height,
                fps,
                total_frames,
                duration_sec,
                scene_count: 1,
                has_audio,
                bytes: bytes.len(),
            };
            let mut out = finalize_video_output(
                ctx,
                args,
                "render_html",
                stem,
                vid_fmt,
                bytes,
                receipt,
                voiceover,
                None,
            )
            .await?;
            annotate_html_engine_fields(&mut out, "zenko_browser", browser_features, None);
            Ok(out)
        }
    }
}

fn annotate_html_engine_fields(
    output: &mut ToolOutput,
    engine_used: &str,
    browser_features: &[&'static str],
    fallback_note: Option<&str>,
) {
    if let Ok(mut parsed) = serde_json::from_str::<Value>(&output.content)
        && let Some(obj) = parsed.as_object_mut()
    {
        obj.insert("engine_used".into(), json!(engine_used));
        obj.insert("browser_features_detected".into(), json!(browser_features));
        if let Some(note) = fallback_note {
            obj.insert("engine_fallback_note".into(), json!(note));
        }
        output.content = parsed.to_string();
    }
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
    let mut spec = parse_motion_spec(args)?;
    jail_motion_scene3d_paths(ctx, &mut spec)?;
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
    jail_motion_scene3d_paths(ctx, &mut spec)?;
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
        && matches!(
            fmt,
            StudioImageFormat::Png | StudioImageFormat::Webp | StudioImageFormat::Jpeg
        )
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

/// Decodes PNG (true 16-bit + 8-bit), TIFF (8/16/32f), Radiance `.hdr`, JPEG (+EXIF), WebP, or
/// GIF directly into 32-bit scene-referred linear float (`LinearImageF32`), with optional 16-bit
/// `ffmpeg` fallback for exotic formats.
async fn decode_jailed_raster_linear(
    ctx: &ToolContext,
    raw_path: &str,
) -> std::result::Result<(PathBuf, LinearImageF32), ZStudioError> {
    let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
    let bytes_clone = bytes.clone();
    let decoded = tokio::task::spawn_blocking(move || decode_image_linear_f32(&bytes_clone))
        .await
        .map_err(|e| ZStudioError::render(format!("image decode task failed: {e}")))?;
    match decoded {
        Ok(img) => Ok((resolved, img)),
        Err(native_err) => {
            if ffmpeg_is_available() {
                let out = tokio::process::Command::new("ffmpeg")
                    .args([
                        "-v",
                        "error",
                        "-i",
                        &resolved.display().to_string(),
                        "-frames:v",
                        "1",
                        "-pix_fmt",
                        "rgba64be",
                        "-f",
                        "image2pipe",
                        "-vcodec",
                        "png",
                        "-",
                    ])
                    .output()
                    .await;
                if let Ok(proc_out) = out
                    && proc_out.status.success()
                    && !proc_out.stdout.is_empty()
                {
                    let png_bytes = proc_out.stdout;
                    let img = tokio::task::spawn_blocking(move || decode_image_linear_f32(&png_bytes))
                        .await
                        .map_err(|e| ZStudioError::render(format!("ffmpeg 16-bit PNG decode failed: {e}")))??;
                    return Ok((resolved, img));
                }
            }
            Err(native_err)
        }
    }
}

/// Decodes PNG/JPEG(+EXIF)/WebP/GIF directly in pure Rust, with optional host `ffmpeg` fallback for BMP/TIFF.
async fn decode_jailed_raster_rgba(
    ctx: &ToolContext,
    raw_path: &str,
) -> std::result::Result<(PathBuf, zenko_zstudio::RgbaImage), ZStudioError> {
    let (resolved, bytes) = read_jailed_media_bytes(ctx, raw_path).await?;
    let bytes_clone = bytes.clone();
    let decoded = tokio::task::spawn_blocking(move || decode_image_rgba(&bytes_clone))
        .await
        .map_err(|e| ZStudioError::render(format!("image decode task failed: {e}")))?;
    match decoded {
        Ok(img) => Ok((resolved, img)),
        Err(native_err) => {
            // Optional fallback for JPEG/BMP/TIFF when host `ffmpeg` is available
            if ffmpeg_is_available() {
                let out = tokio::process::Command::new("ffmpeg")
                    .args([
                        "-v",
                        "error",
                        "-i",
                        &resolved.display().to_string(),
                        "-frames:v",
                        "1",
                        "-f",
                        "image2pipe",
                        "-vcodec",
                        "png",
                        "-",
                    ])
                    .output()
                    .await;
                if let Ok(proc_out) = out
                    && proc_out.status.success()
                    && !proc_out.stdout.is_empty()
                {
                    let png_bytes = proc_out.stdout;
                    let img = tokio::task::spawn_blocking(move || decode_image_rgba(&png_bytes))
                        .await
                        .map_err(|e| ZStudioError::render(format!("ffmpeg PNG decode failed: {e}")))??;
                    return Ok((resolved, img));
                }
            }
            Err(native_err)
        }
    }
}

fn parse_photo_op_item<'a>(
    ctx: &'a ToolContext,
    raw_item: &'a Value,
    idx: usize,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = std::result::Result<PhotoOp, ZStudioError>> + Send + 'a>,
> {
    Box::pin(async move {
        let item = normalize_op_tag(raw_item);
        let op_name = item
            .get("op")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();

        match op_name.as_str() {
            "overlay" | "composite" | "watermark" => {
                let ov_path = item
                    .get("path")
                    .or_else(|| item.get("source"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`overlay`) requires `path`"),
                            "Provide a jailed workspace/hub image path for the overlay layer.",
                        )
                    })?;
                let (_, overlay_img) = decode_jailed_raster_rgba(ctx, ov_path).await?;
                let x = item.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
                let y = item.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
                let opacity = item.get("opacity").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let blend_mode = item
                    .get("blend_mode")
                    .and_then(|v| serde_json::from_value::<BlendMode>(v.clone()).ok())
                    .unwrap_or(BlendMode::Normal);
                Ok(PhotoOp::CompositeOverlay {
                    overlay: overlay_img,
                    x,
                    y,
                    opacity,
                    blend_mode,
                })
            }
            "lut_cube" | "lut" => {
                let cube_text = if let Some(inline) = item
                    .get("cube_text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    inline.to_string()
                } else if let Some(lut_path) = item
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let (_, bytes) = read_jailed_media_bytes(ctx, lut_path).await?;
                    String::from_utf8(bytes).map_err(|_| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] `.cube` LUT file is not valid UTF-8"),
                            "Supply a standard ASCII/UTF-8 Adobe `.cube` 3D LUT file.",
                        )
                    })?
                } else {
                    return Err(ZStudioError::invalid_arg(
                        format!("ops[{idx}] (`lut_cube`) requires `cube_text` or `path`"),
                        "Pass inline `.cube` text in `cube_text` or a `.cube` file in `path`.",
                    ));
                };
                let strength = item.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                Ok(PhotoOp::LutCube {
                    cube_text,
                    strength,
                })
            }
            "hdr_fuse" | "hdr_merge" => {
                let raw_paths = item
                    .get("paths")
                    .or_else(|| item.get("brackets"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`hdr_fuse`) requires `paths: [...]`"),
                            "Provide 1..=7 additional exposure bracket image paths to fuse with the base `path`.",
                        )
                    })?;
                if raw_paths.is_empty() {
                    return Err(ZStudioError::invalid_arg(
                        format!("ops[{idx}] (`hdr_fuse`) `paths` must contain at least 1 bracket path"),
                        "Pass additional exposure bracket paths in `paths`.",
                    ));
                }
                let mut brackets = Vec::with_capacity(raw_paths.len().min(7));
                for b_item in raw_paths.iter().take(7) {
                    let b_path = b_item
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            ZStudioError::invalid_arg(
                                format!("ops[{idx}] (`hdr_fuse`) contains non-string bracket path"),
                                "Pass jailed string paths in `paths`.",
                            )
                        })?;
                    let (_, img) = decode_jailed_raster_rgba(ctx, b_path).await?;
                    brackets.push(img);
                }
                Ok(PhotoOp::HdrFuse { brackets })
            }
            "poisson_clone" | "seamless_clone" => {
                let src_path = item
                    .get("source_path")
                    .or_else(|| item.get("path"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`poisson_clone`) requires `path` or `source_path`"),
                            "Provide a jailed workspace/hub source patch image path to clone seamlessly.",
                        )
                    })?;
                let (_, source) = decode_jailed_raster_rgba(ctx, src_path).await?;
                let x = item.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
                let y = item.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
                let mixed_gradients = item
                    .get("mixed_gradients")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let feather_px = item.get("feather_px").and_then(Value::as_u64).unwrap_or(0) as u32;
                Ok(PhotoOp::PoissonClone {
                    source,
                    x,
                    y,
                    mixed_gradients,
                    feather_px,
                })
            }
            "focus_stack" => {
                let raw_paths = item
                    .get("paths")
                    .or_else(|| item.get("images"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`focus_stack`) requires `paths: [...]`"),
                            "Pass 1 or more additional focus-bracket image paths in `paths`.",
                        )
                    })?;
                let mut images = Vec::with_capacity(raw_paths.len().min(31));
                for p_item in raw_paths.iter().take(31) {
                    let p = p_item.as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`focus_stack`) contains non-string path"),
                            "Pass jailed string image paths in `paths`.",
                        )
                    })?;
                    let (_, img) = decode_jailed_raster_rgba(ctx, p).await?;
                    images.push(img);
                }
                let radius = item.get("radius").and_then(Value::as_u64).unwrap_or(3) as u32;
                Ok(PhotoOp::FocusStack { images, radius })
            }
            "image_stack" | "stack_mode" => {
                let raw_paths = item
                    .get("paths")
                    .or_else(|| item.get("images"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`image_stack`) requires `paths: [...]`"),
                            "Pass 1 or more additional aligned image paths in `paths`.",
                        )
                    })?;
                let mut images = Vec::with_capacity(raw_paths.len().min(31));
                for p_item in raw_paths.iter().take(31) {
                    let p = p_item.as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`image_stack`) contains non-string path"),
                            "Pass jailed string image paths in `paths`.",
                        )
                    })?;
                    let (_, img) = decode_jailed_raster_rgba(ctx, p).await?;
                    images.push(img);
                }
                let mode = item
                    .get("mode")
                    .and_then(|v| serde_json::from_value::<ImageStackMode>(v.clone()).ok())
                    .unwrap_or(ImageStackMode::Median);
                Ok(PhotoOp::ImageStack { images, mode })
            }
            "panorama_stitch" | "photomerge" => {
                let raw_paths = item
                    .get("paths")
                    .or_else(|| item.get("images"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`panorama_stitch`) requires `paths: [...]`"),
                            "Pass 1 or more overlapping tile image paths in `paths`.",
                        )
                    })?;
                let mut images = Vec::with_capacity(raw_paths.len().min(11));
                for p_item in raw_paths.iter().take(11) {
                    let p = p_item.as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`panorama_stitch`) contains non-string path"),
                            "Pass jailed string image paths in `paths`.",
                        )
                    })?;
                    let (_, img) = decode_jailed_raster_rgba(ctx, p).await?;
                    images.push(img);
                }
                let layout = item
                    .get("layout")
                    .and_then(|v| serde_json::from_value::<PanoramaLayout>(v.clone()).ok())
                    .unwrap_or(PanoramaLayout::Auto);
                Ok(PhotoOp::PanoramaStitch { images, layout })
            }
            "remove_background" | "cutout" => {
                let mut rewritten = item.clone();
                if let Some(obj) = rewritten.as_object_mut() {
                    obj.insert("op".to_string(), json!("smart_cutout"));
                }
                serde_json::from_value::<PhotoOp>(rewritten).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `smart_cutout` op at ops[{idx}]: {e}"),
                        "Check `smart_cutout` fields (`mode: subject|sky|focus_area|grabcut`, `rect`, `refine`, `replace_background`).",
                    )
                })
            }
            "content_aware_scale" => {
                let mut rewritten = item.clone();
                if let Some(obj) = rewritten.as_object_mut() {
                    obj.insert("op".to_string(), json!("seam_carve"));
                }
                serde_json::from_value::<PhotoOp>(rewritten).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `seam_carve` op at ops[{idx}]: {e}"),
                        "Pass `width`, `height`, optional `protect_subject`, `protect_skin`.",
                    )
                })
            }
            "masked_adjust" | "local_adjust" => {
                let mask_val = item.get("mask").cloned().ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        format!("ops[{idx}] (`masked_adjust`) requires `mask`"),
                        "Pass `mask: { layers: [{ kind: \"linear_gradient|radial_gradient|luminance_range|color_range|rect|polygon\", ... }] }`.",
                    )
                })?;
                let mask: MaskSpec = serde_json::from_value(mask_val).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid `mask` at ops[{idx}]: {e}"),
                        "Check `mask.layers` shape fields (`linear_gradient`, `radial_gradient`, `luminance_range`, `color_range`, `rect`, `polygon`).",
                    )
                })?;
                let sub_arr = item.get("ops").and_then(Value::as_array).ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        format!("ops[{idx}] (`masked_adjust`) requires nested `ops` array"),
                        "Pass one or more photo ops in `ops` to apply inside the mask.",
                    )
                })?;
                let mut sub_ops = Vec::with_capacity(sub_arr.len());
                for (sub_i, sub_item) in sub_arr.iter().enumerate() {
                    sub_ops.push(parse_photo_op_item(ctx, sub_item, sub_i).await?);
                }
                Ok(PhotoOp::MaskedAdjust { mask, ops: sub_ops })
            }
            "auto_color_match" | "color_match" => {
                let ref_path = item
                    .get("reference_path")
                    .or_else(|| item.get("path"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("ops[{idx}] (`auto_color_match`) requires `reference_path`"),
                            "Provide a jailed reference image path whose Oklab look should be matched.",
                        )
                    })?;
                let (_, ref_img) = decode_jailed_raster_rgba(ctx, ref_path).await?;
                let stats = extract_color_match_stats(&LinearImageF32::from_rgba8(&ref_img));
                let strength = item.get("strength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let skin_protect = item
                    .get("skin_protect")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                Ok(PhotoOp::CinemaFx {
                    fx: Box::new(CinemaFxOp::AutoColorMatch {
                        reference: stats,
                        strength,
                        skin_protect,
                    }),
                    time_sec: 0.0,
                })
            }
            "glow_halation"
            | "chromatic_aberration"
            | "digital_glitch"
            | "turbulent_displace"
            | "directional_blur"
            | "radial_zoom_blur"
            | "ultra_key"
            | "logo_cutout"
            | "hsl_secondary"
            | "light_wrap"
            | "bt2390_hdr_tone_map" => {
                let time_sec = item.get("time_sec").and_then(Value::as_f64).unwrap_or(0.0);
                let fx: CinemaFxOp = serde_json::from_value(item).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid cinema VFX op at ops[{idx}]: {e}"),
                        "Check Cinema VFX fields (`glow_halation`, `chromatic_aberration`, `digital_glitch`, `turbulent_displace`, `directional_blur`, `radial_zoom_blur`, `ultra_key`, `logo_cutout`, `hsl_secondary`, `light_wrap`, `bt2390_hdr_tone_map`).",
                    )
                })?;
                Ok(PhotoOp::CinemaFx {
                    fx: Box::new(fx),
                    time_sec,
                })
            }
            _ => serde_json::from_value::<PhotoOp>(item).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid photo op at ops[{idx}]: {e}"),
                    "Check op name and field types (`smart_cutout`, `color_to_alpha`, `content_aware_fill`, `poisson_clone`, `seam_carve`, `focus_stack`, `image_stack`, `panorama_stitch`, `auto_scan_crop`, `tone_recovery`, `hsl_mixer`, `color_wheels`, `clarity_dehaze`, `denoise`, `inpaint`, `lens_correct`, `straighten`, `resize_lanczos`, `smart_sharpen`, `pro_vignette`, `crystal_grain`, `masked_adjust`, `hdr_fuse`, `resize`, `crop`, `trim`, `rotate`, `flip`, `adjust`, `curves`, `levels`, `auto_levels`, `color_grade`, `lut_cube`, `blur`, `sharpen`, `vignette`, `grain`, `duotone`, `rounded_corners`, `border`, `chroma_key`, `overlay`).",
                )
            }),
        }
    })
}

fn jail_photo_layer_nodes(
    ctx: &ToolContext,
    nodes: &mut [PhotoLayerNode],
) -> std::result::Result<(), ZStudioError> {
    for node in nodes {
        match node {
            PhotoLayerNode::Raster { image_path, .. } => {
                if let Some(raw) = image_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let resolved = resolve_readable_path_for_session(
                        &ctx.workspace_dir,
                        &ctx.hub_dir,
                        &ctx.data_dir,
                        &ctx.session_id,
                        raw,
                        true,
                    )
                    .map_err(|e| {
                        ZStudioError::invalid_arg(
                            format!("layer image_path `{raw}` rejected: {e}"),
                            "Use a workspace or hub image path inside the session jail.",
                        )
                    })?;
                    *image_path = Some(resolved.display().to_string());
                }
            }
            PhotoLayerNode::Group { children, .. } => {
                jail_photo_layer_nodes(ctx, children)?;
            }
            _ => {}
        }
    }
    Ok(())
}

async fn handle_edit_image(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let theme_id = args.get("theme").and_then(Value::as_str);
    let theme = resolve_theme(theme_id);

    let (default_stem, source_lin) = if let Some(doc_val) = args.get("document") {
        let mut doc: PhotoDocumentSpec = serde_json::from_value(doc_val.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `document` layer graph: {e}"),
                "Provide `document: { width, height, background?, layers: [...] }`.",
            )
        })?;
        jail_photo_layer_nodes(ctx, &mut doc.layers)?;
        let stem = args
            .get("name")
            .and_then(Value::as_str)
            .map(sanitize_slug)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "layered-photo".into());
        let lin = tokio::task::spawn_blocking(move || render_photo_document(&doc, theme))
            .await
            .map_err(|e| ZStudioError::render(format!("document render worker failed: {e}")))??;
        (stem, lin)
    } else {
        let raw_path = args
            .get("path")
            .or_else(|| args.get("input"))
            .or_else(|| args.get("source"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZStudioError::invalid_arg(
                    "missing `path` (or `document`) for `edit_image`",
                    "Pass `path` pointing to an existing PNG/JPEG/WebP/TIFF/HDR/DNG image plus an `ops` array, or pass a multi-layer `document` graph.",
                )
            })?;
        let (src_path, lin) = decode_jailed_raster_linear(ctx, raw_path).await?;
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}-edited"))
            .unwrap_or_else(|| "edited-image".into());
        (stem, lin)
    };

    let raw_ops_opt = args.get("ops").and_then(Value::as_array);
    let want_detect_faces = args
        .get("detect_faces")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut parsed_ops: Vec<PhotoOp> = Vec::new();
    if let Some(raw_ops) = raw_ops_opt {
        for (idx, raw_item) in raw_ops.iter().enumerate() {
            parsed_ops.push(parse_photo_op_item(ctx, raw_item, idx).await?);
        }
    } else if args.get("document").is_none() && !want_detect_faces {
        return Err(ZStudioError::invalid_arg(
            "missing `ops` array for `edit_image`",
            format!(
                "Pass `ops: [...]` (supported: liquify, puppet_warp, perspective_warp, relight_3d, blur_gallery, shadows_highlights, retouch, smart_cutout, color_to_alpha, content_aware_fill, poisson_clone, seam_carve, focus_stack, image_stack, panorama_stitch, auto_scan_crop, tone_recovery, hsl_mixer, color_wheels, clarity_dehaze, denoise, inpaint, lens_correct, straighten, resize_lanczos, smart_sharpen, pro_vignette, crystal_grain, masked_adjust, hdr_fuse, resize, crop, trim, rotate, flip, adjust, curves, levels, auto_levels, color_grade [presets: {}], lut_cube, blur, sharpen, vignette, grain, duotone, rounded_corners, border, chroma_key, overlay [blend_modes: {}]).",
                PHOTO_LUT_PRESETS.join(", "),
                BLEND_MODE_NAMES.join(", "),
            ),
        ));
    }

    let fmt = match resolve_format(args, StudioImageFormat::Png) {
        StudioImageFormat::Webp => StudioImageFormat::Webp,
        StudioImageFormat::Jpeg => StudioImageFormat::Jpeg,
        StudioImageFormat::Tiff => StudioImageFormat::Tiff,
        StudioImageFormat::Hdr => StudioImageFormat::Hdr,
        _ => StudioImageFormat::Png,
    };
    let req_bit_depth = args.get("bit_depth").and_then(Value::as_u64);
    let bit_depth: u8 = match (fmt, req_bit_depth) {
        (StudioImageFormat::Hdr, _) | (StudioImageFormat::Tiff, Some(32)) => 32,
        (StudioImageFormat::Tiff, _) | (StudioImageFormat::Png, Some(16)) => 16,
        _ => 8,
    };
    let jpeg_quality = args
        .get("jpeg_quality")
        .and_then(Value::as_u64)
        .map(|q| q.clamp(1, 100) as u8);
    let want_scopes = args
        .get("render_scopes")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let want_lut_cube = args
        .get("export_lut_cube")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let lut_size = args
        .get("lut_size")
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let lut_title = default_stem.clone();

    let (encoded, scopes_png, baked_lut, faces_out, receipt) = tokio::task::spawn_blocking(move || {
        let (edited_lin, rcpt) = apply_photo_pipeline_f32(source_lin, &parsed_ops, theme)?;
        let bytes = match fmt {
            StudioImageFormat::Webp => edited_lin.to_rgba8().encode_webp()?,
            StudioImageFormat::Jpeg => encode_jpeg_baseline(&edited_lin.to_rgba8(), jpeg_quality)?,
            StudioImageFormat::Tiff => encode_tiff_linear(&edited_lin, bit_depth == 32)?,
            StudioImageFormat::Hdr => encode_hdr_rgbe(&edited_lin)?,
            _ if bit_depth == 16 => edited_lin.encode_png_16bit()?,
            _ => edited_lin.to_rgba8().encode_png()?,
        };
        let scopes_bytes = if want_scopes {
            Some(render_scopes_rgba(&edited_lin, 960, 320, theme).encode_png()?)
        } else {
            None
        };
        let lut_cube_str = if want_lut_cube {
            Some(bake_ops_to_cube_lut(&parsed_ops, theme, lut_size, &lut_title)?)
        } else {
            None
        };
        let detected_faces = if want_detect_faces {
            Some(detect_faces_linear(&edited_lin, 0.55))
        } else {
            None
        };
        Ok::<_, ZStudioError>((bytes, scopes_bytes, lut_cube_str, detected_faces, rcpt))
    })
    .await
    .map_err(|e| ZStudioError::render(format!("edit_image worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&default_stem, fmt.extension()));

    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &encoded).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let (scopes_display, scopes_vault) = if let Some(ref sbytes) = scopes_png {
        let scopes_rel = default_vault_output(&format!("{default_stem}-scopes"), "png");
        let scopes_path = resolve_output_path(ctx, &scopes_rel)?;
        let sv = write_output_with_vault(ctx, args, &scopes_path, sbytes).await?;
        let sd = format_display_rel_path(&scopes_path, &ctx.workspace_dir, &ctx.hub_dir, &scopes_rel);
        (Some(sd), sv)
    } else {
        (None, None)
    };

    let (lut_display, lut_vault) = if let Some(ref cube_str) = baked_lut {
        let lut_rel = default_vault_output(&format!("{default_stem}-lut"), "cube");
        let lut_path = resolve_output_path(ctx, &lut_rel)?;
        let lv = write_output_with_vault(ctx, args, &lut_path, cube_str.as_bytes()).await?;
        let ld = format_display_rel_path(&lut_path, &ctx.workspace_dir, &ctx.hub_dir, &lut_rel);
        (Some(ld), lv)
    } else {
        (None, None)
    };

    let payload = json!({
        "success": true,
        "action": "edit_image",
        "output": display_out,
        "vault_path": vault_ref,
        "format": fmt.extension(),
        "bit_depth": bit_depth,
        "mime_type": fmt.mime_type(),
        "width": receipt.width,
        "height": receipt.height,
        "bytes": encoded.len(),
        "ops_applied": receipt.ops_applied,
        "histogram_before": receipt.histogram_before,
        "histogram_after": receipt.histogram_after,
        "scopes_after": receipt.scopes_after,
        "scopes_output": scopes_display,
        "scopes_vault_path": scopes_vault,
        "lut_cube_output": lut_display,
        "lut_cube_vault_path": lut_vault,
        "faces": faces_out,
    })
    .to_string();

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut output = ToolOutput::ok(payload);
    let vision_attached = attach_preview
        && matches!(
            fmt,
            StudioImageFormat::Png | StudioImageFormat::Webp | StudioImageFormat::Jpeg
        )
        && !encoded.is_empty()
        && encoded.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    output.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": encoded.len(),
        "vision_attached": vision_attached,
    }));
    Ok(output)
}

// ── Wave 4: Patchable `.zstudio.json` Project Command Bus ────────────────────

fn zstudio_projects_dir(ctx: &ToolContext) -> PathBuf {
    ctx.hub_dir.join(HUB_SUBDIR_ZSTUDIO).join("projects")
}

fn resolve_project_path(
    ctx: &ToolContext,
    args: &Value,
    must_exist: bool,
) -> std::result::Result<(String, PathBuf), ZStudioError> {
    let raw = args
        .get("project")
        .or_else(|| args.get("path"))
        .or_else(|| args.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing `project` (slug or `.zstudio.json` path) for `patch_project`",
                "Pass `project: \"my-promo\"` or `path: \"hub:zstudio/projects/my-promo.zstudio.json\"`.",
            )
        })?;

    if raw.contains('/') || raw.contains(':') || raw.ends_with(".json") {
        let resolved = if must_exist {
            resolve_readable_path_for_session(
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &ctx.data_dir,
                &ctx.session_id,
                raw,
                true,
            )
            .map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("project path `{raw}` rejected: {e}"),
                    "Provide a valid `.zstudio.json` path inside workspace or `hub:zstudio/projects/`.",
                )
            })?
        } else {
            resolve_output_path(ctx, raw)?
        };
        let stem = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_end_matches(".zstudio"))
            .filter(|s| !s.is_empty())
            .unwrap_or("project")
            .to_string();
        Ok((stem, resolved))
    } else {
        let slug = sanitize_slug(raw);
        let rel = format!("hub:{HUB_SUBDIR_ZSTUDIO}/projects/{slug}.zstudio.json");
        let resolved = resolve_output_path(ctx, &rel)?;
        if must_exist && !resolved.exists() {
            return Err(ZStudioError::invalid_arg(
                format!("project `{slug}` not found at `{rel}`"),
                "Create it first with `patch_project` (`op: \"create\"`) or run `op: \"list\"`.",
            ));
        }
        Ok((slug, resolved))
    }
}

async fn write_project_file_atomic(
    path: &Path,
    file: &StudioProjectFile,
) -> std::result::Result<usize, ZStudioError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let is_symlink = tokio::fs::symlink_metadata(path)
        .await
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_symlink {
        return Err(ZStudioError::invalid_arg(
            "refusing to overwrite symlink project path",
            "Write `.zstudio.json` to a regular file path.",
        ));
    }
    let serialized = serde_json::to_string_pretty(file)
        .map_err(|e| ZStudioError::encode(format!("project JSON serialization failed: {e}")))?;
    let len = serialized.len();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{}.{nanos}", std::process::id()));
    let mut tmp = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .await?;
    if let Err(err) = async {
        tmp.write_all(serialized.as_bytes()).await?;
        tmp.flush().await
    }
    .await
    {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    drop(tmp);
    if let Err(err) = tokio::fs::rename(&tmp_path, path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    Ok(len)
}

async fn read_project_file(path: &Path) -> std::result::Result<StudioProjectFile, ZStudioError> {
    let meta = tokio::fs::metadata(path).await?;
    if meta.len() > MAX_DOC_FILE_BYTES {
        return Err(ZStudioError::invalid_arg(
            "project file exceeds 32 MiB limit",
            "Keep `.zstudio.json` projects under 32 MiB.",
        ));
    }
    let bytes = tokio::fs::read(path).await?;
    if bytes.len() as u64 > MAX_DOC_FILE_BYTES {
        return Err(ZStudioError::invalid_arg(
            "project file exceeds 32 MiB limit",
            "Keep `.zstudio.json` projects under 32 MiB.",
        ));
    }
    serde_json::from_slice(&bytes).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid `.zstudio.json` project file: {e}"),
            "Ensure the file was created by `zstudio` (`patch_project`).",
        )
    })
}

async fn render_project_payload(
    ctx: &ToolContext,
    args: &Value,
    file: &StudioProjectFile,
    project_display: &str,
    extra_meta: Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    match &file.project {
        StudioProjectPayload::Canvas(spec) => {
            let fmt = resolve_format(args, StudioImageFormat::Png);
            let mut spec_owned = spec.clone();
            jail_canvas_scene3d_paths(ctx, &mut spec_owned)?;
            let (bytes, receipt) =
                tokio::task::spawn_blocking(move || render_studio_scene(&spec_owned, fmt))
                    .await
                    .map_err(|e| ZStudioError::render(format!("project render failed: {e}")))??;

            let stem = spec
                .title
                .as_deref()
                .unwrap_or(&file.name)
                .to_string();
            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

            let attach_preview = args
                .get("attach_preview")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vision_attached = attach_preview
                && matches!(
                    fmt,
                    StudioImageFormat::Png | StudioImageFormat::Webp | StudioImageFormat::Jpeg
                )
                && !bytes.is_empty()
                && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;

            let mut obj = json!({
                "success": true,
                "action": "patch_project",
                "project_path": project_display,
                "project": file.name,
                "revision": file.revision,
                "rendered": true,
                "output": display_out,
                "vault_path": vault_ref,
                "format": receipt.format,
                "mime_type": fmt.mime_type(),
                "width": receipt.width,
                "height": receipt.height,
                "bytes": receipt.bytes,
                "audit": receipt.audit,
            });
            if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra_meta.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let mut out = ToolOutput::ok(obj.to_string());
            out.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": bytes.len(),
                "vision_attached": vision_attached,
            }));
            Ok(out)
        }
        StudioProjectPayload::Motion(spec) => {
            let mut motion_spec = spec.clone();
            jail_motion_scene3d_paths(ctx, &mut motion_spec)?;
            let raw_fmt = args
                .get("format")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_else(|| "mp4".into());

            if matches!(
                raw_fmt.as_str(),
                "gif" | "apng" | "webp" | "animated_svg" | "lottie"
            ) {
                let anim_fmt = match raw_fmt.as_str() {
                    "apng" => StudioAnimFormat::Apng,
                    "webp" => StudioAnimFormat::Webp,
                    "animated_svg" => StudioAnimFormat::AnimatedSvg,
                    "lottie" => StudioAnimFormat::Lottie,
                    _ => StudioAnimFormat::Gif,
                };
                let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                    render_studio_animation(&motion_spec, anim_fmt)
                })
                .await
                .map_err(|e| ZStudioError::render(format!("project anim worker failed: {e}")))??;
                let raw_out = args
                    .get("output")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| default_vault_output(&file.name, anim_fmt.extension()));
                let out_path = resolve_output_path(ctx, &raw_out)?;
                let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
                let display_out =
                    format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
                let mut obj = json!({
                    "success": true,
                    "action": "patch_project",
                    "project_path": project_display,
                    "project": file.name,
                    "revision": file.revision,
                    "rendered": true,
                    "output": display_out,
                    "vault_path": vault_ref,
                    "format": receipt.format,
                    "mime_type": anim_fmt.mime_type(),
                    "width": receipt.width,
                    "height": receipt.height,
                    "fps": receipt.fps,
                    "total_frames": receipt.total_frames,
                    "duration_sec": receipt.duration_sec,
                    "bytes": receipt.bytes,
                });
                if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra_meta.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
                let mut out = ToolOutput::ok(obj.to_string());
                out.metadata = Some(json!({
                    "path": out_path.display().to_string(),
                    "hub_path": vault_ref,
                    "bytes": bytes.len(),
                    "vision_attached": false,
                }));
                Ok(out)
            } else {
                let vfmt = resolve_video_format(args, StudioVideoFormat::Mp4);
                let encoder_mode = resolve_video_encoder_mode(args);
                let scripts = extract_narration_overrides(args, motion_spec.scenes.len());
                let voiceover =
                    synthesize_scene_voiceover(ctx, args, &mut motion_spec, &scripts).await;
                let (wav_for_render, srt_text) = prepare_audio_and_subtitles(
                    ctx,
                    args,
                    &mut motion_spec,
                    voiceover.wav_bytes.clone(),
                )
                .await?;
                let want_otio = args
                    .get("export_otio")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let otio_spec = want_otio.then(|| motion_spec.clone());
                let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                    render_studio_video(&motion_spec, vfmt, encoder_mode, wav_for_render.as_deref())
                })
                .await
                .map_err(|e| ZStudioError::render(format!("project video worker failed: {e}")))??;
                let mut out = finalize_video_output(
                    ctx,
                    args,
                    "patch_project",
                    &file.name,
                    vfmt,
                    bytes,
                    receipt,
                    voiceover,
                    srt_text,
                )
                .await?;
                if let Some(ref os) = otio_spec {
                    attach_motion_otio_sibling(ctx, args, &mut out, os).await;
                }
                if let Ok(mut parsed) = serde_json::from_str::<Value>(&out.content)
                    && let Some(dst) = parsed.as_object_mut()
                {
                    dst.insert("project_path".into(), json!(project_display));
                    dst.insert("project".into(), json!(file.name));
                    dst.insert("revision".into(), json!(file.revision));
                    dst.insert("rendered".into(), json!(true));
                    if let Some(src) = extra_meta.as_object() {
                        for (k, v) in src {
                            dst.insert(k.clone(), v.clone());
                        }
                    }
                    out.content = parsed.to_string();
                }
                Ok(out)
            }
        }
        StudioProjectPayload::Photo(spec) => {
            let (_, source_lin) = decode_jailed_raster_linear(ctx, &spec.source_path).await?;
            let theme = resolve_theme(
                args.get("theme")
                    .and_then(Value::as_str)
                    .or(spec.theme.as_deref()),
            );
            let fmt = match resolve_format(args, StudioImageFormat::Png) {
                StudioImageFormat::Webp => StudioImageFormat::Webp,
                StudioImageFormat::Jpeg => StudioImageFormat::Jpeg,
                StudioImageFormat::Tiff => StudioImageFormat::Tiff,
                StudioImageFormat::Hdr => StudioImageFormat::Hdr,
                _ => StudioImageFormat::Png,
            };
            let req_bit_depth = args.get("bit_depth").and_then(Value::as_u64);
            let bit_depth: u8 = match (fmt, req_bit_depth) {
                (StudioImageFormat::Hdr, _) | (StudioImageFormat::Tiff, Some(32)) => 32,
                (StudioImageFormat::Tiff, _) => 16,
                (StudioImageFormat::Png, Some(16)) => 16,
                (StudioImageFormat::Png, None) if spec.bit_depth_16 => 16,
                _ => 8,
            };
            let jpeg_quality = args
                .get("jpeg_quality")
                .and_then(Value::as_u64)
                .map(|q| q.clamp(1, 100) as u8);
            let want_scopes = args
                .get("render_scopes")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ops = spec.ops.clone();

            let (encoded, scopes_png, receipt) = tokio::task::spawn_blocking(move || {
                let (edited_lin, rcpt) = apply_photo_pipeline_f32(source_lin, &ops, theme)?;
                let bytes = match fmt {
                    StudioImageFormat::Webp => edited_lin.to_rgba8().encode_webp()?,
                    StudioImageFormat::Jpeg => {
                        encode_jpeg_baseline(&edited_lin.to_rgba8(), jpeg_quality)?
                    }
                    StudioImageFormat::Tiff => encode_tiff_linear(&edited_lin, bit_depth == 32)?,
                    StudioImageFormat::Hdr => encode_hdr_rgbe(&edited_lin)?,
                    _ if bit_depth == 16 => edited_lin.encode_png_16bit()?,
                    _ => edited_lin.to_rgba8().encode_png()?,
                };
                let scopes_bytes = if want_scopes {
                    Some(render_scopes_rgba(&edited_lin, 960, 320, theme).encode_png()?)
                } else {
                    None
                };
                Ok::<_, ZStudioError>((bytes, scopes_bytes, rcpt))
            })
            .await
            .map_err(|e| ZStudioError::render(format!("photo project render failed: {e}")))??;

            let stem = spec.title.as_deref().unwrap_or(&file.name).to_string();
            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &encoded).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

            let (scopes_display, scopes_vault) = if let Some(ref sbytes) = scopes_png {
                let scopes_rel = default_vault_output(&format!("{stem}-scopes"), "png");
                let scopes_path = resolve_output_path(ctx, &scopes_rel)?;
                let sv = write_output_with_vault(ctx, args, &scopes_path, sbytes).await?;
                let sd = format_display_rel_path(
                    &scopes_path,
                    &ctx.workspace_dir,
                    &ctx.hub_dir,
                    &scopes_rel,
                );
                (Some(sd), sv)
            } else {
                (None, None)
            };

            let attach_preview = args
                .get("attach_preview")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let vision_attached = attach_preview
                && matches!(
                    fmt,
                    StudioImageFormat::Png | StudioImageFormat::Webp | StudioImageFormat::Jpeg
                )
                && !encoded.is_empty()
                && encoded.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;

            let mut obj = json!({
                "success": true,
                "action": "patch_project",
                "project_path": project_display,
                "project": file.name,
                "revision": file.revision,
                "rendered": true,
                "output": display_out,
                "vault_path": vault_ref,
                "format": fmt.extension(),
                "bit_depth": bit_depth,
                "mime_type": fmt.mime_type(),
                "width": receipt.width,
                "height": receipt.height,
                "bytes": encoded.len(),
                "ops_applied": receipt.ops_applied,
                "histogram_before": receipt.histogram_before,
                "histogram_after": receipt.histogram_after,
                "scopes_after": receipt.scopes_after,
                "scopes_output": scopes_display,
                "scopes_vault_path": scopes_vault,
            });
            if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra_meta.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let mut out = ToolOutput::ok(obj.to_string());
            out.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": encoded.len(),
                "vision_attached": vision_attached,
            }));
            Ok(out)
        }
        StudioProjectPayload::Nle(nle_spec) => {
            let mut spec = nle_spec.clone();
            jail_nle_spec_paths(ctx, &mut spec)?;
            let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
            let encoder_mode = resolve_video_encoder_mode(args);
            let spec_for_worker = spec.clone();
            let (bytes, receipt) = tokio::task::spawn_blocking(move || {
                render_nle_edit(&spec_for_worker, fmt, encoder_mode, None)
            })
            .await
            .map_err(|e| ZStudioError::render(format!("NLE project render failed: {e}")))??;

            let stem = spec.title.as_deref().unwrap_or(&file.name).to_string();
            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

            let mut obj = json!({
                "success": true,
                "action": "patch_project",
                "project_path": project_display,
                "project": file.name,
                "revision": file.revision,
                "rendered": true,
                "output": display_out,
                "vault_path": vault_ref,
                "format": receipt.format,
                "mime_type": fmt.mime_type(),
                "encoder_used": receipt.encoder_used,
                "width": receipt.width,
                "height": receipt.height,
                "fps": receipt.fps,
                "clip_count": receipt.clip_count,
                "track_count": receipt.track_count,
                "overlay_count": receipt.overlay_count,
                "caption_count": receipt.caption_count,
                "duration_sec": receipt.duration_sec,
                "has_audio": receipt.has_audio,
                "bytes": receipt.bytes,
            });
            if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra_meta.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let mut out = ToolOutput::ok(obj.to_string());
            out.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": bytes.len(),
                "vision_attached": false,
            }));
            Ok(out)
        }
        StudioProjectPayload::Material(mat_spec) => {
            let preset_slug = mat_spec
                .preset
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(zenko_zstudio::MATERIAL_PRESET_NAMES[0])
                .to_string();
            let dim = mat_spec
                .size
                .unwrap_or(zenko_zstudio::DEFAULT_MATERIAL_MAP_DIM)
                .clamp(zenko_zstudio::MIN_MATERIAL_MAP_DIM, 1024);
            let seed = mat_spec.seed;
            let uv_scale = mat_spec.uv_scale.clamp(0.25, 16.0);
            let normal_scale = mat_spec.normal_scale.clamp(0.0, 4.0);
            let (prim_id, primitive) =
                zenko_zstudio::resolve_showcase_primitive(mat_spec.primitive.as_deref());
            let (glb_bytes, triangles, mat_name) = tokio::task::spawn_blocking(move || {
                let spec = zenko_zstudio::compile_material_preset(&preset_slug, dim, seed)
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            format!("unknown material preset `{preset_slug}`"),
                            "Use a valid procedural PBR preset name.",
                        )
                    })?;
                let baked = zenko_zstudio::cook_material_graph(&spec, None)?;
                let theme = resolve_theme(Some(DEFAULT_DECK_THEME_ID));
                let (bytes, stats) = zenko_zstudio::export_baked_material_showcase_glb(
                    &baked,
                    &primitive,
                    uv_scale,
                    normal_scale,
                    theme,
                )?;
                Ok::<_, ZStudioError>((bytes, stats.triangle_count, baked.name))
            })
            .await
            .map_err(|e| ZStudioError::render(format!("Material project render failed: {e}")))??;

            let stem = mat_spec.title.as_deref().unwrap_or(&file.name).to_string();
            let raw_out = args
                .get("output")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| default_vault_output(&stem, "glb"));
            let out_path = resolve_output_path(ctx, &raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &glb_bytes).await?;
            let display_out =
                format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
            let mut obj = json!({
                "success": true,
                "action": "patch_project",
                "project_path": project_display,
                "project": file.name,
                "revision": file.revision,
                "rendered": true,
                "output": display_out,
                "vault_path": vault_ref,
                "material": mat_name,
                "primitive": prim_id,
                "triangles": triangles,
                "bytes": glb_bytes.len(),
            });
            if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra_meta.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let mut out = ToolOutput::ok(obj.to_string());
            out.metadata = Some(json!({
                "path": out_path.display().to_string(),
                "hub_path": vault_ref,
                "bytes": glb_bytes.len(),
                "vision_attached": false,
            }));
            Ok(out)
        }
    }
}

async fn handle_patch_project(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_op = args
        .get("op")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| match raw_action.trim().to_ascii_lowercase().as_str() {
            "undo_project" => "undo".into(),
            "redo_project" => "redo".into(),
            _ if args.get("patches").and_then(Value::as_array).is_some() => "patch".into(),
            _ if args.get("scenes").is_some()
                || args.get("root").is_some()
                || args.get("layers").is_some()
                || args.get("canvas").is_some()
                || args.get("template").is_some()
                || args.get("source_path").is_some()
                || args.get("photo").is_some()
                || args.get("clips").is_some()
                || args.get("import_otio_path").is_some() =>
            {
                "create".into()
            }
            _ if args.get("project").is_some() || args.get("path").is_some() => "inspect".into(),
            _ => "list".into(),
        });

    match raw_op.as_str() {
        "list" => {
            let dir = zstudio_projects_dir(ctx);
            let mut items = Vec::new();
            if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
                while let Ok(Some(ent)) = rd.next_entry().await {
                    let p = ent.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("json") {
                        continue;
                    }
                    if let Ok(proj) = read_project_file(&p).await {
                        let summary = inspect_project(&proj);
                        let rel = format_display_rel_path(
                            &p,
                            &ctx.workspace_dir,
                            &ctx.hub_dir,
                            &p.display().to_string(),
                        );
                        items.push(json!({
                            "name": summary.name,
                            "path": rel,
                            "kind": summary.kind,
                            "revision": summary.revision,
                            "scene_count": summary.scene_count,
                            "node_ids": summary.node_ids,
                            "undo_depth": summary.undo_depth,
                        }));
                    }
                }
            }
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "list",
                    "count": items.len(),
                    "projects": items,
                })
                .to_string(),
            ))
        }
        "create" | "save" => {
            let (name, path) = resolve_project_path(ctx, args, false)?;
            let file = if args.get("source_path").is_some() || args.get("photo").is_some() {
                let photo_obj = args.get("photo").unwrap_or(args);
                let source_path = photo_obj
                    .get("source_path")
                    .or_else(|| args.get("source_path"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZStudioError::invalid_arg(
                            "missing `source_path` for `photo` project creation",
                            "Provide `source_path` pointing to a jailed workspace or `hub:` image.",
                        )
                    })?
                    .to_string();
                let mut ops = Vec::new();
                if let Some(raw_ops) = photo_obj
                    .get("ops")
                    .or_else(|| args.get("ops"))
                    .and_then(Value::as_array)
                {
                    for (idx, item) in raw_ops.iter().enumerate() {
                        ops.push(parse_photo_op_item(ctx, item, idx).await?);
                    }
                }
                let bit_depth_16 = photo_obj
                    .get("bit_depth_16")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| args.get("bit_depth").and_then(Value::as_u64) == Some(16));
                let spec = StudioPhotoSpec {
                    source_path,
                    title: photo_obj
                        .get("title")
                        .or_else(|| args.get("title"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    theme: photo_obj
                        .get("theme")
                        .or_else(|| args.get("theme"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    bit_depth_16,
                    ops,
                    document: photo_obj
                        .get("document")
                        .or_else(|| args.get("document"))
                        .and_then(|v| serde_json::from_value::<PhotoDocumentSpec>(v.clone()).ok()),
                };
                StudioProjectFile::new_photo(name.clone(), spec)
            } else if args.get("clips").is_some() || args.get("import_otio_path").is_some() {
                let spec = build_jailed_nle_spec_from_args(ctx, args).await?;
                StudioProjectFile::new_nle(name.clone(), spec)
            } else if args.get("scenes").and_then(Value::as_array).is_some() {
                let spec = parse_motion_spec(args)?;
                StudioProjectFile::new_motion(name.clone(), spec)
            } else if let Some(tpl) = args
                .get("template")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let theme = args
                    .get("theme")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let preset = args
                    .get("preset")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let canvas = compile_studio_template(tpl, args.get("data"), theme, preset)?;
                StudioProjectFile::new_canvas(name.clone(), canvas)
            } else {
                let canvas_val = if let Some(c) = args.get("canvas") {
                    c.clone()
                } else {
                    let mut v = args.clone();
                    if let Some(obj) = v.as_object_mut() {
                        for k in [
                            "action",
                            "op",
                            "project",
                            "path",
                            "name",
                            "patches",
                            "render",
                            "output",
                            "format",
                            "save_to_vault",
                            "attach_preview",
                            "export_otio",
                        ] {
                            obj.remove(k);
                        }
                    }
                    v
                };
                let canvas: StudioCanvasSpec = serde_json::from_value(canvas_val).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid canvas project spec: {e}"),
                        "Pass `root`/`layers`, `template`, `canvas`, or `scenes` (for motion projects).",
                    )
                })?;
                StudioProjectFile::new_canvas(name.clone(), canvas)
            };

            let bytes_written = write_project_file_atomic(&path, &file).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            let summary = inspect_project(&file);

            if args.get("render").and_then(Value::as_bool).unwrap_or(false) {
                return render_project_payload(
                    ctx,
                    args,
                    &file,
                    &display_proj,
                    json!({ "op": "create", "summary": summary }),
                )
                .await;
            }

            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "create",
                    "project_path": display_proj,
                    "bytes": bytes_written,
                    "summary": summary,
                })
                .to_string(),
            ))
        }
        "inspect" | "get" => {
            let (_, path) = resolve_project_path(ctx, args, true)?;
            let file = read_project_file(&path).await?;
            let summary = inspect_project(&file);
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "inspect",
                    "project_path": display_proj,
                    "summary": summary,
                })
                .to_string(),
            ))
        }
        "patch" => {
            let (_, path) = resolve_project_path(ctx, args, true)?;
            let mut file = read_project_file(&path).await?;
            let raw_patches = args
                .get("patches")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        "missing `patches` array for `patch_project` (`op: \"patch\"`)",
                        "Pass `patches: [{ op: \"set_node\", target_id: \"...\", ... }]`.",
                    )
                })?;
            let mut ops: Vec<ProjectPatchOp> = Vec::with_capacity(raw_patches.len());
            for (idx, raw_item) in raw_patches.iter().enumerate() {
                let item = normalize_op_tag(raw_item);
                let parsed: ProjectPatchOp = serde_json::from_value(item).map_err(|e| {
                    ZStudioError::invalid_arg(
                        format!("invalid patch at patches[{idx}]: {e}"),
                        "Check op name (`set_theme`, `set_title`, `set_dimensions`, `set_fps`, `set_background`, `set_node`, `replace_node`, `add_layer`, `remove_node`, `add_scene`, `remove_scene`, `update_scene`, `reorder_scenes`, `add_track`, `remove_tracks`, `add_caption`, `clear_captions`).",
                    )
                })?;
                ops.push(parsed);
            }
            let receipt = apply_project_patches(&mut file, &ops)?;
            write_project_file_atomic(&path, &file).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );

            let want_render = args.get("render").and_then(Value::as_bool).unwrap_or_else(|| {
                args.get("output").is_some() || args.get("format").is_some()
            });
            if want_render {
                return render_project_payload(
                    ctx,
                    args,
                    &file,
                    &display_proj,
                    json!({ "op": "patch", "patch_receipt": receipt }),
                )
                .await;
            }

            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "patch",
                    "project_path": display_proj,
                    "patch_receipt": receipt,
                    "summary": inspect_project(&file),
                })
                .to_string(),
            ))
        }
        "undo" => {
            let (_, path) = resolve_project_path(ctx, args, true)?;
            let mut file = read_project_file(&path).await?;
            let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(1) as usize;
            let undone = file.undo(steps)?;
            write_project_file_atomic(&path, &file).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            if args.get("render").and_then(Value::as_bool).unwrap_or(false) {
                return render_project_payload(
                    ctx,
                    args,
                    &file,
                    &display_proj,
                    json!({ "op": "undo", "steps_undone": undone }),
                )
                .await;
            }
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "undo",
                    "steps_undone": undone,
                    "project_path": display_proj,
                    "summary": inspect_project(&file),
                })
                .to_string(),
            ))
        }
        "redo" => {
            let (_, path) = resolve_project_path(ctx, args, true)?;
            let mut file = read_project_file(&path).await?;
            let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(1) as usize;
            let redone = file.redo(steps)?;
            write_project_file_atomic(&path, &file).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            if args.get("render").and_then(Value::as_bool).unwrap_or(false) {
                return render_project_payload(
                    ctx,
                    args,
                    &file,
                    &display_proj,
                    json!({ "op": "redo", "steps_redone": redone }),
                )
                .await;
            }
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "redo",
                    "steps_redone": redone,
                    "project_path": display_proj,
                    "summary": inspect_project(&file),
                })
                .to_string(),
            ))
        }
        "render" => {
            let (_, path) = resolve_project_path(ctx, args, true)?;
            let file = read_project_file(&path).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            render_project_payload(ctx, args, &file, &display_proj, json!({ "op": "render" })).await
        }
        "delete" | "remove" => {
            let (name, path) = resolve_project_path(ctx, args, true)?;
            let projects_root = zstudio_projects_dir(ctx);
            let canonical_root = tokio::fs::canonicalize(&projects_root)
                .await
                .unwrap_or(projects_root);
            let canonical_target = tokio::fs::canonicalize(&path).await.map_err(|_| {
                ZStudioError::invalid_arg(
                    format!("project `{name}` does not exist"),
                    "Run `patch_project` with `op: \"list\"` to view available projects.",
                )
            })?;
            if !canonical_target.starts_with(&canonical_root)
                || canonical_target.extension().and_then(|e| e.to_str()) != Some("json")
            {
                return Err(ZStudioError::invalid_arg(
                    "refusing to delete file outside `hub:zstudio/projects/*.json`",
                    "Pass a project slug stored under `hub:zstudio/projects/`.",
                ));
            }
            tokio::fs::remove_file(&canonical_target).await?;
            let display_proj = format_display_rel_path(
                &path,
                &ctx.workspace_dir,
                &ctx.hub_dir,
                &path.display().to_string(),
            );
            Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "patch_project",
                    "op": "delete",
                    "project": name,
                    "deleted_path": display_proj,
                })
                .to_string(),
            ))
        }
        other => Err(ZStudioError::invalid_arg(
            format!("unknown `patch_project` op `{other}`"),
            "Valid ops: `create`, `inspect`, `patch`, `undo`, `redo`, `render`, `delete`, `list`.",
        )),
    }
}

// ── Wave 4: Nonlinear Video Editor (`edit_video`) + OpenTimelineIO (.otio) ───

async fn attach_motion_otio_sibling(
    ctx: &ToolContext,
    args: &Value,
    out: &mut ToolOutput,
    spec: &StudioMotionSpec,
) {
    let Ok(mut parsed) = serde_json::from_str::<Value>(&out.content) else {
        return;
    };
    let video_path = out
        .metadata
        .as_ref()
        .and_then(|m| m.get("path"))
        .and_then(Value::as_str);
    let Some(vp) = video_path else {
        return;
    };
    let otio_path = Path::new(vp).with_extension("otio");
    let media_url = parsed.get("output").and_then(Value::as_str);
    let Ok(otio_json) = export_motion_to_otio_json(spec, media_url) else {
        return;
    };
    if write_output_with_vault(ctx, args, &otio_path, otio_json.as_bytes())
        .await
        .is_ok()
    {
        let display_otio = format_display_rel_path(
            &otio_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &otio_path.display().to_string(),
        );
        if let Some(obj) = parsed.as_object_mut() {
            obj.insert("otio_output".into(), json!(display_otio));
            out.content = parsed.to_string();
        }
    }
}

fn resolve_jailed_clip_file(
    ctx: &ToolContext,
    raw: &str,
) -> std::result::Result<String, ZStudioError> {
    let resolved = resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        raw,
        true,
    )
    .map_err(|e| {
        ZStudioError::invalid_arg(
            format!("clip/media path `{raw}` rejected: {e}"),
            "Provide a valid file inside workspace, `hub:`, or `artifact:`.",
        )
    })?;
    Ok(resolved.display().to_string())
}

fn jail_nle_grade(
    ctx: &ToolContext,
    grade: &mut NleColorGrade,
) -> std::result::Result<(), ZStudioError> {
    if let Some(ref raw_lut) = grade.lut_cube_path.clone()
        && !raw_lut.trim().is_empty()
    {
        grade.lut_cube_path = Some(resolve_jailed_clip_file(ctx, raw_lut)?);
    }
    Ok(())
}

fn jail_nle_spec_paths(
    ctx: &ToolContext,
    spec: &mut NleEditSpec,
) -> std::result::Result<(), ZStudioError> {
    for clip in &mut spec.clips {
        clip.path = resolve_jailed_clip_file(ctx, &clip.path)?;
        if let Some(ref mut g) = clip.grade {
            jail_nle_grade(ctx, g)?;
        }
    }
    for tr in &mut spec.tracks {
        for clip in &mut tr.clips {
            clip.path = resolve_jailed_clip_file(ctx, &clip.path)?;
            if let Some(ref mut g) = clip.grade {
                jail_nle_grade(ctx, g)?;
            }
        }
    }
    for ov in &mut spec.overlays {
        if let Some(ref raw_ov) = ov.path.clone()
            && !raw_ov.trim().is_empty()
        {
            ov.path = Some(resolve_jailed_clip_file(ctx, raw_ov)?);
        }
    }
    for adj in &mut spec.adjustment_clips {
        if let Some(ref mut g) = adj.grade {
            jail_nle_grade(ctx, g)?;
        }
    }
    if let Some(ref mut g) = spec.grade {
        jail_nle_grade(ctx, g)?;
    }
    Ok(())
}

async fn build_jailed_nle_spec_from_args(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<NleEditSpec, ZStudioError> {
    // Base spec: imported from `.otio` / `.edl` / `.fcpxml`, OR constructed directly from `multicam` / `clips` / `tracks` / `path`
    let mut spec = if let Some(otio_raw) = args
        .get("import_otio_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, otio_raw).await?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ZStudioError::invalid_arg(
                "`.otio` file is not valid UTF-8",
                "Provide a valid UTF-8 OpenTimelineIO JSON file.",
            )
        })?;
        import_otio_to_nle_spec(&text)?
    } else if let Some(edl_raw) = args
        .get("import_edl_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, edl_raw).await?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ZStudioError::invalid_arg(
                "`.edl` file is not valid UTF-8",
                "Provide a valid UTF-8 CMX 3600 EDL file.",
            )
        })?;
        let fps = args.get("fps").and_then(Value::as_u64).unwrap_or(24) as u16;
        import_edl_to_nle_spec(&text, fps)?
    } else if let Some(fcp_raw) = args
        .get("import_fcpxml_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, fcp_raw).await?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ZStudioError::invalid_arg(
                "`.fcpxml` file is not valid UTF-8",
                "Provide a valid UTF-8 FCPXML 1.11 file.",
            )
        })?;
        import_fcpxml_to_nle_spec(&text)?
    } else {
        NleEditSpec::default()
    };

    if let Some(mc_val) = args.get("multicam").and_then(Value::as_object) {
        let angles: Vec<MulticamAngle> = mc_val
            .get("angles")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid `multicam.angles`: {e}"),
                    "Provide `angles: [{ id, path, sync_offset_sec?, grade? }]`.",
                )
            })?
            .unwrap_or_default();
        let switches: Vec<MulticamSwitch> = mc_val
            .get("switches")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid `multicam.switches`: {e}"),
                    "Provide `switches: [{ timeline_sec, angle_id, transition_in?, transition_sec? }]`.",
                )
            })?
            .unwrap_or_default();
        let total_dur = mc_val
            .get("duration_sec")
            .and_then(Value::as_f64)
            .or_else(|| args.get("duration_sec").and_then(Value::as_f64))
            .unwrap_or(10.0);
        spec.clips = compile_multicam_to_nle_clips(&angles, &switches, total_dur)?;
    }

    if let Some(arr) = args.get("clips").and_then(Value::as_array) {
        let mut out = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let parsed: NleClip = serde_json::from_value(item.clone()).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid clip at clips[{i}]: {e}"),
                    "Each clip requires `path` and optional `start_sec`, `end_sec`, `duration_sec`, `speed`, `mute`, `volume_db`, `transition_in`, `transition_sec`, `crop`, `rotate_deg`, `flip_h`, `flip_v`, `grade`, `cinema_fx`.",
                )
            })?;
            out.push(parsed);
        }
        spec.clips = out;
    } else if spec.clips.is_empty()
        && let Some(single_path) = args
            .get("path")
            .or_else(|| args.get("input"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        let mut single = NleClip {
            path: single_path.to_string(),
            start_sec: args.get("start_sec").and_then(Value::as_f64),
            end_sec: args.get("end_sec").and_then(Value::as_f64),
            duration_sec: args.get("duration_sec").and_then(Value::as_f64),
            speed: args.get("speed").and_then(Value::as_f64).map(|v| v as f32),
            mute: args.get("mute").and_then(Value::as_bool).unwrap_or(false),
            volume_db: args.get("volume_db").and_then(Value::as_f64).map(|v| v as f32),
            rotate_deg: args.get("rotate_deg").and_then(Value::as_i64).map(|v| v as i32),
            flip_h: args.get("flip_h").and_then(Value::as_bool).unwrap_or(false),
            flip_v: args.get("flip_v").and_then(Value::as_bool).unwrap_or(false),
            ..Default::default()
        };
        if let Some(crop_val) = args.get("crop")
            && let Ok(c) = serde_json::from_value::<[u32; 4]>(crop_val.clone())
        {
            single.crop = Some(c);
        }
        spec.clips = vec![single];
    }

    if let Some(arr) = args.get("tracks").and_then(Value::as_array) {
        let mut parsed_tracks = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let tr: NleVideoTrack = serde_json::from_value(item.clone()).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid multitrack video lane at tracks[{i}]: {e}"),
                    "Each video track takes `{ id, clips, opacity, blend_mode, visible }`.",
                )
            })?;
            parsed_tracks.push(tr);
        }
        spec.tracks = parsed_tracks;
    }

    if spec.clips.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "missing `clips` array, `import_otio_path`, or `path` for NLE edit",
            "Pass `clips: [{ path: \"hub:zstudio/clip.mp4\", start_sec: 0.0, end_sec: 3.0 }]` or `import_otio_path`.",
        ));
    }

    if let Some(arr) = args.get("overlays").and_then(Value::as_array) {
        let mut out = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let ov: NleOverlay = serde_json::from_value(item.clone()).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid overlay at overlays[{i}]: {e}"),
                    "Each overlay takes `path` or `canvas`, plus `x`, `y`, `width`, `height`, `start_sec`, `end_sec`, `opacity`.",
                )
            })?;
            out.push(ov);
        }
        spec.overlays = out;
    }

    if let Some(t) = args.get("title").and_then(Value::as_str) {
        spec.title = Some(t.to_string());
    }
    if let Some(p) = args.get("preset").and_then(Value::as_str) {
        spec.preset = Some(p.to_string());
    }
    if let Some(w) = args.get("width").and_then(Value::as_u64) {
        spec.width = Some(w as u32);
    }
    if let Some(h) = args.get("height").and_then(Value::as_u64) {
        spec.height = Some(h as u32);
    }
    if let Some(fps) = args.get("fps").and_then(Value::as_u64) {
        spec.fps = Some(fps as u16);
    }
    if let Some(th) = args.get("theme").and_then(Value::as_str) {
        spec.theme = Some(th.to_string());
    }
    if let Some(g) = args
        .get("grade")
        .and_then(|v| serde_json::from_value::<NleColorGrade>(v.clone()).ok())
    {
        spec.grade = Some(g);
    }
    if let Some(style_val) = args.get("caption_style")
        && let Ok(parsed) = serde_json::from_value::<CaptionStyle>(style_val.clone())
    {
        spec.caption_style = parsed;
    }
    if let Some(ar) = args.get("auto_reframe").and_then(Value::as_bool) {
        spec.auto_reframe = ar;
    }
    if let Some(adj_val) = args.get("adjustment_clips") {
        let parsed: Vec<NleAdjustmentClip> = serde_json::from_value(adj_val.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `adjustment_clips`: {e}"),
                "Each adjustment clip takes `timeline_start_sec`, `duration_sec`, and optional `grade`, `cinema_fx`, `opacity`, `blend_mode`, `power_window`.",
            )
        })?;
        spec.adjustment_clips = parsed;
    }
    if let Some(pp_val) = args.get("proxy_policy")
        && let Ok(parsed) = serde_json::from_value::<ProxyPolicy>(pp_val.clone())
    {
        spec.proxy_policy = parsed;
    }

    if let Some(cap_val) = args.get("captions")
        && let Ok(parsed) = serde_json::from_value::<Vec<zenko_zstudio::CaptionCue>>(cap_val.clone())
    {
        spec.captions.extend(parsed);
    }
    if let Some(srt_raw) = args
        .get("srt_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (srt_resolved, srt_bytes) = read_jailed_media_bytes(ctx, srt_raw).await?;
        let text = String::from_utf8_lossy(&srt_bytes);
        let parsed = if srt_resolved
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("vtt"))
        {
            parse_vtt(&text)
        } else {
            parse_srt(&text)
        };
        spec.captions.extend(parsed);
    }

    // Apply optional non-destructive NLE edit algebra ops before jailing/rendering
    if let Some(raw_ops) = args
        .get("nle_ops")
        .or_else(|| args.get("ops"))
        .and_then(Value::as_array)
    {
        let mut edit_ops = Vec::with_capacity(raw_ops.len());
        for (i, raw_item) in raw_ops.iter().enumerate() {
            let item = normalize_op_tag(raw_item);
            let parsed: NleEditOp = serde_json::from_value(item).map_err(|e| {
                ZStudioError::invalid_arg(
                    format!("invalid NLE edit op at nle_ops[{i}]: {e}"),
                    "Valid ops: `razor_split`, `ripple_delete`, `lift_delete`, `trim_in`, `trim_out`, `roll_edit`, `slip_edit`, `slide_edit`, `speed_ramp`, `set_transition`, `insert_clip`, `reorder_clips`, `set_grade`, `add_caption`, `clear_captions`.",
                )
            })?;
            edit_ops.push(parsed);
        }
        apply_nle_edit_ops(&mut spec, &edit_ops)?;
    }

    jail_nle_spec_paths(ctx, &mut spec)?;
    Ok(spec)
}

async fn handle_probe_media(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_path = args
        .get("path")
        .or_else(|| args.get("input"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required `path` for `probe_media`",
                "Pass `path: \"hub:zstudio/clip.mp4\"` (with optional `detect_cuts: true`).",
            )
        })?;
    let jailed = resolve_jailed_clip_file(ctx, raw_path)?;
    let display = format_display_rel_path(
        Path::new(&jailed),
        &ctx.workspace_dir,
        &ctx.hub_dir,
        raw_path,
    );
    let jailed_for_probe = jailed.clone();
    let probe = tokio::task::spawn_blocking(move || probe_media_metadata(&jailed_for_probe))
        .await
        .map_err(|e| ZStudioError::render(format!("probe_media worker failed: {e}")))??;

    let want_cuts = args
        .get("detect_cuts")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let scene_cuts = if want_cuts {
        let threshold = args
            .get("cut_threshold")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or(DEFAULT_SCENE_CUT_THRESHOLD);
        let min_shot = args
            .get("min_shot_sec")
            .and_then(Value::as_f64)
            .unwrap_or(DEFAULT_MIN_SHOT_SEC);
        let report = tokio::task::spawn_blocking(move || {
            detect_scene_cuts_file(&jailed, threshold, min_shot)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("scene cut worker failed: {e}")))??;
        Some(report)
    } else {
        None
    };

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "probe_media",
            "path": display,
            "probe": probe,
            "scene_cuts": scene_cuts,
        })
        .to_string(),
    ))
}

async fn handle_edit_video(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    if args
        .get("detect_cuts")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && args.get("clips").is_none()
        && args.get("output").is_none()
    {
        return handle_probe_media(ctx, args).await;
    }

    let spec = build_jailed_nle_spec_from_args(ctx, args).await?;

    let stem = spec
        .title
        .as_deref()
        .unwrap_or("edited-video")
        .to_string();

    let raw_fmt = args
        .get("format")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    // Direct timeline interchange export mode (`.otio`, `.edl`, `.fcpxml`)
    let direct_interchange = match raw_fmt.as_str() {
        "otio" => Some(("otio", export_nle_to_otio_json(&spec)?)),
        "edl" => Some(("edl", export_nle_to_edl(&spec))),
        "fcpxml" => Some(("fcpxml", export_nle_to_fcpxml(&spec)?)),
        _ if raw_action.trim().eq_ignore_ascii_case("export_otio") => {
            Some(("otio", export_nle_to_otio_json(&spec)?))
        }
        _ => None,
    };
    if let Some((ext, payload_str)) = direct_interchange {
        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&stem, ext));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, payload_str.as_bytes()).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
        let mut out = ToolOutput::ok(
            json!({
                "success": true,
                "action": "edit_video",
                "output": display_out,
                "vault_path": vault_ref,
                "format": ext,
                "clip_count": spec.clips.len(),
                "track_count": 1 + spec.tracks.len(),
                "overlay_count": spec.overlays.len(),
                "bytes": payload_str.len(),
            })
            .to_string(),
        );
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": payload_str.len(),
            "vision_attached": false,
        }));
        return Ok(out);
    }

    // Optional soundtrack / BGM / SFX audio mix for edited video
    let est_dur = spec.estimate_duration_sec();
    let bgm_wav = if let Some(bgm_raw) = args
        .get("bgm_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (_, bytes) = read_jailed_media_bytes(ctx, bgm_raw).await?;
        Some(bytes)
    } else if let Some(st_kind) = args
        .get("soundtrack")
        .or_else(|| args.get("ambient_sound"))
        .and_then(Value::as_str)
        .and_then(SoundtrackKind::parse)
    {
        let wav = tokio::task::spawn_blocking(move || {
            synthesize_soundtrack_wav(st_kind, est_dur + 1.0, DEFAULT_STUDIO_AUDIO_RATE, 42)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("soundtrack synth failed: {e}")))?;
        Some(wav)
    } else {
        None
    };

    let sfx: Vec<SfxEvent> = args
        .get("sfx_events")
        .and_then(|v| serde_json::from_value::<Vec<SfxEvent>>(v.clone()).ok())
        .unwrap_or_default();
    let bgm_base_db = args
        .get("bgm_base_db")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(-16.0);
    let audio_wav = if bgm_wav.is_some() || !sfx.is_empty() {
        let mixed = tokio::task::spawn_blocking(move || {
            mix_voice_bgm_and_sfx(None, bgm_wav.as_deref(), &sfx, est_dur + 1.0, bgm_base_db, -12.0)
        })
        .await
        .map_err(|e| ZStudioError::render(format!("NLE audio mix failed: {e}")))??;
        Some(mixed)
    } else {
        None
    };

    let fmt = resolve_video_format(args, StudioVideoFormat::Mp4);
    let encoder_mode = resolve_video_encoder_mode(args);
    let spec_for_worker = spec.clone();

    let (bytes, receipt) = tokio::task::spawn_blocking(move || {
        render_nle_edit(&spec_for_worker, fmt, encoder_mode, audio_wav.as_deref())
    })
    .await
    .map_err(|e| ZStudioError::render(format!("edit_video worker failed: {e}")))??;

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

    let otio_display = if args
        .get("export_otio")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && let Ok(otio_json) = export_nle_to_otio_json(&spec)
    {
        let otio_path = out_path.with_extension("otio");
        let _ = write_output_with_vault(ctx, args, &otio_path, otio_json.as_bytes()).await;
        Some(format_display_rel_path(
            &otio_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &otio_path.display().to_string(),
        ))
    } else {
        None
    };

    let edl_display = if args
        .get("export_edl")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let edl = export_nle_to_edl(&spec);
        let edl_path = out_path.with_extension("edl");
        let _ = write_output_with_vault(ctx, args, &edl_path, edl.as_bytes()).await;
        Some(format_display_rel_path(
            &edl_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &edl_path.display().to_string(),
        ))
    } else {
        None
    };

    let fcpxml_display = if args
        .get("export_fcpxml")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && let Ok(xml) = export_nle_to_fcpxml(&spec)
    {
        let xml_path = out_path.with_extension("fcpxml");
        let _ = write_output_with_vault(ctx, args, &xml_path, xml.as_bytes()).await;
        Some(format_display_rel_path(
            &xml_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &xml_path.display().to_string(),
        ))
    } else {
        None
    };

    let srt_display = if args.get("export_srt").and_then(Value::as_bool).unwrap_or(false)
        && !spec.captions.is_empty()
    {
        let srt = serialize_srt(&spec.captions);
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
        "action": "edit_video",
        "output": display_out,
        "vault_path": vault_ref,
        "otio_output": otio_display,
        "edl_output": edl_display,
        "fcpxml_output": fcpxml_display,
        "srt_output": srt_display,
        "format": receipt.format,
        "mime_type": fmt.mime_type(),
        "encoder_used": receipt.encoder_used,
        "width": receipt.width,
        "height": receipt.height,
        "fps": receipt.fps,
        "clip_count": receipt.clip_count,
        "track_count": receipt.track_count,
        "overlay_count": receipt.overlay_count,
        "caption_count": receipt.caption_count,
        "duration_sec": receipt.duration_sec,
        "has_audio": receipt.has_audio,
        "bytes": receipt.bytes,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": false,
    }));
    Ok(out)
}

/// Standalone local TTS voiceover generator (`synthesize_voice`): writes `.wav` + optional `.srt`
/// and returns a deterministic per-frame lip-sync `mouth_open_per_frame` envelope with zero dummy videos.
async fn handle_synthesize_voice(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let raw_text = args
        .get("text")
        .and_then(Value::as_str)
        .or_else(|| args.get("narration").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "missing required parameter `text` (or `narration`) for `synthesize_voice`",
                "Pass `text: \"Hello world...\"` to synthesize a standalone WAV voiceover + SRT + lip-sync envelope.",
            )
        })?;
    let cleaned = strip_markdown_for_speech(raw_text);
    let spoken = cleaned.trim();
    if spoken.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "voiceover text is empty after stripping markdown",
            "Provide speakable text in `text`.",
        ));
    }

    let models_root = ctx.data_dir.join("models").join("voice");
    let model_id = args
        .get("model_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(VOICE_KOKORO_DEFAULT_MODEL_ID)
        .to_string();
    if !is_local_voice_model_installed(&models_root, &model_id) {
        return Err(ZStudioError::invalid_arg(
            format!(
                "local TTS model `{model_id}` is not installed under `{}`",
                models_root.display()
            ),
            "Install Kokoro or another local TTS model in Zenko Voice Settings.",
        ));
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
    let fps = args
        .get("fps")
        .and_then(Value::as_u64)
        .map(|v| (v as u16).clamp(1, 60))
        .unwrap_or(24);

    let audio = synthesize_native_tts(
        models_root,
        model_id.clone(),
        spoken.to_string(),
        voice.clone(),
        rate,
        120,
    )
    .await
    .map_err(|e| ZStudioError::render(format!("local TTS synthesis failed: {e}")))?;

    let wav_bytes = audio.bytes;
    let decoded = decode_wav_mono_f32(&wav_bytes)?;
    let env = AudioEnvelopeCurve::from_audio(&decoded, fps);
    let duration_sec = env.duration_sec;
    let captions = split_text_to_caption_cues(spoken, duration_sec.max(0.25) as f32);

    let stem = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("voiceover");
    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(stem, "wav"));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &wav_bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let export_srt = args
        .get("export_srt")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let srt_output = if export_srt && !captions.is_empty() {
        let srt = serialize_srt(&captions);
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

    let mouth_rounded: Vec<f32> = env
        .mouth_open_per_frame
        .iter()
        .map(|&v| (v * 1000.0).round() / 1000.0)
        .collect();

    let payload = json!({
        "success": true,
        "action": "synthesize_voice",
        "output": display_out,
        "vault_path": vault_ref,
        "srt_output": srt_output,
        "format": "wav",
        "mime_type": "audio/wav",
        "model_id": model_id,
        "voice": voice,
        "sample_rate": decoded.sample_rate,
        "duration_sec": (duration_sec * 1000.0).round() / 1000.0,
        "fps": fps,
        "peak_rms": (env.peak_rms * 10000.0).round() / 10000.0,
        "caption_count": captions.len(),
        "captions": captions,
        "mouth_open_per_frame": mouth_rounded,
        "bytes": wav_bytes.len(),
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": wav_bytes.len(),
        "vision_attached": false,
    }));
    Ok(out)
}

/// Declarative key tables for normalizing shorthand `Object3D` JSON into canonical `Scene3DSpec`
/// (zero regex, zero ad-hoc `if/else` ladders).
const OBJECT3D_WRAPPER_KEYS: &[&str] = &[
    "id",
    "geometry",
    "material",
    "position",
    "pivot",
    "rotation_deg",
    "scale",
    "spin_deg_per_sec",
    "bob_amp",
    "bob_freq",
    "bob_phase",
    "sway_deg",
    "sway_freq",
    "keyframes",
    "loop_mode",
    "pattern_linear",
    "pattern_radial",
    "instances",
    "scatter",
    "skeleton",
    "skin_weights",
    "morph_targets",
    "morph_weights",
    "lod_levels",
    "texture_stack",
    "visible",
    "children",
];

const MATERIAL3D_SHORTHAND_KEYS: &[&str] = &[
    "color",
    "secondary_color",
    "metallic",
    "roughness",
    "emissive",
    "emissive_strength",
    "opacity",
    "clearcoat",
    "clearcoat_roughness",
    "rim_strength",
    "flat_shading",
    "double_sided",
    "texture",
    "texture_scale",
    "ior",
    "transmission",
    "thickness",
    "attenuation_color",
    "attenuation_distance",
    "dispersion",
    "anisotropy",
    "anisotropy_rotation_deg",
    "specular_intensity",
    "specular_color",
    "sheen",
    "sheen_roughness",
    "sheen_color",
    "iridescence",
    "iridescence_ior",
    "iridescence_thickness_nm",
    "subsurface",
    "subsurface_color",
    "bump_strength",
    "triplanar",
    "alpha_cutoff",
    "shadow_catcher",
    "unlit",
    "base_color_map_path",
    "normal_map_path",
    "normal_scale",
    "metallic_roughness_map_path",
    "roughness_map_path",
    "metallic_map_path",
    "ao_map_path",
    "emissive_map_path",
    "height_map_path",
    "height_scale",
    "uv_transform",
    "material_preset",
    "material_graph",
    "material_seed",
    "material_size",
];

fn normalize_object3d_shorthand(obj: &mut Value) {
    let Some(map) = obj.as_object_mut() else {
        return;
    };
    if !map.contains_key("id")
        && let Some(name) = map.remove("name")
    {
        map.insert("id".into(), name);
    }
    if let Some(children) = map.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            normalize_object3d_shorthand(ch);
        }
    }

    // Lift top-level material shorthand (`color`, `metallic`, `roughness`, etc.) into `material`
    if !map.contains_key("material") {
        let mut mat_map = serde_json::Map::new();
        for &mk in MATERIAL3D_SHORTHAND_KEYS {
            if let Some(v) = map.remove(mk) {
                mat_map.insert(mk.into(), v);
            }
        }
        if !mat_map.is_empty() {
            map.insert("material".into(), Value::Object(mat_map));
        }
    }

    // Lift top-level primitive shorthand (`kind` or `type` + shape params) into `geometry`
    if !map.contains_key("geometry")
        && (map.contains_key("kind") || map.contains_key("type"))
    {
        let mut geom_map = serde_json::Map::new();
        if let Some(kind_v) = map.remove("kind").or_else(|| map.remove("type")) {
            geom_map.insert("kind".into(), kind_v);
        }
        let extra_keys: Vec<String> = map
            .keys()
            .filter(|k| !OBJECT3D_WRAPPER_KEYS.contains(&k.as_str()))
            .cloned()
            .collect();
        for ek in extra_keys {
            if let Some(v) = map.remove(&ek) {
                geom_map.insert(ek, v);
            }
        }
        map.insert("geometry".into(), Value::Object(geom_map));
    }
}

fn normalize_scene3d_value(scene_val: &mut Value, top_args: &Value) {
    let Some(map) = scene_val.as_object_mut() else {
        return;
    };
    if let Some(objs) = map.get_mut("objects").and_then(Value::as_array_mut) {
        for obj in objs {
            normalize_object3d_shorthand(obj);
        }
    }
    // Map `background: { color: "#..." }` into `background_top`/`background_bottom` when omitted.
    if !map.contains_key("background_top")
        && let Some(bg_col) = top_args
            .get("background")
            .and_then(|b| b.get("color").or_else(|| b.get("from")))
            .and_then(Value::as_str)
    {
        map.insert("background_top".into(), Value::String(bg_col.to_string()));
        if !map.contains_key("background_bottom") {
            let bot = top_args
                .get("background")
                .and_then(|b| b.get("to"))
                .and_then(Value::as_str)
                .unwrap_or(bg_col);
            map.insert("background_bottom".into(), Value::String(bot.to_string()));
        }
    }
}

/// Pure-Rust Sculta + Three.js 3D Studio action (`create_3d`): supports compact `ZStudio-Pipe`
/// parametric `script` DSL, stateful CoW transactional `scene_id` / `tx` editing, 39us zero-HashMap
/// `MeshInvariants` + Layer-A Assembly Contact-Graph lint, spatial `features`/`clearance`/`section`
/// inspection, fused 1-turn `out: [...]` exports, PBR/PathTrace/Quad stills, rigged animations,
/// and native `.glb` (with glTF 2.0 `animations[]`), `.obj`, and `.stl` export/import.
async fn handle_create_3d(
    ctx: &ToolContext,
    scenes_3d: &Arc<Scene3DSessionStore>,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let theme_id = args
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_DECK_THEME_ID);
    let theme = resolve_theme(Some(theme_id));
    let time_sec = args.get("time_sec").and_then(Value::as_f64).unwrap_or(0.0);
    let unit_scale_mm = args
        .get("unit_scale_mm")
        .and_then(Value::as_f64)
        .unwrap_or(10.0) as f32;
    let want_dfm = args.get("dfm").and_then(Value::as_bool).unwrap_or(false);

    let tx_op = args
        .get("tx")
        .and_then(Value::as_str)
        .map(|raw| {
            Scene3DTxOp::parse(raw).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("unknown 3D `tx` verb `{raw}`"),
                    "Valid `tx` values: eval, observe, checkpoint, rollback, undo, reset, inspect.",
                )
            })
        })
        .transpose()?;
    let scene_id_opt = args
        .get("scene_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let script_opt = args
        .get("script")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let fused_outs: Vec<String> = args
        .get("out")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(MAX_3D_FUSED_OUTPUTS)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let wants_render_output = !fused_outs.is_empty()
        || args
            .get("output")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
        || args
            .get("format")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());

    let stateful_mode = scene_id_opt.is_some() || tx_op.is_some();
    let session_scene_key = format!("{}::{}", ctx.session_id, scene_id_opt.unwrap_or("default"));

    // Fast path for snapshot-management control verbs that do not need incoming geometry
    if let Some(op) = tx_op
        && matches!(
            op,
            Scene3DTxOp::Checkpoint
                | Scene3DTxOp::Rollback
                | Scene3DTxOp::Undo
                | Scene3DTxOp::Reset
        )
    {
        match op {
            Scene3DTxOp::Checkpoint => {
                let cp_name = args
                    .get("checkpoint")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                scenes_3d.with_scene(&session_scene_key, |sc| {
                    sc.checkpoint(cp_name);
                    Ok(())
                })?;
                if !wants_render_output {
                    return Ok(ToolOutput::ok(
                        json!({
                            "success": true,
                            "action": "create_3d",
                            "tx": "checkpoint",
                            "scene_id": scene_id_opt.unwrap_or("default"),
                            "checkpoint": cp_name,
                        })
                        .to_string(),
                    ));
                }
            }
            Scene3DTxOp::Rollback => {
                let cp_name = args
                    .get("checkpoint")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                scenes_3d.with_scene(&session_scene_key, |sc| sc.rollback(cp_name))?;
                if !wants_render_output {
                    let delta =
                        scenes_3d.with_scene(&session_scene_key, |sc| sc.observe(theme))?;
                    return Ok(ToolOutput::ok(
                        json!({
                            "success": true,
                            "action": "create_3d",
                            "tx": "rollback",
                            "checkpoint": cp_name,
                            "delta": delta,
                        })
                        .to_string(),
                    ));
                }
            }
            Scene3DTxOp::Undo => {
                scenes_3d.with_scene(&session_scene_key, |sc| sc.undo())?;
                if !wants_render_output {
                    let delta =
                        scenes_3d.with_scene(&session_scene_key, |sc| sc.observe(theme))?;
                    return Ok(ToolOutput::ok(
                        json!({
                            "success": true,
                            "action": "create_3d",
                            "tx": "undo",
                            "delta": delta,
                        })
                        .to_string(),
                    ));
                }
            }
            Scene3DTxOp::Reset => {
                scenes_3d.with_scene(&session_scene_key, |sc| {
                    sc.reset();
                    Ok(())
                })?;
                return Ok(ToolOutput::ok(
                    json!({
                        "success": true,
                        "action": "create_3d",
                        "tx": "reset",
                        "scene_id": scene_id_opt.unwrap_or("default"),
                    })
                    .to_string(),
                ));
            }
            _ => {}
        }
    }

    let mut scene_val = if let Some(s) = args.get("scene_3d") {
        s.clone()
    } else {
        let mut flat = serde_json::Map::new();
        for key in [
            "objects",
            "part_animations",
            "part_groups",
            "skeletons",
            "clips",
            "mixer_actions",
            "camera",
            "view",
            "shading",
            "environment",
            "fog",
            "lights",
            "background_top",
            "background_bottom",
            "transparent_bg",
            "ground_grid",
            "shadow_catcher_ground",
            "post",
        ] {
            if let Some(v) = args.get(key) {
                flat.insert(key.to_string(), v.clone());
            }
        }
        Value::Object(flat)
    };
    normalize_scene3d_value(&mut scene_val, args);

    // Record which render/camera/lighting keys were explicitly supplied on this call so stateful
    // `scene_id` renders NEVER silently drop top-level overrides like `view: "quad"` or `view: "front"`.
    let has_explicit_key = |k: &str| -> bool {
        scene_val
            .as_object()
            .and_then(|o| o.get(k))
            .is_some_and(|v| !v.is_null())
    };
    let explicit_camera = has_explicit_key("camera");
    let explicit_view = has_explicit_key("view");
    let explicit_shading = has_explicit_key("shading");
    let explicit_environment = has_explicit_key("environment")
        || args
            .get("hdr_path")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
    let explicit_fog = has_explicit_key("fog");
    let explicit_lights = has_explicit_key("lights");
    let explicit_bg_top = has_explicit_key("background_top");
    let explicit_bg_bottom = has_explicit_key("background_bottom");
    let explicit_transparent_bg = has_explicit_key("transparent_bg");
    let explicit_ground_grid = has_explicit_key("ground_grid");
    let explicit_shadow_catcher = has_explicit_key("shadow_catcher_ground");
    let explicit_post = has_explicit_key("post");

    let mut spec: Scene3DSpec = serde_json::from_value(scene_val).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid `scene_3d` specification: {e}"),
            "Provide `script` (ZStudio-Pipe DSL), `objects: [...]`, or `import_mesh_path`.",
        )
    })?;

    // Optional local workspace/`hub:` Radiance `.hdr` (RGBE) equirectangular HDRI file!
    if let Some(raw_hdr) = args
        .get("hdr_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved_hdr = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            raw_hdr,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`hdr_path` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a `.hdr` (Radiance RGBE) file.",
            )
        })?;
        let hdr_bytes = tokio::fs::read(&resolved_hdr).await?;
        spec.environment.hdr_base64 = Some(encode_base64_minimal(&hdr_bytes));
    }

    // Optional direct workspace/`hub:` `.glb`/`.obj`/`.stl` file import into the 3D scene!
    if let Some(raw_import) = args
        .get("import_mesh_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            raw_import,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`import_mesh_path` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a `.glb`, `.obj`, or `.stl` file.",
            )
        })?;
        let raw_bytes = tokio::fs::read(&resolved).await?;
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("glb")
            .to_ascii_lowercase();
        let fmt = match ext.as_str() {
            "obj" => Export3DFormat::Obj,
            "stl" => Export3DFormat::Stl,
            _ => Export3DFormat::Glb,
        };
        let encoded = encode_base64_minimal(&raw_bytes);
        let import_skeleton = args
            .get("import_skeleton")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        spec.objects.push(zenko_zstudio::Object3D {
            id: Some("imported_mesh".into()),
            geometry: Some(zenko_zstudio::Primitive3D::ImportMesh {
                format: fmt,
                data_base64: Some(encoded),
                text_data: None,
            }),
            skeleton: import_skeleton,
            ..Default::default()
        });
    }

    // Jail every external 2D PBR map path BEFORE any transactional update, inspect, or flatten!
    jail_scene3d_spec_paths(ctx, &mut spec)?;

    let delete_parts: Vec<String> = args
        .get("delete_parts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
    let mut assembly_lint_warnings: Vec<String> = Vec::new();
    let has_incoming_scene_content = script_opt.is_some()
        || !spec.objects.is_empty()
        || !spec.part_animations.is_empty()
        || !spec.part_groups.is_empty()
        || !spec.skeletons.is_empty()
        || !delete_parts.is_empty();

    if stateful_mode {
        let should_eval = tx_op.is_none()
            || tx_op == Some(Scene3DTxOp::Eval)
            || has_incoming_scene_content;
        let (mut merged_spec, lint) = scenes_3d.with_scene(&session_scene_key, |sc| {
            let lint = if should_eval {
                let mut compiled = match script_opt {
                    Some(src) => Some(compile_zstudio_dsl(src, &sc.owned_parts_map())?),
                    None => None,
                };
                if let Some(ref mut comp) = compiled {
                    jail_compiled_dsl_paths(ctx, comp)?;
                }
                let override_ref = if !spec.objects.is_empty()
                    || !spec.part_animations.is_empty()
                    || !spec.part_groups.is_empty()
                    || !spec.skeletons.is_empty()
                {
                    Some(&spec)
                } else {
                    None
                };
                sc.apply_update(compiled, override_ref, &delete_parts, strict, theme)?
            } else {
                let s = sc.to_scene_spec();
                let flat = flatten_scene3d_public(&s, time_sec, theme)?;
                lint_assembly(&flat.meshes)
            };
            Ok((sc.to_scene_spec(), lint))
        })?;

        // Preserve any explicit render/camera/view/lighting overrides supplied on this call!
        if explicit_camera {
            merged_spec.camera = spec.camera.clone();
        }
        if explicit_view {
            merged_spec.view = spec.view;
        }
        if explicit_shading {
            merged_spec.shading = spec.shading;
        }
        if explicit_environment {
            merged_spec.environment = spec.environment.clone();
        }
        if explicit_fog {
            merged_spec.fog = spec.fog.clone();
        }
        if explicit_lights {
            merged_spec.lights = spec.lights.clone();
        }
        if explicit_bg_top {
            merged_spec.background_top = spec.background_top.clone();
        }
        if explicit_bg_bottom {
            merged_spec.background_bottom = spec.background_bottom.clone();
        }
        if explicit_transparent_bg {
            merged_spec.transparent_bg = spec.transparent_bg;
        }
        if explicit_ground_grid {
            merged_spec.ground_grid = spec.ground_grid;
        }
        if explicit_shadow_catcher {
            merged_spec.shadow_catcher_ground = spec.shadow_catcher_ground;
        }
        if explicit_post {
            merged_spec.post = spec.post.clone();
        }

        // Now handle `tx: inspect` and `tx: observe` AFTER any incoming `import_mesh_path`/`script` has been merged!
        if tx_op == Some(Scene3DTxOp::Inspect) {
            let flat = flatten_scene3d_public(&merged_spec, time_sec, theme)?;
            let target = args
                .get("target")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let other = args
                .get("other")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let sec_axis = args.get("section_axis").and_then(Value::as_str).map(|s| {
                match s.to_ascii_lowercase().as_str() {
                    "x" => Axis3D::X,
                    "z" => Axis3D::Z,
                    _ => Axis3D::Y,
                }
            });
            let sec_at = args.get("section_at").and_then(Value::as_f64).unwrap_or(0.0) as f32;

            let matched_mesh = if target.is_empty() {
                flat.meshes.iter().find(|m| m.name != "studio_ground")
            } else {
                flat.meshes
                    .iter()
                    .find(|m| m.name.eq_ignore_ascii_case(target))
                    .or_else(|| {
                        flat.meshes.iter().find(|m| {
                            m.name
                                .to_ascii_lowercase()
                                .contains(&target.to_ascii_lowercase())
                        })
                    })
            };
            let Some(mesh_a) = matched_mesh else {
                return Err(ZStudioError::invalid_arg(
                    format!("part `{target}` not found in 3D scene"),
                    "Call `tx: \"observe\"` or pass `import_mesh_path` / `script` to load parts first.",
                ));
            };
            let features = analyze_part_features(mesh_a);
            let clearance = other.and_then(|o_name| {
                flat.meshes
                    .iter()
                    .find(|m| {
                        m.name.eq_ignore_ascii_case(o_name)
                            || m.name
                                .to_ascii_lowercase()
                                .contains(&o_name.to_ascii_lowercase())
                    })
                    .map(|mesh_b| compute_part_clearance(mesh_a, mesh_b))
            });
            let section = sec_axis.map(|ax| section_slice_mesh(mesh_a, ax, sec_at));
            let inspect_lint = lint_assembly(&flat.meshes);
            let dfm_report = want_dfm.then(|| audit_3d_print_dfm(&flat, unit_scale_mm));
            let stats = flat.stats();
            return Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "create_3d",
                    "tx": "inspect",
                    "stats": stats,
                    "features": features,
                    "clearance": clearance,
                    "section": section,
                    "lint": inspect_lint,
                    "dfm": dfm_report,
                })
                .to_string(),
            ));
        }

        if tx_op == Some(Scene3DTxOp::Observe) && !wants_render_output {
            let delta = scenes_3d.with_scene(&session_scene_key, |sc| sc.observe(theme))?;
            let flat = flatten_scene3d_public(&merged_spec, time_sec, theme)?;
            return Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "create_3d",
                    "tx": "observe",
                    "scene_id": scene_id_opt.unwrap_or("default"),
                    "delta": delta,
                    "stats": flat.stats(),
                })
                .to_string(),
            ));
        }

        assembly_lint_warnings = lint.warnings;
        spec = merged_spec;
        // If purely evaluating a stateful scene with no explicit output requested, return compact delta!
        if !wants_render_output && tx_op == Some(Scene3DTxOp::Eval) {
            let delta = scenes_3d.with_scene(&session_scene_key, |sc| sc.observe(theme))?;
            let flat = flatten_scene3d_public(&spec, time_sec, theme)?;
            return Ok(ToolOutput::ok(
                json!({
                    "success": true,
                    "action": "create_3d",
                    "tx": "eval",
                    "scene_id": scene_id_opt.unwrap_or("default"),
                    "delta": delta,
                    "stats": flat.stats(),
                })
                .to_string(),
            ));
        }
    } else if let Some(src) = script_opt {
        let compiled = compile_zstudio_dsl(src, &std::collections::BTreeMap::new())?;
        spec = compiled.into_scene_spec(spec);
        jail_scene3d_spec_paths(ctx, &mut spec)?;
        if strict {
            let flat = flatten_scene3d_public(&spec, time_sec, theme)?;
            let lint = lint_assembly(&flat.meshes);
            if !lint.passed {
                return Err(ZStudioError::invalid_arg(
                    format!("strict 3D invariant check failed: {}", lint.warnings.join("; ")),
                    "Fix non-manifold or inverted geometry, or pass `strict: false`.",
                ));
            }
            assembly_lint_warnings = lint.warnings;
        }
    }

    if spec.objects.is_empty() {
        let passed_image_path = args
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some_and(|p| {
                let lower = p.to_ascii_lowercase();
                lower.ends_with(".png")
                    || lower.ends_with(".jpg")
                    || lower.ends_with(".jpeg")
                    || lower.ends_with(".webp")
            });
        let hint = match passed_image_path {
            true => "`create_3d` builds procedural/CAD/mesh scenes via `script` (ZStudio-Pipe DSL), `objects`, or `import_mesh_path` (not direct image-to-3D). Inspect 2D references with `action: \"analyze_reference\"` first, or use `heightfield` for relief maps.",
            false => "Pass a compact `script` (ZStudio-Pipe DSL), `objects`, `scene_id`, or `import_mesh_path`.",
        };
        return Err(ZStudioError::invalid_arg(
            "3D scene must contain at least one entry in `objects` or `script`",
            hint,
        ));
    }

    // Re-jail merged spec defensively before rendering/exporting.
    jail_scene3d_spec_paths(ctx, &mut spec)?;

    let preset = args
        .get("preset")
        .and_then(Value::as_str)
        .and_then(resolve_canvas_preset);
    let width = args
        .get("width")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .or_else(|| preset.map(|p| p.width))
        .unwrap_or(1280)
        .clamp(MIN_CANVAS_DIM, MAX_CANVAS_DIM);
    let height = args
        .get("height")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .or_else(|| preset.map(|p| p.height))
        .unwrap_or(720)
        .clamp(MIN_CANVAS_DIM, MAX_CANVAS_DIM);
    let stem = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("studio3d")
        .to_string();

    // Fused 1-turn multi-output export (`out: ["quad.png", "model.glb", ...]`)
    if !fused_outs.is_empty() {
        let mut results = Vec::with_capacity(fused_outs.len());
        let mut primary_path: Option<PathBuf> = None;
        let mut primary_vault: Option<String> = None;
        let mut preview_img_path: Option<PathBuf> = None;
        let mut total_bytes = 0usize;
        let anim_dur = args
            .get("duration_sec")
            .and_then(Value::as_f64)
            .unwrap_or_else(|| f64::from(spec.inferred_animation_duration_sec()));
        let anim_fps = args
            .get("fps")
            .and_then(Value::as_u64)
            .map(|v| (v as u16).clamp(12, 30))
            .unwrap_or(24);
        let mut last_stats = None;

        for raw_out in &fused_outs {
            let ext = Path::new(raw_out)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            let spec_i = spec.clone();
            let stem_i = stem.clone();
            let (bytes, stats, mime, dfm_opt) = tokio::task::spawn_blocking(move || match ext.as_str() {
                "glb" | "gltf" => {
                    let (b, st) = if spec_i.has_animations() {
                        export_animated_scene3d_to_glb(&spec_i, anim_dur, anim_fps, theme)?
                    } else {
                        export_scene3d_to_glb(&spec_i, time_sec, theme)?
                    };
                    Ok::<_, ZStudioError>((b, st, "model/gltf-binary", None))
                }
                "obj" => export_scene3d_to_obj(&spec_i, time_sec, theme)
                    .map(|(s, st)| (s.into_bytes(), st, "text/plain", None)),
                "stl" => export_scene3d_to_stl(&spec_i, time_sec, theme)
                    .map(|(b, st)| (b, st, "model/stl", None)),
                "3mf" => export_scene3d_to_3mf(&spec_i, time_sec, unit_scale_mm, theme)
                    .map(|(b, st, dfm)| (b, st, "model/3mf", Some(dfm))),
                "step" | "stp" => {
                    export_scene3d_to_step(&spec_i, time_sec, &stem_i, unit_scale_mm, theme)
                        .map(|(s, st)| (s.into_bytes(), st, "application/step", None))
                }
                "svg" => export_scene3d_to_blueprint_svg(&spec_i, time_sec, &stem_i, theme)
                    .map(|(s, st)| (s.into_bytes(), st, "image/svg+xml", None)),
                "webp" => {
                    let (rgba, st) = render_scene3d_to_rgba8(&spec_i, width, height, time_sec, theme)?;
                    let wb = encode_rgba8_to_webp(width, height, &rgba)?;
                    Ok((wb, st, "image/webp", None))
                }
                _ => render_scene3d_to_png(&spec_i, width, height, time_sec, theme)
                    .map(|(b, st)| (b, st, "image/png", None)),
            })
            .await
            .map_err(|e| ZStudioError::render(format!("fused 3D export worker failed: {e}")))??;

            let out_path = resolve_output_path(ctx, raw_out)?;
            let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
            let display = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, raw_out);
            if primary_path.is_none() {
                primary_path = Some(out_path.clone());
                primary_vault = vault_ref.clone();
            }
            if preview_img_path.is_none()
                && matches!(mime, "image/png" | "image/webp")
                && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES
            {
                preview_img_path = Some(out_path.clone());
            }
            total_bytes += bytes.len();
            last_stats = Some(stats);
            let mut entry = json!({
                "output": display,
                "vault_path": vault_ref,
                "mime_type": mime,
                "bytes": bytes.len(),
            });
            if let Some(dfm) = dfm_opt
                && let Some(obj) = entry.as_object_mut()
            {
                obj.insert("dfm".into(), json!(dfm));
            }
            results.push(entry);
        }

        let attach_preview = args
            .get("attach_preview")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let vision_attached = attach_preview && preview_img_path.is_some();
        let mut payload = json!({
            "success": true,
            "action": "create_3d",
            "outputs": results,
            "stats": last_stats,
            "bytes": total_bytes,
        });
        if !assembly_lint_warnings.is_empty()
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("lint_warnings".into(), json!(assembly_lint_warnings));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": primary_path.map(|p| p.display().to_string()),
            "hub_path": primary_vault,
            "preview_image_path": preview_img_path.map(|p| p.display().to_string()),
            "bytes": total_bytes,
            "vision_attached": vision_attached,
        }));
        return Ok(out);
    }

    // Determine effective format from `format` or `output` extension
    let inferred_ext = args
        .get("format")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .or_else(|| {
            args.get("output")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
                .map(|s| s.trim().to_ascii_lowercase())
        })
        .unwrap_or_else(|| {
            if args.get("duration_sec").and_then(Value::as_f64).is_some() {
                "mp4".to_string()
            } else {
                "png".to_string()
            }
        });

    // 1. Direct 3D Mesh / CAD / Blueprint Export (`glb`, `obj`, `stl`, `3mf`, `step`, `blueprint_svg`)
    if let Some(mesh_fmt) = match inferred_ext.as_str() {
        "glb" | "gltf" => Some(Export3DFormat::Glb),
        "obj" => Some(Export3DFormat::Obj),
        "stl" => Some(Export3DFormat::Stl),
        "3mf" | "three_mf" => Some(Export3DFormat::ThreeMf),
        "step" | "stp" => Some(Export3DFormat::Step),
        "blueprint" | "blueprint_svg" | "svg" => Some(Export3DFormat::BlueprintSvg),
        _ => None,
    } {
        let spec_c = spec.clone();
        let stem_c = stem.clone();
        let anim_dur = args
            .get("duration_sec")
            .and_then(Value::as_f64)
            .unwrap_or_else(|| f64::from(spec_c.inferred_animation_duration_sec()));
        let anim_fps = args
            .get("fps")
            .and_then(Value::as_u64)
            .map(|v| (v as u16).clamp(12, 30))
            .unwrap_or(24);
        let (bytes, stats, ext, mime, dfm_opt) = tokio::task::spawn_blocking(move || match mesh_fmt {
            Export3DFormat::Glb => {
                let (b, st) = if spec_c.has_animations() {
                    export_animated_scene3d_to_glb(&spec_c, anim_dur, anim_fps, theme)?
                } else {
                    export_scene3d_to_glb(&spec_c, time_sec, theme)?
                };
                let dfm = want_dfm
                    .then(|| flatten_scene3d_public(&spec_c, time_sec, theme).ok())
                    .flatten()
                    .map(|f| audit_3d_print_dfm(&f, unit_scale_mm));
                Ok::<_, ZStudioError>((b, st, "glb", "model/gltf-binary", dfm))
            }
            Export3DFormat::Obj => {
                let (s, st) = export_scene3d_to_obj(&spec_c, time_sec, theme)?;
                Ok::<_, ZStudioError>((s.into_bytes(), st, "obj", "text/plain", None))
            }
            Export3DFormat::Stl => {
                let (b, st) = export_scene3d_to_stl(&spec_c, time_sec, theme)?;
                let dfm = want_dfm
                    .then(|| flatten_scene3d_public(&spec_c, time_sec, theme).ok())
                    .flatten()
                    .map(|f| audit_3d_print_dfm(&f, unit_scale_mm));
                Ok::<_, ZStudioError>((b, st, "stl", "model/stl", dfm))
            }
            Export3DFormat::ThreeMf => {
                let (b, st, dfm) = export_scene3d_to_3mf(&spec_c, time_sec, unit_scale_mm, theme)?;
                Ok::<_, ZStudioError>((b, st, "3mf", "model/3mf", Some(dfm)))
            }
            Export3DFormat::Step => {
                let (s, st) = export_scene3d_to_step(&spec_c, time_sec, &stem_c, unit_scale_mm, theme)?;
                Ok::<_, ZStudioError>((s.into_bytes(), st, "step", "application/step", None))
            }
            Export3DFormat::BlueprintSvg => {
                let (s, st) = export_scene3d_to_blueprint_svg(&spec_c, time_sec, &stem_c, theme)?;
                Ok::<_, ZStudioError>((s.into_bytes(), st, "svg", "image/svg+xml", None))
            }
        })
        .await
        .map_err(|e| ZStudioError::render(format!("3D mesh export worker failed: {e}")))??;

        if stats.triangle_count == 0 {
            return Err(ZStudioError::invalid_arg(
                "3D scene produced 0 triangles — refusing to export an empty mesh",
                "Each entry in `objects` must include a valid `geometry` (e.g. `{ geometry: { kind: \"sphere\", radius: 0.5 }, material: { color: \"#222536\" }, position: [0,0,0] }`), `sdf_tree`, `boolean_csg`, `custom_mesh`, or `import_mesh_path`.",
            ));
        }

        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&stem, ext));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
        let mut payload_val = json!({
            "success": true,
            "action": "create_3d",
            "output": display_out,
            "vault_path": vault_ref,
            "format": ext,
            "mime_type": mime,
            "stats": stats,
            "bytes": bytes.len(),
        });
        if let Some(dfm) = dfm_opt
            && let Some(obj) = payload_val.as_object_mut()
        {
            obj.insert("dfm".into(), json!(dfm));
        }
        let mut out = ToolOutput::ok(payload_val.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": bytes.len(),
            "vision_attached": false,
        }));
        return Ok(out);
    }

    // Optional sibling mesh export when `export_mesh_path` is provided alongside an image/video render
    let mesh_export_display = if let Some(raw_mesh) = args
        .get("export_mesh_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let m_path = resolve_output_path(ctx, raw_mesh)?;
        let m_ext = m_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("glb")
            .to_ascii_lowercase();
        let spec_m = spec.clone();
        let stem_m = stem.clone();
        let m_dur = args
            .get("duration_sec")
            .and_then(Value::as_f64)
            .unwrap_or_else(|| f64::from(spec_m.inferred_animation_duration_sec()));
        let m_fps = args
            .get("fps")
            .and_then(Value::as_u64)
            .map(|v| (v as u16).clamp(12, 30))
            .unwrap_or(24);
        let m_bytes = tokio::task::spawn_blocking(move || match m_ext.as_str() {
            "obj" => export_scene3d_to_obj(&spec_m, time_sec, theme).map(|(s, _)| s.into_bytes()),
            "stl" => export_scene3d_to_stl(&spec_m, time_sec, theme).map(|(b, _)| b),
            "3mf" => export_scene3d_to_3mf(&spec_m, time_sec, unit_scale_mm, theme).map(|(b, _, _)| b),
            "step" | "stp" => {
                export_scene3d_to_step(&spec_m, time_sec, &stem_m, unit_scale_mm, theme)
                    .map(|(s, _)| s.into_bytes())
            }
            "svg" => export_scene3d_to_blueprint_svg(&spec_m, time_sec, &stem_m, theme)
                .map(|(s, _)| s.into_bytes()),
            _ => {
                if spec_m.has_animations() {
                    export_animated_scene3d_to_glb(&spec_m, m_dur, m_fps, theme).map(|(b, _)| b)
                } else {
                    export_scene3d_to_glb(&spec_m, time_sec, theme).map(|(b, _)| b)
                }
            }
        })
        .await
        .map_err(|e| ZStudioError::render(format!("sibling 3D mesh export failed: {e}")))??;
        let _ = write_output_with_vault(ctx, args, &m_path, &m_bytes).await?;
        Some(format_display_rel_path(
            &m_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            raw_mesh,
        ))
    } else {
        None
    };

    // 2. Animated 3D Video / GIF / APNG Turntable or Keyframed Render
    if matches!(inferred_ext.as_str(), "mp4" | "webm" | "gif" | "apng") {
        let width = width.clamp(MIN_CANVAS_DIM, MAX_ANIM_DIM);
        let height = height.clamp(MIN_CANVAS_DIM, MAX_ANIM_DIM);
        let fps = args
            .get("fps")
            .and_then(Value::as_u64)
            .map(|v| (v as u16).clamp(1, 60))
            .unwrap_or(24);
        let duration_sec = args
            .get("duration_sec")
            .and_then(Value::as_f64)
            .unwrap_or(4.0)
            .clamp(0.25, 30.0);
        let total_frames = ((duration_sec * f64::from(fps)).round() as u32)
            .clamp(2, MAX_ANIM_FRAMES);

        // Optional synthesized procedural soundtrack bed for 3D video
        let audio_wav = if let Some(kind_str) = args
            .get("soundtrack")
            .and_then(Value::as_str)
            .or_else(|| args.get("ambient_sound").and_then(Value::as_str))
            && let Some(kind) = SoundtrackKind::parse(kind_str)
        {
            Some(synthesize_soundtrack_wav(
                kind,
                duration_sec,
                DEFAULT_STUDIO_AUDIO_RATE,
                42,
            ))
        } else {
            None
        };

        let spec_anim = spec.clone();
        let enc_mode = resolve_video_encoder_mode(args);
        let ext_clone = inferred_ext.clone();
        let (bytes, preview_sheet_png, stats, encoder_used, mime) = tokio::task::spawn_blocking(move || {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
                .clamp(1, 4)
                .min(total_frames as usize);
            let mut frames = Vec::with_capacity(total_frames as usize);
            let mut last_stats = None;
            if workers <= 1 || total_frames <= 4 {
                for f in 0..total_frames {
                    let t = f64::from(f) / f64::from(fps);
                    let (pm, st) = render_scene3d_to_pixmap(&spec_anim, width, height, t, theme)?;
                    frames.push(pm);
                    last_stats = Some(st);
                }
            } else {
                let chunk = (total_frames as usize).div_ceil(workers);
                let mut chunks: Vec<std::result::Result<(Vec<_>, Option<_>), ZStudioError>> =
                    Vec::with_capacity(workers);
                std::thread::scope(|scope| {
                    let mut handles = Vec::with_capacity(workers);
                    for wi in 0..workers {
                        let start = wi * chunk;
                        let end = ((wi + 1) * chunk).min(total_frames as usize);
                        if start >= end {
                            continue;
                        }
                        let sref = &spec_anim;
                        handles.push(scope.spawn(move || {
                            let mut local = Vec::with_capacity(end - start);
                            let mut st_opt = None;
                            for f in start..end {
                                let t = (f as f64) / f64::from(fps);
                                let (pm, st) =
                                    render_scene3d_to_pixmap(sref, width, height, t, theme)?;
                                local.push(pm);
                                st_opt = Some(st);
                            }
                            Ok::<_, ZStudioError>((local, st_opt))
                        }));
                    }
                    for h in handles {
                        match h.join() {
                            Ok(r) => chunks.push(r),
                            Err(_) => chunks.push(Err(ZStudioError::render(
                                "parallel 3D frame worker panicked",
                            ))),
                        }
                    }
                });
                for c in chunks {
                    let (part, st) = c?;
                    frames.extend(part);
                    if st.is_some() {
                        last_stats = st;
                    }
                }
            }

            let stats = last_stats.ok_or_else(|| ZStudioError::render("no 3D frames rendered"))?;
            let preview_sheet = compose_pixmaps_contact_sheet_png(&frames).ok();
            match ext_clone.as_str() {
                "gif" => Ok::<_, ZStudioError>((
                    encode_pixmaps_to_gif(&frames, width, height, fps)?,
                    preview_sheet,
                    stats,
                    "pure_rust_gif".to_string(),
                    "image/gif",
                )),
                "apng" => Ok((
                    encode_pixmaps_to_apng(&frames, width, height, fps)?,
                    preview_sheet,
                    stats,
                    "pure_rust_apng".to_string(),
                    "image/apng",
                )),
                "webm" => {
                    let (b, enc, _has_audio) = encode_pixmaps_to_video(
                        &frames,
                        width,
                        height,
                        fps,
                        StudioVideoFormat::Webm,
                        enc_mode,
                        audio_wav.as_deref(),
                    )?;
                    Ok((b, preview_sheet, stats, enc.to_string(), "video/webm"))
                }
                _ => {
                    let (b, enc, _has_audio) = encode_pixmaps_to_video(
                        &frames,
                        width,
                        height,
                        fps,
                        StudioVideoFormat::Mp4,
                        enc_mode,
                        audio_wav.as_deref(),
                    )?;
                    Ok((b, preview_sheet, stats, enc.to_string(), "video/mp4"))
                }
            }
        })
        .await
        .map_err(|e| ZStudioError::render(format!("3D animation worker failed: {e}")))??;

        let raw_out = args
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_vault_output(&stem, &inferred_ext));
        let out_path = resolve_output_path(ctx, &raw_out)?;
        let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
        let display_out =
            format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

        // Save lightweight 2x2 visual QA contact-sheet PNG and auto-attach to multimodal vision!
        let attach_preview = args
            .get("attach_preview")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let mut preview_img_path: Option<PathBuf> = None;
        let mut preview_display: Option<String> = None;
        if attach_preview
            && let Some(ref sheet_bytes) = preview_sheet_png
            && !sheet_bytes.is_empty()
            && sheet_bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES
        {
            let sheet_name = format!(
                "{}-preview.png",
                sanitize_slug(
                    out_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&stem)
                )
            );
            let sheet_rel = format!("hub:{HUB_SUBDIR_ZSTUDIO}/previews/{sheet_name}");
            if let Ok(sheet_path) = resolve_output_path(ctx, &sheet_rel) {
                if let Some(parent) = sheet_path.parent() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
                if tokio::fs::write(&sheet_path, sheet_bytes).await.is_ok() {
                    preview_display = Some(sheet_rel);
                    preview_img_path = Some(sheet_path);
                }
            }
        }
        let vision_attached = preview_img_path.is_some();

        let payload = json!({
            "success": true,
            "action": "create_3d",
            "output": display_out,
            "vault_path": vault_ref,
            "mesh_output": mesh_export_display,
            "preview_sheet": preview_display,
            "format": inferred_ext,
            "mime_type": mime,
            "encoder_used": encoder_used,
            "width": width,
            "height": height,
            "fps": fps,
            "total_frames": total_frames,
            "duration_sec": duration_sec,
            "stats": stats,
            "bytes": bytes.len(),
        })
        .to_string();
        let mut out = ToolOutput::ok(payload);
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "preview_image_path": preview_img_path.map(|p| p.display().to_string()),
            "bytes": bytes.len(),
            "vision_attached": vision_attached,
        }));
        return Ok(out);
    }

    // 3. Static 3D Studio Still Render (`png` or `webp`, including `view: "quad"` 4-view!)
    let is_webp = inferred_ext == "webp";
    let spec_still = spec.clone();
    let (bytes, stats, ext, mime) = tokio::task::spawn_blocking(move || {
        if is_webp {
            let (rgba, st) = render_scene3d_to_rgba8(&spec_still, width, height, time_sec, theme)?;
            let webp = encode_rgba8_to_webp(width, height, &rgba)?;
            Ok::<_, ZStudioError>((webp, st, "webp", "image/webp"))
        } else {
            let (png, st) = render_scene3d_to_png(&spec_still, width, height, time_sec, theme)?;
            Ok::<_, ZStudioError>((png, st, "png", "image/png"))
        }
    })
    .await
    .map_err(|e| ZStudioError::render(format!("3D still render worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, ext));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out =
        format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vision_attached =
        attach_preview && !bytes.is_empty() && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;

    let payload = json!({
        "success": true,
        "action": "create_3d",
        "output": display_out,
        "vault_path": vault_ref,
        "mesh_output": mesh_export_display,
        "format": ext,
        "mime_type": mime,
        "width": width,
        "height": height,
        "view": spec.view,
        "theme": theme.id,
        "stats": stats,
        "bytes": bytes.len(),
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": vision_attached,
    }));
    Ok(out)
}

fn jail_material_map_slot(ctx: &ToolContext, slot: &mut Option<String>, field: &str) -> std::result::Result<(), ZStudioError> {
    let Some(raw) = slot.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let resolved = resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        raw,
        true,
    )
    .map_err(|e| {
        ZStudioError::invalid_arg(
            format!("material `{field}` path `{raw}` rejected: {e}"),
            "Use a valid relative workspace or `hub:` path to a PNG/JPEG/WebP texture image.",
        )
    })?;
    *slot = Some(resolved.display().to_string());
    Ok(())
}

fn jail_material_paths(
    ctx: &ToolContext,
    mat: &mut Material3D,
) -> std::result::Result<(), ZStudioError> {
    jail_material_map_slot(ctx, &mut mat.base_color_map_path, "base_color_map_path")?;
    jail_material_map_slot(ctx, &mut mat.normal_map_path, "normal_map_path")?;
    jail_material_map_slot(
        ctx,
        &mut mat.metallic_roughness_map_path,
        "metallic_roughness_map_path",
    )?;
    jail_material_map_slot(ctx, &mut mat.roughness_map_path, "roughness_map_path")?;
    jail_material_map_slot(ctx, &mut mat.metallic_map_path, "metallic_map_path")?;
    jail_material_map_slot(ctx, &mut mat.ao_map_path, "ao_map_path")?;
    jail_material_map_slot(ctx, &mut mat.emissive_map_path, "emissive_map_path")?;
    jail_material_map_slot(ctx, &mut mat.height_map_path, "height_map_path")?;
    Ok(())
}

fn jail_scene3d_material_paths(
    ctx: &ToolContext,
    objects: &mut [Object3D],
) -> std::result::Result<(), ZStudioError> {
    for obj in objects {
        jail_material_paths(ctx, &mut obj.material)?;
        if let Some(ref mut stack) = obj.texture_stack {
            jail_texture_stack_paths(ctx, &mut stack.layers)?;
        }
        if !obj.children.is_empty() {
            jail_scene3d_material_paths(ctx, &mut obj.children)?;
        }
    }
    Ok(())
}

fn jail_scene3d_spec_paths(
    ctx: &ToolContext,
    spec: &mut Scene3DSpec,
) -> std::result::Result<(), ZStudioError> {
    jail_scene3d_material_paths(ctx, &mut spec.objects)?;
    for decal in &mut spec.decals {
        jail_material_paths(ctx, &mut decal.material)?;
    }
    Ok(())
}

fn jail_compiled_dsl_paths(
    ctx: &ToolContext,
    compiled: &mut CompiledDsl3D,
) -> std::result::Result<(), ZStudioError> {
    for obj in compiled.named_parts.values_mut() {
        jail_scene3d_material_paths(ctx, std::slice::from_mut(obj))?;
    }
    jail_scene3d_material_paths(ctx, &mut compiled.anonymous_parts)?;
    for decal in &mut compiled.decals {
        jail_material_paths(ctx, &mut decal.material)?;
    }
    Ok(())
}

fn jail_canvas_scene3d_paths(
    ctx: &ToolContext,
    spec: &mut StudioCanvasSpec,
) -> std::result::Result<(), ZStudioError> {
    spec.visit_viewport_3d_mut(|s3d| jail_scene3d_spec_paths(ctx, s3d))
}

fn jail_motion_scene3d_paths(
    ctx: &ToolContext,
    spec: &mut StudioMotionSpec,
) -> std::result::Result<(), ZStudioError> {
    spec.visit_viewport_3d_mut(|s3d| jail_scene3d_spec_paths(ctx, s3d))
}

fn jail_texture_stack_paths(
    ctx: &ToolContext,
    layers: &mut [TextureLayer3D],
) -> std::result::Result<(), ZStudioError> {
    for layer in layers {
        match &mut layer.kind {
            TextureLayerKind::Decal { image_path, .. } => {
                jail_material_map_slot(ctx, image_path, "decal.image_path")?;
            }
            TextureLayerKind::Group { children } => {
                jail_texture_stack_paths(ctx, children)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_export_pack_preset(raw: Option<&str>) -> ExportPackPreset {
    ExportPackPreset::from_name(raw.unwrap_or("gltf_orm"))
}

/// Pure-Rust MaterialCraft + Photo-to-PBR authoring action (`create_material`):
/// cooks 14 built-in procedural PBR presets, custom 25-op procedural node DAGs, or real
/// photographs into tileable PBR texture sets, packs them for any 3D engine (glTF ORM,
/// Unreal DX, Unity HDRP/URP, Blender, Godot, OpenPBR, MaterialX 1.39 `.mtlx`), and renders
/// an optional studio 3D PBR preview sphere.
async fn handle_create_material(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    if let Some(op) = args.get("op").and_then(Value::as_str)
        && matches!(
            op.trim().to_ascii_lowercase().as_str(),
            "list" | "list_presets" | "presets"
        )
    {
        let pack_presets: Vec<&str> = ExportPackPreset::ALL.iter().map(|p| p.1).collect();
        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "create_material",
                "presets": MATERIAL_PRESET_NAMES,
                "pack_presets": pack_presets,
            })
            .to_string(),
        ));
    }

    let size = args
        .get("material_size")
        .or_else(|| args.get("size"))
        .and_then(Value::as_u64)
        .unwrap_or(512)
        .clamp(32, 2048) as u32;
    let seed = args
        .get("material_seed")
        .or_else(|| args.get("seed"))
        .and_then(Value::as_u64)
        .unwrap_or(42) as u32;
    let pack_preset = parse_export_pack_preset(args.get("pack_preset").and_then(Value::as_str));
    let bit_depth_16 = args
        .get("bit_depth_16")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let render_preview = args
        .get("render_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let theme_id = args
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_DECK_THEME_ID);
    let theme = resolve_theme(Some(theme_id));

    let raw_photo = args
        .get("photo_path")
        .or_else(|| args.get("input"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let photo_bytes_opt = if let Some(p) = raw_photo {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            p,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`photo_path` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a PNG/JPEG/WebP/TIFF image.",
            )
        })?;
        let bytes = tokio::fs::read(&resolved).await?;
        let stem_hint = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("photo_pbr")
            .to_string();
        Some((bytes, stem_hint))
    } else {
        None
    };

    let graph_opt: Option<MaterialGraphSpec> = if let Some(g) = args.get("material_graph") {
        let spec: MaterialGraphSpec = serde_json::from_value(g.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `material_graph` spec: {e}"),
                "Provide `{name, size, seed, nodes: [{id, op, ...}], outputs: {base_color, roughness, ...}}`.",
            )
        })?;
        Some(spec)
    } else {
        None
    };

    let preset_opt = args
        .get("material_preset")
        .or_else(|| args.get("preset"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let custom_name = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let delight_strength = args
        .get("delight_strength")
        .and_then(Value::as_f64)
        .unwrap_or(0.65) as f32;
    let make_seamless = args
        .get("make_seamless")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let normal_strength = args
        .get("normal_strength")
        .and_then(Value::as_f64)
        .unwrap_or(4.5) as f32;

    if graph_opt.is_none() && photo_bytes_opt.is_none() && preset_opt.is_none() {
        return Err(ZStudioError::invalid_arg(
            "`create_material` requires `material_preset`, `material_graph`, or `photo_path`",
            format!(
                "Pass `material_preset` (one of: {}), `material_graph`, `photo_path`, or `op: \"list_presets\"`.",
                MATERIAL_PRESET_NAMES.join(", ")
            ),
        ));
    }

    let (source_kind, mat_name, map_w, map_h, exported_files, preview_png_opt) =
        tokio::task::spawn_blocking(move || {
            let (source_kind, baked) = if let Some(mut graph) = graph_opt {
                if let Some(ref n) = custom_name {
                    graph.name = n.clone();
                }
                if graph.size == 0 {
                    graph.size = size;
                }
                let set = cook_material_graph(&graph, None)?;
                ("material_graph", set)
            } else if let Some((photo_bytes, photo_stem)) = photo_bytes_opt {
                let lin = decode_image_linear_f32(&photo_bytes)?;
                let name = custom_name.unwrap_or(photo_stem);
                let set = extract_pbr_from_photo(
                    &lin,
                    &name,
                    normal_strength,
                    delight_strength,
                    make_seamless,
                )?;
                ("photo_to_pbr", set)
            } else {
                let slug = preset_opt.as_deref().unwrap_or("brushed_steel");
                let mut graph = compile_material_preset(slug, size, seed).ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        format!("unknown `material_preset` `{slug}`"),
                        format!("Valid presets: {}", MATERIAL_PRESET_NAMES.join(", ")),
                    )
                })?;
                if let Some(ref n) = custom_name {
                    graph.name = n.clone();
                }
                let set = cook_material_graph(&graph, None)?;
                ("material_preset", set)
            };

            let files = pack_material_export_files(&baked, pack_preset, bit_depth_16)?;
            let preview_png = if render_preview {
                // Render a crisp 512x512 studio PBR sphere showcasing the cooked material!
                let tmp_dir = std::env::temp_dir().join(format!(
                    "zenko_mat_prev_{}_{}",
                    std::process::id(),
                    Utc::now().timestamp_nanos_opt().unwrap_or(0)
                ));
                let _ = std::fs::create_dir_all(&tmp_dir);
                let base_p = tmp_dir.join("base.png");
                let nrm_p = tmp_dir.join("nrm.png");
                let orm_p = tmp_dir.join("orm.png");
                let mut mat3d = Material3D::default();
                if let Ok(b_png) = baked.base_color_with_opacity_texture().encode_png_bytes(true)
                    && std::fs::write(&base_p, b_png).is_ok()
                {
                    mat3d.base_color_map_path = Some(base_p.display().to_string());
                }
                if let Ok(n_png) = baked.normal.encode_png(false, false)
                    && std::fs::write(&nrm_p, n_png).is_ok()
                {
                    mat3d.normal_map_path = Some(nrm_p.display().to_string());
                }
                if let Ok(o_png) = baked.pack_gltf_orm_texture().encode_png_bytes(false)
                    && std::fs::write(&orm_p, o_png).is_ok()
                {
                    mat3d.metallic_roughness_map_path = Some(orm_p.display().to_string());
                    mat3d.ao_map_path = Some(orm_p.display().to_string());
                }
                let preview_scene = Scene3DSpec {
                    objects: vec![Object3D {
                        id: Some("material_sphere".into()),
                        geometry: Some(Primitive3D::Sphere {
                            radius: 1.0,
                            segments: 48,
                            rings: 32,
                        }),
                        material: mat3d,
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                let png_res = render_scene3d_to_png(&preview_scene, 512, 512, 0.0, theme).ok();
                let _ = std::fs::remove_dir_all(&tmp_dir);
                png_res.map(|(png, _)| png)
            } else {
                None
            };

            Ok::<_, ZStudioError>((
                source_kind,
                baked.name,
                baked.map_width,
                baked.map_height,
                files,
                preview_png,
            ))
        })
        .await
        .map_err(|e| ZStudioError::render(format!("material cook worker failed: {e}")))??;

    let slug = sanitize_slug(&mat_name);
    let raw_output_opt = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    // If the caller supplied a file path ending in a known media extension (e.g.
    // `hub:zstudio/worn_metal_preview.png`), strip the extension for the PBR texture directory so
    // we never create a bogus `*.png/` folder, and write the `.png` preview directly to that path.
    let (base_dir_str, explicit_preview_raw): (String, Option<String>) = match raw_output_opt {
        Some(raw) => {
            let ext_lower = Path::new(&raw)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);
            match ext_lower.as_deref() {
                Some("png") => {
                    let stripped = raw
                        .rsplit_once('.')
                        .map(|(stem_part, _)| stem_part.to_string())
                        .unwrap_or_else(|| raw.clone());
                    (stripped, Some(raw))
                }
                Some("jpg" | "jpeg" | "webp" | "tif" | "tiff" | "glb" | "mtlx") => {
                    let stripped = raw
                        .rsplit_once('.')
                        .map(|(stem_part, _)| stem_part.to_string())
                        .unwrap_or_else(|| raw.clone());
                    (stripped, None)
                }
                _ => (raw, None),
            }
        }
        None => (format!("hub:{HUB_SUBDIR_ZSTUDIO}/materials/{slug}"), None),
    };
    let out_dir = resolve_output_path(ctx, &base_dir_str)?;
    tokio::fs::create_dir_all(&out_dir).await?;

    let mut written_maps = Vec::with_capacity(exported_files.len());
    for mf in &exported_files {
        let map_path = out_dir.join(&mf.filename);
        tokio::fs::write(&map_path, &mf.bytes).await?;
        let display_rel = format_display_rel_path(
            &map_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{}", mf.filename),
        );
        written_maps.push(json!({
            "filename": mf.filename,
            "usage": mf.usage,
            "mime_type": mf.mime_type,
            "path": display_rel,
            "bytes": mf.bytes.len(),
        }));
    }

    let mut preview_display: Option<String> = None;
    let mut preview_vault_ref: Option<String> = None;
    let mut preview_path_str: Option<String> = None;
    let mut preview_bytes_len = 0usize;
    let mut vision_attached = false;

    if let Some(png_bytes) = preview_png_opt {
        let (prev_path, prev_raw_label) = if let Some(ref explicit_raw) = explicit_preview_raw {
            let p = resolve_output_path(ctx, explicit_raw)?;
            if let Some(parent) = p.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            (p, explicit_raw.clone())
        } else {
            let prev_name = format!("{slug}_preview.png");
            (out_dir.join(&prev_name), format!("{base_dir_str}/{prev_name}"))
        };
        tokio::fs::write(&prev_path, &png_bytes).await?;
        let display_rel = format_display_rel_path(
            &prev_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &prev_raw_label,
        );
        preview_bytes_len = png_bytes.len();
        vision_attached =
            attach_preview && preview_bytes_len > 0 && preview_bytes_len <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
        preview_path_str = Some(prev_path.display().to_string());
        if display_rel.starts_with("hub:") {
            preview_vault_ref = Some(display_rel.clone());
        }
        preview_display = Some(display_rel);
    }

    let payload = json!({
        "success": true,
        "action": "create_material",
        "source": source_kind,
        "name": mat_name,
        "width": map_w,
        "height": map_h,
        "pack_preset": pack_preset,
        "bit_depth_16": bit_depth_16,
        "output_dir": format_display_rel_path(&out_dir, &ctx.workspace_dir, &ctx.hub_dir, &base_dir_str),
        "preview": preview_display,
        "maps": written_maps,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    if let Some(p_str) = preview_path_str {
        out.metadata = Some(json!({
            "path": p_str,
            "hub_path": preview_vault_ref,
            "bytes": preview_bytes_len,
            "vision_attached": vision_attached,
        }));
    }
    Ok(out)
}

fn load_raw_mesh_from_bytes(
    bytes: &[u8],
    ext: &str,
) -> std::result::Result<zenko_zstudio::engine3d::geometry::RawMesh, ZStudioError> {
    match ext {
        "obj" => {
            let txt = std::str::from_utf8(bytes)
                .map_err(|e| ZStudioError::invalid_arg(format!("invalid UTF-8 .obj: {e}"), "Provide valid UTF-8 OBJ text."))?;
            import_obj_str(txt)
        }
        "stl" => import_stl_bytes(bytes),
        _ => import_glb_bytes(bytes),
    }
}

fn flatten_meshes_to_raw_with_ids(
    flat: &zenko_zstudio::engine3d::FlattenedScene3D,
) -> (zenko_zstudio::engine3d::geometry::RawMesh, Vec<u32>) {
    let mut raw = zenko_zstudio::engine3d::geometry::RawMesh::default();
    let mut face_ids = Vec::new();
    for (mi, mesh) in flat.meshes.iter().enumerate() {
        let base = raw.vertices.len() as u32;
        raw.vertices.extend_from_slice(&mesh.vertices);
        for &[a, b, c] in &mesh.indices {
            raw.indices.push([base + a, base + b, base + c]);
            face_ids.push((mi as u32) + 1);
        }
    }
    (raw, face_ids)
}

/// Pure-Rust SAH-BVH 9-Map Mesh Baker (`bake_mesh`): bakes TangentNormal, WorldNormal, AO,
/// BentNormal, Curvature, Thickness, Position, Height & MaterialId with UV-Space G-Buffer,
/// 3D across-seam padding, 8-neighbor dilation + MIP pull-push, plus optional 0.1 mm CSR
/// spot-welded geometric height displacement export.
async fn handle_bake_mesh(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let theme_id = args
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_DECK_THEME_ID);
    let theme = resolve_theme(Some(theme_id));
    let bake_size = args
        .get("bake_size")
        .or_else(|| args.get("size"))
        .and_then(Value::as_u64)
        .unwrap_or(512)
        .clamp(32, 2048) as u32;
    let ao_samples = args
        .get("ao_samples")
        .and_then(Value::as_u64)
        .unwrap_or(24)
        .clamp(4, 64) as u8;
    let cage_distance = args
        .get("cage_distance")
        .and_then(Value::as_f64)
        .unwrap_or(0.0) as f32;
    let padding_px = args
        .get("padding_px")
        .and_then(Value::as_u64)
        .unwrap_or(16) as u32;
    let pull_push = args
        .get("pull_push")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let directx_y = args
        .get("directx_y")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bit_depth_16 = args
        .get("bit_depth_16")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let displace_strength = args
        .get("displace_strength")
        .and_then(Value::as_f64)
        .unwrap_or(0.08) as f32;

    let bake_maps: Vec<MeshBakeMapKind> = args
        .get("bake_maps")
        .or_else(|| args.get("maps"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter_map(MeshBakeMapKind::parse)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                MeshBakeMapKind::TangentNormal,
                MeshBakeMapKind::AmbientOcclusion,
                MeshBakeMapKind::Curvature,
                MeshBakeMapKind::Position,
            ]
        });

    let read_jailed_mesh = |raw_path: &str, label: &str| -> std::result::Result<(PathBuf, String), ZStudioError> {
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
                format!("`{label}` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a `.glb`, `.obj`, or `.stl` file.",
            )
        })?;
        let ext = resolved
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("glb")
            .to_ascii_lowercase();
        Ok((resolved, ext))
    };

    let low_file = args
        .get("mesh_path")
        .or_else(|| args.get("import_mesh_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let low_bytes_opt = if let Some(p) = low_file {
        let (path, ext) = read_jailed_mesh(p, "mesh_path")?;
        let bytes = tokio::fs::read(&path).await?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("baked_mesh")
            .to_string();
        Some((bytes, ext, stem))
    } else {
        None
    };

    let high_file = args
        .get("high_poly_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let high_bytes_opt = if let Some(p) = high_file {
        let (path, ext) = read_jailed_mesh(p, "high_poly_path")?;
        let bytes = tokio::fs::read(&path).await?;
        Some((bytes, ext))
    } else {
        None
    };

    let disp_height_bytes = if let Some(p) = args
        .get("displace_height_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            p,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`displace_height_path` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a height PNG/JPEG/WebP image.",
            )
        })?;
        Some(tokio::fs::read(&resolved).await?)
    } else {
        None
    };

    let low_script = args
        .get("script")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let high_script = args
        .get("high_poly_script")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let primitive_slug = args
        .get("primitive")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let custom_name = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let cfg = MeshBakeConfig {
        width: bake_size,
        height: bake_size,
        maps: bake_maps,
        ao_samples,
        cage_distance,
        padding_px,
        pull_push,
        directx_y,
        ..Default::default()
    };

    let low_dsl_spec = match low_script.as_deref() {
        Some(src) => {
            let compiled = compile_zstudio_dsl(src, &std::collections::BTreeMap::new())?;
            let mut spec = compiled.into_scene_spec(Scene3DSpec::default());
            jail_scene3d_spec_paths(ctx, &mut spec)?;
            Some(spec)
        }
        None => None,
    };
    let high_dsl_spec = match high_script.as_deref() {
        Some(src) => {
            let compiled = compile_zstudio_dsl(src, &std::collections::BTreeMap::new())?;
            let mut spec = compiled.into_scene_spec(Scene3DSpec::default());
            jail_scene3d_spec_paths(ctx, &mut spec)?;
            Some(spec)
        }
        None => None,
    };

    let (
        bake_name,
        width,
        height,
        coverage_ratio,
        auto_unwrapped,
        seam_count,
        encoded_maps,
        sheet_png,
        displaced_glb_opt,
    ) = tokio::task::spawn_blocking(move || {
        let (mut low_raw, face_ids, default_stem) = if let Some((bytes, ext, stem)) = low_bytes_opt {
            let m = load_raw_mesh_from_bytes(&bytes, &ext)?;
            let ids = vec![1u32; m.indices.len()];
            (m, ids, stem)
        } else if let Some(ref spec) = low_dsl_spec {
            let flat = flatten_scene3d_public(spec, 0.0, theme)?;
            let (m, ids) = flatten_meshes_to_raw_with_ids(&flat);
            (m, ids, "script_mesh".to_string())
        } else {
            let (slug, prim) = resolve_showcase_primitive(primitive_slug.as_deref());
            let spec = Scene3DSpec {
                objects: vec![Object3D {
                    id: Some(slug.to_string()),
                    geometry: Some(prim),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let flat = flatten_scene3d_public(&spec, 0.0, theme)?;
            let (m, ids) = flatten_meshes_to_raw_with_ids(&flat);
            (m, ids, slug.to_string())
        };

        let high_raw = if let Some((bytes, ext)) = high_bytes_opt {
            Some(load_raw_mesh_from_bytes(&bytes, &ext)?)
        } else if let Some(ref spec) = high_dsl_spec {
            let flat = flatten_scene3d_public(spec, 0.0, theme)?;
            let (m, _) = flatten_meshes_to_raw_with_ids(&flat);
            Some(m)
        } else {
            None
        };

        let baked = bake_mesh_maps(&low_raw, high_raw.as_ref(), Some(&face_ids), &cfg)?;
        let stem = custom_name.unwrap_or(default_stem);
        let safe_stem = sanitize_slug(&stem);

        let mut out_files = Vec::with_capacity(baked.maps.len());
        for (&kind, plane) in &baked.maps {
            let is_srgb = kind.is_srgb();
            let png = plane.encode_png(is_srgb, bit_depth_16 && !is_srgb)?;
            out_files.push((
                format!("{safe_stem}_{}.png", kind.slug()),
                kind.slug().to_string(),
                png,
            ));
        }
        let sheet_png = baked.encode_contact_sheet_png(256)?;

        let displaced_glb = if let Some(h_bytes) = disp_height_bytes {
            let h_tex = Texture2D::from_image_bytes(&h_bytes, false).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    "failed to decode `displace_height_path` image",
                    "Provide a valid PNG, JPEG, or WebP height map.",
                )
            })?;
            displace_mesh_by_height_map(
                &mut low_raw,
                &h_tex,
                displace_strength,
                0.5,
                DEFAULT_SPOT_WELD_EPS,
            );
            let positions: Vec<[f32; 3]> = low_raw.vertices.iter().map(|v| v.pos.to_array()).collect();
            let normals: Vec<[f32; 3]> = low_raw.vertices.iter().map(|v| v.normal.to_array()).collect();
            let uvs: Vec<[f32; 2]> = low_raw.vertices.iter().map(|v| [v.uv.x, v.uv.y]).collect();
            let indices: Vec<u32> = low_raw.indices.iter().flatten().copied().collect();
            let disp_scene = Scene3DSpec {
                objects: vec![Object3D {
                    id: Some(format!("{safe_stem}_displaced")),
                    geometry: Some(Primitive3D::CustomMesh {
                        positions,
                        indices,
                        normals: Some(normals),
                        uvs: Some(uvs),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let (glb, _) = export_scene3d_to_glb(&disp_scene, 0.0, theme)?;
            Some((format!("{safe_stem}_displaced.glb"), glb))
        } else {
            None
        };

        Ok::<_, ZStudioError>((
            safe_stem,
            baked.width,
            baked.height,
            baked.coverage_ratio,
            baked.auto_unwrapped,
            baked.seam_count,
            out_files,
            sheet_png,
            displaced_glb,
        ))
    })
    .await
    .map_err(|e| ZStudioError::render(format!("mesh bake worker failed: {e}")))??;

    let base_dir_str = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("hub:{HUB_SUBDIR_ZSTUDIO}/bakes/{bake_name}"));
    let out_dir = resolve_output_path(ctx, &base_dir_str)?;
    tokio::fs::create_dir_all(&out_dir).await?;

    let mut written_maps = Vec::with_capacity(encoded_maps.len());
    for (filename, kind_slug, png_bytes) in &encoded_maps {
        let map_path = out_dir.join(filename);
        tokio::fs::write(&map_path, png_bytes).await?;
        let rel = format_display_rel_path(
            &map_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{filename}"),
        );
        written_maps.push(json!({
            "kind": kind_slug,
            "filename": filename,
            "path": rel,
            "bytes": png_bytes.len(),
        }));
    }

    let mut displaced_rel: Option<String> = None;
    if let Some((glb_name, glb_bytes)) = displaced_glb_opt {
        let glb_path = out_dir.join(&glb_name);
        tokio::fs::write(&glb_path, &glb_bytes).await?;
        displaced_rel = Some(format_display_rel_path(
            &glb_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{glb_name}"),
        ));
    }

    let sheet_name = format!("{bake_name}_bake_sheet.png");
    let sheet_path = out_dir.join(&sheet_name);
    tokio::fs::write(&sheet_path, &sheet_png).await?;
    let sheet_rel = format_display_rel_path(
        &sheet_path,
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &format!("{base_dir_str}/{sheet_name}"),
    );
    let vision_attached =
        attach_preview && !sheet_png.is_empty() && sheet_png.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
    let vault_ref = if sheet_rel.starts_with("hub:") {
        Some(sheet_rel.clone())
    } else {
        None
    };

    let payload = json!({
        "success": true,
        "action": "bake_mesh",
        "name": bake_name,
        "width": width,
        "height": height,
        "uv_coverage": coverage_ratio,
        "auto_unwrapped": auto_unwrapped,
        "uv_seams_padded": seam_count,
        "output_dir": format_display_rel_path(&out_dir, &ctx.workspace_dir, &ctx.hub_dir, &base_dir_str),
        "contact_sheet": sheet_rel,
        "displaced_mesh": displaced_rel,
        "maps": written_maps,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": sheet_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": sheet_png.len(),
        "vision_attached": vision_attached,
    }));
    Ok(out)
}

/// Pure-Rust Multi-Layer 3D PBR Texture Painting & Smart-Material Compositor (`texture_3d`):
/// evaluates Fill/Procedural/MaterialGraph/Decal/PaintStrokes/Group/Anchor stacks with Smart
/// Masks (EdgeWear, CavityDirt, TopDown, DrippingRust, UvBorderDistance, AnchorMicroDetail),
/// Height-to-Normal RNM, and 3D across-seam padding; exports engine-packed maps + optional `.glb`
/// + attached 512×512 PBR studio preview!
async fn handle_texture_3d(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZStudioError> {
    let theme_id = args
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_DECK_THEME_ID);
    let theme = resolve_theme(Some(theme_id));
    let pack_preset = parse_export_pack_preset(args.get("pack_preset").and_then(Value::as_str));
    let bit_depth_16 = args
        .get("bit_depth_16")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let export_glb = args
        .get("export_glb")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let render_preview = args
        .get("render_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let mut stack: TextureStackSpec = if let Some(ts) = args.get("texture_stack") {
        serde_json::from_value(ts.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `texture_stack` spec: {e}"),
                "Provide `{name, size, layers: [{kind: fill|procedural|material_graph|decal|paint_strokes|group|anchor, ...}]}`.",
            )
        })?
    } else if let Some(layers_val) = args.get("layers") {
        let layers: Vec<TextureLayer3D> = serde_json::from_value(layers_val.clone()).map_err(|e| {
            ZStudioError::invalid_arg(
                format!("invalid `layers` array: {e}"),
                "Provide an array of `TextureLayer3D` objects.",
            )
        })?;
        TextureStackSpec {
            name: args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("zenko_textured_3d")
                .to_string(),
            size: args
                .get("size")
                .or_else(|| args.get("material_size"))
                .and_then(Value::as_u64)
                .unwrap_or(512)
                .clamp(32, 2048) as u32,
            layers,
            ..Default::default()
        }
    } else {
        return Err(ZStudioError::invalid_arg(
            "`texture_3d` requires `texture_stack` or `layers`",
            "Provide a `texture_stack` object (or `layers: [...]` array) plus optional `mesh_path`, `script`, or `primitive`.",
        ));
    };

    if stack.layers.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "`texture_stack.layers` must not be empty",
            "Add at least one layer (`fill`, `procedural`, `material_graph`, `decal`, or `paint_strokes`).",
        ));
    }
    if let Some(sz) = args
        .get("size")
        .or_else(|| args.get("material_size"))
        .and_then(Value::as_u64)
    {
        stack.size = sz.clamp(32, 2048) as u32;
    }
    if let Some(n) = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        stack.name = n.to_string();
    }
    jail_texture_stack_paths(ctx, &mut stack.layers)?;

    let mesh_bytes_opt = if let Some(p) = args
        .get("mesh_path")
        .or_else(|| args.get("import_mesh_path"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            p,
            true,
        )
        .map_err(|e| {
            ZStudioError::invalid_arg(
                format!("`mesh_path` rejected: {e}"),
                "Use a valid relative workspace or `hub:` path to a `.glb`, `.obj`, or `.stl` file.",
            )
        })?;
        let ext = resolved
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("glb")
            .to_ascii_lowercase();
        let bytes = tokio::fs::read(&resolved).await?;
        Some((bytes, ext))
    } else {
        None
    };

    let script_opt = args
        .get("script")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let prim_slug = args
        .get("primitive")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let dsl_spec_opt = match script_opt.as_deref() {
        Some(src) => {
            let compiled = compile_zstudio_dsl(src, &std::collections::BTreeMap::new())?;
            let mut spec = compiled.into_scene_spec(Scene3DSpec::default());
            jail_scene3d_spec_paths(ctx, &mut spec)?;
            Some(spec)
        }
        None => None,
    };

    let (
        mat_name,
        map_w,
        map_h,
        layer_count,
        exported_files,
        glb_bytes_opt,
        preview_png_opt,
    ) = tokio::task::spawn_blocking(move || {
        let (mesh_raw, face_ids) = if let Some((bytes, ext)) = mesh_bytes_opt {
            let m = load_raw_mesh_from_bytes(&bytes, &ext)?;
            let ids = vec![1u32; m.indices.len()];
            (m, ids)
        } else if let Some(ref spec) = dsl_spec_opt {
            let flat = flatten_scene3d_public(spec, 0.0, theme)?;
            flatten_meshes_to_raw_with_ids(&flat)
        } else {
            let (slug, prim) = resolve_showcase_primitive(prim_slug.as_deref());
            let spec = Scene3DSpec {
                objects: vec![Object3D {
                    id: Some(slug.to_string()),
                    geometry: Some(prim),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let flat = flatten_scene3d_public(&spec, 0.0, theme)?;
            flatten_meshes_to_raw_with_ids(&flat)
        };

        let layer_count = stack.layers.len();
        let (baked_set, eff_mesh) = compose_texture_stack(&mesh_raw, None, Some(&face_ids), &stack)?;
        let files = pack_material_export_files(&baked_set, pack_preset, bit_depth_16)?;

        let (glb_opt, prev_opt) = if export_glb || render_preview {
            let tmp_dir = std::env::temp_dir().join(format!(
                "zenko_tex3d_{}_{}",
                std::process::id(),
                Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            let _ = std::fs::create_dir_all(&tmp_dir);
            let base_p = tmp_dir.join("base.png");
            let nrm_p = tmp_dir.join("nrm.png");
            let orm_p = tmp_dir.join("orm.png");
            let mut mat3d = Material3D::default();
            if let Ok(b_png) = baked_set.base_color_with_opacity_texture().encode_png_bytes(true)
                && std::fs::write(&base_p, b_png).is_ok()
            {
                mat3d.base_color_map_path = Some(base_p.display().to_string());
            }
            if let Ok(n_png) = baked_set.normal.encode_png(false, false)
                && std::fs::write(&nrm_p, n_png).is_ok()
            {
                mat3d.normal_map_path = Some(nrm_p.display().to_string());
            }
            if let Ok(o_png) = baked_set.pack_gltf_orm_texture().encode_png_bytes(false)
                && std::fs::write(&orm_p, o_png).is_ok()
            {
                mat3d.metallic_roughness_map_path = Some(orm_p.display().to_string());
                mat3d.ao_map_path = Some(orm_p.display().to_string());
            }
            if let Some(ref em) = baked_set.emissive {
                let em_p = tmp_dir.join("emissive.png");
                if let Ok(e_png) = em.encode_png(true, false)
                    && std::fs::write(&em_p, e_png).is_ok()
                {
                    mat3d.emissive_map_path = Some(em_p.display().to_string());
                }
            }
            let positions: Vec<[f32; 3]> = eff_mesh.vertices.iter().map(|v| v.pos.to_array()).collect();
            let normals: Vec<[f32; 3]> = eff_mesh.vertices.iter().map(|v| v.normal.to_array()).collect();
            let uvs: Vec<[f32; 2]> = eff_mesh.vertices.iter().map(|v| [v.uv.x, v.uv.y]).collect();
            let indices: Vec<u32> = eff_mesh.indices.iter().flatten().copied().collect();
            let textured_scene = Scene3DSpec {
                objects: vec![Object3D {
                    id: Some(baked_set.name.clone()),
                    geometry: Some(Primitive3D::CustomMesh {
                        positions,
                        indices,
                        normals: Some(normals),
                        uvs: Some(uvs),
                    }),
                    material: mat3d,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let glb_out = if export_glb {
                export_scene3d_to_glb(&textured_scene, 0.0, theme).ok().map(|(b, _)| b)
            } else {
                None
            };
            let prev_out = if render_preview {
                render_scene3d_to_png(&textured_scene, 512, 512, 0.0, theme).ok().map(|(b, _)| b)
            } else {
                None
            };
            let _ = std::fs::remove_dir_all(&tmp_dir);
            (glb_out, prev_out)
        } else {
            (None, None)
        };

        Ok::<_, ZStudioError>((
            baked_set.name,
            baked_set.map_width,
            baked_set.map_height,
            layer_count,
            files,
            glb_opt,
            prev_opt,
        ))
    })
    .await
    .map_err(|e| ZStudioError::render(format!("3D texture compositor worker failed: {e}")))??;

    let slug = sanitize_slug(&mat_name);
    let base_dir_str = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("hub:{HUB_SUBDIR_ZSTUDIO}/textured/{slug}"));
    let out_dir = resolve_output_path(ctx, &base_dir_str)?;
    tokio::fs::create_dir_all(&out_dir).await?;

    let mut written_maps = Vec::with_capacity(exported_files.len());
    for mf in &exported_files {
        let map_path = out_dir.join(&mf.filename);
        tokio::fs::write(&map_path, &mf.bytes).await?;
        let display_rel = format_display_rel_path(
            &map_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{}", mf.filename),
        );
        written_maps.push(json!({
            "filename": mf.filename,
            "usage": mf.usage,
            "mime_type": mf.mime_type,
            "path": display_rel,
            "bytes": mf.bytes.len(),
        }));
    }

    let mut glb_display: Option<String> = None;
    if let Some(glb_bytes) = glb_bytes_opt {
        let glb_name = format!("{slug}.glb");
        let glb_path = out_dir.join(&glb_name);
        tokio::fs::write(&glb_path, &glb_bytes).await?;
        glb_display = Some(format_display_rel_path(
            &glb_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{glb_name}"),
        ));
    }

    let mut preview_display: Option<String> = None;
    let mut preview_vault_ref: Option<String> = None;
    let mut preview_path_str: Option<String> = None;
    let mut preview_bytes_len = 0usize;
    let mut vision_attached = false;

    if let Some(png_bytes) = preview_png_opt {
        let prev_name = format!("{slug}_preview.png");
        let prev_path = out_dir.join(&prev_name);
        tokio::fs::write(&prev_path, &png_bytes).await?;
        let display_rel = format_display_rel_path(
            &prev_path,
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &format!("{base_dir_str}/{prev_name}"),
        );
        preview_bytes_len = png_bytes.len();
        vision_attached =
            attach_preview && preview_bytes_len > 0 && preview_bytes_len <= ZCRAFT_VISION_MAX_IMAGE_BYTES;
        preview_path_str = Some(prev_path.display().to_string());
        if display_rel.starts_with("hub:") {
            preview_vault_ref = Some(display_rel.clone());
        }
        preview_display = Some(display_rel);
    }

    let payload = json!({
        "success": true,
        "action": "texture_3d",
        "name": mat_name,
        "width": map_w,
        "height": map_h,
        "layer_count": layer_count,
        "pack_preset": pack_preset,
        "output_dir": format_display_rel_path(&out_dir, &ctx.workspace_dir, &ctx.hub_dir, &base_dir_str),
        "glb_output": glb_display,
        "preview": preview_display,
        "maps": written_maps,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    if let Some(p_str) = preview_path_str {
        out.metadata = Some(json!({
            "path": p_str,
            "hub_path": preview_vault_ref,
            "bytes": preview_bytes_len,
            "vision_attached": vision_attached,
        }));
    }
    Ok(out)
}

fn normalize_op_tag(raw: &Value) -> Value {
    let mut cloned = raw.clone();
    if let Some(obj) = cloned.as_object_mut() {
        if !obj.contains_key("op")
            && let Some(kind_val) = obj.remove("kind")
        {
            obj.insert("op".into(), kind_val);
        }
        // Flatten optional nested `props` / `fields` / `patch` maps on `set_node` so both
        // flat `{op:"set_node",target_id:"x",text:"hi"}` and nested `{op:"set_node",target_id:"x",props:{text:"hi"}}` work cleanly.
        if obj.get("op").and_then(Value::as_str) == Some("set_node") {
            for wrapper in ["props", "fields", "patch"] {
                if let Some(Value::Object(nested)) = obj.remove(wrapper) {
                    for (k, v) in nested {
                        obj.entry(k).or_insert(v);
                    }
                }
            }
        }
    }
    cloned
}

fn resolve_output_path(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZStudioError> {
    let trimmed = raw.trim();
    // Prevent bare filenames (e.g. `monarch-butterfly.glb`) from polluting `$HOME` when Zenko is
    // opened with bare `$HOME` as its default workspace: route cleanly into `hub:zstudio/`.
    let effective = if !trimmed.starts_with(zenko_core::HUB_PATH_PREFIX)
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.is_empty()
        && zenko_core::is_user_home_dir(&ctx.workspace_dir)
    {
        format!("hub:{HUB_SUBDIR_ZSTUDIO}/{trimmed}")
    } else {
        trimmed.to_string()
    };
    resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, &effective, false).map_err(|e: ZenkoError| {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_tool_ctx(root: &Path) -> ToolContext {
        let ws = root.join("ws");
        let data = root.join("data");
        let hub = root.join("hub");
        let _ = std::fs::create_dir_all(&ws);
        let _ = std::fs::create_dir_all(&data);
        let _ = std::fs::create_dir_all(&hub);
        ToolContext {
            session_id: "zstudio-test-sess".into(),
            workspace_dir: ws,
            data_dir: data,
            hub_dir: hub,
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 65_536,
            headless_no_wait: true,
            demote_bg: Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        }
    }

    #[test]
    fn parse_motion_spec_normalizes_nested_transition_object_and_string() {
        let args = json!({
            "action": "create_video",
            "width": 640,
            "height": 360,
            "fps": 24,
            "scenes": [
                {
                    "duration_sec": 1.0,
                    "root": { "kind": "text", "text": "Intro" }
                },
                {
                    "duration_sec": 1.5,
                    "transition": { "kind": "crossfade", "duration_sec": 0.35 },
                    "root": { "kind": "text", "text": "Scene 2" }
                },
                {
                    "duration_sec": 1.0,
                    "transition": "wipe_left",
                    "root": { "kind": "text", "text": "Scene 3" }
                }
            ]
        });
        let spec = parse_motion_spec(&args).expect("parse nested transition");
        assert_eq!(spec.scenes.len(), 3);
        assert_eq!(spec.scenes[1].transition_in, SceneTransitionKind::Crossfade);
        assert!((spec.scenes[1].transition_sec.unwrap_or(0.0) - 0.35).abs() < 1e-4);
        assert_eq!(spec.scenes[2].transition_in, SceneTransitionKind::WipeLeft);
    }

    #[tokio::test]
    async fn create_material_accepts_preset_and_strips_png_extension_from_output_dir() {
        let root = std::env::temp_dir().join(format!("zenko_zstudio_mat_{}", zenko_core::new_id()));
        let ctx = test_tool_ctx(&root);
        let tool = ZStudioTool::new();

        // Schema must explicitly allow material presets under `preset`
        let spec = tool.spec();
        let preset_enum = spec.parameters["properties"]["preset"]["enum"]
            .as_array()
            .expect("preset enum");
        assert!(
            preset_enum
                .iter()
                .any(|v| v.as_str() == Some("worn_painted_metal")),
            "preset enum should include MATERIAL_PRESET_NAMES"
        );

        let out = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_material",
                    "preset": "worn_painted_metal",
                    "material_size": 64,
                    "output": "hub:zstudio/worn_metal_preview.png"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_material");
        assert!(!out.is_error, "create_material failed: {}", out.content);
        let parsed: Value = serde_json::from_str(&out.content).expect("json");
        assert_eq!(parsed["preview"], "hub:zstudio/worn_metal_preview.png");
        assert_eq!(parsed["output_dir"], "hub:zstudio/worn_metal_preview");
        let preview_file = ctx.hub_dir.join("zstudio/worn_metal_preview.png");
        let map_dir = ctx.hub_dir.join("zstudio/worn_metal_preview");
        assert!(preview_file.is_file(), "preview PNG must be a file, not a directory");
        assert!(map_dir.is_dir(), "texture map directory must use stripped stem");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn mix_audio_accepts_top_level_soundtrack_and_sfx_events() {
        let root = std::env::temp_dir().join(format!("zenko_zstudio_aud_{}", zenko_core::new_id()));
        let ctx = test_tool_ctx(&root);
        let tool = ZStudioTool::new();

        let out = tool
            .execute(
                &ctx,
                json!({
                    "action": "mix_audio",
                    "soundtrack": "warm_ambient",
                    "duration_sec": 2.0,
                    "sfx_events": [
                        { "kind": "whoosh", "time_sec": 0.4, "gain_db": -8.0 },
                        { "kind": "chime", "time_sec": 1.1, "gain_db": -6.0 }
                    ],
                    "output": "hub:zstudio/direct_mix.wav"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("mix_audio");
        assert!(!out.is_error, "mix_audio failed: {}", out.content);
        let wav_path = ctx.hub_dir.join("zstudio/direct_mix.wav");
        assert!(wav_path.is_file(), "direct mix WAV must be written");
        let probe = probe_media_metadata(&wav_path.display().to_string()).expect("probe wav");
        assert!(
            probe.duration_sec.unwrap_or(0.0) >= 1.8,
            "direct mix WAV duration should be ~2s, got {:?}",
            probe.duration_sec
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn create_3d_inspect_loads_import_mesh_and_preserves_explicit_view_override() {
        let root = std::env::temp_dir().join(format!("zenko_zstudio_3d_{}", zenko_core::new_id()));
        let ctx = test_tool_ctx(&root);
        let tool = ZStudioTool::new();

        // 1. Export a tiny 2-part .glb via stateful scene_id
        let export = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_3d",
                    "scene_id": "rig_state_test",
                    "script": "body = box(1,1,1)\nhead = sphere(0.4) | on(body)",
                    "view": "iso",
                    "width": 160,
                    "height": 160,
                    "out": ["hub:zstudio/two_part.glb", "hub:zstudio/iso.png"]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_3d export");
        assert!(!export.is_error, "export failed: {}", export.content);

        // 2. Inspecting an imported .glb directly on `tx: inspect` must load parts before inspecting
        let inspect = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_3d",
                    "tx": "inspect",
                    "import_mesh_path": "hub:zstudio/two_part.glb"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_3d inspect import");
        assert!(!inspect.is_error, "inspect failed: {}", inspect.content);
        let inspect_json: Value = serde_json::from_str(&inspect.content).expect("inspect json");
        let parts = inspect_json["stats"]["parts"]
            .as_array()
            .expect("stats.parts array");
        assert!(
            parts.len() >= 2,
            "tx: inspect with import_mesh_path must return imported sub-parts, got {parts:?}"
        );

        // 3. Reusing stateful `scene_id` with explicit `view: "quad"` must override stored `iso`
        let quad = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_3d",
                    "scene_id": "rig_state_test",
                    "view": "quad",
                    "width": 200,
                    "height": 200,
                    "output": "hub:zstudio/quad_override.png"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_3d quad override");
        assert!(!quad.is_error, "quad override failed: {}", quad.content);
        let quad_json: Value = serde_json::from_str(&quad.content).expect("quad json");
        assert_eq!(quad_json["view"], "quad");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn create_svg_respects_explicit_png_webp_and_pdf_formats() {
        let root = std::env::temp_dir().join(format!("zenko_zstudio_svgfmt_{}", zenko_core::new_id()));
        let ctx = test_tool_ctx(&root);
        let tool = ZStudioTool::new();

        // 1. Default `create_svg` (no format, no raster ext) still produces SVG
        let svg_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_svg",
                    "width": 200,
                    "height": 100,
                    "output": "hub:zstudio/default_vec.svg",
                    "layers": [{ "kind": "rect", "x": 10, "y": 10, "width": 180, "height": 80, "fill": "#ea5829" }]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_svg default");
        assert!(!svg_out.is_error, "svg failed: {}", svg_out.content);
        let svg_bytes = std::fs::read(ctx.hub_dir.join("zstudio/default_vec.svg")).expect("read svg");
        assert!(String::from_utf8_lossy(&svg_bytes).contains("<svg"));

        // 2. Explicit `format: "png"` on `create_svg` rasterizes to real PNG bytes (PNG magic header)
        let png_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_svg",
                    "format": "png",
                    "width": 200,
                    "height": 100,
                    "output": "hub:zstudio/rasterized_from_svg.png",
                    "layers": [{ "kind": "rect", "x": 10, "y": 10, "width": 180, "height": 80, "fill": "#ea5829" }]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_svg as png");
        assert!(!png_out.is_error, "svg->png failed: {}", png_out.content);
        let png_bytes =
            std::fs::read(ctx.hub_dir.join("zstudio/rasterized_from_svg.png")).expect("read png");
        assert!(
            png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "create_svg(format=\"png\") must emit real PNG magic bytes"
        );

        // 3. Extension-inferred `.pdf` on `create_svg` emits real PDF header
        let pdf_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "create_svg",
                    "width": 200,
                    "height": 100,
                    "output": "hub:zstudio/vector_from_svg.pdf",
                    "layers": [{ "kind": "rect", "x": 10, "y": 10, "width": 180, "height": 80, "fill": "#ea5829" }]
                }),
                CancellationToken::new(),
            )
            .await
            .expect("create_svg as pdf");
        assert!(!pdf_out.is_error, "svg->pdf failed: {}", pdf_out.content);
        let pdf_bytes =
            std::fs::read(ctx.hub_dir.join("zstudio/vector_from_svg.pdf")).expect("read pdf");
        assert!(
            pdf_bytes.starts_with(b"%PDF-"),
            "create_svg(output=\"...pdf\") must emit real PDF bytes"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
