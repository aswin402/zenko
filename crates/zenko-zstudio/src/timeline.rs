//! Declarative Multi-Scene Motion Timeline, Transitions, Entrance Choreography, Captions,
//! and Bounded Multi-Core Parallel Frame Rasterization (`std::thread::scope`).

use crate::constants::{
    DEFAULT_ANIM_FPS, DEFAULT_SCENE_DURATION_SEC, DEFAULT_TRANSITION_SEC, MAX_ANIM_DIM,
    MAX_ANIM_FPS, MAX_ANIM_FRAMES, MAX_MOTION_SCENES, MAX_MOTION_TRACKS_PER_SCENE,
};
use crate::diagram::{DiagramSpec, compile_diagram_to_scene};
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene, resolve_scene};
use crate::motion::{EasingKind, FrameClock, interpolate_clamped};
use crate::render_raster::StudioRasterSession;
use crate::scene::{
    BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, PaintSpec, ResolvedPaint, SceneNode,
    StudioCanvasSpec, TextAlign,
};
use crate::templates::compile_studio_template;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use vello_cpu::Pixmap;
use vello_cpu::kurbo::Affine;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionProperty {
    Opacity,
    TranslateX,
    TranslateY,
    RotationDeg,
    TrimEnd,
    Progress,
    Typewriter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionTrack {
    /// Target `BoxStyle::id` or `"*"` for all top-level children/layers.
    pub target_id: String,
    pub property: MotionProperty,
    pub from: f32,
    pub to: f32,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default = "default_track_dur")]
    pub duration_sec: f32,
    #[serde(default)]
    pub easing: EasingKind,
    #[serde(default)]
    pub stagger_sec: f32,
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
    pub base_canvas: StudioCanvasSpec,
}

impl StudioMotionSpec {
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
            scenes: compiled_scenes,
        })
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
    Ok(canvas)
}

impl CompiledMotionTimeline {
    /// Pure deterministic frame evaluation at exact integer `frame_index`.
    pub fn evaluate_frame(&self, frame_index: u32) -> ZStudioResult<ResolvedScene> {
        let f = frame_index.min(self.clock.total_frames.saturating_sub(1));
        let active_idx = self
            .scenes
            .iter()
            .position(|s| f >= s.start_frame && f < s.end_frame)
            .unwrap_or(self.scenes.len().saturating_sub(1));

        let active = &self.scenes[active_idx];
        let local_frame = f.saturating_sub(active.start_frame);
        let local_sec = self.clock.time_sec(local_frame);

        let mut cur_scene = evaluate_single_scene(active, local_sec, self.width, self.height)?;

        // Blend incoming transition over outgoing scene's final frame when inside transition window.
        if active_idx > 0
            && active.transition_frames > 0
            && local_frame < active.transition_frames
        {
            let prev = &self.scenes[active_idx - 1];
            let prev_end_sec = prev.duration_sec;
            let prev_scene = evaluate_single_scene(prev, prev_end_sec, self.width, self.height)?;
            let progress = f64::from(local_frame) / f64::from(active.transition_frames.max(1));
            let eased = EasingKind::EaseInOut.eval(progress, 0.4) as f32;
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

    /// Parallel multi-core frame rasterization (capped at 4 workers, each reusing a single
    /// `StudioRasterSession` buffer) returning ordered premultiplied `Pixmap`s.
    pub fn render_all_pixmaps(&self) -> ZStudioResult<Vec<Pixmap>> {
        let total = self.clock.total_frames as usize;
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 4)
            .min(total.max(1));

        if workers <= 1 || total <= 4 {
            let mut session = StudioRasterSession::new(self.width, self.height)?;
            let mut out = Vec::with_capacity(total);
            for frame_idx in 0..self.clock.total_frames {
                let scene = self.evaluate_frame(frame_idx)?;
                out.push(session.render_pixmap(&scene)?);
            }
            return Ok(out);
        }

        let chunk_size = total.div_ceil(workers);
        let mut results: Vec<ZStudioResult<Vec<Pixmap>>> = Vec::with_capacity(workers);

        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for w_idx in 0..workers {
                let start = w_idx * chunk_size;
                let end = ((w_idx + 1) * chunk_size).min(total);
                if start >= end {
                    continue;
                }
                handles.push(scope.spawn(move || -> ZStudioResult<Vec<Pixmap>> {
                    let mut session = StudioRasterSession::new(self.width, self.height)?;
                    let mut slice = Vec::with_capacity(end - start);
                    for frame_idx in start..end {
                        let scene = self.evaluate_frame(frame_idx as u32)?;
                        slice.push(session.render_pixmap(&scene)?);
                    }
                    Ok(slice)
                }));
            }
            for h in handles {
                match h.join() {
                    Ok(res) => results.push(res),
                    Err(_) => results.push(Err(ZStudioError::render(
                        "parallel motion frame worker panicked",
                    ))),
                }
            }
        });

        let mut all = Vec::with_capacity(total);
        for chunk_res in results {
            all.extend(chunk_res?);
        }
        Ok(all)
    }
}

fn evaluate_single_scene(
    entry: &CompiledSceneEntry,
    local_sec: f64,
    width: u32,
    height: u32,
) -> ZStudioResult<ResolvedScene> {
    let mut canvas = entry.base_canvas.clone();

    // 1. Apply explicit motion tracks onto SceneNode trees
    if !entry.tracks.is_empty() {
        if let Some(root) = canvas.root.as_mut() {
            apply_tracks_to_node(root, &entry.tracks, local_sec, 0);
        }
        for (idx, layer) in canvas.layers.iter_mut().enumerate() {
            apply_tracks_to_node(layer, &entry.tracks, local_sec, idx);
        }
    }

    // 2. Apply timed lower-third caption overlay if active at `local_sec`
    if let Some(cue) = entry
        .captions
        .iter()
        .find(|c| local_sec >= f64::from(c.start_sec) && local_sec <= f64::from(c.end_sec))
    {
        let cap_fade = interpolate_clamped(
            local_sec,
            f64::from(cue.start_sec),
            0.18,
            0.0,
            1.0,
            EasingKind::EaseOut,
        );
        let cap_w = (width as f32 * 0.78).min(960.0);
        let cap_h = 54.0;
        let cap_x = (width as f32 - cap_w) * 0.5;
        let cap_y = height as f32 - cap_h - 34.0;
        canvas.layers.push(SceneNode::Row {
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
                style: BoxStyle::default(),
            }],
        });
    }

    let mut resolved = resolve_scene(&canvas)?;

    // 3. Apply scene-level entrance choreography directly on resolved foreground DrawCmds
    // (skipping index 0 background rect so the canvas never flashes transparent!)
    apply_entrance_to_commands(&mut resolved.commands, entry.entrance, local_sec, height as f32);
    Ok(resolved)
}

fn apply_tracks_to_node(
    node: &mut SceneNode,
    tracks: &[MotionTrack],
    local_sec: f64,
    sibling_idx: usize,
) {
    let node_id = node_style_ref(node).and_then(|s| s.id.as_deref()).map(ToOwned::to_owned);

    for track in tracks {
        let matches = track.target_id == "*"
            || node_id.as_deref().is_some_and(|id| id == track.target_id);
        if !matches {
            continue;
        }
        let start = f64::from(track.start_sec) + f64::from(track.stagger_sec) * (sibling_idx as f64);
        let val = interpolate_clamped(
            local_sec,
            start,
            f64::from(track.duration_sec),
            track.from,
            track.to,
            track.easing,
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
            MotionProperty::TrimEnd => {
                if let SceneNode::Path { trim_end, .. } = node {
                    *trim_end = Some(val.clamp(0.0, 1.0));
                }
            }
            MotionProperty::Progress => {
                if let SceneNode::ProgressBar { progress, .. } = node {
                    *progress = val.clamp(0.0, 1.0);
                }
            }
            MotionProperty::Typewriter => {
                if let SceneNode::Text { text, .. } = node {
                    let chars: Vec<char> = text.chars().collect();
                    let keep = ((chars.len() as f32) * val.clamp(0.0, 1.0)).round() as usize;
                    *text = chars.into_iter().take(keep).collect();
                }
            }
        }
    }

    match node {
        SceneNode::Row { children, .. }
        | SceneNode::Column { children, .. }
        | SceneNode::Grid { children, .. }
        | SceneNode::Stack { children, .. }
        | SceneNode::Card { children, .. } => {
            for (ci, ch) in children.iter_mut().enumerate() {
                apply_tracks_to_node(ch, tracks, local_sec, ci);
            }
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
        DrawCmd::TextLine {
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
    }
}

fn shift_paint(paint: &mut ResolvedPaint, dx: f32, dy: f32) {
    match paint {
        ResolvedPaint::Solid(_) => {}
        ResolvedPaint::LinearGradient { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *y0 += dy;
            *x1 += dx;
            *y1 += dy;
        }
        ResolvedPaint::RadialGradient { cx, cy, .. } => {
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
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. } => Some(style),
        SceneNode::Spacer { .. } => None,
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
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. } => Some(style),
        SceneNode::Spacer { .. } => None,
    }
}

fn default_track_dur() -> f32 {
    0.6
}
