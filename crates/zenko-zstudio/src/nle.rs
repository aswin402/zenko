//! Pure-Rust Nonlinear Video Editor (`edit_video`) & OpenTimelineIO (`.otio`) Exporter
//! (Wave 4 — inspired by `storytold/filmcraft`, zero regex, zero new external crates).
//!
//! Capabilities:
//! - Multi-clip Trim, Split, Stitch & Speed Ramping (`0.25x..=4.0x` with chained pitch-safe `atempo`)
//! - Smooth inter-clip transitions (`cut`, `crossfade`, `fade_black`, `wipe_left`, `wipe_up`, `slide_left`, `iris`)
//! - Color grading (all 6 ZStudio presets + exposure/contrast/saturation/gamma + `.cube` 3D LUTs)
//! - Crop, Rotate, Flip & aspect-safe Resize/Letterbox reflow
//! - Timed picture-in-picture PNG/WebP OR dynamically compiled ZStudio `StudioCanvasSpec` vector overlays
//! - Dual backend: host `ffmpeg` filtergraph DAG (zero shell injection) + 100% pure-Rust GIF/WebP/PNG clip NLE engine
//! - Industry-standard OpenTimelineIO (`Timeline.1` `.otio`) export for DaVinci Resolve / Premiere / Kdenlive / Blender

use crate::captions::CaptionStyle;
use crate::compositor::{CinemaFxOp, apply_cinema_fx_stack_linear};
use crate::constants::{
    DEFAULT_ANIM_FPS, DEFAULT_SCENE_DURATION_SEC, MAX_ANIM_DIM, MAX_ANIM_FPS, MAX_ANIM_FRAMES,
    StudioImageFormat, StudioVideoFormat, VideoEncoderMode, resolve_canvas_preset,
};
use crate::darkroom::{
    ColorWheelsSpec, HslColorMixerSpec, LinearImageF32, ToneRecoverySpec,
};
use crate::encode_video::{
    append_ffmpeg_video_codec_args, encode_pixmaps_to_video, ffmpeg_is_available,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle_ops::{
    AnimatedPowerWindow, MAX_MULTITRACK_LANES, NleAdjustmentClip, NleVideoTrack, ProxyPolicy,
    SpeedRampCurve, WarpStabilizeSpec, apply_auto_reframe_frames, interpolate_frame_optical_flow,
    render_nle_unified_streaming,
};
use crate::photo_ops::{
    BlendMode, PhotoOp, RgbaImage, apply_photo_pipeline, composite_layer, decode_image_rgba,
    pixmap_to_rgba_image,
};
use crate::render_raster::{composite_pixmaps_transition, rgba8_to_premul_pixmap};
use crate::render_studio_scene;
use crate::scene::{BackgroundSpec, ImageFit, StudioCanvasSpec};
use crate::timeline::{
    CaptionCue, SceneTransitionKind, StudioMotionSpec, build_caption_layer_node,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vello_cpu::Pixmap;
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, resolve_theme};

pub const MAX_NLE_CLIPS: usize = 32;
pub const MAX_NLE_OVERLAYS: usize = 16;

/// Supported inter-clip transitions for `edit_video`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NleTransitionKind {
    #[default]
    Cut,
    Crossfade,
    FadeBlack,
    WipeLeft,
    WipeUp,
    SlideLeft,
    Iris,
    /// FilmCraft bidirectional pyramidal Lucas-Kanade optical-flow Morph Cut for seamless jump cuts.
    MorphCut,
}

impl NleTransitionKind {
    pub const fn ffmpeg_xfade_name(self) -> Option<&'static str> {
        match self {
            Self::Cut => None,
            Self::Crossfade => Some("fade"),
            Self::FadeBlack => Some("fadeblack"),
            Self::WipeLeft => Some("wipeleft"),
            Self::WipeUp => Some("wipeup"),
            Self::SlideLeft => Some("slideleft"),
            Self::Iris => Some("circleopen"),
            Self::MorphCut => Some("smoothleft"),
        }
    }

    pub const fn pure_rust_transition(self) -> SceneTransitionKind {
        match self {
            Self::Cut => SceneTransitionKind::Cut,
            Self::Crossfade | Self::FadeBlack | Self::MorphCut => SceneTransitionKind::Crossfade,
            Self::WipeLeft | Self::SlideLeft => SceneTransitionKind::WipeLeft,
            Self::WipeUp => SceneTransitionKind::WipeUp,
            Self::Iris => SceneTransitionKind::Iris,
        }
    }

    pub const fn otio_transition_type(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Crossfade | Self::FadeBlack => "SMPTE_Dissolve",
            Self::WipeLeft | Self::WipeUp | Self::SlideLeft | Self::Iris | Self::MorphCut => {
                "Custom_Transition"
            }
        }
    }
}

/// Non-destructive per-clip or master-timeline color grade & 3D LUT spec.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NleColorGrade {
    /// Named ZStudio LUT preset (`obsidian_cinema`, `vermilion_warm`, `arctic_cool`, `matte_film`, `high_contrast_bw`, `golden_hour`).
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub exposure: Option<f32>,
    #[serde(default)]
    pub contrast: Option<f32>,
    #[serde(default)]
    pub saturation: Option<f32>,
    #[serde(default)]
    pub gamma: Option<f32>,
    /// Optional resolved `.cube` 3D LUT file path.
    #[serde(default)]
    pub lut_cube_path: Option<String>,
    /// Optional inline `.cube` 3D LUT text.
    #[serde(default)]
    pub lut_cube_text: Option<String>,
    /// Blend strength in `[0.0, 1.0]` (default `1.0`).
    #[serde(default)]
    pub strength: Option<f32>,
    /// Optional 32-bit scene-referred linear Tone Recovery (Highlights/Shadows/Whites/Blacks + parametric curve).
    #[serde(default)]
    pub tone_recovery: Option<ToneRecoverySpec>,
    /// Optional 8-band OkLCh selective HSL Color Mixer with skin-tone protection.
    #[serde(default)]
    pub hsl_mixer: Option<HslColorMixerSpec>,
    /// Optional 3-way Shadows/Midtones/Highlights + Global Oklab Color Wheels.
    #[serde(default)]
    pub color_wheels: Option<ColorWheelsSpec>,
    /// Optional master RGB Fritsch-Carlson monotone cubic tone curve points `[[x, y], ...]`.
    #[serde(default)]
    pub curves_rgb: Option<Vec<[f32; 2]>>,
}

impl NleColorGrade {
    pub fn is_noop(&self) -> bool {
        self.preset.is_none()
            && self.exposure.is_none()
            && self.contrast.is_none()
            && self.saturation.is_none()
            && self.gamma.is_none()
            && self.lut_cube_path.is_none()
            && self.lut_cube_text.is_none()
            && self.tone_recovery.is_none()
            && self.hsl_mixer.is_none()
            && self.color_wheels.is_none()
            && self.curves_rgb.as_ref().is_none_or(Vec::is_empty)
    }

    pub fn needs_rust_darkroom(&self) -> bool {
        self.tone_recovery.is_some()
            || self.hsl_mixer.is_some()
            || self.color_wheels.is_some()
            || self.curves_rgb.as_ref().is_some_and(|c| !c.is_empty())
    }
}

/// Single clip on the NLE video timeline (video file, animated GIF/WebP, or still PNG/WebP).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NleClip {
    /// Source file path (jailed/resolved before execution).
    pub path: String,
    #[serde(default)]
    pub label: Option<String>,
    /// Trim in-point in source seconds (default `0.0`).
    #[serde(default)]
    pub start_sec: Option<f64>,
    /// Trim out-point in source seconds.
    #[serde(default)]
    pub end_sec: Option<f64>,
    /// Explicit clip duration in source seconds (overrides `end_sec`; required/default 2.5s for still images).
    #[serde(default)]
    pub duration_sec: Option<f64>,
    /// Playback speed multiplier (`0.25..=4.0`, default `1.0`).
    #[serde(default)]
    pub speed: Option<f32>,
    /// Mute this clip's source audio track.
    #[serde(default)]
    pub mute: bool,
    /// Relative audio gain in dB for this clip's source audio.
    #[serde(default)]
    pub volume_db: Option<f32>,
    /// Incoming transition from the previous clip.
    #[serde(default)]
    pub transition_in: NleTransitionKind,
    /// Incoming transition duration in seconds (default `0.4` when non-Cut).
    #[serde(default)]
    pub transition_sec: Option<f32>,
    /// Optional pixel crop `[x, y, width, height]` before scaling.
    #[serde(default)]
    pub crop: Option<[u32; 4]>,
    /// Optional clockwise rotation (`0`, `90`, `180`, `270`).
    #[serde(default)]
    pub rotate_deg: Option<i32>,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub grade: Option<NleColorGrade>,
    /// Explicit start timestamp on the master timeline in seconds (for upper multitrack lanes `V2/V3`).
    #[serde(default)]
    pub timeline_start_sec: Option<f64>,
    /// Optional picture-in-picture horizontal placement on upper tracks (`V2/V3`).
    #[serde(default)]
    pub x: Option<i32>,
    /// Optional picture-in-picture vertical placement on upper tracks (`V2/V3`).
    #[serde(default)]
    pub y: Option<i32>,
    /// Optional explicit scaled width for upper track clips.
    #[serde(default)]
    pub width: Option<u32>,
    /// Optional explicit scaled height for upper track clips.
    #[serde(default)]
    pub height: Option<u32>,
    /// Optional opacity in `[0.0, 1.0]` for upper track clips.
    #[serde(default)]
    pub opacity: Option<f32>,
    /// Optional 16-mode compositing blend mode for upper track clips.
    #[serde(default)]
    pub blend_mode: Option<BlendMode>,
    /// Optional 32-bit float linear Cinema VFX stack applied per clip.
    #[serde(default)]
    pub cinema_fx: Vec<CinemaFxOp>,
    /// Optional smooth cubic Bézier speed-ramping velocity curve (integrated into source time).
    #[serde(default)]
    pub speed_ramp: Option<SpeedRampCurve>,
    /// Optional J-cut audio lead-in seconds before the video cut point.
    #[serde(default)]
    pub audio_lead_in_sec: Option<f64>,
    /// Optional L-cut audio tail-out seconds extending past the video cut point.
    #[serde(default)]
    pub audio_tail_out_sec: Option<f64>,
    /// Optional Chunked Warp Stabilizer specification for handheld camera shake removal.
    #[serde(default)]
    pub stabilize: Option<WarpStabilizeSpec>,
    /// Optional animated tracked Bézier Power Window masking this clip's grade & Cinema VFX.
    #[serde(default)]
    pub power_window: Option<AnimatedPowerWindow>,
}

/// Timed visual overlay composited on top of the stitched video timeline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NleOverlay {
    /// Path to an existing PNG/WebP watermark, logo, or badge.
    #[serde(default)]
    pub path: Option<String>,
    /// Alternatively, compile an inline ZStudio `StudioCanvasSpec` to a crisp RGBA overlay PNG on the fly!
    #[serde(default)]
    pub canvas: Option<StudioCanvasSpec>,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub start_sec: Option<f64>,
    #[serde(default)]
    pub end_sec: Option<f64>,
    #[serde(default)]
    pub opacity: Option<f32>,
}

/// Full declarative Nonlinear Video Edit specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NleEditSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u16>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub clips: Vec<NleClip>,
    /// Additional composited video tracks (`V2`, `V3`, ...) rendered above `V1` (`clips`).
    #[serde(default)]
    pub tracks: Vec<NleVideoTrack>,
    #[serde(default)]
    pub overlays: Vec<NleOverlay>,
    #[serde(default)]
    pub grade: Option<NleColorGrade>,
    #[serde(default)]
    pub captions: Vec<CaptionCue>,
    #[serde(default)]
    pub caption_style: CaptionStyle,
    /// Automatically track visual saliency (Sobel + skin prior + damped spring) when reframing aspect ratios.
    #[serde(default)]
    pub auto_reframe: bool,
    /// Non-destructive Timeline Adjustment Clips affecting all composited layers beneath them.
    #[serde(default)]
    pub adjustment_clips: Vec<NleAdjustmentClip>,
    /// Proxy media policy (`OriginalOnly` or `PreferProxyIfPresent` for fast preview renders).
    #[serde(default)]
    pub proxy_policy: ProxyPolicy,
}

impl NleEditSpec {
    pub fn resolve_output_dims(&self) -> ZStudioResult<(u32, u32)> {
        let preset = self.preset.as_deref().and_then(resolve_canvas_preset);
        let w = self
            .width
            .or_else(|| preset.map(|p| p.width))
            .unwrap_or(1280);
        let h = self
            .height
            .or_else(|| preset.map(|p| p.height))
            .unwrap_or(720);
        if w < 32 || h < 32 || w > MAX_ANIM_DIM || h > MAX_ANIM_DIM {
            return Err(ZStudioError::DimensionLimit {
                message: format!(
                    "NLE output dimensions {w}x{h} outside allowed range 32..={MAX_ANIM_DIM}"
                ),
            });
        }
        // Guarantee even H.264/VP9 pixel dimensions cleanly.
        Ok(((w + 1) & !1, (h + 1) & !1))
    }

    pub fn resolved_fps(&self) -> u16 {
        self.fps
            .unwrap_or(DEFAULT_ANIM_FPS)
            .clamp(1, MAX_ANIM_FPS)
    }

    /// Estimates combined timeline duration in seconds (accounting for speeds & transition overlaps).
    pub fn estimate_duration_sec(&self) -> f64 {
        let mut total = 0.0_f64;
        for (i, clip) in self.clips.iter().enumerate() {
            let src_dur = clip_requested_source_duration(clip).unwrap_or(DEFAULT_SCENE_DURATION_SEC as f64);
            let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let eff_dur = (src_dur / spd).max(0.1);
            let overlap = if i > 0 && !matches!(clip.transition_in, NleTransitionKind::Cut) {
                f64::from(clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0))
                    .min(eff_dur * 0.45)
                    .min(total * 0.45)
            } else {
                0.0
            };
            total += eff_dur - overlap;
        }
        total.max(0.1)
    }
}

pub(crate) fn clip_requested_source_duration(clip: &NleClip) -> Option<f64> {
    let start = clip.start_sec.unwrap_or(0.0).max(0.0);
    if let Some(d) = clip.duration_sec {
        return Some(d.max(0.1));
    }
    if let Some(end) = clip.end_sec
        && end > start + 0.05
    {
        return Some(end - start);
    }
    None
}

/// Structured receipt returned after rendering an NLE edit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NleReceipt {
    pub format: String,
    pub encoder_used: String,
    pub width: u32,
    pub height: u32,
    pub fps: u16,
    pub clip_count: usize,
    #[serde(default)]
    pub track_count: usize,
    pub overlay_count: usize,
    #[serde(default)]
    pub caption_count: usize,
    pub duration_sec: f64,
    pub has_audio: bool,
    pub bytes: usize,
}

/// Executes an `NleEditSpec` using host `ffmpeg` when selected/available (full MP4/WebM/MOV/MKV
/// container & audio stream support) or pure-Rust decoding + compositing + H.264 MP4 muxing for
/// GIF/WebP/PNG clips (zero external dependencies).
pub fn render_nle_edit(
    spec: &NleEditSpec,
    format: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, NleReceipt)> {
    if spec.clips.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "`clips` array must contain at least one clip for `edit_video`",
            "Pass `clips: [{ path: \"...\", start_sec: 0.0, end_sec: 3.0 }]`.",
        ));
    }
    if spec.clips.len() > MAX_NLE_CLIPS {
        return Err(ZStudioError::SceneLimit {
            message: format!("NLE edit exceeds max {MAX_NLE_CLIPS} clips"),
        });
    }
    if 1 + spec.tracks.len() > MAX_MULTITRACK_LANES {
        return Err(ZStudioError::SceneLimit {
            message: format!("NLE edit exceeds max {MAX_MULTITRACK_LANES} video tracks"),
        });
    }
    if spec.overlays.len() > MAX_NLE_OVERLAYS {
        return Err(ZStudioError::SceneLimit {
            message: format!("NLE edit exceeds max {MAX_NLE_OVERLAYS} overlays"),
        });
    }

    let (width, height) = spec.resolve_output_dims()?;
    let fps = spec.resolved_fps();

    let all_pure_rust_decodable = spec.clips.iter().all(|c| is_pure_rust_clip_path(&c.path))
        && spec
            .tracks
            .iter()
            .filter(|t| t.visible)
            .flat_map(|t| t.clips.iter())
            .all(|c| is_pure_rust_clip_path(&c.path));
    let needs_rust_video_engine = spec.auto_reframe
        || spec
            .grade
            .as_ref()
            .is_some_and(NleColorGrade::needs_rust_darkroom)
        || spec.clips.iter().any(|c| {
            matches!(c.transition_in, NleTransitionKind::MorphCut)
                || !c.cinema_fx.is_empty()
                || c.grade
                    .as_ref()
                    .is_some_and(NleColorGrade::needs_rust_darkroom)
                || c.power_window.is_some()
                || c.speed_ramp.as_ref().is_some_and(|r| !r.is_empty())
                || c.stabilize.is_some()
        })
        || !spec.adjustment_clips.is_empty()
        || spec.tracks.iter().filter(|t| t.visible).any(|t| {
            !matches!(t.blend_mode, BlendMode::Normal)
                || t.clips.iter().any(|c| {
                    !c.cinema_fx.is_empty()
                        || c.blend_mode
                            .is_some_and(|bm| !matches!(bm, BlendMode::Normal))
                        || c.grade
                            .as_ref()
                            .is_some_and(NleColorGrade::needs_rust_darkroom)
                })
        });

    let has_ffmpeg = ffmpeg_is_available();

    // 1. Unified Streaming Rust 32-bit Linear VFX/Grading/Blend/MorphCut/AutoReframe Bridge:
    // Works identically on compressed `.mp4`/`.mov`/`.webm`/`.mkv` AND pure-Rust media with bounded RAM!
    if needs_rust_video_engine && !matches!(encoder_mode, VideoEncoderMode::PureRust) && has_ffmpeg {
        match render_nle_unified_streaming(spec, width, height, fps, format, audio_wav) {
            Ok(out) => return Ok(out),
            Err(e) if !all_pure_rust_decodable || matches!(encoder_mode, VideoEncoderMode::Ffmpeg) => {
                return Err(e);
            }
            Err(_) => {
                // Seamless fallback to pure-Rust NLE when clips are GIF/WebP/PNG/JPEG.
            }
        }
    }

    // 2. Fast direct FFmpeg filtergraph DAG for simple cuts/trims/basic eq without Rust-only VFX.
    let use_direct_ffmpeg = match encoder_mode {
        VideoEncoderMode::PureRust => false,
        VideoEncoderMode::Ffmpeg => true,
        VideoEncoderMode::Auto => has_ffmpeg && !needs_rust_video_engine,
    };

    if use_direct_ffmpeg {
        match render_nle_with_ffmpeg(spec, width, height, fps, format, audio_wav) {
            Ok(out) => return Ok(out),
            Err(e) if matches!(encoder_mode, VideoEncoderMode::Ffmpeg) || !all_pure_rust_decodable => {
                return Err(e);
            }
            Err(_) => {
                // Seamless fallback to pure-Rust NLE when clips are GIF/WebP/PNG/JPEG.
            }
        }
    }

    if !all_pure_rust_decodable {
        return Err(ZStudioError::encode(
            "editing compressed video containers (`.mp4`/`.webm`/`.mov`) requires host `ffmpeg`; pure-Rust NLE natively supports `.gif`, `.webp`, `.png`, and `.jpg` clips",
        ));
    }

    render_nle_pure_rust(spec, width, height, fps, format, encoder_mode, audio_wav)
}

pub(crate) fn is_pure_rust_clip_path(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "gif" | "webp" | "png" | "jpg" | "jpeg")
}

pub(crate) fn is_still_image_path(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp")
}

pub(crate) fn prepare_overlay_canvas(canvas: &StudioCanvasSpec) -> StudioCanvasSpec {
    let mut prepared = canvas.clone();
    if prepared.background.is_none() {
        prepared.background = Some(BackgroundSpec::Solid {
            color: "#00000000".into(),
        });
    }
    if prepared.padding.is_none() {
        prepared.padding = Some(0.0);
    }
    prepared
}

// ── Path A: Structured Host FFmpeg Filtergraph DAG ───────────────────────────

#[derive(Debug, Clone, Copy)]
pub(crate) struct ProbedClipMeta {
    pub(crate) duration_sec: f64,
    pub(crate) has_audio: bool,
}

pub(crate) fn probe_clip_meta(path: &str) -> ProbedClipMeta {
    if is_still_image_path(path) {
        return ProbedClipMeta {
            duration_sec: DEFAULT_SCENE_DURATION_SEC as f64,
            has_audio: false,
        };
    }
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "json",
            path,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();

    let Ok(out) = output else {
        return ProbedClipMeta {
            duration_sec: DEFAULT_SCENE_DURATION_SEC as f64,
            has_audio: false,
        };
    };
    let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) else {
        return ProbedClipMeta {
            duration_sec: DEFAULT_SCENE_DURATION_SEC as f64,
            has_audio: false,
        };
    };
    let dur = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.05)
        .unwrap_or(DEFAULT_SCENE_DURATION_SEC as f64);
    let has_audio = val
        .get("streams")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .any(|st| st.get("codec_type").and_then(Value::as_str) == Some("audio"))
        });
    ProbedClipMeta {
        duration_sec: dur,
        has_audio,
    }
}

fn render_nle_with_ffmpeg(
    spec: &NleEditSpec,
    width: u32,
    height: u32,
    fps: u16,
    format: StudioVideoFormat,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, NleReceipt)> {
    let unique = format!(
        "zenko_nle_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let tmp_dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&tmp_dir)?;

    let res = (|| -> ZStudioResult<(Vec<u8>, NleReceipt)> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);

        let mut clip_eff_durs: Vec<f64> = Vec::with_capacity(spec.clips.len());
        let mut clip_metas: Vec<ProbedClipMeta> = Vec::with_capacity(spec.clips.len());
        let mut any_clip_audio = false;

        // 1. Add clip inputs
        for clip in &spec.clips {
            let meta = probe_clip_meta(&clip.path);
            let start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let raw_dur = clip_requested_source_duration(clip)
                .unwrap_or_else(|| (meta.duration_sec - start).max(0.2));
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let eff_dur = (raw_dur / speed).max(0.1);

            if is_still_image_path(&clip.path) {
                cmd.args([
                    "-loop",
                    "1",
                    "-t",
                    &format!("{raw_dur:.4}"),
                    "-i",
                    &clip.path,
                ]);
            } else {
                cmd.args(["-i", &clip.path]);
            }
            if meta.has_audio && !clip.mute {
                any_clip_audio = true;
            }
            clip_metas.push(meta);
            clip_eff_durs.push(eff_dur);
        }

        // 2. Materialize overlay PNGs & add as inputs
        let overlay_input_base = spec.clips.len();
        let mut overlay_paths: Vec<PathBuf> = Vec::with_capacity(spec.overlays.len());
        for (oi, ov) in spec.overlays.iter().enumerate() {
            if let Some(ref p) = ov.path {
                let pb = PathBuf::from(p);
                cmd.args(["-i", p]);
                overlay_paths.push(pb);
            } else if let Some(ref canvas) = ov.canvas {
                let prepared = prepare_overlay_canvas(canvas);
                let (png, _) = render_studio_scene(&prepared, StudioImageFormat::Png)?;
                let p = tmp_dir.join(format!("overlay_{oi}.png"));
                std::fs::write(&p, png)?;
                cmd.arg("-i").arg(&p);
                overlay_paths.push(p);
            } else {
                return Err(ZStudioError::invalid_arg(
                    format!("overlays[{oi}] requires either `path` or `canvas`"),
                    "Provide an image `path` or inline ZStudio `canvas` spec for each overlay.",
                ));
            }
        }

        // 2b. Add upper multitrack (`V2/V3..`) clips as inputs
        struct UpperClipInput {
            input_idx: usize,
            track_opacity: f32,
            clip: NleClip,
            meta: ProbedClipMeta,
            tl_start: f64,
            eff_dur: f64,
        }
        let mut next_input_idx = overlay_input_base + overlay_paths.len();
        let mut upper_inputs: Vec<UpperClipInput> = Vec::new();
        for track in spec.tracks.iter().filter(|t| t.visible) {
            let mut lane_cursor = 0.0_f64;
            for clip in &track.clips {
                let meta = probe_clip_meta(&clip.path);
                let start = clip.start_sec.unwrap_or(0.0).max(0.0);
                let raw_dur = clip_requested_source_duration(clip)
                    .unwrap_or_else(|| (meta.duration_sec - start).max(0.2));
                let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
                let eff_dur = (raw_dur / speed).max(0.1);
                let tl_start = clip.timeline_start_sec.unwrap_or(lane_cursor).max(0.0);
                lane_cursor = tl_start + eff_dur;

                if is_still_image_path(&clip.path) {
                    cmd.args([
                        "-loop",
                        "1",
                        "-t",
                        &format!("{raw_dur:.4}"),
                        "-i",
                        &clip.path,
                    ]);
                } else {
                    cmd.args(["-i", &clip.path]);
                }
                upper_inputs.push(UpperClipInput {
                    input_idx: next_input_idx,
                    track_opacity: track.opacity.clamp(0.0, 1.0),
                    clip: clip.clone(),
                    meta,
                    tl_start,
                    eff_dur,
                });
                next_input_idx += 1;
            }
        }

        // 2c. Materialize burned-in caption PNGs (`LowerThird`, `KaraokePill`, `KineticSlam`)
        let mut caption_overlays: Vec<(usize, f64, f64)> = Vec::new();
        if !spec.captions.is_empty() {
            let cap_theme_id = spec.theme.clone().or_else(|| Some(DEFAULT_DECK_THEME_ID.into()));
            for (ci, cue) in spec.captions.iter().enumerate() {
                let s = f64::from(cue.start_sec.max(0.0));
                let e = f64::from(cue.end_sec.max(cue.start_sec + 0.1));
                let mid = (s + e) * 0.5;
                if let Some(png) = render_nle_caption_png(
                    cue,
                    mid,
                    width,
                    height,
                    spec.caption_style,
                    cap_theme_id.as_deref(),
                )? {
                    let cp = tmp_dir.join(format!("caption_{ci}.png"));
                    std::fs::write(&cp, png)?;
                    cmd.arg("-i").arg(&cp);
                    caption_overlays.push((next_input_idx, s, e));
                    next_input_idx += 1;
                }
            }
        }

        // 3. Optional external soundtrack / BGM / SFX WAV input
        let extra_audio_input_idx = if let Some(wav) = audio_wav {
            let ap = tmp_dir.join("nle_audio.wav");
            std::fs::write(&ap, wav)?;
            cmd.arg("-i").arg(&ap);
            Some(next_input_idx)
        } else {
            None
        };

        // 4. Construct deterministic filter_complex DAG
        let mut filters: Vec<String> = Vec::new();
        let mut lut_counter = 0usize;

        for (i, clip) in spec.clips.iter().enumerate() {
            let meta = clip_metas[i];
            let start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let src_dur = clip_requested_source_duration(clip)
                .unwrap_or_else(|| (meta.duration_sec - start).max(0.2));
            let end = start + src_dur;
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));

            let mut v_chain = Vec::new();
            if !is_still_image_path(&clip.path) {
                v_chain.push(format!("trim=start={start:.4}:end={end:.4}"));
            }
            v_chain.push(format!("setpts=(PTS-STARTPTS)/{speed:.4}"));
            if let Some([cx, cy, cw, ch]) = clip.crop
                && cw > 0
                && ch > 0
            {
                v_chain.push(format!("crop={cw}:{ch}:{cx}:{cy}"));
            }
            match clip.rotate_deg.unwrap_or(0).rem_euclid(360) {
                90 => v_chain.push("transpose=1".into()),
                180 => v_chain.push("hflip,vflip".into()),
                270 => v_chain.push("transpose=2".into()),
                _ => {}
            }
            if clip.flip_h {
                v_chain.push("hflip".into());
            }
            if clip.flip_v {
                v_chain.push("vflip".into());
            }
            v_chain.push(format!(
                "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=#0a0a0b,setsar=1,fps={fps},settb=1/{fps}"
            ));
            if let Some(ref g) = clip.grade
                && !g.is_noop()
            {
                append_ffmpeg_grade_filters(&mut v_chain, g, &tmp_dir, &mut lut_counter)?;
            }
            v_chain.push("format=rgba".into());
            filters.push(format!("[{i}:v]{}[v{i}]", v_chain.join(",")));

            // Audio stream per clip (only built when at least one clip contributes audio)
            if any_clip_audio {
                let eff_dur = clip_eff_durs[i];
                if meta.has_audio && !clip.mute {
                    let mut a_chain = vec![
                        format!("atrim=start={start:.4}:end={end:.4}"),
                        "asetpts=PTS-STARTPTS".to_string(),
                    ];
                    append_atempo_chain(&mut a_chain, speed);
                    if let Some(db) = clip.volume_db
                        && db.abs() > 0.05
                    {
                        a_chain.push(format!("volume={db:.2}dB"));
                    }
                    a_chain.push("aformat=sample_rates=48000:channel_layouts=stereo".into());
                    filters.push(format!("[{i}:a]{}[a{i}]", a_chain.join(",")));
                } else {
                    filters.push(format!(
                        "anullsrc=r=48000:cl=stereo,atrim=0:{eff_dur:.4},asetpts=PTS-STARTPTS[a{i}]"
                    ));
                }
            }
        }

        // 5. Stitch clips pairwise (exact cumulative offset for xfade / acrossfade / concat)
        let mut cur_v = "v0".to_string();
        let mut cur_a = "a0".to_string();
        let mut total_dur = clip_eff_durs[0];

        for i in 1..spec.clips.len() {
            let clip = &spec.clips[i];
            let next_v = format!("vs{i}");
            let next_a = format!("as{i}");
            let dur_i = clip_eff_durs[i];

            if let Some(xfade_name) = clip.transition_in.ffmpeg_xfade_name() {
                let trans_d = f64::from(clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0))
                    .min(total_dur * 0.45)
                    .min(dur_i * 0.45);
                if trans_d >= 0.04 {
                    let offset = (total_dur - trans_d).max(0.0);
                    filters.push(format!(
                        "[{cur_v}][v{i}]xfade=transition={xfade_name}:duration={trans_d:.4}:offset={offset:.4}[{next_v}]"
                    ));
                    if any_clip_audio {
                        filters.push(format!(
                            "[{cur_a}][a{i}]acrossfade=d={trans_d:.4}:c1=tri:c2=tri[{next_a}]"
                        ));
                    }
                    total_dur = offset + dur_i;
                } else if any_clip_audio {
                    filters.push(format!(
                        "[{cur_v}][{cur_a}][v{i}][a{i}]concat=n=2:v=1:a=1[{next_v}][{next_a}]"
                    ));
                    total_dur += dur_i;
                } else {
                    filters.push(format!("[{cur_v}][v{i}]concat=n=2:v=1:a=0[{next_v}]"));
                    total_dur += dur_i;
                }
            } else if any_clip_audio {
                filters.push(format!(
                    "[{cur_v}][{cur_a}][v{i}][a{i}]concat=n=2:v=1:a=1[{next_v}][{next_a}]"
                ));
                total_dur += dur_i;
            } else {
                filters.push(format!("[{cur_v}][v{i}]concat=n=2:v=1:a=0[{next_v}]"));
                total_dur += dur_i;
            }
            cur_v = next_v;
            cur_a = next_a;
        }

        // 6. Master color grade
        if let Some(ref g) = spec.grade
            && !g.is_noop()
        {
            let mut g_chain = Vec::new();
            append_ffmpeg_grade_filters(&mut g_chain, g, &tmp_dir, &mut lut_counter)?;
            if !g_chain.is_empty() {
                filters.push(format!("[{cur_v}]{}[vgrade]", g_chain.join(",")));
                cur_v = "vgrade".into();
            }
        }

        // 7. Timed Overlays
        for (oi, ov) in spec.overlays.iter().enumerate() {
            let inp = overlay_input_base + oi;
            let mut ov_chain = vec!["format=rgba".to_string()];
            if let (Some(ow), Some(oh)) = (ov.width, ov.height) {
                ov_chain.push(format!("scale={ow}:{oh}"));
            }
            let op = ov.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if op < 0.999 {
                ov_chain.push(format!("colorchannelmixer=aa={op:.3}"));
            }
            filters.push(format!("[{inp}:v]{}[ov{oi}]", ov_chain.join(",")));
            let s = ov.start_sec.unwrap_or(0.0).max(0.0);
            let e = ov.end_sec.unwrap_or(total_dur).max(s);
            let out_v = format!("vov{oi}");
            filters.push(format!(
                "[{cur_v}][ov{oi}]overlay={}:{}:enable='between(t,{s:.3},{e:.3})'[{out_v}]",
                ov.x, ov.y
            ));
            cur_v = out_v;
        }

        // 7b. Multitrack upper video lanes (`V2`, `V3`, ...)
        for (ui, uc) in upper_inputs.iter().enumerate() {
            let start = uc.clip.start_sec.unwrap_or(0.0).max(0.0);
            let raw_dur = clip_requested_source_duration(&uc.clip)
                .unwrap_or_else(|| (uc.meta.duration_sec - start).max(0.2));
            let end = start + raw_dur;
            let speed = f64::from(uc.clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let mut u_chain = Vec::new();
            if !is_still_image_path(&uc.clip.path) {
                u_chain.push(format!("trim=start={start:.4}:end={end:.4}"));
            }
            u_chain.push(format!(
                "setpts=(PTS-STARTPTS)/{speed:.4}+{:.4}/TB",
                uc.tl_start
            ));
            if let Some([cx, cy, cw, ch]) = uc.clip.crop
                && cw > 0
                && ch > 0
            {
                u_chain.push(format!("crop={cw}:{ch}:{cx}:{cy}"));
            }
            match uc.clip.rotate_deg.unwrap_or(0).rem_euclid(360) {
                90 => u_chain.push("transpose=1".into()),
                180 => u_chain.push("hflip,vflip".into()),
                270 => u_chain.push("transpose=2".into()),
                _ => {}
            }
            if uc.clip.flip_h {
                u_chain.push("hflip".into());
            }
            if uc.clip.flip_v {
                u_chain.push("vflip".into());
            }
            let uw = uc.clip.width.unwrap_or(width);
            let uh = uc.clip.height.unwrap_or(height);
            u_chain.push(format!(
                "scale={uw}:{uh}:force_original_aspect_ratio=decrease,fps={fps},format=rgba"
            ));
            if let Some(ref g) = uc.clip.grade
                && !g.is_noop()
            {
                append_ffmpeg_grade_filters(&mut u_chain, g, &tmp_dir, &mut lut_counter)?;
            }
            let op = (uc.clip.opacity.unwrap_or(1.0) * uc.track_opacity).clamp(0.0, 1.0);
            if op < 0.999 {
                u_chain.push(format!("colorchannelmixer=aa={op:.3}"));
            }
            filters.push(format!("[{}:v]{}[ut{ui}]", uc.input_idx, u_chain.join(",")));
            let s = uc.tl_start;
            let e = s + uc.eff_dur;
            let out_v = format!("vut{ui}");
            filters.push(format!(
                "[{cur_v}][ut{ui}]overlay={}:{}:eof_action=pass:enable='between(t,{s:.3},{e:.3})'[{out_v}]",
                uc.clip.x.unwrap_or(0),
                uc.clip.y.unwrap_or(0)
            ));
            cur_v = out_v;
        }

        // 7c. Burned-in NLE captions (`LowerThird`, `KaraokePill`, `KineticSlam`)
        for (ci, &(inp_idx, s, e)) in caption_overlays.iter().enumerate() {
            let out_v = format!("vcap{ci}");
            filters.push(format!(
                "[{cur_v}][{inp_idx}:v]overlay=0:0:enable='between(t,{s:.3},{e:.3})'[{out_v}]"
            ));
            cur_v = out_v;
        }

        // 8. Final pixel format conversion (preserving alpha for `webm_alpha` / `prores_4444`)
        let final_pix_fmt = match format {
            StudioVideoFormat::WebmAlpha => "yuva420p",
            StudioVideoFormat::MovAlpha => "yuva444p10le",
            StudioVideoFormat::Mp4 | StudioVideoFormat::Webm => "yuv420p",
        };
        filters.push(format!("[{cur_v}]format={final_pix_fmt}[vout]"));

        // 9. Final audio selection / mixing
        let has_audio = any_clip_audio || extra_audio_input_idx.is_some();
        if let Some(ea_idx) = extra_audio_input_idx {
            if any_clip_audio {
                filters.push(format!(
                    "[{cur_a}][{ea_idx}:a]amix=inputs=2:duration=first:dropout_transition=0[aout]"
                ));
            } else {
                filters.push(format!(
                    "[{ea_idx}:a]atrim=0:{total_dur:.4},asetpts=PTS-STARTPTS[aout]"
                ));
            }
        } else if any_clip_audio {
            filters.push(format!("[{cur_a}]anull[aout]"));
        }

        let out_path = tmp_dir.join(format!("edited.{}", format.extension()));
        cmd.args(["-filter_complex", &filters.join(";")]);
        cmd.args(["-map", "[vout]"]);
        if has_audio {
            cmd.args(["-map", "[aout]"]);
        } else {
            cmd.arg("-an");
        }

        append_ffmpeg_video_codec_args(&mut cmd, format, None, has_audio, false);
        cmd.args(["-t", &format!("{total_dur:.4}")])
            .arg(&out_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let out = cmd
            .output()
            .map_err(|e| ZStudioError::encode(format!("failed to invoke ffmpeg NLE: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(ZStudioError::encode(format!(
                "ffmpeg NLE failed ({}): {}",
                out.status,
                stderr.trim()
            )));
        }

        let bytes = std::fs::read(&out_path)?;
        let tag = match format {
            StudioVideoFormat::Mp4 => "ffmpeg_nle_h264_mp4",
            StudioVideoFormat::Webm => "ffmpeg_nle_vp9_webm",
            StudioVideoFormat::WebmAlpha => "ffmpeg_nle_vp9_alpha_webm",
            StudioVideoFormat::MovAlpha => "ffmpeg_nle_prores_4444_mov",
        };
        let receipt = NleReceipt {
            format: format.extension().to_string(),
            encoder_used: tag.to_string(),
            width,
            height,
            fps,
            clip_count: spec.clips.len()
                + spec.tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
            track_count: 1 + spec.tracks.len(),
            overlay_count: spec.overlays.len(),
            caption_count: spec.captions.len(),
            duration_sec: total_dur,
            has_audio,
            bytes: bytes.len(),
        };
        Ok((bytes, receipt))
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    res
}

pub(crate) fn append_atempo_chain(chain: &mut Vec<String>, speed: f64) {
    let mut rem = speed.clamp(0.25, 4.0);
    if (rem - 1.0).abs() < 1e-3 {
        return;
    }
    while rem > 2.0 {
        chain.push("atempo=2.0".into());
        rem *= 0.5;
    }
    while rem < 0.5 {
        chain.push("atempo=0.5".into());
        rem *= 2.0;
    }
    chain.push(format!("atempo={rem:.4}"));
}

fn preset_grade_eq_params(preset: &str) -> Option<(f32, f32, f32, f32)> {
    // Returns (brightness_eq, contrast_eq, saturation_eq, gamma_eq)
    match preset.trim().to_ascii_lowercase().as_str() {
        "obsidian_cinema" => Some((-0.03, 1.14, 0.92, 0.96)),
        "vermilion_warm" => Some((0.02, 1.08, 1.18, 1.02)),
        "arctic_cool" => Some((0.01, 1.06, 0.88, 1.04)),
        "matte_film" => Some((0.04, 0.88, 0.85, 1.06)),
        "high_contrast_bw" => Some((0.0, 1.32, 0.0, 0.95)),
        "golden_hour" => Some((0.04, 1.06, 1.24, 1.05)),
        _ => None,
    }
}

fn append_ffmpeg_grade_filters(
    chain: &mut Vec<String>,
    grade: &NleColorGrade,
    tmp_dir: &Path,
    lut_counter: &mut usize,
) -> ZStudioResult<()> {
    let (mut bright, mut cont, mut sat, mut gam) = grade
        .preset
        .as_deref()
        .and_then(preset_grade_eq_params)
        .unwrap_or((0.0, 1.0, 1.0, 1.0));

    if let Some(exp) = grade.exposure {
        bright = (bright + exp * 0.25).clamp(-0.6, 0.6);
    }
    if let Some(c) = grade.contrast {
        cont = (cont + c).clamp(0.2, 2.0);
    }
    if let Some(s) = grade.saturation {
        sat = (sat + s).clamp(0.0, 3.0);
    }
    if let Some(g) = grade.gamma {
        gam = g.clamp(0.2, 4.0);
    }

    if bright.abs() > 1e-3 || (cont - 1.0).abs() > 1e-3 || (sat - 1.0).abs() > 1e-3 || (gam - 1.0).abs() > 1e-3 {
        chain.push(format!(
            "eq=brightness={bright:.3}:contrast={cont:.3}:saturation={sat:.3}:gamma={gam:.3}"
        ));
    }

    if let Some(ref cube_text) = grade.lut_cube_text {
        *lut_counter += 1;
        let lp = tmp_dir.join(format!("lut_{lut_counter}.cube"));
        std::fs::write(&lp, cube_text)?;
        chain.push(format!("lut3d=file={}", lp.display()));
    } else if let Some(ref cube_path) = grade.lut_cube_path {
        let bytes = std::fs::read(cube_path)?;
        *lut_counter += 1;
        let lp = tmp_dir.join(format!("lut_{lut_counter}.cube"));
        std::fs::write(&lp, bytes)?;
        chain.push(format!("lut3d=file={}", lp.display()));
    }
    Ok(())
}

// ── Path B: 100% Pure-Rust NLE Engine (GIF / WebP / PNG -> MP4) ──────────────

fn render_nle_pure_rust(
    spec: &NleEditSpec,
    width: u32,
    height: u32,
    fps: u16,
    format: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, NleReceipt)> {
    let theme = resolve_theme(spec.theme.as_deref().or(Some(DEFAULT_DECK_THEME_ID)));

    // 1. Pre-compile overlays to straight RgbaImage
    let mut compiled_overlays: Vec<(RgbaImage, i32, i32, f64, f64, f32)> =
        Vec::with_capacity(spec.overlays.len());
    for (oi, ov) in spec.overlays.iter().enumerate() {
        let mut img = if let Some(ref p) = ov.path {
            let bytes = std::fs::read(p)?;
            decode_image_rgba(&bytes)?
        } else if let Some(ref canvas) = ov.canvas {
            let prepared = prepare_overlay_canvas(canvas);
            let (png, _) = render_studio_scene(&prepared, StudioImageFormat::Png)?;
            decode_image_rgba(&png)?
        } else {
            return Err(ZStudioError::invalid_arg(
                format!("overlays[{oi}] requires `path` or `canvas`"),
                "Provide an image `path` or inline ZStudio `canvas` spec.",
            ));
        };
        if let (Some(ow), Some(oh)) = (ov.width, ov.height) {
            let (resized, _) = apply_photo_pipeline(
                img,
                &[PhotoOp::Resize {
                    width: ow,
                    height: oh,
                    fit: Some(ImageFit::Contain),
                }],
                theme,
            )?;
            img = resized;
        }
        compiled_overlays.push((
            img,
            ov.x,
            ov.y,
            ov.start_sec.unwrap_or(0.0).max(0.0),
            ov.end_sec.unwrap_or(f64::INFINITY),
            ov.opacity.unwrap_or(1.0).clamp(0.0, 1.0),
        ));
    }

    // 2. Decode, trim, speed-ramp, auto-reframe, transform, grade & VFX each V1 clip
    let mut stitched: Vec<Pixmap> = Vec::new();
    for clip in &spec.clips {
        let decoded_frames = decode_pure_rust_clip_frames(clip)?;
        let clip_ops = if spec.auto_reframe {
            build_clip_photo_ops_without_resize(clip)?
        } else {
            build_clip_photo_ops(clip, width, height)?
        };

        let src_total_dur: f64 = decoded_frames.iter().map(|(_, d)| *d).sum();
        let start = clip.start_sec.unwrap_or(0.0).max(0.0);
        let src_dur = clip_requested_source_duration(clip)
            .unwrap_or_else(|| (src_total_dur - start).max(0.15));
        let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let out_dur = (src_dur / speed).max(1.0 / f64::from(fps));
        let frame_count = ((out_dur * f64::from(fps)).round() as usize).max(1);

        let mut raw_seq: Vec<RgbaImage> = Vec::with_capacity(frame_count);
        for f_idx in 0..frame_count {
            let src_t = start + (f_idx as f64 / f64::from(fps)) * speed;
            let raw_img = sample_timed_frame(&decoded_frames, src_t);
            let mut graded = if clip_ops.is_empty() {
                raw_img
            } else {
                apply_photo_pipeline(raw_img, &clip_ops, theme)?.0
            };
            if !clip.cinema_fx.is_empty() {
                let lin = LinearImageF32::from_rgba8(&graded);
                let lin = apply_cinema_fx_stack_linear(lin, &clip.cinema_fx, theme, src_t)?;
                graded = lin.to_rgba8();
            }
            raw_seq.push(graded);
        }

        if spec.auto_reframe {
            raw_seq = apply_auto_reframe_frames(&raw_seq, width, height, 0.78);
        }

        let mut clip_pixmaps: Vec<Pixmap> = Vec::with_capacity(raw_seq.len());
        for graded in raw_seq {
            let pm =
                rgba8_to_premul_pixmap(graded.width, graded.height, &graded.pixels, width, height)?;
            clip_pixmaps.push(pm);
        }

        if stitched.is_empty() {
            stitched = clip_pixmaps;
        } else if matches!(clip.transition_in, NleTransitionKind::Cut) {
            stitched.extend(clip_pixmaps);
        } else {
            let trans_sec = f64::from(clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0));
            let trans_frames = ((trans_sec * f64::from(fps)).round() as usize)
                .min(stitched.len() / 2)
                .min(clip_pixmaps.len() / 2);
            if trans_frames >= 1 {
                let tail_start = stitched.len() - trans_frames;
                let is_morph = matches!(clip.transition_in, NleTransitionKind::MorphCut);
                let kind = clip.transition_in.pure_rust_transition();
                for k in 0..trans_frames {
                    let frac = (k as f32 + 1.0) / (trans_frames as f32 + 1.0);
                    let blended = if is_morph {
                        let a_img = pixmap_to_rgba_image(&stitched[tail_start + k]);
                        let b_img = pixmap_to_rgba_image(&clip_pixmaps[k]);
                        let morphed = interpolate_frame_optical_flow(&a_img, &b_img, frac);
                        rgba8_to_premul_pixmap(
                            morphed.width,
                            morphed.height,
                            &morphed.pixels,
                            width,
                            height,
                        )?
                    } else {
                        composite_pixmaps_transition(
                            &stitched[tail_start + k],
                            &clip_pixmaps[k],
                            kind,
                            frac,
                        )
                    };
                    stitched[tail_start + k] = blended;
                }
                stitched.extend(clip_pixmaps.into_iter().skip(trans_frames));
            } else {
                stitched.extend(clip_pixmaps);
            }
        }

        if stitched.len() > MAX_ANIM_FRAMES as usize {
            return Err(ZStudioError::SceneLimit {
                message: format!(
                    "NLE output frame count ({}) exceeds cap of {MAX_ANIM_FRAMES}",
                    stitched.len()
                ),
            });
        }
    }

    // 2b. Pre-decode multitrack upper lanes (`V2`, `V3`, ...) for full 16-mode compositing
    struct PreparedUpperClip {
        frames: Vec<(RgbaImage, f64)>,
        ops: Vec<PhotoOp>,
        cinema_fx: Vec<CinemaFxOp>,
        tl_start: f64,
        tl_end: f64,
        src_start: f64,
        speed: f64,
        x: i32,
        y: i32,
        opacity: f32,
        blend_mode: BlendMode,
    }
    let mut upper_clips: Vec<PreparedUpperClip> = Vec::new();
    for track in spec.tracks.iter().filter(|t| t.visible) {
        let mut lane_cursor = 0.0_f64;
        for clip in &track.clips {
            let frames = decode_pure_rust_clip_frames(clip)?;
            let src_total_dur: f64 = frames.iter().map(|(_, d)| *d).sum();
            let src_start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let src_dur = clip_requested_source_duration(clip)
                .unwrap_or_else(|| (src_total_dur - src_start).max(0.15));
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let eff_dur = (src_dur / speed).max(0.05);
            let tl_start = clip.timeline_start_sec.unwrap_or(lane_cursor).max(0.0);
            lane_cursor = tl_start + eff_dur;
            let uw = clip.width.unwrap_or(width);
            let uh = clip.height.unwrap_or(height);
            let ops = build_clip_photo_ops(clip, uw, uh)?;
            upper_clips.push(PreparedUpperClip {
                frames,
                ops,
                cinema_fx: clip.cinema_fx.clone(),
                tl_start,
                tl_end: tl_start + eff_dur,
                src_start,
                speed,
                x: clip.x.unwrap_or(0),
                y: clip.y.unwrap_or(0),
                opacity: (clip.opacity.unwrap_or(1.0) * track.opacity).clamp(0.0, 1.0),
                blend_mode: clip.blend_mode.unwrap_or(track.blend_mode),
            });
        }
    }

    // 3. Apply master grade + upper multitrack lanes + timed overlays + burned captions
    let master_ops = match &spec.grade {
        Some(g) if !g.is_noop() => grade_to_photo_ops(g)?,
        _ => Vec::new(),
    };
    let cap_theme_id = spec
        .theme
        .clone()
        .or_else(|| Some(DEFAULT_DECK_THEME_ID.into()));
    let needs_post_pass = !master_ops.is_empty()
        || !upper_clips.is_empty()
        || !compiled_overlays.is_empty()
        || !spec.captions.is_empty();

    if needs_post_pass {
        for (fi, pm) in stitched.iter_mut().enumerate() {
            let t_sec = fi as f64 / f64::from(fps);
            let mut img = pixmap_to_rgba_image(pm);
            if !master_ops.is_empty() {
                img = apply_photo_pipeline(img, &master_ops, theme)?.0;
            }
            for uc in &upper_clips {
                if t_sec >= uc.tl_start && t_sec <= uc.tl_end {
                    let src_t = uc.src_start + (t_sec - uc.tl_start) * uc.speed;
                    let mut u_img = sample_timed_frame(&uc.frames, src_t);
                    if !uc.ops.is_empty() {
                        u_img = apply_photo_pipeline(u_img, &uc.ops, theme)?.0;
                    }
                    if !uc.cinema_fx.is_empty() {
                        let lin = LinearImageF32::from_rgba8(&u_img);
                        let lin = apply_cinema_fx_stack_linear(lin, &uc.cinema_fx, theme, t_sec)?;
                        u_img = lin.to_rgba8();
                    }
                    composite_layer(&mut img, &u_img, uc.x, uc.y, uc.opacity, uc.blend_mode);
                }
            }
            for (ov_img, ox, oy, s, e, op) in &compiled_overlays {
                if t_sec >= *s && t_sec <= *e {
                    composite_layer(&mut img, ov_img, *ox, *oy, *op, BlendMode::Normal);
                }
            }
            if let Some(cue) = spec
                .captions
                .iter()
                .find(|c| t_sec >= f64::from(c.start_sec) && t_sec <= f64::from(c.end_sec))
                && let Some(cap_png) = render_nle_caption_png(
                    cue,
                    t_sec,
                    width,
                    height,
                    spec.caption_style,
                    cap_theme_id.as_deref(),
                )?
            {
                let cap_rgba = decode_image_rgba(&cap_png)?;
                composite_layer(&mut img, &cap_rgba, 0, 0, 1.0, BlendMode::Normal);
            }
            *pm = rgba8_to_premul_pixmap(img.width, img.height, &img.pixels, width, height)?;
        }
    }

    let duration_sec = stitched.len() as f64 / f64::from(fps);
    let (bytes, encoder_used, has_audio) =
        encode_pixmaps_to_video(&stitched, width, height, fps, format, encoder_mode, audio_wav)?;

    let receipt = NleReceipt {
        format: format.extension().to_string(),
        encoder_used: format!("pure_rust_nle_{encoder_used}"),
        width,
        height,
        fps,
        clip_count: spec.clips.len() + spec.tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
        track_count: 1 + spec.tracks.len(),
        overlay_count: spec.overlays.len(),
        caption_count: spec.captions.len(),
        duration_sec,
        has_audio,
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

pub(crate) fn render_nle_caption_png(
    cue: &CaptionCue,
    t_sec: f64,
    width: u32,
    height: u32,
    style: CaptionStyle,
    theme_id: Option<&str>,
) -> ZStudioResult<Option<Vec<u8>>> {
    let Some(node) = build_caption_layer_node(cue, t_sec, width, height, style, None) else {
        return Ok(None);
    };
    let canvas = StudioCanvasSpec {
        width: Some(width),
        height: Some(height),
        theme: theme_id.map(ToOwned::to_owned),
        padding: Some(0.0),
        background: Some(BackgroundSpec::Solid {
            color: "#00000000".into(),
        }),
        layers: vec![node],
        ..Default::default()
    };
    let (png, _) = render_studio_scene(&canvas, StudioImageFormat::Png)?;
    Ok(Some(png))
}

pub(crate) fn build_clip_photo_ops_without_resize(clip: &NleClip) -> ZStudioResult<Vec<PhotoOp>> {
    let mut ops = Vec::new();
    if let Some([x, y, w, h]) = clip.crop
        && w > 0
        && h > 0
    {
        ops.push(PhotoOp::Crop {
            x,
            y,
            width: w,
            height: h,
        });
    }
    if let Some(deg) = clip.rotate_deg
        && deg.rem_euclid(360) != 0
    {
        ops.push(PhotoOp::Rotate { degrees: deg });
    }
    if clip.flip_h || clip.flip_v {
        ops.push(PhotoOp::Flip {
            horizontal: clip.flip_h,
            vertical: clip.flip_v,
        });
    }
    if let Some(ref g) = clip.grade
        && !g.is_noop()
    {
        ops.extend(grade_to_photo_ops(g)?);
    }
    Ok(ops)
}

pub(crate) fn decode_pure_rust_clip_frames(clip: &NleClip) -> ZStudioResult<Vec<(RgbaImage, f64)>> {
    let bytes = std::fs::read(&clip.path)?;
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts
            .read_info(Cursor::new(&bytes))
            .map_err(|e| ZStudioError::render(format!("GIF clip decode error: {e}")))?;
        let w = u32::from(dec.width());
        let h = u32::from(dec.height());
        let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut frames = Vec::new();
        while let Some(frame) = dec
            .read_next_frame()
            .map_err(|e| ZStudioError::render(format!("GIF frame error: {e}")))?
        {
            let fw = usize::from(frame.width);
            let fh = usize::from(frame.height);
            let left = usize::from(frame.left);
            let top = usize::from(frame.top);
            for row in 0..fh {
                let cy = top + row;
                if cy >= h as usize {
                    break;
                }
                for col in 0..fw {
                    let cx = left + col;
                    if cx >= w as usize {
                        break;
                    }
                    let si = (row * fw + col) * 4;
                    let di = (cy * (w as usize) + cx) * 4;
                    if frame.buffer[si + 3] > 0 {
                        canvas[di..di + 4].copy_from_slice(&frame.buffer[si..si + 4]);
                    }
                }
            }
            let delay_sec = (f64::from(frame.delay.max(2)) / 100.0).max(0.02);
            frames.push((
                RgbaImage {
                    width: w,
                    height: h,
                    pixels: canvas.clone(),
                },
                delay_sec,
            ));
        }
        if !frames.is_empty() {
            return Ok(frames);
        }
    }

    let still = decode_image_rgba(&bytes)?;
    let dur = clip_requested_source_duration(clip).unwrap_or(DEFAULT_SCENE_DURATION_SEC as f64);
    Ok(vec![(still, dur)])
}

pub(crate) fn sample_timed_frame(frames: &[(RgbaImage, f64)], target_sec: f64) -> RgbaImage {
    let mut acc = 0.0_f64;
    for (img, d) in frames {
        acc += *d;
        if target_sec <= acc {
            return img.clone();
        }
    }
    frames
        .last()
        .map(|(img, _)| img.clone())
        .unwrap_or(RgbaImage {
            width: 1,
            height: 1,
            pixels: vec![0, 0, 0, 255],
        })
}

pub(crate) fn build_clip_photo_ops(clip: &NleClip, out_w: u32, out_h: u32) -> ZStudioResult<Vec<PhotoOp>> {
    let mut ops = Vec::new();
    if let Some([x, y, w, h]) = clip.crop
        && w > 0
        && h > 0
    {
        ops.push(PhotoOp::Crop {
            x,
            y,
            width: w,
            height: h,
        });
    }
    if let Some(deg) = clip.rotate_deg
        && deg.rem_euclid(360) != 0
    {
        ops.push(PhotoOp::Rotate { degrees: deg });
    }
    if clip.flip_h || clip.flip_v {
        ops.push(PhotoOp::Flip {
            horizontal: clip.flip_h,
            vertical: clip.flip_v,
        });
    }
    ops.push(PhotoOp::Resize {
        width: out_w,
        height: out_h,
        fit: Some(ImageFit::Contain),
    });
    if let Some(ref g) = clip.grade
        && !g.is_noop()
    {
        ops.extend(grade_to_photo_ops(g)?);
    }
    Ok(ops)
}

pub(crate) fn grade_to_photo_ops(grade: &NleColorGrade) -> ZStudioResult<Vec<PhotoOp>> {
    let mut ops = Vec::new();
    if let Some(ref tr) = grade.tone_recovery {
        ops.push(PhotoOp::ToneRecovery { spec: tr.clone() });
    }
    if let Some(ref hsl) = grade.hsl_mixer {
        ops.push(PhotoOp::HslMixer { spec: hsl.clone() });
    }
    if let Some(ref cw) = grade.color_wheels {
        ops.push(PhotoOp::ColorWheels { spec: cw.clone() });
    }
    if let Some(ref pts) = grade.curves_rgb
        && !pts.is_empty()
    {
        ops.push(PhotoOp::Curves {
            rgb: Some(pts.clone()),
            r: None,
            g: None,
            b: None,
        });
    }
    if let Some(ref preset) = grade.preset {
        ops.push(PhotoOp::ColorGrade {
            lift: [0.0; 3],
            gamma: [0.0; 3],
            gain: [0.0; 3],
            preset: Some(preset.clone()),
            strength: grade.strength.unwrap_or(1.0),
        });
    }
    if grade.exposure.is_some()
        || grade.contrast.is_some()
        || grade.saturation.is_some()
        || grade.gamma.is_some()
    {
        ops.push(PhotoOp::Adjust {
            exposure: grade.exposure.unwrap_or(0.0),
            brightness: 0.0,
            contrast: grade.contrast.unwrap_or(0.0),
            saturation: grade.saturation.unwrap_or(0.0),
            vibrance: 0.0,
            temperature: 0.0,
            tint: 0.0,
            gamma: grade.gamma.unwrap_or(1.0),
            hue_deg: 0.0,
        });
    }
    if let Some(ref text) = grade.lut_cube_text {
        ops.push(PhotoOp::LutCube {
            cube_text: text.clone(),
            strength: grade.strength.unwrap_or(1.0),
        });
    } else if let Some(ref path) = grade.lut_cube_path {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ZStudioError::invalid_arg(
                "`.cube` 3D LUT file is not valid UTF-8",
                "Supply a standard ASCII/UTF-8 Adobe `.cube` file.",
            )
        })?;
        ops.push(PhotoOp::LutCube {
            cube_text: text,
            strength: grade.strength.unwrap_or(1.0),
        });
    }
    Ok(ops)
}

// ── OpenTimelineIO (`Timeline.1` `.otio`) Industry-Standard Exporters ────────

fn otio_rational_time(value_frames: f64, rate: f64) -> Value {
    json!({
        "OTIO_SCHEMA": "RationalTime.1",
        "rate": rate,
        "value": (value_frames * 1000.0).round() / 1000.0,
    })
}

fn otio_time_range(start_sec: f64, duration_sec: f64, rate: f64) -> Value {
    json!({
        "OTIO_SCHEMA": "TimeRange.1",
        "start_time": otio_rational_time(start_sec * rate, rate),
        "duration": otio_rational_time(duration_sec.max(0.0) * rate, rate),
    })
}

fn otio_caption_markers(captions: &[CaptionCue], rate: f64) -> Vec<Value> {
    captions
        .iter()
        .map(|cue| {
            let start = f64::from(cue.start_sec.max(0.0));
            let dur = f64::from((cue.end_sec - cue.start_sec).max(0.1));
            json!({
                "OTIO_SCHEMA": "Marker.2",
                "name": cue.text,
                "color": "ORANGE",
                "marked_range": otio_time_range(start, dur, rate),
                "metadata": { "zenko_kind": "caption" }
            })
        })
        .collect()
}

/// Serializes an `NleEditSpec` into a valid OpenTimelineIO (`Timeline.1`) JSON string
/// importable by DaVinci Resolve, Adobe Premiere Pro, Kdenlive, and Blender VSE.
pub fn export_nle_to_otio_json(spec: &NleEditSpec) -> ZStudioResult<String> {
    let fps = f64::from(spec.resolved_fps());
    let mut v1_children: Vec<Value> = Vec::new();
    let mut total_dur = 0.0_f64;

    for (idx, clip) in spec.clips.iter().enumerate() {
        let start = clip.start_sec.unwrap_or(0.0).max(0.0);
        let src_dur = clip_requested_source_duration(clip).unwrap_or(DEFAULT_SCENE_DURATION_SEC as f64);
        let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let eff_dur = (src_dur / speed).max(0.1);

        if idx > 0 && !matches!(clip.transition_in, NleTransitionKind::Cut) {
            let td = f64::from(clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0));
            let half = td * 0.5;
            v1_children.push(json!({
                "OTIO_SCHEMA": "Transition.1",
                "name": format!("{:?}", clip.transition_in),
                "transition_type": clip.transition_in.otio_transition_type(),
                "in_offset": otio_rational_time(half * fps, fps),
                "out_offset": otio_rational_time(half * fps, fps),
                "metadata": { "zenko_transition": clip.transition_in }
            }));
            total_dur = (total_dur - td).max(0.0);
        }

        let mut effects = Vec::new();
        if (speed - 1.0).abs() > 1e-3 {
            effects.push(json!({
                "OTIO_SCHEMA": "LinearTimeWarp.1",
                "name": "SpeedRamp",
                "effect_name": "LinearTimeWarp",
                "time_scalar": speed,
                "metadata": {}
            }));
        }

        let clip_name = clip.label.clone().unwrap_or_else(|| {
            Path::new(&clip.path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("clip")
                .to_string()
        });

        v1_children.push(json!({
            "OTIO_SCHEMA": "Clip.2",
            "name": clip_name,
            "source_range": otio_time_range(start, src_dur, fps),
            "media_reference": {
                "OTIO_SCHEMA": "ExternalReference.1",
                "target_url": clip.path,
                "available_range": otio_time_range(0.0, start + src_dur, fps),
                "metadata": {}
            },
            "effects": effects,
            "markers": [],
            "metadata": {
                "mute": clip.mute,
                "volume_db": clip.volume_db,
                "grade": clip.grade,
            }
        }));
        total_dur += eff_dur;
    }

    let mut tracks = vec![json!({
        "OTIO_SCHEMA": "Track.1",
        "name": "V1",
        "kind": "Video",
        "children": v1_children,
        "markers": otio_caption_markers(&spec.captions, fps),
        "metadata": {}
    })];

    for (ti, lane) in spec.tracks.iter().enumerate() {
        let mut lane_children = Vec::new();
        let mut cursor = 0.0_f64;
        for (ci, clip) in lane.clips.iter().enumerate() {
            let src_start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let src_dur = clip_requested_source_duration(clip)
                .unwrap_or(DEFAULT_SCENE_DURATION_SEC as f64);
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let eff_dur = (src_dur / speed).max(0.1);
            let tl_start = clip.timeline_start_sec.unwrap_or(cursor).max(cursor);
            if tl_start > cursor + 0.01 {
                lane_children.push(json!({
                    "OTIO_SCHEMA": "Gap.1",
                    "name": format!("gap_{ti}_{ci}"),
                    "source_range": otio_time_range(0.0, tl_start - cursor, fps),
                    "metadata": {}
                }));
            }
            let clip_name = clip.label.clone().unwrap_or_else(|| {
                Path::new(&clip.path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("clip")
                    .to_string()
            });
            lane_children.push(json!({
                "OTIO_SCHEMA": "Clip.2",
                "name": clip_name,
                "source_range": otio_time_range(src_start, src_dur, fps),
                "media_reference": {
                    "OTIO_SCHEMA": "ExternalReference.1",
                    "target_url": clip.path,
                    "available_range": otio_time_range(0.0, src_start + src_dur, fps),
                    "metadata": {}
                },
                "effects": if (speed - 1.0).abs() > 1e-3 {
                    vec![json!({
                        "OTIO_SCHEMA": "LinearTimeWarp.1",
                        "name": "SpeedRamp",
                        "effect_name": "LinearTimeWarp",
                        "time_scalar": speed,
                        "metadata": {}
                    })]
                } else {
                    Vec::new()
                },
                "markers": [],
                "metadata": {
                    "x": clip.x,
                    "y": clip.y,
                    "opacity": clip.opacity.unwrap_or(lane.opacity),
                    "grade": clip.grade,
                }
            }));
            cursor = tl_start + eff_dur;
        }
        tracks.push(json!({
            "OTIO_SCHEMA": "Track.1",
            "name": lane.id,
            "kind": "Video",
            "children": lane_children,
            "markers": [],
            "metadata": { "opacity": lane.opacity, "blend_mode": lane.blend_mode }
        }));
    }

    if !spec.overlays.is_empty() {
        let mut v2_children = Vec::new();
        let mut cursor = 0.0_f64;
        for (oi, ov) in spec.overlays.iter().enumerate() {
            let s = ov.start_sec.unwrap_or(0.0).max(0.0);
            let e = ov.end_sec.unwrap_or(total_dur).max(s + 0.1);
            if s > cursor + 0.01 {
                v2_children.push(json!({
                    "OTIO_SCHEMA": "Gap.1",
                    "name": format!("gap_{oi}"),
                    "source_range": otio_time_range(0.0, s - cursor, fps),
                    "metadata": {}
                }));
            }
            v2_children.push(json!({
                "OTIO_SCHEMA": "Clip.2",
                "name": format!("overlay_{oi}"),
                "source_range": otio_time_range(0.0, e - s, fps),
                "media_reference": {
                    "OTIO_SCHEMA": "ExternalReference.1",
                    "target_url": ov.path.clone().unwrap_or_else(|| format!("zstudio://inline_overlay_{oi}")),
                    "metadata": {}
                },
                "metadata": { "x": ov.x, "y": ov.y, "opacity": ov.opacity.unwrap_or(1.0) }
            }));
            cursor = e;
        }
        tracks.push(json!({
            "OTIO_SCHEMA": "Track.1",
            "name": "V2_Overlays",
            "kind": "Video",
            "children": v2_children,
            "markers": [],
            "metadata": {}
        }));
    }

    let timeline = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "name": spec.title.clone().unwrap_or_else(|| "Zenko ZStudio Edit".into()),
        "global_start_time": otio_rational_time(0.0, fps),
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "name": "tracks",
            "children": tracks,
            "markers": [],
            "metadata": {}
        },
        "metadata": {
            "generator": "zenko-zstudio",
            "master_grade": spec.grade,
        }
    });

    serde_json::to_string_pretty(&timeline)
        .map_err(|e| ZStudioError::encode(format!("OTIO JSON serialization failed: {e}")))
}

/// Serializes any ZStudio `StudioMotionSpec` into an OpenTimelineIO (`Timeline.1`) JSON document
/// with per-scene `Clip.2`, `Transition.1`, and timed caption `Marker.2` annotations.
pub fn export_motion_to_otio_json(
    spec: &StudioMotionSpec,
    media_url: Option<&str>,
) -> ZStudioResult<String> {
    let fps = f64::from(spec.fps.unwrap_or(DEFAULT_ANIM_FPS).clamp(1, MAX_ANIM_FPS));
    let mut children = Vec::new();
    let mut cursor_sec = 0.0_f64;

    for (idx, sc) in spec.scenes.iter().enumerate() {
        let dur = f64::from(
            sc.duration_sec
                .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                .clamp(0.25, 30.0),
        );
        if idx > 0 && !matches!(sc.transition_in, SceneTransitionKind::Cut) {
            let td = f64::from(sc.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0));
            children.push(json!({
                "OTIO_SCHEMA": "Transition.1",
                "name": format!("{:?}", sc.transition_in),
                "transition_type": "SMPTE_Dissolve",
                "in_offset": otio_rational_time(td * 0.5 * fps, fps),
                "out_offset": otio_rational_time(td * 0.5 * fps, fps),
                "metadata": { "zenko_transition": sc.transition_in }
            }));
        }
        let scene_name = sc
            .id
            .clone()
            .or_else(|| sc.template.clone())
            .unwrap_or_else(|| format!("scene_{idx}"));
        children.push(json!({
            "OTIO_SCHEMA": "Clip.2",
            "name": scene_name,
            "source_range": otio_time_range(cursor_sec, dur, fps),
            "media_reference": {
                "OTIO_SCHEMA": "ExternalReference.1",
                "target_url": media_url.unwrap_or("zstudio://rendered_motion.mp4"),
                "metadata": {}
            },
            "markers": otio_caption_markers(&sc.captions, fps),
            "metadata": {
                "entrance": sc.entrance,
                "track_count": sc.tracks.len(),
            }
        }));
        cursor_sec += dur;
    }

    let timeline = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "name": spec.title.clone().unwrap_or_else(|| "Zenko ZStudio Motion".into()),
        "global_start_time": otio_rational_time(0.0, fps),
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "name": "tracks",
            "children": [
                {
                    "OTIO_SCHEMA": "Track.1",
                    "name": "V1",
                    "kind": "Video",
                    "children": children,
                    "markers": [],
                    "metadata": {}
                }
            ],
            "markers": [],
            "metadata": {}
        },
        "metadata": {
            "generator": "zenko-zstudio",
            "scene_count": spec.scenes.len(),
        }
    });

    serde_json::to_string_pretty(&timeline)
        .map_err(|e| ZStudioError::encode(format!("OTIO JSON serialization failed: {e}")))
}
