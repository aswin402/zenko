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
use std::path::Path as StdPath;
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, resolve_theme};
use zenko_zstudio::{
    COLOR_GRADE_PRESET_TABLE, DEFAULT_MIN_SHOT_SEC, DEFAULT_SCENE_CUT_THRESHOLD, NleClip,
    NleColorGrade, NleEditSpec, PhotoOp, RefineEdgeParams, SmartSelectMode, StudioVideoFormat,
    ToneRecoverySpec, VideoEncoderMode, WarpStabilizeSpec, apply_photo_pipeline_f32,
    decode_image_linear_f32, detect_scene_cuts_file, export_nle_to_edl, export_nle_to_fcpxml,
    export_nle_to_otio_json, probe_media_metadata, render_nle_edit, resize_lanczos3_f32,
};

const MAX_LIVE_PREVIEW_DIM: u32 = 1280;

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

fn ensure_zstudio_vault_dir(state: &WebState) -> std::result::Result<std::path::PathBuf, (StatusCode, Json<Value>)> {
    let dir = state
        .runtime
        .config()
        .resolved_hub_dir()
        .join(zenko_core::HUB_SUBDIR_ZSTUDIO);
    std::fs::create_dir_all(&dir).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to prepare zstudio vault dir: {e}") })),
        )
    })?;
    std::fs::canonicalize(&dir).map_err(|e| {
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
    let bytes = match read_jailed_bytes(&src_path).await {
        Ok(b) => b,
        Err(err) => return err.into_response(),
    };

    let ops = build_live_darkroom_ops(&req);
    let save_mode = req.save;
    let want_16bit = save_mode && req.bit_depth == Some(16);

    let rendered = tokio::task::spawn_blocking(move || -> std::result::Result<(Vec<u8>, u32, u32), String> {
        let mut lin = decode_image_linear_f32(&bytes).map_err(|e| e.to_string())?;
        if !save_mode && lin.width.max(lin.height) > MAX_LIVE_PREVIEW_DIM {
            let scale = f64::from(MAX_LIVE_PREVIEW_DIM) / f64::from(lin.width.max(lin.height));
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

    let vault_dir = match ensure_zstudio_vault_dir(&state) {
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

    let vault_dir = match ensure_zstudio_vault_dir(&state) {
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
