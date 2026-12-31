//! Zenko ZStudio — 100% pure-Rust browserless visual media, SVG, diagram, and motion
//! graphics engine (zero Chromium, zero Node.js, zero Python, zero external runtimes).
//!
//! Phase 1 capabilities:
//! - Unified declarative Scene Graph IR (`scene`) sharing Zenko's 60/30/10 themes & `FontBundle`
//! - Deterministic Flexbox / Grid / Stack layout solver + visual contrast/overflow QA audit (`layout`)
//! - Direct SIMD `vello_cpu` rasterization to PNG & WebP with OpenType `rustybuzz` shaping (`render_raster`)
//! - Crisp standalone SVG 1.1/2.0 serializer (`render_svg`)
//! - Pure-Rust Sugiyama layered graph & multi-diagram engine (`diagram`: Flowchart, Architecture, Sequence, State, ERD, Mindmap)
//! - Zero-regex SVG path parser with elliptical arcs & parametric Bezier trim (`svg_path`)
//! - 8 declarative 60/30/10 studio templates (`templates`)

pub mod anime_motion;
pub mod audio;
pub mod audio_dsp;
pub mod brand_recipes;
pub mod captions;
pub mod compositor;
pub mod constants;
pub mod darkroom;
pub mod deck_video;
pub mod diagram;
pub mod encode_anim;
pub mod encode_video;
pub mod engine3d;
pub mod error;
pub mod html_compile;
pub mod layout;
pub mod motion;
pub mod nle;
pub mod nle_ops;
pub mod photo_algo;
pub mod photo_ops;
pub mod project;
pub mod qa_diff;
pub mod render_raster;
pub mod render_svg;
pub mod scene;
pub mod storyboard;
pub mod svg_path;
pub mod templates;
pub mod text_shape;
pub mod timeline;
pub mod vector;
pub mod vector_ops;
pub mod vfx;

pub use anime_motion::{
    AudioEnvelopeCurve, Camera2D, CurveEasing, KeyframeStop, SplitTextMode, SplitTextPreset,
    SplitUnitTransform, StaggerAxis, StaggerOrigin, StaggerSpec, eval_curve_easing, eval_keyframes,
    eval_scramble_text, eval_split_unit_transform, eval_stagger_delay_sec, sample_audio_lipsync_at,
    split_text_units,
};
pub use audio::{
    AudioAutomationCurve, AudioAutomationPoint, AudioBandKind, AudioFadeCurve, AudioFxOp,
    AudioMixBus, AudioMixClip, AudioMixReceipt, AudioMixSpec, AudioMixTrack, AudioTrackRole,
    BROADCAST_SAMPLE_RATE, BiquadF64, BiquadKind, EqBandSpec, LoudnessReport, MultiBandEnvelope,
    RationalFrameRate, StereoAudio, TICKS_PER_SECOND, Tick, TimeRange, WaveformSyncResult,
    apply_audio_fx_op, apply_audio_fx_stack, compute_smart_duck_envelope, constant_power_pan_gains,
    decode_wav_stereo_f32, extract_multiband_at, fx_stack_latency_samples,
    measure_bs1770_loudness, measure_true_peak_linear, normalize_stereo_bs1770, render_audio_mix,
    resample_kaiser_sinc, sample_audio_band_at, sync_audio_gcc_phat, wsola_time_stretch_stereo,
};
pub use audio_dsp::{
    AudioAnalysisReport, DEFAULT_STUDIO_AUDIO_RATE, DecodedMonoAudio, SFX_KINDS, SOUNDTRACK_KINDS,
    SfxEvent, SfxKind, SilenceWindow, SoundtrackKind, analyze_wav_audio, decode_wav_mono_f32,
    encode_mono_f32_to_wav, extract_frame_spectrum, extract_frame_waveform, fft_radix2_magnitudes,
    measure_lufs_and_peak, mix_voice_bgm_and_sfx, normalize_lufs_with_limiter,
    resample_mono_linear, synthesize_sfx_pcm, synthesize_soundtrack_wav,
};
pub use brand_recipes::{
    BrandKitSpec, BrandMotionTone, ExtractedWebBrand, STUDIO_RECIPES, StudioRecipeDescriptor,
    apply_brand_kit_to_motion, compile_studio_recipe, compile_website_to_motion_spec,
    extract_brand_from_html_or_css, list_studio_recipes, reflow_motion_spec_for_preset,
    sanitize_slug,
};
pub use captions::{
    CaptionPage, CaptionStyle, CaptionWord, align_cue_to_words, align_transcript_to_forced_words,
    create_tiktok_caption_pages, parse_srt, parse_vtt, serialize_srt, words_to_caption_cues,
};
pub use compositor::{
    CinemaFxOp, ColorMatchStats, EchoOperator, EchoSpec, Perspective25DSpec, ResponsiveTimeSpec,
    ShapeOperator, SpatialKeyframe, SpatialMotionPath, SpatialSample, TextAnimatorSpec,
    TextAnimatorUnitResult, TextRangeShape, TrackMatteKind, apply_adjustment_layer_to_pixmap,
    apply_bt2390_hdr_tonemap_f32, apply_cinema_fx_op_linear, apply_cinema_fx_stack_linear,
    apply_cinema_fx_stack_pixmap, apply_shape_operators, apply_track_matte_pixmaps,
    blend_pixmaps_linear_weighted, bt2390_eetf_nits, composite_echo_stack_linear,
    encode_timeline_to_lottie_json, estimate_adaptive_blur_samples, eval_responsive_time_sec,
    eval_text_animator_unit, extract_color_match_stats, linear_f32_to_pixmap,
    pixmap_to_linear_f32, retime_roving_keyframes, retime_roving_spatial,
    solve_and_apply_color_match, warp_pixmap_perspective_25d,
};
pub use constants::{
    CANVAS_PRESETS, CanvasPreset, DEFAULT_ANIM_FPS, DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH,
    DIAGRAM_KIND_NAMES, DiagramKind, MAX_ANIM_DIM, MAX_ANIM_FRAMES, MAX_ANIM_FPS, MAX_CANVAS_DIM,
    MIN_CANVAS_DIM, RankDirection, Rgba8, STUDIO_ANIM_FORMATS, STUDIO_IMAGE_FORMATS,
    STUDIO_TEMPLATES, STUDIO_VIDEO_FORMATS, StudioAnimFormat, StudioImageFormat,
    StudioTemplateDescriptor, StudioVideoFormat, VideoEncoderMode, resolve_canvas_preset,
};
pub use photo_algo::{
    BayerPattern, BlendIfChannel, BlendIfRange, BlendIfSpec, BlurGallerySpec,
    ColorAdaptationLevel, ContentAwareFillOptions, DemosaicMethod, DetectedFace, FieldBlurPin,
    FoundPhoto, ImageStackMode, LayerStyleEffect, LiquifyStroke, LiquifyTool, MaxFlowGraph,
    PanoramaLayout, PerspectivePlane, PhotoDocumentSpec, PhotoLayerNode, PuppetMode, PuppetPin,
    PuppetWarpSpec, RawDevelopOptions, RefineEdgeParams, Relight3DSpec, RetouchStroke,
    RetouchToneRange, RetouchTool, RotationAdaptationLevel, ShadowsHighlightsBilateralSpec,
    SmartSelectMode, StrokePosition, apply_blur_gallery_linear, apply_color_to_alpha_f32,
    apply_liquify_linear, apply_perspective_warp_linear, apply_puppet_warp_linear,
    apply_relight_3d_linear, apply_retouch_strokes_linear, apply_shadows_highlights_bilateral,
    apply_smart_cutout_linear, auto_pyramid_levels, auto_scan_crop, blend_multiband_linear,
    composite_with_blend_if_linear, content_aware_fill_melding, decode_raw_dng_linear,
    decontaminate_colors_voronoi, demosaic_bayer_linear, detect_faces_linear,
    detect_scanned_photos, edt_2d, edt_2d_with_voronoi, encode_bayer_dng_u16, fuse_focus_stack,
    fuse_image_stack, grabcut_rect_mask, guided_filter_color_f32, guided_filter_gray_f32,
    is_raw_dng_tiff, poisson_seamless_clone, refine_alpha_matte, render_photo_document,
    seam_carve_linear, select_focus_mask, select_sky_mask, select_subject_mask,
    solve_poisson_membrane, stitch_panorama,
};
pub use darkroom::{
    COLOR_GRADE_PRESET_TABLE, ColorGradePresetDescriptor, ColorWheelAdjust, ColorWheelsSpec,
    HslBandAdjust, HslColorMixerSpec, InpaintMode, InpaintRegion, LensCorrectionSpec,
    LinearImageF32, MaskCombineOp, MaskLayerSpec, MaskShapeSpec, MaskSpec, PhotoScopesReport,
    ToneRecoverySpec, apply_chroma_key_despill_f32, apply_clarity_and_texture,
    apply_color_wheels_f32, apply_crystal_grain_f32, apply_dehaze, apply_denoise_2d,
    apply_exif_orientation, apply_highlight_vignette_f32, apply_hsl_mixer_f32,
    apply_inpaint_regions, apply_lens_correction_f32, apply_smart_sharpen_f32,
    apply_tone_recovery_f32, bake_ops_to_cube_lut, composite_layer_linear_f32,
    compute_photo_scopes, decode_hdr_rgbe, decode_image_linear_f32, decode_jpeg_rgba_pure_rust,
    decode_tiff_linear_f32, encode_hdr_rgbe, encode_jpeg_baseline, encode_tiff_linear,
    evaluate_mask_f32, fuse_exposure_bracket_mertens, linear_to_srgb_u8, par_fill_indexed,
    par_for_rows, parse_jpeg_exif_orientation, render_scopes_rgba, resize_lanczos3_f32,
    resolve_color_grade_preset, rotate_arbitrary_f32, safe_clamp_f32,
};
pub use deck_video::{
    CompiledDeckVideoPlan, DeckToVideoOptions, compile_markdown_to_motion_spec,
    compile_pdf_to_motion_spec, compile_pptx_to_motion_spec, estimate_speech_duration_sec,
    split_text_to_caption_cues,
};
pub use diagram::{
    DiagramEdgeSpec, DiagramGroupSpec, DiagramNodeSpec, DiagramSpec, SequenceMessageSpec,
    compile_diagram_to_scene,
};
pub use encode_anim::{
    StudioAnimReceipt, encode_pixmaps_to_animated_webp, encode_pixmaps_to_apng,
    encode_pixmaps_to_gif, encode_timeline_to_animated_svg, render_studio_animation,
};
pub use encode_video::{
    StudioVideoReceipt, concat_scene_wav_tracks, encode_pixmaps_to_pure_rust_mp4,
    encode_pixmaps_to_video, encode_timeline_streaming, ffmpeg_is_available, render_studio_video,
    wav_duration_sec,
};
pub use engine3d::{
    AnalyticSurface, AnchorSourceChannel, AssemblyContactKind, AssemblyLintReport, Axis3D,
    BakedMaterialSet, BakedMeshMaps, BooleanOp3D, Camera3DSpec, CameraSpline3D, ChannelSource,
    ColorRampStop, CompiledDsl3D, DEFAULT_BAKE_AO_SAMPLES, DEFAULT_BAKE_DIM,
    DEFAULT_BAKE_PADDING_PX, DEFAULT_BAKE_THICKNESS_SAMPLES, DEFAULT_MATERIAL_CACHE_BYTES,
    DEFAULT_MATERIAL_MAP_DIM, DEFAULT_SPOT_WELD_EPS, DVec3, DecalStampShape, DeformKind3D, DfgLut,
    DfmCheckItem, DfmPrintReport, DilationMap, DistanceMetric, Dof3DSpec, Easing3D,
    Environment3DSpec, EnvironmentPreset3D, EquirectHdr, Export3DFormat, ExportPackPreset,
    ExportedMapFile, FaceTag, FbmStyle, FloodFillMode, Fog3DSpec, FxScatterBlend, FxStampShape,
    HeightBlendMode, HeightMaskSpec, Keyframe3D, Light3D, LinearPattern3D, LoopMode3D,
    MATERIAL_PRESET_NAMES, MAX_3D_FUSED_OUTPUTS, MAX_BAKE_DIM, MAX_MATERIAL_GRAPH_NODES,
    MAX_MATERIAL_MAP_DIM, MAX_PAINT_STROKES_PER_LAYER, MAX_SMART_MASK_OPS,
    MAX_TEXTURE_STACK_DEPTH, MAX_TEXTURE_STACK_LAYERS, MIN_BAKE_DIM, MIN_MATERIAL_MAP_DIM,
    MaskCombineMode, MatNodeOp, MatNodeSpec, Material3D, MaterialCookCache, MaterialGraphSpec,
    MathExpr, MeshBakeConfig, MeshBakeMapKind, MeshInvariants, MeshOp3D, NormalCombineMode,
    Object3D, PaintStroke3D, PairClearanceReport, PartAnimation3D, PartFeatureReport, PartGroup3D,
    PartMatchMode3D, PbrChannelUsage, PlaneF32, PolyFace, PolyMesh, PostFx3D, Primitive3D,
    ProceduralTexture3D, Projection3D, ProjectionMode3D, RadialPattern3D, SHOWCASE_PRIMITIVES,
    Scene3DObserveDelta, Scene3DPartSummary, Scene3DSessionStore, Scene3DSpec, Scene3DStats,
    Scene3DTxOp, SdfNode3D, SectionSliceReport, SemanticSelector3D, ShadingMode3D, SlopeBlurMode,
    SmartMaskOp, StackProceduralKind, SymmetryMode3D, SymmetryReport, Texture2D, TextureLayer3D,
    TextureLayerKind, TextureStackSpec, TextureWrapMode, TilePatternKind, ToneMapping3D,
    TransactionalScene3D, UvGBuffer, UvPaintLayer, UvPaintSpec, UvSeamPair, UvTransform2D,
    Vec3 as Vec3D, ViewPreset3D, VoronoiMode, WallThicknessStats, WeldedVertexGroups,
    analyze_part_features, apply_mesh_ops, audit_3d_print_dfm, audit_scene3d_dfm, bake_mesh_maps,
    bake_procedural_material_to_textures, bake_uv_paint_textures, boolean_batch_subtract_exact,
    boolean_csg_exact, build_across_seam_pairs, build_iso_thread_mesh, build_loft_mesh,
    build_nurbs_tube_mesh, build_parametric_grid_mesh, build_parametric_surface_mesh,
    build_sweep_mesh, combine_tangent_normals,
    compile_material_preset, compile_zstudio_dsl, compose_texture_stack,
    compute_mikktspace_tangents, compute_part_clearance, compute_welded_cage_normals,
    compute_welded_vertex_curvature, cook_material_graph, delight_albedo_linear, detect_uv_seams,
    displace_mesh_by_height_map, displace_mesh_by_plane, eval_catmull_rom_3d,
    export_animated_scene3d_to_glb, export_baked_material_showcase_glb, export_materialx_mtlx,
    export_scene3d_to_3mf,
    export_scene3d_to_blueprint_svg, export_scene3d_to_glb, export_scene3d_to_obj,
    export_scene3d_to_step, export_scene3d_to_stl, extract_pbr_from_photo, flatten_scene3d_public,
    import_glb_bytes, import_obj_str, import_stl_bytes, lint_assembly, make_tileable_linear,
    pack_material_export_files, pull_push_pad_plane, render_scene3d_to_pixmap,
    render_scene3d_to_png, render_scene3d_to_rgba8, resolve_showcase_primitive,
    section_slice_mesh, select_edges, select_faces,
    simplify_coplanar_poly, solve_fabrik_chain_3d, unwrap_lscm_in_place, unwrap_lscm_with_angle,
    write_blueprint_svg, write_scene_to_3mf, write_scene_to_obj_with_mtl, write_scene_to_step,
};
pub use error::{ZStudioError, ZStudioResult};
pub use html_compile::{
    HtmlCompileOptions, HtmlRenderEngineMode, compile_html_to_canvas, compile_html_to_motion,
    detect_browser_required_features, html_has_scene_blocks, wrap_html_for_browser_capture,
};
pub use layout::{DrawCmd, ResolvedScene, format_counter_number, resolve_scene};
pub use motion::{
    EasingKind, FrameClock, SpringConfig, StudioRng, eval_cubic_bezier, eval_spring,
    eval_track_local_time, fbm_2d, interpolate_clamped, interpolate_rgba_oklab, noise_2d, noise_3d,
};
pub use nle::{
    MAX_NLE_CLIPS, MAX_NLE_OVERLAYS, NleClip, NleColorGrade, NleEditSpec, NleOverlay, NleReceipt,
    NleTransitionKind, export_motion_to_otio_json, export_nle_to_otio_json, render_nle_edit,
};
pub use nle_ops::{
    AnimatedPowerWindow, BezierMaskKeyframe, BezierVertex, DEFAULT_LZ4_CACHE_BYTES,
    DEFAULT_MIN_SHOT_SEC, DEFAULT_OPTICAL_FLOW_LEVELS, DEFAULT_SCENE_CUT_THRESHOLD, Lz4CacheStats,
    Lz4FrameCache, MAX_MULTITRACK_LANES, MediaAudioProbe, MediaKeyInterp, MediaKeyframe,
    MediaKeyframeTrack, MediaProbeReport, MediaVideoProbe, MotionTrackMethod, MotionTransform2D,
    MulticamAngle, MulticamSwitch, NleAdjustmentClip, NleEditOp, NleEditReceipt, NleVideoTrack,
    OpticalFlowField, ProxyPolicy, STREAM_RENDER_CHUNK_FRAMES, SceneCut, SceneCutReport,
    SpeedRampCurve, SpeedRampNode, StabilizeEdgeMode, WarpStabilizeSpec, apply_auto_reframe_frames,
    apply_nle_edit_ops, compile_multicam_to_nle_clips, compute_auto_reframe_crops,
    detect_scene_cuts_file, detect_scene_cuts_rgba, estimate_optical_flow_lk, export_nle_to_edl,
    export_nle_to_fcpxml, flatten_nested_sequence, import_edl_to_nle_spec,
    import_fcpxml_to_nle_spec, import_otio_to_nle_spec, interpolate_frame_optical_flow,
    lz4_compress_block, lz4_decompress_block, probe_media_metadata, propagate_power_window_track,
    rasterize_power_window_mask, resolve_proxy_path, stabilize_frames_warp, track_motion_2d,
    track_planar_quad, warp_rgba_backward,
};
pub use photo_ops::{
    BLEND_MODE_NAMES, BlendMode, ImageHistogram, Lut3D, PHOTO_LUT_PRESETS, PhotoEditReceipt,
    PhotoOp, RgbaImage, apply_photo_pipeline, apply_photo_pipeline_f32, blend_rgb,
    build_curve_lut, composite_layer, composite_premul_source_over, decode_image_rgba,
    gaussian_blur_in_place, oklab_to_srgb, pixmap_to_rgba_image, srgb_to_oklab,
};
pub use project::{
    MAX_PROJECT_HISTORY, NodePatchFields, PROJECT_SCHEMA_VERSION, ProjectInspectSummary,
    ProjectPatchOp, ProjectPatchReceipt, StudioMaterialSpec, StudioPhotoSpec, StudioProjectFile,
    StudioProjectPayload, SubMeshMaterialOverrideSpec, apply_project_patches, inspect_project,
};
pub use qa_diff::{
    ExtractedPalette603010, ReferencePacingReport, ReferenceShotSegment, SafeZoneAudit,
    SafeZoneProfile, SnapshotFrameOutput, VisualDiffReport, analyze_reference_gif_bytes,
    analyze_reference_rgba_sequence, audit_scene_safe_zones, compare_png_renders,
    decode_png_to_rgba8, extract_dominant_60_30_10_palette, pixmap_to_straight_rgba8,
    render_snapshot_frames,
};
pub use render_raster::{
    StudioRasterSession, blend_pixmaps_average, composite_pixmaps_transition, encode_rgba8_to_webp,
    render_scene_to_pixmap, render_scene_to_png, render_scene_to_webp, rgba8_to_premul_pixmap,
};
pub use render_svg::render_scene_to_svg;
pub use scene::{
    AudioVisualizerStyle, BackgroundSpec, BoxStyle, DeviceFrameKind, FlexAlign, FlexJustify,
    GradientPaintSpec, GradientStopSpec, ImageFit, LayoutAudit, PaintSpec, ResolvedPaint,
    SceneNode, ShadowSpec, StudioCanvasSpec, StudioRenderReceipt, TerminalEntry, TextAlign,
};
pub use storyboard::{
    MotionQaReport, StoryboardReceipt, compose_pixmaps_contact_sheet_grid_png,
    compose_pixmaps_contact_sheet_png, render_motion_storyboard,
    render_motion_storyboard_with_safe_zone,
};
pub use svg_path::{
    bez_path_to_svg_d, interpolate_bez_path, interpolate_svg_path_d, parse_svg_path_d,
    trim_bez_path,
};
pub use templates::{
    StudioTemplateInfo, compile_studio_template, find_studio_template, list_studio_templates,
};
pub use timeline::{
    CaptionCue, CompiledMotionTimeline, CompiledSceneEntry, EntrancePreset, MotionProperty,
    MotionSceneSpec, MotionTrack, SceneTransitionKind, StudioMotionSpec,
};
pub use vector::{
    EnvelopeWarpSpec, HalftoneShape, ImageTraceOptions, ImageTraceResult, ImportedSvgMeta,
    MeshCellPatch, MeshGradientSpec, ShapeBlendStep, StrokeCap, StrokeJoin, SvgOptimizeOptions,
    SvgOptimizeReport, TextOutlineOptions, TracedVectorLayer, VectorFillRule, VectorFilterSpec,
    VectorPatternKind, VectorPatternSpec, WidthProfileStop, bez_path_to_compact_svg_d,
    blend_bez_paths_steps, boolean_bez_paths_smooth, build_arc_path, build_arrow_path,
    build_regular_polygon_path, build_spiral_path, build_star_path, compile_svg_dom_to_commands,
    expand_stroke_to_path, expand_variable_width_stroke, fit_cubic_bezier_chain,
    generate_vector_halftone, optimize_svg, refit_bez_path_cubics, tessellate_mesh_gradient,
    text_to_bez_path, trace_image_to_svg, warp_bez_path_envelope,
};
pub use vector_ops::{
    PATH_BOOLEAN_OPS, PathBooleanOp, PathSample, PathSampler, RepeaterMode, boolean_bez_paths,
    boolean_svg_d_list, offset_bez_path, render_scene_to_pdf, simplify_bez_path,
};
pub use vfx::{
    LoopMode, MASK_REVEAL_KINDS, MaskRevealKind, MotionExpression, PARTICLE_PRESETS,
    ParticlePreset, ParticleShape, build_mask_reveal_path, emit_particle_commands,
    eval_motion_expression, eval_track_value_with_loop,
};

use serde_json::Value;

/// Renders a `StudioCanvasSpec` to the requested output format (`svg`, `png`, `webp`, or `pdf`)
/// along with a structured `StudioRenderReceipt` containing layout/contrast QA metrics.
pub fn render_studio_scene(
    spec: &StudioCanvasSpec,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let resolved = resolve_scene(spec)?;
    let bytes = match format {
        StudioImageFormat::Svg => render_scene_to_svg(&resolved).into_bytes(),
        StudioImageFormat::Png => render_scene_to_png(&resolved)?,
        StudioImageFormat::Webp => render_scene_to_webp(&resolved)?,
        StudioImageFormat::Jpeg => {
            let pm = render_scene_to_pixmap(&resolved)?;
            encode_jpeg_baseline(&pixmap_to_rgba_image(&pm), None)?
        }
        StudioImageFormat::Tiff => {
            let pm = render_scene_to_pixmap(&resolved)?;
            let lin = LinearImageF32::from_rgba8(&pixmap_to_rgba_image(&pm));
            encode_tiff_linear(&lin, false)?
        }
        StudioImageFormat::Hdr => {
            let pm = render_scene_to_pixmap(&resolved)?;
            let lin = LinearImageF32::from_rgba8(&pixmap_to_rgba_image(&pm));
            encode_hdr_rgbe(&lin)?
        }
        StudioImageFormat::Pdf => render_scene_to_pdf(&resolved)?,
    };
    let receipt = StudioRenderReceipt {
        format: format.extension().to_string(),
        width: resolved.width,
        height: resolved.height,
        bytes: bytes.len(),
        theme: resolved.theme_id.to_string(),
        audit: resolved.audit,
    };
    Ok((bytes, receipt))
}

/// Compiles and renders a `DiagramSpec` directly to SVG, PNG, or WebP.
pub fn render_studio_diagram(
    spec: &DiagramSpec,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let scene = compile_diagram_to_scene(spec)?;
    render_studio_scene(&scene, format)
}

/// Compiles and renders a named ZStudio template directly to SVG, PNG, or WebP.
pub fn render_studio_template(
    template_id: &str,
    data: Option<&Value>,
    theme: Option<String>,
    preset_override: Option<String>,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let scene = compile_studio_template(template_id, data, theme, preset_override)?;
    render_studio_scene(&scene, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn phase1_all_8_templates_render_svg_png_and_webp_cleanly() {
        assert_eq!(list_studio_templates(None).len(), 8);
        for desc in STUDIO_TEMPLATES {
            let (svg_bytes, svg_rcpt) =
                render_studio_template(desc.id, None, None, None, StudioImageFormat::Svg)
                    .unwrap_or_else(|e| panic!("svg failed for {}: {e}", desc.id));
            let svg = String::from_utf8(svg_bytes).expect("valid utf8 svg");
            assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
            assert!(svg_rcpt.audit.draw_command_count >= 4);

            let (png_bytes, png_rcpt) = render_studio_template(
                desc.id,
                None,
                None,
                Some("avatar".into()),
                StudioImageFormat::Png,
            )
            .unwrap_or_else(|e| panic!("png failed for {}: {e}", desc.id));
            assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert_eq!(png_rcpt.width, 512);
            assert_eq!(png_rcpt.height, 512);
        }

        // Verify WebP encoding on OG card
        let (webp_bytes, webp_rcpt) = render_studio_template(
            "og_card",
            Some(&json!({
                "eyebrow": "ZENKO ZSTUDIO",
                "title": "Pure-Rust Visual Media Engine",
                "badges": ["Vello CPU", "Sugiyama", "Zero Browser"]
            })),
            None,
            None,
            StudioImageFormat::Webp,
        )
        .expect("render og_card webp");
        assert!(webp_bytes.len() > 256);
        assert_eq!(&webp_bytes[0..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");
        assert_eq!(webp_rcpt.width, 1200);
        assert_eq!(webp_rcpt.height, 630);
    }

    #[test]
    fn phase1_all_six_diagram_kinds_compile_and_render_with_cycles_and_clusters() {
        // 1. Architecture with cycle + cluster groups
        let arch = DiagramSpec {
            kind: DiagramKind::Architecture,
            title: Some("Zenko Runtime Pipeline".into()),
            direction: RankDirection::LeftRight,
            nodes: vec![
                DiagramNodeSpec {
                    id: "in".into(),
                    label: "Prompt".into(),
                    accent: true,
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "orch".into(),
                    label: "Orchestrator".into(),
                    subtitle: Some("Rust Tokio".into()),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "tools".into(),
                    label: "Tool Registry".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "out".into(),
                    label: "Artifact".into(),
                    shape: Some("pill".into()),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "in".into(),
                    to: "orch".into(),
                    label: Some("parse".into()),
                    accent: true,
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "orch".into(),
                    to: "tools".into(),
                    label: Some("dispatch".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "tools".into(),
                    to: "orch".into(),
                    label: Some("feedback".into()),
                    dashed: true,
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "orch".into(),
                    to: "out".into(),
                    label: Some("emit".into()),
                    ..Default::default()
                },
            ],
            groups: vec![DiagramGroupSpec {
                id: "core".into(),
                label: "Core Engine".into(),
                nodes: vec!["orch".into(), "tools".into()],
            }],
            ..Default::default()
        };
        let (arch_png, rcpt) =
            render_studio_diagram(&arch, StudioImageFormat::Png).expect("arch png");
        assert!(arch_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(rcpt.audit.draw_command_count >= 12);

        // 2. Sequence diagram
        let seq = DiagramSpec {
            kind: DiagramKind::Sequence,
            title: Some("Render Handshake".into()),
            actors: vec!["User".into(), "Agent".into(), "ZStudio".into()],
            messages: vec![
                SequenceMessageSpec {
                    from: "User".into(),
                    to: "Agent".into(),
                    label: "Create diagram".into(),
                    accent: true,
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "Agent".into(),
                    to: "ZStudio".into(),
                    label: "compile_diagram".into(),
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "ZStudio".into(),
                    to: "ZStudio".into(),
                    label: "Sugiyama layout".into(),
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "ZStudio".into(),
                    to: "User".into(),
                    label: "SVG + PNG".into(),
                    dashed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (seq_svg, _) = render_studio_diagram(&seq, StudioImageFormat::Svg).expect("seq svg");
        let seq_str = String::from_utf8(seq_svg).unwrap();
        assert!(seq_str.contains("Sugiyama layout"));

        // 3. State machine (double_circle + self-loop)
        let fsm = DiagramSpec {
            kind: DiagramKind::State,
            nodes: vec![
                DiagramNodeSpec {
                    id: "idle".into(),
                    label: "Idle".into(),
                    shape: Some("circle".into()),
                    accent: true,
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "run".into(),
                    label: "Running".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "done".into(),
                    label: "Done".into(),
                    shape: Some("double_circle".into()),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "idle".into(),
                    to: "run".into(),
                    label: Some("start".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "run".into(),
                    to: "run".into(),
                    label: Some("tick".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "run".into(),
                    to: "done".into(),
                    label: Some("finish".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(render_studio_diagram(&fsm, StudioImageFormat::Svg).is_ok());

        // 4. ERD with entity fields
        let erd = DiagramSpec {
            kind: DiagramKind::Erd,
            nodes: vec![
                DiagramNodeSpec {
                    id: "users".into(),
                    label: "users".into(),
                    accent: true,
                    fields: vec!["PK id: ulid".into(), "email: text".into()],
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "projects".into(),
                    label: "projects".into(),
                    fields: vec!["PK id: ulid".into(), "FK owner_id: ulid".into()],
                    ..Default::default()
                },
            ],
            edges: vec![DiagramEdgeSpec {
                from: "users".into(),
                to: "projects".into(),
                label: Some("1 : N".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(render_studio_diagram(&erd, StudioImageFormat::Png).is_ok());

        // 5. Mindmap radial layout
        let mm = DiagramSpec {
            kind: DiagramKind::Mindmap,
            title: Some("ZStudio Map".into()),
            nodes: vec![
                DiagramNodeSpec {
                    id: "root".into(),
                    label: "ZStudio".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "img".into(),
                    label: "Images".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "diag".into(),
                    label: "Diagrams".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "vid".into(),
                    label: "Video".into(),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "img".into(),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "diag".into(),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "vid".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(render_studio_diagram(&mm, StudioImageFormat::Svg).is_ok());
    }

    #[test]
    fn phase1_svg_path_parser_arcs_trim_and_safety_bounds() {
        let p = parse_svg_path_d("M 10 10 L 110 10 A 40 40 0 0 1 150 50 C 150 90 90 120 10 100 Z");
        assert!(p.elements().len() >= 5);
        let half = trim_bez_path(&p, 0.0, 0.5);
        assert!(!half.elements().is_empty());
        assert!(!bez_path_to_svg_d(&half).is_empty());

        // Dimension bounds fail cleanly without panic
        let huge = StudioCanvasSpec {
            width: Some(10000),
            height: Some(10000),
            ..Default::default()
        };
        assert!(render_studio_scene(&huge, StudioImageFormat::Png).is_err());

        // Non-ASCII invalid hex never panics
        let theme = zenko_zcraft::constants::resolve_theme(None);
        assert_eq!(Rgba8::resolve("日本", theme), None);
        assert_eq!(Rgba8::resolve("#ea5829", theme), Some(Rgba8::new(234, 88, 41, 255)));
    }

    #[test]
    fn phase2_motion_physics_parallel_gif_apng_webp_svg_and_storyboard_qa() {
        // 1. Analytical springs & cubic-bezier exactness + deterministic seeded PRNG
        assert!((eval_spring(0.0, SpringConfig::SNAPPY) - 0.0).abs() < 1e-9);
        assert!((eval_spring(3.0, SpringConfig::SNAPPY) - 1.0).abs() < 1e-3);
        assert!((eval_spring(3.0, SpringConfig::BOUNCY) - 1.0).abs() < 1e-2);
        assert!((eval_cubic_bezier(0.5, 0.25, 0.1, 0.25, 1.0) - 0.8024).abs() < 0.01);
        let mut r1 = StudioRng::new(42);
        let mut r2 = StudioRng::new(42);
        assert_eq!(r1.next_u64(), r2.next_u64());

        // 2. Multi-scene motion timeline with transitions, entrance choreography, and timed captions
        let motion = StudioMotionSpec {
            width: Some(960),
            height: Some(540),
            fps: Some(4),
            title: Some("ZStudio Motion Demo".into()),
            scenes: vec![
                MotionSceneSpec {
                    id: Some("intro".into()),
                    duration_sec: Some(1.0),
                    template: Some("og_card".into()),
                    data: Some(json!({
                        "eyebrow": "PHASE 2",
                        "title": "Deterministic Motion"
                    })),
                    entrance: EntrancePreset::FadeUp,
                    captions: vec![CaptionCue {
                        start_sec: 0.1,
                        end_sec: 0.9,
                        text: "Pure-Rust parallel animation engine".into(),
                    }],
                    ..Default::default()
                },
                MotionSceneSpec {
                    id: Some("code".into()),
                    duration_sec: Some(1.0),
                    template: Some("code_showcase".into()),
                    entrance: EntrancePreset::SpringPop,
                    transition_in: SceneTransitionKind::SlideLeft,
                    transition_sec: Some(0.35),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        // Verify all 4 zero-external-dep animation encoders cleanly
        let (gif_bytes, gif_rcpt) =
            render_studio_animation(&motion, StudioAnimFormat::Gif).expect("encode gif");
        assert!(gif_bytes.starts_with(b"GIF89a"));
        assert_eq!(gif_rcpt.total_frames, 8);
        assert_eq!(gif_rcpt.scene_count, 2);

        let (apng_bytes, _) =
            render_studio_animation(&motion, StudioAnimFormat::Apng).expect("encode apng");
        assert!(apng_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(apng_bytes.windows(4).any(|w| w == b"acTL"));

        let (webp_bytes, _) =
            render_studio_animation(&motion, StudioAnimFormat::Webp).expect("encode anim webp");
        assert_eq!(&webp_bytes[0..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");
        assert!(webp_bytes.windows(4).any(|w| w == b"ANIM"));
        assert!(webp_bytes.windows(4).any(|w| w == b"ANMF"));
        // Verify `image-webp` decoder accepts our RIFF ANIM container cleanly!
        let dec = image_webp::WebPDecoder::new(std::io::Cursor::new(&webp_bytes))
            .expect("decode animated webp");
        assert!(dec.is_animated());
        assert_eq!(dec.num_frames(), 8);

        let (svg_bytes, _) =
            render_studio_animation(&motion, StudioAnimFormat::AnimatedSvg).expect("anim svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8 svg");
        assert!(svg_str.contains("@keyframes zs-scene-0"));
        assert!(svg_str.contains("@keyframes zs-scene-1"));

        // 3. Storyboard 2x2 Contact Sheet + Motion QA Gate
        let (sheet_png, sb_rcpt) =
            render_motion_storyboard(&motion, Some(2), Some(2)).expect("storyboard");
        assert!(sheet_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(sb_rcpt.sampled_frames.len(), 4);
        assert_eq!(sb_rcpt.qa.blank_frame_count, 0);
        assert!(sb_rcpt.qa.passed, "expected passing QA, got: {:?}", sb_rcpt.qa);

        // 4. Verify QA gate reliably catches cramped/overflowing canvases!
        let mut cramped = motion;
        cramped.width = Some(360);
        cramped.height = Some(200);
        let (_, cramped_rcpt) =
            render_motion_storyboard(&cramped, Some(2), Some(1)).expect("cramped storyboard");
        assert!(
            cramped_rcpt.qa.overflow_count > 0 || cramped_rcpt.qa.clipped_text_count > 0,
            "expected QA gate to flag cramped canvas"
        );
    }

    #[test]
    fn phase3_pure_rust_h264_mp4_deck_to_video_markdown_video_and_wav_sync() {
        // 1. 100% Pure-Rust H.264 Baseline (`I_PCM` + `P_Skip`) + Fast-Start ISO-BMFF MP4
        let motion = StudioMotionSpec {
            width: Some(320),
            height: Some(180),
            fps: Some(6),
            title: Some("Pure-Rust MP4 Test".into()),
            scenes: vec![MotionSceneSpec {
                duration_sec: Some(0.5),
                template: Some("quote_card".into()),
                entrance: EntrancePreset::FadeUp,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (mp4_bytes, rcpt) = render_studio_video(
            &motion,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("pure-rust h264 mp4");
        assert_eq!(rcpt.encoder_used, "pure_rust_h264_mp4");
        assert_eq!(rcpt.total_frames, 3);
        assert_eq!(&mp4_bytes[4..8], b"ftyp");
        let moov_pos = mp4_bytes
            .windows(4)
            .position(|w| w == b"moov")
            .expect("moov box");
        let mdat_pos = mp4_bytes
            .windows(4)
            .position(|w| w == b"mdat")
            .expect("mdat box");
        assert!(moov_pos < mdat_pos, "MP4 must be fast-start (moov before mdat)");
        assert!(mp4_bytes.windows(4).any(|w| w == b"avcC"));

        // If host `ffmpeg` is installed, verify our pure-Rust H.264 MP4 decodes with ZERO errors!
        if ffmpeg_is_available() {
            let tmp = std::env::temp_dir().join(format!(
                "zenko_pure_h264_verify_{}.mp4",
                std::process::id()
            ));
            std::fs::write(&tmp, &mp4_bytes).expect("write temp mp4");
            let status = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&tmp)
                .args(["-f", "null", "-"])
                .status()
                .expect("run ffmpeg verifier");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                status.success(),
                "pure-Rust H.264 MP4 must decode cleanly via ffmpeg"
            );
        }

        // 2. ZCraft `.pptx` Deck (with speaker notes) -> Animated Motion Plan -> MP4!
        let (pptx_bytes, _) = zenko_zcraft::build_pptx_bytes(&zenko_zcraft::PptxCreateSpec {
            title: Some("Deck Video Demo".into()),
            slides: vec![
                zenko_zcraft::SlideSpec {
                    layout: Some(zenko_zcraft::SlideLayoutKind::Title),
                    title: "Zenko ZStudio".into(),
                    subtitle: Some("Decks to Video in Pure Rust".into()),
                    notes: Some("Welcome to Zenko ZStudio. Turn any slide deck into an animated video.".into()),
                    ..Default::default()
                },
                zenko_zcraft::SlideSpec {
                    layout: Some(zenko_zcraft::SlideLayoutKind::Bullets),
                    title: "Why Native Rust".into(),
                    bullets: vec!["Zero Chromium".into(), "Fast-start MP4".into()],
                    notes: Some("Everything renders directly on CPU without headless browsers.".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("build pptx");

        let deck_plan = compile_pptx_to_motion_spec(
            &pptx_bytes,
            &DeckToVideoOptions {
                width: Some(320),
                height: Some(180),
                fps: Some(4),
                sec_per_slide: Some(0.5),
                ..Default::default()
            },
        )
        .expect("compile pptx->motion");
        assert_eq!(deck_plan.motion.scenes.len(), 2);
        assert!(deck_plan.narration_scripts[0].is_some());
        assert!(!deck_plan.motion.scenes[0].captions.is_empty());

        let (deck_mp4, deck_rcpt) = render_studio_video(
            &deck_plan.motion,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("render deck mp4");
        assert_eq!(deck_rcpt.scene_count, 2);
        assert_eq!(&deck_mp4[4..8], b"ftyp");

        // 3. Markdown -> Motion Plan + WAV duration & concatenation sync
        let md_plan = compile_markdown_to_motion_spec(
            "# Launch\n\nFast native rendering.\n\n## Code\n\n```rust\nfn main() {}\n```\n",
            &DeckToVideoOptions {
                width: Some(640),
                height: Some(360),
                fps: Some(6),
                sec_per_slide: Some(0.5),
                ..Default::default()
            },
        )
        .expect("md->motion");
        assert_eq!(md_plan.motion.scenes.len(), 2);

        // Verify WAV segment concatenation produces exact combined duration
        let mut fake_wav = Vec::new();
        let samples = 24000usize; // 1.0s at 24kHz mono PCM16
        let data_len = (samples * 2) as u32;
        fake_wav.extend_from_slice(b"RIFF");
        fake_wav.extend_from_slice(&(data_len + 36).to_le_bytes());
        fake_wav.extend_from_slice(b"WAVEfmt ");
        fake_wav.extend_from_slice(&16u32.to_le_bytes());
        fake_wav.extend_from_slice(&1u16.to_le_bytes());
        fake_wav.extend_from_slice(&1u16.to_le_bytes());
        fake_wav.extend_from_slice(&24000u32.to_le_bytes());
        fake_wav.extend_from_slice(&48000u32.to_le_bytes());
        fake_wav.extend_from_slice(&2u16.to_le_bytes());
        fake_wav.extend_from_slice(&16u16.to_le_bytes());
        fake_wav.extend_from_slice(b"data");
        fake_wav.extend_from_slice(&data_len.to_le_bytes());
        fake_wav.resize(fake_wav.len() + data_len as usize, 0);
        assert!((wav_duration_sec(&fake_wav).unwrap() - 1.0).abs() < 1e-4);

        let stitched = concat_scene_wav_tracks(&[(Some(fake_wav), 1.5), (None, 1.0)], 24000)
            .expect("concat wav");
        assert!((wav_duration_sec(&stitched).unwrap() - 2.5).abs() < 1e-3);
    }

    #[test]
    fn wave1_oklab_simplex_fit_text_morph_mockups_spotlight_transitions_and_motion_blur() {
        // 1. Perceptual Oklab color interpolation stays vibrant at midpoint (not muddy gray)
        let red = Rgba8::new(234, 88, 41, 255);
        let cyan = Rgba8::new(6, 182, 212, 255);
        let mid = interpolate_rgba_oklab(red, cyan, 0.5);
        assert_eq!(mid.a, 255);
        assert!(mid.r.max(mid.g).max(mid.b) > 130);
        assert_eq!(interpolate_rgba_oklab(red, cyan, 0.0), red);
        assert_eq!(interpolate_rgba_oklab(red, cyan, 1.0), cyan);

        // 2. Deterministic 2D/3D Simplex noise & fBM bounded in [-1, 1] and reproducible
        let n2a = noise_2d(42, 1.25, 3.75);
        let n2b = noise_2d(42, 1.25, 3.75);
        assert!((n2a - n2b).abs() < 1e-12);
        assert!((-1.0..=1.0).contains(&n2a));
        let n3 = noise_3d(42, 0.5, 1.5, 2.5);
        assert!((-1.0..=1.0).contains(&n3));
        let fbm = fbm_2d(42, 0.3, 0.7, 4);
        assert!((-1.0..=1.0).contains(&fbm));

        // 3. Binary-search fit_text prevents clipping on long headline in narrow box
        let fonts = text_shape::StudioFontSet::load_cached().expect("fonts");
        let fitted = fonts.fit_text_size_px(
            "Zenko Pure-Rust Visual Studio",
            220.0,
            Some(36.0),
            10.0,
            64.0,
            1.2,
            Some(1),
            text_shape::StudioFontStyle::Bold,
        );
        assert!(fitted < 64.0 && fitted >= 10.0);
        assert!(fonts.measure_width_px("Zenko Pure-Rust Visual Studio", fitted, text_shape::StudioFontStyle::Bold) <= 222.0);

        // 4. SVG arc-length path morphing (square -> triangle)
        let morphed_d = interpolate_svg_path_d(
            "M 0 0 L 100 0 L 100 100 L 0 100 Z",
            "M 50 0 L 100 100 L 0 100 Z",
            0.5,
        );
        assert!(
            morphed_d.starts_with('M') && morphed_d.ends_with('Z') && morphed_d.contains('L'),
            "unexpected morphed path: {morphed_d}"
        );

        // 5. AnimatedCounter formatting
        assert_eq!(format_counter_number(14250.75, 2, true, "$", " MRR"), "$14,250.75 MRR");
        assert_eq!(format_counter_number(99.9, 1, false, "", "%"), "99.9%");

        // 6. DeviceMockup (all frames) + AnimatedCounter + SpotlightCallout + Morph Path render to SVG & PNG cleanly
        let showcase = StudioCanvasSpec {
            width: Some(960),
            height: Some(540),
            root: Some(SceneNode::Row {
                gap: Some(24.0),
                align: FlexAlign::Stretch,
                justify: FlexJustify::Start,
                style: BoxStyle::default(),
                children: vec![
                    SceneNode::DeviceMockup {
                        frame: DeviceFrameKind::BrowserFrame,
                        title: Some("Zenko WebUI".into()),
                        url: Some("https://zenko.dev/studio".into()),
                        style: BoxStyle { flex: Some(2.0), ..Default::default() },
                        children: vec![SceneNode::Column {
                            gap: Some(12.0),
                            align: FlexAlign::Stretch,
                            justify: FlexJustify::Start,
                            style: BoxStyle::default(),
                            children: vec![
                                SceneNode::Text {
                                    text: "Programmatic Visual Studio with Auto-Fit Typography".into(),
                                    size: Some(48.0),
                                    bold: true,
                                    italic: false,
                                    mono: false,
                                    color: Some("fg".into()),
                                    align: TextAlign::Left,
                                    line_height: Some(1.15),
                                    max_lines: Some(1),
                                    letter_spacing: None,
                                    style: BoxStyle { fit_text: true, min_font_size: Some(12.0), ..Default::default() },
                                },
                                SceneNode::AnimatedCounter {
                                    from: 0.0,
                                    to: 128_500.0,
                                    progress: Some(0.85),
                                    prefix: Some("$".into()),
                                    suffix: Some("/mo".into()),
                                    decimals: Some(0),
                                    thousands_sep: true,
                                    label: Some("Run Rate".into()),
                                    size: Some(42.0),
                                    accent: true,
                                    style: BoxStyle::default(),
                                },
                                SceneNode::Path {
                                    d: "M 0 0 L 80 0 L 80 80 L 0 80 Z".into(),
                                    morph_to: Some("M 40 0 L 80 80 L 0 80 Z".into()),
                                    morph_progress: Some(0.5),
                                    trim_start: None,
                                    trim_end: None,
                                    operators: Vec::new(),
                                    time_sec: None,
                                    expand_stroke_px: None,
                                    dashed: false,
                                    style: BoxStyle {
                                        stroke: Some("accent".into()),
                                        stroke_width: Some(3.0),
                                        ..Default::default()
                                    },
                                },
                            ],
                        }],
                    },
                    SceneNode::DeviceMockup {
                        frame: DeviceFrameKind::IphonePro,
                        title: None,
                        url: None,
                        style: BoxStyle { flex: Some(1.0), ..Default::default() },
                        children: vec![SceneNode::Badge {
                            text: "Mobile Ready".into(),
                            accent: true,
                            size: Some(13.0),
                            style: BoxStyle::default(),
                        }],
                    },
                ],
            }),
            layers: vec![SceneNode::SpotlightCallout {
                target_x: 72.0,
                target_y: 165.0,
                target_w: 280.0,
                target_h: 120.0,
                dim_opacity: Some(0.5),
                label: Some("Live Auto-Fit KPI".into()),
                ring_width: Some(2.5),
                style: BoxStyle::default(),
            }],
            ..Default::default()
        };
        let (svg_bytes, svg_rcpt) = render_studio_scene(&showcase, StudioImageFormat::Svg).expect("wave1 svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8");
        assert!(svg_str.contains("Live Auto-Fit KPI"));
        assert!(svg_str.contains("https://zenko.dev/studio"));
        assert_eq!(svg_rcpt.audit.clipped_text_count, 0);
        let (png_bytes, _) = render_studio_scene(&showcase, StudioImageFormat::Png).expect("wave1 png");
        assert!(png_bytes.starts_with(b"\x89PNG"));

        // 7. Pixel-composited transitions (ClockWipe, Iris, WipeLeft, WipeUp, Flip, BlurDissolve) + Shutter-Angle Motion Blur!
        for trans in [
            SceneTransitionKind::WipeLeft,
            SceneTransitionKind::WipeUp,
            SceneTransitionKind::ClockWipe,
            SceneTransitionKind::Iris,
            SceneTransitionKind::Flip,
            SceneTransitionKind::BlurDissolve,
        ] {
            let spec = StudioMotionSpec {
                width: Some(160),
                height: Some(90),
                fps: Some(6),
                motion_blur_samples: Some(2),
                shutter_angle_deg: Some(180.0),
                scenes: vec![
                    MotionSceneSpec {
                        duration_sec: Some(0.5),
                        template: Some("og_card".into()),
                        entrance: EntrancePreset::None,
                        ..Default::default()
                    },
                    MotionSceneSpec {
                        duration_sec: Some(0.5),
                        template: Some("quote_card".into()),
                        entrance: EntrancePreset::FadeUp,
                        transition_in: trans,
                        transition_sec: Some(0.35),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let timeline = spec.compile().expect("compile transition");
            let frames = timeline.render_all_pixmaps().expect("render transition + motion blur");
            assert_eq!(frames.len(), 6);
        }
    }

    #[test]
    fn wave2_fft_lufs_sidechain_ducking_beats_sfx_srt_karaoke_and_visualizer() {
        let sr = 24_000u32;
        // 1. Cooley-Tukey Radix-2 FFT peak accurately locates a 937.5 Hz tone (bin 20 of 512 @ 24kHz)
        let target_bin = 20usize;
        let freq = (target_bin as f64) * f64::from(sr) / 512.0;
        let sine: Vec<f32> = (0..512)
            .map(|i| (std::f64::consts::TAU * freq * (i as f64) / f64::from(sr)).sin() as f32)
            .collect();
        let mags = fft_radix2_magnitudes(&sine);
        let peak_bin = mags
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .expect("peak bin");
        assert_eq!(peak_bin, target_bin);

        // 2. Beat/onset detector on a synthetic 120 BPM drum pulse track (beats every 0.5s for 4.0s)
        let mut pulse = vec![0.0_f32; (sr as usize) * 4];
        for beat_idx in 0..8 {
            let start = beat_idx * (sr as usize / 2);
            for k in 0..900 {
                let env = (-(k as f64) / 220.0).exp();
                let s = (std::f64::consts::TAU * 180.0 * (k as f64) / f64::from(sr)).sin() * env * 0.85;
                if let Some(slot) = pulse.get_mut(start + k) {
                    *slot = s as f32;
                }
            }
        }
        let pulse_wav = encode_mono_f32_to_wav(&pulse, sr);
        let report = analyze_wav_audio(&pulse_wav).expect("analyze beat track");
        assert!(report.onset_times_sec.len() >= 5, "expected >=5 onsets, got {:?}", report.onset_times_sec);
        assert!(report.estimated_bpm >= 110.0 && report.estimated_bpm <= 130.0, "expected ~120 BPM, got {}", report.estimated_bpm);
        assert!(!report.beat_times_sec.is_empty());

        // 3. Sidechain BGM ducking + LUFS normalization + all 6 procedural SFX synths
        let bgm_samples: Vec<f32> = (0..(sr as usize) * 2)
            .map(|i| (std::f64::consts::TAU * 220.0 * (i as f64) / f64::from(sr)).sin() as f32 * 0.4)
            .collect();
        let mut voice_samples = vec![0.0_f32; (sr as usize) * 2];
        // Voice active only in second half [1.0s..1.9s]
        for i in (sr as usize)..((sr as usize) * 19 / 10) {
            voice_samples[i] = (std::f64::consts::TAU * 440.0 * (i as f64) / f64::from(sr)).sin() as f32 * 0.5;
        }
        let bgm_wav = encode_mono_f32_to_wav(&bgm_samples, sr);
        let voice_wav = encode_mono_f32_to_wav(&voice_samples, sr);

        for kind in [
            SfxKind::Whoosh,
            SfxKind::Pop,
            SfxKind::Click,
            SfxKind::Chime,
            SfxKind::SubDrop,
            SfxKind::Riser,
        ] {
            let pcm = synthesize_sfx_pcm(kind, sr, 7);
            assert!(pcm.len() >= 200);
            assert!(pcm.iter().any(|&v| v.abs() > 0.05));
        }

        let mixed_wav = mix_voice_bgm_and_sfx(
            Some(&voice_wav),
            Some(&bgm_wav),
            &[SfxEvent { kind: SfxKind::Whoosh, time_sec: 0.9, gain_db: -12.0 }],
            2.0,
            -16.0,
            -12.0,
        )
        .expect("mix voice+bgm+sfx");
        let dec_mix = decode_wav_mono_f32(&mixed_wav).expect("decode mixed");
        let (lufs, peak) = measure_lufs_and_peak(&dec_mix.samples, dec_mix.sample_rate);
        assert!(lufs > -35.0 && peak <= 0.1);

        // Verify all 6 pure-Rust procedural soundtracks synthesize clearly audible WAV beds (~-16 LUFS)
        for st_kind in [
            SoundtrackKind::WarmAmbient,
            SoundtrackKind::LofiPad,
            SoundtrackKind::PurrLullaby,
            SoundtrackKind::PulseSynth,
            SoundtrackKind::CinematicSwell,
            SoundtrackKind::SoftRain,
        ] {
            let st_wav = synthesize_soundtrack_wav(st_kind, 2.0, sr, 42);
            let st_dec = decode_wav_mono_f32(&st_wav).expect("decode soundtrack");
            let (st_lufs, _) = measure_lufs_and_peak(&st_dec.samples, st_dec.sample_rate);
            assert!(st_lufs > -22.0, "soundtrack {st_kind:?} too quiet: {st_lufs}");
            let bgm_only = mix_voice_bgm_and_sfx(None, Some(&st_wav), &[], 2.0, -16.0, -12.0)
                .expect("mix standalone soundtrack");
            let bm_dec = decode_wav_mono_f32(&bgm_only).expect("decode bgm_only");
            let (bm_lufs, _) = measure_lufs_and_peak(&bm_dec.samples, bm_dec.sample_rate);
            assert!(bm_lufs > -22.0, "standalone soundtrack mix too quiet: {bm_lufs}");
        }

        // 4. Zero-regex SRT / VTT parsing, round-trip serialization, and TikTok Karaoke pagination
        let srt = "1\n00:00:00,200 --> 00:00:02,400\n<b>Zenko</b> renders pure Rust video fast!\n\n2\n00:00:02,500 --> 00:00:04,000\nZero Chromium required.\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Zenko renders pure Rust video fast!");
        let roundtrip = serialize_srt(&cues);
        assert!(roundtrip.contains("00:00:00,200 --> 00:00:02,400"));
        let vtt = "WEBVTT\n\n00:00.500 --> 00:02.000\nHello WebVTT world\n";
        assert_eq!(parse_vtt(vtt).len(), 1);

        let words = align_cue_to_words(&cues[0], Some(&dec_mix));
        assert_eq!(words.len(), 6);
        let pages = create_tiktok_caption_pages(&words, 3, 22);
        assert!(pages.len() >= 2);

        // 5. AudioVisualizer (bars + waveform + radial_ring) + KaraokePill & KineticSlam render cleanly!
        for style in [CaptionStyle::KaraokePill, CaptionStyle::KineticSlam] {
            let spec = StudioMotionSpec {
                width: Some(320),
                height: Some(180),
                fps: Some(4),
                caption_style: style,
                scenes: vec![MotionSceneSpec {
                    duration_sec: Some(1.0),
                    root: Some(SceneNode::Column {
                        gap: Some(10.0),
                        align: FlexAlign::Stretch,
                        justify: FlexJustify::Center,
                        style: BoxStyle::default(),
                        children: vec![
                            SceneNode::AudioVisualizer {
                                style_kind: AudioVisualizerStyle::Bars,
                                bars: Some(16),
                                values: Vec::new(),
                                accent: true,
                                mirror: true,
                                style: BoxStyle { height: Some(50.0), ..Default::default() },
                            },
                            SceneNode::AudioVisualizer {
                                style_kind: AudioVisualizerStyle::RadialRing,
                                bars: Some(12),
                                values: Vec::new(),
                                accent: true,
                                mirror: false,
                                style: BoxStyle { height: Some(60.0), ..Default::default() },
                            },
                        ],
                    }),
                    captions: vec![CaptionCue {
                        start_sec: 0.0,
                        end_sec: 1.0,
                        text: "Pure Rust Audio Visualizer".into(),
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut tl = spec.compile().expect("compile audio viz");
            tl.attach_audio_wav(&mixed_wav);
            let frames = tl.render_all_pixmaps().expect("render audio viz");
            assert_eq!(frames.len(), 4);
        }
    }

    #[test]
    fn wave3_safe_zones_snapshots_ssim_diff_brand_kits_recipes_reflow_and_reference_pacing() {
        // 1. Platform Safe-Zone audit catches portrait top/bottom collisions & emits concrete Fix: directives
        let cramped_reel = StudioCanvasSpec {
            width: Some(360),
            height: Some(640),
            padding: Some(6.0),
            root: Some(SceneNode::Text {
                text: "Too close to top edge".into(),
                size: Some(22.0),
                bold: true,
                italic: false,
                mono: false,
                color: Some("fg".into()),
                align: TextAlign::Left,
                line_height: Some(1.2),
                max_lines: None,
                letter_spacing: None,
                style: BoxStyle::default(),
            }),
            ..Default::default()
        };
        let resolved_reel = resolve_scene(&cramped_reel).expect("resolve reel");
        let sz = audit_scene_safe_zones(&resolved_reel, SafeZoneProfile::Auto);
        assert_eq!(sz.profile, "tiktok_9x16");
        assert!(sz.violation_count >= 1);
        assert!(sz.fix_directives.iter().any(|f| f.starts_with("Fix:")));

        // 2. HTML/CSS zero-regex Brand Kit extraction + website-to-video compilation
        let sample_html = r##"<!doctype html><html><head>
            <title>Acme Nova</title>
            <meta name="description" content="Lightning fast cloud telemetry">
            <meta name="theme-color" content="#ea5829">
            <style>body { background: #0a0a0b; color: #f5f5f6; }</style>
            </head><body><h1>Acme Nova</h1><h2>Zero Overhead Traces</h2></body></html>"##;
        let extracted = extract_brand_from_html_or_css(
            sample_html,
            "acme-nova",
            Some("https://acmenova.example".into()),
        );
        assert_eq!(extracted.page_title, "Acme Nova");
        assert_eq!(extracted.brand.accent, "#ea5829");
        assert_eq!(extracted.brand.bg, "#0a0a0b");
        assert!(extracted.headings.contains(&"Zero Overhead Traces".to_string()));

        let web_plan = compile_website_to_motion_spec(&extracted, None, Some("hd_720p"))
            .expect("compile website to motion");
        assert_eq!(web_plan.motion.scenes.len(), 4);

        // 3. All 8 curated recipes compile cleanly + multi-aspect reflow converts 16:9 -> 9:16
        assert_eq!(list_studio_recipes(None).len(), 8);
        for desc in STUDIO_RECIPES {
            let plan = compile_studio_recipe(
                desc.id,
                Some(&json!({ "title": "Zenko", "metric_to": 42.0 })),
                Some(&extracted.brand),
                None,
                None,
            )
            .unwrap_or_else(|e| panic!("recipe {} failed: {e}", desc.id));
            assert_eq!(plan.motion.scenes.len(), desc.scene_count);
        }
        let mut small_plan = compile_studio_recipe("data_story", None, None, Some("hd_720p"), None)
            .expect("data_story");
        small_plan.motion.width = Some(320);
        small_plan.motion.height = Some(180);
        small_plan.motion.fps = Some(4);
        let portrait = reflow_motion_spec_for_preset(&small_plan.motion, "portrait_reel");
        assert_eq!(portrait.width, Some(1080));
        assert_eq!(portrait.height, Some(1920));
        assert!(portrait.padding.unwrap_or(0.0) >= 72.0);

        // 4. Surgical frame snapshots (with optional crop) + Pure-Rust SSIM visual diff heatmap
        let snaps = render_snapshot_frames(&small_plan.motion, &[0.2, 4.0], Some((10, 10, 140, 80)))
            .expect("snapshot frames");
        assert_eq!(snaps.len(), 2);
        assert_eq!(snaps[0].width, 140);
        assert_eq!(snaps[0].height, 80);

        let (same_diff, _) = compare_png_renders(&snaps[0].png_bytes, &snaps[0].png_bytes)
            .expect("compare identical");
        assert!(same_diff.identical);
        assert!((same_diff.ssim_0_to_1 - 1.0).abs() < 1e-4);

        let (changed_diff, heatmap_png) = compare_png_renders(&snaps[0].png_bytes, &snaps[1].png_bytes)
            .expect("compare distinct");
        assert!(!changed_diff.identical);
        assert!(changed_diff.ssim_0_to_1 < 0.99);
        assert!(heatmap_png.starts_with(b"\x89PNG"));

        // 5. Reference GIF shot-boundary pacing & 60/30/10 palette extraction
        let (gif_bytes, _) = render_studio_animation(&small_plan.motion, StudioAnimFormat::Gif)
            .expect("render ref gif");
        let pacing = analyze_reference_gif_bytes(&gif_bytes).expect("analyze ref gif");
        assert_eq!(pacing.width, 320);
        assert_eq!(pacing.height, 180);
        assert_eq!(pacing.aspect_ratio, "16:9");
        assert!(pacing.shot_count >= 1);
        assert!(pacing.extracted_palette.bg.starts_with('#'));
        assert!(pacing.extracted_palette.accent.starts_with('#'));
    }

    #[test]
    fn hybrid_html_css_tailwind_single_and_multi_scene_and_feature_routing() {
        // 1. Pure-Rust HTML + <style> :root vars + Tailwind classes + inline <svg> + data-counter-to + data-device
        let poster_html = r##"<!doctype html><html><head><title>Zenko Hybrid HTML</title>
            <style>
              :root { --brand: #ea5829; --panel: #141417; }
              .hero-card { background: var(--panel); border: 1px solid #2a2a30; border-radius: 16px; }
              .pill { background: var(--brand); color: #ffffff; }
            </style></head>
            <body class="bg-[#0a0a0b] p-8 flex flex-col gap-6">
              <div class="hero-card p-6 flex flex-row justify-between items-center gap-6">
                <div class="flex flex-col gap-3 flex-1">
                  <span class="pill px-3 py-1 rounded-full text-xs font-bold uppercase">ZSTUDIO HYBRID</span>
                  <h1 class="text-4xl font-bold text-white" data-fit-text="true">HTML + Tailwind in Pure Rust</h1>
                  <p class="text-base text-zinc-400">Zero headless browser required for standard CSS & Tailwind layouts.</p>
                  <div data-counter-to="98500" data-prefix="$" data-suffix="/mo" data-label="Run Rate"></div>
                </div>
                <div data-device="browser_frame" data-title="Preview" data-url="https://zenko.dev">
                  <svg viewBox="0 0 80 80" width="80" height="80">
                    <circle cx="40" cy="40" r="32" fill="#ea5829" />
                  </svg>
                </div>
              </div>
            </body></html>"##;

        assert!(detect_browser_required_features(poster_html).is_empty());
        assert!(!html_has_scene_blocks(poster_html));

        let opts = HtmlCompileOptions {
            width: Some(800),
            height: Some(420),
            ..Default::default()
        };
        let canvas = compile_html_to_canvas(poster_html, &opts).expect("compile html canvas");
        assert_eq!(canvas.width, Some(800));
        assert_eq!(canvas.height, Some(420));
        assert_eq!(canvas.title.as_deref(), Some("Zenko Hybrid HTML"));

        let (svg_bytes, _) = render_studio_scene(&canvas, StudioImageFormat::Svg).expect("html->svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8 svg");
        assert!(
            svg_str.contains("HTML + Tailwind in Pure Rust"),
            "missing headline in SVG:\n{svg_str}"
        );
        assert!(svg_str.contains("$98,500/mo"), "missing counter in SVG:\n{svg_str}");
        assert!(svg_str.contains("https://zenko.dev"), "missing device URL in SVG:\n{svg_str}");

        let (png_bytes, _) = render_studio_scene(&canvas, StudioImageFormat::Png).expect("html->png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let (webp_bytes, _) = render_studio_scene(&canvas, StudioImageFormat::Webp).expect("html->webp");
        assert_eq!(&webp_bytes[0..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");

        // Verify rgba8_to_premul_pixmap round-trip + bilinear rescale + encode_rgba8_to_webp
        let (pw, ph, rgba) = decode_png_to_rgba8(&png_bytes).expect("decode rendered png");
        let scaled_pm = rgba8_to_premul_pixmap(pw, ph, &rgba, 400, 210).expect("rescale pixmap");
        assert_eq!(scaled_pm.width(), 400);
        assert_eq!(scaled_pm.height(), 210);
        let direct_webp = encode_rgba8_to_webp(pw, ph, &rgba).expect("direct webp");
        assert_eq!(&direct_webp[8..12], b"WEBP");

        // 2. HyperFrames-style <section data-scene> multi-scene HTML -> pure-Rust H.264 MP4!
        let timeline_html = r##"<body class="bg-[#0a0a0b] p-8">
            <section data-scene data-duration="0.5" data-entrance="fade_up" data-caption="Scene one pure Rust HTML">
              <div class="flex flex-col gap-4">
                <h1 class="text-3xl font-bold text-white">Launch Day</h1>
                <p class="text-sm text-zinc-400">Compiled from HTML sections.</p>
              </div>
            </section>
            <section data-scene data-duration="0.5" data-transition="wipe_left" data-entrance="spring_pop" data-caption="Scene two wipe transition">
              <div class="flex flex-col gap-4">
                <h1 class="text-3xl font-bold text-[#ea5829]">Zero Browser</h1>
                <pre><code>fn main() { println!("Zenko"); }</code></pre>
              </div>
            </section>
        </body>"##;
        assert!(html_has_scene_blocks(timeline_html));
        let (motion, scripts) = compile_html_to_motion(
            timeline_html,
            &HtmlCompileOptions {
                width: Some(320),
                height: Some(180),
                fps: Some(6),
                ..Default::default()
            },
        )
        .expect("compile html motion");
        assert_eq!(motion.scenes.len(), 2);
        assert_eq!(scripts[0].as_deref(), Some("Scene one pure Rust HTML"));
        assert_eq!(scripts[1].as_deref(), Some("Scene two wipe transition"));

        let (mp4_bytes, mp4_rcpt) = render_studio_video(
            &motion,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("html motion -> pure rust mp4");
        assert_eq!(mp4_rcpt.scene_count, 2);
        assert_eq!(&mp4_bytes[4..8], b"ftyp");

        // 3. Browser feature detector & virtual-clock wrapper
        let adv_html = r##"<div style="backdrop-filter: blur(12px); transform: rotateY(20deg);"><canvas id="c"></canvas><script>window.renderFrame=()=>{}()</script></div>"##;
        let feats = detect_browser_required_features(adv_html);
        assert!(feats.contains(&"html_canvas"));
        assert!(feats.contains(&"javascript"));
        assert!(feats.contains(&"css_backdrop_filter"));
        assert!(feats.contains(&"css_3d_transform"));

        let wrapped = wrap_html_for_browser_capture(adv_html, 1280, 720, "#0a0a0b");
        assert!(wrapped.contains("window.__zenkoSeek"));
        assert!(wrapped.contains("width:1280px;height:720px"));
    }

    #[test]
    fn wave1_photo_ops_pipeline_and_static_layer_cache_parity() {
        let theme = zenko_zcraft::constants::resolve_theme(Some(
            zenko_zcraft::constants::DEFAULT_DECK_THEME_ID,
        ));

        // 1. Build a gradient + chroma-key test image and verify PNG + WebP round-trip
        let mut base = RgbaImage::new_solid(120, 80, Rgba8::new(30, 60, 120, 255)).expect("base");
        for y in 0..80u32 {
            for x in 0..120u32 {
                let i = ((y as usize) * 120 + (x as usize)) * 4;
                base.pixels[i] = ((x * 2) % 256) as u8;
                base.pixels[i + 1] = ((y * 3) % 256) as u8;
                base.pixels[i + 2] = 160;
                base.pixels[i + 3] = 255;
            }
        }
        let png_bytes = base.encode_png().expect("encode png");
        let dec_png = decode_image_rgba(&png_bytes).expect("decode png");
        assert_eq!((dec_png.width, dec_png.height), (120, 80));
        assert_eq!(dec_png.pixels, base.pixels);

        let webp_bytes = base.encode_webp().expect("encode webp");
        let dec_webp = decode_image_rgba(&webp_bytes).expect("decode webp");
        assert_eq!((dec_webp.width, dec_webp.height), (120, 80));

        // 2. Verify all 16 blend modes produce valid finite channels in 0..=1
        for mode in [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Overlay,
            BlendMode::SoftLight,
            BlendMode::HardLight,
            BlendMode::ColorDodge,
            BlendMode::ColorBurn,
            BlendMode::Darken,
            BlendMode::Lighten,
            BlendMode::Difference,
            BlendMode::Exclusion,
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
        ] {
            let (r, g, b) = blend_rgb(mode, (0.35, 0.55, 0.75), (0.80, 0.40, 0.25));
            assert!(r.is_finite() && (0.0..=1.0).contains(&r), "mode {mode:?} r={r}");
            assert!(g.is_finite() && (0.0..=1.0).contains(&g), "mode {mode:?} g={g}");
            assert!(b.is_finite() && (0.0..=1.0).contains(&b), "mode {mode:?} b={b}");
        }

        // 3. Monotone cubic spline Curves LUT stays strictly within 0..=255 and honors endpoints
        let curve_lut = build_curve_lut(&[[0.0, 0.05], [0.5, 0.72], [1.0, 0.96]]);
        assert!((i32::from(curve_lut[0]) - 13).abs() <= 1);
        assert!(curve_lut[128] > 165);
        assert!(curve_lut[255] >= 242);

        // 4. .cube 3D LUT parser + exact tetrahedral interpolation (identity + invert check)
        let cube_invert = "\
TITLE \"Invert2\"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        let lut = Lut3D::parse_cube(cube_invert).expect("parse identity cube");
        let sample = lut.lookup_tetrahedral([0.25, 0.50, 0.75]);
        assert!((sample[0] - 0.25).abs() < 1e-4);
        assert!((sample[1] - 0.50).abs() < 1e-4);
        assert!((sample[2] - 0.75).abs() < 1e-4);

        // 5. Full multi-op pipeline: Adjust, Curves, AutoLevels, ColorGrade preset, Blur, Sharpen,
        //    Vignette, Grain, Duotone, RoundedCorners, Border, Resize, Crop, Rotate, Flip
        let ops = vec![
            PhotoOp::Adjust {
                exposure: 0.2,
                brightness: 0.02,
                contrast: 0.1,
                saturation: 0.15,
                vibrance: 0.2,
                temperature: 0.1,
                tint: -0.05,
                gamma: 1.0,
                hue_deg: 12.0,
            },
            PhotoOp::Curves {
                rgb: Some(vec![[0.0, 0.0], [0.5, 0.58], [1.0, 1.0]]),
                r: None,
                g: None,
                b: None,
            },
            PhotoOp::AutoLevels { clip_percent: 1.0 },
            PhotoOp::ColorGrade {
                lift: [0.0; 3],
                gamma: [0.0; 3],
                gain: [0.0; 3],
                preset: Some("obsidian_cinema".into()),
                strength: 0.65,
            },
            PhotoOp::Blur { radius: 2.0 },
            PhotoOp::Sharpen {
                amount: 0.9,
                radius: 1.2,
                threshold: 0.01,
            },
            PhotoOp::Vignette {
                strength: 0.35,
                softness: 0.6,
            },
            PhotoOp::Grain {
                amount: 0.05,
                seed: 7,
            },
            PhotoOp::Duotone {
                dark: "bg".into(),
                light: "fg".into(),
                accent: Some("accent".into()),
                strength: 0.4,
            },
            PhotoOp::RoundedCorners { radius_px: 14.0 },
            PhotoOp::Border {
                width_px: 4,
                color: "accent".into(),
                radius_px: Some(16.0),
            },
            PhotoOp::Flip {
                horizontal: true,
                vertical: false,
            },
            PhotoOp::Rotate { degrees: 90 },
            PhotoOp::Resize {
                width: 64,
                height: 64,
                fit: Some(ImageFit::Cover),
            },
        ];
        let (edited, rcpt) = apply_photo_pipeline(base, &ops, theme).expect("apply pipeline");
        assert_eq!((edited.width, edited.height), (64, 64));
        assert_eq!(rcpt.ops_applied, ops.len());

        // 6. ChromaKey + Auto-Trim check
        let mut green_box = RgbaImage::new_solid(40, 40, Rgba8::new(0, 255, 0, 255)).expect("green");
        let patch = RgbaImage::new_solid(12, 12, Rgba8::new(234, 88, 41, 255)).expect("patch");
        composite_layer(&mut green_box, &patch, 14, 14, 1.0, BlendMode::Normal);
        let (keyed, _) = apply_photo_pipeline(
            green_box,
            &[
                PhotoOp::ChromaKey {
                    color: "#00ff00".into(),
                    tolerance: 0.15,
                    feather: 0.05,
                    despill: 0.0,
                },
                PhotoOp::Trim {
                    tolerance: 10,
                    padding: 2,
                },
            ],
            theme,
        )
        .expect("chroma + trim");
        assert_eq!((keyed.width, keyed.height), (16, 16));
        assert_eq!(keyed.pixels[3], 0, "corner pixel should remain keyed transparent");

        // 7. Static-prefix & full-frame caching in StudioRasterSession + exact pixel parity
        let mut scene1 = compile_studio_template(
            "og_card",
            Some(&json!({ "title": "Cache Parity", "eyebrow": "WAVE 1" })),
            None,
            Some("avatar".into()),
        )
        .expect("compile template");
        scene1.layers.push(SceneNode::Circle {
            cx: 120.0,
            cy: 120.0,
            r: 24.0,
            style: BoxStyle {
                fill: Some(PaintSpec::Color("accent".into())),
                ..Default::default()
            },
        });
        let mut scene2 = scene1.clone();
        if let Some(SceneNode::Circle { cx, .. }) = scene2.layers.last_mut() {
            *cx = 220.0;
        }
        let mut scene3 = scene1.clone();
        if let Some(SceneNode::Circle { cx, .. }) = scene3.layers.last_mut() {
            *cx = 320.0;
        }

        let res1 = resolve_scene(&scene1).expect("resolve 1");
        let res2 = resolve_scene(&scene2).expect("resolve 2");
        let res3 = resolve_scene(&scene3).expect("resolve 3");

        let mut cached_session = StudioRasterSession::new(512, 512).expect("session");
        let _pm1 = cached_session.render_pixmap(&res1).expect("pm1");
        let _pm1_repeat = cached_session.render_pixmap(&res1).expect("pm1 repeat");
        assert_eq!(cached_session.full_cache_hits, 1);
        let _pm2 = cached_session.render_pixmap(&res2).expect("pm2 (primes prefix cache)");
        let pm3_cached = cached_session.render_pixmap(&res3).expect("pm3 (prefix cache hit)");
        assert_eq!(cached_session.prefix_cache_hits, 1);

        let pm3_fresh = render_scene_to_pixmap(&res3).expect("pm3 fresh");
        let diff_max = pm3_cached
            .data_as_u8_slice()
            .iter()
            .zip(pm3_fresh.data_as_u8_slice().iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            diff_max <= 1,
            "static-prefix cache diverged from fresh render by {diff_max} LSB"
        );
    }

    #[test]
    fn wave2_vector_booleans_offset_repeater_text_on_path_and_vector_pdf() {
        // 1. Exact Planar Path Booleans: two overlapping 100x100 squares offset by (50, 0)
        //    Area(A) = 10_000, Area(B) = 10_000, Intersection = 5_000, Union = 15_000,
        //    Subtract(A-B) = 5_000, Exclude(A^B) = 10_000.
        let sq_a = "M 100 100 L 200 100 L 200 200 L 100 200 Z".to_string();
        let sq_b = "M 150 100 L 250 100 L 250 200 L 150 200 Z".to_string();

        let area_of = |bp: &vello_cpu::kurbo::BezPath| -> f64 {
            use vello_cpu::kurbo::Shape;
            bp.area().abs()
        };

        let unite = boolean_svg_d_list(&[sq_a.clone(), sq_b.clone()], PathBooleanOp::Unite, None, None)
            .expect("unite");
        assert!(
            (area_of(&unite) - 15_000.0).abs() < 80.0,
            "unite area expected ~15000, got {}",
            area_of(&unite)
        );

        let sub = boolean_svg_d_list(&[sq_a.clone(), sq_b.clone()], PathBooleanOp::Subtract, None, None)
            .expect("subtract");
        assert!(
            (area_of(&sub) - 5_000.0).abs() < 80.0,
            "subtract area expected ~5000, got {}",
            area_of(&sub)
        );

        let inter = boolean_svg_d_list(&[sq_a.clone(), sq_b.clone()], PathBooleanOp::Intersect, None, None)
            .expect("intersect");
        assert!(
            (area_of(&inter) - 5_000.0).abs() < 80.0,
            "intersect area expected ~5000, got {}",
            area_of(&inter)
        );

        let excl = boolean_svg_d_list(&[sq_a.clone(), sq_b.clone()], PathBooleanOp::Exclude, None, None)
            .expect("exclude");
        assert!(
            (area_of(&excl) - 10_000.0).abs() < 120.0,
            "exclude area expected ~10000, got {}",
            area_of(&excl)
        );

        // 2. Offset Path (+10px around 100x100 square -> 120x120 = 14_400 area) & RDP simplify
        let sq_bp = parse_svg_path_d(&sq_a);
        let expanded = offset_bez_path(&sq_bp, 10.0, 4.0);
        assert!(
            (area_of(&expanded) - 14_400.0).abs() < 120.0,
            "offset(+10) area expected ~14400, got {}",
            area_of(&expanded)
        );
        let simplified = simplify_bez_path(&expanded, 0.5);
        assert!(!simplified.elements().is_empty());

        // 3. Full Scene combining PathBoolean (crescent/cutout) + Radial Repeater + MirrorXy Repeater
        //    + TextOnPath rendered cleanly to SVG, PNG, AND direct Vector PDF!
        let spec = StudioCanvasSpec {
            width: Some(600),
            height: Some(600),
            title: Some("Wave 2 Pro Vector Badge".into()),
            layers: vec![
                SceneNode::PathBoolean {
                    op: PathBooleanOp::Subtract,
                    paths: vec![sq_a, sq_b],
                    offset_px: Some(4.0),
                    simplify_px: Some(0.5),
                    smooth_tol: None,
                    expand_stroke_px: None,
                    dashed: false,
                    style: BoxStyle {
                        fill: Some(PaintSpec::Color("accent".into())),
                        stroke: Some("fg".into()),
                        stroke_width: Some(2.0),
                        ..Default::default()
                    },
                },
                SceneNode::Repeater {
                    mode: RepeaterMode::Radial,
                    count: 12,
                    cols: None,
                    rows: None,
                    spacing_x: None,
                    spacing_y: None,
                    center_x: Some(300.0),
                    center_y: Some(300.0),
                    start_angle_deg: Some(0.0),
                    sweep_deg: 360.0,
                    rotate_items: true,
                    scale_step: None,
                    opacity_step: None,
                    child: Box::new(SceneNode::Circle {
                        cx: 300.0,
                        cy: 300.0,
                        r: 8.0,
                        style: BoxStyle {
                            fill: Some(PaintSpec::Color("accent".into())),
                            ..Default::default()
                        },
                    }),
                    style: BoxStyle {
                        radius: Some(150.0),
                        ..Default::default()
                    },
                },
                SceneNode::TextOnPath {
                    text: "ZENKO PRO VECTOR ENGINE".into(),
                    d: "M 140 300 A 160 160 0 1 1 460 300".into(),
                    size: Some(20.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    letter_spacing: Some(2.0),
                    start_offset: None,
                    baseline_shift: Some(-10.0),
                    align: TextAlign::Center,
                    style: BoxStyle::default(),
                },
            ],
            ..Default::default()
        };

        let (svg_bytes, svg_rcpt) = render_studio_scene(&spec, StudioImageFormat::Svg).expect("wave2 svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8 svg");
        assert!(svg_str.contains("rotate("), "expected rotated curved glyphs in SVG");
        assert!(svg_rcpt.audit.draw_command_count >= 30);

        let (png_bytes, _) = render_studio_scene(&spec, StudioImageFormat::Png).expect("wave2 png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let (pdf_bytes, pdf_rcpt) = render_studio_scene(&spec, StudioImageFormat::Pdf).expect("wave2 vector pdf");
        assert!(pdf_bytes.starts_with(b"%PDF-"), "expected valid PDF header");
        assert_eq!(pdf_rcpt.format, "pdf");
        assert!(pdf_bytes.len() > 1024);
    }

    #[test]
    fn wave3_vfx_particles_masked_group_loop_modes_and_expressions() {
        // 1. LoopMode exact math: Clamp, Cycle, PingPong, Continue
        assert!(
            (eval_track_value_with_loop(1.5, 0.0, 1.0, 0.0, 100.0, EasingKind::Linear, LoopMode::Clamp) - 100.0).abs()
                < 1e-3
        );
        assert!(
            (eval_track_value_with_loop(1.25, 0.0, 1.0, 0.0, 100.0, EasingKind::Linear, LoopMode::Cycle) - 25.0).abs()
                < 1e-3
        );
        assert!(
            (eval_track_value_with_loop(1.25, 0.0, 1.0, 0.0, 100.0, EasingKind::Linear, LoopMode::PingPong) - 75.0).abs()
                < 1e-3
        );
        assert!(
            (eval_track_value_with_loop(1.5, 0.0, 1.0, 0.0, 100.0, EasingKind::Linear, LoopMode::Continue) - 150.0).abs()
                < 1e-2
        );

        // 2. All 5 declarative MotionExpression variants
        let w1 = eval_motion_expression(
            &MotionExpression::Wiggle {
                freq: 2.0,
                amp: 20.0,
                octaves: 3,
                seed: Some(99),
            },
            0.75,
            0.0,
            42,
            0,
        );
        let w2 = eval_motion_expression(
            &MotionExpression::Wiggle {
                freq: 2.0,
                amp: 20.0,
                octaves: 3,
                seed: Some(99),
            },
            0.75,
            0.0,
            42,
            0,
        );
        assert!((w1 - w2).abs() < 1e-6 && w1.abs() <= 20.5);

        let sin_q = eval_motion_expression(
            &MotionExpression::Sine {
                freq: 1.0,
                amp: 10.0,
                phase_deg: 0.0,
            },
            0.25,
            0.0,
            42,
            0,
        );
        assert!((sin_q - 10.0).abs() < 1e-3);

        let bounce_0 = eval_motion_expression(
            &MotionExpression::Bounce {
                freq: 2.0,
                amp: 30.0,
                decay: 1.5,
            },
            0.25,
            0.0,
            42,
            0,
        );
        assert!(bounce_0 > 15.0 && bounce_0 <= 30.0);

        let beat_hit = eval_motion_expression(
            &MotionExpression::BeatPulse {
                bpm: 120.0,
                amp: 0.25,
                decay: 10.0,
                beat_times_sec: vec![0.5, 1.0],
            },
            0.5,
            0.0,
            42,
            0,
        );
        assert!((beat_hit - 0.25).abs() < 1e-4);

        let lin = eval_motion_expression(
            &MotionExpression::LinearRate { per_sec: 90.0 },
            2.0,
            0.5,
            42,
            0,
        );
        assert!((lin - 135.0).abs() < 1e-3);

        // 3. All 8 ParticlePresets emit deterministic commands & are statelessly seekable
        let all_presets = [
            ParticlePreset::Confetti,
            ParticlePreset::Snow,
            ParticlePreset::Sparks,
            ParticlePreset::Stars,
            ParticlePreset::Bokeh,
            ParticlePreset::Bubbles,
            ParticlePreset::FloatText,
            ParticlePreset::Embers,
        ];
        for preset in all_presets {
            let spec = StudioCanvasSpec {
                width: Some(400),
                height: Some(300),
                layers: vec![SceneNode::Particles {
                    preset,
                    shape: None,
                    count: 24,
                    time_sec: Some(1.15),
                    speed: 1.0,
                    gravity: None,
                    size_scale: 1.0,
                    seed: 77,
                    colors: Vec::new(),
                    glyph: Some("Z".into()),
                    style: BoxStyle::default(),
                }],
                ..Default::default()
            };
            let res_a = resolve_scene(&spec).expect("resolve particle preset A");
            let res_b = resolve_scene(&spec).expect("resolve particle preset B");
            assert_eq!(res_a.commands.len(), res_b.commands.len());
            assert!(
                res_a.commands.len() >= 4,
                "preset {preset:?} emitted too few commands: {}",
                res_a.commands.len()
            );
        }

        // 4. MaskedGroup (CircleIris + WipeLeft + custom mask_path) across SVG, PNG, PDF & GIF
        //    plus StudioRasterSession prefix-cache clip-boundary parity check!
        let make_masked_spec = |prog: f32, circle_x: f32| StudioCanvasSpec {
            width: Some(480),
            height: Some(320),
            title: Some("Wave 3 VFX Masked & Particles".into()),
            layers: vec![
                SceneNode::MaskedGroup {
                    mask_path: None,
                    reveal: Some(MaskRevealKind::CircleIris),
                    progress: Some(prog),
                    style: BoxStyle {
                        id: Some("hero_mask".into()),
                        x: Some(40.0),
                        y: Some(40.0),
                        width: Some(400.0),
                        height: Some(240.0),
                        radius: Some(16.0),
                        ..Default::default()
                    },
                    children: vec![
                        SceneNode::Rect {
                            dash: Vec::new(),
                            style: BoxStyle {
                                x: Some(40.0),
                                y: Some(40.0),
                                width: Some(400.0),
                                height: Some(240.0),
                                fill: Some(PaintSpec::Color("surface".into())),
                                ..Default::default()
                            },
                        },
                        SceneNode::Circle {
                            cx: circle_x,
                            cy: 160.0,
                            r: 48.0,
                            style: BoxStyle {
                                fill: Some(PaintSpec::Color("accent".into())),
                                ..Default::default()
                            },
                        },
                    ],
                },
                SceneNode::Particles {
                    preset: ParticlePreset::Confetti,
                    shape: None,
                    count: 20,
                    time_sec: Some(prog),
                    speed: 1.0,
                    gravity: None,
                    size_scale: 1.0,
                    seed: 42,
                    colors: Vec::new(),
                    glyph: None,
                    style: BoxStyle::default(),
                },
            ],
            ..Default::default()
        };

        let s1 = make_masked_spec(0.65, 180.0);
        let s2 = make_masked_spec(0.65, 260.0);
        let (svg_bytes, _) = render_studio_scene(&s1, StudioImageFormat::Svg).expect("wave3 svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8 svg");
        assert!(svg_str.contains("<clipPath id=\"zs-mask-"));
        assert!(svg_str.contains("clip-path=\"url(#zs-mask-"));

        let (png_bytes, _) = render_studio_scene(&s1, StudioImageFormat::Png).expect("wave3 png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let (pdf_bytes, _) = render_studio_scene(&s1, StudioImageFormat::Pdf).expect("wave3 pdf");
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        // Verify StudioRasterSession never splits an open PushClip across prefix cache!
        let r1 = resolve_scene(&s1).expect("r1");
        let r2 = resolve_scene(&s2).expect("r2");
        let mut sess = StudioRasterSession::new(480, 320).expect("session");
        let _ = sess.render_pixmap(&r1).expect("pm1");
        let pm2_cached = sess.render_pixmap(&r2).expect("pm2 cached");
        let pm2_fresh = render_scene_to_pixmap(&r2).expect("pm2 fresh");
        let max_diff = pm2_cached
            .data_as_u8_slice()
            .iter()
            .zip(pm2_fresh.data_as_u8_slice().iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= 1,
            "clip-boundary prefix cache diverged from fresh render by {max_diff} LSB"
        );

        // 5. Multi-frame Motion Timeline driving MaskedGroup progress + LoopMode::PingPong + Expression + Particles
        let motion = StudioMotionSpec {
            width: Some(360),
            height: Some(240),
            fps: Some(6),
            scenes: vec![MotionSceneSpec {
                duration_sec: Some(1.0),
                entrance: EntrancePreset::None,
                layers: vec![
                    SceneNode::MaskedGroup {
                        mask_path: None,
                        reveal: Some(MaskRevealKind::WipeLeft),
                        progress: Some(0.0),
                        style: BoxStyle {
                            id: Some("reveal_box".into()),
                            x: Some(20.0),
                            y: Some(20.0),
                            width: Some(320.0),
                            height: Some(200.0),
                            radius: Some(12.0),
                            ..Default::default()
                        },
                        children: vec![SceneNode::Rect {
                            dash: Vec::new(),
                            style: BoxStyle {
                                id: Some("wiggle_card".into()),
                                x: Some(40.0),
                                y: Some(40.0),
                                width: Some(280.0),
                                height: Some(160.0),
                                radius: Some(16.0),
                                fill: Some(PaintSpec::Color("accent".into())),
                                ..Default::default()
                            },
                        }],
                    },
                    SceneNode::Particles {
                        preset: ParticlePreset::FloatText,
                        shape: None,
                        count: 10,
                        time_sec: None, // auto-driven by global_sec per frame!
                        speed: 1.0,
                        gravity: None,
                        size_scale: 1.0,
                        seed: 123,
                        colors: Vec::new(),
                        glyph: Some("Z".into()),
                        style: BoxStyle::default(),
                    },
                ],
                tracks: vec![
                    MotionTrack {
                        target_id: "reveal_box".into(),
                        property: MotionProperty::Progress,
                        from: 0.1,
                        to: 1.0,
                        start_sec: 0.0,
                        duration_sec: 0.5,
                        easing: EasingKind::EaseOutCubic,
                        stagger_sec: 0.0,
                        loop_duration_sec: None,
                        freeze_at_sec: None,
                        color_from: None,
                        color_to: None,
                        noise_freq: None,
                        loop_mode: LoopMode::PingPong,
                        expression: None,
                        ..Default::default()
                    },
                    MotionTrack {
                        target_id: "wiggle_card".into(),
                        property: MotionProperty::TranslateY,
                        from: 0.0,
                        to: 0.0,
                        start_sec: 0.0,
                        duration_sec: 1.0,
                        easing: EasingKind::Linear,
                        stagger_sec: 0.0,
                        loop_duration_sec: None,
                        freeze_at_sec: None,
                        color_from: None,
                        color_to: None,
                        noise_freq: None,
                        loop_mode: LoopMode::Clamp,
                        expression: Some(MotionExpression::Wiggle {
                            freq: 2.5,
                            amp: 8.0,
                            octaves: 2,
                            seed: Some(7),
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let (gif_bytes, gif_rcpt) =
            render_studio_animation(&motion, StudioAnimFormat::Gif).expect("wave3 gif");
        assert!(gif_bytes.starts_with(b"GIF89a"));
        assert_eq!(gif_rcpt.total_frames, 6);
    }

    #[test]
    fn wave4_patchable_projects_nle_video_editing_and_otio_export() {
        // 1. Patchable `.zstudio.json` Canvas Project: create -> inspect -> patch -> transactional error -> undo -> redo -> render
        let base_canvas = StudioCanvasSpec {
            width: Some(480),
            height: Some(320),
            title: Some("Initial Card".into()),
            layers: vec![
                SceneNode::Text {
                    text: "Hello Wave 4".into(),
                    size: Some(32.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: None,
                    max_lines: None,
                    letter_spacing: None,
                    style: BoxStyle {
                        id: Some("headline".into()),
                        x: Some(32.0),
                        y: Some(60.0),
                        ..Default::default()
                    },
                },
                SceneNode::Circle {
                    cx: 400.0,
                    cy: 160.0,
                    r: 36.0,
                    style: BoxStyle {
                        id: Some("accent_dot".into()),
                        fill: Some(PaintSpec::Color("accent".into())),
                        ..Default::default()
                    },
                },
            ],
            ..Default::default()
        };
        let mut proj = StudioProjectFile::new_canvas("wave4-demo", base_canvas);
        let summary0 = inspect_project(&proj);
        assert_eq!(summary0.kind, "canvas");
        assert_eq!(summary0.revision, 1);
        assert!(summary0.node_ids.contains(&"headline".to_string()));
        assert!(summary0.node_ids.contains(&"accent_dot".to_string()));

        let patch_rcpt = apply_project_patches(
            &mut proj,
            &[
                ProjectPatchOp::SetTitle {
                    title: "Patched Card".into(),
                },
                ProjectPatchOp::SetTheme {
                    theme: "midnight_cyan".into(),
                },
                ProjectPatchOp::SetNode {
                    target_id: "headline".into(),
                    scene_idx: None,
                    fields: NodePatchFields {
                        text: Some("Surgically Patched!".into()),
                        size: Some(36.0),
                        ..Default::default()
                    },
                },
                ProjectPatchOp::AddLayer {
                    scene_idx: None,
                    node: SceneNode::Particles {
                        preset: ParticlePreset::Stars,
                        shape: None,
                        count: 12,
                        time_sec: Some(0.5),
                        speed: 1.0,
                        gravity: None,
                        size_scale: 1.0,
                        seed: 9,
                        colors: Vec::new(),
                        glyph: None,
                        style: BoxStyle {
                            id: Some("sparkle_fx".into()),
                            ..Default::default()
                        },
                    },
                },
            ],
        )
        .expect("apply canvas patch");
        assert_eq!(patch_rcpt.revision, 2);
        assert_eq!(patch_rcpt.ops_applied, 4);
        assert_eq!(patch_rcpt.undo_depth, 1);

        // Transactional safety: invalid op in a multi-op batch leaves project completely unchanged!
        let err = apply_project_patches(
            &mut proj,
            &[
                ProjectPatchOp::SetTitle {
                    title: "Should Roll Back".into(),
                },
                ProjectPatchOp::SetNode {
                    target_id: "does_not_exist".into(),
                    scene_idx: None,
                    fields: NodePatchFields {
                        text: Some("nope".into()),
                        ..Default::default()
                    },
                },
            ],
        );
        assert!(err.is_err());
        assert_eq!(proj.revision, 2);
        assert_eq!(inspect_project(&proj).title.as_deref(), Some("Patched Card"));

        // Undo & Redo
        assert_eq!(proj.undo(1).expect("undo"), 1);
        assert_eq!(inspect_project(&proj).title.as_deref(), Some("Initial Card"));
        assert_eq!(proj.redo_stack.len(), 1);
        assert_eq!(proj.redo(1).expect("redo"), 1);
        assert_eq!(inspect_project(&proj).title.as_deref(), Some("Patched Card"));

        // JSON round-trip & render patched canvas (also proves MaskedGroup & Repeater have zero duplicate `radius` keys!)
        apply_project_patches(
            &mut proj,
            &[
                ProjectPatchOp::AddLayer {
                    scene_idx: None,
                    node: SceneNode::MaskedGroup {
                        mask_path: None,
                        reveal: Some(MaskRevealKind::CircleIris),
                        progress: Some(0.85),
                        style: BoxStyle {
                            id: Some("roundtrip_mask".into()),
                            radius: Some(18.0),
                            ..Default::default()
                        },
                        children: Vec::new(),
                    },
                },
                ProjectPatchOp::AddLayer {
                    scene_idx: None,
                    node: SceneNode::Repeater {
                        mode: RepeaterMode::Radial,
                        count: 6,
                        cols: None,
                        rows: None,
                        spacing_x: None,
                        spacing_y: None,
                        center_x: Some(240.0),
                        center_y: Some(160.0),
                        start_angle_deg: None,
                        sweep_deg: 360.0,
                        rotate_items: true,
                        scale_step: None,
                        opacity_step: None,
                        child: Box::new(SceneNode::Circle {
                            cx: 240.0,
                            cy: 160.0,
                            r: 4.0,
                            style: BoxStyle::default(),
                        }),
                        style: BoxStyle {
                            id: Some("roundtrip_rep".into()),
                            radius: Some(80.0),
                            ..Default::default()
                        },
                    },
                },
            ],
        )
        .expect("add masked_group + repeater");
        let json_str = serde_json::to_string_pretty(&proj).expect("serialize project");
        let reloaded: StudioProjectFile =
            serde_json::from_str(&json_str).expect("deserialize project with masked_group + repeater");
        assert!(inspect_project(&reloaded).node_ids.contains(&"roundtrip_mask".to_string()));
        assert!(inspect_project(&reloaded).node_ids.contains(&"roundtrip_rep".to_string()));
        if let StudioProjectPayload::Canvas(ref c) = reloaded.project {
            let (png, _) = render_studio_scene(c, StudioImageFormat::Png).expect("render patched canvas");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        } else {
            panic!("expected canvas payload");
        }

        // Ergonomic Serde aliases discovered during live-agent testing
        let lm_a: LoopMode = serde_json::from_value(json!("ping_pong")).expect("ping_pong");
        let lm_b: LoopMode = serde_json::from_value(json!("pingpong")).expect("pingpong alias");
        assert_eq!(lm_a, LoopMode::PingPong);
        assert_eq!(lm_b, LoopMode::PingPong);
        let trk: MotionTrack = serde_json::from_value(json!({
            "target": "hero",
            "property": "x",
            "from": 0.0,
            "to": 40.0,
            "loop_mode": "pingpong"
        }))
        .expect("motion track aliases");
        assert_eq!(trk.target_id, "hero");
        assert_eq!(trk.property, MotionProperty::TranslateX);
        let rc_op: PhotoOp = serde_json::from_value(json!({ "op": "rounded_corners", "radius": 24 }))
            .expect("rounded_corners radius alias");
        let bd_op: PhotoOp = serde_json::from_value(json!({ "op": "border" }))
            .expect("border default width_px");
        assert!(matches!(rc_op, PhotoOp::RoundedCorners { radius_px } if (radius_px - 24.0).abs() < 1e-3));
        assert!(matches!(bd_op, PhotoOp::Border { width_px: 3, .. }));

        // 2. Patchable Motion Project: AddScene, UpdateScene, ReorderScenes, AddTrack, AddCaption
        let mut mproj = StudioProjectFile::new_motion(
            "wave4-motion",
            StudioMotionSpec {
                width: Some(320),
                height: Some(180),
                fps: Some(6),
                title: Some("Motion Proj".into()),
                scenes: vec![MotionSceneSpec {
                    id: Some("s0".into()),
                    duration_sec: Some(0.8),
                    template: Some("og_card".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        apply_project_patches(
            &mut mproj,
            &[
                ProjectPatchOp::AddScene {
                    index: None,
                    scene: MotionSceneSpec {
                        id: Some("s1".into()),
                        duration_sec: Some(1.0),
                        template: Some("quote_card".into()),
                        transition_in: SceneTransitionKind::Crossfade,
                        ..Default::default()
                    },
                },
                ProjectPatchOp::UpdateScene {
                    scene_idx: 0,
                    duration_sec: Some(1.2),
                    entrance: Some(EntrancePreset::SpringPop),
                    transition_in: None,
                    transition_sec: None,
                },
                ProjectPatchOp::ReorderScenes { order: vec![1, 0] },
                ProjectPatchOp::AddCaption {
                    scene_idx: 0,
                    cue: CaptionCue {
                        start_sec: 0.1,
                        end_sec: 0.8,
                        text: "Reordered first scene".into(),
                    },
                },
            ],
        )
        .expect("patch motion project");
        let m_summary = inspect_project(&mproj);
        assert_eq!(m_summary.scene_count, 2);

        // Motion OpenTimelineIO export validation
        if let StudioProjectPayload::Motion(ref ms) = mproj.project {
            let otio_str = export_motion_to_otio_json(ms, Some("hub:zstudio/demo.mp4"))
                .expect("export motion otio");
            let otio_val: serde_json::Value = serde_json::from_str(&otio_str).expect("parse motion otio");
            assert_eq!(otio_val["OTIO_SCHEMA"], "Timeline.1");
            assert_eq!(otio_val["tracks"]["children"][0]["kind"], "Video");
        }

        // 3. Pure-Rust NLE Video Editor (GIF + PNG clip stitch, trim, speed ramp, grade, inline ZStudio overlay) + OTIO
        let tmp_dir = std::env::temp_dir().join(format!("zenko_wave4_nle_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).expect("mkdir tmp");
        let clip0_gif = tmp_dir.join("clip0.gif");
        let clip1_png = tmp_dir.join("clip1.png");

        let tiny_motion = StudioMotionSpec {
            width: Some(240),
            height: Some(160),
            fps: Some(6),
            scenes: vec![MotionSceneSpec {
                duration_sec: Some(0.8),
                template: Some("quote_card".into()),
                entrance: EntrancePreset::FadeUp,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (gif_bytes, _) =
            render_studio_animation(&tiny_motion, StudioAnimFormat::Gif).expect("gen clip0 gif");
        std::fs::write(&clip0_gif, &gif_bytes).expect("write clip0");

        let (png_bytes, _) = render_studio_template(
            "og_card",
            Some(&json!({ "eyebrow": "CLIP 2", "title": "NLE Stitch" })),
            None,
            Some("avatar".into()),
            StudioImageFormat::Png,
        )
        .expect("gen clip1 png");
        std::fs::write(&clip1_png, &png_bytes).expect("write clip1");

        let nle_spec = NleEditSpec {
            title: Some("Wave 4 NLE Showcase".into()),
            width: Some(320),
            height: Some(180),
            fps: Some(6),
            clips: vec![
                NleClip {
                    path: clip0_gif.display().to_string(),
                    label: Some("Intro GIF".into()),
                    start_sec: Some(0.0),
                    duration_sec: Some(0.6),
                    speed: Some(1.5),
                    grade: Some(NleColorGrade {
                        preset: Some("obsidian_cinema".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                NleClip {
                    path: clip1_png.display().to_string(),
                    label: Some("Outro Card".into()),
                    duration_sec: Some(0.5),
                    transition_in: NleTransitionKind::Crossfade,
                    transition_sec: Some(0.25),
                    flip_h: true,
                    ..Default::default()
                },
            ],
            overlays: vec![NleOverlay {
                path: None,
                canvas: Some(StudioCanvasSpec {
                    width: Some(96),
                    height: Some(32),
                    background: Some(BackgroundSpec::Solid {
                        color: "accent".into(),
                    }),
                    root: Some(SceneNode::Text {
                        text: "LIVE".into(),
                        size: Some(14.0),
                        bold: true,
                        italic: false,
                        mono: false,
                        color: Some("accent_fg".into()),
                        align: TextAlign::Center,
                        line_height: None,
                        max_lines: None,
                        letter_spacing: None,
                        style: BoxStyle::default(),
                    }),
                    ..Default::default()
                }),
                x: 12,
                y: 12,
                width: None,
                height: None,
                start_sec: Some(0.0),
                end_sec: Some(1.2),
                opacity: Some(0.9),
            }],
            grade: Some(NleColorGrade {
                preset: Some("vermilion_warm".into()),
                ..Default::default()
            }),
            captions: vec![CaptionCue {
                start_sec: 0.0,
                end_sec: 0.8,
                text: "Pure-Rust NLE edit".into(),
            }],
            ..Default::default()
        };

        // Pure-Rust NLE -> fast-start MP4
        let (pure_mp4, pure_rcpt) = render_nle_edit(
            &nle_spec,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("pure-rust NLE mp4");
        assert_eq!(&pure_mp4[4..8], b"ftyp");
        assert_eq!(pure_rcpt.clip_count, 2);
        assert_eq!(pure_rcpt.overlay_count, 1);
        assert!(pure_rcpt.duration_sec >= 0.4);

        // OpenTimelineIO export from NleEditSpec
        let nle_otio = export_nle_to_otio_json(&nle_spec).expect("export nle otio");
        let nle_otio_val: serde_json::Value = serde_json::from_str(&nle_otio).expect("parse nle otio");
        assert_eq!(nle_otio_val["OTIO_SCHEMA"], "Timeline.1");
        let tracks = nle_otio_val["tracks"]["children"].as_array().expect("tracks");
        assert_eq!(tracks.len(), 2, "expected V1 + V2_Overlays tracks");
        assert_eq!(tracks[0]["markers"][0]["OTIO_SCHEMA"], "Marker.2");
        assert_eq!(
            tracks[0]["children"][0]["effects"][0]["OTIO_SCHEMA"],
            "LinearTimeWarp.1"
        );
        assert_eq!(tracks[0]["children"][1]["OTIO_SCHEMA"], "Transition.1");

        // If host `ffmpeg` is available, ALSO test the full FFmpeg NLE filtergraph + soundtrack WAV!
        if ffmpeg_is_available() {
            let wav = synthesize_soundtrack_wav(
                SoundtrackKind::WarmAmbient,
                2.0,
                DEFAULT_STUDIO_AUDIO_RATE,
                42,
            );
            let (ff_mp4, ff_rcpt) = render_nle_edit(
                &nle_spec,
                StudioVideoFormat::Mp4,
                VideoEncoderMode::Ffmpeg,
                Some(&wav),
            )
            .expect("ffmpeg NLE mp4");
            assert_eq!(&ff_mp4[4..8], b"ftyp");
            assert!(ff_rcpt.has_audio);
            let out_verify = tmp_dir.join("verify_nle.mp4");
            std::fs::write(&out_verify, &ff_mp4).expect("write verify mp4");
            let status = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&out_verify)
                .args(["-f", "null", "-"])
                .status()
                .expect("run ffmpeg verify");
            assert!(status.success(), "FFmpeg NLE MP4 must decode cleanly");
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn v332_anime_motion_keyframes_grid_stagger_split_text_camera_and_lipsync() {
        // 1. Multi-keyframe stops with custom CurveEasing (CubicBezier, Spring, Steps, Elastic/Back/Bounce)
        let stops = vec![
            KeyframeStop {
                at: 0.0,
                value: 0.0,
                easing: None,
                roving: false,
            },
            KeyframeStop {
                at: 0.5,
                value: 100.0,
                easing: Some(CurveEasing::CubicBezier {
                    x1: 0.2,
                    y1: 0.9,
                    x2: 0.3,
                    y2: 1.0,
                }),
                roving: false,
            },
            KeyframeStop {
                at: 1.0,
                value: 50.0,
                easing: Some(CurveEasing::BounceOut),
                roving: false,
            },
        ];
        assert!((eval_keyframes(&stops, 0.0, 2.0, EasingKind::Linear) - 0.0).abs() < 1e-4);
        assert!((eval_keyframes(&stops, 0.5, 2.0, EasingKind::Linear) - 100.0).abs() < 1e-4);
        assert!((eval_keyframes(&stops, 1.0, 2.0, EasingKind::Linear) - 50.0).abs() < 1e-4);
        let stepped = eval_curve_easing(
            &CurveEasing::Steps {
                count: 4,
                jump_start: false,
            },
            0.6,
            0.6,
        );
        assert!((stepped - 0.5).abs() < 1e-6);
        assert!(
            eval_curve_easing(
                &CurveEasing::Spring {
                    mass: 1.0,
                    stiffness: 240.0,
                    damping: 18.0,
                    velocity: 2.0,
                },
                1.0,
                1.5,
            ) > 0.9
        );

        // 2. 2D grid radial stagger symmetry from Center on a 3x3 grid
        let grid_stag = StaggerSpec {
            step_sec: 0.1,
            from: StaggerOrigin::Center,
            grid: Some([3, 3]),
            axis: StaggerAxis::Radial,
            easing: EasingKind::Linear,
        };
        let center_d = eval_stagger_delay_sec(&grid_stag, 4, 9);
        let tl_d = eval_stagger_delay_sec(&grid_stag, 0, 9);
        let br_d = eval_stagger_delay_sec(&grid_stag, 8, 9);
        assert!(center_d.abs() < 1e-5, "center cell delay must be 0");
        assert!(
            (tl_d - br_d).abs() < 1e-5 && tl_d > 0.12,
            "symmetric corners must share exact radial stagger delay"
        );

        // 3. SplitText + ScrambleText determinism + SceneNode::SplitText + TransformGroup + Camera2D
        assert_eq!(split_text_units("Hello Zenko World", SplitTextMode::Words).len(), 3);
        assert_eq!(split_text_units("CAT", SplitTextMode::Chars).len(), 3);
        let s_a = eval_scramble_text("ZENKO", 0.4, 12);
        let s_b = eval_scramble_text("ZENKO", 0.4, 12);
        assert_eq!(s_a, s_b);
        assert_eq!(eval_scramble_text("ZENKO", 1.0, 12), "ZENKO");

        let scaled_canvas = StudioCanvasSpec {
            width: Some(320),
            height: Some(180),
            camera: Some(Camera2D {
                pan_x: 4.0,
                pan_y: -2.0,
                zoom: 1.08,
                rotation_deg: 2.0,
                shake_amp: 1.5,
                shake_freq: 4.0,
            }),
            time_sec: Some(0.5),
            layers: vec![
                SceneNode::TransformGroup {
                    style: BoxStyle {
                        x: Some(160.0),
                        y: Some(90.0),
                        scale: Some(1.6),
                        rotation_deg: Some(15.0),
                        skew_x_deg: Some(6.0),
                        ..Default::default()
                    },
                    children: vec![SceneNode::Circle {
                        cx: 160.0,
                        cy: 90.0,
                        r: 22.0,
                        style: BoxStyle {
                            fill: Some(PaintSpec::Color("accent".into())),
                            ..Default::default()
                        },
                    }],
                },
                SceneNode::SplitText {
                    text: "KINETIC MOTION".into(),
                    mode: SplitTextMode::Words,
                    preset: SplitTextPreset::PopSpring,
                    progress: Some(0.75),
                    size: Some(26.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Center,
                    stagger: Some(StaggerSpec::default()),
                    distance_px: Some(24.0),
                    time_sec: Some(0.5),
                    animator: None,
                    style: BoxStyle {
                        x: Some(20.0),
                        y: Some(120.0),
                        width: Some(280.0),
                        height: Some(48.0),
                        ..Default::default()
                    },
                },
            ],
            ..Default::default()
        };
        let (svg_b, _) = render_studio_scene(&scaled_canvas, StudioImageFormat::Svg).expect("svg");
        let svg_txt = String::from_utf8(svg_b).expect("utf8");
        assert!(
            svg_txt.contains("transform=\"matrix("),
            "PushTransform must emit SVG matrix groups"
        );
        let (png_b, _) = render_studio_scene(&scaled_canvas, StudioImageFormat::Png).expect("png");
        assert!(png_b.starts_with(b"\x89PNG\r\n\x1a\n"));
        let (pdf_b, _) = render_studio_scene(&scaled_canvas, StudioImageFormat::Pdf).expect("pdf");
        assert!(pdf_b.starts_with(b"%PDF-"));

        // Verify BoxStyle::scale actually changes rendered pixels (regression for dead BoxStyle::scale!)
        let mk_box = |sc: f32| StudioCanvasSpec {
            width: Some(160),
            height: Some(160),
            layers: vec![SceneNode::Rect {
                dash: Vec::new(),
                style: BoxStyle {
                    x: Some(60.0),
                    y: Some(60.0),
                    width: Some(40.0),
                    height: Some(40.0),
                    scale: Some(sc),
                    fill: Some(PaintSpec::Color("accent".into())),
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        let (p1, _) = render_studio_scene(&mk_box(1.0), StudioImageFormat::Png).expect("scale 1x");
        let (p2, _) = render_studio_scene(&mk_box(2.2), StudioImageFormat::Png).expect("scale 2.2x");
        assert_ne!(p1, p2, "BoxStyle::scale must visibly scale rasterized geometry");

        // 4. AudioEnvelopeCurve & AudioEnvelope expression lip-sync
        let sr = 24_000u32;
        let mut pcm = vec![0.0_f32; sr as usize]; // 1.0s: first 0.5s silent, second 0.5s loud 440Hz tone
        for (i, sample) in pcm.iter_mut().enumerate().skip((sr / 2) as usize) {
            *sample = ((i as f32) * std::f32::consts::TAU * 440.0 / (sr as f32)).sin() * 0.5;
        }
        let audio = DecodedMonoAudio {
            sample_rate: sr,
            samples: pcm,
        };
        let env = AudioEnvelopeCurve::from_audio(&audio, 24);
        assert!(env.sample_mouth_at(0.1) < 0.05, "silent section mouth should be closed");
        assert!(env.sample_mouth_at(0.75) > 0.5, "spoken section mouth should open wide");
        let live_loud = sample_audio_lipsync_at(&audio, 0.75);
        assert!(live_loud > 0.4);
    }

    #[test]
    fn v332_engine3d_primitives_pbr_quad_exporters_viewport3d_and_h264_8bit_frame_num() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Exercise EVERY procedural 3D primitive + hierarchy + linear/radial patterns
        let scene_all = Scene3DSpec {
            objects: vec![
                Object3D {
                    id: Some("bevel_box".into()),
                    geometry: Some(Primitive3D::Box {
                        size: [1.0, 0.8, 1.0],
                        bevel: 0.12,
                    }),
                    material: Material3D {
                        color: "accent".into(),
                        metallic: 0.4,
                        roughness: 0.28,
                        clearcoat: 0.5,
                        texture: ProceduralTexture3D::BrushedMetal,
                        ..Default::default()
                    },
                    position: [-2.0, 0.0, 0.0],
                    spin_deg_per_sec: [0.0, 60.0, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("sphere".into()),
                    geometry: Some(Primitive3D::Sphere {
                        radius: 0.55,
                        segments: 20,
                        rings: 12,
                    }),
                    material: Material3D {
                        color: "#38bdf8".into(),
                        texture: ProceduralTexture3D::Marble,
                        ..Default::default()
                    },
                    position: [0.0, 0.4, 0.0],
                    bob_amp: 0.15,
                    ..Default::default()
                },
                Object3D {
                    id: Some("icosphere".into()),
                    geometry: Some(Primitive3D::Icosphere {
                        radius: 0.45,
                        subdivisions: 2,
                    }),
                    position: [2.0, 0.0, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("cyl_cone_cap".into()),
                    geometry: Some(Primitive3D::Cylinder {
                        radius_top: 0.3,
                        radius_bottom: 0.4,
                        height: 0.9,
                        segments: 16,
                        open_ended: false,
                    }),
                    position: [-1.5, 0.0, -1.8],
                    children: vec![
                        Object3D {
                            id: Some("cone_hat".into()),
                            geometry: Some(Primitive3D::Cone {
                                radius: 0.35,
                                height: 0.5,
                                segments: 14,
                            }),
                            position: [0.0, 0.7, 0.0],
                            ..Default::default()
                        },
                        Object3D {
                            id: Some("capsule_arm".into()),
                            geometry: Some(Primitive3D::Capsule {
                                radius: 0.14,
                                length: 0.5,
                                segments: 12,
                                rings: 5,
                            }),
                            position: [0.55, 0.0, 0.0],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Object3D {
                    id: Some("torus_ring".into()),
                    geometry: Some(Primitive3D::Torus {
                        major_radius: 0.6,
                        minor_radius: 0.18,
                        radial_segments: 12,
                        tubular_segments: 20,
                    }),
                    position: [1.5, 0.2, -1.8],
                    material: Material3D {
                        color: "#f59e0b".into(),
                        metallic: 0.85,
                        roughness: 0.22,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                Object3D {
                    id: Some("extrude_svg".into()),
                    geometry: Some(Primitive3D::Extrude2d {
                        points: Vec::new(),
                        holes: Vec::new(),
                        svg_path: Some("M 0 0 L 1 0 L 0.5 1 Z".into()),
                        depth: 0.35,
                        bevel: 0.04,
                    }),
                    position: [-1.2, 0.0, 1.6],
                    ..Default::default()
                },
                Object3D {
                    id: Some("lathe_vase".into()),
                    geometry: Some(Primitive3D::Lathe {
                        profile: vec![[0.2, 0.0], [0.45, 0.3], [0.28, 0.7], [0.36, 1.0]],
                        segments: 16,
                    }),
                    position: [0.2, -0.3, 1.6],
                    ..Default::default()
                },
                Object3D {
                    id: Some("tube_pipe".into()),
                    geometry: Some(Primitive3D::Tube {
                        path: vec![[0.0, 0.0, 0.0], [0.4, 0.4, 0.2], [0.8, 0.2, 0.5]],
                        radius: 0.1,
                        tubular_segments: 12,
                        radial_segments: 8,
                        closed: false,
                    }),
                    position: [1.2, 0.0, 1.4],
                    ..Default::default()
                },
                Object3D {
                    id: Some("spur_gear".into()),
                    geometry: Some(Primitive3D::Gear {
                        teeth: 12,
                        module: 0.1,
                        thickness: 0.25,
                        bore_radius: 0.22,
                    }),
                    position: [0.0, 0.0, -2.5],
                    pattern_radial: Some(RadialPattern3D {
                        count: 2,
                        radius: 0.6,
                        axis: Axis3D::Y,
                    }),
                    ..Default::default()
                },
            ],
            ground_grid: true,
            ..Default::default()
        };

        // 2. Render PBR + shadows + SSAO + bloom + ACES + Quad 4-view studio sheet
        let mut quad_scene = scene_all.clone();
        quad_scene.view = ViewPreset3D::Quad;
        quad_scene.post.ssaa = 1;
        quad_scene.post.shadow_map_size = 128;
        let (quad_png, stats) =
            render_scene3d_to_png(&quad_scene, 256, 160, 0.5, theme).expect("quad 3d png");
        assert!(quad_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(stats.mesh_count >= 11);
        assert!(stats.triangle_count >= 500);

        // CelToon + Clay + Wireframe modes all render cleanly
        for mode in [
            ShadingMode3D::CelToon,
            ShadingMode3D::Clay,
            ShadingMode3D::Wireframe,
        ] {
            let mut s = scene_all.clone();
            s.shading = mode;
            s.post.ssaa = 1;
            s.post.shadows = false;
            let (png, _) = render_scene3d_to_png(&s, 128, 96, 0.25, theme).expect("mode png");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        }

        // 3. Native pure-Rust .glb (glTF 2.0), .obj, and binary .stl exports
        let (glb, glb_stats) = export_scene3d_to_glb(&scene_all, 0.0, theme).expect("glb export");
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]), 2);
        assert_eq!(
            u32::from_le_bytes([glb[8], glb[9], glb[10], glb[11]]) as usize,
            glb.len()
        );
        let (obj, _) = export_scene3d_to_obj(&scene_all, 0.0, theme).expect("obj export");
        assert!(obj.contains("o bevel_box") && obj.contains("\nf "));
        let (stl, stl_stats) = export_scene3d_to_stl(&scene_all, 0.0, theme).expect("stl export");
        assert_eq!(stl.len(), 84 + stl_stats.triangle_count * 50);
        assert_eq!(glb_stats.triangle_count, stl_stats.triangle_count);

        // 4. Viewport3D embedded inside animated motion timeline + 24-frame Pure-Rust H.264 8-bit frame_num check!
        let mut mini_3d = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("hero_gear".into()),
                geometry: Some(Primitive3D::Gear {
                    teeth: 10,
                    module: 0.12,
                    thickness: 0.3,
                    bore_radius: 0.2,
                }),
                spin_deg_per_sec: [0.0, 90.0, 0.0],
                ..Default::default()
            }],
            ..Default::default()
        };
        mini_3d.post.ssaa = 1;
        mini_3d.post.shadows = false;
        mini_3d.post.ssao = false;
        mini_3d.post.bloom_strength = 0.0;

        let motion_24f = StudioMotionSpec {
            width: Some(160),
            height: Some(96),
            fps: Some(12),
            title: Some("3D + 24f H264 Check".into()),
            scenes: vec![MotionSceneSpec {
                duration_sec: Some(2.0), // 24 frames (> 16, verifies 8-bit frame_num wrap fix!)
                entrance: EntrancePreset::None,
                layers: vec![SceneNode::Viewport3D {
                    scene_3d: Box::new(mini_3d),
                    time_sec: None,
                    fit: ImageFit::Contain,
                    style: BoxStyle {
                        id: Some("vp3d".into()),
                        x: Some(0.0),
                        y: Some(0.0),
                        width: Some(160.0),
                        height: Some(96.0),
                        ..Default::default()
                    },
                }],
                tracks: vec![MotionTrack {
                    target_id: "vp3d".into(),
                    property: MotionProperty::OrbitYaw,
                    from: 0.0,
                    to: 90.0,
                    start_sec: 0.0,
                    duration_sec: 2.0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let (mp4_24f, rcpt_24f) = render_studio_video(
            &motion_24f,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("24-frame pure-rust H264 MP4");
        assert_eq!(rcpt_24f.total_frames, 24);
        assert_eq!(&mp4_24f[4..8], b"ftyp");

        if ffmpeg_is_available() {
            let tmp = std::env::temp_dir().join(format!(
                "zenko_h264_24f_verify_{}.mp4",
                std::process::id()
            ));
            std::fs::write(&tmp, &mp4_24f).expect("write 24f mp4");
            let status = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&tmp)
                .args(["-f", "null", "-"])
                .status()
                .expect("ffmpeg verify 24f");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                status.success(),
                "24-frame Pure-Rust H.264 MP4 (8-bit frame_num + BT.709 VUI) must decode cleanly"
            );
        }
    }

    #[test]
    fn v333_tiled_pbr_pmrem_sky_physical_materials_sdf_csg_text3d_bvh_pathtrace_and_mesh_import() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. OpenType 3D Extruded Typography (`Text3D` with inner-hole glyphs like 'O', 'A', '8')
        let text_scene = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("hero_text".into()),
                geometry: Some(Primitive3D::Text3D {
                    text: "ZENKO 3D".into(),
                    depth: 0.28,
                    bevel: 0.03,
                    bold: true,
                    italic: false,
                    mono: false,
                    letter_spacing: 0.02,
                }),
                material: Material3D {
                    color: "accent".into(),
                    metallic: 0.85,
                    roughness: 0.18,
                    clearcoat: 0.8,
                    iridescence: 0.5,
                    ..Default::default()
                },
                ..Default::default()
            }],
            environment: Environment3DSpec {
                preset: EnvironmentPreset3D::Studio,
                visible_background: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (text_png, text_stats) =
            render_scene3d_to_png(&text_scene, 256, 144, 0.0, theme).expect("text3d png");
        assert!(text_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(text_stats.triangle_count >= 100, "Text3D must extrude real glyph triangles");

        // 2. Organic Inigo Quilez SDF Sculpt (`SmoothUnion` + `Mirror` + `Twist`) + Hard-Surface `BooleanCsg`
        let sdf_cat_head = SdfNode3D::SmoothUnion {
            k: 0.18,
            children: vec![
                SdfNode3D::Sphere {
                    radius: 0.65,
                    center: [0.0, 0.0, 0.0],
                },
                SdfNode3D::Mirror {
                    axis: Axis3D::X,
                    child: Box::new(SdfNode3D::Cone {
                        radius: 0.24,
                        height: 0.45,
                        center: [0.38, 0.62, 0.0],
                    }),
                },
                SdfNode3D::Ellipsoid {
                    radii: [0.22, 0.14, 0.18],
                    center: [0.0, -0.10, 0.56],
                },
            ],
        };
        let csg_and_sdf_scene = Scene3DSpec {
            objects: vec![
                Object3D {
                    id: Some("organic_sdf".into()),
                    geometry: Some(Primitive3D::SdfTree {
                        node: Box::new(sdf_cat_head),
                        resolution: Some(24),
                        bounds_min: None,
                        bounds_max: None,
                    }),
                    material: Material3D {
                        color: "#f59e0b".into(),
                        sheen: 0.85,
                        sheen_color: Some("#fff7ed".into()),
                        subsurface: 0.55,
                        bump_strength: 0.25,
                        triplanar: true,
                        ..Default::default()
                    },
                    position: [-1.1, 0.0, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("csg_bracket".into()),
                    geometry: Some(Primitive3D::BooleanCsg {
                        op: BooleanOp3D::Subtract,
                        a: Box::new(Primitive3D::Box {
                            size: [1.1, 1.1, 0.6],
                            bevel: 0.08,
                        }),
                        b: Box::new(Primitive3D::Cylinder {
                            radius_top: 0.28,
                            radius_bottom: 0.28,
                            height: 1.4,
                            segments: 20,
                            open_ended: false,
                        }),
                        a_offset: [0.0, 0.0, 0.0],
                        a_rotation_deg: [0.0, 0.0, 0.0],
                        a_scale: [1.0, 1.0, 1.0],
                        b_offset: [0.0, 0.0, 0.0],
                        b_rotation_deg: [0.0, 0.0, 0.0],
                        b_scale: [1.0, 1.0, 1.0],
                        resolution: Some(22),
                    }),
                    material: Material3D {
                        color: "#38bdf8".into(),
                        transmission: 0.78,
                        ior: 1.52,
                        thickness: 0.6,
                        attenuation_color: Some("#bae6fd".into()),
                        roughness: 0.08,
                        ..Default::default()
                    },
                    position: [1.1, 0.0, 0.0],
                    ..Default::default()
                },
            ],
            environment: Environment3DSpec {
                preset: EnvironmentPreset3D::Sunset,
                visible_background: true,
                ..Default::default()
            },
            fog: Some(Fog3DSpec {
                density: 0.03,
                start: 1.0,
                height_falloff: 0.2,
                base_height: -0.5,
                color: None,
            }),
            camera: Camera3DSpec {
                spline: Some(CameraSpline3D {
                    positions: vec![[0.0, 1.2, 4.2], [2.4, 1.4, 3.2], [-2.2, 1.1, 3.4]],
                    targets: vec![[0.0, 0.0, 0.0], [0.0, 0.1, 0.0]],
                    duration_sec: 2.0,
                    closed: false,
                }),
                ..Default::default()
            },
            ground_grid: true,
            post: PostFx3D {
                ssaa: 1,
                raytraced_shadows: true,
                shadow_samples: 2,
                raytraced_reflections: true,
                raytraced_ao: true,
                rtao_samples: 3,
                denoise: true,
                dof: Some(Dof3DSpec {
                    focus_distance: None,
                    aperture: 0.25,
                    max_blur_px: 5.0,
                }),
                ..Default::default()
            },
            ..Default::default()
        };

        let (hybrid_png, hybrid_stats) =
            render_scene3d_to_png(&csg_and_sdf_scene, 200, 128, 0.8, theme)
                .expect("hybrid BVH + SDF + CSG + DoF + Fog render");
        assert!(hybrid_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(hybrid_stats.triangle_count >= 400);

        // 3. Monte Carlo 2-bounce PathTrace + À-trous denoiser mode
        let mut pt_scene = text_scene.clone();
        pt_scene.shading = ShadingMode3D::PathTrace;
        pt_scene.post.path_trace_spp = 2;
        pt_scene.post.ssaa = 1;
        let (pt_png, _) = render_scene3d_to_png(&pt_scene, 128, 80, 0.0, theme).expect("pathtrace");
        assert!(pt_png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 4. GLB (with KHR_materials_* extensions) / OBJ / STL Export -> Pure-Rust Import Roundtrip!
        let (glb_bytes, orig_stats) =
            export_scene3d_to_glb(&csg_and_sdf_scene, 0.0, theme).expect("glb export");
        let glb_str = String::from_utf8_lossy(&glb_bytes);
        assert!(glb_str.contains("KHR_materials_transmission"));
        assert!(glb_str.contains("KHR_materials_sheen"));
        let imported_glb = import_glb_bytes(&glb_bytes).expect("glb import");
        assert_eq!(imported_glb.indices.len(), orig_stats.triangle_count);

        let (obj_txt, _) = export_scene3d_to_obj(&text_scene, 0.0, theme).expect("obj export");
        let imported_obj = import_obj_str(&obj_txt).expect("obj import");
        assert_eq!(imported_obj.indices.len(), text_stats.triangle_count);

        let (stl_bytes, _) = export_scene3d_to_stl(&text_scene, 0.0, theme).expect("stl export");
        let imported_stl = import_stl_bytes(&stl_bytes).expect("stl import");
        assert_eq!(imported_stl.indices.len(), text_stats.triangle_count);

        // 5. FABRIK 3D Inverse Kinematics convergence + Catmull-Rom 3D spline smoothness
        let mut joints = [
            Vec3D::new(0.0, 0.0, 0.0),
            Vec3D::new(0.0, 1.0, 0.0),
            Vec3D::new(0.0, 2.0, 0.0),
            Vec3D::new(0.0, 3.0, 0.0),
        ];
        let target = Vec3D::new(1.4, 1.6, 0.5);
        solve_fabrik_chain_3d(&mut joints, target, 1e-3, 16);
        assert!(
            joints[3].sub(target).length() < 0.01,
            "FABRIK end-effector must converge onto reachable target"
        );
        assert!(
            joints[0].sub(Vec3D::ZERO).length() < 1e-5,
            "FABRIK root must remain pinned"
        );
        let mid_spline = eval_catmull_rom_3d(
            &[[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
            0.5,
            false,
        );
        assert!((mid_spline.x - 1.0).abs() < 0.05 && (mid_spline.y - 1.0).abs() < 0.05);

        // 6. Multi-part, multi-material GLB import -> re-export preservation + CustomMesh primitive
        let multi_mat_scene = Scene3DSpec {
            objects: vec![
                Object3D {
                    id: Some("mantle".into()),
                    geometry: Some(Primitive3D::Sphere {
                        radius: 0.45,
                        segments: 12,
                        rings: 8,
                    }),
                    material: Material3D {
                        color: "#1b2845".into(),
                        metallic: 0.25,
                        roughness: 0.42,
                        ..Default::default()
                    },
                    position: [0.0, 0.5, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("beak".into()),
                    geometry: Some(Primitive3D::CustomMesh {
                        positions: vec![
                            [0.0, 0.0, 0.0],
                            [0.4, 0.0, 0.0],
                            [0.2, 0.3, 0.0],
                            [0.2, 0.1, 0.4],
                        ],
                        indices: vec![0, 1, 2, 0, 1, 3, 1, 2, 3, 2, 0, 3],
                        normals: None,
                        uvs: None,
                    }),
                    material: Material3D {
                        color: "#ea5829".into(),
                        metallic: 0.05,
                        roughness: 0.28,
                        clearcoat: 0.65,
                        ..Default::default()
                    },
                    position: [0.8, 0.5, 0.0],
                    ..Default::default()
                },
            ],
            ground_grid: false,
            ..Default::default()
        };
        let (src_glb, src_stats) =
            export_scene3d_to_glb(&multi_mat_scene, 0.0, theme).expect("multi-mat glb export");
        assert_eq!(src_stats.mesh_count, 2);
        let b64 = crate::render_svg::encode_base64(&src_glb);
        let reimport_scene = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("reimported".into()),
                geometry: Some(Primitive3D::ImportMesh {
                    format: Export3DFormat::Glb,
                    data_base64: Some(b64),
                    text_data: None,
                }),
                ..Default::default()
            }],
            ground_grid: false,
            ..Default::default()
        };
        let (re_glb, re_stats) =
            export_scene3d_to_glb(&reimport_scene, 0.0, theme).expect("re-export multi-mat glb");
        assert_eq!(
            re_stats.mesh_count, 2,
            "multi-part GLB import must preserve every sub-mesh instead of flattening into 1 mesh"
        );
        assert_eq!(re_stats.triangle_count, src_stats.triangle_count);
        let re_str = String::from_utf8_lossy(&re_glb);
        assert!(
            re_str.contains("KHR_materials_clearcoat"),
            "multi-material GLB roundtrip must preserve per-part physical PBR extensions"
        );
    }

    #[test]
    fn darkroom_32bit_tone_recovery_hsl_mixer_and_color_wheels() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Verify JSON serde round-trip for flattened darkroom ops
        let ops_json = json!([
            {
                "op": "tone_recovery",
                "highlights": -0.55,
                "shadows": 0.65,
                "whites": 0.1,
                "blacks": 0.15,
                "parametric_darks": 0.2
            },
            {
                "op": "hsl_mixer",
                "red": { "hue_deg": 25.0, "saturation": 0.35, "luminance": 0.1 },
                "skin_safe_vibrance": 0.25
            },
            {
                "op": "color_wheels",
                "shadows": { "hue_deg": 225.0, "saturation": 0.35, "luminance": -0.05 },
                "highlights": { "hue_deg": 48.0, "saturation": 0.25, "luminance": 0.05 },
                "blending": 0.6,
                "balance": 0.0
            }
        ]);
        let ops: Vec<PhotoOp> = serde_json::from_value(ops_json).expect("deserialize darkroom ops");
        assert_eq!(ops.len(), 3);

        // Build synthetic 32x16 test chart: left half dark shadows (28,28,28), right half bright highlights (242,242,242)
        let mut chart = RgbaImage::new_solid(32, 16, Rgba8::new(28, 28, 28, 255)).expect("chart");
        for y in 0..16usize {
            for x in 16..32usize {
                let o = (y * 32 + x) * 4;
                chart.pixels[o..o + 4].copy_from_slice(&[242, 242, 242, 255]);
            }
        }
        let lin = LinearImageF32::from_rgba8(&chart);
        let (toned_lin, rcpt) = apply_photo_pipeline_f32(lin, &ops[0..1], theme).expect("tone op");
        let toned = toned_lin.to_rgba8();
        // Shadows lifted cleanly (> 28) and highlights recovered (< 242)
        assert!(toned.pixels[0] > 42, "shadows must lift: got {}", toned.pixels[0]);
        let hi_off = (8 * 32 + 24) * 4;
        assert!(toned.pixels[hi_off] < 230, "highlights must recover: got {}", toned.pixels[hi_off]);
        assert!(rcpt.scopes_after.is_some());

        // 2. Verify selective OkLCh HSL mixer shifts RED while leaving BLUE untouched
        let mut rb = RgbaImage::new_solid(16, 8, Rgba8::new(220, 45, 40, 255)).expect("rb");
        for y in 0..8usize {
            for x in 8..16usize {
                let o = (y * 16 + x) * 4;
                rb.pixels[o..o + 4].copy_from_slice(&[35, 85, 225, 255]);
            }
        }
        let mut rb_lin = LinearImageF32::from_rgba8(&rb);
        apply_hsl_mixer_f32(
            &mut rb_lin,
            &HslColorMixerSpec {
                red: HslBandAdjust {
                    hue_deg: 45.0,
                    saturation: 0.2,
                    luminance: 0.0,
                },
                ..Default::default()
            },
        );
        let rb_out = rb_lin.to_rgba8();
        // Red pixel shifted toward warm orange/yellow (green channel increased sharply)
        assert!(rb_out.pixels[1] > 65, "red pixel green channel should rise on +45deg hue shift: got {}", rb_out.pixels[1]);
        // Blue pixel stayed essentially identical
        let b_off = (4 * 16 + 12) * 4;
        assert!(
            (i32::from(rb_out.pixels[b_off]) - 35).abs() <= 6
                && (i32::from(rb_out.pixels[b_off + 2]) - 225).abs() <= 6,
            "blue pixel must remain unaffected by red band shift: got {:?}",
            &rb_out.pixels[b_off..b_off + 3]
        );

        // 3. Verify 3-way Color Wheels + true 16-bit PNG encoding
        let (graded_lin, _) = apply_photo_pipeline_f32(rb_lin, &ops[2..3], theme).expect("wheels");
        let png16 = graded_lin.encode_png_16bit().expect("encode 16-bit png");
        assert!(png16.starts_with(b"\x89PNG\r\n\x1a\n"));
        let dec = png::Decoder::new(std::io::Cursor::new(&png16));
        let reader = dec.read_info().expect("read 16-bit png header");
        assert_eq!(reader.info().bit_depth, png::BitDepth::Sixteen);
        assert_eq!(reader.info().width, 16);
        assert_eq!(reader.info().height, 8);
    }

    #[test]
    fn darkroom_guided_clarity_dehaze_denoise_patchmatch_inpaint_and_optics() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Dark-Channel Prior Dehaze increases dynamic contrast on foggy synthetic scene
        let mut foggy = RgbaImage::new_solid(48, 32, Rgba8::new(150, 155, 165, 255)).expect("foggy");
        for y in 0..32usize {
            for x in 0..48usize {
                let o = (y * 48 + x) * 4;
                if x < 24 {
                    foggy.pixels[o..o + 4].copy_from_slice(&[130, 138, 148, 255]);
                } else {
                    foggy.pixels[o..o + 4].copy_from_slice(&[205, 210, 218, 255]);
                }
            }
        }
        let mut fog_lin = LinearImageF32::from_rgba8(&foggy);
        apply_dehaze(&mut fog_lin, 0.85, 8);
        let fog_after = fog_lin.to_rgba8();
        let left_luma = i32::from(fog_after.pixels[(16 * 48 + 8) * 4]);
        let right_luma = i32::from(fog_after.pixels[(16 * 48 + 36) * 4]);
        assert!(
            (right_luma - left_luma) > (205 - 130) + 12,
            "dehaze must expand hazy contrast: left={left_luma}, right={right_luma}"
        );

        // 2. Oklab À-trous 2D Denoise reduces flat noise variance while keeping sharp step edge
        let mut noisy = RgbaImage::new_solid(40, 24, Rgba8::new(128, 128, 128, 255)).expect("noisy");
        let mut rng = StudioRng::new(77);
        for y in 0..24usize {
            for x in 0..40usize {
                let base = if x < 20 { 90i32 } else { 200i32 };
                let jitter = ((rng.next_f32() - 0.5) * 44.0) as i32;
                let v = (base + jitter).clamp(0, 255) as u8;
                let o = (y * 40 + x) * 4;
                noisy.pixels[o..o + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let calc_left_var = |im: &RgbaImage| -> f32 {
            let mut vals = Vec::new();
            for y in 3..21usize {
                for x in 3..16usize {
                    vals.push(f32::from(im.pixels[(y * 40 + x) * 4]));
                }
            }
            let mean = vals.iter().sum::<f32>() / vals.len() as f32;
            vals.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / vals.len() as f32
        };
        let var_before = calc_left_var(&noisy);
        let mut den_lin = LinearImageF32::from_rgba8(&noisy);
        apply_denoise_2d(&mut den_lin, 0.85, 0.8, 0.3);
        let den_after = den_lin.to_rgba8();
        let var_after = calc_left_var(&den_after);
        assert!(
            var_after < var_before * 0.5,
            "denoise must sharply cut noise variance: before={var_before:.1}, after={var_after:.1}"
        );
        // Step edge remains crisp across x=18..22
        let e_left = den_after.pixels[(12 * 40 + 17) * 4];
        let e_right = den_after.pixels[(12 * 40 + 23) * 4];
        assert!(e_right > e_left + 75, "denoise must preserve strong edge: {e_left} vs {e_right}");

        // 3. PatchMatch + Poisson Membrane Inpainting removes bright magenta blemish cleanly
        let mut grad = RgbaImage::new_solid(40, 40, Rgba8::new(100, 140, 180, 255)).expect("grad");
        for y in 0..40usize {
            for x in 0..40usize {
                let o = (y * 40 + x) * 4;
                let r = (70 + x * 2).min(255) as u8;
                let g = (110 + y * 2).min(255) as u8;
                grad.pixels[o..o + 4].copy_from_slice(&[r, g, 175, 255]);
            }
        }
        // Stamp bright magenta blemish in center (20,20) radius 4
        for y in 16..=24usize {
            for x in 16..=24usize {
                let o = (y * 40 + x) * 4;
                grad.pixels[o..o + 4].copy_from_slice(&[255, 0, 255, 255]);
            }
        }
        let mut inp_lin = LinearImageF32::from_rgba8(&grad);
        apply_inpaint_regions(
            &mut inp_lin,
            &[InpaintRegion::Circle {
                cx: 20.0,
                cy: 20.0,
                radius: 5.5,
            }],
            InpaintMode::PatchMatchFill,
            2,
            32,
            42,
        );
        let inp_out = inp_lin.to_rgba8();
        let center_o = (20 * 40 + 20) * 4;
        // True clean center is approx (110, 150, 175); magenta spike (255, 0, 255) must be gone!
        assert!(
            inp_out.pixels[center_o] < 170 && inp_out.pixels[center_o + 1] > 100,
            "inpainting must remove magenta blemish: got {:?}",
            &inp_out.pixels[center_o..center_o + 3]
        );

        // 4. Full optics & finish pipeline: Clarity, Lanczos3 Resize, Straighten, LensCorrect, SmartSharpen, ProVignette, CrystalGrain
        let optics_ops: Vec<PhotoOp> = serde_json::from_value(json!([
            { "op": "clarity_dehaze", "clarity": 0.4, "texture": 0.3, "dehaze": 0.15, "radius": 6 },
            { "op": "lens_correct", "distortion_k1": -0.08, "ca_red": 0.004, "vertical_tilt": 0.05, "auto_crop": true },
            { "op": "straighten", "angle_deg": 8.0, "auto_crop": true },
            { "op": "resize_lanczos", "width": 32, "height": 32 },
            { "op": "smart_sharpen", "amount": 0.9, "radius": 1.0, "detail": 0.5, "masking": 0.2 },
            { "op": "pro_vignette", "strength": 0.4, "midpoint": 0.5, "feather": 0.6, "highlight_priority": true },
            { "op": "crystal_grain", "amount": 0.08, "size": 1.2, "roughness": 0.5, "seed": 99 }
        ]))
        .expect("deserialize optics ops");
        let (final_lin, rcpt) =
            apply_photo_pipeline_f32(inp_lin, &optics_ops, theme).expect("optics pipeline");
        assert_eq!(final_lin.width, 32);
        assert_eq!(final_lin.height, 32);
        assert_eq!(rcpt.ops_applied, 7);
        let final_u8 = final_lin.to_rgba8();
        // Auto-cropped straighten must leave corner opaque (alpha == 255)
        assert_eq!(final_u8.pixels[3], 255);
    }

    #[test]
    fn darkroom_local_mask_hdr_fusion_scopes_exif_and_photo_project() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Composable Local Mask (LinearGradient) modifies left half while preserving right half
        let base = RgbaImage::new_solid(40, 20, Rgba8::new(110, 110, 110, 255)).expect("base");
        let masked_op: PhotoOp = serde_json::from_value(json!({
            "op": "masked_adjust",
            "mask": {
                "layers": [
                    { "kind": "linear_gradient", "x0": 0.0, "y0": 0.5, "x1": 0.55, "y1": 0.5 }
                ]
            },
            "ops": [
                { "op": "tone_recovery", "shadows": 0.9, "highlights": 0.6 }
            ]
        }))
        .expect("deserialize masked_adjust");
        let (masked_lin, _) =
            apply_photo_pipeline_f32(LinearImageF32::from_rgba8(&base), &[masked_op], theme)
                .expect("masked_adjust");
        let masked_u8 = masked_lin.to_rgba8();
        let left_v = masked_u8.pixels[(10 * 40 + 2) * 4];
        let right_v = masked_u8.pixels[(10 * 40 + 37) * 4];
        assert!(left_v >= 140, "masked left side must brighten: got {left_v}");
        assert!(
            (i32::from(right_v) - 110).abs() <= 2,
            "unmasked right side must stay untouched: got {right_v}"
        );

        // 2. Mertens Multi-Exposure HDR Fusion merges under-exposed + over-exposed brackets
        let mut dark_b = RgbaImage::new_solid(32, 16, Rgba8::new(18, 18, 18, 255)).expect("dark");
        let mut bright_b = RgbaImage::new_solid(32, 16, Rgba8::new(245, 245, 245, 255)).expect("bright");
        for y in 0..16usize {
            for x in 16..32usize {
                let o = (y * 32 + x) * 4;
                // Right half is properly exposed in dark bracket, blown in bright bracket
                dark_b.pixels[o..o + 4].copy_from_slice(&[135, 130, 125, 255]);
            }
            for x in 0..16usize {
                let o = (y * 32 + x) * 4;
                // Left half is properly exposed in bright bracket, crushed in dark bracket
                bright_b.pixels[o..o + 4].copy_from_slice(&[125, 135, 145, 255]);
            }
        }
        let fused_lin = fuse_exposure_bracket_mertens(&[
            LinearImageF32::from_rgba8(&dark_b),
            LinearImageF32::from_rgba8(&bright_b),
        ])
        .expect("mertens hdr fuse");
        let fused = fused_lin.to_rgba8();
        let f_left = fused.pixels[(8 * 32 + 4) * 4];
        let f_right = fused.pixels[(8 * 32 + 26) * 4];
        assert!(
            (70..=190).contains(&f_left) && (70..=190).contains(&f_right),
            "Mertens HDR fusion must preserve well-exposed regions from both brackets: left={f_left}, right={f_right}"
        );

        // 3. Professional Photo Scopes (stats + 3-panel 60/30/10 RGB Parade / Waveform / Vectorscope PNG)
        let scopes = compute_photo_scopes(&fused_lin);
        assert_eq!(scopes.width, 32);
        assert_eq!(scopes.height, 16);
        let scopes_img = render_scopes_rgba(&fused_lin, 720, 240, theme);
        let scopes_png = scopes_img.encode_png().expect("scopes png");
        assert!(scopes_png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 4. Pure-Rust EXIF APP1 Orientation tag parser (`0x0112` = 6 -> 90deg CW swap dims)
        let mut fake_jpg = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x22];
        fake_jpg.extend_from_slice(b"Exif\0\0");
        fake_jpg.extend_from_slice(b"II"); // little-endian TIFF
        fake_jpg.extend_from_slice(&42u16.to_le_bytes());
        fake_jpg.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        fake_jpg.extend_from_slice(&1u16.to_le_bytes()); // 1 entry
        fake_jpg.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        fake_jpg.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        fake_jpg.extend_from_slice(&1u32.to_le_bytes()); // count
        fake_jpg.extend_from_slice(&6u16.to_le_bytes()); // 90 deg CW
        fake_jpg.extend_from_slice(&0u16.to_le_bytes());
        fake_jpg.extend_from_slice(&0u32.to_le_bytes());
        fake_jpg.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(parse_jpeg_exif_orientation(&fake_jpg), 6);
        let rect = RgbaImage::new_solid(20, 10, Rgba8::new(234, 88, 41, 255)).expect("rect");
        let rotated = apply_exif_orientation(rect, 6);
        assert_eq!((rotated.width, rotated.height), (10, 20));

        // 5. Non-destructive `StudioProjectPayload::Photo` CRUD + Undo/Redo round-trip
        let mut proj = StudioProjectFile::new_photo(
            "sunset-raw",
            StudioPhotoSpec {
                source_path: "hub:zstudio/sunset.jpg".into(),
                title: Some("Sunset Darkroom".into()),
                theme: None,
                bit_depth_16: true,
                ops: Vec::new(),
                document: None,
            },
        );
        let rcpt1 = apply_project_patches(
            &mut proj,
            &[
                ProjectPatchOp::AddPhotoOp {
                    index: None,
                    photo_op: PhotoOp::ToneRecovery {
                        spec: ToneRecoverySpec {
                            highlights: -0.4,
                            shadows: 0.5,
                            ..Default::default()
                        },
                    },
                },
                ProjectPatchOp::AddPhotoOp {
                    index: None,
                    photo_op: PhotoOp::Denoise {
                        luma: 0.3,
                        chroma: 0.5,
                        detail: 0.5,
                    },
                },
            ],
        )
        .expect("add photo ops");
        assert_eq!(rcpt1.kind, "photo");
        assert_eq!(inspect_project(&proj).photo_op_count, Some(2));

        apply_project_patches(
            &mut proj,
            &[ProjectPatchOp::RemovePhotoOp { index: 0 }],
        )
        .expect("remove photo op");
        assert_eq!(inspect_project(&proj).photo_op_count, Some(1));

        proj.undo(1).expect("undo photo patch");
        assert_eq!(inspect_project(&proj).photo_op_count, Some(2));
        proj.redo(1).expect("redo photo patch");
        assert_eq!(inspect_project(&proj).photo_op_count, Some(1));

        let serialized = serde_json::to_string(&proj).expect("serialize photo project");
        let reloaded: StudioProjectFile =
            serde_json::from_str(&serialized).expect("deserialize photo project");
        assert_eq!(inspect_project(&reloaded).kind, "photo");
        assert_eq!(
            inspect_project(&reloaded).source_path.as_deref(),
            Some("hub:zstudio/sunset.jpg")
        );
    }

    #[test]
    fn vector_phase2_schneider_refit_booleans_expand_stroke_and_variable_width() {
        use vello_cpu::kurbo::{Circle, PathEl, Shape};

        // 1. Schneider cubic Bézier refitting turns circular point loop into compact CurveTo cubics
        let pts: Vec<[f64; 2]> = (0..64)
            .map(|i| {
                let a = (i as f64) * std::f64::consts::TAU / 64.0;
                [100.0 + a.cos() * 50.0, 100.0 + a.sin() * 50.0]
            })
            .collect();
        let fitted = fit_cubic_bezier_chain(&pts, true, 0.5, 45.0);
        let cubics = fitted
            .elements()
            .iter()
            .filter(|el| matches!(el, PathEl::CurveTo(..)))
            .count();
        assert!(cubics >= 4 && cubics <= 24, "expected compact smooth cubics, got {cubics}");

        // 2. Curve-preserving boolean union of 2 overlapping circles preserves smooth CurveTo splines
        let c1 = Circle::new((60.0, 60.0), 40.0).to_path(0.15);
        let c2 = Circle::new((95.0, 60.0), 40.0).to_path(0.15);
        let united = boolean_bez_paths_smooth(&c1, &c2, PathBooleanOp::Unite, 0.6);
        assert!(
            united
                .elements()
                .iter()
                .any(|el| matches!(el, PathEl::CurveTo(..))),
            "curve-preserving boolean must emit smooth cubic CurveTo elements"
        );
        let bb = united.bounding_box();
        assert!(bb.width() > 110.0 && bb.height() > 75.0);

        // 3. Expand Stroke (`kurbo::stroke`) converts open curve into compact closed outline curves
        let open_curve = parse_svg_path_d("M 20 80 C 60 10 140 10 180 80");
        let expanded =
            expand_stroke_to_path(&open_curve, 12.0, StrokeCap::Round, StrokeJoin::Round, 4.0, &[]);
        assert!(
            expanded.elements().len() >= 5
                && expanded
                    .elements()
                    .iter()
                    .any(|el| matches!(el, PathEl::ClosePath)),
            "expanded stroke must emit a closed filled outline: got {} elements",
            expanded.elements().len()
        );
        assert!(expanded.bounding_box().height() > 16.0);

        // 4. Variable-Width Stroke Profile (Width Tool) creates tapered calligraphic filled outline
        let tapered = expand_variable_width_stroke(
            &open_curve,
            &[
                WidthProfileStop {
                    t: 0.0,
                    width: Some(2.0),
                    left: None,
                    right: None,
                },
                WidthProfileStop {
                    t: 0.5,
                    width: Some(22.0),
                    left: None,
                    right: None,
                },
                WidthProfileStop {
                    t: 1.0,
                    width: Some(2.0),
                    left: None,
                    right: None,
                },
            ],
            StrokeCap::Round,
        );
        assert!(
            tapered
                .elements()
                .iter()
                .any(|el| matches!(el, PathEl::CurveTo(..))),
            "variable-width stroke outline should be smoothly cubic-fitted"
        );
        assert!(tapered.bounding_box().width() > 150.0);
    }

    #[test]
    fn vector_phase2_primitives_warps_blends_paints_blend_modes_filters_and_pdf() {
        let canvas_json = json!({
            "width": 640,
            "height": 420,
            "title": "VectorCraft Showcase",
            "layers": [
                {
                    "kind": "mesh_gradient",
                    "x": 16, "y": 16, "width": 240, "height": 140, "radius": 14,
                    "rows": 2, "cols": 2,
                    "colors": ["#0a0a0b", "#ea5829", "#141417", "#f5f5f6"],
                    "subdivisions": 6
                },
                {
                    "kind": "star",
                    "cx": 360, "cy": 90, "points": 5, "outer_r": 54, "inner_r": 24, "corner_radius": 5,
                    "fill": { "kind": "conic", "cx": 0.5, "cy": 0.5, "start_angle_deg": 0, "stops": [
                        { "offset": 0.0, "color": "#ea5829" },
                        { "offset": 0.5, "color": "#f5f5f6" },
                        { "offset": 1.0, "color": "#ea5829" }
                    ]},
                    "filter": { "kind": "drop_shadow", "dx": 3, "dy": 5, "std_dev": 4, "color": "#00000099" }
                },
                {
                    "kind": "polygon",
                    "cx": 520, "cy": 90, "sides": 6, "radius": 48, "corner_radius": 6,
                    "fill": { "kind": "pattern", "pattern_kind": "crosshatch", "color": "#ea5829", "background": "#141417", "spacing": 12, "stroke_width": 1.5 },
                    "stroke_paint": { "kind": "linear", "angle_deg": 45, "stops": [
                        { "offset": 0.0, "color": "#ea5829" },
                        { "offset": 1.0, "color": "#f5f5f6" }
                    ]},
                    "stroke_width": 3.0,
                    "stroke_cap": "round",
                    "stroke_join": "round"
                },
                {
                    "kind": "arc",
                    "cx": 80, "cy": 250, "outer_r": 46, "inner_r": 24, "start_angle_deg": 0, "end_angle_deg": 250,
                    "fill": "#ea5829",
                    "blend_mode": "screen"
                },
                {
                    "kind": "spiral",
                    "cx": 210, "cy": 250, "turns": 2.5, "inner_r": 4, "outer_r": 44,
                    "stroke": "#f5f5f6", "stroke_width": 2.5
                },
                {
                    "kind": "arrow",
                    "x1": 280, "y1": 250, "x2": 395, "y2": 250, "shaft_width": 10, "head_length": 22, "head_width": 28,
                    "fill": "#ea5829", "blend_mode": "multiply"
                },
                {
                    "kind": "variable_stroke",
                    "d": "M 420 220 C 460 190 540 280 600 220",
                    "widths": [
                        { "t": 0.0, "width": 2.0 },
                        { "t": 0.5, "width": 16.0 },
                        { "t": 1.0, "width": 2.0 }
                    ],
                    "fill": "#f5f5f6"
                },
                {
                    "kind": "envelope_warp",
                    "d": "M 30 330 L 210 330 L 210 385 L 30 385 Z",
                    "warp": { "kind": "arch", "bend": 0.45 },
                    "fill": "#ea5829"
                },
                {
                    "kind": "shape_blend",
                    "from_d": "M 250 330 L 290 330 L 290 370 L 250 370 Z",
                    "to_d": "M 380 330 L 420 350 L 380 375 Z",
                    "steps": 5,
                    "from_color": "#ea5829",
                    "to_color": "#f5f5f6"
                },
                {
                    "kind": "halftone",
                    "x": 460, "y": 310, "width": 150, "height": 85,
                    "cell_px": 10, "angle_deg": 30, "shape": "diamond", "color": "#ea5829"
                }
            ]
        });
        let spec: StudioCanvasSpec = serde_json::from_value(canvas_json).expect("vector canvas spec");

        let (png, _) = render_studio_scene(&spec, StudioImageFormat::Png).expect("vector png");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        let (svg_bytes, _) = render_studio_scene(&spec, StudioImageFormat::Svg).expect("vector svg");
        let svg = String::from_utf8(svg_bytes).expect("utf8 svg");
        assert!(svg.contains("<pattern "), "SVG must emit <pattern> defs");
        assert!(svg.contains("mix-blend-mode:multiply"), "SVG must emit blend modes");
        assert!(svg.contains("<feDropShadow"), "SVG must emit filter primitives");

        let (pdf, _) = render_studio_scene(&spec, StudioImageFormat::Pdf).expect("vector pdf");
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn vector_phase2_svg_dom_importer_and_svgo_optimizer() {
        let rich_svg = r##"<!-- Inkscape export comment -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 200 120">
  <metadata><rdf>editor bloat</rdf></metadata>
  <style>.badge { fill: crimson; stroke: #ffffff; stroke-width: 2.00; }</style>
  <defs>
    <linearGradient id="g1" x1="0%" y1="0%" x2="100%" y2="0%">
      <stop offset="0%" stop-color="#ea5829"/>
      <stop offset="100%" stop-color="rgb(245, 245, 246)"/>
    </linearGradient>
    <clipPath id="cp1"><rect x="5" y="5" width="190" height="110" rx="8"/></clipPath>
    <mask id="m1"><circle cx="100" cy="60" r="55" fill="#ffffff"/></mask>
    <filter id="f1"><feGaussianBlur stdDeviation="2.0"/></filter>
    <symbol id="sym"><path d="M 10.00 60.00 C 40.00 10.00 90.00 10.00 120.00 60.00 Z" fill="url(#g1)"/></symbol>
  </defs>
  <g clip-path="url(#cp1)" transform="translate(10, 5)">
    <use href="#sym" x="12" y="8"/>
    <g mask="url(#m1)" style="mix-blend-mode:screen" filter="url(#f1)">
      <circle cx="140.00" cy="55.00" r="26.00" class="badge" opacity="1.00"/>
    </g>
    <text x="16" y="105" font-size="14" fill="hsl(15, 82%, 54%)">Zenko Vector</text>
  </g>
  <g></g>
</svg>"##;

        // 1. Verify full-spec SVG DOM importer preserves true CurveTo Béziers + defs + masks + filters
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let mut cmds = Vec::new();
        let meta = compile_svg_dom_to_commands(rich_svg, 0.0, 0.0, 400.0, 240.0, 1.0, theme, &mut cmds);
        assert_eq!(meta.gradient_count, 1);
        assert_eq!(meta.clip_count, 1);
        assert_eq!(meta.mask_count, 1);
        assert_eq!(meta.filter_count, 1);
        let has_cubic = cmds.iter().any(|c| match c {
            DrawCmd::StyledPath { path, .. } | DrawCmd::Path { path, .. } => path
                .elements()
                .iter()
                .any(|el| matches!(el, vello_cpu::kurbo::PathEl::CurveTo(..))),
            _ => false,
        });
        assert!(has_cubic, "SVG DOM importer must preserve true cubic Bezier CurveTo elements");

        // Render via SceneNode::SvgEmbed to verify full raster + SVG round-trip
        let embed_scene = StudioCanvasSpec {
            width: Some(320),
            height: Some(200),
            layers: vec![SceneNode::SvgEmbed {
                svg: rich_svg.to_string(),
                style: BoxStyle {
                    x: Some(10.0),
                    y: Some(10.0),
                    width: Some(300.0),
                    height: Some(180.0),
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        let (png, _) = render_studio_scene(&embed_scene, StudioImageFormat::Png).expect("embed png");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. Verify SVGO-class optimizer shrinks markup, strips metadata/comments & minifies hex
        let report = optimize_svg(rich_svg, &SvgOptimizeOptions::default());
        assert!(report.optimized_bytes < report.original_bytes);
        assert_eq!(report.comments_stripped, 1);
        assert!(report.paths_compacted >= 1);
        assert!(!report.svg.contains("<metadata>"));
        assert!(!report.svg.contains("xmlns:inkscape"));
        assert!(!report.svg.contains("<g></g>"));
        assert!(report.svg.contains("fill=\"#fff\""), "expected #ffffff -> #fff minification");
    }

    #[test]
    fn vector_phase2_bitmap_image_trace_and_text_to_outlines() {
        // 1. Synthesize clean 64x64 3-color logo bitmap + 1px noise speckle
        let mut logo = RgbaImage::new_solid(64, 64, Rgba8::new(10, 10, 11, 255)).expect("logo");
        for y in 0..64usize {
            for x in 0..64usize {
                let dx = x as f32 - 32.0;
                let dy = y as f32 - 32.0;
                let o = (y * 64 + x) * 4;
                if dx.abs() + dy.abs() <= 11.0 {
                    logo.pixels[o..o + 4].copy_from_slice(&[245, 245, 246, 255]);
                } else if dx * dx + dy * dy <= 23.0 * 23.0 {
                    logo.pixels[o..o + 4].copy_from_slice(&[234, 88, 41, 255]);
                }
            }
        }
        // Inject 1px noise speckle that speckle suppression should absorb
        let sp = (4 * 64 + 4) * 4;
        logo.pixels[sp..sp + 4].copy_from_slice(&[234, 88, 41, 255]);

        let traced = trace_image_to_svg(
            &logo,
            &ImageTraceOptions {
                colors: 3,
                speckle_area: 6,
                ..Default::default()
            },
        )
        .expect("color trace");
        assert!(traced.svg.starts_with("<svg "));
        assert!(traced.layers.len() >= 2 && traced.layers.len() <= 3);
        assert!(traced.cubic_segments >= 4, "traced circle must produce smooth cubic curves");

        // Verify monochrome Otsu trace too
        let mono = trace_image_to_svg(
            &logo,
            &ImageTraceOptions {
                monochrome: true,
                speckle_area: 6,
                ..Default::default()
            },
        )
        .expect("mono trace");
        assert_eq!(mono.layers.len(), 1);
        assert!(mono.total_paths >= 1);

        // 2. Verify OpenType Text-to-Outlines (`text_to_bez_path` + `SceneNode::TextOutline` + Warp)
        let (outline_bp, adv) = text_to_bez_path(
            "ZENKO",
            &TextOutlineOptions {
                size_px: 56.0,
                style: text_shape::StudioFontStyle::Bold,
                origin_x: 20.0,
                baseline_y: 80.0,
                letter_spacing_px: 2.0,
                custom_font_bytes: None,
            },
        )
        .expect("text outline");
        assert!(adv > 80.0);
        assert!(
            outline_bp.elements().len() > 20,
            "outlined glyphs must emit real vector path commands"
        );

        let outline_scene = StudioCanvasSpec {
            width: Some(420),
            height: Some(140),
            layers: vec![SceneNode::TextOutline {
                text: "ZENKO".into(),
                size: Some(54.0),
                bold: true,
                italic: false,
                mono: false,
                letter_spacing: Some(2.0),
                font_base64: None,
                expand_stroke_px: None,
                warp: Some(EnvelopeWarpSpec::Wave {
                    amplitude: 0.25,
                    cycles: 1.0,
                }),
                style: BoxStyle {
                    x: Some(36.0),
                    y: Some(28.0),
                    fill: Some(PaintSpec::Color("#ea5829".into())),
                    stroke: Some("#f5f5f6".into()),
                    stroke_width: Some(1.5),
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        let (svg_bytes, _) =
            render_studio_scene(&outline_scene, StudioImageFormat::Svg).expect("outline svg");
        let svg_str = String::from_utf8(svg_bytes).expect("utf8 outline svg");
        assert!(svg_str.contains("<path d="), "TextOutline SVG must emit pure <path> outlines");
        assert!(!svg_str.contains("<text "), "TextOutline SVG must have zero <text> font dependency");
        let (png_bytes, _) =
            render_studio_scene(&outline_scene, StudioImageFormat::Png).expect("outline png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn phase1_linear_cinema_vfx_ultra_key_logo_cutout_and_color_match() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. GlowHalation + ChromaticAberration + DigitalGlitch + TurbulentDisplace + Directional/Radial Blur
        let mut base = LinearImageF32::new_zeroed(64, 64).expect("base img");
        for y in 22..42usize {
            for x in 22..42usize {
                base.pixels[y * 64 + x] = [1.0, 0.9, 0.7, 1.0];
            }
        }
        let glowed = apply_cinema_fx_op_linear(
            base.clone(),
            &CinemaFxOp::GlowHalation {
                threshold: 0.5,
                radius: 8.0,
                intensity: 0.9,
                halation_strength: 0.5,
                halation_tint: None,
            },
            theme,
            0.0,
        )
        .expect("glow_halation");
        // Pixels just outside the bright square should receive warm bloom + halation scatter
        let halo_px = glowed.pixels[20 * 64 + 32];
        assert!(halo_px[0] > 0.05, "expected linear bloom/halation outside bright core, got {halo_px:?}");
        assert!(halo_px[0] > halo_px[2], "halation should warm red above blue, got {halo_px:?}");

        let fx_stack = vec![
            CinemaFxOp::ChromaticAberration {
                amount_px: 3.0,
                angle_deg: 0.0,
                radial: true,
            },
            CinemaFxOp::DigitalGlitch {
                amount: 0.5,
                block_size: 8,
                rgb_split_px: 4.0,
                scanline_jitter: 0.4,
                seed: 7,
            },
            CinemaFxOp::TurbulentDisplace {
                amount_px: 6.0,
                scale: 16.0,
                evolution: 0.25,
                octaves: 3,
                seed: 9,
            },
            CinemaFxOp::DirectionalBlur {
                length_px: 28.0,
                angle_deg: 30.0,
                samples: 9,
            },
            CinemaFxOp::RadialZoomBlur {
                cx: 0.5,
                cy: 0.5,
                strength: 0.15,
                spin_deg: 5.0,
                samples: 7,
            },
        ];
        let fx_out = apply_cinema_fx_stack_linear(base.clone(), &fx_stack, theme, 0.5)
            .expect("cinema fx stack");
        assert_eq!(fx_out.pixels.len(), 64 * 64);

        // 2. UltraKey: green backdrop keys transparent while vermilion foreground stays opaque
        let mut greenscreen = LinearImageF32::new_zeroed(32, 32).expect("gs");
        for y in 0..32usize {
            for x in 0..32usize {
                greenscreen.pixels[y * 32 + x] = if (10..22).contains(&x) && (10..22).contains(&y) {
                    [0.82, 0.10, 0.04, 1.0]
                } else {
                    [0.0, 0.45, 0.05, 1.0]
                };
            }
        }
        let keyed = apply_cinema_fx_op_linear(
            greenscreen,
            &CinemaFxOp::UltraKey {
                color: "#00b140".into(),
                tolerance: 0.28,
                softness: 0.12,
                choke_px: 0.0,
                despill: 0.8,
                bg_luma_preserve: true,
            },
            theme,
            0.0,
        )
        .expect("ultra key");
        assert!(keyed.pixels[2 * 32 + 2][3] < 0.05, "green backdrop must become transparent");
        assert!(keyed.pixels[16 * 32 + 16][3] > 0.9, "subject foreground must remain opaque");

        // 3. LogoCutout: white bg -> transparent while orange mark preserves clean alpha & RGB
        let mut logo_on_white = LinearImageF32::new_zeroed(32, 32).expect("logo");
        for y in 0..32usize {
            for x in 0..32usize {
                logo_on_white.pixels[y * 32 + x] = if (10..22).contains(&x) && (10..22).contains(&y) {
                    [0.85, 0.12, 0.03, 1.0]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                };
            }
        }
        let cut = apply_cinema_fx_op_linear(
            logo_on_white,
            &CinemaFxOp::LogoCutout {
                bg_color: "#ffffff".into(),
                tolerance: 0.04,
                softness: 0.08,
            },
            theme,
            0.0,
        )
        .expect("logo cutout");
        assert!(cut.pixels[1 * 32 + 1][3] < 0.02, "white background must cut to 0 alpha");
        assert!(cut.pixels[16 * 32 + 16][3] > 0.95, "colored logo core must stay opaque");

        // 4. Oklab Levenberg-Marquardt AutoColorMatch
        let mut cool_shot = LinearImageF32::new_zeroed(32, 32).expect("cool");
        let mut warm_ref = LinearImageF32::new_zeroed(32, 32).expect("warm");
        for i in 0..(32 * 32) {
            let ramp = (i as f32) / 1024.0;
            cool_shot.pixels[i] = [0.10 + ramp * 0.35, 0.14 + ramp * 0.40, 0.24 + ramp * 0.55, 1.0];
            warm_ref.pixels[i] = [0.24 + ramp * 0.55, 0.15 + ramp * 0.40, 0.08 + ramp * 0.25, 1.0];
        }
        let ref_stats = extract_color_match_stats(&warm_ref);
        let before_stats = extract_color_match_stats(&cool_shot);
        solve_and_apply_color_match(&mut cool_shot, &ref_stats, 1.0, true);
        let after_stats = extract_color_match_stats(&cool_shot);
        let dist_before = (before_stats.mid_lab[1] - ref_stats.mid_lab[1])
            .hypot(before_stats.mid_lab[2] - ref_stats.mid_lab[2]);
        let dist_after = (after_stats.mid_lab[1] - ref_stats.mid_lab[1])
            .hypot(after_stats.mid_lab[2] - ref_stats.mid_lab[2]);
        assert!(
            dist_after < dist_before * 0.4,
            "AutoColorMatch must converge Oklab midtone chroma toward reference ({dist_before} -> {dist_after})"
        );
    }

    #[test]
    fn phase1_adjustment_layer_track_matte_perspective_and_shape_ops() {
        // 1. EffectCraft procedural shape operators
        let square = parse_svg_path_d("M 20 20 L 120 20 L 120 120 L 20 120 Z");
        let trimmed = apply_shape_operators(
            &square,
            &[ShapeOperator::TrimPaths {
                start: 0.0,
                end: 0.5,
                offset_deg: 270.0,
                individual: false,
            }],
            0.0,
        );
        assert!(!trimmed.elements().is_empty());

        let stacked = apply_shape_operators(
            &square,
            &[
                ShapeOperator::RoundCorners { radius: 14.0 },
                ShapeOperator::PuckerBloat { amount_pct: 20.0 },
                ShapeOperator::Twist {
                    angle_deg: 60.0,
                    center_x: None,
                    center_y: None,
                },
                ShapeOperator::ZigZag {
                    size: 5.0,
                    ridges_per_seg: 2,
                    smooth: true,
                },
                ShapeOperator::WigglePaths {
                    size: 4.0,
                    detail: 3.0,
                    wiggles_per_sec: 1.5,
                    correlation: 0.5,
                    phase: 0.0,
                    seed: 42,
                },
                ShapeOperator::PathRepeater {
                    copies: 3,
                    offset_x: 12.0,
                    offset_y: 0.0,
                    rotation_deg: 15.0,
                    scale: 0.9,
                    anchor_x: None,
                    anchor_y: None,
                },
            ],
            0.5,
        );
        assert!(stacked.elements().len() > square.elements().len() * 3);

        // 2. Scene combining AdjustmentLayer, TrackMatteGroup (Alpha & Luma), and PerspectiveCard
        let scene = StudioCanvasSpec {
            width: Some(320),
            height: Some(200),
            background: Some(BackgroundSpec::Solid {
                color: "#0a0a0b".into(),
            }),
            layers: vec![
                SceneNode::TrackMatteGroup {
                    matte: Box::new(SceneNode::Circle {
                        cx: 80.0,
                        cy: 100.0,
                        r: 50.0,
                        style: BoxStyle {
                            fill: Some(PaintSpec::Color("#ffffff".into())),
                            ..Default::default()
                        },
                    }),
                    matte_kind: TrackMatteKind::Alpha,
                    style: BoxStyle::default(),
                    children: vec![SceneNode::Rect {
                        dash: Vec::new(),
                        style: BoxStyle {
                            x: Some(20.0),
                            y: Some(40.0),
                            width: Some(120.0),
                            height: Some(120.0),
                            fill: Some(PaintSpec::Color("#ea5829".into())),
                            ..Default::default()
                        },
                    }],
                },
                SceneNode::PerspectiveCard {
                    perspective: Perspective25DSpec {
                        rotate_x_deg: 12.0,
                        rotate_y_deg: -28.0,
                        rotate_z_deg: 0.0,
                        fov_deg: 42.0,
                        translate_z_px: 0.0,
                        lighting_sheen: 0.45,
                    },
                    style: BoxStyle {
                        x: Some(170.0),
                        y: Some(40.0),
                        width: Some(120.0),
                        height: Some(120.0),
                        radius: Some(14.0),
                        fill: Some(PaintSpec::Color("#141417".into())),
                        stroke: Some("#ea5829".into()),
                        stroke_width: Some(2.0),
                        ..Default::default()
                    },
                    children: vec![SceneNode::Badge {
                        text: "2.5D".into(),
                        accent: true,
                        size: Some(16.0),
                        style: BoxStyle {
                            x: Some(196.0),
                            y: Some(84.0),
                            ..Default::default()
                        },
                    }],
                },
                SceneNode::AdjustmentLayer {
                    ops: vec![CinemaFxOp::GlowHalation {
                        threshold: 0.4,
                        radius: 8.0,
                        intensity: 0.5,
                        halation_strength: 0.25,
                        halation_tint: None,
                    }],
                    mask_path: None,
                    reveal: None,
                    progress: None,
                    time_sec: Some(0.0),
                    style: BoxStyle {
                        opacity: Some(0.85),
                        ..Default::default()
                    },
                },
            ],
            ..Default::default()
        };

        let resolved = resolve_scene(&scene).expect("resolve compositor scene");
        let pm = render_scene_to_pixmap(&resolved).expect("render compositor scene");
        let rgba = pm.data_as_u8_slice();
        // Inside the alpha circle matte at (80, 100): must contain vermilion orange
        let inside = (100 * 320 + 80) * 4;
        assert!(rgba[inside] > 150, "inside track matte must be vermilion");
        // Corner of rect outside the circle matte at (24, 44): must be dark canvas bg, not vermilion
        let outside = (44 * 320 + 24) * 4;
        assert!(rgba[outside] < 50, "outside track matte must be masked away");
    }

    #[test]
    fn phase1_spatial_roving_text_animator_responsive_echo_and_lottie() {
        // 1. Gauss-Legendre arc-length spatial path & roving retiming
        let mut keys = vec![
            SpatialKeyframe {
                at: 0.0,
                x: 0.0,
                y: 0.0,
                in_tangent: None,
                out_tangent: Some([120.0, 0.0]),
                roving: false,
                easing: None,
            },
            SpatialKeyframe {
                at: 0.2,
                x: 150.0,
                y: 100.0,
                in_tangent: None,
                out_tangent: None,
                roving: true,
                easing: None,
            },
            SpatialKeyframe {
                at: 1.0,
                x: 300.0,
                y: 0.0,
                in_tangent: Some([-120.0, 0.0]),
                out_tangent: None,
                roving: false,
                easing: None,
            },
        ];
        retime_roving_spatial(&mut keys);
        assert!(
            (keys[1].at - 0.5).abs() < 0.05,
            "symmetric roving waypoint must retime near 0.5, got {}",
            keys[1].at
        );
        let sp = SpatialMotionPath::from_spatial_keyframes(&keys);
        let mid = sp.sample_at_fraction(0.5).expect("mid sample");
        assert!((mid.x - 150.0).abs() < 5.0, "arc-length midpoint x must stay centered near 150, got {}", mid.x);

        // 2. Responsive Design — Time preserves intro/outro at 1:1 speed when stretched 2s -> 5s
        let rt = ResponsiveTimeSpec {
            source_duration_sec: 2.0,
            protected_intro_sec: 0.4,
            protected_outro_sec: 0.4,
        };
        assert!((eval_responsive_time_sec(0.25, 5.0, rt) - 0.25).abs() < 1e-6);
        assert!((eval_responsive_time_sec(4.85, 5.0, rt) - 1.85).abs() < 1e-6);
        assert!((eval_responsive_time_sec(2.5, 5.0, rt) - 1.0).abs() < 1e-6);

        // 3. Motion timeline with TextAnimatorSpec, keyframeable post_fx, Echo, Adaptive Motion Blur, and Lottie export
        let motion = StudioMotionSpec {
            width: Some(320),
            height: Some(180),
            fps: Some(12),
            title: Some("Phase1Motion".into()),
            motion_blur_samples: Some(4),
            shutter_angle_deg: Some(180.0),
            shutter_phase_deg: Some(-90.0),
            adaptive_motion_blur: Some(true),
            post_fx: vec![CinemaFxOp::GlowHalation {
                threshold: 0.55,
                radius: 6.0,
                intensity: 0.4,
                halation_strength: 0.2,
                halation_tint: None,
            }],
            echo: Some(EchoSpec {
                count: 2,
                delay_sec: -0.08,
                starting_intensity: 0.5,
                decay: 0.5,
                operator: EchoOperator::Add,
            }),
            scenes: vec![MotionSceneSpec {
                duration_sec: Some(1.0),
                entrance: EntrancePreset::None,
                layers: vec![
                    SceneNode::Path {
                        d: "M 30 90 L 290 90".into(),
                        morph_to: None,
                        morph_progress: None,
                        trim_start: None,
                        trim_end: None,
                        operators: vec![ShapeOperator::TrimPaths {
                            start: 0.0,
                            end: 1.0,
                            offset_deg: 0.0,
                            individual: false,
                        }],
                        time_sec: None,
                        expand_stroke_px: None,
                        dashed: false,
                        style: BoxStyle {
                            id: Some("line".into()),
                            stroke: Some("#ea5829".into()),
                            stroke_width: Some(4.0),
                            ..Default::default()
                        },
                    },
                    SceneNode::SplitText {
                        text: "ZENKO FX".into(),
                        mode: SplitTextMode::Chars,
                        preset: SplitTextPreset::SlideUp,
                        progress: Some(0.5),
                        size: Some(28.0),
                        bold: true,
                        italic: false,
                        mono: false,
                        color: Some("#f5f5f6".into()),
                        align: TextAlign::Center,
                        stagger: None,
                        distance_px: None,
                        time_sec: None,
                        animator: Some(TextAnimatorSpec {
                            shape: TextRangeShape::RampUp,
                            randomize_order: true,
                            wiggly_freq: 2.0,
                            wiggly_amp: 0.15,
                            hue_shift_deg: 24.0,
                            tracking_px: 2.0,
                            ..Default::default()
                        }),
                        style: BoxStyle {
                            id: Some("headline".into()),
                            x: Some(20.0),
                            y: Some(40.0),
                            width: Some(280.0),
                            height: Some(60.0),
                            ..Default::default()
                        },
                    },
                ],
                tracks: vec![
                    MotionTrack {
                        target_id: "line".into(),
                        property: MotionProperty::TrimEnd,
                        from: 0.1,
                        to: 1.0,
                        start_sec: 0.0,
                        duration_sec: 0.8,
                        ..Default::default()
                    },
                    MotionTrack {
                        target_id: "post_fx".into(),
                        property: MotionProperty::FxIntensity,
                        from: 0.1,
                        to: 0.8,
                        start_sec: 0.0,
                        duration_sec: 1.0,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };

        let tl = motion.compile().expect("compile phase1 motion");
        let mut sess = StudioRasterSession::new(320, 180).expect("sess");
        let f_mid = tl.render_frame_pixmap(&mut sess, 6).expect("render mid frame");
        assert_eq!(f_mid.width(), 320);

        // Verify Lottie Bodymovin JSON export
        let (lottie_bytes, receipt) =
            render_studio_animation(&motion, StudioAnimFormat::Lottie).expect("lottie export");
        assert_eq!(receipt.format, "lottie.json");
        let parsed: serde_json::Value =
            serde_json::from_slice(&lottie_bytes).expect("valid lottie json");
        assert_eq!(parsed["v"], "5.9.6");
        assert_eq!(parsed["w"], 320);
        assert_eq!(parsed["h"], 180);
        assert!(parsed["layers"].as_array().is_some_and(|l| !l.is_empty()));
    }

    #[test]
    fn phase2_rational_tick_bs1770_loudness_and_dsp_rack() {
        // 1. Exact rational integer Tick divisibility across broadcast FPS & audio rates
        for fps in [
            RationalFrameRate::FPS_23_976,
            RationalFrameRate::FPS_24,
            RationalFrameRate::FPS_25,
            RationalFrameRate::FPS_29_97,
            RationalFrameRate::FPS_30,
            RationalFrameRate::FPS_50,
            RationalFrameRate::FPS_59_94,
            RationalFrameRate::FPS_60,
            RationalFrameRate::FPS_120,
        ] {
            let num = i128::from(TICKS_PER_SECOND) * i128::from(fps.den);
            assert_eq!(num % i128::from(fps.num), 0, "FPS {fps:?} must divide TICKS_PER_SECOND exactly");
            let t100 = fps.tick_of(100);
            assert_eq!(fps.frame_at(t100), 100);
        }
        for sr in [8_000u32, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000] {
            assert_eq!(TICKS_PER_SECOND % i64::from(sr), 0, "sample rate {sr} must divide TICKS_PER_SECOND");
            let t = Tick::from_samples(i64::from(sr), sr);
            assert_eq!(t.0, TICKS_PER_SECOND);
            assert_eq!(t.to_samples_round(sr), i64::from(sr));
        }
        assert_eq!(
            RationalFrameRate::FPS_29_97.format_smpte(RationalFrameRate::FPS_29_97.tick_of(1800), true),
            "00:01:00;02"
        );
        assert_eq!(
            RationalFrameRate::FPS_24.format_smpte(RationalFrameRate::FPS_24.tick_of(24), false),
            "00:00:01:00"
        );

        // 2. Stereo WAV encode/decode round-trip + Kaiser-sinc resample + BS.1770-4 loudness
        let sr = BROADCAST_SAMPLE_RATE;
        let n = (sr * 2) as usize; // 2.0s 1 kHz stereo sine at 0.25 amplitude (-12 dBFS peak -> ~-12 LUFS stereo)
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            let t = (i as f64) / f64::from(sr);
            left.push(((t * std::f64::consts::TAU * 1000.0).sin() * 0.25) as f32);
            right.push(((t * std::f64::consts::TAU * 1000.0).sin() * 0.25) as f32);
        }
        let st = StereoAudio {
            sample_rate: sr,
            left,
            right,
        };
        let wav_bytes = st.encode_wav_pcm16();
        let (decoded, ch) = decode_wav_stereo_f32(&wav_bytes).expect("decode stereo wav");
        assert_eq!(ch, 2);
        assert_eq!(decoded.sample_rate, sr);
        assert_eq!(decoded.len(), n);

        let loud = measure_bs1770_loudness(&decoded);
        assert!(
            (loud.integrated_lufs - (-12.7)).abs() < 1.5,
            "BS.1770-4 stereo 1kHz -12 dBFS peak should read ~-12.7 LUFS, got {}",
            loud.integrated_lufs
        );

        // 3. RBJ Biquad analytic check + DeHum 60 Hz suppression + Look-Ahead True-Peak Limiter ceiling
        let notch = BiquadF64::design(BiquadKind::Notch, sr, 60.0, 12.0, 0.0);
        assert!(notch.magnitude_db(sr, 60.0) < -30.0, "60 Hz notch must deeply attenuate 60 Hz");
        assert!(notch.magnitude_db(sr, 1000.0).abs() < 0.2, "60 Hz notch must preserve 1 kHz");

        let mut hum_sig = StereoAudio::silence(sr as usize, sr);
        for i in 0..sr as usize {
            let t = (i as f64) / f64::from(sr);
            let s = ((t * std::f64::consts::TAU * 60.0).sin() * 0.5) as f32;
            hum_sig.left[i] = s;
            hum_sig.right[i] = s;
        }
        let rms_before: f32 =
            (hum_sig.left.iter().map(|v| v * v).sum::<f32>() / (hum_sig.len() as f32)).sqrt();
        apply_audio_fx_op(
            &mut hum_sig,
            &AudioFxOp::DeHum {
                base_hz: 60.0,
                harmonics: 4,
                q: 14.0,
            },
        );
        let rms_after: f32 =
            (hum_sig.left[8000..].iter().map(|v| v * v).sum::<f32>() / ((hum_sig.len() - 8000) as f32))
                .sqrt();
        assert!(
            rms_after < rms_before * 0.15,
            "DeHum must crush 60 Hz mains hum ({rms_before} -> {rms_after})"
        );

        // Hot signal (+6 dB peak = 2.0) must be brick-wall limited <= -0.9 dBTP
        let mut hot = decoded.clone();
        for i in 0..hot.len() {
            hot.left[i] *= 7.5;
            hot.right[i] *= 7.5;
        }
        apply_audio_fx_stack(
            &mut hot,
            &[
                AudioFxOp::SpeechEnhance {
                    amount: 0.8,
                    clarity: 0.5,
                    warmth: 0.2,
                    noise_gate_db: -50.0,
                },
                AudioFxOp::DeEsser {
                    freq_hz: 6000.0,
                    threshold_db: -22.0,
                    max_reduction_db: 6.0,
                    bandwidth_q: 1.4,
                },
                AudioFxOp::DeNoise {
                    amount: 0.3,
                    floor_db: -18.0,
                },
                AudioFxOp::DeReverb {
                    amount: 0.3,
                    rt60_sec: 0.7,
                    early_delay_ms: 45.0,
                },
                AudioFxOp::StereoWidth {
                    width: 1.15,
                    balance_pan: 0.0,
                },
                AudioFxOp::TruePeakLimiter {
                    ceiling_dbtp: -1.0,
                    lookahead_ms: 5.0,
                    release_ms: 60.0,
                },
            ],
        );
        let hot_report = measure_bs1770_loudness(&hot);
        assert!(
            hot_report.true_peak_dbtp <= -0.8,
            "TruePeakLimiter must strictly cap true peak near -1.0 dBTP, got {}",
            hot_report.true_peak_dbtp
        );
    }

    #[test]
    fn phase2_wsola_stretch_gcc_phat_sync_multiband_forced_align_and_multitrack_mix() {
        let sr = BROADCAST_SAMPLE_RATE;

        // 1. WSOLA pitch-preserving 1.5x speed-up keeps 220 Hz fundamental intact while cutting duration
        let len_1s = sr as usize;
        let mut tone = StereoAudio::silence(len_1s, sr);
        for i in 0..len_1s {
            let t = (i as f64) / f64::from(sr);
            let s = ((t * std::f64::consts::TAU * 220.0).sin() * 0.4) as f32;
            tone.left[i] = s;
            tone.right[i] = s;
        }
        let stretched = wsola_time_stretch_stereo(&tone, 1.5);
        assert!(
            ((stretched.len() as f64) - (len_1s as f64) / 1.5).abs() < 64.0,
            "WSOLA 1.5x must shorten length cleanly"
        );
        let fft_slice = &stretched.left[4096..8192];
        let mags = fft_radix2_magnitudes(fft_slice);
        let peak_bin = mags
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(i, _)| i);
        let peak_hz = (peak_bin as f64) * f64::from(sr) / 4096.0;
        assert!(
            (peak_hz - 220.0).abs() < 25.0,
            "WSOLA must preserve 220 Hz pitch instead of shifting to 330 Hz; got {peak_hz:.1} Hz"
        );

        // 2. Two-stage GCC-PHAT-β Sync-by-Waveform detects exact +125 ms delay & polarity inversion
        let mut rng = StudioRng::new(0x5359_4E43);
        let mut sig_ref = StereoAudio::silence(sr as usize, sr);
        let mut sig_del = StereoAudio::silence(sr as usize, sr);
        let delay_samples = (sr as usize) / 8; // exactly +125.0 ms (6000 samples @ 48 kHz)
        let burst: Vec<f32> = (0..(sr as usize / 2))
            .map(|_| (rng.next_f32() * 2.0 - 1.0) * 0.5)
            .collect();
        for (i, &s) in burst.iter().enumerate() {
            sig_ref.left[delay_samples + i] = s;
            sig_ref.right[delay_samples + i] = s;
            // Place burst at t=0 in target (inverted polarity!) -> target must shift +0.125s to align with ref
            sig_del.left[i] = -s;
            sig_del.right[i] = -s;
        }
        let sync = sync_audio_gcc_phat(&sig_ref, &sig_del);
        assert!(
            (sync.offset_sec - 0.125).abs() < 0.002,
            "GCC-PHAT-β must detect +0.125s offset accurately, got {sync:?}"
        );
        assert!(sync.polarity_inverted, "GCC-PHAT-β must detect inverted polarity");
        assert!(sync.confidence > 6.0, "GCC-PHAT-β confidence should be strong, got {}", sync.confidence);

        // 3. Multi-band FFT audio reactivity cleanly separates Bass (110 Hz) vs Treble (6000 Hz)
        let mut bass_pcm = vec![0.0_f32; sr as usize];
        let mut treb_pcm = vec![0.0_f32; sr as usize];
        for i in 0..sr as usize {
            let t = (i as f64) / f64::from(sr);
            bass_pcm[i] = ((t * std::f64::consts::TAU * 110.0).sin() * 0.6) as f32;
            treb_pcm[i] = ((t * std::f64::consts::TAU * 6000.0).sin() * 0.6) as f32;
        }
        let bass_env = extract_multiband_at(
            &DecodedMonoAudio {
                sample_rate: sr,
                samples: bass_pcm,
            },
            0.5,
        );
        let treb_env = extract_multiband_at(
            &DecodedMonoAudio {
                sample_rate: sr,
                samples: treb_pcm,
            },
            0.5,
        );
        assert!(bass_env.bass > treb_env.bass * 3.0 && bass_env.bass > 0.3);
        assert!(treb_env.treble > bass_env.treble * 3.0 && treb_env.treble > 0.3);

        // 4. Acoustic forced alignment maps words cleanly onto voiced islands separated by silence
        let mut speech_pcm = vec![0.0_f32; (sr * 2) as usize];
        // Island 1: [0.2s .. 0.6s], silence [0.6s .. 1.3s], Island 2: [1.3s .. 1.7s]
        for i in ((sr as f64 * 0.2) as usize)..((sr as f64 * 0.6) as usize) {
            speech_pcm[i] = ((i as f64 / f64::from(sr) * std::f64::consts::TAU * 300.0).sin() * 0.4) as f32;
        }
        for i in ((sr as f64 * 1.3) as usize)..((sr as f64 * 1.7) as usize) {
            speech_pcm[i] = ((i as f64 / f64::from(sr) * std::f64::consts::TAU * 300.0).sin() * 0.4) as f32;
        }
        let words = align_transcript_to_forced_words(
            "Hello Zenko",
            &DecodedMonoAudio {
                sample_rate: sr,
                samples: speech_pcm,
            },
            0.0,
            2.0,
        );
        assert_eq!(words.len(), 2);
        assert!(words[0].start_sec >= 0.15 && words[0].end_sec <= 0.65);
        assert!(words[1].start_sec >= 1.25 && words[1].end_sec <= 1.75);

        // 5. Full 48 kHz stereo multi-track & submix bus mix with Smart Voice Auto-Ducking
        let voice_wav = tone.encode_wav_pcm16();
        let bgm_wav = synthesize_soundtrack_wav(SoundtrackKind::WarmAmbient, 1.5, 24_000, 12);
        let spec = AudioMixSpec {
            sample_rate: BROADCAST_SAMPLE_RATE,
            duration_sec: Some(1.5),
            target_lufs: Some(-16.0),
            true_peak_ceiling_dbtp: -1.0,
            master_fx: vec![AudioFxOp::StereoWidth {
                width: 1.1,
                balance_pan: 0.0,
            }],
            buses: vec![AudioMixBus {
                id: "music_bus".into(),
                gain_db: -3.0,
                pan: 0.0,
                fx: vec![AudioFxOp::ParametricEq {
                    bands: vec![EqBandSpec {
                        kind: BiquadKind::LowShelf,
                        freq_hz: 120.0,
                        gain_db: 1.5,
                        q: 0.707,
                    }],
                }],
            }],
            tracks: vec![
                AudioMixTrack {
                    id: "vo".into(),
                    bus: None,
                    role: AudioTrackRole::Voice,
                    gain_db: 0.0,
                    pan: 0.0,
                    gain_automation: None,
                    pan_automation: None,
                    latency_samples: 0,
                    mute: false,
                    solo: false,
                    duck_under_voice_db: None,
                    duck_sensitivity: 0.0,
                    duck_fade_sec: 0.2,
                    fx: vec![AudioFxOp::SpeechEnhance {
                        amount: 0.6,
                        clarity: 0.4,
                        warmth: 0.1,
                        noise_gate_db: -48.0,
                    }],
                    clips: vec![AudioMixClip {
                        wav_bytes: voice_wav,
                        start_sec: 0.1,
                        source_in_sec: 0.0,
                        duration_sec: Some(0.9),
                        gain_db: 0.0,
                        pan: 0.0,
                        speed: 1.0,
                        maintain_pitch: true,
                        fade_in_sec: 0.05,
                        fade_out_sec: 0.05,
                        fade_curve: AudioFadeCurve::ConstantPower,
                        loop_clip: false,
                        fx: Vec::new(),
                    }],
                },
                AudioMixTrack {
                    id: "bgm".into(),
                    bus: Some("music_bus".into()),
                    role: AudioTrackRole::Music,
                    gain_db: -6.0,
                    pan: 0.0,
                    gain_automation: None,
                    pan_automation: None,
                    latency_samples: 0,
                    mute: false,
                    solo: false,
                    duck_under_voice_db: Some(-12.0),
                    duck_sensitivity: 0.0,
                    duck_fade_sec: 0.2,
                    fx: Vec::new(),
                    clips: vec![AudioMixClip {
                        wav_bytes: bgm_wav,
                        start_sec: 0.0,
                        source_in_sec: 0.0,
                        duration_sec: Some(1.5),
                        gain_db: 0.0,
                        pan: 0.0,
                        speed: 1.0,
                        maintain_pitch: true,
                        fade_in_sec: 0.1,
                        fade_out_sec: 0.2,
                        fade_curve: AudioFadeCurve::ConstantPower,
                        loop_clip: true,
                        fx: Vec::new(),
                    }],
                },
            ],
        };
        let (mixed_wav, receipt) = render_audio_mix(&spec).expect("render stereo multitrack mix");
        assert_eq!(receipt.sample_rate, BROADCAST_SAMPLE_RATE);
        assert_eq!(receipt.channels, 2);
        assert!(mixed_wav.len() > 44);
        assert!(
            receipt.loudness.true_peak_dbtp <= -0.8,
            "master mix true peak must respect -1.0 dBTP ceiling, got {}",
            receipt.loudness.true_peak_dbtp
        );
        assert!(
            (receipt.loudness.integrated_lufs - (-16.0)).abs() < 2.0,
            "master mix integrated loudness should target -16 LUFS, got {}",
            receipt.loudness.integrated_lufs
        );
    }

    #[test]
    fn phase3_multitrack_nle_edit_algebra_otio_roundtrip_and_project_persistence() {
        let mut spec = NleEditSpec {
            title: Some("Phase 3 Edit".into()),
            width: Some(640),
            height: Some(360),
            fps: Some(24),
            clips: vec![
                NleClip {
                    path: "clip_a.mp4".into(),
                    label: Some("Intro".into()),
                    start_sec: Some(1.0),
                    end_sec: Some(5.0),
                    duration_sec: Some(4.0),
                    speed: Some(1.0),
                    ..Default::default()
                },
                NleClip {
                    path: "clip_b.mp4".into(),
                    label: Some("Body".into()),
                    start_sec: Some(2.0),
                    end_sec: Some(6.0),
                    duration_sec: Some(4.0),
                    speed: Some(1.0),
                    transition_in: NleTransitionKind::MorphCut,
                    transition_sec: Some(0.4),
                    ..Default::default()
                },
            ],
            tracks: vec![NleVideoTrack {
                id: "V2".into(),
                clips: vec![NleClip {
                    path: "broll.png".into(),
                    label: Some("B-Roll PiP".into()),
                    duration_sec: Some(2.0),
                    timeline_start_sec: Some(1.5),
                    x: Some(420),
                    y: Some(24),
                    width: Some(180),
                    height: Some(100),
                    opacity: Some(0.9),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            captions: vec![CaptionCue {
                start_sec: 0.5,
                end_sec: 2.5,
                text: "Zenko Phase 3 NLE".into(),
            }],
            ..Default::default()
        };

        // 1. Non-destructive edit algebra: RazorSplit -> RollEdit -> SlipEdit -> SlideEdit -> RippleDelete
        let rec = apply_nle_edit_ops(
            &mut spec,
            &[
                NleEditOp::RazorSplit {
                    track_idx: 0,
                    at_sec: 2.0,
                },
                NleEditOp::RollEdit {
                    track_idx: 0,
                    cut_idx: 1,
                    delta_sec: 0.5,
                },
                NleEditOp::SlipEdit {
                    track_idx: 0,
                    clip_idx: 1,
                    delta_sec: 0.25,
                },
                NleEditOp::SlideEdit {
                    track_idx: 0,
                    clip_idx: 1,
                    delta_sec: 0.25,
                },
            ],
        )
        .expect("apply NLE edit algebra ops");
        assert_eq!(rec.v1_clip_count, 3);
        assert_eq!(rec.track_count, 2);
        // After RazorSplit(2.0) -> [2.0, 2.0, 4.0]; Roll(+0.5) -> [2.5, 1.5, 4.0];
        // Slide(clip 1, +0.25) -> [2.75, 1.5, 3.75] (total duration strictly invariant = 8.0s!)
        let sum_dur: f64 = spec.clips.iter().filter_map(|c| c.duration_sec).sum();
        assert!((sum_dur - 8.0).abs() < 1e-4, "roll/slip/slide must preserve total duration");

        // 2. Lossless OTIO export -> import round-trip preserving V1, V2, transitions & captions
        let otio_json = export_nle_to_otio_json(&spec).expect("export multitrack OTIO");
        let imported = import_otio_to_nle_spec(&otio_json).expect("import multitrack OTIO");
        assert_eq!(imported.clips.len(), 3);
        assert_eq!(imported.tracks.len(), 1);
        assert_eq!(imported.tracks[0].clips.len(), 1);
        assert!((imported.tracks[0].clips[0].timeline_start_sec.unwrap_or(0.0) - 1.5).abs() < 0.05);
        assert_eq!(imported.captions.len(), 1);
        assert_eq!(imported.captions[0].text, "Zenko Phase 3 NLE");

        // 3. Persistent NLE `.zstudio.json` project + undo/redo
        let mut proj = StudioProjectFile::new_nle("phase3-edit", imported);
        let summary0 = inspect_project(&proj);
        assert_eq!(summary0.kind, "nle");
        assert_eq!(summary0.scene_count, 4); // 3 V1 + 1 V2

        apply_project_patches(
            &mut proj,
            &[ProjectPatchOp::NleEdit {
                edit: NleEditOp::RippleDelete {
                    track_idx: 0,
                    clip_idx: 1,
                },
            }],
        )
        .expect("patch NLE project with ripple delete");
        assert_eq!(inspect_project(&proj).scene_count, 3);
        proj.undo(1).expect("undo NLE edit");
        assert_eq!(inspect_project(&proj).scene_count, 4);
        proj.redo(1).expect("redo NLE edit");
        assert_eq!(inspect_project(&proj).scene_count, 3);
    }

    #[test]
    fn phase3_scene_cut_auto_reframe_optical_flow_lz4_cache_and_multitrack_render() {
        // 1. Scene Edit Detection finds exact shot boundary at frame 15
        let make_solid = |w: u32, h: u32, rgb: [u8; 3]| -> RgbaImage {
            let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
            for c in px.chunks_exact_mut(4) {
                c[0] = rgb[0];
                c[1] = rgb[1];
                c[2] = rgb[2];
                c[3] = 255;
            }
            RgbaImage {
                width: w,
                height: h,
                pixels: px,
            }
        };
        let mut cut_seq = Vec::with_capacity(30);
        for i in 0..30 {
            let color = if i < 15 { [18, 28, 42] } else { [234, 88, 41] };
            cut_seq.push(make_solid(64, 36, color));
        }
        let report = detect_scene_cuts_rgba(&cut_seq, 24.0, 0.30, 0.25);
        assert_eq!(report.cut_count, 1, "should detect exactly 1 scene cut");
        assert_eq!(report.cuts[0].frame_index, 15);

        // 2. Auto Reframe (16:9 -> 9:16) tracks salient high-contrast subject on right half smoothly
        let mut wide_seq = Vec::with_capacity(12);
        for i in 0..12 {
            let mut img = make_solid(160, 90, [10, 10, 12]);
            let box_x = 112 + (i % 3);
            for y in 20..70 {
                for x in box_x..(box_x + 28).min(159) {
                    let di = (y * 160 + x) * 4;
                    img.pixels[di] = 235;
                    img.pixels[di + 1] = 170;
                    img.pixels[di + 2] = 135;
                }
            }
            wide_seq.push(img);
        }
        let crops = compute_auto_reframe_crops(&wide_seq, 9.0 / 16.0, 0.75);
        assert_eq!(crops.len(), 12);
        assert!(crops[6][0] > 60, "auto reframe should track right-side subject, got x={}", crops[6][0]);
        assert!(crops[6][2] <= 52 && crops[6][3] == 90);

        // 3. Pyramidal Lucas-Kanade optical flow recovers known +2 px horizontal shift
        let make_textured = |shift_x: i32| -> RgbaImage {
            let mut px = vec![0u8; 64 * 64 * 4];
            for y in 0..64i32 {
                for x in 0..64i32 {
                    let sx = (x - shift_x) as f32;
                    let sy = y as f32;
                    let v = (((sx * 0.25).sin() * (sy * 0.25).cos() * 0.5 + 0.5) * 240.0) as u8;
                    let di = ((y as usize) * 64 + (x as usize)) * 4;
                    px[di] = v;
                    px[di + 1] = v;
                    px[di + 2] = v;
                    px[di + 3] = 255;
                }
            }
            RgbaImage {
                width: 64,
                height: 64,
                pixels: px,
            }
        };
        let fa = make_textured(0);
        let fb = make_textured(2);
        let flow = estimate_optical_flow_lk(&fa, &fb, 3);
        let mut sum_u = 0.0_f32;
        let mut cnt = 0usize;
        for y in 16..48 {
            for x in 16..48 {
                sum_u += flow.u[y * 64 + x];
                cnt += 1;
            }
        }
        let mean_u = sum_u / (cnt as f32);
        assert!(
            mean_u > 0.6 && mean_u < 3.5,
            "LK optical flow should recover positive +2px motion, got mean_u={mean_u:.3}"
        );
        let mid = interpolate_frame_optical_flow(&fa, &fb, 0.5);
        assert_eq!((mid.width, mid.height), (64, 64));

        // 4. Pure-Rust LZ4 block compression & bounded LRU frame cache
        let sample_frame = make_solid(128, 72, [20, 20, 24]).pixels;
        let comp = lz4_compress_block(&sample_frame);
        assert!(comp.len() * 10 < sample_frame.len(), "LZ4 should strongly compress flat frames");
        let decomp = lz4_decompress_block(&comp, sample_frame.len()).expect("LZ4 decompress");
        assert_eq!(decomp, sample_frame);

        let mut cache = Lz4FrameCache::new(64 * 1024);
        cache.insert(1, &sample_frame);
        let got = cache.get(1).expect("LZ4 cache hit");
        assert_eq!(got, sample_frame);
        assert!(cache.stats().compression_ratio > 5.0);
        assert_eq!(cache.stats().hits, 1);

        // 5. Multitrack V1 + V2 + MorphCut + Burned Captions pure-Rust NLE render + probe_media
        let tmp = std::env::temp_dir().join(format!("zenko_p3_nle_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let p_a = tmp.join("a.png");
        let p_b = tmp.join("b.png");
        let p_pip = tmp.join("pip.png");
        std::fs::write(&p_a, fa.encode_png().expect("png a")).expect("write a");
        std::fs::write(&p_b, fb.encode_png().expect("png b")).expect("write b");
        std::fs::write(&p_pip, make_solid(32, 32, [234, 88, 41]).encode_png().expect("png pip"))
            .expect("write pip");

        let nle_spec = NleEditSpec {
            title: Some("MorphCut Multitrack".into()),
            width: Some(128),
            height: Some(72),
            fps: Some(12),
            clips: vec![
                NleClip {
                    path: p_a.display().to_string(),
                    duration_sec: Some(0.5),
                    ..Default::default()
                },
                NleClip {
                    path: p_b.display().to_string(),
                    duration_sec: Some(0.5),
                    transition_in: NleTransitionKind::MorphCut,
                    transition_sec: Some(0.25),
                    ..Default::default()
                },
            ],
            tracks: vec![NleVideoTrack {
                id: "V2".into(),
                clips: vec![NleClip {
                    path: p_pip.display().to_string(),
                    duration_sec: Some(0.6),
                    timeline_start_sec: Some(0.1),
                    x: Some(84),
                    y: Some(8),
                    width: Some(32),
                    height: Some(32),
                    opacity: Some(0.85),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            captions: vec![CaptionCue {
                start_sec: 0.0,
                end_sec: 0.7,
                text: "MorphCut Live".into(),
            }],
            caption_style: CaptionStyle::LowerThird,
            auto_reframe: true,
            ..Default::default()
        };
        let (mp4, receipt) = render_nle_edit(
            &nle_spec,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::PureRust,
            None,
        )
        .expect("render pure-Rust multitrack MorphCut NLE");
        assert!(mp4.len() > 256);
        assert_eq!(receipt.track_count, 2);
        assert_eq!(receipt.caption_count, 1);

        let probed_png = probe_media_metadata(&p_a.display().to_string()).expect("probe PNG");
        assert_eq!(probed_png.video.as_ref().map(|v| (v.width, v.height)), Some((64, 64)));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn phase1_true_16bit_png_and_end_to_end_linear_pipeline_zero_quantization() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Sub-8-bit 16-bit PNG gradient (`u16` steps inside a single 8-bit bucket!)
        let w = 64u32;
        let h = 8u32;
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for _y in 0..h {
            for x in 0..w {
                // Fine 16-bit ramp spanning u16 = 8000..8256 (all would collapse to ~1-2 8-bit codes!)
                let s = (8000.0 + (x as f32) * 4.0) / 65535.0;
                let lin = crate::darkroom::srgb_to_linear(s);
                pixels.push([lin, lin, lin, 1.0]);
            }
        }
        let img16 = LinearImageF32 {
            width: w,
            height: h,
            pixels,
        };
        let png16 = img16.encode_png_16bit().expect("encode 16-bit png");
        let dec16 = decode_image_linear_f32(&png16).expect("decode 16-bit png without STRIP_16");
        let mut unique_r = std::collections::BTreeSet::new();
        for x in 0..w {
            let v = (crate::darkroom::linear_to_srgb(dec16.pixels[x as usize][0]) * 65535.0).round() as u32;
            unique_r.insert(v);
        }
        assert!(
            unique_r.len() >= 50,
            "16-bit PNG decode must preserve sub-8-bit tonal steps (got {} unique levels)",
            unique_r.len()
        );

        // 2. End-to-end 32-bit float HDR headroom preserved through legacy ops (Adjust + Curves + LutCube)
        let hdr_in = LinearImageF32 {
            width: 4,
            height: 4,
            pixels: vec![[2.5, 1.8, 0.5, 1.0]; 16],
        };
        let identity_cube = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        let ops = vec![
            PhotoOp::Adjust {
                exposure: 0.0,
                brightness: 0.0,
                contrast: 0.0,
                saturation: 0.0,
                vibrance: 0.0,
                temperature: 0.0,
                tint: 0.0,
                gamma: 1.0,
                hue_deg: 0.0,
            },
            PhotoOp::Curves {
                rgb: Some(vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]]),
                r: None,
                g: None,
                b: None,
            },
            PhotoOp::LutCube {
                cube_text: identity_cube.into(),
                strength: 1.0,
            },
        ];
        let (hdr_out, _) = apply_photo_pipeline_f32(hdr_in, &ops, theme).expect("32f pipeline");
        assert!(
            hdr_out.pixels[0][0] > 2.2 && hdr_out.pixels[0][1] > 1.5,
            "HDR values > 1.0 must survive Adjust + Curves + LutCube without 8-bit clipping (got {:?})",
            hdr_out.pixels[0]
        );
    }

    #[test]
    fn phase1_pro_exports_jpeg_tiff16_tiff32f_hdr_and_cube_lut_bake() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let w = 24u32;
        let h = 16u32;
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let r = (x as f32 / (w - 1) as f32) * 2.4;
                let g = (y as f32 / (h - 1) as f32) * 1.2;
                let b = 0.25;
                pixels.push([r, g, b, 1.0]);
            }
        }
        let lin = LinearImageF32 {
            width: w,
            height: h,
            pixels,
        };

        // 1. Pure-Rust JPEG encode -> zune-jpeg decode round-trip
        let u8_in = lin.to_rgba8();
        let jpg_bytes = encode_jpeg_baseline(&u8_in, Some(95)).expect("encode baseline jpeg");
        let jpg_dec = decode_jpeg_rgba_pure_rust(&jpg_bytes).expect("decode with zune-jpeg");
        assert_eq!((jpg_dec.width, jpg_dec.height), (w, h));
        let mut mae = 0.0_f64;
        for (a, b) in u8_in.pixels.chunks_exact(4).zip(jpg_dec.pixels.chunks_exact(4)) {
            mae += (f64::from(a[0]) - f64::from(b[0])).abs()
                + (f64::from(a[1]) - f64::from(b[1])).abs()
                + (f64::from(a[2]) - f64::from(b[2])).abs();
        }
        mae /= f64::from(w * h * 3);
        assert!(mae < 8.0, "JPEG round-trip MAE too high: {mae:.2}");

        // 2. 16-bit & 32-bit float Deflate TIFF round-trip
        let tiff16 = encode_tiff_linear(&lin, false).expect("encode 16-bit tiff");
        let tiff16_dec = decode_tiff_linear_f32(&tiff16).expect("decode 16-bit tiff");
        assert_eq!((tiff16_dec.width, tiff16_dec.height), (w, h));

        let tiff32 = encode_tiff_linear(&lin, true).expect("encode 32f tiff");
        let tiff32_dec = decode_tiff_linear_f32(&tiff32).expect("decode 32f tiff");
        assert!((tiff32_dec.pixels[(w - 1) as usize][0] - 2.4).abs() < 1e-5);

        // 3. Radiance .hdr RGBE round-trip preserving >1.0 HDR radiance
        let hdr_bytes = encode_hdr_rgbe(&lin).expect("encode hdr rgbe");
        let hdr_dec = decode_hdr_rgbe(&hdr_bytes).expect("decode hdr rgbe");
        assert_eq!((hdr_dec.width, hdr_dec.height), (w, h));
        assert!(
            (hdr_dec.pixels[(w - 1) as usize][0] - 2.4).abs() < 0.08,
            "HDR RGBE value drift: {:?}",
            hdr_dec.pixels[(w - 1) as usize]
        );

        // 4. `.cube` 3D LUT baking + parse + parity check
        let grade_ops = vec![
            PhotoOp::ColorGrade {
                lift: [0.0; 3],
                gamma: [0.0; 3],
                gain: [0.0; 3],
                preset: Some("vermilion_warm".into()),
                strength: 0.85,
            },
            PhotoOp::Adjust {
                exposure: 0.15,
                brightness: 0.0,
                contrast: 0.12,
                saturation: 0.08,
                vibrance: 0.0,
                temperature: 0.1,
                tint: 0.0,
                gamma: 1.0,
                hue_deg: 0.0,
            },
        ];
        let cube_str = bake_ops_to_cube_lut(&grade_ops, theme, Some(17), "Zenko Warm Test")
            .expect("bake .cube LUT");
        let parsed_lut = Lut3D::parse_cube(&cube_str).expect("parse baked .cube");
        assert_eq!(parsed_lut.size, 17);

        let sdr_sample = LinearImageF32::from_rgba8(&u8_in);
        let (direct_out, _) =
            apply_photo_pipeline_f32(sdr_sample.clone(), &grade_ops, theme).expect("direct");
        let mut lut_out = sdr_sample;
        crate::darkroom::apply_lut3d_linear_f32(&mut lut_out, &parsed_lut, 1.0);
        let mut max_diff = 0.0_f32;
        for (a, b) in direct_out.pixels.iter().zip(lut_out.pixels.iter()) {
            for c in 0..3 {
                let da = crate::darkroom::linear_to_srgb(a[c]);
                let db = crate::darkroom::linear_to_srgb(b[c]);
                max_diff = max_diff.max((da - db).abs());
            }
        }
        assert!(
            max_diff < 0.035,
            "baked 17^3 .cube LUT deviated from direct pipeline by {max_diff:.4}"
        );
    }

    #[test]
    fn phase1_unified_streaming_nle_executes_vfx_darkroom_blend_morphcut_and_reframe_on_mp4() {
        if !ffmpeg_is_available() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("zenko_phase1_nle_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);

        // Synthesize two real H.264 .mp4 clips + one .mp4 V2 overlay clip!
        let make_mp4 = |name: &str, rgba: [u8; 4], w: u32, h: u32| -> std::path::PathBuf {
            let mut frames = Vec::new();
            for f in 0..10 {
                let mut raw = vec![0u8; (w * h * 4) as usize];
                for y in 0..h {
                    for x in 0..w {
                        let i = ((y * w + x) * 4) as usize;
                        let shift = ((f * 4) as u32).min(w.saturating_sub(16));
                        let in_box = x >= shift && x < shift + 24 && y >= 16 && y < 48;
                        raw[i..i + 4].copy_from_slice(&if in_box {
                            [234, 88, 41, 255]
                        } else {
                            rgba
                        });
                    }
                }
                let pm = rgba8_to_premul_pixmap(w, h, &raw, w, h).expect("pm");
                frames.push(pm);
            }
            let (mp4_bytes, _, _) = encode_pixmaps_to_video(
                &frames,
                w,
                h,
                12,
                StudioVideoFormat::Mp4,
                VideoEncoderMode::Ffmpeg,
                None,
            )
            .expect("encode test mp4");
            let p = tmp.join(name);
            std::fs::write(&p, mp4_bytes).expect("write mp4");
            p
        };

        let clip_a = make_mp4("clip_a.mp4", [20, 30, 50, 255], 128, 72);
        let clip_b = make_mp4("clip_b.mp4", [50, 25, 30, 255], 128, 72);
        let clip_v2 = make_mp4("clip_v2.mp4", [18, 90, 120, 255], 48, 32);

        let spec = NleEditSpec {
            width: Some(72),
            height: Some(128),
            fps: Some(12),
            auto_reframe: true,
            clips: vec![
                NleClip {
                    path: clip_a.display().to_string(),
                    duration_sec: Some(0.6),
                    grade: Some(NleColorGrade {
                        tone_recovery: Some(ToneRecoverySpec {
                            highlights: -0.25,
                            shadows: 0.3,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    cinema_fx: vec![crate::compositor::CinemaFxOp::GlowHalation {
                        threshold: 0.55,
                        radius: 4.0,
                        intensity: 0.45,
                        halation_tint: Some("#ea5829".into()),
                        halation_strength: 0.35,
                    }],
                    ..Default::default()
                },
                NleClip {
                    path: clip_b.display().to_string(),
                    duration_sec: Some(0.6),
                    transition_in: NleTransitionKind::MorphCut,
                    transition_sec: Some(0.25),
                    ..Default::default()
                },
            ],
            tracks: vec![NleVideoTrack {
                id: "V2".into(),
                blend_mode: BlendMode::Screen,
                opacity: 0.75,
                clips: vec![NleClip {
                    path: clip_v2.display().to_string(),
                    duration_sec: Some(0.5),
                    timeline_start_sec: Some(0.1),
                    x: Some(12),
                    y: Some(12),
                    width: Some(48),
                    height: Some(32),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            captions: vec![CaptionCue {
                start_sec: 0.0,
                end_sec: 0.8,
                text: "Unified 32f MP4 VFX".into(),
            }],
            caption_style: CaptionStyle::LowerThird,
            ..Default::default()
        };

        let (out_mp4, receipt) = render_nle_edit(
            &spec,
            StudioVideoFormat::Mp4,
            VideoEncoderMode::Auto,
            None,
        )
        .expect("unified streaming MP4 VFX/darkroom/blend/MorphCut/reframe render");

        assert!(
            receipt.encoder_used.starts_with("unified_streaming_"),
            "expected unified streaming Rust VFX engine on MP4 clips, got `{}`",
            receipt.encoder_used
        );
        assert!(out_mp4.len() > 512);
        assert_eq!((receipt.width, receipt.height), (72, 128));
        assert_eq!(receipt.track_count, 2);
        assert!(receipt.duration_sec >= 0.7);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn phase2_hybrid_maxflow_edt_and_zero_ml_subject_sky_focus_grabcut_matting() {
        // 1. Exact f64 Felzenszwalb-Huttenlocher 2D EDT + Voronoi nearest-seed verification
        let mut seeds = vec![false; 10 * 10];
        seeds[2 * 10 + 3] = true;
        seeds[8 * 10 + 7] = true;
        let (dists, vor) = edt_2d_with_voronoi(&seeds, 10, 10);
        assert!((dists[2 * 10 + 3]).abs() < 1e-6);
        assert!((dists[2 * 10 + 6] - 3.0).abs() < 1e-5);
        assert_eq!(vor[2 * 10 + 6], (2 * 10 + 3) as u32);
        assert!((dists[5 * 10 + 7] - 3.0).abs() < 1e-5);
        assert_eq!(vor[5 * 10 + 7], (8 * 10 + 7) as u32);

        // 2. Hybrid MaxFlowGraph exact s-t min-cut check (BK + large grid Push-Relabel)
        let mut g = MaxFlowGraph::with_capacity(4, 4);
        g.add_tweights(0, 10.0, 0.0);
        g.add_edge(0, 1, 3.0, 0.0);
        g.add_edge(0, 2, 4.0, 0.0);
        g.add_edge(1, 3, 2.0, 0.0);
        g.add_edge(2, 3, 5.0, 0.0);
        g.add_tweights(3, 0.0, 10.0);
        let flow = g.maxflow();
        assert!((flow - 6.0).abs() < 1e-3, "expected min-cut 6.0, got {flow}");
        assert!(g.in_source(0) && g.in_source(1) && !g.in_source(3));

        // 3. Zero-ML Select Subject + GrabCut + Color Guided Filter + Voronoi Decontamination
        let w = 64u32;
        let h = 64u32;
        let mut subj_img = LinearImageF32::new_zeroed(w, h).expect("subj buf");
        for y in 0..h as usize {
            for x in 0..w as usize {
                let dx = x as f32 - 32.0;
                let dy = y as f32 - 32.0;
                let r = dx.hypot(dy);
                subj_img.pixels[y * w as usize + x] = if r <= 14.0 {
                    [0.85, 0.14, 0.06, 1.0] // bright vermilion subject
                } else if r <= 16.0 {
                    [0.25, 0.55, 0.15, 1.0] // green-fringe transition border
                } else {
                    [0.03, 0.04, 0.06, 1.0] // dark obsidian backdrop
                };
            }
        }
        let subj_mask = select_subject_mask(&subj_img);
        assert!(subj_mask[32 * 64 + 32] > 0.7, "subject center should be selected");
        assert!(subj_mask[2 * 64 + 2] < 0.25, "corner backdrop should be unselected");

        let gc_mask = grabcut_rect_mask(&subj_img, [0.2, 0.2, 0.6, 0.6], 4);
        assert!(gc_mask[32 * 64 + 32] > 0.7 && gc_mask[2 * 64 + 2] < 0.2);

        let refined = refine_alpha_matte(&subj_img, &subj_mask, RefineEdgeParams::default());
        assert_eq!(refined.len(), (w * h) as usize);
        let mut decont = subj_img.clone();
        // Force a known semi-transparent green-contaminated fringe pixel at (47, 32)
        let mut test_alpha = vec![0.0_f32; (w * h) as usize];
        for y in 0..64 {
            for x in 0..64 {
                let r = (x as f32 - 32.0).hypot(y as f32 - 32.0);
                test_alpha[y * 64 + x] = if r <= 13.5 {
                    1.0
                } else if r <= 16.0 {
                    0.45
                } else {
                    0.0
                };
            }
        }
        let green_before = decont.pixels[32 * 64 + 47][1];
        decontaminate_colors_voronoi(&mut decont, &test_alpha, 0.9);
        assert!(
            decont.pixels[32 * 64 + 47][0] > decont.pixels[32 * 64 + 47][1]
                && decont.pixels[32 * 64 + 47][1] < green_before,
            "Voronoi decontamination should pull clean subject red into fringe and suppress green halo"
        );

        // 4. Select Sky (blue sky top, dark terrain bottom)
        let mut sky_img = LinearImageF32::new_zeroed(64, 64).expect("sky");
        for y in 0..64 {
            for x in 0..64 {
                sky_img.pixels[y * 64 + x] = if y < 28 {
                    [0.12, 0.34, 0.85, 1.0]
                } else {
                    [0.05, 0.08, 0.03, 1.0]
                };
            }
        }
        let sky_mask = select_sky_mask(&sky_img, 45.0, 40.0);
        assert!(sky_mask[6 * 64 + 32] > 0.75, "top sky should be selected");
        assert!(sky_mask[56 * 64 + 32] < 0.25, "bottom terrain should be unselected");

        // 5. Select Focus Area (left half sharp high-freq checkerboard, right half flat smooth)
        let mut focus_img = LinearImageF32::new_zeroed(64, 64).expect("focus");
        for y in 0..64 {
            for x in 0..64 {
                let v = if x < 32 {
                    if (x + y) % 2 == 0 { 0.85 } else { 0.05 }
                } else {
                    0.35
                };
                focus_img.pixels[y * 64 + x] = [v, v, v, 1.0];
            }
        }
        let focus_mask = select_focus_mask(&focus_img, 0.5, 0.0);
        assert!(focus_mask[32 * 64 + 12] > 0.7, "sharp half should be selected");
        assert!(focus_mask[32 * 64 + 52] < 0.3, "blurred flat half should be unselected");

        // 6. Exact Color-to-Alpha unmixing round-trip `a*Q + (1-a)*C == P`
        let mut c2a_img = LinearImageF32::new_zeroed(2, 1).expect("c2a");
        // White background + 30% black antialiased pixel (sRGB 0.7 -> linear)
        let s70 = crate::darkroom::srgb_to_linear(0.7);
        c2a_img.pixels[0] = [1.0, 1.0, 1.0, 1.0];
        c2a_img.pixels[1] = [s70, s70, s70, 1.0];
        apply_color_to_alpha_f32(&mut c2a_img, Rgba8::new(255, 255, 255, 255), 0.0, 1.0);
        assert!(c2a_img.pixels[0][3] < 1e-4, "key color becomes fully transparent");
        assert!(
            (c2a_img.pixels[1][3] - 0.3).abs() < 0.02 && c2a_img.pixels[1][0] < 0.02,
            "grey on white unmixes to black with ~0.30 alpha, got {:?}",
            c2a_img.pixels[1]
        );
    }

    #[test]
    fn phase2_cascadic_poisson_clone_image_melding_fill_and_seam_carving() {
        // 1. Cascadic Multigrid 3-Sweep SOR Poisson Membrane exact linear-field reconstruction
        let w = 48usize;
        let h = 48usize;
        let mut unknown = vec![false; w * h];
        let mut field = vec![0.0_f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let exact = (x as f32 / (w - 1) as f32) * 0.6 + (y as f32 / (h - 1) as f32) * 0.4;
                if (12..36).contains(&x) && (12..36).contains(&y) {
                    unknown[y * w + x] = true;
                    field[y * w + x] = 0.0;
                } else {
                    field[y * w + x] = exact;
                }
            }
        }
        solve_poisson_membrane(w, h, &unknown, &mut field);
        let center_exact = (24.0 / 47.0) * 0.6 + (24.0 / 47.0) * 0.4;
        assert!(
            (field[24 * w + 24] - center_exact).abs() < 1e-3,
            "Cascadic Multigrid Poisson membrane should match harmonic exact value within 1e-3 (got {} vs {})",
            field[24 * w + 24],
            center_exact
        );

        // 2. Poisson Seamless & Mixed-Gradient Cloning
        let mut dst = LinearImageF32::new_zeroed(48, 48).expect("dst");
        for px in &mut dst.pixels {
            *px = [0.60, 0.55, 0.50, 1.0];
        }
        let mut src = LinearImageF32::new_zeroed(16, 16).expect("src");
        for y in 0..16 {
            for x in 0..16 {
                let peak = if (6..10).contains(&x) && (6..10).contains(&y) { 0.35 } else { 0.10 };
                src.pixels[y * 16 + x] = [peak, peak, peak, 1.0];
            }
        }
        let mut dst_mixed = dst.clone();
        poisson_seamless_clone(&mut dst, &src, 16, 16, false, 0).expect("poisson clone");
        poisson_seamless_clone(&mut dst_mixed, &src, 16, 16, true, 0).expect("mixed clone");
        // Border of pasted dark source patch must smoothly adapt up to dst's ~0.60 luminance!
        assert!(
            (dst.pixels[17 * 48 + 17][0] - 0.60).abs() < 0.08,
            "seamless clone border should adapt to destination lighting, got {}",
            dst.pixels[17 * 48 + 17][0]
        );
        assert!(
            dst.pixels[24 * 48 + 24][0] > dst.pixels[17 * 48 + 17][0] + 0.12,
            "cloned internal feature contrast must be preserved"
        );
        assert!(dst_mixed.pixels[24 * 48 + 24][0] > dst_mixed.pixels[17 * 48 + 17][0] + 0.08);

        // 3. Darabi Image Melding Content-Aware Fill
        let mut fill_img = LinearImageF32::new_zeroed(64, 64).expect("fill");
        for y in 0..64 {
            for x in 0..64 {
                let grad = 0.15 + 0.45 * (x as f32 / 63.0);
                fill_img.pixels[y * 64 + x] = [grad, grad * 0.9, grad * 0.8, 1.0];
            }
        }
        // Paint a bright neon magenta defect in the middle
        for y in 26..38 {
            for x in 26..38 {
                fill_img.pixels[y * 64 + x] = [1.0, 0.0, 1.0, 1.0];
            }
        }
        content_aware_fill_melding(
            &mut fill_img,
            &[InpaintRegion::Rect {
                x: 26,
                y: 26,
                width: 12,
                height: 12,
            }],
            ContentAwareFillOptions {
                color_adaptation: ColorAdaptationLevel::High,
                rotation_adaptation: RotationAdaptationLevel::Low,
                mirror: true,
                scale: false,
                patch_radius: 3,
                iterations: 5,
                seed: 7,
            },
        )
        .expect("image melding fill");
        let center_px = fill_img.pixels[32 * 64 + 32];
        assert!(
            center_px[1] > 0.20 && (center_px[0] - center_px[2]).abs() < 0.25,
            "Image Melding fill should erase magenta defect smoothly, got {center_px:?}"
        );

        // 4. Zero-Copy Incremental DP Seam Carving (shrink AND enlarge on both axes)
        let mut carve_img = LinearImageF32::new_zeroed(64, 48).expect("carve");
        for y in 0..48 {
            for x in 0..64 {
                // High-contrast vertical pillar in x=[26..38], flat background elsewhere
                carve_img.pixels[y * 64 + x] = if (26..38).contains(&x) {
                    if (x + y) % 2 == 0 {
                        [0.9, 0.2, 0.1, 1.0]
                    } else {
                        [0.1, 0.8, 0.9, 1.0]
                    }
                } else {
                    [0.08, 0.08, 0.09, 1.0]
                };
            }
        }
        let shrunk = seam_carve_linear(&carve_img, 44, 40, false, false).expect("seam shrink");
        assert_eq!((shrunk.width, shrunk.height), (44, 40));
        // High-energy textured pillar pixels must survive shrinking!
        let colorful_count = shrunk
            .pixels
            .iter()
            .filter(|p| (p[0] - p[1]).abs() > 0.4)
            .count();
        assert!(
            colorful_count >= 10 * 35,
            "seam carving should remove flat background seams and preserve high-energy object (kept {colorful_count})"
        );
        let enlarged = seam_carve_linear(&shrunk, 58, 46, false, false).expect("seam enlarge");
        assert_eq!((enlarged.width, enlarged.height), (58, 46));
    }

    #[test]
    fn phase2_multiband_pyramid_hdr_focus_stack_11_stack_modes_panorama_and_scancrop() {
        // 1. 7-level Burt-Adelson Multi-Band Pyramid exact reconstruction & halo-free Mertens HDR
        let mut a = LinearImageF32::new_zeroed(64, 64).expect("a");
        let mut b = LinearImageF32::new_zeroed(64, 64).expect("b");
        for y in 0..64 {
            for x in 0..64 {
                let u = x as f32 / 63.0;
                let v = y as f32 / 63.0;
                a.pixels[y * 64 + x] = [0.08 + 0.18 * u, 0.10 + 0.15 * v, 0.12, 1.0];
                b.pixels[y * 64 + x] = [0.45 + 0.35 * u, 0.40 + 0.30 * v, 0.38, 1.0];
            }
        }
        let id_weights = vec![vec![1.0_f32; 64 * 64], vec![0.0_f32; 64 * 64]];
        let recon = blend_multiband_linear(&[a.clone(), b.clone()], &id_weights, Some(5))
            .expect("multiband identity");
        let max_err = recon
            .pixels
            .iter()
            .zip(&a.pixels)
            .map(|(p, q)| (p[0] - q[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_err < 1e-3, "Laplacian pyramid identity reconstruction error {max_err}");

        let hdr = fuse_exposure_bracket_mertens(&[a.clone(), b.clone()]).expect("multiband HDR");
        assert_eq!((hdr.width, hdr.height), (64, 64));

        // 2. Multi-Focus Laplacian Focus Stacking
        let mut f_left = LinearImageF32::new_zeroed(48, 48).expect("fl");
        let mut f_right = LinearImageF32::new_zeroed(48, 48).expect("fr");
        for y in 0..48 {
            for x in 0..48 {
                let chk = if (x / 2 + y / 2) % 2 == 0 { 0.85 } else { 0.05 };
                f_left.pixels[y * 48 + x] = if x < 24 {
                    [chk, chk, chk, 1.0]
                } else {
                    [0.35, 0.35, 0.35, 1.0]
                };
                f_right.pixels[y * 48 + x] = if x >= 24 {
                    [chk, chk, chk, 1.0]
                } else {
                    [0.35, 0.35, 0.35, 1.0]
                };
            }
        }
        let focused = fuse_focus_stack(&[f_left, f_right], 2).expect("focus stack");
        let left_var = (focused.pixels[24 * 48 + 8][0] - focused.pixels[24 * 48 + 10][0]).abs();
        let right_var = (focused.pixels[24 * 48 + 36][0] - focused.pixels[24 * 48 + 38][0]).abs();
        assert!(
            left_var > 0.35 && right_var > 0.35,
            "focus stack must retain sharp detail from BOTH halves (left={left_var}, right={right_var})"
        );

        // 3. All 11 Image Stack Modes (verifying Median tourist removal + Entropy/Kurtosis/etc.)
        let mut stack_frames = Vec::new();
        for k in 0..5 {
            let mut fr = LinearImageF32::new_zeroed(16, 16).expect("stack frame");
            for px in &mut fr.pixels {
                *px = [0.20, 0.30, 0.40, 1.0];
            }
            if k == 2 {
                // Single-frame outlier "tourist" at center
                fr.pixels[8 * 16 + 8] = [0.95, 0.95, 0.95, 1.0];
            }
            stack_frames.push(fr);
        }
        let med = fuse_image_stack(&stack_frames, ImageStackMode::Median).expect("median stack");
        assert!(
            (med.pixels[8 * 16 + 8][0] - 0.20).abs() < 1e-4,
            "Median stack must cleanly erase single-frame outlier"
        );
        for mode in [
            ImageStackMode::Mean,
            ImageStackMode::Minimum,
            ImageStackMode::Maximum,
            ImageStackMode::Range,
            ImageStackMode::Summation,
            ImageStackMode::Variance,
            ImageStackMode::StandardDeviation,
            ImageStackMode::Skewness,
            ImageStackMode::Kurtosis,
            ImageStackMode::Entropy,
        ] {
            let res = fuse_image_stack(&stack_frames, mode).expect("stack mode");
            assert!(res.pixels[8 * 16 + 8][0].is_finite());
        }

        // 4. Panorama Stitching (2 overlapping textured tiles shifted by dx=32, slight exposure diff)
        let mut full_scene = LinearImageF32::new_zeroed(96, 48).expect("pano scene");
        for y in 0..48 {
            for x in 0..96 {
                let pat = (((x * 7 + y * 13) % 19) as f32 / 19.0) * 0.4
                    + if (x % 12 < 4) && (y % 12 < 4) { 0.45 } else { 0.05 };
                full_scene.pixels[y * 96 + x] = [pat, pat * 0.8 + 0.1, 0.2 + pat * 0.5, 1.0];
            }
        }
        let tile1 = crate::darkroom::crop_linear_f32(&full_scene, 0, 0, 64, 48).expect("t1");
        let mut tile2 = crate::darkroom::crop_linear_f32(&full_scene, 32, 0, 64, 48).expect("t2");
        for p in &mut tile2.pixels {
            p[0] *= 0.85;
            p[1] *= 0.85;
            p[2] *= 0.85;
        }
        let pano = stitch_panorama(&[tile1, tile2], PanoramaLayout::Auto).expect("pano stitch");
        assert!(
            pano.width >= 88 && pano.width <= 104 && pano.height >= 44,
            "stitched panorama should align ~96x48 canvas, got {}x{}",
            pano.width,
            pano.height
        );

        // 5. Auto Scan-Crop & Straighten (14-degree rotated photo on bright scanner lid)
        let mut scan = LinearImageF32::new_zeroed(128, 128).expect("scan");
        for px in &mut scan.pixels {
            *px = [0.95, 0.95, 0.95, 1.0];
        }
        let (sa, ca) = 14.0_f32.to_radians().sin_cos();
        for y in 0..128 {
            for x in 0..128 {
                let dx = x as f32 - 64.0;
                let dy = y as f32 - 64.0;
                let lx = dx * ca + dy * sa;
                let ly = -dx * sa + dy * ca;
                if lx.abs() <= 32.0 && ly.abs() <= 20.0 {
                    scan.pixels[y * 128 + x] = [0.15, 0.22, 0.45, 1.0];
                }
            }
        }
        let (cropped, found) = auto_scan_crop(&scan).expect("auto scan crop");
        let photo = found.expect("should detect rotated photo on flatbed scan");
        assert!(
            (photo.angle_deg.abs() - 14.0).abs() < 4.5,
            "detected scan angle should be near 14 deg, got {:.2}",
            photo.angle_deg
        );
        assert!(
            cropped.width >= 52 && cropped.width <= 76 && cropped.height >= 32 && cropped.height <= 50,
            "cropped upright photo should be ~64x40, got {}x{}",
            cropped.width,
            cropped.height
        );
    }

    #[test]
    fn phase2_photo_op_pipeline_smart_masks_and_json_roundtrip() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let mut img = LinearImageF32::new_zeroed(48, 48).expect("img");
        for y in 0..48 {
            for x in 0..48 {
                let r = (x as f32 - 24.0).hypot(y as f32 - 24.0);
                img.pixels[y * 48 + x] = if r < 11.0 {
                    [0.82, 0.25, 0.12, 1.0]
                } else {
                    [0.05, 0.06, 0.08, 1.0]
                };
            }
        }
        let ops_json = serde_json::json!([
            {
                "op": "masked_adjust",
                "mask": { "layers": [{ "kind": "subject" }] },
                "ops": [{ "op": "adjust", "exposure": 0.4 }]
            },
            {
                "op": "smart_cutout",
                "mode": "subject",
                "replace_background": "#141417"
            },
            {
                "op": "seam_carve",
                "width": 40,
                "height": 40,
                "protect_subject": false,
                "protect_skin": false
            }
        ]);
        let ops: Vec<PhotoOp> = serde_json::from_value(ops_json).expect("deserialize Phase 2 ops");
        let (out, rcpt) = apply_photo_pipeline_f32(img, &ops, theme).expect("Phase 2 pipeline");
        assert_eq!((out.width, out.height), (40, 40));
        assert_eq!(rcpt.ops_applied, 3);
    }

    #[test]
    fn phase3_layer_document_blend_if_groups_and_2d_edt_styles() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        // Build a centered opaque disc raster layer to exercise DropShadow, OuterGlow, 2D EDT Stroke,
        // BevelEmboss, Blend-If split fade, isolated Group, and non-destructive Adjustment Layer!
        let mut badge = RgbaImage::new_solid(40, 40, Rgba8::new(0, 0, 0, 0)).expect("badge");
        for y in 0..40 {
            for x in 0..40 {
                let r = (x as f32 - 20.0).hypot(y as f32 - 20.0);
                if r <= 12.0 {
                    let off = (y * 40 + x) * 4;
                    badge.pixels[off] = 234;
                    badge.pixels[off + 1] = 88;
                    badge.pixels[off + 2] = 41;
                    badge.pixels[off + 3] = 255;
                }
            }
        }
        let doc = PhotoDocumentSpec {
            width: 80,
            height: 80,
            background: Some("#101014".into()),
            layers: vec![
                PhotoLayerNode::SolidFill {
                    id: "grad_bg".into(),
                    name: "Bright Band".into(),
                    color: "#e8e8ee".into(),
                    opacity: 1.0,
                    fill_opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    mask: Some(MaskSpec {
                        layers: vec![MaskLayerSpec {
                            shape: MaskShapeSpec::Rect {
                                x: 0.5,
                                y: 0.0,
                                width: 0.5,
                                height: 1.0,
                            },
                            combine: MaskCombineOp::Add,
                            invert: false,
                            opacity: 1.0,
                        }],
                        ..Default::default()
                    }),
                    blend_if: BlendIfSpec::default(),
                    styles: Vec::new(),
                },
                // Blend-If layer restricted to dark underlying pixels (`underlying white_max = 0.45`):
                // should tint the dark left half blue while leaving the bright right half untouched!
                PhotoLayerNode::SolidFill {
                    id: "blend_if_tint".into(),
                    name: "Shadow Tint".into(),
                    color: "#2060ff".into(),
                    opacity: 1.0,
                    fill_opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    mask: None,
                    blend_if: BlendIfSpec {
                        channel: BlendIfChannel::Gray,
                        this_layer: BlendIfRange::default(),
                        underlying_layer: BlendIfRange {
                            black_min: 0.0,
                            black_max: 0.0,
                            white_min: 0.25,
                            white_max: 0.45,
                        },
                    },
                    styles: Vec::new(),
                },
                PhotoLayerNode::Group {
                    id: "styled_group".into(),
                    name: "Badge Group".into(),
                    pass_through: false,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    mask: None,
                    blend_if: BlendIfSpec::default(),
                    styles: vec![
                        LayerStyleEffect::DropShadow {
                            color: "#000000".into(),
                            opacity: 0.7,
                            angle_deg: 45.0,
                            distance_px: 6.0,
                            spread_px: 1.0,
                            size_px: 4.0,
                            blend_mode: BlendMode::Multiply,
                        },
                        LayerStyleEffect::Stroke {
                            color: "#ffffff".into(),
                            opacity: 1.0,
                            size_px: 3.0,
                            position: StrokePosition::Outside,
                            blend_mode: BlendMode::Normal,
                        },
                        LayerStyleEffect::BevelEmboss {
                            depth: 1.4,
                            size_px: 5.0,
                            angle_deg: 135.0,
                            altitude_deg: 35.0,
                            highlight_color: "#ffffff".into(),
                            shadow_color: "#000000".into(),
                            highlight_opacity: 0.75,
                            shadow_opacity: 0.65,
                        },
                    ],
                    children: vec![PhotoLayerNode::Raster {
                        id: "disc".into(),
                        name: "Disc".into(),
                        image_path: None,
                        inline_rgba: Some(badge),
                        x: 20,
                        y: 20,
                        opacity: 1.0,
                        fill_opacity: 1.0,
                        blend_mode: BlendMode::Normal,
                        visible: true,
                        mask: None,
                        blend_if: BlendIfSpec::default(),
                        styles: Vec::new(),
                        smart_filters: vec![PhotoOp::Adjust {
                            exposure: 0.1,
                            brightness: 0.0,
                            contrast: 0.0,
                            saturation: 0.0,
                            vibrance: 0.0,
                            temperature: 0.0,
                            tint: 0.0,
                            gamma: 1.0,
                            hue_deg: 0.0,
                        }],
                    }],
                },
                PhotoLayerNode::Adjustment {
                    id: "master_adj".into(),
                    name: "Master Grade".into(),
                    ops: vec![PhotoOp::Adjust {
                        exposure: 0.05,
                        brightness: 0.0,
                        contrast: 0.05,
                        saturation: 0.0,
                        vibrance: 0.0,
                        temperature: 0.0,
                        tint: 0.0,
                        gamma: 1.0,
                        hue_deg: 0.0,
                    }],
                    opacity: 0.8,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    mask: None,
                    blend_if: BlendIfSpec::default(),
                },
            ],
        };
        let rendered = render_photo_document(&doc, theme).expect("render photo document");
        assert_eq!((rendered.width, rendered.height), (80, 80));
        // Dark left corner should have picked up blue Blend-If tint
        let left_px = rendered.pixels[6 * 80 + 6];
        assert!(
            left_px[2] > left_px[0] * 2.0,
            "Blend-If should tint dark left background blue, got {left_px:?}"
        );
        // Bright right corner should stay neutral bright (protected by underlying white_max=0.45!)
        let right_px = rendered.pixels[6 * 80 + 74];
        assert!(
            (right_px[0] - right_px[2]).abs() < 0.08 && right_px[0] > 0.6,
            "Blend-If should protect bright right half from blue tint, got {right_px:?}"
        );
        // Outside 2D EDT white stroke right around disc edge at (40, 26) (center is 40,40, r=12 -> edge y=28, stroke y=26)
        let stroke_px = rendered.pixels[26 * 80 + 40];
        assert!(
            stroke_px[0] > 0.75 && stroke_px[1] > 0.75 && stroke_px[2] > 0.75,
            "2D EDT outside white stroke should appear at 2px outside disc edge, got {stroke_px:?}"
        );
    }

    #[test]
    fn phase3_liquify_arap_puppet_perspective_relight_and_blur_gallery() {
        let mut grid = LinearImageF32::new_zeroed(64, 64).expect("grid");
        for y in 0..64 {
            for x in 0..64 {
                let stripe = if (x / 4 + y / 4) % 2 == 0 { 0.8 } else { 0.1 };
                grid.pixels[y * 64 + x] = [stripe, 0.25 + 0.5 * (x as f32 / 63.0), 0.35, 1.0];
            }
        }

        // 1. Liquify ForwardWarp + Bloat + Freeze mask
        let liq = apply_liquify_linear(
            &grid,
            &[
                LiquifyStroke {
                    tool: LiquifyTool::Freeze,
                    size: 20.0,
                    density: 80.0,
                    pressure: 100.0,
                    points: vec![[8.0, 8.0]],
                },
                LiquifyStroke {
                    tool: LiquifyTool::ForwardWarp,
                    size: 32.0,
                    density: 60.0,
                    pressure: 100.0,
                    points: vec![[24.0, 32.0], [42.0, 32.0]],
                },
                LiquifyStroke {
                    tool: LiquifyTool::Bloat,
                    size: 24.0,
                    density: 50.0,
                    pressure: 80.0,
                    points: vec![[32.0, 32.0]],
                },
            ],
        )
        .expect("liquify");
        assert_eq!((liq.width, liq.height), (64, 64));
        // Frozen corner stays identical while center warps
        assert!((liq.pixels[8 * 64 + 8][0] - grid.pixels[8 * 64 + 8][0]).abs() < 1e-4);
        let diff_center: f32 = liq
            .pixels
            .iter()
            .zip(&grid.pixels)
            .map(|(a, b)| (a[0] - b[0]).abs())
            .sum();
        assert!(diff_center > 5.0, "Liquify strokes must measurably displace pixels");

        // 2. ARAP Puppet Warp (Rigid + Normal)
        let puppet = apply_puppet_warp_linear(
            &grid,
            &PuppetWarpSpec {
                pins: vec![
                    PuppetPin {
                        src: [12.0, 32.0],
                        dst: [12.0, 32.0],
                        depth: 0,
                    },
                    PuppetPin {
                        src: [52.0, 32.0],
                        dst: [50.0, 20.0],
                        depth: 1,
                    },
                ],
                mode: PuppetMode::Rigid,
                grid_steps: 10,
            },
        )
        .expect("puppet warp");
        assert_eq!((puppet.width, puppet.height), (64, 64));
        let non_empty = puppet.pixels.iter().filter(|p| p[3] > 0.5).count();
        assert!(non_empty > 2000, "ARAP puppet mesh must rasterize smoothly");

        // 3. Multi-plane Perspective Warp (2 planes sharing vertical center edge x=32)
        let persp = apply_perspective_warp_linear(
            &grid,
            &[
                PerspectivePlane {
                    src: [[0.0, 0.0], [32.0, 0.0], [32.0, 64.0], [0.0, 64.0]],
                    dst: [[4.0, 6.0], [32.0, 0.0], [32.0, 64.0], [4.0, 58.0]],
                },
                PerspectivePlane {
                    src: [[32.0, 0.0], [64.0, 0.0], [64.0, 64.0], [32.0, 64.0]],
                    dst: [[32.0, 0.0], [60.0, 6.0], [60.0, 58.0], [32.0, 64.0]],
                },
            ],
        )
        .expect("perspective warp");
        assert_eq!((persp.width, persp.height), (64, 64));

        // 4. Retinex 3D Relighting (directional warm key from right vs left shifts shading)
        let mut sphere = LinearImageF32::new_zeroed(64, 64).expect("sphere");
        for y in 0..64 {
            for x in 0..64 {
                let r = ((x as f32 - 32.0).hypot(y as f32 - 32.0) / 26.0).min(1.0);
                let lum = (1.0 - r * r).max(0.05) * 0.6;
                sphere.pixels[y * 64 + x] = [lum, lum, lum, 1.0];
            }
        }
        let mut lit_right = sphere.clone();
        apply_relight_3d_linear(
            &mut lit_right,
            Relight3DSpec {
                angle_deg: 0.0, // lamp on right
                elevation_deg: 35.0,
                intensity: 140.0,
                ambient: 20.0,
                warmth: 40.0,
                softness: 30.0,
            },
        );
        assert!(
            lit_right.pixels[32 * 64 + 44][0] > lit_right.pixels[32 * 64 + 20][0],
            "Right-side 3D lamp should illuminate right slope brighter than left slope"
        );
        assert!(
            lit_right.pixels[32 * 64 + 44][0] > lit_right.pixels[32 * 64 + 44][2],
            "Positive warmth should tint illuminated side warm"
        );

        // 5. Blur Gallery (Tilt-Shift, Iris Blur, Spin Blur, Field Blur)
        for spec in [
            BlurGallerySpec::TiltShift {
                focus_y: 0.5,
                band_height: 0.25,
                transition: 0.2,
                angle_deg: 0.0,
                radius_px: 8.0,
                bokeh_boost: 0.4,
            },
            BlurGallerySpec::IrisBlur {
                cx: 0.5,
                cy: 0.5,
                rx: 0.3,
                ry: 0.3,
                rotation_deg: 0.0,
                feather: 0.4,
                radius_px: 8.0,
                bokeh_boost: 0.4,
            },
            BlurGallerySpec::SpinBlur {
                cx: 0.5,
                cy: 0.5,
                rx: 0.4,
                ry: 0.4,
                rotation_deg: 0.0,
                feather: 0.3,
                angle_deg: 20.0,
            },
            BlurGallerySpec::FieldBlur {
                pins: vec![
                    FieldBlurPin {
                        x: 0.2,
                        y: 0.5,
                        radius_px: 0.0,
                    },
                    FieldBlurPin {
                        x: 0.8,
                        y: 0.5,
                        radius_px: 10.0,
                    },
                ],
                bokeh_boost: 0.3,
            },
        ] {
            let blurred = apply_blur_gallery_linear(&grid, &spec).expect("blur gallery");
            assert_eq!((blurred.width, blurred.height), (64, 64));
        }
    }

    #[test]
    fn phase3_bilateral_shadows_highlights_retouch_faces_and_dng_bayer_mhc_ahd() {
        // 1. Durand-Dorsey Bilateral-Grid Shadows/Highlights lifts deep shadows without blowing highlights
        let mut sh_img = LinearImageF32::new_zeroed(48, 48).expect("sh");
        for y in 0..48 {
            for x in 0..48 {
                sh_img.pixels[y * 48 + x] = if x < 24 {
                    [0.02, 0.025, 0.03, 1.0] // deep shadow half
                } else {
                    [0.85, 0.82, 0.78, 1.0] // bright highlight half
                };
            }
        }
        let sh_before_dark = sh_img.pixels[24 * 48 + 8][0];
        let sh_before_bright = sh_img.pixels[24 * 48 + 40][0];
        apply_shadows_highlights_bilateral(
            &mut sh_img,
            ShadowsHighlightsBilateralSpec {
                shadow_amount: 65.0,
                shadow_tone: 50.0,
                shadow_radius: 16.0,
                highlight_amount: 55.0,
                highlight_tone: 50.0,
                highlight_radius: 16.0,
                color: 15.0,
                midtone: 0.0,
            },
        );
        assert!(
            sh_img.pixels[24 * 48 + 8][0] > sh_before_dark * 2.0,
            "Bilateral S/H should substantially lift shadow half"
        );
        assert!(
            sh_img.pixels[24 * 48 + 40][0] < sh_before_bright * 0.85,
            "Bilateral S/H should recover highlight half"
        );

        // 2. Protect-Tones Dodge / Burn / Sponge
        let mut ret = LinearImageF32::new_zeroed(32, 32).expect("retouch");
        ret.pixels.fill([0.35, 0.12, 0.05, 1.0]);
        let before_l = ret.pixels[16 * 32 + 16][0];
        apply_retouch_strokes_linear(
            &mut ret,
            &[
                RetouchStroke {
                    tool: RetouchTool::Dodge,
                    range: RetouchToneRange::Midtones,
                    exposure: 75.0,
                    size: 16.0,
                    hardness: 30.0,
                    protect_tones: true,
                    points: vec![[16.0, 16.0]],
                },
                RetouchStroke {
                    tool: RetouchTool::SpongeDesaturate,
                    range: RetouchToneRange::Midtones,
                    exposure: 60.0,
                    size: 12.0,
                    hardness: 50.0,
                    protect_tones: true,
                    points: vec![[4.0, 4.0]],
                },
            ],
        );
        assert!(ret.pixels[16 * 32 + 16][0] > before_l * 1.15, "Dodge must brighten dab center");
        let corner = ret.pixels[4 * 32 + 4];
        assert!(
            (corner[0] - corner[2]) < (0.35 - 0.05) * 0.7,
            "SpongeDesaturate must reduce chroma at corner"
        );

        // 3. Offline Pure-Rust Face & 5-Landmark Detector (synthetic portrait face with eyes + mouth)
        let mut face_img = LinearImageF32::new_zeroed(96, 96).expect("face");
        face_img.pixels.fill([0.04, 0.06, 0.12, 1.0]); // dark cool studio backdrop
        for y in 20..76 {
            for x in 20..76 {
                let fx = (x - 20) as f32 / 56.0;
                let fy = (y - 20) as f32 / 56.0;
                // Warm natural skin base inside oval
                let mut px = [0.58, 0.34, 0.22, 1.0];
                // Dark left & right eye sockets around fy=0.36
                if (fy - 0.36).abs() < 0.08 && ((fx - 0.30).abs() < 0.10 || (fx - 0.70).abs() < 0.10) {
                    px = [0.06, 0.04, 0.03, 1.0];
                }
                // Darker mouth crease around fy=0.78
                if (fy - 0.78).abs() < 0.06 && (fx - 0.50).abs() < 0.18 {
                    px = [0.16, 0.07, 0.06, 1.0];
                }
                face_img.pixels[y * 96 + x] = px;
            }
        }
        let faces = detect_faces_linear(&face_img, 0.55);
        assert!(
            !faces.is_empty(),
            "Offline face detector should detect synthetic portrait face with eyes & mouth"
        );
        let f0 = faces[0];
        assert!(f0.score >= 0.55 && f0.rect[2] >= 20.0 && f0.landmarks[0][0] < f0.landmarks[1][0]);

        // 4. Pure-Rust DNG/RAW Bayer Encode + Auto-Decode (`decode_image_linear_f32`) + MHC & AHD
        let (rw, rh) = (32u32, 32u32);
        let mut cfa_u16 = vec![0u16; (rw * rh) as usize];
        // Encode a clean warm-orange surface (R=0.75, G=0.35, B=0.12) in RGGB Bayer sensor mosaic
        for y in 0..rh as usize {
            for x in 0..rw as usize {
                let val = match BayerPattern::Rggb.color_at(x, y) {
                    0 => 0.75_f32,
                    1 => 0.35_f32,
                    _ => 0.12_f32,
                };
                cfa_u16[y * rw as usize + x] = (val * 65535.0).round() as u16;
            }
        }
        let dng_bytes = encode_bayer_dng_u16(&cfa_u16, rw, rh, BayerPattern::Rggb, [1.0, 1.0, 1.0])
            .expect("encode synthetic DNG");
        assert!(is_raw_dng_tiff(&dng_bytes), "is_raw_dng_tiff must recognize Bayer DNG");

        // Auto-routing through `decode_image_linear_f32` (default AHD) + explicit MHC check!
        let dev_ahd = decode_image_linear_f32(&dng_bytes).expect("auto decode DNG via AHD");
        let dev_mhc = decode_raw_dng_linear(
            &dng_bytes,
            RawDevelopOptions {
                demosaic: DemosaicMethod::Mhc,
                exposure_ev: 0.0,
                wb_gains: None,
            },
        )
        .expect("decode DNG via MHC");
        let c_ahd = dev_ahd.pixels[16 * 32 + 16];
        let c_mhc = dev_mhc.pixels[16 * 32 + 16];
        assert!(
            (c_ahd[0] - 0.75).abs() < 0.02
                && (c_ahd[1] - 0.35).abs() < 0.02
                && (c_ahd[2] - 0.12).abs() < 0.02,
            "AHD Bayer demosaic should recover exact RGB (0.75, 0.35, 0.12), got {c_ahd:?}"
        );
        assert!(
            (c_mhc[0] - 0.75).abs() < 0.02
                && (c_mhc[1] - 0.35).abs() < 0.02
                && (c_mhc[2] - 0.12).abs() < 0.02,
            "MHC 5x5 Bayer demosaic should recover exact RGB (0.75, 0.35, 0.12), got {c_mhc:?}"
        );
    }

    #[test]
    fn phase4_motion_tracking_planar_quad_warp_stabilizer_and_tracked_power_window() {
        // Synthesize a high-corner-energy checkerboard + circle texture shifted by known sub-pixel camera jitter
        let (w, h) = (96usize, 96usize);
        let render_shifted = |ox: f32, oy: f32| -> LinearImageF32 {
            let mut img = LinearImageF32::new_zeroed(w as u32, h as u32).expect("frame");
            for y in 0..h {
                for x in 0..w {
                    let sx = x as f32 - ox;
                    let sy = y as f32 - oy;
                    let gx = (sx * 0.45).sin();
                    let gy = (sy * 0.45).cos();
                    let pat = (gx * gy * 0.5 + 0.5).clamp(0.0, 1.0);
                    let r = ((sx - 48.0).hypot(sy - 48.0) - 22.0).abs();
                    let ring = (1.0 - (r / 4.0).clamp(0.0, 1.0)) * 0.4;
                    let v = (0.12 + 0.55 * pat + ring).clamp(0.0, 1.0);
                    img.pixels[y * w + x] = [v, v * 0.88, v * 0.72, 1.0];
                }
            }
            img
        };

        // 1. Shi–Tomasi + 4-level Pyramidal LK + Forward–Backward + Umeyama 2D Translation Tracking
        let f0 = render_shifted(0.0, 0.0);
        let f1 = render_shifted(3.5, -2.0);
        let f2 = render_shifted(7.0, -4.0);
        let tfs = track_motion_2d(&[f0.clone(), f1.clone(), f2.clone()], None, MotionTrackMethod::Position);
        assert_eq!(tfs.len(), 2);
        assert!(
            (tfs[0].tx - 3.5).abs() < 0.7 && (tfs[0].ty + 2.0).abs() < 0.7,
            "LK + Umeyama tracker should measure (+3.5, -2.0) px shift, got ({:.2}, {:.2})",
            tfs[0].tx,
            tfs[0].ty
        );

        // 2. 4-Corner Planar DLT Homography Tracking
        let quad0 = [[28.0_f32, 28.0], [68.0, 28.0], [68.0, 68.0], [28.0, 68.0]];
        let quads = track_planar_quad(&[f0.clone(), f1.clone()], quad0);
        assert_eq!(quads.len(), 2);
        let mean_dx: f32 = (0..4).map(|k| quads[1][k][0] - quad0[k][0]).sum::<f32>() * 0.25;
        let mean_dy: f32 = (0..4).map(|k| quads[1][k][1] - quad0[k][1]).sum::<f32>() * 0.25;
        assert!(
            (mean_dx - 3.5).abs() < 1.0 && (mean_dy + 2.0).abs() < 1.0,
            "Planar 4-corner tracker should shift quad by ~(3.5, -2.0), got ({mean_dx:.2}, {mean_dy:.2})"
        );

        // 3. Warp Stabilizer: alternating camera shake reduced cleanly in AutoScale & SynthesizeEdges modes
        let jitter_offsets = [
            (0.0_f32, 0.0_f32),
            (4.0, -3.0),
            (-3.5, 3.0),
            (3.5, -2.5),
            (-3.0, 2.5),
            (3.0, -2.0),
            (0.0, 0.0),
        ];
        let shaky: Vec<LinearImageF32> = jitter_offsets
            .iter()
            .map(|&(dx, dy)| render_shifted(dx, dy))
            .collect();
        let raw_tfs = track_motion_2d(&shaky, None, MotionTrackMethod::Position);
        let raw_energy: f64 = raw_tfs.iter().map(|t| t.tx.hypot(t.ty)).sum();

        let (stab_auto, zoom) = stabilize_frames_warp(
            &shaky,
            WarpStabilizeSpec {
                smoothness: 75.0,
                edge_mode: StabilizeEdgeMode::AutoScale,
                max_zoom: 1.25,
            },
        )
        .expect("stabilize auto scale");
        assert_eq!(stab_auto.len(), shaky.len());
        assert!((1.0..=1.25).contains(&zoom));
        let stab_tfs = track_motion_2d(&stab_auto, None, MotionTrackMethod::Position);
        let stab_energy: f64 = stab_tfs.iter().map(|t| t.tx.hypot(t.ty)).sum();
        assert!(
            stab_energy < raw_energy * 0.55,
            "Warp stabilizer must substantially reduce shake energy (raw={raw_energy:.2}, stab={stab_energy:.2})"
        );

        let (stab_synth, synth_zoom) = stabilize_frames_warp(
            &shaky,
            WarpStabilizeSpec {
                smoothness: 70.0,
                edge_mode: StabilizeEdgeMode::SynthesizeEdges,
                max_zoom: 1.25,
            },
        )
        .expect("stabilize synthesize edges");
        assert_eq!(stab_synth.len(), shaky.len());
        assert!((synth_zoom - 1.0).abs() < 1e-4, "SynthesizeEdges must keep zoom=1.0");

        // 4. Tracked Animated Bézier Power Window propagation + feathered rasterization
        let init_verts = vec![
            BezierVertex { pt: [32.0, 32.0], handle_in: [0.0, 0.0], handle_out: [0.0, 0.0] },
            BezierVertex { pt: [60.0, 32.0], handle_in: [0.0, 0.0], handle_out: [0.0, 0.0] },
            BezierVertex { pt: [60.0, 60.0], handle_in: [0.0, 0.0], handle_out: [0.0, 0.0] },
            BezierVertex { pt: [32.0, 60.0], handle_in: [0.0, 0.0], handle_out: [0.0, 0.0] },
        ];
        let pw = propagate_power_window_track(
            &[f0, f1, f2],
            &init_verts,
            24,
            MotionTrackMethod::Position,
        );
        assert_eq!(pw.keyframes.len(), 3);
        let shifted_cx: f32 = pw.keyframes[2].vertices.iter().map(|v| v.pt[0]).sum::<f32>() * 0.25;
        assert!(
            shifted_cx > 50.0,
            "Tracked power window centroid X should follow +7px motion from 46 -> ~53, got {shifted_cx:.2}"
        );
        let mask_t0 = rasterize_power_window_mask(&pw, 96, 96, 0.0);
        assert!(mask_t0[46 * 96 + 46] > 0.95, "Power window interior must be opaque");
        assert!(mask_t0[4 * 96 + 4] < 0.05, "Power window exterior must be zero");
    }

    #[test]
    fn phase4_speed_ramp_media_keyframes_nested_multicam_proxy_edl_and_fcpxml() {
        // 1. Smooth Bézier Speed-Ramp exact Simpson integration
        let ramp = SpeedRampCurve {
            nodes: vec![
                SpeedRampNode { timeline_sec: 0.0, speed: 1.0 },
                SpeedRampNode { timeline_sec: 2.0, speed: 3.0 },
                SpeedRampNode { timeline_sec: 4.0, speed: 1.0 },
            ],
        };
        let s1 = ramp.source_time_at(1.0);
        let s2 = ramp.source_time_at(2.0);
        let s4 = ramp.source_time_at(4.0);
        // Symmetric smoothstep 1 -> 3 over [0,2] integrates to exact mean 2.0 * 2.0 = 4.0;
        // and 3 -> 1 over [2,4] also integrates to 4.0, total = 8.0!
        assert!((s2 - 4.0).abs() < 1e-4, "Simpson integral over [0,2] must be 4.0, got {s2}");
        assert!((s4 - 8.0).abs() < 1e-4, "Simpson integral over [0,4] must be 8.0, got {s4}");
        assert!(s1 > 1.0 && s1 < s2 && s2 < s4, "Source time must be strictly monotonic");

        // 2. Media-time Keyframes (stay locked to source timestamp across speed ramps)
        let kf_track = MediaKeyframeTrack {
            param: "exposure".into(),
            keyframes: vec![
                MediaKeyframe { media_sec: 0.0, value: 0.0, interp: MediaKeyInterp::Linear },
                MediaKeyframe { media_sec: 4.0, value: 2.0, interp: MediaKeyInterp::EaseInOut },
                MediaKeyframe { media_sec: 8.0, value: 0.0, interp: MediaKeyInterp::Hold },
            ],
        };
        assert!((kf_track.eval_at_media_time(2.0).expect("mid") - 1.0).abs() < 1e-4);
        assert!((kf_track.eval_at_media_time(6.0).expect("ease mid") - 1.0).abs() < 1e-4);

        // 3. Multicam compilation + Nested sequence flattening + Proxy fallback
        let angles = vec![
            MulticamAngle { id: "camA".into(), path: "/tmp/a.mp4".into(), sync_offset_sec: 0.0, grade: None },
            MulticamAngle { id: "camB".into(), path: "/tmp/b.mp4".into(), sync_offset_sec: 1.5, grade: None },
        ];
        let switches = vec![
            MulticamSwitch { timeline_sec: 0.0, angle_id: "camA".into(), transition_in: NleTransitionKind::Cut, transition_sec: None },
            MulticamSwitch { timeline_sec: 3.0, angle_id: "camB".into(), transition_in: NleTransitionKind::Crossfade, transition_sec: Some(0.5) },
        ];
        let mc_clips = compile_multicam_to_nle_clips(&angles, &switches, 7.0).expect("compile multicam");
        assert_eq!(mc_clips.len(), 2);
        assert!((mc_clips[1].start_sec.expect("camB start") - 4.5).abs() < 1e-4);
        assert!((mc_clips[1].duration_sec.expect("camB dur") - 4.0).abs() < 1e-4);

        let nested = NleEditSpec {
            title: Some("Inner".into()),
            fps: Some(24),
            clips: mc_clips.clone(),
            grade: Some(NleColorGrade { exposure: Some(0.3), ..Default::default() }),
            ..Default::default()
        };
        let flat = flatten_nested_sequence(&nested, Some(5.0));
        assert_eq!(flat.len(), 2);
        assert!((flat[1].duration_sec.expect("clamped") - 2.0).abs() < 1e-4);
        assert!(flat[0].grade.is_some(), "Flattened nested clips inherit nested grade");
        assert_eq!(
            resolve_proxy_path("/nonexistent/shot.mp4", ProxyPolicy::PreferProxyIfPresent),
            "/nonexistent/shot.mp4"
        );

        // 4. Bidirectional CMX 3600 EDL Round-Trip
        let mut full_spec = NleEditSpec {
            title: Some("ZENKO REEL".into()),
            width: Some(1920),
            height: Some(1080),
            fps: Some(24),
            clips: mc_clips,
            tracks: vec![NleVideoTrack {
                id: "V2".into(),
                clips: vec![NleClip {
                    path: "/tmp/overlay_broll.mp4".into(),
                    timeline_start_sec: Some(1.0),
                    start_sec: Some(0.0),
                    duration_sec: Some(2.5),
                    ..Default::default()
                }],
                opacity: 0.85,
                blend_mode: BlendMode::Screen,
                visible: true,
                muted: false,
            }],
            ..Default::default()
        };
        let edl = export_nle_to_edl(&full_spec);
        assert!(edl.contains("TITLE: ZENKO REEL") && edl.contains("FCM: NON-DROP FRAME"));
        assert!(edl.contains("* FROM CLIP NAME: MC:camA") && edl.contains("* SOURCE FILE: /tmp/a.mp4"));
        let edl_back = import_edl_to_nle_spec(&edl, 24).expect("import EDL");
        assert_eq!(edl_back.clips.len(), 2);
        assert_eq!(edl_back.clips[0].path, "/tmp/a.mp4");
        assert_eq!(edl_back.clips[1].path, "/tmp/b.mp4");
        assert!(matches!(edl_back.clips[1].transition_in, NleTransitionKind::Crossfade));

        // 5. Bidirectional FCPXML 1.11 Round-Trip (multi-lane V1 + V2!)
        full_spec.clips[0].label = Some("Intro".into());
        let fcpxml = export_nle_to_fcpxml(&full_spec).expect("export FCPXML");
        assert!(fcpxml.contains("<fcpxml version=\"1.11\">") && fcpxml.contains("lane=\"1\""));
        let fcp_back = import_fcpxml_to_nle_spec(&fcpxml).expect("import FCPXML");
        assert_eq!(fcp_back.clips.len(), 2);
        assert_eq!(fcp_back.clips[0].path, "/tmp/a.mp4");
        assert_eq!(fcp_back.tracks.len(), 1, "FCPXML lane=1 must round-trip into V2 track");
        assert_eq!(fcp_back.tracks[0].clips[0].path, "/tmp/overlay_broll.mp4");
    }

    #[test]
    fn phase4_hsl_secondary_light_wrap_bt2390_hdr_and_audio_pdc_automation_fx() {
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));

        // 1. HSL Secondary Qualifier: shift saturated RED half toward GREEN while leaving BLUE half untouched!
        let mut split = LinearImageF32::new_zeroed(32, 16).expect("split");
        for y in 0..16 {
            for x in 0..32 {
                split.pixels[y * 32 + x] = if x < 16 {
                    [0.85, 0.04, 0.04, 1.0]
                } else {
                    [0.04, 0.08, 0.85, 1.0]
                };
            }
        }
        let hsl_out = apply_cinema_fx_op_linear(
            split.clone(),
            &CinemaFxOp::HslSecondary {
                hue_center_deg: 0.0,
                hue_width_deg: 35.0,
                sat_min: 0.2,
                sat_max: 1.0,
                luma_min: 0.0,
                luma_max: 1.0,
                feather: 0.15,
                denoise_radius: 1,
                hue_shift_deg: 120.0,
                sat_scale: 1.0,
                luma_gain: 1.0,
                temperature: 0.0,
                invert: false,
            },
            theme,
            0.0,
        )
        .expect("hsl secondary");
        let red_shifted = hsl_out.pixels[8 * 32 + 4];
        let blue_untouched = hsl_out.pixels[8 * 32 + 26];
        assert!(
            red_shifted[1] > red_shifted[0] * 2.0,
            "HslSecondary +120 deg hue shift should turn red pixel green, got {red_shifted:?}"
        );
        assert!(
            blue_untouched[2] > 0.75 && blue_untouched[0] < 0.1,
            "HslSecondary targeting red must leave blue untouched, got {blue_untouched:?}"
        );

        // 2. LightWrap: bright warm backlight must spill onto foreground alpha edge interior
        let mut keyed = LinearImageF32::new_zeroed(48, 48).expect("keyed");
        keyed.pixels.fill([0.0, 0.0, 0.0, 0.0]);
        for y in 8..40 {
            for x in 8..40 {
                keyed.pixels[y * 48 + x] = [0.05, 0.05, 0.05, 1.0];
            }
        }
        let wrapped = apply_cinema_fx_op_linear(
            keyed,
            &CinemaFxOp::LightWrap {
                radius_px: 3.0,
                intensity: 0.8,
                bg_color: "#ffffff".into(),
                desaturate: 0.0,
            },
            theme,
            0.0,
        )
        .expect("light wrap");
        assert!(
            wrapped.pixels[8 * 48 + 24][0] > wrapped.pixels[24 * 48 + 24][0] + 0.15,
            "LightWrap must illuminate foreground silhouette rim stronger than deep core (rim={:.3}, core={:.3})",
            wrapped.pixels[8 * 48 + 24][0],
            wrapped.pixels[24 * 48 + 24][0]
        );

        // 3. ITU-R BT.2390 EETF HDR -> SDR Cinema Tone Mapping
        let peak_out = bt2390_eetf_nits(1000.0, 1000.0, 203.0);
        let mid_out = bt2390_eetf_nits(100.0, 1000.0, 203.0);
        assert!(
            (peak_out - 203.0).abs() < 3.0 && mid_out < peak_out && mid_out > 70.0,
            "BT.2390 EETF should roll 1000 nits smoothly to ~203 nits while preserving 100-nit midtones (mid={mid_out:.1}, peak={peak_out:.1})"
        );
        let mut hdr_img = LinearImageF32::new_zeroed(4, 4).expect("hdr");
        hdr_img.pixels.fill([4.0, 2.5, 0.5, 1.0]);
        apply_bt2390_hdr_tonemap_f32(&mut hdr_img, 1000.0, 203.0, true);
        assert!(hdr_img.pixels[0][0] <= 1.01 && hdr_img.pixels[0][0] > 0.7);

        // 4. Pro Audio DSP: StereoReverb, StereoDelay (ping-pong), MultibandCompressor, PitchShift
        let sr = BROADCAST_SAMPLE_RATE;
        let n = sr as usize; // 1.0 sec
        let mut imp = StereoAudio::silence(n, sr);
        imp.left[480] = 0.8;
        imp.right[480] = 0.0;

        let mut rev = imp.clone();
        apply_audio_fx_op(
            &mut rev,
            &AudioFxOp::StereoReverb {
                room_size: 0.7,
                damping: 0.4,
                pre_delay_ms: 10.0,
                wet: 0.5,
                dry: 0.5,
                width: 1.0,
            },
        );
        let tail_rms: f32 = rev.left[8_000..16_000].iter().map(|s| s * s).sum::<f32>().sqrt();
        assert!(tail_rms > 1e-3, "StereoReverb must produce audible reverberant tail");

        let mut del = imp.clone();
        apply_audio_fx_op(
            &mut del,
            &AudioFxOp::StereoDelay {
                delay_left_ms: 50.0,
                delay_right_ms: 50.0,
                feedback: 0.4,
                high_cut_hz: 6000.0,
                ping_pong: true,
                wet: 0.8,
                dry: 0.5,
            },
        );
        // First echo lands on Left at 480 + 2400 = 2880, then ping-pong bounces to Right at 2880 + 2400 = 5280!
        let left_echo_peak = del.left[2700..3200].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        let right_echo_peak = del.right[5000..5600].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(
            left_echo_peak > 0.3 && right_echo_peak > 0.04,
            "Ping-pong delay must echo L at 50ms ({left_echo_peak:.3}) then bounce R at 100ms ({right_echo_peak:.3})"
        );

        // Multiband compressor compresses loud 1 kHz mid-band sine smoothly
        let mut tone = StereoAudio::silence(n, sr);
        for i in 0..n {
            let v = 0.75 * (std::f32::consts::TAU * 1000.0 * i as f32 / sr as f32).sin();
            tone.left[i] = v;
            tone.right[i] = v;
        }
        let mut mb = tone.clone();
        apply_audio_fx_op(
            &mut mb,
            &AudioFxOp::MultibandCompressor {
                low_split_hz: 200.0,
                high_split_hz: 3200.0,
                low_thresh_db: -24.0,
                mid_thresh_db: -24.0,
                high_thresh_db: -24.0,
                ratio: 6.0,
                attack_ms: 5.0,
                release_ms: 80.0,
                makeup_db: 0.0,
            },
        );
        let mb_peak = mb.left[n / 2..].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(mb_peak < 0.55, "MultibandCompressor should attenuate loud 1kHz signal, got {mb_peak:.3}");

        let mut pitched = tone.clone();
        apply_audio_fx_op(&mut pitched, &AudioFxOp::PitchShift { semitones: 5.0, mix: 1.0 });
        assert_eq!(pitched.len(), tone.len(), "PitchShift must preserve exact sample duration");

        // 5. Exact Plugin Delay Compensation (PDC) + 64-Sample Gain/Pan Automation in `render_audio_mix`
        let mut pulse_buf = StereoAudio::silence(sr as usize / 2, sr);
        let impulse_idx = 4_800usize; // 0.100s
        pulse_buf.left[impulse_idx] = 0.4;
        pulse_buf.right[impulse_idx] = 0.4;
        let pulse_wav = pulse_buf.encode_wav_pcm16();

        // Streaming lookahead latency reporting check
        let lim_op = AudioFxOp::TruePeakLimiter {
            ceiling_dbtp: -0.5,
            lookahead_ms: 5.0,
            release_ms: 40.0,
        };
        let expected_lat = fx_stack_latency_samples(std::slice::from_ref(&lim_op), sr);
        assert_eq!(expected_lat, 240, "5 ms lookahead at 48 kHz must report 240 samples latency");

        // 5a. Offline zero-latency phase lock: parallel dry + TruePeakLimiter tracks MUST sum at `impulse_idx`
        // with ZERO spurious echo at `impulse_idx + 240`!
        let zero_lat_spec = AudioMixSpec {
            sample_rate: sr,
            duration_sec: Some(0.5),
            target_lufs: None,
            true_peak_ceiling_dbtp: -0.2,
            master_fx: Vec::new(),
            buses: Vec::new(),
            tracks: vec![
                AudioMixTrack {
                    id: "dry_click".into(),
                    role: AudioTrackRole::Sfx,
                    clips: vec![AudioMixClip {
                        wav_bytes: pulse_wav.clone(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                AudioMixTrack {
                    id: "limited_click".into(),
                    role: AudioTrackRole::Sfx,
                    fx: vec![lim_op],
                    clips: vec![AudioMixClip {
                        wav_bytes: pulse_wav.clone(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
        };
        let (zl_wav, _) = render_audio_mix(&zero_lat_spec).expect("render zero-latency parallel mix");
        let (zl_dec, _) = decode_wav_stereo_f32(&zl_wav).expect("decode zero-latency mix");
        let zl_at_imp = zl_dec.left[impulse_idx - 4..impulse_idx + 4]
            .iter()
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        let zl_late = zl_dec.left[impulse_idx + expected_lat - 10..impulse_idx + expected_lat + 10]
            .iter()
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        assert!(
            zl_at_imp > 0.7 && zl_late < 0.05,
            "Offline TruePeakLimiter must stay phase-locked at impulse_idx (at_imp={zl_at_imp:.3}, late={zl_late:.3})"
        );

        // 5b. Causal PDC alignment + 64-sample gain/pan automation: Track B has 240-sample causal latency,
        // so PDC delays Track A by 240 samples and both sum constructively at `impulse_idx + 240`!
        let mut delayed_buf = StereoAudio::silence(sr as usize / 2, sr);
        delayed_buf.left[impulse_idx + expected_lat] = 0.4;
        delayed_buf.right[impulse_idx + expected_lat] = 0.4;
        let delayed_wav = delayed_buf.encode_wav_pcm16();

        let pdc_spec = AudioMixSpec {
            sample_rate: sr,
            duration_sec: Some(0.5),
            target_lufs: None,
            true_peak_ceiling_dbtp: -0.2,
            master_fx: Vec::new(),
            buses: Vec::new(),
            tracks: vec![
                AudioMixTrack {
                    id: "dry_automated".into(),
                    role: AudioTrackRole::Sfx,
                    gain_automation: Some(AudioAutomationCurve {
                        points: vec![
                            AudioAutomationPoint { time_sec: 0.0, value: -6.0 },
                            AudioAutomationPoint { time_sec: 0.25, value: 0.0 },
                        ],
                    }),
                    pan_automation: Some(AudioAutomationCurve {
                        points: vec![
                            AudioAutomationPoint { time_sec: 0.0, value: -1.0 },
                            AudioAutomationPoint { time_sec: 0.25, value: 1.0 },
                        ],
                    }),
                    clips: vec![AudioMixClip {
                        wav_bytes: pulse_wav,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                AudioMixTrack {
                    id: "causal_delayed_insert".into(),
                    role: AudioTrackRole::Sfx,
                    latency_samples: expected_lat,
                    clips: vec![AudioMixClip {
                        wav_bytes: delayed_wav,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
        };
        let (pdc_wav, _) = render_audio_mix(&pdc_spec).expect("render PDC mix");
        let (pdc_decoded, _) = decode_wav_stereo_f32(&pdc_wav).expect("decode PDC mix");
        let early_peak = pdc_decoded.left[impulse_idx - 10..impulse_idx + 10]
            .iter()
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        let aligned_peak = pdc_decoded.left[impulse_idx + expected_lat - 16..impulse_idx + expected_lat + 16]
            .iter()
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        assert!(
            aligned_peak > 0.55 && early_peak < 0.02,
            "PDC must delay dry track to phase-align with causal 240-sample track (early={early_peak:.3}, aligned={aligned_peak:.3})"
        );
    }

    #[test]
    fn svg_text_anchor_and_dominant_baseline_shift_text_positions() {
        let svg = r##"<svg viewBox="0 0 400 120" xmlns="http://www.w3.org/2000/svg">
            <text x="200" y="30" font-size="18" fill="#ffffff" text-anchor="start">LABEL</text>
            <text x="200" y="60" font-size="18" fill="#ffffff" text-anchor="middle">LABEL</text>
            <text x="200" y="90" font-size="18" fill="#ffffff" text-anchor="end" dominant-baseline="middle">LABEL</text>
        </svg>"##;
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));
        let mut cmds = Vec::new();
        vector::compile_svg_dom_to_commands(svg, 0.0, 0.0, 400.0, 120.0, 1.0, theme, &mut cmds);
        let texts: Vec<(f32, f32)> = cmds
            .iter()
            .filter_map(|c| match c {
                layout::DrawCmd::TextLine { x, baseline_y, .. } => Some((*x, *baseline_y)),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 3, "expected 3 SVG text commands");
        assert!((texts[0].0 - 200.0).abs() < 0.5, "start anchor stays at x=200");
        assert!(texts[1].0 < 195.0, "middle anchor must shift left of 200, got {}", texts[1].0);
        assert!(texts[2].0 < texts[1].0 - 5.0, "end anchor must shift further left than middle, got {}", texts[2].0);
        assert!(texts[2].1 > 92.0, "dominant-baseline=middle must lower baseline_y, got {}", texts[2].1);
    }

    #[test]
    fn scopes_resolve_dark_monitor_under_light_paper_theme() {
        let mut pixels = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let idx = (y * 64 + x) * 4;
                pixels[idx] = (x * 4).min(255) as u8;
                pixels[idx + 1] = (y * 4).min(255) as u8;
                pixels[idx + 2] = 96;
                pixels[idx + 3] = 255;
            }
        }
        let img = LinearImageF32::from_rgba8(&RgbaImage {
            width: 64,
            height: 64,
            pixels,
        });
        let light_theme = zenko_zcraft::constants::resolve_theme(Some("paper_editorial"));
        let scopes = render_scopes_rgba(&img, 480, 180, light_theme);
        // Corner backdrop pixels must stay dark (mean luma < 45) rather than washed-out paper white
        let p = &scopes.pixels[0..4];
        let luma = 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        assert!(
            luma < 45.0,
            "scopes backdrop under light paper theme must use dark monitor surface, got luma={luma:.1}"
        );
    }

    #[test]
    fn blueprint_svg_deduplicates_and_filters_degenerate_segments() {
        let compiled =
            compile_zstudio_dsl("p = box(2, 1, 1)", &std::collections::BTreeMap::new())
                .expect("dsl box");
        let scene = compiled.into_scene_spec(Scene3DSpec::default());
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));
        let (svg, _) = export_scene3d_to_blueprint_svg(&scene, 0.0, "Unit Box", theme)
            .expect("blueprint svg");
        let mut line_count = 0usize;
        for seg in svg.split("<line ").skip(1) {
            let tag = seg.split("/>").next().unwrap_or("");
            let parse_attr = |k: &str| -> Option<f32> {
                let pat = format!("{k}=\"");
                let rest = tag.split(&pat).nth(1)?;
                rest.split('"').next()?.parse::<f32>().ok()
            };
            if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                parse_attr("x1"),
                parse_attr("y1"),
                parse_attr("x2"),
                parse_attr("y2"),
            ) {
                let len = (x2 - x1).hypot(y2 - y1);
                assert!(
                    len >= 0.2,
                    "blueprint SVG should not contain degenerate zero-length line ({x1},{y1})->({x2},{y2})"
                );
                line_count += 1;
            }
        }
        assert!(line_count >= 12, "blueprint should emit crisp projected edges");
    }

    #[test]
    fn partial_keyframe_anchors_rest_pose_for_smooth_interpolation() {
        let spec: Scene3DSpec = serde_json::from_value(serde_json::json!({
            "objects": [{
                "id": "mover",
                "geometry": { "kind": "box", "width": 0.4, "height": 0.4, "depth": 0.4 },
                "position": [0.0, 0.0, 0.0],
                "keyframes": [
                    { "time_sec": 0.0 },
                    { "time_sec": 1.0, "position": [0.0, 1.0, 0.0] }
                ]
            }]
        }))
        .expect("partial keyframe spec");
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));
        let flat_mid = flatten_scene3d_public(&spec, 0.5, theme).expect("flatten t=0.5");
        let mid_y = flat_mid.stats().parts[0].center[1];
        assert!(
            (mid_y - 0.5).abs() < 0.05,
            "partial keyframe at t=0.5 should interpolate smoothly from rest y=0 to y=1 (got {mid_y:.3})"
        );
    }

    #[test]
    fn chained_rotated_csg_cut_stays_watertight_manifold() {
        let dsl = r#"
            bracket = box(4.0, 0.8, 2.0)
              | cut(cyl(0.28, 1.4) | at(-1.1, 0.0, 0.0))
              | cut(cyl(0.28, 1.4) | at(1.1, 0.0, 0.0))
        "#;
        let compiled = compile_zstudio_dsl(dsl, &std::collections::BTreeMap::new())
            .expect("compile 2-hole bracket");
        let scene = compiled.into_scene_spec(Scene3DSpec::default());
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));
        let flat = flatten_scene3d_public(&scene, 0.0, theme).expect("flatten bracket");
        let inv = MeshInvariants::compute_for_world_mesh(&flat.meshes[0]);
        assert!(
            inv.watertight && inv.boundary_edges == 0 && inv.non_manifold_edges == 0,
            "batched chained CSG subtract must stay watertight manifold: {inv:?}"
        );
        assert!(inv.signed_volume > 4.0, "expected positive machined volume, got {}", inv.signed_volume);
    }

    #[test]
    fn html_position_absolute_places_insets_relative_to_parent_card() {
        let html = r##"
        <div style="width: 600px; height: 320px; padding: 24px; background: #0a0a0b;">
          <div style="position: relative; width: 500px; height: 240px; background: #141417; padding: 24px;">
            <div style="font-size: 28px; color: #f5f5f6;">Revenue</div>
            <div style="position: absolute; top: 16px; right: 16px; width: 80px; height: 28px; background: #ea5829;">LIVE</div>
          </div>
        </div>
        "##;
        let canvas = compile_html_to_canvas(
            html,
            &HtmlCompileOptions {
                width: Some(600),
                height: Some(320),
                ..Default::default()
            },
        )
        .expect("compile html");
        let resolved = layout::resolve_scene(&canvas).expect("resolve html scene");
        let live_cmd = resolved
            .commands
            .iter()
            .find_map(|c| match c {
                layout::DrawCmd::TextLine { text, x, baseline_y, .. } if text == "LIVE" => {
                    Some((*x, *baseline_y))
                }
                _ => None,
            })
            .expect("LIVE text command");
        // Card starts at x=24, width=500 -> right edge 524; right:16px, width:80px -> x ~ 428
        assert!(
            live_cmd.0 > 400.0 && live_cmd.0 < 515.0,
            "position:absolute right:16px should place LIVE near right edge of card, got x={}",
            live_cmd.0
        );
        assert!(
            live_cmd.1 > 20.0 && live_cmd.1 < 90.0,
            "position:absolute top:16px should place LIVE near top of card, got y={}",
            live_cmd.1
        );
    }

    #[test]
    fn csg_preserves_smooth_curved_normals_and_supports_analytic_seam_fillet_and_chamfer() {
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));

        // 1. Box cut by cylinder preserves smooth radial bore normals AND fillets the CSG seam watertightly!
        let dsl_fillet = r#"
            part = box(3.0, 0.8, 2.0)
              | cut(cyl(0.35, 1.4))
              | fillet("csg_seam", r=0.05, segs=3)
        "#;
        let compiled = compile_zstudio_dsl(dsl_fillet, &std::collections::BTreeMap::new())
            .expect("compile csg + fillet");
        let scene = compiled.into_scene_spec(Scene3DSpec::default());
        let flat = flatten_scene3d_public(&scene, 0.0, theme).expect("flatten filleted csg");
        let inv = MeshInvariants::compute_for_world_mesh(&flat.meshes[0]);
        assert!(
            inv.watertight && inv.boundary_edges == 0 && inv.non_manifold_edges == 0,
            "CSG + rolling-ball fillet on csg_seam must stay watertight: {inv:?}"
        );
        // Check that bore interior wall vertices retained smooth radial normals pointing inward
        let mut bore_radial_matches = 0usize;
        for v in &flat.meshes[0].vertices {
            let r = v.pos.x.hypot(v.pos.z);
            if (r - 0.35).abs() < 0.03 && v.pos.y.abs() < 0.38 {
                let expected = engine3d::math::Vec3::new(-v.pos.x / r, 0.0, -v.pos.z / r);
                if v.normal.dot(expected) > 0.95 {
                    bore_radial_matches += 1;
                }
            }
        }
        let sample: Vec<_> = flat.meshes[0]
            .vertices
            .iter()
            .filter(|v| (v.pos.x.hypot(v.pos.z) - 0.35).abs() < 0.08)
            .take(8)
            .map(|v| (v.pos, v.normal))
            .collect();
        assert!(
            bore_radial_matches >= 12,
            "curved CSG bore wall must preserve smooth analytic radial normals (matched {bore_radial_matches}, sample={sample:?})"
        );

        // 2. Chamfer on `hole_rim` also stays watertight
        let dsl_chamfer = "part = box(3.0, 0.8, 2.0) | cut(cyl(0.35, 1.4)) | chamfer(\"hole_rim\", w=0.05)";
        let c_ch = compile_zstudio_dsl(dsl_chamfer, &std::collections::BTreeMap::new())
            .expect("compile csg + chamfer");
        let flat_ch = flatten_scene3d_public(&c_ch.into_scene_spec(Scene3DSpec::default()), 0.0, theme)
            .expect("flatten chamfered csg");
        let inv_ch = MeshInvariants::compute_for_world_mesh(&flat_ch.meshes[0]);
        assert!(
            inv_ch.watertight && inv_ch.boundary_edges == 0 && inv_ch.non_manifold_edges == 0,
            "CSG + chamfer on hole_rim must stay watertight: {inv_ch:?}"
        );
    }

    #[test]
    fn csg_coplanar_overlapping_union_and_curved_sphere_cut_stay_watertight() {
        let theme = zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"));

        // 1. Coplanar overlapping boxes: 2x1x1 + 2x1x1 shifted by +1 on X => 3x1x1 (exact volume = 3.0)
        let dsl_coplanar = "u = box(2.0, 1.0, 1.0) | union(box(2.0, 1.0, 1.0) | at(1.0, 0.0, 0.0))";
        let compiled = compile_zstudio_dsl(dsl_coplanar, &std::collections::BTreeMap::new())
            .expect("compile coplanar union");
        let flat = flatten_scene3d_public(&compiled.into_scene_spec(Scene3DSpec::default()), 0.0, theme)
            .expect("flatten coplanar union");
        let inv = MeshInvariants::compute_for_world_mesh(&flat.meshes[0]);
        assert!(
            inv.watertight && inv.boundary_edges == 0 && inv.non_manifold_edges == 0,
            "coplanar overlapping union must be watertight: {inv:?}"
        );
        assert!(
            (inv.signed_volume - 3.0).abs() < 0.05,
            "coplanar union volume should be ~3.0, got {}",
            inv.signed_volume
        );

        // 2. Curved-vs-curved: sphere(1.0) cut by vertical cylinder(0.35, 2.6)
        let dsl_curved = "bead = sphere(1.0) | cut(cyl(0.35, 2.6))";
        let c_curv = compile_zstudio_dsl(dsl_curved, &std::collections::BTreeMap::new())
            .expect("compile sphere-cyl cut");
        let flat_curv = flatten_scene3d_public(&c_curv.into_scene_spec(Scene3DSpec::default()), 0.0, theme)
            .expect("flatten sphere-cyl cut");
        let inv_curv = MeshInvariants::compute_for_world_mesh(&flat_curv.meshes[0]);
        assert!(
            inv_curv.outward_oriented && inv_curv.signed_volume > 3.0 && inv_curv.signed_volume < 4.2,
            "curved sphere-cyl cut should produce valid machined volume (~3.5), got {inv_curv:?}"
        );
    }
}
