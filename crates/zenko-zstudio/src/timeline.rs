//! Declarative Multi-Scene Motion Timeline, Transitions, Entrance Choreography, Captions,
//! and Bounded Multi-Core Parallel Frame Rasterization (`std::thread::scope`).

use crate::anime_motion::{
    Camera2D, CurveEasing, KeyframeStop, StaggerSpec, eval_curve_easing, eval_keyframes,
    eval_stagger_delay_sec, sample_audio_lipsync_at,
};
use crate::audio::{MultiBandEnvelope, extract_multiband_at};
use crate::audio_dsp::{
    DecodedMonoAudio, SfxEvent, SfxKind, decode_wav_mono_f32, extract_frame_spectrum,
    extract_frame_waveform,
};
use crate::captions::{CaptionStyle, align_cue_to_words, create_tiktok_caption_pages};
use crate::compositor::{
    CinemaFxOp, EchoSpec, ResponsiveTimeSpec, ShapeOperator, SpatialKeyframe, SpatialMotionPath,
    apply_cinema_fx_stack_pixmap, blend_pixmaps_linear_weighted, composite_echo_stack_linear,
    estimate_adaptive_blur_samples, eval_responsive_time_sec, retime_roving_spatial,
};
use crate::constants::{
    DEFAULT_ANIM_FPS, DEFAULT_SCENE_DURATION_SEC, DEFAULT_TRANSITION_SEC, MAX_ANIM_DIM,
    MAX_ANIM_FPS, MAX_ANIM_FRAMES, MAX_MOTION_SCENES, MAX_MOTION_TRACKS_PER_SCENE, Rgba8,
};
use crate::diagram::{DiagramSpec, compile_diagram_to_scene};
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene, resolve_scene};
use crate::motion::{
    EasingKind, FrameClock, eval_track_local_time, interpolate_clamped, interpolate_rgba_oklab,
    noise_2d,
};
use crate::render_raster::{StudioRasterSession, composite_pixmaps_transition};
use crate::scene::{
    AudioVisualizerStyle, BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, PaintSpec,
    ResolvedPaint, SceneNode, StudioCanvasSpec, TextAlign,
};
use crate::svg_path::parse_svg_path_d;
use crate::templates::compile_studio_template;
use crate::vfx::{
    LoopMode, MotionExpression, eval_motion_expression_with_audio, eval_track_value_with_loop,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use vello_cpu::Pixmap;
use vello_cpu::kurbo::Affine;
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, DocumentTheme, resolve_theme};

/// Top-level multi-scene motion graphics & animation specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StudioMotionSpec {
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
    pub title: Option<String>,
    #[serde(default)]
    pub background: Option<BackgroundSpec>,
    #[serde(default)]
    pub padding: Option<f32>,
    #[serde(default)]
    pub seed: Option<u64>,
    /// Optional shutter-angle temporal motion blur sub-frame sample count (`1` = off, `2..=12` = linear adaptive blur).
    #[serde(default)]
    pub motion_blur_samples: Option<u8>,
    /// Shutter angle in degrees for motion blur (`0.0..=360.0`, default `180.0` cinematic 180-degree shutter).
    #[serde(default)]
    pub shutter_angle_deg: Option<f32>,
    /// Shutter phase offset in degrees (`-180.0..=180.0`, default `-90.0` centered on frame).
    #[serde(default)]
    pub shutter_phase_deg: Option<f32>,
    /// Adaptive 8-probe motion blur sampler (default `true`: skips multi-sampling on static frames).
    #[serde(default)]
    pub adaptive_motion_blur: Option<bool>,
    /// Global 32-bit linear-light Cinema VFX / Darkroom color-grading stack applied to every rendered frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub post_fx: Vec<CinemaFxOp>,
    /// Optional global temporal Echo trail compositor (`starting_intensity * decay^i`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<EchoSpec>,
    /// Caption rendering style (`lower_third`, `karaoke_pill`, `kinetic_slam`).
    #[serde(default)]
    pub caption_style: CaptionStyle,
    /// Automatically synthesize subtle transition whooshes and spring-pop SFX when rendering video.
    #[serde(default)]
    pub auto_sfx: bool,
    /// When BGM beats are analyzed, snap scene cut boundaries gently onto musical beats.
    #[serde(default)]
    pub snap_to_beats: bool,
    #[serde(default)]
    pub scenes: Vec<MotionSceneSpec>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneTransitionKind {
    Cut,
    #[default]
    Crossfade,
    SlideLeft,
    SlideUp,
    ZoomIn,
    WipeLeft,
    WipeUp,
    ClockWipe,
    Iris,
    Flip,
    BlurDissolve,
}

impl SceneTransitionKind {
    pub const fn is_pixel_composited(self) -> bool {
        matches!(
            self,
            Self::WipeLeft
                | Self::WipeUp
                | Self::ClockWipe
                | Self::Iris
                | Self::Flip
                | Self::BlurDissolve
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrancePreset {
    None,
    #[default]
    FadeUp,
    SpringPop,
    SlideIn,
    StaggerChildren,
    DrawOn,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MotionSceneSpec {
    #[serde(default)]
    pub id: Option<String>,
    /// Scene duration in seconds (default `2.5`).
    #[serde(default)]
    pub duration_sec: Option<f32>,
    /// Optional shortcut template (`og_card`, `code_showcase`, `kpi_dashboard`, etc.).
    #[serde(default)]
    pub template: Option<String>,
    /// Template data payload when `template` is set.
    #[serde(default)]
    pub data: Option<Value>,
    /// Optional diagram spec compiled as this scene.
    #[serde(default)]
    pub diagram: Option<DiagramSpec>,
    /// Optional custom `root` scene tree.
    #[serde(default)]
    pub root: Option<SceneNode>,
    /// Optional custom absolute `layers`.
    #[serde(default)]
    pub layers: Vec<SceneNode>,
    /// Optional per-scene background override.
    #[serde(default)]
    pub background: Option<BackgroundSpec>,
    /// Optional high-level entrance preset applied deterministically across the scene.
    #[serde(default)]
    pub entrance: EntrancePreset,
    /// Transition from previous scene into this scene.
    #[serde(default)]
    pub transition_in: SceneTransitionKind,
    /// Transition duration in seconds (default `0.4`).
    #[serde(default)]
    pub transition_sec: Option<f32>,
    /// Explicit per-node property animation tracks.
    #[serde(default)]
    pub tracks: Vec<MotionTrack>,
    /// Timed lower-third captions burned in cleanly.
    #[serde(default)]
    pub captions: Vec<CaptionCue>,
    /// Optional per-scene virtual 2D camera (pan, zoom, rotate, Simplex shake).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera2D>,
    /// Per-scene 32-bit linear-light Cinema VFX & Darkroom Color Grade / LUT / Color Match stack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub post_fx: Vec<CinemaFxOp>,
    /// Optional per-scene temporal Echo trails override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<EchoSpec>,
    /// Optional Responsive Design — Time spec preserving protected intro/outro spans when stretched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub responsive_time: Option<ResponsiveTimeSpec>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionProperty {
    #[default]
    Opacity,
    #[serde(alias = "x")]
    TranslateX,
    #[serde(alias = "y")]
    TranslateY,
    #[serde(alias = "rotation")]
    RotationDeg,
    Scale,
    ScaleX,
    ScaleY,
    SkewX,
    SkewY,
    TrimStart,
    TrimEnd,
    TrimOffset,
    Morph,
    Progress,
    SplitProgress,
    FollowPath,
    Typewriter,
    Color,
    NoiseDriftX,
    NoiseDriftY,
    SpotlightX,
    SpotlightY,
    CameraZoom,
    CameraPanX,
    CameraPanY,
    CameraRotate,
    OrbitYaw,
    OrbitPitch,
    Time3D,
    /// Keyframeable 2.5D PerspectiveCard tilt & Z push.
    PerspectiveRx,
    PerspectiveRy,
    PerspectiveZ,
    /// Keyframeable Cinema VFX / Darkroom Post-FX parameters (targets `AdjustmentLayer` by `id` or `"post_fx"`).
    FxIntensity,
    FxRadius,
    FxAmount,
    FxThreshold,
    FxEvolution,
    FxAngle,
    FxStrength,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MotionTrack {
    /// Target `BoxStyle::id` or `"*"` for all top-level children/layers (or `"camera"` for 2D camera tracks).
    #[serde(alias = "target", alias = "id")]
    pub target_id: String,
    pub property: MotionProperty,
    #[serde(default)]
    pub from: f32,
    #[serde(default = "default_one")]
    pub to: f32,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default = "default_track_dur")]
    pub duration_sec: f32,
    #[serde(default)]
    pub easing: EasingKind,
    #[serde(default)]
    pub stagger_sec: f32,
    /// Optional repeating loop period in seconds (Remotion `<Loop>` combinator).
    #[serde(default)]
    pub loop_duration_sec: Option<f32>,
    /// Optional frozen evaluation timestamp in seconds (Remotion `<Freeze>` combinator).
    #[serde(default)]
    pub freeze_at_sec: Option<f32>,
    /// Optional starting color hex/token when `property == MotionProperty::Color` (Oklab interpolation).
    #[serde(default)]
    pub color_from: Option<String>,
    /// Optional ending color hex/token when `property == MotionProperty::Color` (Oklab interpolation).
    #[serde(default)]
    pub color_to: Option<String>,
    /// Optional spatial/temporal frequency multiplier for `NoiseDriftX` / `NoiseDriftY` (default `1.0`).
    #[serde(default)]
    pub noise_freq: Option<f32>,
    /// After-Effects-style `loopOut` continuation mode (`clamp`, `cycle`, `pingpong`, `continue`).
    #[serde(default)]
    pub loop_mode: LoopMode,
    /// Optional zero-regex procedural expression layered onto this track (`wiggle`, `sine`, `bounce`, `beat_pulse`, `linear_rate`, `audio_envelope`).
    #[serde(default)]
    pub expression: Option<MotionExpression>,
    /// Anime.js v4 multi-keyframe stop array (`[{ at, value, easing? }, ...]`), overriding `from..to` when non-empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframes: Vec<KeyframeStop>,
    /// Extended Anime.js v4 easing curve (`cubic_bezier`, custom `spring`, `steps`, `elastic_out`, `back_out`, `bounce_out`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveEasing>,
    /// Anime.js v4 1D & 2D grid origin-aware stagger spec (`first|last|center|edges|index`, `grid`, `axis`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger: Option<StaggerSpec>,
    /// SVG `d` motion path for `MotionProperty::FollowPath`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_path_d: Option<String>,
    /// EffectCraft spatial cubic Bézier waypoints with optional `roving` constant-speed retiming.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spatial_keyframes: Vec<SpatialKeyframe>,
    /// When true on `FollowPath`, automatically rotates node along the curve tangent angle.
    #[serde(default)]
    pub auto_orient: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionCue {
    pub start_sec: f32,
    pub end_sec: f32,
    pub text: String,
}

/// Resolved timeline metadata and precompiled base canvases ready for O(1) frame evaluation.
pub struct CompiledMotionTimeline {
    pub width: u32,
    pub height: u32,
    pub clock: FrameClock,
    pub theme: Option<String>,
    pub title: Option<String>,
    pub seed: u64,
    pub motion_blur_samples: u8,
    pub shutter_angle_deg: f32,
    pub shutter_phase_deg: f32,
    pub adaptive_motion_blur: bool,
    pub post_fx: Vec<CinemaFxOp>,
    pub echo: Option<EchoSpec>,
    pub caption_style: CaptionStyle,
    pub audio: Option<Arc<DecodedMonoAudio>>,
    pub scenes: Vec<CompiledSceneEntry>,
}

pub struct CompiledSceneEntry {
    pub start_frame: u32,
    pub end_frame: u32,
    pub duration_sec: f64,
    pub transition_in: SceneTransitionKind,
    pub transition_frames: u32,
    pub entrance: EntrancePreset,
    pub tracks: Vec<MotionTrack>,
    pub captions: Vec<CaptionCue>,
    pub post_fx: Vec<CinemaFxOp>,
    pub echo: Option<EchoSpec>,
    pub responsive_time: Option<ResponsiveTimeSpec>,
    pub base_canvas: StudioCanvasSpec,
}

impl StudioMotionSpec {
    /// Recursively visits every embedded `SceneNode::Viewport3D` across all motion scenes.
    pub fn visit_viewport_3d_mut<E, F>(&mut self, mut f: F) -> Result<(), E>
    where
        F: FnMut(&mut crate::engine3d::Scene3DSpec) -> Result<(), E>,
    {
        for scene in &mut self.scenes {
            if let Some(root) = scene.root.as_mut() {
                root.visit_viewport_3d_mut(&mut f)?;
            }
            for layer in &mut scene.layers {
                layer.visit_viewport_3d_mut(&mut f)?;
            }
        }
        Ok(())
    }

    pub fn compile(&self) -> ZStudioResult<CompiledMotionTimeline> {
        if self.scenes.is_empty() {
            return Err(ZStudioError::invalid_arg(
                "motion spec requires at least one scene",
                "Provide `scenes: [{ template: \"og_card\", duration_sec: 2.0, ... }]`.",
            ));
        }
        if self.scenes.len() > MAX_MOTION_SCENES {
            return Err(ZStudioError::SceneLimit {
                message: format!("motion spec exceeds max {MAX_MOTION_SCENES} scenes"),
            });
        }

        let probe = StudioCanvasSpec {
            preset: self.preset.clone().or_else(|| Some("hd_720p".into())),
            width: self.width,
            height: self.height,
            theme: self.theme.clone(),
            ..Default::default()
        };
        let (width, height) = probe.resolve_dimensions()?;
        if width > MAX_ANIM_DIM || height > MAX_ANIM_DIM {
            return Err(ZStudioError::DimensionLimit {
                message: format!(
                    "animation canvas {width}x{height} exceeds max animated bound {MAX_ANIM_DIM}x{MAX_ANIM_DIM}"
                ),
            });
        }

        let fps = self.fps.unwrap_or(DEFAULT_ANIM_FPS).clamp(1, MAX_ANIM_FPS);
        let mut cursor_frame = 0u32;
        let mut compiled_scenes = Vec::with_capacity(self.scenes.len());

        for (idx, sc) in self.scenes.iter().enumerate() {
            if sc.tracks.len() > MAX_MOTION_TRACKS_PER_SCENE {
                return Err(ZStudioError::SceneLimit {
                    message: format!(
                        "scene {idx} exceeds max {MAX_MOTION_TRACKS_PER_SCENE} tracks"
                    ),
                });
            }
            let dur_sec = f64::from(
                sc.duration_sec
                    .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                    .clamp(0.25, 30.0),
            );
            let scene_frames = ((dur_sec * f64::from(fps)).round() as u32).max(2);
            let trans_sec = f64::from(
                sc.transition_sec
                    .unwrap_or(DEFAULT_TRANSITION_SEC)
                    .clamp(0.0, 2.0),
            );
            let trans_frames = if idx == 0 || matches!(sc.transition_in, SceneTransitionKind::Cut) {
                0
            } else {
                ((trans_sec * f64::from(fps)).round() as u32).min(scene_frames / 2)
            };

            let base_canvas = build_scene_canvas(self, sc, width, height)?;
            compiled_scenes.push(CompiledSceneEntry {
                start_frame: cursor_frame,
                end_frame: cursor_frame.saturating_add(scene_frames),
                duration_sec: dur_sec,
                transition_in: sc.transition_in,
                transition_frames: trans_frames,
                entrance: sc.entrance,
                tracks: sc.tracks.clone(),
                captions: sc.captions.clone(),
                post_fx: sc.post_fx.clone(),
                echo: sc.echo,
                responsive_time: sc.responsive_time,
                base_canvas,
            });
            cursor_frame = cursor_frame.saturating_add(scene_frames);
        }

        if cursor_frame > MAX_ANIM_FRAMES {
            return Err(ZStudioError::SceneLimit {
                message: format!(
                    "animation length ({cursor_frame} frames at {fps} fps) exceeds cap of {MAX_ANIM_FRAMES} frames"
                ),
            });
        }

        Ok(CompiledMotionTimeline {
            width,
            height,
            clock: FrameClock::new(fps, cursor_frame.max(1)),
            theme: self.theme.clone(),
            title: self.title.clone(),
            seed: self.seed.unwrap_or(0x5A45_4E4B_4F5F_3031),
            motion_blur_samples: self.motion_blur_samples.unwrap_or(1).clamp(1, 12),
            shutter_angle_deg: self.shutter_angle_deg.unwrap_or(180.0).clamp(0.0, 360.0),
            shutter_phase_deg: self.shutter_phase_deg.unwrap_or(-90.0).clamp(-180.0, 180.0),
            adaptive_motion_blur: self.adaptive_motion_blur.unwrap_or(true),
            post_fx: self.post_fx.clone(),
            echo: self.echo,
            caption_style: self.caption_style,
            audio: None,
            scenes: compiled_scenes,
        })
    }

    /// Snaps scene durations so non-initial scene cuts land cleanly on the nearest musical beat
    /// within ±0.35s (preserving readability floors >= 0.6s).
    pub fn snap_scenes_to_beats(&mut self, beat_times_sec: &[f64]) {
        if beat_times_sec.is_empty() || self.scenes.len() <= 1 {
            return;
        }
        let mut cursor = 0.0_f64;
        for idx in 0..self.scenes.len().saturating_sub(1) {
            let cur_dur = f64::from(
                self.scenes[idx]
                    .duration_sec
                    .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                    .clamp(0.6, 30.0),
            );
            let target_end = cursor + cur_dur;
            if let Some(&nearest) = beat_times_sec.iter().min_by(|a, b| {
                (*a - target_end)
                    .abs()
                    .total_cmp(&(*b - target_end).abs())
            }) && (nearest - target_end).abs() <= 0.35
                && nearest - cursor >= 0.6
            {
                let snapped_dur = (nearest - cursor).clamp(0.6, 30.0);
                self.scenes[idx].duration_sec = Some(snapped_dur as f32);
                cursor = nearest;
            } else {
                cursor = target_end;
            }
        }
    }

    /// Distributes global subtitle cues (e.g. imported from `.srt` / `.vtt`) onto their overlapping scenes.
    pub fn apply_global_captions(&mut self, global_cues: &[CaptionCue]) {
        if global_cues.is_empty() {
            return;
        }
        let mut cursor = 0.0_f32;
        for sc in &mut self.scenes {
            let dur = sc
                .duration_sec
                .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                .clamp(0.25, 30.0);
            let sc_end = cursor + dur;
            for cue in global_cues {
                if cue.end_sec > cursor && cue.start_sec < sc_end {
                    let local_start = (cue.start_sec - cursor).max(0.0);
                    let local_end = (cue.end_sec - cursor).min(dur);
                    if local_end > local_start + 0.05 {
                        sc.captions.push(CaptionCue {
                            start_sec: local_start,
                            end_sec: local_end,
                            text: cue.text.clone(),
                        });
                    }
                }
            }
            cursor = sc_end;
        }
    }

    /// Collects all scene captions in global timeline coordinates (for `.srt` export).
    pub fn collect_global_captions(&self) -> Vec<CaptionCue> {
        let mut out = Vec::new();
        let mut cursor = 0.0_f32;
        for sc in &self.scenes {
            let dur = sc
                .duration_sec
                .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                .clamp(0.25, 30.0);
            for cue in &sc.captions {
                out.push(CaptionCue {
                    start_sec: cursor + cue.start_sec.max(0.0),
                    end_sec: cursor + cue.end_sec.min(dur),
                    text: cue.text.clone(),
                });
            }
            cursor += dur;
        }
        out
    }

    /// Generates automatic subtle transition & entrance SFX cues for the motion timeline.
    pub fn build_auto_sfx_events(&self) -> Vec<SfxEvent> {
        let mut events = Vec::new();
        let mut cursor = 0.0_f64;
        for (idx, sc) in self.scenes.iter().enumerate() {
            if idx > 0 && !matches!(sc.transition_in, SceneTransitionKind::Cut) {
                events.push(SfxEvent {
                    kind: SfxKind::Whoosh,
                    time_sec: (cursor - 0.06).max(0.0),
                    gain_db: -14.0,
                });
            }
            if matches!(sc.entrance, EntrancePreset::SpringPop) {
                events.push(SfxEvent {
                    kind: SfxKind::Pop,
                    time_sec: cursor + 0.04,
                    gain_db: -15.0,
                });
            }
            let dur = f64::from(
                sc.duration_sec
                    .unwrap_or(DEFAULT_SCENE_DURATION_SEC)
                    .clamp(0.25, 30.0),
            );
            cursor += dur;
        }
        events
    }
}

fn build_scene_canvas(
    motion: &StudioMotionSpec,
    sc: &MotionSceneSpec,
    width: u32,
    height: u32,
) -> ZStudioResult<StudioCanvasSpec> {
    let mut canvas = if let Some(tpl) = &sc.template {
        compile_studio_template(tpl, sc.data.as_ref(), motion.theme.clone(), None)?
    } else if let Some(diag) = &sc.diagram {
        let mut d = diag.clone();
        if d.theme.is_none() {
            d.theme = motion.theme.clone();
        }
        d.width = Some(width);
        d.height = Some(height);
        compile_diagram_to_scene(&d)?
    } else {
        StudioCanvasSpec {
            preset: None,
            width: Some(width),
            height: Some(height),
            theme: motion.theme.clone(),
            title: motion.title.clone(),
            background: sc.background.clone().or_else(|| motion.background.clone()),
            padding: motion.padding,
            root: sc.root.clone(),
            layers: sc.layers.clone(),
            camera: sc.camera,
            time_sec: None,
        }
    };
    canvas.width = Some(width);
    canvas.height = Some(height);
    if canvas.theme.is_none() {
        canvas.theme = motion.theme.clone();
    }
    if let Some(bg) = &sc.background {
        canvas.background = Some(bg.clone());
    }
    if let Some(cam) = sc.camera {
        canvas.camera = Some(cam);
    }
    Ok(canvas)
}

impl CompiledMotionTimeline {
    /// Attaches a decoded WAV audio track to drive live Radix-2 FFT `AudioVisualizer` nodes
    /// and vocal-energy-aligned Karaoke captions per frame.
    pub fn attach_audio_wav(&mut self, wav_bytes: &[u8]) {
        if let Ok(decoded) = decode_wav_mono_f32(wav_bytes) {
            self.audio = Some(Arc::new(decoded));
        }
    }

    /// Pure deterministic frame evaluation at exact integer `frame_index`.
    pub fn evaluate_frame(&self, frame_index: u32) -> ZStudioResult<ResolvedScene> {
        let f = frame_index.min(self.clock.total_frames.saturating_sub(1));
        self.evaluate_at_time_sec(self.clock.time_sec(f))
    }

    /// Evaluates the scene at an arbitrary continuous timestamp `global_sec` (supports sub-frame
    /// shutter-angle motion blur and arbitrary timestamp snapshots).
    pub fn evaluate_at_time_sec(&self, global_sec: f64) -> ZStudioResult<ResolvedScene> {
        let max_sec = self.clock.duration_sec();
        let clamped_sec = global_sec.clamp(0.0, max_sec);
        let approx_frame = ((clamped_sec * f64::from(self.clock.fps)).floor() as u32)
            .min(self.clock.total_frames.saturating_sub(1));
        let active_idx = self
            .scenes
            .iter()
            .position(|s| approx_frame >= s.start_frame && approx_frame < s.end_frame)
            .unwrap_or(self.scenes.len().saturating_sub(1));

        let active = &self.scenes[active_idx];
        let scene_start_sec = self.clock.time_sec(active.start_frame);
        let local_sec = (clamped_sec - scene_start_sec).clamp(0.0, active.duration_sec);
        let theme = resolve_theme(self.theme.as_deref().or(Some(DEFAULT_DECK_THEME_ID)));
        let audio_ref = self.audio.as_deref();

        let mut cur_scene = evaluate_single_scene(
            active,
            local_sec,
            clamped_sec,
            self.width,
            self.height,
            self.seed,
            theme,
            self.caption_style,
            audio_ref,
        )?;

        // Blend vector-level incoming transition over outgoing scene's final frame when active.
        let trans_dur_sec = self.clock.time_sec(active.transition_frames);
        if active_idx > 0
            && active.transition_frames > 0
            && local_sec < trans_dur_sec
            && !active.transition_in.is_pixel_composited()
        {
            let prev = &self.scenes[active_idx - 1];
            let prev_global = self.clock.time_sec(prev.end_frame);
            let prev_scene = evaluate_single_scene(
                prev,
                prev.duration_sec,
                prev_global,
                self.width,
                self.height,
                self.seed,
                theme,
                self.caption_style,
                audio_ref,
            )?;
            let progress = (local_sec / trans_dur_sec.max(1e-6)).clamp(0.0, 1.0);
            let eased = EasingKind::EaseInOut.eval(progress, trans_dur_sec.max(0.2)) as f32;
            cur_scene = composite_transition(
                prev_scene,
                cur_scene,
                active.transition_in,
                eased,
                self.width as f32,
                self.height as f32,
            );
        }

        Ok(cur_scene)
    }

    /// Renders a single rasterized `Pixmap` at `global_sec`, handling pixel-composited geometric
    /// mask transitions (`ClockWipe`, `Iris`, `WipeLeft`, `WipeUp`, `Flip`, `BlurDissolve`).
    pub fn render_pixmap_at_sec(
        &self,
        session: &mut StudioRasterSession,
        global_sec: f64,
    ) -> ZStudioResult<Pixmap> {
        let max_sec = self.clock.duration_sec();
        let clamped_sec = global_sec.clamp(0.0, max_sec);
        let approx_frame = ((clamped_sec * f64::from(self.clock.fps)).floor() as u32)
            .min(self.clock.total_frames.saturating_sub(1));
        let active_idx = self
            .scenes
            .iter()
            .position(|s| approx_frame >= s.start_frame && approx_frame < s.end_frame)
            .unwrap_or(self.scenes.len().saturating_sub(1));

        let active = &self.scenes[active_idx];
        let scene_start_sec = self.clock.time_sec(active.start_frame);
        let local_sec = (clamped_sec - scene_start_sec).clamp(0.0, active.duration_sec);
        let trans_dur_sec = self.clock.time_sec(active.transition_frames);
        let theme = resolve_theme(self.theme.as_deref().or(Some(DEFAULT_DECK_THEME_ID)));
        let audio_ref = self.audio.as_deref();

        let mut base_pm = if active_idx > 0
            && active.transition_frames > 0
            && local_sec < trans_dur_sec
            && active.transition_in.is_pixel_composited()
        {
            let prev = &self.scenes[active_idx - 1];
            let prev_global = self.clock.time_sec(prev.end_frame);
            let prev_scene = evaluate_single_scene(
                prev,
                prev.duration_sec,
                prev_global,
                self.width,
                self.height,
                self.seed,
                theme,
                self.caption_style,
                audio_ref,
            )?;
            let next_scene = evaluate_single_scene(
                active,
                local_sec,
                clamped_sec,
                self.width,
                self.height,
                self.seed,
                theme,
                self.caption_style,
                audio_ref,
            )?;
            let prev_pm = session.render_pixmap(&prev_scene)?;
            let next_pm = session.render_pixmap(&next_scene)?;
            let progress = (local_sec / trans_dur_sec.max(1e-6)).clamp(0.0, 1.0);
            let eased = EasingKind::EaseInOut.eval(progress, trans_dur_sec.max(0.2)) as f32;
            composite_pixmaps_transition(&prev_pm, &next_pm, active.transition_in, eased)
        } else {
            let scene = self.evaluate_at_time_sec(clamped_sec)?;
            session.render_pixmap(&scene)?
        };

        // Apply scene-level and global 32-bit linear-light Cinema VFX / Darkroom post_fx stacks
        // with full keyframeable parameter modulation via MotionTracks targeting `"post_fx"`.
        if !active.post_fx.is_empty() || !self.post_fx.is_empty() {
            let eff_local = active.responsive_time.map_or(local_sec, |rt| {
                eval_responsive_time_sec(local_sec, active.duration_sec, rt)
            });
            let audio_lipsync = audio_ref.map_or(0.0, |a| sample_audio_lipsync_at(a, clamped_sec));
            let audio_bands = audio_ref.map_or_else(MultiBandEnvelope::default, |a| {
                extract_multiband_at(a, clamped_sec)
            });
            let mut combined_ops: Vec<CinemaFxOp> =
                Vec::with_capacity(active.post_fx.len() + self.post_fx.len());
            combined_ops.extend(active.post_fx.iter().cloned());
            combined_ops.extend(self.post_fx.iter().cloned());
            apply_fx_tracks_to_ops(
                &mut combined_ops,
                "post_fx",
                &active.tracks,
                eff_local,
                self.seed,
                audio_lipsync,
                audio_bands,
            );
            base_pm = apply_cinema_fx_stack_pixmap(&base_pm, &combined_ops, theme, clamped_sec)?;
        }

        Ok(base_pm)
    }

    /// Renders `frame_index` with adaptive linear-light shutter-angle motion blur and optional Echo trails.
    pub fn render_frame_pixmap(
        &self,
        session: &mut StudioRasterSession,
        frame_index: u32,
    ) -> ZStudioResult<Pixmap> {
        let base_sec = self.clock.time_sec(frame_index);
        let active_idx = self
            .scenes
            .iter()
            .position(|s| frame_index >= s.start_frame && frame_index < s.end_frame)
            .unwrap_or(self.scenes.len().saturating_sub(1));
        let active = &self.scenes[active_idx];
        let local_sec = (base_sec - self.clock.time_sec(active.start_frame)).max(0.0);

        let max_samples = self.motion_blur_samples.clamp(1, 12);
        let shutter_sec = (f64::from(self.shutter_angle_deg) / 360.0) / f64::from(self.clock.fps);
        let samples = if max_samples <= 1 || self.shutter_angle_deg <= 1.0 {
            1
        } else if self.adaptive_motion_blur {
            estimate_adaptive_blur_samples(
                &active.tracks,
                active.base_canvas.camera.as_ref(),
                local_sec,
                shutter_sec,
                max_samples,
            )
        } else {
            usize::from(max_samples)
        };

        let main_pm = if samples <= 1 {
            self.render_pixmap_at_sec(session, base_sec)?
        } else {
            let phase_sec =
                (f64::from(self.shutter_phase_deg) / 360.0) / f64::from(self.clock.fps);
            let mut sub_frames = Vec::with_capacity(samples);
            let mut weights = Vec::with_capacity(samples);
            for s in 0..samples {
                let frac = (s as f64) / ((samples - 1) as f64);
                let t_sec = (base_sec + phase_sec + frac * shutter_sec).max(0.0);
                sub_frames.push(self.render_pixmap_at_sec(session, t_sec)?);
                // Smooth tent/Gaussian-like shutter weighting centered on the exposure window
                let centered = (frac - 0.5).abs() * 2.0;
                weights.push((1.0 - centered * 0.35) as f32);
            }
            blend_pixmaps_linear_weighted(&sub_frames, &weights)?
        };

        if let Some(echo) = active.echo.or(self.echo)
            && echo.count > 0
            && echo.delay_sec.abs() > 1e-4
        {
            let count = usize::from(echo.count.min(crate::compositor::MAX_ECHO_COUNT));
            let mut stack = Vec::with_capacity(count + 1);
            stack.push(main_pm);
            for k in 1..=count {
                let t_echo = (base_sec + f64::from(echo.delay_sec) * (k as f64))
                    .clamp(0.0, self.clock.duration_sec());
                stack.push(self.render_pixmap_at_sec(session, t_echo)?);
            }
            return composite_echo_stack_linear(&stack, &echo);
        }

        Ok(main_pm)
    }

    /// Renders a bounded contiguous frame range `[start_frame, start_frame + count)` in parallel
    /// across up to 4 threads so streaming video encoding stays under ~64 MB peak RAM even for
    /// long 1080p timelines.
    pub fn render_frame_chunk(&self, start_frame: u32, count: u32) -> ZStudioResult<Vec<Pixmap>> {
        let end_frame = start_frame.saturating_add(count).min(self.clock.total_frames);
        if start_frame >= end_frame {
            return Ok(Vec::new());
        }
        let chunk_len = (end_frame - start_frame) as usize;
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, crate::darkroom::MAX_STUDIO_WORKERS)
            .min(chunk_len.max(1));

        if workers <= 1 || chunk_len <= 2 {
            let mut session = StudioRasterSession::new(self.width, self.height)?;
            let mut out = Vec::with_capacity(chunk_len);
            for frame_idx in start_frame..end_frame {
                out.push(self.render_frame_pixmap(&mut session, frame_idx)?);
            }
            return Ok(out);
        }

        let per_worker = chunk_len.div_ceil(workers);
        let mut results: Vec<ZStudioResult<Vec<Pixmap>>> = Vec::with_capacity(workers);
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for w_idx in 0..workers {
                let s = start_frame + (w_idx * per_worker) as u32;
                let e = (s + per_worker as u32).min(end_frame);
                if s >= e {
                    continue;
                }
                handles.push(scope.spawn(move || -> ZStudioResult<Vec<Pixmap>> {
                    let mut session = StudioRasterSession::new(self.width, self.height)?;
                    let mut slice = Vec::with_capacity((e - s) as usize);
                    for frame_idx in s..e {
                        slice.push(self.render_frame_pixmap(&mut session, frame_idx)?);
                    }
                    Ok(slice)
                }));
            }
            for h in handles {
                match h.join() {
                    Ok(res) => results.push(res),
                    Err(_) => results.push(Err(ZStudioError::render(
                        "parallel motion frame chunk worker panicked",
                    ))),
                }
            }
        });

        let mut out = Vec::with_capacity(chunk_len);
        for part in results {
            out.extend(part?);
        }
        Ok(out)
    }

    /// Parallel multi-core frame rasterization (capped at 4 workers, each reusing a single
    /// `StudioRasterSession` buffer) returning ordered premultiplied `Pixmap`s.
    pub fn render_all_pixmaps(&self) -> ZStudioResult<Vec<Pixmap>> {
        self.render_frame_chunk(0, self.clock.total_frames)
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_single_scene(
    entry: &CompiledSceneEntry,
    local_sec: f64,
    global_sec: f64,
    width: u32,
    height: u32,
    seed: u64,
    theme: &DocumentTheme,
    caption_style: CaptionStyle,
    audio: Option<&DecodedMonoAudio>,
) -> ZStudioResult<ResolvedScene> {
    let mut canvas = entry.base_canvas.clone();
    canvas.time_sec = Some(global_sec);
    let eff_local = entry.responsive_time.map_or(local_sec, |rt| {
        eval_responsive_time_sec(local_sec, entry.duration_sec, rt)
    });
    let audio_lipsync = audio.map_or(0.0, |a| sample_audio_lipsync_at(a, global_sec));
    let audio_bands = audio.map_or_else(MultiBandEnvelope::default, |a| {
        extract_multiband_at(a, global_sec)
    });

    // 1. Apply explicit motion tracks onto virtual 2D camera & SceneNode trees
    if !entry.tracks.is_empty() {
        apply_camera_tracks(&mut canvas, &entry.tracks, eff_local, seed, audio_lipsync, audio_bands);
        if let Some(root) = canvas.root.as_mut() {
            apply_tracks_to_node(
                root,
                &entry.tracks,
                eff_local,
                0,
                1,
                seed,
                theme,
                audio_lipsync,
                audio_bands,
            );
        }
        let layer_count = canvas.layers.len().max(1);
        for (idx, layer) in canvas.layers.iter_mut().enumerate() {
            apply_tracks_to_node(
                layer,
                &entry.tracks,
                eff_local,
                idx,
                layer_count,
                seed,
                theme,
                audio_lipsync,
                audio_bands,
            );
        }
    }

    // 1b. Populate dynamic runtime nodes (AudioVisualizer, Particles, SplitText, Viewport3D, Path, AdjustmentLayer)
    if let Some(root) = canvas.root.as_mut() {
        populate_audio_visualizers(root, audio, global_sec, eff_local, seed);
    }
    for layer in &mut canvas.layers {
        populate_audio_visualizers(layer, audio, global_sec, eff_local, seed);
    }

    // 2. Apply timed caption overlay (`lower_third`, `karaoke_pill`, or `kinetic_slam`)
    if let Some(cue) = entry
        .captions
        .iter()
        .find(|c| local_sec >= f64::from(c.start_sec) && local_sec <= f64::from(c.end_sec))
        && let Some(node) =
            build_caption_layer_node(cue, local_sec, width, height, caption_style, audio)
    {
        canvas.layers.push(node);
    }

    let mut resolved = resolve_scene(&canvas)?;

    // 3. Apply scene-level entrance choreography directly on resolved foreground DrawCmds
    // (skipping index 0 background rect so the canvas never flashes transparent!)
    apply_entrance_to_commands(&mut resolved.commands, entry.entrance, local_sec, height as f32);
    Ok(resolved)
}

/// Shared 60/30/10 burned-in caption `SceneNode` builder reused identically by both
/// `CompiledMotionTimeline` and `nle` video rendering (`LowerThird`, `KaraokePill`, `KineticSlam`).
pub(crate) fn build_caption_layer_node(
    cue: &CaptionCue,
    local_sec: f64,
    width: u32,
    height: u32,
    caption_style: CaptionStyle,
    audio: Option<&DecodedMonoAudio>,
) -> Option<SceneNode> {
    let cap_fade = interpolate_clamped(
        local_sec,
        f64::from(cue.start_sec),
        0.16,
        0.0,
        1.0,
        EasingKind::EaseOut,
    );
    match caption_style {
        CaptionStyle::LowerThird => {
            let cap_w = (width as f32 * 0.78).min(960.0);
            let cap_h = 54.0;
            let cap_x = (width as f32 - cap_w) * 0.5;
            let cap_y = height as f32 - cap_h - 34.0;
            Some(SceneNode::Row {
                gap: Some(0.0),
                align: FlexAlign::Center,
                justify: FlexJustify::Center,
                style: BoxStyle {
                    x: Some(cap_x),
                    y: Some(cap_y),
                    width: Some(cap_w),
                    height: Some(cap_h),
                    padding: Some(12.0),
                    radius: Some(14.0),
                    fill: Some(PaintSpec::Color("surface".into())),
                    stroke: Some("accent".into()),
                    stroke_width: Some(1.4),
                    opacity: Some(cap_fade * 0.94),
                    ..Default::default()
                },
                children: vec![SceneNode::Text {
                    text: cue.text.clone(),
                    size: Some(20.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Center,
                    line_height: Some(1.2),
                    max_lines: Some(2),
                    letter_spacing: None,
                    style: BoxStyle {
                        fit_text: true,
                        min_font_size: Some(13.0),
                        ..Default::default()
                    },
                }],
            })
        }
        CaptionStyle::KaraokePill => {
            let words = align_cue_to_words(cue, audio);
            let pages = create_tiktok_caption_pages(&words, 5, 34);
            let active_page = pages
                .iter()
                .find(|p| local_sec >= f64::from(p.start_sec) && local_sec <= f64::from(p.end_sec))
                .or_else(|| pages.last())?;
            let cap_w = (width as f32 * 0.80).min(860.0);
            let cap_h = 58.0;
            let cap_x = (width as f32 - cap_w) * 0.5;
            let cap_y = height as f32 - cap_h - 46.0;
            let word_nodes: Vec<SceneNode> = active_page
                .words
                .iter()
                .map(|w| {
                    let is_active =
                        local_sec >= f64::from(w.start_sec) && local_sec <= f64::from(w.end_sec);
                    if is_active {
                        SceneNode::Badge {
                            text: w.text.clone(),
                            accent: true,
                            size: Some(19.0),
                            style: BoxStyle::default(),
                        }
                    } else {
                        SceneNode::Text {
                            text: w.text.clone(),
                            size: Some(19.0),
                            bold: true,
                            italic: false,
                            mono: false,
                            color: Some(if local_sec > f64::from(w.end_sec) {
                                "fg".into()
                            } else {
                                "muted".into()
                            }),
                            align: TextAlign::Center,
                            line_height: Some(1.2),
                            max_lines: Some(1),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        }
                    }
                })
                .collect();
            Some(SceneNode::Row {
                gap: Some(10.0),
                align: FlexAlign::Center,
                justify: FlexJustify::Center,
                style: BoxStyle {
                    x: Some(cap_x),
                    y: Some(cap_y),
                    width: Some(cap_w),
                    height: Some(cap_h),
                    padding: Some(10.0),
                    radius: Some(16.0),
                    fill: Some(PaintSpec::Color("surface".into())),
                    stroke: Some("border".into()),
                    stroke_width: Some(1.2),
                    opacity: Some(cap_fade * 0.96),
                    ..Default::default()
                },
                children: word_nodes,
            })
        }
        CaptionStyle::KineticSlam => {
            let words = align_cue_to_words(cue, audio);
            let pages = create_tiktok_caption_pages(&words, 3, 20);
            let active_page = pages
                .iter()
                .find(|p| local_sec >= f64::from(p.start_sec) && local_sec <= f64::from(p.end_sec))
                .or_else(|| pages.last())?;
            let phrase: String = active_page
                .words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
                .to_uppercase();
            let pop_dy = interpolate_clamped(
                local_sec,
                f64::from(active_page.start_sec),
                0.22,
                18.0,
                0.0,
                EasingKind::SpringBouncy,
            );
            let box_w = (width as f32 * 0.84).min(900.0);
            let box_h = 84.0;
            let box_x = (width as f32 - box_w) * 0.5;
            let box_y = height as f32 * 0.68 - box_h * 0.5 + pop_dy;
            Some(SceneNode::Row {
                gap: Some(0.0),
                align: FlexAlign::Center,
                justify: FlexJustify::Center,
                style: BoxStyle {
                    x: Some(box_x),
                    y: Some(box_y),
                    width: Some(box_w),
                    height: Some(box_h),
                    padding: Some(14.0),
                    radius: Some(18.0),
                    fill: Some(PaintSpec::Color("accent".into())),
                    opacity: Some(0.95),
                    ..Default::default()
                },
                children: vec![SceneNode::Text {
                    text: phrase,
                    size: Some(38.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("accent_fg".into()),
                    align: TextAlign::Center,
                    line_height: Some(1.1),
                    max_lines: Some(1),
                    letter_spacing: Some(0.6),
                    style: BoxStyle {
                        fit_text: true,
                        min_font_size: Some(16.0),
                        ..Default::default()
                    },
                }],
            })
        }
    }
}

fn eval_track_progress_with_loop(elapsed: f64, dur: f64, loop_mode: LoopMode) -> f64 {
    if elapsed <= 0.0 {
        return 0.0;
    }
    let d = dur.max(1e-4);
    match loop_mode {
        LoopMode::Clamp => (elapsed / d).clamp(0.0, 1.0),
        LoopMode::Cycle => (elapsed / d).rem_euclid(1.0),
        LoopMode::PingPong => {
            let phase = (elapsed / d).rem_euclid(2.0);
            if phase <= 1.0 { phase } else { 2.0 - phase }
        }
        LoopMode::Continue => (elapsed / d).clamp(0.0, 1.0),
    }
}

fn eval_motion_track_value(
    track: &MotionTrack,
    local_sec: f64,
    sibling_idx: usize,
    sibling_total: usize,
    seed: u64,
    audio_lipsync: f32,
    audio_bands: MultiBandEnvelope,
) -> (f64, f64, f32) {
    let stag_offset = if let Some(ref stag) = track.stagger {
        f64::from(eval_stagger_delay_sec(stag, sibling_idx, sibling_total.max(1)))
    } else {
        f64::from(track.stagger_sec) * (sibling_idx as f64)
    };
    let start = f64::from(track.start_sec) + stag_offset;
    let eff_sec = eval_track_local_time(
        local_sec,
        start,
        track.loop_duration_sec.map(f64::from),
        track.freeze_at_sec.map(f64::from),
    );
    let dur = f64::from(track.duration_sec).max(1e-4);
    let elapsed = eff_sec - start;

    let base_val = if !track.keyframes.is_empty() {
        let u = eval_track_progress_with_loop(elapsed, dur, track.loop_mode);
        eval_keyframes(&track.keyframes, u, dur, track.easing)
    } else if let Some(ref curve) = track.curve {
        if elapsed <= 0.0 {
            track.from
        } else {
            let u = eval_track_progress_with_loop(elapsed, dur, track.loop_mode);
            let eased = eval_curve_easing(curve, u, u * dur) as f32;
            track.from + (track.to - track.from) * eased
        }
    } else {
        eval_track_value_with_loop(
            eff_sec,
            start,
            dur,
            track.from,
            track.to,
            track.easing,
            track.loop_mode,
        )
    };

    let expr_delta = track.expression.as_ref().map_or(0.0, |e| {
        eval_motion_expression_with_audio(
            e,
            eff_sec,
            start,
            seed,
            sibling_idx,
            audio_lipsync,
            audio_bands,
        )
    });
    (start, eff_sec, base_val + expr_delta)
}

fn apply_camera_tracks(
    canvas: &mut StudioCanvasSpec,
    tracks: &[MotionTrack],
    local_sec: f64,
    seed: u64,
    audio_lipsync: f32,
    audio_bands: MultiBandEnvelope,
) {
    for track in tracks {
        if !matches!(
            track.property,
            MotionProperty::CameraZoom
                | MotionProperty::CameraPanX
                | MotionProperty::CameraPanY
                | MotionProperty::CameraRotate
        ) {
            continue;
        }
        let (_, _, val) =
            eval_motion_track_value(track, local_sec, 0, 1, seed, audio_lipsync, audio_bands);
        let cam = canvas.camera.get_or_insert_with(Camera2D::default);
        match track.property {
            MotionProperty::CameraZoom => cam.zoom = val.clamp(0.1, 16.0),
            MotionProperty::CameraPanX => cam.pan_x = val,
            MotionProperty::CameraPanY => cam.pan_y = val,
            MotionProperty::CameraRotate => cam.rotation_deg = val,
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_tracks_to_node(
    node: &mut SceneNode,
    tracks: &[MotionTrack],
    local_sec: f64,
    sibling_idx: usize,
    sibling_total: usize,
    seed: u64,
    theme: &DocumentTheme,
    audio_lipsync: f32,
    audio_bands: MultiBandEnvelope,
) {
    let node_id = node_style_ref(node).and_then(|s| s.id.as_deref()).map(ToOwned::to_owned);

    for track in tracks {
        if matches!(
            track.property,
            MotionProperty::CameraZoom
                | MotionProperty::CameraPanX
                | MotionProperty::CameraPanY
                | MotionProperty::CameraRotate
        ) {
            continue;
        }
        let matches = track.target_id == "*"
            || node_id.as_deref().is_some_and(|id| id == track.target_id);
        if !matches {
            continue;
        }
        let (start, eff_sec, val) = eval_motion_track_value(
            track,
            local_sec,
            sibling_idx,
            sibling_total,
            seed,
            audio_lipsync,
            audio_bands,
        );
        match track.property {
            MotionProperty::Opacity => {
                if let Some(st) = node_style_mut(node) {
                    st.opacity = Some(val.clamp(0.0, 1.0));
                }
            }
            MotionProperty::TranslateX => {
                if let Some(st) = node_style_mut(node) {
                    st.x = Some(st.x.unwrap_or(0.0) + val);
                }
            }
            MotionProperty::TranslateY => {
                if let Some(st) = node_style_mut(node) {
                    st.y = Some(st.y.unwrap_or(0.0) + val);
                }
            }
            MotionProperty::RotationDeg => {
                if let Some(st) = node_style_mut(node) {
                    st.rotation_deg = Some(val);
                }
            }
            MotionProperty::Scale => {
                if let Some(st) = node_style_mut(node) {
                    st.scale = Some(val.clamp(0.02, 8.0));
                }
            }
            MotionProperty::ScaleX => {
                if let Some(st) = node_style_mut(node) {
                    st.scale_x = Some(val.clamp(0.02, 8.0));
                }
            }
            MotionProperty::ScaleY => {
                if let Some(st) = node_style_mut(node) {
                    st.scale_y = Some(val.clamp(0.02, 8.0));
                }
            }
            MotionProperty::SkewX => {
                if let Some(st) = node_style_mut(node) {
                    st.skew_x_deg = Some(val.clamp(-75.0, 75.0));
                }
            }
            MotionProperty::SkewY => {
                if let Some(st) = node_style_mut(node) {
                    st.skew_y_deg = Some(val.clamp(-75.0, 75.0));
                }
            }
            MotionProperty::TrimStart => {
                if let SceneNode::Path {
                    trim_start,
                    operators,
                    ..
                } = node
                {
                    let clamped = val.clamp(0.0, 1.0);
                    let mut updated_op = false;
                    for op in operators.iter_mut() {
                        if let ShapeOperator::TrimPaths { start, .. } = op {
                            *start = clamped;
                            updated_op = true;
                        }
                    }
                    if !updated_op {
                        *trim_start = Some(clamped);
                    }
                }
            }
            MotionProperty::TrimEnd => {
                if let SceneNode::Path {
                    trim_end,
                    operators,
                    ..
                } = node
                {
                    let clamped = val.clamp(0.0, 1.0);
                    let mut updated_op = false;
                    for op in operators.iter_mut() {
                        if let ShapeOperator::TrimPaths { end, .. } = op {
                            *end = clamped;
                            updated_op = true;
                        }
                    }
                    if !updated_op {
                        *trim_end = Some(clamped);
                    }
                }
            }
            MotionProperty::TrimOffset => {
                if let SceneNode::Path { operators, .. } = node {
                    for op in operators.iter_mut() {
                        if let ShapeOperator::TrimPaths { offset_deg, .. } = op {
                            *offset_deg = val;
                        }
                    }
                }
            }
            MotionProperty::Morph => {
                if let SceneNode::Path { morph_progress, .. } = node {
                    *morph_progress = Some(val.clamp(0.0, 1.0));
                }
            }
            MotionProperty::Progress => match node {
                SceneNode::ProgressBar { progress, .. } => *progress = val.clamp(0.0, 1.0),
                SceneNode::AnimatedCounter { progress, .. }
                | SceneNode::MaskedGroup { progress, .. }
                | SceneNode::AdjustmentLayer { progress, .. }
                | SceneNode::SplitText { progress, .. } => *progress = Some(val.clamp(0.0, 1.0)),
                _ => {}
            },
            MotionProperty::SplitProgress => {
                if let SceneNode::SplitText { progress, .. } = node {
                    *progress = Some(val.clamp(0.0, 1.0));
                }
            }
            MotionProperty::FollowPath => {
                let sample = if !track.spatial_keyframes.is_empty() {
                    let mut keys = track.spatial_keyframes.clone();
                    if keys.iter().any(|k| k.roving) {
                        retime_roving_spatial(&mut keys);
                    }
                    let sp = SpatialMotionPath::from_spatial_keyframes(&keys);
                    sp.sample_at_fraction(f64::from(val.clamp(0.0, 1.0)))
                } else if let Some(ref d) = track.follow_path_d {
                    let bez = parse_svg_path_d(d);
                    let sp = SpatialMotionPath::from_bez_path(&bez);
                    sp.sample_at_fraction(f64::from(val.clamp(0.0, 1.0)))
                } else {
                    None
                };
                if let Some(sample) = sample
                    && let Some(st) = node_style_mut(node)
                {
                    st.x = Some(sample.x);
                    st.y = Some(sample.y);
                    if track.auto_orient {
                        st.rotation_deg = Some(sample.angle_deg);
                    }
                }
            }
            MotionProperty::Typewriter => {
                if let SceneNode::Text { text, .. } = node {
                    let chars: Vec<char> = text.chars().collect();
                    let keep = ((chars.len() as f32) * val.clamp(0.0, 1.0)).round() as usize;
                    *text = chars.into_iter().take(keep).collect();
                }
            }
            MotionProperty::Color => {
                if let (Some(cf), Some(ct)) = (track.color_from.as_deref(), track.color_to.as_deref())
                    && let (Some(c0), Some(c1)) = (Rgba8::resolve(cf, theme), Rgba8::resolve(ct, theme))
                {
                    let frac = interpolate_clamped(
                        eff_sec,
                        start,
                        f64::from(track.duration_sec),
                        0.0,
                        1.0,
                        track.easing,
                    );
                    let blended = interpolate_rgba_oklab(c0, c1, frac);
                    let hex = blended.to_hex_rgb();
                    match node {
                        SceneNode::Text { color, .. } | SceneNode::SplitText { color, .. } => {
                            *color = Some(hex)
                        }
                        _ => {
                            if let Some(st) = node_style_mut(node) {
                                st.fill = Some(PaintSpec::Color(hex));
                            }
                        }
                    }
                }
            }
            MotionProperty::NoiseDriftX => {
                let freq = f64::from(track.noise_freq.unwrap_or(1.0).max(0.05));
                let offset = (noise_2d(seed ^ 0xA11C, eff_sec * freq, sibling_idx as f64 * 1.7) as f32) * val;
                if let Some(st) = node_style_mut(node) {
                    st.x = Some(st.x.unwrap_or(0.0) + offset);
                }
            }
            MotionProperty::NoiseDriftY => {
                let freq = f64::from(track.noise_freq.unwrap_or(1.0).max(0.05));
                let offset = (noise_2d(seed ^ 0xB22D, eff_sec * freq, sibling_idx as f64 * 2.3) as f32) * val;
                if let Some(st) = node_style_mut(node) {
                    st.y = Some(st.y.unwrap_or(0.0) + offset);
                }
            }
            MotionProperty::SpotlightX => {
                if let SceneNode::SpotlightCallout { target_x, .. } = node {
                    *target_x = val;
                }
            }
            MotionProperty::SpotlightY => {
                if let SceneNode::SpotlightCallout { target_y, .. } = node {
                    *target_y = val;
                }
            }
            MotionProperty::OrbitYaw => {
                if let SceneNode::Viewport3D { scene_3d, .. } = node {
                    scene_3d.camera.orbit_yaw_deg = val;
                }
            }
            MotionProperty::OrbitPitch => {
                if let SceneNode::Viewport3D { scene_3d, .. } = node {
                    scene_3d.camera.orbit_pitch_deg = val;
                }
            }
            MotionProperty::Time3D => {
                if let SceneNode::Viewport3D { time_sec, .. } = node {
                    *time_sec = Some(val);
                }
            }
            MotionProperty::PerspectiveRx => {
                if let SceneNode::PerspectiveCard { perspective, .. } = node {
                    perspective.rotate_x_deg = val;
                }
            }
            MotionProperty::PerspectiveRy => {
                if let SceneNode::PerspectiveCard { perspective, .. } = node {
                    perspective.rotate_y_deg = val;
                }
            }
            MotionProperty::PerspectiveZ => {
                if let SceneNode::PerspectiveCard { perspective, .. } = node {
                    perspective.translate_z_px = val;
                }
            }
            MotionProperty::FxIntensity
            | MotionProperty::FxRadius
            | MotionProperty::FxAmount
            | MotionProperty::FxThreshold
            | MotionProperty::FxEvolution
            | MotionProperty::FxAngle
            | MotionProperty::FxStrength => {
                if let SceneNode::AdjustmentLayer { ops, .. } = node {
                    apply_fx_param_to_ops(ops, track.property, val, None);
                }
            }
            MotionProperty::CameraZoom
            | MotionProperty::CameraPanX
            | MotionProperty::CameraPanY
            | MotionProperty::CameraRotate => {}
        }
    }

    match node {
        SceneNode::Row { children, .. }
        | SceneNode::Column { children, .. }
        | SceneNode::Grid { children, .. }
        | SceneNode::Stack { children, .. }
        | SceneNode::Card { children, .. }
        | SceneNode::DeviceMockup { children, .. }
        | SceneNode::MaskedGroup { children, .. }
        | SceneNode::TransformGroup { children, .. }
        | SceneNode::PerspectiveCard { children, .. } => {
            let total = children.len().max(1);
            for (ci, ch) in children.iter_mut().enumerate() {
                apply_tracks_to_node(
                    ch,
                    tracks,
                    local_sec,
                    ci,
                    total,
                    seed,
                    theme,
                    audio_lipsync,
                    audio_bands,
                );
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            apply_tracks_to_node(
                matte,
                tracks,
                local_sec,
                0,
                1,
                seed,
                theme,
                audio_lipsync,
                audio_bands,
            );
            let total = children.len().max(1);
            for (ci, ch) in children.iter_mut().enumerate() {
                apply_tracks_to_node(
                    ch,
                    tracks,
                    local_sec,
                    ci,
                    total,
                    seed,
                    theme,
                    audio_lipsync,
                    audio_bands,
                );
            }
        }
        SceneNode::Repeater { child, .. } => {
            apply_tracks_to_node(
                child,
                tracks,
                local_sec,
                sibling_idx,
                sibling_total,
                seed,
                theme,
                audio_lipsync,
                audio_bands,
            );
        }
        _ => {}
    }
}

fn apply_entrance_to_commands(
    commands: &mut [DrawCmd],
    entrance: EntrancePreset,
    local_sec: f64,
    canvas_h: f32,
) {
    if matches!(entrance, EntrancePreset::None) || commands.len() <= 1 {
        return;
    }
    // Keep background fill + background grid intact; animate foreground elements cleanly.
    let fg_start = first_foreground_cmd_index(commands);
    let fg_len = commands.len().saturating_sub(fg_start).max(1);

    for (rel_i, cmd) in commands[fg_start..].iter_mut().enumerate() {
        match entrance {
            EntrancePreset::None => {}
            EntrancePreset::FadeUp => {
                // Start at 0.22 alpha on frame 0 so video/GIF poster thumbnails are never dead black.
                let op = interpolate_clamped(local_sec, 0.0, 0.55, 0.22, 1.0, EasingKind::EaseOutCubic);
                let dy = interpolate_clamped(local_sec, 0.0, 0.55, 24.0, 0.0, EasingKind::EaseOutCubic);
                transform_draw_cmd(cmd, 0.0, dy, op);
            }
            EntrancePreset::SpringPop => {
                let op = interpolate_clamped(local_sec, 0.0, 0.35, 0.22, 1.0, EasingKind::EaseOut);
                let dy = interpolate_clamped(
                    local_sec,
                    0.0,
                    0.65,
                    38.0,
                    0.0,
                    EasingKind::SpringBouncy,
                );
                transform_draw_cmd(cmd, 0.0, dy, op);
            }
            EntrancePreset::SlideIn => {
                let dx = interpolate_clamped(
                    local_sec,
                    0.0,
                    0.55,
                    -64.0,
                    0.0,
                    EasingKind::SpringSnappy,
                );
                let op = interpolate_clamped(local_sec, 0.0, 0.4, 0.22, 1.0, EasingKind::EaseOut);
                transform_draw_cmd(cmd, dx, 0.0, op);
            }
            EntrancePreset::StaggerChildren => {
                let group_frac = (rel_i as f64) / (fg_len as f64);
                let delay = group_frac * 0.65;
                let op = interpolate_clamped(local_sec, delay, 0.42, 0.0, 1.0, EasingKind::EaseOut);
                let dy = interpolate_clamped(
                    local_sec,
                    delay,
                    0.48,
                    18.0,
                    0.0,
                    EasingKind::SpringSnappy,
                );
                transform_draw_cmd(cmd, 0.0, dy, op);
            }
            EntrancePreset::DrawOn => {
                let group_frac = (rel_i as f64) / (fg_len as f64);
                let delay = group_frac * 0.7;
                let op = interpolate_clamped(local_sec, delay, 0.35, 0.0, 1.0, EasingKind::EaseOut);
                if let DrawCmd::Path { path, .. } = cmd {
                    let frac = interpolate_clamped(local_sec, delay, 0.55, 0.0, 1.0, EasingKind::EaseOutCubic);
                    *path = crate::svg_path::trim_bez_path(path, 0.0, f64::from(frac));
                }
                let dy = (1.0 - op) * (canvas_h * 0.01);
                transform_draw_cmd(cmd, 0.0, dy, op);
            }
        }
    }
}

fn composite_transition(
    mut prev: ResolvedScene,
    mut next: ResolvedScene,
    kind: SceneTransitionKind,
    t: f32,
    width: f32,
    height: f32,
) -> ResolvedScene {
    let t = t.clamp(0.0, 1.0);
    let mut combined = Vec::with_capacity(prev.commands.len() + next.commands.len());

    // Keep clean opaque canvas base from incoming scene so background never dips to transparent.
    if let Some(bg) = next.commands.first() {
        combined.push(bg.clone());
    }

    let prev_fg_start = first_foreground_cmd_index(&prev.commands);
    let next_fg_start = first_foreground_cmd_index(&next.commands);

    match kind {
        SceneTransitionKind::Cut => return next,
        SceneTransitionKind::Crossfade => {
            for cmd in prev.commands.drain(prev_fg_start..) {
                let mut c = cmd;
                transform_draw_cmd(&mut c, 0.0, 0.0, 1.0 - t);
                combined.push(c);
            }
            for cmd in next.commands.drain(next_fg_start..) {
                let mut c = cmd;
                transform_draw_cmd(&mut c, 0.0, 0.0, t);
                combined.push(c);
            }
        }
        SceneTransitionKind::SlideLeft => {
            let prev_dx = -width * t;
            let next_dx = width * (1.0 - t);
            for mut c in prev.commands.drain(prev_fg_start..) {
                transform_draw_cmd(&mut c, prev_dx, 0.0, 1.0 - t * 0.3);
                combined.push(c);
            }
            for mut c in next.commands.drain(next_fg_start..) {
                transform_draw_cmd(&mut c, next_dx, 0.0, 1.0);
                combined.push(c);
            }
        }
        SceneTransitionKind::SlideUp => {
            let prev_dy = -height * t;
            let next_dy = height * (1.0 - t);
            for mut c in prev.commands.drain(prev_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, prev_dy, 1.0 - t * 0.3);
                combined.push(c);
            }
            for mut c in next.commands.drain(next_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, next_dy, 1.0);
                combined.push(c);
            }
        }
        SceneTransitionKind::ZoomIn => {
            for mut c in prev.commands.drain(prev_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, -16.0 * t, 1.0 - t);
                combined.push(c);
            }
            for mut c in next.commands.drain(next_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, 22.0 * (1.0 - t), t);
                combined.push(c);
            }
        }
        // Pixel-composited transitions fall back cleanly to crossfade when evaluated purely as SVG commands.
        SceneTransitionKind::WipeLeft
        | SceneTransitionKind::WipeUp
        | SceneTransitionKind::ClockWipe
        | SceneTransitionKind::Iris
        | SceneTransitionKind::Flip
        | SceneTransitionKind::BlurDissolve => {
            for mut c in prev.commands.drain(prev_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, 0.0, 1.0 - t);
                combined.push(c);
            }
            for mut c in next.commands.drain(next_fg_start..) {
                transform_draw_cmd(&mut c, 0.0, 0.0, t);
                combined.push(c);
            }
        }
    }

    next.commands = combined;
    next
}

fn first_foreground_cmd_index(commands: &[DrawCmd]) -> usize {
    // Index 0 is always the canvas base rect; dot/line grids are small background circles/lines.
    let mut i = 1usize.min(commands.len());
    while i < commands.len() {
        let is_bg_dot = matches!(
            commands[i],
            DrawCmd::Circle { r, stroke: None, .. } if r <= 4.1
        );
        let is_bg_grid_line = matches!(
            commands[i],
            DrawCmd::Line { width, dashed: false, x1, y1, x2, y2, .. }
                if width <= 1.05 && ((x1 == 0.0 && y1 == y2) || (y1 == 0.0 && x1 == x2))
        );
        if is_bg_dot || is_bg_grid_line {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn transform_draw_cmd(cmd: &mut DrawCmd, dx: f32, dy: f32, opacity_mult: f32) {
    let om = opacity_mult.clamp(0.0, 1.0);
    match cmd {
        DrawCmd::FillRect {
            x, y, paint, opacity, ..
        } => {
            *x += dx;
            *y += dy;
            *opacity *= om;
            shift_paint(paint, dx, dy);
        }
        DrawCmd::StrokeRect { x, y, opacity, .. } => {
            *x += dx;
            *y += dy;
            *opacity *= om;
        }
        DrawCmd::BlurredShadow { x, y, color, .. } => {
            *x += dx;
            *y += dy;
            color.a = ((f32::from(color.a) * om).round()).clamp(0.0, 255.0) as u8;
        }
        DrawCmd::Circle {
            cx,
            cy,
            fill,
            opacity,
            ..
        } => {
            *cx += dx;
            *cy += dy;
            *opacity *= om;
            if let Some(p) = fill {
                shift_paint(p, dx, dy);
            }
        }
        DrawCmd::Ellipse {
            cx,
            cy,
            fill,
            opacity,
            ..
        } => {
            *cx += dx;
            *cy += dy;
            *opacity *= om;
            if let Some(p) = fill {
                shift_paint(p, dx, dy);
            }
        }
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            opacity,
            ..
        } => {
            *x1 += dx;
            *y1 += dy;
            *x2 += dx;
            *y2 += dy;
            *opacity *= om;
        }
        DrawCmd::Path {
            path, fill, opacity, ..
        } => {
            if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                path.apply_affine(Affine::translate((f64::from(dx), f64::from(dy))));
            }
            *opacity *= om;
            if let Some(p) = fill {
                shift_paint(p, dx, dy);
            }
        }
        DrawCmd::StyledPath {
            path,
            fill,
            stroke_paint,
            opacity,
            ..
        } => {
            if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                path.apply_affine(Affine::translate((f64::from(dx), f64::from(dy))));
            }
            *opacity *= om;
            if let Some(p) = fill {
                shift_paint(p, dx, dy);
            }
            if let Some(sp) = stroke_paint {
                shift_paint(sp, dx, dy);
            }
        }
        DrawCmd::TextLine {
            x,
            baseline_y,
            opacity,
            ..
        }
        | DrawCmd::RotatedText {
            x,
            baseline_y,
            opacity,
            ..
        } => {
            *x += dx;
            *baseline_y += dy;
            *opacity *= om;
        }
        DrawCmd::RasterImage { x, y, opacity, .. } => {
            *x += dx;
            *y += dy;
            *opacity *= om;
        }
        DrawCmd::PushClip { path } => {
            if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                path.apply_affine(Affine::translate((f64::from(dx), f64::from(dy))));
            }
        }
        DrawCmd::PopClip => {}
        DrawCmd::PushTransform { affine } => {
            if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                let t = Affine::translate((f64::from(dx), f64::from(dy)));
                let tinv = Affine::translate((f64::from(-dx), f64::from(-dy)));
                *affine = (t * Affine::new(*affine) * tinv).as_coeffs();
            }
        }
        DrawCmd::PopTransform => {}
        DrawCmd::PushLayer {
            opacity, mask_path, ..
        } => {
            *opacity *= om;
            if let Some(mp) = mask_path
                && (dx.abs() > 1e-4 || dy.abs() > 1e-4)
            {
                mp.apply_affine(Affine::translate((f64::from(dx), f64::from(dy))));
            }
        }
        DrawCmd::PopLayer => {}
        DrawCmd::AdjustmentLayer {
            opacity, mask_path, ..
        } => {
            *opacity *= om;
            if let Some(mp) = mask_path
                && (dx.abs() > 1e-4 || dy.abs() > 1e-4)
            {
                mp.apply_affine(Affine::translate((f64::from(dx), f64::from(dy))));
            }
        }
        DrawCmd::BeginTrackMatte { .. }
        | DrawCmd::TrackMatteContent
        | DrawCmd::EndTrackMatte
        | DrawCmd::EndPerspective25D => {}
        DrawCmd::BeginPerspective25D { bounds, .. } => {
            bounds.0 += dx;
            bounds.1 += dy;
        }
    }
}

fn apply_fx_tracks_to_ops(
    ops: &mut [CinemaFxOp],
    target_prefix: &str,
    tracks: &[MotionTrack],
    local_sec: f64,
    seed: u64,
    audio_lipsync: f32,
    audio_bands: MultiBandEnvelope,
) {
    for track in tracks {
        if !matches!(
            track.property,
            MotionProperty::FxIntensity
                | MotionProperty::FxRadius
                | MotionProperty::FxAmount
                | MotionProperty::FxThreshold
                | MotionProperty::FxEvolution
                | MotionProperty::FxAngle
                | MotionProperty::FxStrength
        ) {
            continue;
        }
        let op_idx = if track.target_id == target_prefix {
            None
        } else if let Some(rest) = track
            .target_id
            .strip_prefix(target_prefix)
            .and_then(|s| s.strip_prefix(':'))
        {
            rest.parse::<usize>().ok()
        } else {
            continue;
        };
        let (_, _, val) =
            eval_motion_track_value(track, local_sec, 0, 1, seed, audio_lipsync, audio_bands);
        apply_fx_param_to_ops(ops, track.property, val, op_idx);
    }
}

fn apply_fx_param_to_ops(
    ops: &mut [CinemaFxOp],
    prop: MotionProperty,
    val: f32,
    op_index: Option<usize>,
) {
    for (idx, op) in ops.iter_mut().enumerate() {
        if op_index.is_some_and(|want| want != idx) {
            continue;
        }
        match op {
            CinemaFxOp::GlowHalation {
                threshold,
                radius,
                intensity,
                halation_strength,
                ..
            } => match prop {
                MotionProperty::FxIntensity => *intensity = val.max(0.0),
                MotionProperty::FxRadius => *radius = val.max(0.5),
                MotionProperty::FxThreshold => *threshold = val.max(0.0),
                MotionProperty::FxStrength => *halation_strength = val.max(0.0),
                _ => {}
            },
            CinemaFxOp::ChromaticAberration {
                amount_px,
                angle_deg,
                ..
            } => match prop {
                MotionProperty::FxAmount | MotionProperty::FxIntensity => *amount_px = val,
                MotionProperty::FxAngle => *angle_deg = val,
                _ => {}
            },
            CinemaFxOp::DigitalGlitch {
                amount,
                rgb_split_px,
                ..
            } => match prop {
                MotionProperty::FxAmount | MotionProperty::FxIntensity => {
                    *amount = val.clamp(0.0, 1.0)
                }
                MotionProperty::FxStrength => *rgb_split_px = val.max(0.0),
                _ => {}
            },
            CinemaFxOp::TurbulentDisplace {
                amount_px,
                scale,
                evolution,
                ..
            } => match prop {
                MotionProperty::FxAmount | MotionProperty::FxIntensity => *amount_px = val.max(0.0),
                MotionProperty::FxRadius => *scale = val.max(4.0),
                MotionProperty::FxEvolution => *evolution = val,
                _ => {}
            },
            CinemaFxOp::DirectionalBlur {
                length_px,
                angle_deg,
                ..
            } => match prop {
                MotionProperty::FxRadius | MotionProperty::FxAmount => *length_px = val.max(0.0),
                MotionProperty::FxAngle => *angle_deg = val,
                _ => {}
            },
            CinemaFxOp::RadialZoomBlur {
                strength, spin_deg, ..
            } => match prop {
                MotionProperty::FxStrength | MotionProperty::FxAmount | MotionProperty::FxIntensity => {
                    *strength = val.max(0.0)
                }
                MotionProperty::FxAngle => *spin_deg = val,
                _ => {}
            },
            CinemaFxOp::AutoColorMatch { strength, .. } => {
                if matches!(prop, MotionProperty::FxStrength | MotionProperty::FxIntensity) {
                    *strength = val.clamp(0.0, 1.0);
                }
            }
            CinemaFxOp::UltraKey {
                tolerance, despill, ..
            } => match prop {
                MotionProperty::FxThreshold => *tolerance = val.clamp(0.01, 0.95),
                MotionProperty::FxStrength => *despill = val.clamp(0.0, 1.0),
                _ => {}
            },
            CinemaFxOp::LogoCutout { tolerance, .. } => {
                if matches!(prop, MotionProperty::FxThreshold) {
                    *tolerance = val.clamp(0.005, 0.5);
                }
            }
            CinemaFxOp::Darkroom { photo_op: inner } => match inner.as_mut() {
                crate::photo_ops::PhotoOp::ColorGrade { strength, .. }
                | crate::photo_ops::PhotoOp::LutCube { strength, .. }
                | crate::photo_ops::PhotoOp::Duotone { strength, .. }
                | crate::photo_ops::PhotoOp::ProVignette { strength, .. }
                | crate::photo_ops::PhotoOp::Vignette { strength, .. } => {
                    if matches!(prop, MotionProperty::FxStrength | MotionProperty::FxIntensity) {
                        *strength = val;
                    }
                }
                crate::photo_ops::PhotoOp::Blur { radius } => {
                    if matches!(prop, MotionProperty::FxRadius | MotionProperty::FxAmount) {
                        *radius = val.max(0.0);
                    }
                }
                crate::photo_ops::PhotoOp::CrystalGrain { amount, .. }
                | crate::photo_ops::PhotoOp::Grain { amount, .. } => {
                    if matches!(prop, MotionProperty::FxAmount | MotionProperty::FxIntensity) {
                        *amount = val.max(0.0);
                    }
                }
                _ => {}
            },
            CinemaFxOp::HslSecondary {
                hue_shift_deg,
                sat_scale,
                luma_gain,
                temperature,
                ..
            } => match prop {
                MotionProperty::FxAngle => *hue_shift_deg = val,
                MotionProperty::FxStrength => *sat_scale = val.clamp(0.0, 3.0),
                MotionProperty::FxIntensity => *luma_gain = val.clamp(0.0, 3.0),
                MotionProperty::FxAmount => *temperature = val.clamp(-1.0, 1.0),
                _ => {}
            },
            CinemaFxOp::LightWrap {
                radius_px,
                intensity,
                ..
            } => match prop {
                MotionProperty::FxRadius => *radius_px = val.max(0.5),
                MotionProperty::FxIntensity | MotionProperty::FxStrength | MotionProperty::FxAmount => {
                    *intensity = val.max(0.0)
                }
                _ => {}
            },
            CinemaFxOp::Bt2390HdrToneMap {
                src_peak_nits,
                dst_peak_nits,
                ..
            } => match prop {
                MotionProperty::FxThreshold => *src_peak_nits = val.clamp(100.0, 10_000.0),
                MotionProperty::FxIntensity | MotionProperty::FxStrength => {
                    *dst_peak_nits = val.clamp(80.0, 1000.0)
                }
                _ => {}
            },
        }
    }
}

fn shift_paint(paint: &mut ResolvedPaint, dx: f32, dy: f32) {
    match paint {
        ResolvedPaint::Solid(_) | ResolvedPaint::Pattern { .. } => {}
        ResolvedPaint::LinearGradient { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *y0 += dy;
            *x1 += dx;
            *y1 += dy;
        }
        ResolvedPaint::RadialGradient { cx, cy, .. }
        | ResolvedPaint::ConicGradient { cx, cy, .. } => {
            *cx += dx;
            *cy += dy;
        }
    }
}

fn node_style_ref(node: &SceneNode) -> Option<&BoxStyle> {
    match node {
        SceneNode::Row { style, .. }
        | SceneNode::Column { style, .. }
        | SceneNode::Grid { style, .. }
        | SceneNode::Stack { style, .. }
        | SceneNode::Card { style, .. }
        | SceneNode::Text { style, .. }
        | SceneNode::Badge { style, .. }
        | SceneNode::StatTile { style, .. }
        | SceneNode::ProgressBar { style, .. }
        | SceneNode::CodeBlock { style, .. }
        | SceneNode::Terminal { style, .. }
        | SceneNode::Rect { style, .. }
        | SceneNode::Circle { style, .. }
        | SceneNode::Ellipse { style, .. }
        | SceneNode::Line { style, .. }
        | SceneNode::Path { style, .. }
        | SceneNode::PathBoolean { style, .. }
        | SceneNode::Repeater { style, .. }
        | SceneNode::TextOnPath { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::TransformGroup { style, .. }
        | SceneNode::SplitText { style, .. }
        | SceneNode::Viewport3D { style, .. }
        | SceneNode::Star { style, .. }
        | SceneNode::Polygon { style, .. }
        | SceneNode::Arc { style, .. }
        | SceneNode::Spiral { style, .. }
        | SceneNode::Arrow { style, .. }
        | SceneNode::VariableStroke { style, .. }
        | SceneNode::EnvelopeWarp { style, .. }
        | SceneNode::ShapeBlend { style, .. }
        | SceneNode::TextOutline { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. }
        | SceneNode::AdjustmentLayer { style, .. }
        | SceneNode::TrackMatteGroup { style, .. }
        | SceneNode::PerspectiveCard { style, .. } => Some(style),
        SceneNode::Spacer { .. } => None,
    }
}

fn populate_audio_visualizers(
    node: &mut SceneNode,
    audio: Option<&DecodedMonoAudio>,
    global_sec: f64,
    local_sec: f64,
    seed: u64,
) {
    match node {
        SceneNode::AudioVisualizer {
            style_kind,
            bars,
            values,
            ..
        } => {
            if values.is_empty() {
                let count = bars.unwrap_or(24).clamp(4, 64);
                *values = match (audio, style_kind) {
                    (Some(a), AudioVisualizerStyle::Waveform) => {
                        extract_frame_waveform(a, global_sec, count)
                    }
                    (Some(a), _) => extract_frame_spectrum(a, global_sec, count),
                    (None, _) => (0..count)
                        .map(|i| {
                            let n = noise_2d(seed ^ 0xF00D, global_sec * 2.8, (i as f64) * 0.35);
                            ((n * 0.5 + 0.5) as f32).clamp(0.12, 0.95)
                        })
                        .collect(),
                };
            }
        }
        SceneNode::Particles { time_sec, .. } => {
            if time_sec.is_none() {
                *time_sec = Some(global_sec as f32);
            }
        }
        SceneNode::SplitText { time_sec, .. }
        | SceneNode::Viewport3D { time_sec, .. }
        | SceneNode::Path { time_sec, .. }
        | SceneNode::AdjustmentLayer { time_sec, .. } => {
            if time_sec.is_none() {
                *time_sec = Some(local_sec as f32);
            }
        }
        SceneNode::Row { children, .. }
        | SceneNode::Column { children, .. }
        | SceneNode::Grid { children, .. }
        | SceneNode::Stack { children, .. }
        | SceneNode::Card { children, .. }
        | SceneNode::DeviceMockup { children, .. }
        | SceneNode::MaskedGroup { children, .. }
        | SceneNode::TransformGroup { children, .. }
        | SceneNode::PerspectiveCard { children, .. } => {
            for ch in children {
                populate_audio_visualizers(ch, audio, global_sec, local_sec, seed);
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            populate_audio_visualizers(matte, audio, global_sec, local_sec, seed);
            for ch in children {
                populate_audio_visualizers(ch, audio, global_sec, local_sec, seed);
            }
        }
        SceneNode::Repeater { child, .. } => {
            populate_audio_visualizers(child, audio, global_sec, local_sec, seed);
        }
        _ => {}
    }
}

fn node_style_mut(node: &mut SceneNode) -> Option<&mut BoxStyle> {
    match node {
        SceneNode::Row { style, .. }
        | SceneNode::Column { style, .. }
        | SceneNode::Grid { style, .. }
        | SceneNode::Stack { style, .. }
        | SceneNode::Card { style, .. }
        | SceneNode::Text { style, .. }
        | SceneNode::Badge { style, .. }
        | SceneNode::StatTile { style, .. }
        | SceneNode::ProgressBar { style, .. }
        | SceneNode::CodeBlock { style, .. }
        | SceneNode::Terminal { style, .. }
        | SceneNode::Rect { style, .. }
        | SceneNode::Circle { style, .. }
        | SceneNode::Ellipse { style, .. }
        | SceneNode::Line { style, .. }
        | SceneNode::Path { style, .. }
        | SceneNode::PathBoolean { style, .. }
        | SceneNode::Repeater { style, .. }
        | SceneNode::TextOnPath { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::TransformGroup { style, .. }
        | SceneNode::SplitText { style, .. }
        | SceneNode::Viewport3D { style, .. }
        | SceneNode::Star { style, .. }
        | SceneNode::Polygon { style, .. }
        | SceneNode::Arc { style, .. }
        | SceneNode::Spiral { style, .. }
        | SceneNode::Arrow { style, .. }
        | SceneNode::VariableStroke { style, .. }
        | SceneNode::EnvelopeWarp { style, .. }
        | SceneNode::ShapeBlend { style, .. }
        | SceneNode::TextOutline { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. }
        | SceneNode::AdjustmentLayer { style, .. }
        | SceneNode::TrackMatteGroup { style, .. }
        | SceneNode::PerspectiveCard { style, .. } => Some(style),
        SceneNode::Spacer { .. } => None,
    }
}

fn default_track_dur() -> f32 {
    0.6
}

fn default_one() -> f32 {
    1.0
}
