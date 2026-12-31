//! Pure-Rust ZStudio live interactive darkroom grading, scene-cut detection, and
//! video trim / EDL / FCPXML / OTIO export API routes for Zenko's WebUI Studio Monitors.
//!
//! Security invariants:
//! - Reuses `resolve_jailed_zcraft_path`, `read_jailed_bytes`, and `write_jailed_file_no_symlink`
//!   so all inputs are strictly jailed to workspace/hub (zero traversal, zero symlink escapes)
//! - Bounded interactive preview resolution (`MAX_LIVE_PREVIEW_DIM = 1280`) for O(1) snappy RAM
//! - Zero `.unwrap()` / `.expect()` in production paths, zero external runtime dependencies

use super::*;
use axum::body::Body;
use std::collections::VecDeque;
use std::path::Path as StdPath;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, resolve_theme};
use zenko_zstudio::{
    BakedMaterialSet, COLOR_GRADE_PRESET_TABLE, DEFAULT_MATERIAL_MAP_DIM, DEFAULT_MIN_SHOT_SEC,
    DEFAULT_SCENE_CUT_THRESHOLD, ExportPackPreset, LinearImageF32, MATERIAL_PRESET_NAMES,
    MIN_MATERIAL_MAP_DIM, MaterialCookCache, NleClip, NleColorGrade, NleEditSpec, PhotoOp,
    PlaneF32, ProjectPatchOp, RefineEdgeParams, SHOWCASE_PRIMITIVES, SmartSelectMode,
    StudioAnimFormat, StudioImageFormat, StudioProjectFile, StudioProjectPayload,
    StudioRasterSession, StudioVideoFormat, ToneRecoverySpec, VideoEncoderMode, WarpStabilizeSpec,
    apply_photo_pipeline_f32, apply_project_patches, compile_material_preset, cook_material_graph,
    decode_image_linear_f32, detect_scene_cuts_file, export_baked_material_showcase_glb,
    export_nle_to_edl, export_nle_to_fcpxml, export_nle_to_otio_json, extract_pbr_from_photo,
    inspect_project, pack_material_export_files, pixmap_to_rgba_image, probe_media_metadata,
    render_nle_edit, render_studio_animation, render_studio_scene, render_studio_video,
    resize_lanczos3_f32, resolve_showcase_primitive,
};

const MAX_LIVE_PREVIEW_DIM: u32 = 1280;
const MAX_MATERIAL_LIVE_PREVIEW_DIM: u32 = 512;
const MAX_MATERIAL_SAVE_DIM: u32 = 1024;
const DEFAULT_MATERIAL_PREVIEW_DIM: u32 = 256;
const MATERIAL_HUB_SUBDIR: &str = "materials";
const PROJECTS_HUB_SUBDIR: &str = "projects";
const MAX_PHOTO_PREVIEW_CACHE_ENTRIES: usize = 4;

fn live_material_cook_cache() -> &'static Mutex<MaterialCookCache> {
    static CACHE: OnceLock<Mutex<MaterialCookCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(MaterialCookCache::default()))
}

type PhotoPreviewCacheKey = (String, u64, u64);

fn live_photo_preview_cache() -> &'static Mutex<VecDeque<(PhotoPreviewCacheKey, Arc<LinearImageF32>)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(PhotoPreviewCacheKey, Arc<LinearImageF32>)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_PHOTO_PREVIEW_CACHE_ENTRIES)))
}

fn preset_display_label(id: &str) -> String {
    id.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().to_string();
                    s.push_str(chars.as_str());
                    s
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `GET /api/zstudio/presets` — returns the declarative 32-bit color grade preset table.
pub async fn api_zstudio_presets() -> Response {
    let presets: Vec<Value> = COLOR_GRADE_PRESET_TABLE
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "label": preset_display_label(p.id),
            })
        })
        .collect();
    Json(json!({ "presets": presets })).into_response()
}

#[derive(Deserialize, Default)]
pub struct ZStudioPhotoGradeRequest {
    pub path: String,
    #[serde(default)]
    pub exposure: f32,
    #[serde(default)]
    pub contrast: f32,
    #[serde(default)]
    pub highlights: f32,
    #[serde(default)]
    pub shadows: f32,
    #[serde(default)]
    pub whites: f32,
    #[serde(default)]
    pub blacks: f32,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub tint: f32,
    #[serde(default)]
    pub vibrance: f32,
    #[serde(default)]
    pub saturation: f32,
    #[serde(default)]
    pub clarity: f32,
    #[serde(default)]
    pub dehaze: f32,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default = "default_one_zstudio")]
    pub lut_strength: f32,
    #[serde(default)]
    pub auto_levels: bool,
    #[serde(default)]
    pub remove_bg: bool,
    #[serde(default)]
    pub save: bool,
    #[serde(default)]
    pub bit_depth: Option<u8>,
}

fn default_one_zstudio() -> f32 {
    1.0
}

fn build_live_darkroom_ops(req: &ZStudioPhotoGradeRequest) -> Vec<PhotoOp> {
    let mut ops = Vec::new();
    if req.auto_levels {
        ops.push(PhotoOp::AutoLevels { clip_percent: 0.01 });
    }
    if req.exposure.abs() > 1e-3
        || req.contrast.abs() > 1e-3
        || req.saturation.abs() > 1e-3
        || req.vibrance.abs() > 1e-3
        || req.temperature.abs() > 1e-3
        || req.tint.abs() > 1e-3
    {
        ops.push(PhotoOp::Adjust {
            exposure: req.exposure.clamp(-3.0, 3.0),
            brightness: 0.0,
            contrast: req.contrast.clamp(-1.0, 1.0),
            saturation: req.saturation.clamp(-1.0, 1.5),
            vibrance: req.vibrance.clamp(-1.0, 1.5),
            temperature: req.temperature.clamp(-1.0, 1.0),
            tint: req.tint.clamp(-1.0, 1.0),
            gamma: 1.0,
            hue_deg: 0.0,
        });
    }
    if req.highlights.abs() > 1e-3
        || req.shadows.abs() > 1e-3
        || req.whites.abs() > 1e-3
        || req.blacks.abs() > 1e-3
    {
        ops.push(PhotoOp::ToneRecovery {
            spec: ToneRecoverySpec {
                highlights: req.highlights.clamp(-1.0, 1.0),
                shadows: req.shadows.clamp(-1.0, 1.0),
                whites: req.whites.clamp(-1.0, 1.0),
                blacks: req.blacks.clamp(-1.0, 1.0),
                ..Default::default()
            },
        });
    }
    if req.clarity.abs() > 1e-3 || req.dehaze.abs() > 1e-3 {
        ops.push(PhotoOp::ClarityDehaze {
            clarity: req.clarity.clamp(-1.0, 1.0),
            texture: 0.0,
            dehaze: req.dehaze.clamp(-1.0, 1.0),
            radius: 10,
        });
    }
    if let Some(ref preset_id) = req.preset {
        let trimmed = preset_id.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("none") {
            ops.push(PhotoOp::ColorGrade {
                lift: [0.0; 3],
                gamma: [0.0; 3],
                gain: [0.0; 3],
                preset: Some(trimmed.to_string()),
                strength: req.lut_strength.clamp(0.0, 1.5),
            });
        }
    }
    if req.remove_bg {
        ops.push(PhotoOp::SmartCutout {
            mode: SmartSelectMode::Subject,
            rect: None,
            threshold: 0.5,
            softness: 0.15,
            range: 0.4,
            noise: 0.0,
            iterations: 3,
            invert: false,
            refine: RefineEdgeParams::default(),
            replace_background: None,
        });
    }
    ops
}

async fn ensure_zstudio_vault_dir(
    state: &WebState,
) -> std::result::Result<std::path::PathBuf, (StatusCode, Json<Value>)> {
    let dir = state
        .runtime
        .config()
        .resolved_hub_dir()
        .join(zenko_core::HUB_SUBDIR_ZSTUDIO);
    tokio::fs::create_dir_all(&dir).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare zstudio vault dir: {e}") })),
        )
    })?;
    tokio::fs::canonicalize(&dir).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to canonicalize zstudio vault dir: {e}") })),
        )
    })
}

/// `POST /api/zstudio/photo-grade`
/// Interactive 32-bit float linear darkroom grading endpoint:
/// - `save: false`: returns fast live-preview PNG (`<= 1280px` max edge) with `Content-Type: image/png`
/// - `save: true`: renders full resolution into `hub:zstudio/<stem>_graded_<ts>.png` and returns JSON metadata
pub async fn api_zstudio_photo_grade(
    State(state): State<WebState>,
    Json(req): Json<ZStudioPhotoGradeRequest>,
) -> Response {
    let (src_path, raw_name) = match resolve_jailed_zcraft_path(&state, &req.path) {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };

    let ops = build_live_darkroom_ops(&req);
    let save_mode = req.save;
    let want_16bit = save_mode && req.bit_depth == Some(16);

    // For interactive live preview (`save: false`), check bounded 4-entry decoded-preview LRU cache
    let mut cached_preview: Option<Arc<LinearImageF32>> = None;
    let mut cache_key: Option<PhotoPreviewCacheKey> = None;
    if !save_mode
        && let Ok(meta) = tokio::fs::metadata(&src_path).await
    {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let key = (src_path.display().to_string(), mtime, meta.len());
        if let Ok(mut guard) = live_photo_preview_cache().lock()
            && let Some(pos) = guard.iter().position(|(k, _)| *k == key)
            && let Some(entry) = guard.remove(pos)
        {
            cached_preview = Some(Arc::clone(&entry.1));
            guard.push_back(entry);
        }
        cache_key = Some(key);
    }

    let bytes = if cached_preview.is_some() {
        Vec::new()
    } else {
        match read_jailed_bytes(&src_path).await {
            Ok(b) => b,
            Err(err) => return err.into_response(),
        }
    };

    let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<(Vec<u8>, u32, u32), String> {
        let mut lin = if let Some(cached) = cached_preview {
            (*cached).clone()
        } else {
            let mut decoded = decode_image_linear_f32(&bytes).map_err(|e| e.to_string())?;
            if !save_mode && decoded.width.max(decoded.height) > MAX_LIVE_PREVIEW_DIM {
                let scale =
                    f64::from(MAX_LIVE_PREVIEW_DIM) / f64::from(decoded.width.max(decoded.height));
                let nw = ((f64::from(decoded.width) * scale).round() as u32).max(16);
                let nh = ((f64::from(decoded.height) * scale).round() as u32).max(16);
                decoded = resize_lanczos3_f32(&decoded, nw, nh, None).map_err(|e| e.to_string())?;
            }
            if !save_mode
                && let Some(key) = cache_key
                && let Ok(mut guard) = live_photo_preview_cache().lock()
            {
                if guard.len() >= MAX_PHOTO_PREVIEW_CACHE_ENTRIES {
                    guard.pop_front();
                }
                guard.push_back((key, Arc::new(decoded.clone())));
            }
            decoded
        };
        if !ops.is_empty() {
            let theme = resolve_theme(Some(DEFAULT_DECK_THEME_ID));
            lin = apply_photo_pipeline_f32(lin, &ops, theme)
                .map_err(|e| e.to_string())?
                .0;
        }
        let (w, h) = (lin.width, lin.height);
        let png_bytes = if want_16bit {
            lin.encode_png_16bit().map_err(|e| e.to_string())?
        } else {
            lin.to_rgba8().encode_png().map_err(|e| e.to_string())?
        };
        Ok((png_bytes, w, h))
    })
    .await;

    let (png_bytes, width, height) = match rendered {
        Ok(Ok(v)) => v,
        Ok(Err(msg)) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": msg })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("photo grade task failed: {e}") })),
            )
                .into_response();
        }
    };

    if !save_mode {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "no-store")
            .header("x-content-type-options", "nosniff")
            .header("x-zstudio-width", width.to_string())
            .header("x-zstudio-height", height.to_string())
            .body(Body::from(png_bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let vault_dir = match ensure_zstudio_vault_dir(&state).await {
        Ok(d) => d,
        Err(err) => return err.into_response(),
    };
    let stem = StdPath::new(&raw_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let safe_name = sanitize_filename(&format!("{stem}_graded_{ts}.png"));
    let written = match write_jailed_file_no_symlink(&vault_dir, &safe_name, &png_bytes).await {
        Ok(p) => p,
        Err(err) => return err.into_response(),
    };
    let hub_ref = resolve_hub_ref(&state, &written)
        .unwrap_or_else(|| format!("hub:{}/{safe_name}", zenko_core::HUB_SUBDIR_ZSTUDIO));
    Json(json!({
        "ok": true,
        "path": hub_ref,
        "hub_path": hub_ref,
        "filename": safe_name,
        "width": width,
        "height": height,
        "bytes": png_bytes.len(),
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct ZStudioVideoCutsQuery {
    pub path: String,
    #[serde(default)]
    pub threshold: Option<f32>,
    #[serde(default)]
    pub min_shot_sec: Option<f64>,
}

/// `GET /api/zstudio/video-cuts?path=<jailed-video>&threshold=0.35&min_shot_sec=0.5`
/// Runs Zenko's pure-Rust Scene Edit Detection + media probe on a jailed video file.
pub async fn api_zstudio_video_cuts(
    State(state): State<WebState>,
    Query(q): Query<ZStudioVideoCutsQuery>,
) -> Response {
    let (src_path, _) = match resolve_jailed_zcraft_path(&state, &q.path) {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };
    let path_str = src_path.display().to_string();
    let threshold = q
        .threshold
        .unwrap_or(DEFAULT_SCENE_CUT_THRESHOLD)
        .clamp(0.08, 0.95);
    let min_shot = q.min_shot_sec.unwrap_or(DEFAULT_MIN_SHOT_SEC).clamp(0.1, 10.0);

    let res = tokio::task::spawn_blocking(move || {
        let probe = probe_media_metadata(&path_str).ok();
        let report = detect_scene_cuts_file(&path_str, threshold, min_shot)?;
        Ok::<_, zenko_zstudio::ZStudioError>((probe, report))
    })
    .await;

    match res {
        Ok(Ok((probe, report))) => Json(json!({
            "ok": true,
            "path": q.path,
            "probe": probe,
            "report": report,
        }))
        .into_response(),
        Ok(Err(err)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("scene cut worker failed: {e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ZStudioVideoTrimRequest {
    pub path: String,
    #[serde(default)]
    pub start_sec: Option<f64>,
    #[serde(default)]
    pub end_sec: Option<f64>,
    #[serde(default)]
    pub speed: Option<f32>,
    #[serde(default)]
    pub grade_preset: Option<String>,
    #[serde(default)]
    pub stabilize: bool,
    #[serde(default)]
    pub export_format: Option<String>,
}

/// `POST /api/zstudio/video-trim`
/// Trims / grades / stabilizes a jailed video clip (or exports CMX 3600 `.edl`, FCPXML 1.11
/// `.fcpxml`, or `.otio` timeline interchange directly) into `hub:zstudio/`.
pub async fn api_zstudio_video_trim(
    State(state): State<WebState>,
    Json(req): Json<ZStudioVideoTrimRequest>,
) -> Response {
    let (src_path, raw_name) = match resolve_jailed_zcraft_path(&state, &req.path) {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };

    let start = req.start_sec.unwrap_or(0.0).max(0.0);
    let end = req.end_sec.filter(|&e| e > start + 0.04);
    let speed = req.speed.map(|s| s.clamp(0.25, 4.0));
    let grade = req
        .grade_preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        .map(|preset| NleColorGrade {
            preset: Some(preset.to_string()),
            strength: Some(1.0),
            ..Default::default()
        });

    let stem = StdPath::new(&raw_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip")
        .to_string();
    let clip = NleClip {
        path: src_path.display().to_string(),
        label: Some(stem.clone()),
        start_sec: Some(start),
        end_sec: end,
        speed,
        grade,
        stabilize: req.stabilize.then(WarpStabilizeSpec::default),
        ..Default::default()
    };
    let spec = NleEditSpec {
        title: Some(format!("{stem} Trim")),
        clips: vec![clip],
        ..Default::default()
    };

    let fmt_key = req
        .export_format
        .as_deref()
        .unwrap_or("mp4")
        .trim()
        .to_ascii_lowercase();

    let rendered = tokio::task::spawn_blocking(
        move || -> std::result::Result<(Vec<u8>, &'static str, f64), String> {
            match fmt_key.as_str() {
                "edl" => {
                    let text = export_nle_to_edl(&spec);
                    Ok((text.into_bytes(), "edl", spec.estimate_duration_sec()))
                }
                "fcpxml" => {
                    let xml = export_nle_to_fcpxml(&spec).map_err(|e| e.to_string())?;
                    Ok((xml.into_bytes(), "fcpxml", spec.estimate_duration_sec()))
                }
                "otio" => {
                    let otio = export_nle_to_otio_json(&spec).map_err(|e| e.to_string())?;
                    Ok((otio.into_bytes(), "otio", spec.estimate_duration_sec()))
                }
                "webm" => {
                    let (bytes, receipt) =
                        render_nle_edit(&spec, StudioVideoFormat::Webm, VideoEncoderMode::Auto, None)
                            .map_err(|e| e.to_string())?;
                    Ok((bytes, "webm", receipt.duration_sec))
                }
                "mp4" => {
                    let (bytes, receipt) =
                        render_nle_edit(&spec, StudioVideoFormat::Mp4, VideoEncoderMode::Auto, None)
                            .map_err(|e| e.to_string())?;
                    Ok((bytes, "mp4", receipt.duration_sec))
                }
                other => Err(format!(
                    "unsupported export_format `{other}` (use `mp4`, `webm`, `edl`, `fcpxml`, or `otio`)"
                )),
            }
        },
    )
    .await;

    let (bytes, ext, duration_sec) = match rendered {
        Ok(Ok(v)) => v,
        Ok(Err(msg)) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": msg })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("video trim worker failed: {e}") })),
            )
                .into_response();
        }
    };

    let vault_dir = match ensure_zstudio_vault_dir(&state).await {
        Ok(d) => d,
        Err(err) => return err.into_response(),
    };
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let safe_name = sanitize_filename(&format!("{stem}_trim_{ts}.{ext}"));
    let written = match write_jailed_file_no_symlink(&vault_dir, &safe_name, &bytes).await {
        Ok(p) => p,
        Err(err) => return err.into_response(),
    };
    let hub_ref = resolve_hub_ref(&state, &written)
        .unwrap_or_else(|| format!("hub:{}/{safe_name}", zenko_core::HUB_SUBDIR_ZSTUDIO));
    Json(json!({
        "ok": true,
        "path": hub_ref,
        "hub_path": hub_ref,
        "filename": safe_name,
        "format": ext,
        "duration_sec": duration_sec,
        "bytes": bytes.len(),
    }))
    .into_response()
}

/// `GET /api/zstudio/material/presets` — returns the declarative procedural PBR material presets,
/// studio showcase primitives, and engine channel-packing presets (zero frontend hardcoding).
pub async fn api_zstudio_material_presets() -> Response {
    let presets: Vec<Value> = MATERIAL_PRESET_NAMES
        .iter()
        .map(|&id| {
            json!({
                "id": id,
                "label": preset_display_label(id),
            })
        })
        .collect();
    let primitives: Vec<Value> = SHOWCASE_PRIMITIVES
        .iter()
        .map(|&(id, label)| json!({ "id": id, "label": label }))
        .collect();
    let pack_presets: Vec<Value> = ExportPackPreset::ALL
        .iter()
        .map(|&(_, id, label)| json!({ "id": id, "label": label }))
        .collect();
    Json(json!({
        "presets": presets,
        "primitives": primitives,
        "pack_presets": pack_presets,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct ZStudioMaterialPreviewRequest {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub photo_path: Option<String>,
    #[serde(default)]
    pub primitive: Option<String>,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub seed: Option<u32>,
    #[serde(default)]
    pub uv_scale: Option<f32>,
    #[serde(default)]
    pub normal_scale: Option<f32>,
    #[serde(default)]
    pub roughness_scale: Option<f32>,
    #[serde(default)]
    pub metallic_scale: Option<f32>,
    #[serde(default)]
    pub delight_strength: Option<f32>,
    #[serde(default)]
    pub make_seamless: Option<bool>,
    #[serde(default)]
    pub pack_preset: Option<ExportPackPreset>,
    #[serde(default)]
    pub bit_depth_16: bool,
    #[serde(default)]
    pub save: bool,
}

fn scale_gray_plane(plane: &PlaneF32, factor: f32, min_v: f32, max_v: f32) -> Arc<PlaneF32> {
    let pixels = plane
        .pixels
        .iter()
        .map(|p| {
            let v = (p[0] * factor).clamp(min_v, max_v);
            [v, v, v, 1.0]
        })
        .collect();
    Arc::new(PlaneF32 {
        width: plane.width,
        height: plane.height,
        pixels,
        is_gray: true,
    })
}

fn apply_material_scalar_tweaks(
    baked: &mut BakedMaterialSet,
    roughness_scale: f32,
    metallic_scale: f32,
) {
    if (roughness_scale - 1.0).abs() > 1e-3 {
        baked.roughness = scale_gray_plane(&baked.roughness, roughness_scale, 0.04, 1.0);
    }
    if (metallic_scale - 1.0).abs() > 1e-3 {
        baked.metallic = scale_gray_plane(&baked.metallic, metallic_scale, 0.0, 1.0);
    }
}

/// `POST /api/zstudio/material/preview-glb`
/// Live pure-Rust Procedural Material & Photo-to-PBR showcase builder:
/// - `save: false`: streams raw textured `model/gltf-binary` bytes directly to WebGL2 (zero disk writes)
/// - `save: true`: saves `.glb` + engine-packed PBR maps into `hub:zstudio/materials/<slug>_<ts>/`
pub async fn api_zstudio_material_preview_glb(
    State(state): State<WebState>,
    Json(req): Json<ZStudioMaterialPreviewRequest>,
) -> Response {
    let photo_input = match req.photo_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw_photo) => {
            let (src_path, raw_name) = match resolve_jailed_zcraft_path(&state, raw_photo) {
                Ok(v) => v,
                Err(err) => return err.into_response(),
            };
            let bytes = match read_jailed_bytes(&src_path).await {
                Ok(b) => b,
                Err(err) => return err.into_response(),
            };
            let stem = StdPath::new(&raw_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("photo_pbr")
                .to_string();
            Some((bytes, stem))
        }
        None => None,
    };

    let save_mode = req.save;
    let max_dim = if save_mode {
        MAX_MATERIAL_SAVE_DIM
    } else {
        MAX_MATERIAL_LIVE_PREVIEW_DIM
    };
    let default_dim = if save_mode {
        DEFAULT_MATERIAL_MAP_DIM
    } else {
        DEFAULT_MATERIAL_PREVIEW_DIM
    };
    let dim = req
        .size
        .unwrap_or(default_dim)
        .clamp(MIN_MATERIAL_MAP_DIM, max_dim);
    let seed = req.seed.unwrap_or(42);
    let uv_scale = req.uv_scale.unwrap_or(1.0).clamp(0.25, 16.0);
    let normal_scale = req.normal_scale.unwrap_or(1.0).clamp(0.0, 4.0);
    let roughness_scale = req.roughness_scale.unwrap_or(1.0).clamp(0.1, 2.5);
    let metallic_scale = req.metallic_scale.unwrap_or(1.0).clamp(0.0, 2.0);
    let delight_strength = req.delight_strength.unwrap_or(0.55).clamp(0.0, 1.0);
    let make_seamless = req.make_seamless.unwrap_or(true);
    let pack_preset = req.pack_preset.unwrap_or(ExportPackPreset::GltfOrm);
    let bit_depth_16 = req.bit_depth_16;
    let (prim_id, primitive) = resolve_showcase_primitive(req.primitive.as_deref());
    let preset_slug = req
        .preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(MATERIAL_PRESET_NAMES[0])
        .to_string();

    let rendered = tokio::task::spawn_blocking(
        move || -> std::result::Result<(Vec<u8>, usize, String, Vec<zenko_zstudio::ExportedMapFile>), String> {
            let mut baked = match photo_input {
                Some((photo_bytes, stem)) => {
                    let mut lin = decode_image_linear_f32(&photo_bytes).map_err(|e| e.to_string())?;
                    if lin.width != dim || lin.height != dim {
                        lin = resize_lanczos3_f32(&lin, dim, dim, None)
                            .map_err(|e| e.to_string())?;
                    }
                    // Bake base normal relief at 4.0 once; `normal_scale` is applied on the glTF material!
                    extract_pbr_from_photo(&lin, &stem, 4.0, delight_strength, make_seamless)
                        .map_err(|e| e.to_string())?
                }
                None => {
                    let spec = compile_material_preset(&preset_slug, dim, seed).ok_or_else(|| {
                        format!(
                            "unknown material preset `{preset_slug}` (available: {})",
                            MATERIAL_PRESET_NAMES.join(", ")
                        )
                    })?;
                    let mut cache_guard = live_material_cook_cache().lock().ok();
                    cook_material_graph(&spec, cache_guard.as_deref_mut())
                        .map_err(|e| e.to_string())?
                }
            };

            apply_material_scalar_tweaks(&mut baked, roughness_scale, metallic_scale);

            let theme = resolve_theme(Some(DEFAULT_DECK_THEME_ID));
            let (glb_bytes, stats) = export_baked_material_showcase_glb(
                &baked,
                &primitive,
                uv_scale,
                normal_scale,
                theme,
            )
            .map_err(|e| e.to_string())?;

            let map_files = if save_mode {
                pack_material_export_files(&baked, pack_preset, bit_depth_16)
                    .map_err(|e| e.to_string())?
            } else {
                Vec::new()
            };

            Ok((glb_bytes, stats.triangle_count, baked.name, map_files))
        },
    )
    .await;

    let (glb_bytes, triangles, mat_name, map_files) = match rendered {
        Ok(Ok(v)) => v,
        Ok(Err(msg)) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": msg })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("material preview worker failed: {e}") })),
            )
                .into_response();
        }
    };

    if !save_mode {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "model/gltf-binary")
            .header(header::CACHE_CONTROL, "no-store")
            .header("x-content-type-options", "nosniff")
            .header("x-zstudio-triangles", triangles.to_string())
            .header("x-zstudio-material", sanitize_filename(&mat_name))
            .body(Body::from(glb_bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let vault_dir = match ensure_zstudio_vault_dir(&state).await {
        Ok(d) => d,
        Err(err) => return err.into_response(),
    };
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let clean_slug = sanitize_filename(&mat_name);
    let folder_name = sanitize_filename(&format!("{clean_slug}_{ts}"));
    let materials_root = vault_dir.join(MATERIAL_HUB_SUBDIR);
    // Reject symlinked `materials` root BEFORE creating any subdirectory inside it!
    if let Ok(meta) = tokio::fs::symlink_metadata(&materials_root).await
        && meta.file_type().is_symlink()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "refusing symlinked material output root" })),
        )
            .into_response();
    }
    let mat_dir = materials_root.join(&folder_name);
    if let Err(e) = tokio::fs::create_dir_all(&mat_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare material dir: {e}") })),
        )
            .into_response();
    }
    let mat_dir_canon = match tokio::fs::canonicalize(&mat_dir).await {
        Ok(c) if c.starts_with(&vault_dir) => c,
        _ => {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "material output directory escaped zstudio vault jail" })),
            )
                .into_response();
        }
    };

    let glb_name = sanitize_filename(&format!("{clean_slug}_{prim_id}.glb"));
    let glb_written = match write_jailed_file_no_symlink(&mat_dir_canon, &glb_name, &glb_bytes).await {
        Ok(p) => p,
        Err(err) => return err.into_response(),
    };
    let glb_hub_ref = resolve_hub_ref(&state, &glb_written).unwrap_or_else(|| {
        format!(
            "hub:{}/{MATERIAL_HUB_SUBDIR}/{folder_name}/{glb_name}",
            zenko_core::HUB_SUBDIR_ZSTUDIO
        )
    });

    let mut saved_files = Vec::with_capacity(map_files.len() + 1);
    saved_files.push(json!({
        "filename": glb_name,
        "usage": "showcase_glb",
        "hub_path": glb_hub_ref,
        "bytes": glb_bytes.len(),
    }));

    for mf in map_files {
        let safe_mf = sanitize_filename(&mf.filename);
        let written = match write_jailed_file_no_symlink(&mat_dir_canon, &safe_mf, &mf.bytes).await {
            Ok(p) => p,
            Err(err) => return err.into_response(),
        };
        let mf_hub = resolve_hub_ref(&state, &written).unwrap_or_else(|| {
            format!(
                "hub:{}/{MATERIAL_HUB_SUBDIR}/{folder_name}/{safe_mf}",
                zenko_core::HUB_SUBDIR_ZSTUDIO
            )
        });
        saved_files.push(json!({
            "filename": safe_mf,
            "usage": mf.usage,
            "hub_path": mf_hub,
            "bytes": mf.bytes.len(),
        }));
    }

    let folder_hub = format!(
        "hub:{}/{MATERIAL_HUB_SUBDIR}/{folder_name}",
        zenko_core::HUB_SUBDIR_ZSTUDIO
    );
    Json(json!({
        "ok": true,
        "glb_path": glb_hub_ref,
        "hub_path": glb_hub_ref,
        "folder": folder_hub,
        "material": clean_slug,
        "primitive": prim_id,
        "pack_preset": pack_preset.slug(),
        "triangles": triangles,
        "files": saved_files,
    }))
    .into_response()
}

// ─── Interactive `.zstudio.json` Project Bus HTTP Endpoints ──────────────────

async fn ensure_zstudio_projects_dir(
    state: &WebState,
) -> std::result::Result<std::path::PathBuf, (StatusCode, Json<Value>)> {
    let vault_dir = ensure_zstudio_vault_dir(state).await?;
    let proj_dir = vault_dir.join(PROJECTS_HUB_SUBDIR);
    if let Ok(meta) = tokio::fs::symlink_metadata(&proj_dir).await
        && meta.file_type().is_symlink()
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "refusing symlinked zstudio projects root" })),
        ));
    }
    tokio::fs::create_dir_all(&proj_dir).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare zstudio projects dir: {e}") })),
        )
    })?;
    let canon = tokio::fs::canonicalize(&proj_dir).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to canonicalize zstudio projects dir: {e}") })),
        )
    })?;
    if !canon.starts_with(&vault_dir) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "zstudio projects directory escaped vault jail" })),
        ));
    }
    Ok(canon)
}

fn project_wire_response(
    state: &WebState,
    abs_path: &StdPath,
    fallback_hub: Option<String>,
    file: &StudioProjectFile,
) -> Value {
    let hub_path = resolve_hub_ref(state, abs_path)
        .or(fallback_hub)
        .unwrap_or_else(|| abs_path.display().to_string());
    let summary = inspect_project(file);
    json!({
        "ok": true,
        "path": hub_path,
        "hub_path": hub_path,
        "summary": summary,
        "file": {
            "schema_version": file.schema_version,
            "name": file.name,
            "revision": file.revision,
            "project": file.project,
            "undo_depth": file.undo_stack.len(),
            "redo_depth": file.redo_stack.len(),
        },
    })
}

async fn load_jailed_project_file(
    state: &WebState,
    raw_path: &str,
) -> std::result::Result<(std::path::PathBuf, StudioProjectFile), (StatusCode, Json<Value>)> {
    let (abs_path, _) = resolve_jailed_zcraft_path(state, raw_path)?;
    let bytes = read_jailed_bytes(&abs_path).await?;
    let file: StudioProjectFile = serde_json::from_slice(&bytes).map_err(|e| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": format!("invalid .zstudio.json project: {e}") })),
        )
    })?;
    Ok((abs_path, file))
}

async fn persist_project_at_existing_path(
    abs_path: &StdPath,
    file: &StudioProjectFile,
) -> std::result::Result<std::path::PathBuf, (StatusCode, Json<Value>)> {
    let parent = abs_path.parent().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "project path has no parent directory" })),
        )
    })?;
    let fname = abs_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid project filename" })),
            )
        })?;
    let bytes = serde_json::to_vec_pretty(file).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to serialize project: {e}") })),
        )
    })?;
    write_jailed_file_no_symlink(parent, fname, &bytes).await
}

#[derive(Deserialize)]
pub struct ZStudioProjectPathQuery {
    pub path: String,
}

/// `GET /api/zstudio/project?path=...` — inspects & returns a jailed `.zstudio.json` project.
pub async fn api_zstudio_project_get(
    State(state): State<WebState>,
    Query(q): Query<ZStudioProjectPathQuery>,
) -> Response {
    let (abs_path, file) = match load_jailed_project_file(&state, &q.path).await {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };
    Json(project_wire_response(&state, &abs_path, None, &file)).into_response()
}

#[derive(Deserialize, Default)]
pub struct ZStudioProjectSaveRequest {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub payload: Option<StudioProjectPayload>,
    #[serde(default)]
    pub patches: Option<Vec<ProjectPatchOp>>,
}

/// `POST /api/zstudio/project/save` — creates a new `.zstudio.json` under `hub:zstudio/projects/`
/// or applies transactional patches / payload update onto an existing jailed `.zstudio.json`.
pub async fn api_zstudio_project_save(
    State(state): State<WebState>,
    Json(req): Json<ZStudioProjectSaveRequest>,
) -> Response {
    if let Some(raw_path) = req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let (abs_path, mut file) = match load_jailed_project_file(&state, raw_path).await {
            Ok(v) => v,
            Err(err) => return err.into_response(),
        };
        if let Some(ref ops) = req.patches
            && !ops.is_empty()
        {
            if let Err(e) = apply_project_patches(&mut file, ops) {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        } else if let Some(next_payload) = req.payload {
            file.undo_stack.push(file.project.clone());
            if file.undo_stack.len() > zenko_zstudio::MAX_PROJECT_HISTORY {
                let excess = file.undo_stack.len() - zenko_zstudio::MAX_PROJECT_HISTORY;
                file.undo_stack.drain(0..excess);
            }
            file.redo_stack.clear();
            file.project = next_payload;
            file.revision = file.revision.saturating_add(1);
        } else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "provide `patches` or `payload` when updating an existing project" })),
            )
                .into_response();
        }
        let written = match persist_project_at_existing_path(&abs_path, &file).await {
            Ok(p) => p,
            Err(err) => return err.into_response(),
        };
        return Json(project_wire_response(&state, &written, None, &file)).into_response();
    }

    let Some(payload) = req.payload else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "creating a new .zstudio.json project requires `payload`" })),
        )
            .into_response();
    };
    let proj_dir = match ensure_zstudio_projects_dir(&state).await {
        Ok(d) => d,
        Err(err) => return err.into_response(),
    };
    let raw_name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("studio_project");
    let clean_slug = sanitize_filename(
        raw_name
            .strip_suffix(".zstudio.json")
            .unwrap_or(raw_name),
    );
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let filename = sanitize_filename(&format!("{clean_slug}_{ts}.zstudio.json"));
    let file = match payload {
        StudioProjectPayload::Canvas(spec) => StudioProjectFile::new_canvas(&clean_slug, spec),
        StudioProjectPayload::Motion(spec) => StudioProjectFile::new_motion(&clean_slug, spec),
        StudioProjectPayload::Photo(spec) => StudioProjectFile::new_photo(&clean_slug, spec),
        StudioProjectPayload::Nle(spec) => StudioProjectFile::new_nle(&clean_slug, spec),
        StudioProjectPayload::Material(spec) => StudioProjectFile::new_material(&clean_slug, spec),
    };
    let bytes = match serde_json::to_vec_pretty(&file) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("failed to serialize project: {e}") })),
            )
                .into_response();
        }
    };
    let written = match write_jailed_file_no_symlink(&proj_dir, &filename, &bytes).await {
        Ok(p) => p,
        Err(err) => return err.into_response(),
    };
    let fallback_hub = format!(
        "hub:{}/{PROJECTS_HUB_SUBDIR}/{filename}",
        zenko_core::HUB_SUBDIR_ZSTUDIO
    );
    Json(project_wire_response(&state, &written, Some(fallback_hub), &file)).into_response()
}

#[derive(Deserialize)]
pub struct ZStudioProjectHistoryRequest {
    pub path: String,
    pub op: String,
    #[serde(default)]
    pub steps: Option<usize>,
}

/// `POST /api/zstudio/project/history` — executes transactional `undo` / `redo` on a jailed `.zstudio.json`.
pub async fn api_zstudio_project_history(
    State(state): State<WebState>,
    Json(req): Json<ZStudioProjectHistoryRequest>,
) -> Response {
    let (abs_path, mut file) = match load_jailed_project_file(&state, &req.path).await {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };
    let steps = req.steps.unwrap_or(1).clamp(1, 16);
    let res = match req.op.trim().to_ascii_lowercase().as_str() {
        "undo" => file.undo(steps),
        "redo" => file.redo(steps),
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("unsupported history op `{other}` (use `undo` or `redo`)") })),
            )
                .into_response();
        }
    };
    if let Err(e) = res {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    let written = match persist_project_at_existing_path(&abs_path, &file).await {
        Ok(p) => p,
        Err(err) => return err.into_response(),
    };
    Json(project_wire_response(&state, &written, None, &file)).into_response()
}

#[derive(Deserialize, Default)]
pub struct ZStudioProjectPreviewRequest {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub payload: Option<StudioProjectPayload>,
    #[serde(default)]
    pub time_sec: Option<f64>,
}

/// `POST /api/zstudio/project/preview` — streams a fast in-memory live PNG (Canvas/Photo/Motion@t)
/// or GLB (Material) preview without mutating disk.
pub async fn api_zstudio_project_preview(
    State(state): State<WebState>,
    Json(req): Json<ZStudioProjectPreviewRequest>,
) -> Response {
    let payload = match req.payload {
        Some(p) => p,
        None => match req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => match load_jailed_project_file(&state, p).await {
                Ok((_, f)) => f.project,
                Err(err) => return err.into_response(),
            },
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "provide `path` or `payload` for project preview" })),
                )
                    .into_response();
            }
        },
    };
    let time_sec = req.time_sec.unwrap_or(0.0).max(0.0);

    match payload {
        StudioProjectPayload::Canvas(spec) => {
            let rendered = tokio::task::spawn_blocking(move || {
                render_studio_scene(&spec, StudioImageFormat::Png).map(|(b, _)| b)
            })
            .await;
            match rendered {
                Ok(Ok(png)) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "image/png")
                    .header(header::CACHE_CONTROL, "no-store")
                    .body(Body::from(png))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                Ok(Err(e)) => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response(),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("canvas preview worker failed: {e}") })),
                )
                    .into_response(),
            }
        }
        StudioProjectPayload::Motion(spec) => {
            let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<(Vec<u8>, f64, u16), String> {
                let compiled = spec.compile().map_err(|e| e.to_string())?;
                let dur = compiled.clock.duration_sec();
                let fps = compiled.clock.fps;
                let mut session = StudioRasterSession::new(compiled.width, compiled.height)
                    .map_err(|e| e.to_string())?;
                let pm = compiled
                    .render_pixmap_at_sec(&mut session, time_sec)
                    .map_err(|e| e.to_string())?;
                let png = pixmap_to_rgba_image(&pm)
                    .encode_png()
                    .map_err(|e| e.to_string())?;
                Ok((png, dur, fps))
            })
            .await;
            match rendered {
                Ok(Ok((png, dur, fps))) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "image/png")
                    .header(header::CACHE_CONTROL, "no-store")
                    .header("x-zstudio-duration-sec", format!("{dur:.3}"))
                    .header("x-zstudio-fps", fps.to_string())
                    .body(Body::from(png))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                Ok(Err(msg)) => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({ "error": msg })),
                )
                    .into_response(),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("motion preview worker failed: {e}") })),
                )
                    .into_response(),
            }
        }
        StudioProjectPayload::Photo(spec) => {
            let (src_path, _) = match resolve_jailed_zcraft_path(&state, &spec.source_path) {
                Ok(v) => v,
                Err(err) => return err.into_response(),
            };
            let bytes = match read_jailed_bytes(&src_path).await {
                Ok(b) => b,
                Err(err) => return err.into_response(),
            };
            let ops = spec.ops;
            let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<Vec<u8>, String> {
                let mut lin = decode_image_linear_f32(&bytes).map_err(|e| e.to_string())?;
                if lin.width.max(lin.height) > MAX_LIVE_PREVIEW_DIM {
                    let scale =
                        f64::from(MAX_LIVE_PREVIEW_DIM) / f64::from(lin.width.max(lin.height));
                    let nw = ((f64::from(lin.width) * scale).round() as u32).max(16);
                    let nh = ((f64::from(lin.height) * scale).round() as u32).max(16);
                    lin = resize_lanczos3_f32(&lin, nw, nh, None).map_err(|e| e.to_string())?;
                }
                if !ops.is_empty() {
                    let theme = resolve_theme(Some(DEFAULT_DECK_THEME_ID));
                    lin = apply_photo_pipeline_f32(lin, &ops, theme)
                        .map_err(|e| e.to_string())?
                        .0;
                }
                lin.to_rgba8().encode_png().map_err(|e| e.to_string())
            })
            .await;
            match rendered {
                Ok(Ok(png)) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "image/png")
                    .header(header::CACHE_CONTROL, "no-store")
                    .body(Body::from(png))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                Ok(Err(msg)) => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({ "error": msg })),
                )
                    .into_response(),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("photo preview worker failed: {e}") })),
                )
                    .into_response(),
            }
        }
        StudioProjectPayload::Material(spec) => {
            let preview_req = ZStudioMaterialPreviewRequest {
                preset: spec.preset,
                photo_path: spec.photo_path,
                primitive: spec.primitive,
                size: Some(
                    spec.size
                        .unwrap_or(DEFAULT_MATERIAL_PREVIEW_DIM)
                        .clamp(MIN_MATERIAL_MAP_DIM, MAX_MATERIAL_LIVE_PREVIEW_DIM),
                ),
                seed: Some(spec.seed),
                uv_scale: Some(spec.uv_scale),
                normal_scale: Some(spec.normal_scale),
                roughness_scale: Some(spec.roughness_scale),
                metallic_scale: Some(spec.metallic_scale),
                delight_strength: None,
                make_seamless: None,
                pack_preset: None,
                bit_depth_16: false,
                save: false,
            };
            api_zstudio_material_preview_glb(State(state), Json(preview_req)).await
        }
        StudioProjectPayload::Nle(spec) => Json(json!({
            "ok": true,
            "kind": "nle",
            "clip_count": spec.clips.len(),
            "track_count": spec.tracks.len(),
        }))
        .into_response(),
    }
}

#[derive(Deserialize)]
pub struct ZStudioProjectRenderRequest {
    pub path: String,
    #[serde(default)]
    pub format: Option<String>,
}

/// `POST /api/zstudio/project/render` — exports a persisted `.zstudio.json` project into `hub:zstudio/`.
pub async fn api_zstudio_project_render(
    State(state): State<WebState>,
    Json(req): Json<ZStudioProjectRenderRequest>,
) -> Response {
    let (_, file) = match load_jailed_project_file(&state, &req.path).await {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };
    let fmt_str = req
        .format
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let stem = sanitize_filename(&file.name);
    let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");

    match file.project {
        StudioProjectPayload::Material(spec) => {
            let pack = spec
                .pack_preset
                .as_deref()
                .and_then(|raw| serde_json::from_value::<ExportPackPreset>(json!(raw)).ok())
                .unwrap_or(ExportPackPreset::GltfOrm);
            let save_req = ZStudioMaterialPreviewRequest {
                preset: spec.preset,
                photo_path: spec.photo_path,
                primitive: spec.primitive,
                size: Some(
                    spec.size
                        .unwrap_or(DEFAULT_MATERIAL_MAP_DIM)
                        .clamp(MIN_MATERIAL_MAP_DIM, MAX_MATERIAL_SAVE_DIM),
                ),
                seed: Some(spec.seed),
                uv_scale: Some(spec.uv_scale),
                normal_scale: Some(spec.normal_scale),
                roughness_scale: Some(spec.roughness_scale),
                metallic_scale: Some(spec.metallic_scale),
                delight_strength: None,
                make_seamless: None,
                pack_preset: Some(pack),
                bit_depth_16: spec.bit_depth_16,
                save: true,
            };
            api_zstudio_material_preview_glb(State(state), Json(save_req)).await
        }
        StudioProjectPayload::Canvas(spec) => {
            let fmt = match fmt_str.as_str() {
                "svg" => StudioImageFormat::Svg,
                "webp" => StudioImageFormat::Webp,
                "pdf" => StudioImageFormat::Pdf,
                _ => StudioImageFormat::Png,
            };
            let ext = fmt.extension();
            let rendered = tokio::task::spawn_blocking(move || render_studio_scene(&spec, fmt)).await;
            let bytes = match rendered {
                Ok(Ok((b, _))) => b,
                Ok(Err(e)) => {
                    return (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": e.to_string() })),
                    )
                        .into_response();
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("canvas render worker failed: {e}") })),
                    )
                        .into_response();
                }
            };
            let vault_dir = match ensure_zstudio_vault_dir(&state).await {
                Ok(d) => d,
                Err(err) => return err.into_response(),
            };
            let fname = sanitize_filename(&format!("{stem}_{ts}.{ext}"));
            let written = match write_jailed_file_no_symlink(&vault_dir, &fname, &bytes).await {
                Ok(p) => p,
                Err(err) => return err.into_response(),
            };
            let hub_ref = resolve_hub_ref(&state, &written)
                .unwrap_or_else(|| format!("hub:{}/{fname}", zenko_core::HUB_SUBDIR_ZSTUDIO));
            Json(json!({
                "ok": true,
                "path": hub_ref,
                "hub_path": hub_ref,
                "filename": fname,
                "format": ext,
                "bytes": bytes.len(),
            }))
            .into_response()
        }
        StudioProjectPayload::Photo(spec) => {
            let (src_path, _) = match resolve_jailed_zcraft_path(&state, &spec.source_path) {
                Ok(v) => v,
                Err(err) => return err.into_response(),
            };
            let src_bytes = match read_jailed_bytes(&src_path).await {
                Ok(b) => b,
                Err(err) => return err.into_response(),
            };
            let want_16 = spec.bit_depth_16;
            let ops = spec.ops;
            let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<Vec<u8>, String> {
                let mut lin = decode_image_linear_f32(&src_bytes).map_err(|e| e.to_string())?;
                if !ops.is_empty() {
                    let theme = resolve_theme(Some(DEFAULT_DECK_THEME_ID));
                    lin = apply_photo_pipeline_f32(lin, &ops, theme)
                        .map_err(|e| e.to_string())?
                        .0;
                }
                match want_16 {
                    true => lin.encode_png_16bit().map_err(|e| e.to_string()),
                    false => lin.to_rgba8().encode_png().map_err(|e| e.to_string()),
                }
            })
            .await;
            let bytes = match rendered {
                Ok(Ok(b)) => b,
                Ok(Err(msg)) => {
                    return (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": msg })),
                    )
                        .into_response();
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("photo render worker failed: {e}") })),
                    )
                        .into_response();
                }
            };
            let vault_dir = match ensure_zstudio_vault_dir(&state).await {
                Ok(d) => d,
                Err(err) => return err.into_response(),
            };
            let fname = sanitize_filename(&format!("{stem}_{ts}.png"));
            let written = match write_jailed_file_no_symlink(&vault_dir, &fname, &bytes).await {
                Ok(p) => p,
                Err(err) => return err.into_response(),
            };
            let hub_ref = resolve_hub_ref(&state, &written)
                .unwrap_or_else(|| format!("hub:{}/{fname}", zenko_core::HUB_SUBDIR_ZSTUDIO));
            Json(json!({
                "ok": true,
                "path": hub_ref,
                "hub_path": hub_ref,
                "filename": fname,
                "format": "png",
                "bytes": bytes.len(),
            }))
            .into_response()
        }
        StudioProjectPayload::Motion(spec) => {
            let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<(Vec<u8>, &'static str), String> {
                match fmt_str.as_str() {
                    "gif" => {
                        let (b, _) = render_studio_animation(&spec, StudioAnimFormat::Gif)
                            .map_err(|e| e.to_string())?;
                        Ok((b, "gif"))
                    }
                    "webm" => {
                        let (b, _) = render_studio_video(
                            &spec,
                            StudioVideoFormat::Webm,
                            VideoEncoderMode::Auto,
                            None,
                        )
                        .map_err(|e| e.to_string())?;
                        Ok((b, "webm"))
                    }
                    _ => {
                        let (b, _) = render_studio_video(
                            &spec,
                            StudioVideoFormat::Mp4,
                            VideoEncoderMode::Auto,
                            None,
                        )
                        .map_err(|e| e.to_string())?;
                        Ok((b, "mp4"))
                    }
                }
            })
            .await;
            let (bytes, ext) = match rendered {
                Ok(Ok(v)) => v,
                Ok(Err(msg)) => {
                    return (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": msg })),
                    )
                        .into_response();
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("motion render worker failed: {e}") })),
                    )
                        .into_response();
                }
            };
            let vault_dir = match ensure_zstudio_vault_dir(&state).await {
                Ok(d) => d,
                Err(err) => return err.into_response(),
            };
            let fname = sanitize_filename(&format!("{stem}_{ts}.{ext}"));
            let written = match write_jailed_file_no_symlink(&vault_dir, &fname, &bytes).await {
                Ok(p) => p,
                Err(err) => return err.into_response(),
            };
            let hub_ref = resolve_hub_ref(&state, &written)
                .unwrap_or_else(|| format!("hub:{}/{fname}", zenko_core::HUB_SUBDIR_ZSTUDIO));
            Json(json!({
                "ok": true,
                "path": hub_ref,
                "hub_path": hub_ref,
                "filename": fname,
                "format": ext,
                "bytes": bytes.len(),
            }))
            .into_response()
        }
        StudioProjectPayload::Nle(mut spec) => {
            for clip in &mut spec.clips {
                match resolve_jailed_zcraft_path(&state, &clip.path) {
                    Ok((abs, _)) => clip.path = abs.display().to_string(),
                    Err(err) => return err.into_response(),
                }
            }
            let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<(Vec<u8>, &'static str), String> {
                match fmt_str.as_str() {
                    "otio" => Ok((
                        export_nle_to_otio_json(&spec)
                            .map_err(|e| e.to_string())?
                            .into_bytes(),
                        "otio",
                    )),
                    "edl" => Ok((export_nle_to_edl(&spec).into_bytes(), "edl")),
                    "fcpxml" => Ok((
                        export_nle_to_fcpxml(&spec)
                            .map_err(|e| e.to_string())?
                            .into_bytes(),
                        "fcpxml",
                    )),
                    _ => {
                        let (b, _) =
                            render_nle_edit(&spec, StudioVideoFormat::Mp4, VideoEncoderMode::Auto, None)
                                .map_err(|e| e.to_string())?;
                        Ok((b, "mp4"))
                    }
                }
            })
            .await;
            let (bytes, ext) = match rendered {
                Ok(Ok(v)) => v,
                Ok(Err(msg)) => {
                    return (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        Json(json!({ "error": msg })),
                    )
                        .into_response();
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("NLE render worker failed: {e}") })),
                    )
                        .into_response();
                }
            };
            let vault_dir = match ensure_zstudio_vault_dir(&state).await {
                Ok(d) => d,
                Err(err) => return err.into_response(),
            };
            let fname = sanitize_filename(&format!("{stem}_{ts}.{ext}"));
            let written = match write_jailed_file_no_symlink(&vault_dir, &fname, &bytes).await {
                Ok(p) => p,
                Err(err) => return err.into_response(),
            };
            let hub_ref = resolve_hub_ref(&state, &written)
                .unwrap_or_else(|| format!("hub:{}/{fname}", zenko_core::HUB_SUBDIR_ZSTUDIO));
            Json(json!({
                "ok": true,
                "path": hub_ref,
                "hub_path": hub_ref,
                "filename": fname,
                "format": ext,
                "bytes": bytes.len(),
            }))
            .into_response()
        }
    }
}
