//! Patchable `.zstudio.json` Project Command Bus (Wave 4 — inspired by `storytold/*craft`
//! iterative project workflows, zero regex, zero external crates).
//!
//! Enables surgical, undoable edits on persisted `StudioCanvasSpec` or `StudioMotionSpec`
//! projects (`hub:zstudio/projects/<slug>.zstudio.json`) without regenerating full scene trees.

use crate::error::{ZStudioError, ZStudioResult};
use crate::nle::NleEditSpec;
use crate::nle_ops::{NleEditOp, apply_nle_edit_ops};
use crate::photo_ops::PhotoOp;
use crate::scene::{BackgroundSpec, BoxStyle, PaintSpec, SceneNode, StudioCanvasSpec};
use crate::timeline::{
    CaptionCue, EntrancePreset, MotionSceneSpec, MotionTrack, SceneTransitionKind, StudioMotionSpec,
};
use crate::vfx::{MaskRevealKind, ParticlePreset, ParticleShape};
use serde::{Deserialize, Serialize};

pub const PROJECT_SCHEMA_VERSION: u32 = 1;
pub const MAX_PROJECT_HISTORY: usize = 16;

/// Non-destructive photo darkroom project specification persisted inside `.zstudio.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StudioPhotoSpec {
    pub source_path: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub bit_depth_16: bool,
    #[serde(default)]
    pub ops: Vec<PhotoOp>,
    /// Optional multi-layer non-destructive photo document graph (Layers/Groups/Masks/Styles/Blend-If).
    #[serde(default)]
    pub document: Option<crate::photo_algo::PhotoDocumentSpec>,
}

/// Per-submesh PBR material override saved inside a 3D Material Studio `.zstudio.json` project.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubMeshMaterialOverrideSpec {
    pub name: String,
    #[serde(default)]
    pub color: Option<[f32; 3]>,
    #[serde(default)]
    pub roughness: Option<f32>,
    #[serde(default)]
    pub metallic: Option<f32>,
    #[serde(default)]
    pub clearcoat: Option<f32>,
    #[serde(default)]
    pub emissive: Option<[f32; 3]>,
}

fn default_material_seed() -> u32 {
    42
}

fn default_material_one() -> f32 {
    1.0
}

/// Procedural PBR / Photo-to-PBR 3D material studio project specification persisted in `.zstudio.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StudioMaterialSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub photo_path: Option<String>,
    #[serde(default)]
    pub primitive: Option<String>,
    #[serde(default = "default_material_seed")]
    pub seed: u32,
    #[serde(default = "default_material_one")]
    pub uv_scale: f32,
    #[serde(default = "default_material_one")]
    pub normal_scale: f32,
    #[serde(default = "default_material_one")]
    pub roughness_scale: f32,
    #[serde(default = "default_material_one")]
    pub metallic_scale: f32,
    #[serde(default)]
    pub pack_preset: Option<String>,
    #[serde(default)]
    pub bit_depth_16: bool,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub submesh_overrides: Vec<SubMeshMaterialOverrideSpec>,
}

/// Persistent `.zstudio.json` project payload (Canvas, Motion, Photo darkroom, Multitrack NLE, or 3D Material).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "spec", rename_all = "snake_case")]
pub enum StudioProjectPayload {
    Canvas(StudioCanvasSpec),
    Motion(StudioMotionSpec),
    Photo(StudioPhotoSpec),
    Nle(NleEditSpec),
    Material(StudioMaterialSpec),
}

/// Top-level serialized `.zstudio.json` project file with bounded undo/redo snapshots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioProjectFile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub revision: u64,
    pub project: StudioProjectPayload,
    #[serde(default)]
    pub undo_stack: Vec<StudioProjectPayload>,
    #[serde(default)]
    pub redo_stack: Vec<StudioProjectPayload>,
}

fn default_schema_version() -> u32 {
    PROJECT_SCHEMA_VERSION
}

impl StudioProjectFile {
    pub fn new_canvas(name: impl Into<String>, spec: StudioCanvasSpec) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            name: name.into(),
            revision: 1,
            project: StudioProjectPayload::Canvas(spec),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn new_motion(name: impl Into<String>, spec: StudioMotionSpec) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            name: name.into(),
            revision: 1,
            project: StudioProjectPayload::Motion(spec),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn new_photo(name: impl Into<String>, spec: StudioPhotoSpec) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            name: name.into(),
            revision: 1,
            project: StudioProjectPayload::Photo(spec),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn new_nle(name: impl Into<String>, spec: NleEditSpec) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            name: name.into(),
            revision: 1,
            project: StudioProjectPayload::Nle(spec),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn new_material(name: impl Into<String>, spec: StudioMaterialSpec) -> Self {
        Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            name: name.into(),
            revision: 1,
            project: StudioProjectPayload::Material(spec),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// Snapshots current state onto `undo_stack` (bounded to `MAX_PROJECT_HISTORY`) and clears `redo_stack`.
    fn push_undo_snapshot(&mut self) {
        self.undo_stack.push(self.project.clone());
        if self.undo_stack.len() > MAX_PROJECT_HISTORY {
            let excess = self.undo_stack.len() - MAX_PROJECT_HISTORY;
            self.undo_stack.drain(0..excess);
        }
        self.redo_stack.clear();
    }

    /// Reverts the last committed patch batch (`steps` defaults to 1).
    pub fn undo(&mut self, steps: usize) -> ZStudioResult<usize> {
        let count = steps.max(1);
        let mut applied = 0usize;
        for _ in 0..count {
            let Some(prev) = self.undo_stack.pop() else {
                break;
            };
            self.redo_stack.push(self.project.clone());
            self.project = prev;
            self.revision = self.revision.saturating_add(1);
            applied += 1;
        }
        if applied == 0 {
            return Err(ZStudioError::invalid_arg(
                "nothing to undo in this project",
                "Apply at least one patch before calling `undo`.",
            ));
        }
        Ok(applied)
    }

    /// Re-applies previously undone patch batches (`steps` defaults to 1).
    pub fn redo(&mut self, steps: usize) -> ZStudioResult<usize> {
        let count = steps.max(1);
        let mut applied = 0usize;
        for _ in 0..count {
            let Some(next) = self.redo_stack.pop() else {
                break;
            };
            self.undo_stack.push(self.project.clone());
            self.project = next;
            self.revision = self.revision.saturating_add(1);
            applied += 1;
        }
        if applied == 0 {
            return Err(ZStudioError::invalid_arg(
                "nothing to redo in this project",
                "Call `undo` before calling `redo`.",
            ));
        }
        Ok(applied)
    }
}

/// Partial field patch applied surgically onto any `SceneNode` matched by `BoxStyle::id`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodePatchFields {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub fill: Option<PaintSpec>,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<f32>,
    #[serde(default)]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub radius: Option<f32>,
    #[serde(default)]
    pub rotation_deg: Option<f32>,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub d: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub speed: Option<f32>,
    #[serde(default)]
    pub preset: Option<ParticlePreset>,
    #[serde(default)]
    pub shape: Option<ParticleShape>,
    #[serde(default)]
    pub glyph: Option<String>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub reveal: Option<MaskRevealKind>,
    #[serde(default)]
    pub mask_path: Option<String>,
}

/// Typed declarative patch operation executed atomically by `apply_project_patches`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ProjectPatchOp {
    SetTheme {
        theme: String,
    },
    SetTitle {
        title: String,
    },
    SetDimensions {
        #[serde(default)]
        preset: Option<String>,
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
    },
    SetFps {
        fps: u16,
    },
    SetBackground {
        background: BackgroundSpec,
        #[serde(default)]
        scene_idx: Option<usize>,
    },
    /// Surgically updates fields on every `SceneNode` matching `target_id` across the project (or `scene_idx`).
    SetNode {
        #[serde(alias = "target", alias = "id")]
        target_id: String,
        #[serde(default)]
        scene_idx: Option<usize>,
        #[serde(flatten)]
        fields: NodePatchFields,
    },
    /// Replaces a `SceneNode` matching `target_id` with a full new `SceneNode`.
    ReplaceNode {
        #[serde(alias = "target", alias = "id")]
        target_id: String,
        #[serde(default)]
        scene_idx: Option<usize>,
        node: SceneNode,
    },
    /// Appends a new overlay layer to canvas `layers` or a motion scene's `layers`.
    AddLayer {
        #[serde(default)]
        scene_idx: Option<usize>,
        node: SceneNode,
    },
    /// Recursively removes any node whose `BoxStyle::id == target_id`.
    RemoveNode {
        #[serde(alias = "target", alias = "id")]
        target_id: String,
        #[serde(default)]
        scene_idx: Option<usize>,
    },
    /// Appends or inserts a motion scene into a `Motion` project.
    AddScene {
        #[serde(default)]
        index: Option<usize>,
        scene: MotionSceneSpec,
    },
    /// Removes a scene by index from a `Motion` project (cannot remove the last remaining scene).
    RemoveScene {
        scene_idx: usize,
    },
    /// Updates timing, entrance, or transition properties on a specific motion scene.
    UpdateScene {
        scene_idx: usize,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        entrance: Option<EntrancePreset>,
        #[serde(default)]
        transition_in: Option<SceneTransitionKind>,
        #[serde(default)]
        transition_sec: Option<f32>,
    },
    /// Reorders motion scenes according to a permutation of indices `order` (e.g. `[1, 0, 2]`).
    ReorderScenes {
        order: Vec<usize>,
    },
    /// Appends a `MotionTrack` onto `scene_idx` (default scene `0`).
    AddTrack {
        #[serde(default)]
        scene_idx: usize,
        track: MotionTrack,
    },
    /// Replaces a `MotionTrack` at `track_idx` on `scene_idx` (keyframe/easing/property authoring).
    ReplaceTrack {
        #[serde(default)]
        scene_idx: usize,
        track_idx: usize,
        track: MotionTrack,
    },
    /// Removes a single `MotionTrack` by index `track_idx` on `scene_idx`.
    RemoveTrackAt {
        #[serde(default)]
        scene_idx: usize,
        track_idx: usize,
    },
    /// Removes tracks matching `target_id` (or `"*"` for all tracks) on `scene_idx`.
    RemoveTracks {
        #[serde(default)]
        scene_idx: usize,
        #[serde(alias = "target", alias = "id")]
        target_id: String,
    },
    /// Appends a timed caption cue onto `scene_idx`.
    AddCaption {
        #[serde(default)]
        scene_idx: usize,
        cue: CaptionCue,
    },
    /// Clears all captions on `scene_idx` (or all scenes when `scene_idx` is omitted).
    ClearCaptions {
        #[serde(default)]
        scene_idx: Option<usize>,
    },
    /// Appends or inserts a non-destructive `PhotoOp` into a `Photo` darkroom project.
    AddPhotoOp {
        #[serde(default)]
        index: Option<usize>,
        photo_op: PhotoOp,
    },
    /// Replaces a `PhotoOp` at `index` inside a `Photo` darkroom project.
    ReplacePhotoOp {
        index: usize,
        photo_op: PhotoOp,
    },
    /// Removes a `PhotoOp` at `index` from a `Photo` darkroom project.
    RemovePhotoOp {
        index: usize,
    },
    /// Clears all `PhotoOp`s in a `Photo` darkroom project (resets to raw source image).
    ClearPhotoOps,
    /// Updates the source image path (and optional 16-bit PNG output toggle) on a `Photo` project.
    SetPhotoSource {
        source_path: String,
        #[serde(default)]
        bit_depth_16: Option<bool>,
    },
    /// Applies a non-destructive FilmCraft NLE edit operation (`razor_split`, `ripple_delete`,
    /// `lift_delete`, `trim_in`, `trim_out`, `roll_edit`, `slip_edit`, `slide_edit`, `speed_ramp`,
    /// `set_transition`, `insert_clip`, `reorder_clips`, `set_grade`, `add_caption`, `clear_captions`)
    /// onto a persisted `Nle` project.
    NleEdit {
        edit: NleEditOp,
    },
    /// Replaces the `StudioMaterialSpec` on a `Material` project cleanly with undo history.
    SetMaterialSpec {
        spec: StudioMaterialSpec,
    },
}

/// Summary receipt returned after executing a batch of patches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectPatchReceipt {
    pub name: String,
    pub kind: String,
    pub revision: u64,
    pub ops_applied: usize,
    pub nodes_modified: usize,
    pub undo_depth: usize,
    pub redo_depth: usize,
}

/// Compact structural inspection view of a `.zstudio.json` project (so agents never dump full JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInspectSummary {
    pub name: String,
    pub kind: String,
    pub revision: u64,
    pub theme: Option<String>,
    pub title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u16>,
    pub scene_count: usize,
    pub node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_op_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    pub undo_depth: usize,
    pub redo_depth: usize,
}

/// Atomically validates and applies `ops` to `file`, recording a single undo checkpoint on success.
pub fn apply_project_patches(
    file: &mut StudioProjectFile,
    ops: &[ProjectPatchOp],
) -> ZStudioResult<ProjectPatchReceipt> {
    if ops.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "`patches` array must contain at least one patch operation",
            "Pass ops such as `set_theme`, `set_title`, `set_node`, `add_layer`, `remove_node`, `add_scene`, `update_scene`, or `add_track`.",
        ));
    }

    // Apply on a working clone first for transactional all-or-nothing safety!
    let mut working = file.project.clone();
    let mut nodes_modified = 0usize;

    for (idx, op) in ops.iter().enumerate() {
        let touched = apply_single_patch(&mut working, op, idx)?;
        nodes_modified += touched;
    }

    file.push_undo_snapshot();
    file.project = working;
    file.revision = file.revision.saturating_add(1);

    Ok(ProjectPatchReceipt {
        name: file.name.clone(),
        kind: project_kind_label(&file.project).to_string(),
        revision: file.revision,
        ops_applied: ops.len(),
        nodes_modified,
        undo_depth: file.undo_stack.len(),
        redo_depth: file.redo_stack.len(),
    })
}

/// Returns a compact structural inventory of `file` (all named `BoxStyle::id`s, scenes, dimensions, undo depth).
pub fn inspect_project(file: &StudioProjectFile) -> ProjectInspectSummary {
    let mut node_ids = Vec::new();
    match &file.project {
        StudioProjectPayload::Canvas(c) => {
            if let Some(root) = &c.root {
                collect_node_ids(root, &mut node_ids);
            }
            for layer in &c.layers {
                collect_node_ids(layer, &mut node_ids);
            }
            ProjectInspectSummary {
                name: file.name.clone(),
                kind: "canvas".into(),
                revision: file.revision,
                theme: c.theme.clone(),
                title: c.title.clone(),
                width: c.width,
                height: c.height,
                fps: None,
                scene_count: 1,
                node_ids,
                photo_op_count: None,
                source_path: None,
                undo_depth: file.undo_stack.len(),
                redo_depth: file.redo_stack.len(),
            }
        }
        StudioProjectPayload::Motion(m) => {
            for sc in &m.scenes {
                if let Some(root) = &sc.root {
                    collect_node_ids(root, &mut node_ids);
                }
                for layer in &sc.layers {
                    collect_node_ids(layer, &mut node_ids);
                }
            }
            ProjectInspectSummary {
                name: file.name.clone(),
                kind: "motion".into(),
                revision: file.revision,
                theme: m.theme.clone(),
                title: m.title.clone(),
                width: m.width,
                height: m.height,
                fps: m.fps,
                scene_count: m.scenes.len(),
                node_ids,
                photo_op_count: None,
                source_path: None,
                undo_depth: file.undo_stack.len(),
                redo_depth: file.redo_stack.len(),
            }
        }
        StudioProjectPayload::Photo(p) => ProjectInspectSummary {
            name: file.name.clone(),
            kind: "photo".into(),
            revision: file.revision,
            theme: p.theme.clone(),
            title: p.title.clone(),
            width: None,
            height: None,
            fps: None,
            scene_count: 1,
            node_ids,
            photo_op_count: Some(p.ops.len()),
            source_path: Some(p.source_path.clone()),
            undo_depth: file.undo_stack.len(),
            redo_depth: file.redo_stack.len(),
        },
        StudioProjectPayload::Nle(nle) => {
            for (i, c) in nle.clips.iter().enumerate() {
                node_ids.push(
                    c.label
                        .clone()
                        .unwrap_or_else(|| format!("V1:clip_{i}")),
                );
            }
            for tr in &nle.tracks {
                for (i, c) in tr.clips.iter().enumerate() {
                    node_ids.push(
                        c.label
                            .clone()
                            .unwrap_or_else(|| format!("{}:clip_{i}", tr.id)),
                    );
                }
            }
            ProjectInspectSummary {
                name: file.name.clone(),
                kind: "nle".into(),
                revision: file.revision,
                theme: nle.theme.clone(),
                title: nle.title.clone(),
                width: nle.width,
                height: nle.height,
                fps: nle.fps,
                scene_count: nle.clips.len()
                    + nle.tracks.iter().map(|t| t.clips.len()).sum::<usize>(),
                node_ids,
                photo_op_count: None,
                source_path: None,
                undo_depth: file.undo_stack.len(),
                redo_depth: file.redo_stack.len(),
            }
        }
        StudioProjectPayload::Material(mat) => {
            for ov in &mat.submesh_overrides {
                node_ids.push(ov.name.clone());
            }
            ProjectInspectSummary {
                name: file.name.clone(),
                kind: "material".into(),
                revision: file.revision,
                theme: mat.theme.clone(),
                title: mat.title.clone(),
                width: mat.size,
                height: mat.size,
                fps: None,
                scene_count: 1,
                node_ids,
                photo_op_count: None,
                source_path: mat.photo_path.clone(),
                undo_depth: file.undo_stack.len(),
                redo_depth: file.redo_stack.len(),
            }
        }
    }
}

fn project_kind_label(payload: &StudioProjectPayload) -> &'static str {
    match payload {
        StudioProjectPayload::Canvas(_) => "canvas",
        StudioProjectPayload::Motion(_) => "motion",
        StudioProjectPayload::Photo(_) => "photo",
        StudioProjectPayload::Nle(_) => "nle",
        StudioProjectPayload::Material(_) => "material",
    }
}

fn apply_single_patch(
    payload: &mut StudioProjectPayload,
    op: &ProjectPatchOp,
    op_idx: usize,
) -> ZStudioResult<usize> {
    match op {
        ProjectPatchOp::SetTheme { theme } => {
            match payload {
                StudioProjectPayload::Canvas(c) => c.theme = Some(theme.clone()),
                StudioProjectPayload::Motion(m) => m.theme = Some(theme.clone()),
                StudioProjectPayload::Photo(p) => p.theme = Some(theme.clone()),
                StudioProjectPayload::Nle(n) => n.theme = Some(theme.clone()),
                StudioProjectPayload::Material(mat) => mat.theme = Some(theme.clone()),
            }
            Ok(0)
        }
        ProjectPatchOp::SetTitle { title } => {
            match payload {
                StudioProjectPayload::Canvas(c) => c.title = Some(title.clone()),
                StudioProjectPayload::Motion(m) => m.title = Some(title.clone()),
                StudioProjectPayload::Photo(p) => p.title = Some(title.clone()),
                StudioProjectPayload::Nle(n) => n.title = Some(title.clone()),
                StudioProjectPayload::Material(mat) => mat.title = Some(title.clone()),
            }
            Ok(0)
        }
        ProjectPatchOp::SetDimensions {
            preset,
            width,
            height,
        } => {
            match payload {
                StudioProjectPayload::Canvas(c) => {
                    if preset.is_some() {
                        c.preset = preset.clone();
                    }
                    if width.is_some() {
                        c.width = *width;
                    }
                    if height.is_some() {
                        c.height = *height;
                    }
                }
                StudioProjectPayload::Motion(m) => {
                    if preset.is_some() {
                        m.preset = preset.clone();
                    }
                    if width.is_some() {
                        m.width = *width;
                    }
                    if height.is_some() {
                        m.height = *height;
                    }
                }
                StudioProjectPayload::Nle(n) => {
                    if preset.is_some() {
                        n.preset = preset.clone();
                    }
                    if width.is_some() {
                        n.width = *width;
                    }
                    if height.is_some() {
                        n.height = *height;
                    }
                }
                StudioProjectPayload::Photo(_) | StudioProjectPayload::Material(_) => {
                    return Err(ZStudioError::invalid_arg(
                        format!(
                            "patches[{op_idx}] (`set_dimensions`) only applies to `canvas`/`motion`/`nle` projects"
                        ),
                        "Add a `resize_lanczos` or `crop` op via `add_photo_op` for `photo` projects.",
                    ));
                }
            }
            Ok(0)
        }
        ProjectPatchOp::SetFps { fps } => match payload {
            StudioProjectPayload::Motion(m) => {
                m.fps = Some((*fps).clamp(1, 60));
                Ok(0)
            }
            StudioProjectPayload::Nle(n) => {
                n.fps = Some((*fps).clamp(1, 60));
                Ok(0)
            }
            StudioProjectPayload::Canvas(_)
            | StudioProjectPayload::Photo(_)
            | StudioProjectPayload::Material(_) => {
                Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`set_fps`) only applies to `motion`/`nle` projects"),
                    "Create a `motion` or `nle` project, or remove `set_fps`.",
                ))
            }
        },
        ProjectPatchOp::SetBackground {
            background,
            scene_idx,
        } => {
            match payload {
                StudioProjectPayload::Canvas(c) => c.background = Some(background.clone()),
                StudioProjectPayload::Motion(m) => {
                    if let Some(si) = scene_idx {
                        let sc = scene_mut(&mut m.scenes, *si, op_idx)?;
                        sc.background = Some(background.clone());
                    } else {
                        m.background = Some(background.clone());
                    }
                }
                StudioProjectPayload::Photo(_)
                | StudioProjectPayload::Nle(_)
                | StudioProjectPayload::Material(_) => {
                    return Err(ZStudioError::invalid_arg(
                        format!(
                            "patches[{op_idx}] (`set_background`) only applies to `canvas`/`motion` projects"
                        ),
                        "Use `add_photo_op` for `photo` or `nle_edit` for `nle` projects.",
                    ));
                }
            }
            Ok(0)
        }
        ProjectPatchOp::SetNode {
            target_id,
            scene_idx,
            fields,
        } => {
            let mut hits = 0usize;
            for_each_target_tree_mut(payload, *scene_idx, op_idx, |root, layers| {
                if let Some(r) = root {
                    hits += patch_node_recursive(r, target_id, fields);
                }
                for layer in layers.iter_mut() {
                    hits += patch_node_recursive(layer, target_id, fields);
                }
            })?;
            if hits == 0 {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`set_node`) found no node with id `{target_id}`"),
                    "Run `patch_project` with `op: \"inspect\"` to list all available `node_ids`.",
                ));
            }
            Ok(hits)
        }
        ProjectPatchOp::ReplaceNode {
            target_id,
            scene_idx,
            node,
        } => {
            let mut hits = 0usize;
            for_each_target_tree_mut(payload, *scene_idx, op_idx, |root, layers| {
                if let Some(r) = root {
                    hits += replace_node_recursive(r, target_id, node);
                }
                for layer in layers.iter_mut() {
                    hits += replace_node_recursive(layer, target_id, node);
                }
            })?;
            if hits == 0 {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`replace_node`) found no node with id `{target_id}`"),
                    "Run `patch_project` with `op: \"inspect\"` to list all available `node_ids`.",
                ));
            }
            Ok(hits)
        }
        ProjectPatchOp::AddLayer { scene_idx, node } => match payload {
            StudioProjectPayload::Canvas(c) => {
                c.layers.push(node.clone());
                Ok(1)
            }
            StudioProjectPayload::Motion(m) => {
                let si = scene_idx.unwrap_or(0);
                let sc = scene_mut(&mut m.scenes, si, op_idx)?;
                sc.layers.push(node.clone());
                Ok(1)
            }
            StudioProjectPayload::Photo(_)
            | StudioProjectPayload::Nle(_)
            | StudioProjectPayload::Material(_) => {
                Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`add_layer`) only applies to `canvas`/`motion` projects"
                    ),
                    "Use `add_photo_op` for `photo` or `nle_edit` for `nle` projects.",
                ))
            }
        },
        ProjectPatchOp::RemoveNode {
            target_id,
            scene_idx,
        } => {
            let mut removed = 0usize;
            for_each_target_tree_mut(payload, *scene_idx, op_idx, |root, layers| {
                if let Some(r) = root {
                    if node_id_eq(r, target_id) {
                        *root = None;
                        removed += 1;
                    } else {
                        removed += remove_node_recursive(r, target_id);
                    }
                }
                let before = layers.len();
                layers.retain(|l| !node_id_eq(l, target_id));
                removed += before.saturating_sub(layers.len());
                for layer in layers.iter_mut() {
                    removed += remove_node_recursive(layer, target_id);
                }
            })?;
            Ok(removed)
        }
        ProjectPatchOp::AddScene { index, scene } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`add_scene`) only applies to `motion` projects"),
                    "Create a `motion` project to manage multiple scenes.",
                ));
            };
            let pos = index.unwrap_or(m.scenes.len()).min(m.scenes.len());
            m.scenes.insert(pos, scene.clone());
            Ok(1)
        }
        ProjectPatchOp::RemoveScene { scene_idx } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`remove_scene`) only applies to `motion` projects"),
                    "Create a `motion` project to manage multiple scenes.",
                ));
            };
            if m.scenes.len() <= 1 {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] cannot remove the last remaining scene"),
                    "A motion project must keep at least 1 scene.",
                ));
            }
            if *scene_idx >= m.scenes.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] scene_idx {scene_idx} out of range"),
                    format!("Valid scene indices: 0..{}", m.scenes.len()),
                ));
            }
            m.scenes.remove(*scene_idx);
            Ok(1)
        }
        ProjectPatchOp::UpdateScene {
            scene_idx,
            duration_sec,
            entrance,
            transition_in,
            transition_sec,
        } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`update_scene`) only applies to `motion` projects"),
                    "Create a `motion` project to update scene timing or transitions.",
                ));
            };
            let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
            if let Some(d) = duration_sec {
                sc.duration_sec = Some(d.clamp(0.25, 30.0));
            }
            if let Some(e) = entrance {
                sc.entrance = *e;
            }
            if let Some(t) = transition_in {
                sc.transition_in = *t;
            }
            if let Some(ts) = transition_sec {
                sc.transition_sec = Some(ts.clamp(0.0, 2.0));
            }
            Ok(1)
        }
        ProjectPatchOp::ReorderScenes { order } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`reorder_scenes`) only applies to `motion` projects"),
                    "Create a `motion` project to reorder scenes.",
                ));
            };
            if order.len() != m.scenes.len() {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] `order` length {} does not match scene count {}",
                        order.len(),
                        m.scenes.len()
                    ),
                    "Provide a full permutation of 0..scene_count.",
                ));
            }
            let mut seen = vec![false; m.scenes.len()];
            for &i in order {
                if i >= m.scenes.len() || seen[i] {
                    return Err(ZStudioError::invalid_arg(
                        format!("patches[{op_idx}] invalid permutation index {i}"),
                        "Provide each index in 0..scene_count exactly once.",
                    ));
                }
                seen[i] = true;
            }
            let reordered: Vec<MotionSceneSpec> = order.iter().map(|&i| m.scenes[i].clone()).collect();
            m.scenes = reordered;
            Ok(m.scenes.len())
        }
        ProjectPatchOp::AddTrack { scene_idx, track } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`add_track`) only applies to `motion` projects"),
                    "Create a `motion` project to add animation tracks.",
                ));
            };
            let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
            sc.tracks.push(track.clone());
            Ok(1)
        }
        ProjectPatchOp::ReplaceTrack {
            scene_idx,
            track_idx,
            track,
        } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`replace_track`) only applies to `motion` projects"),
                    "Create a `motion` project to edit animation tracks.",
                ));
            };
            let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
            let len = sc.tracks.len();
            let Some(slot) = sc.tracks.get_mut(*track_idx) else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] track_idx {track_idx} out of range"),
                    format!("Valid track indices: 0..{len}"),
                ));
            };
            *slot = track.clone();
            Ok(1)
        }
        ProjectPatchOp::RemoveTrackAt {
            scene_idx,
            track_idx,
        } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`remove_track_at`) only applies to `motion` projects"),
                    "Create a `motion` project to remove animation tracks.",
                ));
            };
            let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
            if *track_idx >= sc.tracks.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] track_idx {track_idx} out of range"),
                    format!("Valid track indices: 0..{}", sc.tracks.len()),
                ));
            }
            sc.tracks.remove(*track_idx);
            Ok(1)
        }
        ProjectPatchOp::RemoveTracks {
            scene_idx,
            target_id,
        } => {
            let StudioProjectPayload::Motion(m) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`remove_tracks`) only applies to `motion` projects"),
                    "Create a `motion` project to remove animation tracks.",
                ));
            };
            let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
            let before = sc.tracks.len();
            if target_id == "*" {
                sc.tracks.clear();
            } else {
                sc.tracks.retain(|t| t.target_id != *target_id);
            }
            Ok(before.saturating_sub(sc.tracks.len()))
        }
        ProjectPatchOp::AddCaption { scene_idx, cue } => match payload {
            StudioProjectPayload::Motion(m) => {
                let sc = scene_mut(&mut m.scenes, *scene_idx, op_idx)?;
                sc.captions.push(cue.clone());
                Ok(1)
            }
            StudioProjectPayload::Nle(n) => {
                n.captions.push(cue.clone());
                Ok(1)
            }
            StudioProjectPayload::Canvas(_)
            | StudioProjectPayload::Photo(_)
            | StudioProjectPayload::Material(_) => {
                Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`add_caption`) only applies to `motion`/`nle` projects"
                    ),
                    "Create a `motion` or `nle` project to add captions.",
                ))
            }
        },
        ProjectPatchOp::ClearCaptions { scene_idx } => match payload {
            StudioProjectPayload::Motion(m) => {
                let mut removed = 0usize;
                if let Some(si) = scene_idx {
                    let sc = scene_mut(&mut m.scenes, *si, op_idx)?;
                    removed += sc.captions.len();
                    sc.captions.clear();
                } else {
                    for sc in &mut m.scenes {
                        removed += sc.captions.len();
                        sc.captions.clear();
                    }
                }
                Ok(removed)
            }
            StudioProjectPayload::Nle(n) => {
                let removed = n.captions.len();
                n.captions.clear();
                Ok(removed)
            }
            StudioProjectPayload::Canvas(_)
            | StudioProjectPayload::Photo(_)
            | StudioProjectPayload::Material(_) => {
                Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`clear_captions`) only applies to `motion`/`nle` projects"
                    ),
                    "Create a `motion` or `nle` project to clear captions.",
                ))
            }
        },
        ProjectPatchOp::AddPhotoOp { index, photo_op } => {
            let StudioProjectPayload::Photo(p) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`add_photo_op`) only applies to `photo` projects"),
                    "Create a `photo` project with `source_path` to manage darkroom ops.",
                ));
            };
            let pos = index.unwrap_or(p.ops.len()).min(p.ops.len());
            p.ops.insert(pos, photo_op.clone());
            Ok(1)
        }
        ProjectPatchOp::ReplacePhotoOp { index, photo_op } => {
            let StudioProjectPayload::Photo(p) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`replace_photo_op`) only applies to `photo` projects"
                    ),
                    "Create a `photo` project with `source_path` to edit darkroom ops.",
                ));
            };
            let len = p.ops.len();
            let Some(slot) = p.ops.get_mut(*index) else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] photo_op index {index} out of range"),
                    format!("Valid photo_op indices: 0..{len}"),
                ));
            };
            *slot = photo_op.clone();
            Ok(1)
        }
        ProjectPatchOp::RemovePhotoOp { index } => {
            let StudioProjectPayload::Photo(p) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`remove_photo_op`) only applies to `photo` projects"
                    ),
                    "Create a `photo` project with `source_path` to edit darkroom ops.",
                ));
            };
            if *index >= p.ops.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] photo_op index {index} out of range"),
                    format!("Valid photo_op indices: 0..{}", p.ops.len()),
                ));
            }
            p.ops.remove(*index);
            Ok(1)
        }
        ProjectPatchOp::ClearPhotoOps => {
            let StudioProjectPayload::Photo(p) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`clear_photo_ops`) only applies to `photo` projects"
                    ),
                    "Create a `photo` project with `source_path` to clear darkroom ops.",
                ));
            };
            let removed = p.ops.len();
            p.ops.clear();
            Ok(removed)
        }
        ProjectPatchOp::SetPhotoSource {
            source_path,
            bit_depth_16,
        } => {
            let StudioProjectPayload::Photo(p) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "patches[{op_idx}] (`set_photo_source`) only applies to `photo` projects"
                    ),
                    "Create a `photo` project with `source_path` to update its source image.",
                ));
            };
            p.source_path = source_path.clone();
            if let Some(b16) = bit_depth_16 {
                p.bit_depth_16 = *b16;
            }
            Ok(1)
        }
        ProjectPatchOp::NleEdit { edit } => {
            let StudioProjectPayload::Nle(nle) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`nle_edit`) only applies to `nle` projects"),
                    "Create an `nle` project with `clips` or `import_otio_path` first.",
                ));
            };
            apply_nle_edit_ops(nle, std::slice::from_ref(edit))?;
            Ok(1)
        }
        ProjectPatchOp::SetMaterialSpec { spec } => {
            let StudioProjectPayload::Material(mat) = payload else {
                return Err(ZStudioError::invalid_arg(
                    format!("patches[{op_idx}] (`set_material_spec`) only applies to `material` projects"),
                    "Create a `material` `.zstudio.json` project first.",
                ));
            };
            *mat = spec.clone();
            Ok(1)
        }
    }
}

fn for_each_target_tree_mut<F>(
    payload: &mut StudioProjectPayload,
    scene_idx: Option<usize>,
    op_idx: usize,
    mut visit: F,
) -> ZStudioResult<()>
where
    F: FnMut(&mut Option<SceneNode>, &mut Vec<SceneNode>),
{
    match payload {
        StudioProjectPayload::Canvas(c) => {
            visit(&mut c.root, &mut c.layers);
            Ok(())
        }
        StudioProjectPayload::Motion(m) => {
            if let Some(si) = scene_idx {
                let sc = scene_mut(&mut m.scenes, si, op_idx)?;
                visit(&mut sc.root, &mut sc.layers);
            } else {
                for sc in &mut m.scenes {
                    visit(&mut sc.root, &mut sc.layers);
                }
            }
            Ok(())
        }
        StudioProjectPayload::Photo(_)
        | StudioProjectPayload::Nle(_)
        | StudioProjectPayload::Material(_) => {
            Err(ZStudioError::invalid_arg(
                format!(
                    "patches[{op_idx}] scene-node op does not apply to `photo`/`nle`/`material` projects"
                ),
                "Use `add_photo_op` for `photo`, `nle_edit` for `nle`, or `set_material_spec` for `material` projects.",
            ))
        }
    }
}

fn scene_mut(
    scenes: &mut [MotionSceneSpec],
    scene_idx: usize,
    op_idx: usize,
) -> ZStudioResult<&mut MotionSceneSpec> {
    let len = scenes.len();
    scenes.get_mut(scene_idx).ok_or_else(|| {
        ZStudioError::invalid_arg(
            format!("patches[{op_idx}] scene_idx {scene_idx} out of range"),
            format!("Valid scene indices: 0..{len}"),
        )
    })
}

fn node_box_style(node: &SceneNode) -> Option<&BoxStyle> {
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
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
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

fn node_box_style_mut(node: &mut SceneNode) -> Option<&mut BoxStyle> {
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
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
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

fn node_id_eq(node: &SceneNode, target_id: &str) -> bool {
    node_box_style(node)
        .and_then(|s| s.id.as_deref())
        .is_some_and(|id| id == target_id)
}

fn collect_node_ids(node: &SceneNode, out: &mut Vec<String>) {
    if let Some(id) = node_box_style(node).and_then(|s| s.id.as_deref())
        && !out.iter().any(|existing| existing == id)
    {
        out.push(id.to_string());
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
            for ch in children {
                collect_node_ids(ch, out);
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            collect_node_ids(matte, out);
            for ch in children {
                collect_node_ids(ch, out);
            }
        }
        SceneNode::Repeater { child, .. } => collect_node_ids(child, out),
        _ => {}
    }
}

fn apply_fields_to_node(node: &mut SceneNode, f: &NodePatchFields) {
    if let Some(st) = node_box_style_mut(node) {
        if let Some(ref fill) = f.fill {
            st.fill = Some(fill.clone());
        }
        if let Some(ref stroke) = f.stroke {
            st.stroke = Some(stroke.clone());
        }
        if let Some(sw) = f.stroke_width {
            st.stroke_width = Some(sw);
        }
        if let Some(op) = f.opacity {
            st.opacity = Some(op.clamp(0.0, 1.0));
        }
        if let Some(x) = f.x {
            st.x = Some(x);
        }
        if let Some(y) = f.y {
            st.y = Some(y);
        }
        if let Some(w) = f.width {
            st.width = Some(w);
        }
        if let Some(h) = f.height {
            st.height = Some(h);
        }
        if let Some(r) = f.radius {
            st.radius = Some(r);
        }
        if let Some(rot) = f.rotation_deg {
            st.rotation_deg = Some(rot);
        }
        if let Some(sc) = f.scale {
            st.scale = Some(sc.clamp(0.05, 8.0));
        }
    }

    match node {
        SceneNode::Text {
            text, size, color, ..
        } => {
            if let Some(ref t) = f.text {
                *text = t.clone();
            }
            if let Some(sz) = f.size {
                *size = Some(sz);
            }
            if let Some(ref c) = f.color {
                *color = Some(c.clone());
            }
        }
        SceneNode::Badge { text, size, .. } => {
            if let Some(ref t) = f.text {
                *text = t.clone();
            }
            if let Some(sz) = f.size {
                *size = Some(sz);
            }
        }
        SceneNode::StatTile { label, value, .. } => {
            if let Some(ref l) = f.label {
                *label = l.clone();
            }
            if let Some(ref v) = f.value {
                *value = v.clone();
            }
        }
        SceneNode::ProgressBar {
            label, progress, ..
        } => {
            if let Some(ref l) = f.label {
                *label = Some(l.clone());
            }
            if let Some(p) = f.progress {
                *progress = p.clamp(0.0, 1.0);
            }
        }
        SceneNode::Card {
            title, subtitle, ..
        } => {
            if let Some(ref t) = f.title {
                *title = Some(t.clone());
            }
            if let Some(ref sub) = f.subtitle {
                *subtitle = Some(sub.clone());
            }
        }
        SceneNode::Path { d, .. } => {
            if let Some(ref new_d) = f.d {
                *d = new_d.clone();
            }
        }
        SceneNode::TextOnPath {
            text,
            d,
            size,
            color,
            ..
        } => {
            if let Some(ref t) = f.text {
                *text = t.clone();
            }
            if let Some(ref new_d) = f.d {
                *d = new_d.clone();
            }
            if let Some(sz) = f.size {
                *size = Some(sz);
            }
            if let Some(ref c) = f.color {
                *color = Some(c.clone());
            }
        }
        SceneNode::Particles {
            preset,
            shape,
            count,
            speed,
            colors,
            glyph,
            ..
        } => {
            if let Some(p) = f.preset {
                *preset = p;
            }
            if let Some(sh) = f.shape {
                *shape = Some(sh);
            }
            if let Some(c) = f.count {
                *count = c.clamp(1, 256);
            }
            if let Some(s) = f.speed {
                *speed = s.clamp(0.1, 6.0);
            }
            if let Some(ref cols) = f.colors {
                *colors = cols.clone();
            }
            if let Some(ref g) = f.glyph {
                *glyph = Some(g.clone());
            }
        }
        SceneNode::MaskedGroup {
            mask_path,
            reveal,
            progress,
            ..
        } => {
            if let Some(ref mp) = f.mask_path {
                *mask_path = Some(mp.clone());
            }
            if let Some(rv) = f.reveal {
                *reveal = Some(rv);
            }
            if let Some(p) = f.progress {
                *progress = Some(p.clamp(0.0, 1.0));
            }
        }
        SceneNode::AnimatedCounter {
            label,
            progress,
            size,
            ..
        } => {
            if let Some(ref l) = f.label {
                *label = Some(l.clone());
            }
            if let Some(p) = f.progress {
                *progress = Some(p.clamp(0.0, 1.0));
            }
            if let Some(sz) = f.size {
                *size = Some(sz);
            }
        }
        SceneNode::SpotlightCallout { label, .. } => {
            if let Some(ref l) = f.label {
                *label = Some(l.clone());
            }
        }
        _ => {}
    }
}

fn patch_node_recursive(node: &mut SceneNode, target_id: &str, fields: &NodePatchFields) -> usize {
    let mut hits = 0usize;
    if node_id_eq(node, target_id) {
        apply_fields_to_node(node, fields);
        hits += 1;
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
            for ch in children {
                hits += patch_node_recursive(ch, target_id, fields);
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            hits += patch_node_recursive(matte, target_id, fields);
            for ch in children {
                hits += patch_node_recursive(ch, target_id, fields);
            }
        }
        SceneNode::Repeater { child, .. } => {
            hits += patch_node_recursive(child, target_id, fields);
        }
        _ => {}
    }
    hits
}

fn replace_node_recursive(node: &mut SceneNode, target_id: &str, replacement: &SceneNode) -> usize {
    if node_id_eq(node, target_id) {
        *node = replacement.clone();
        return 1;
    }
    let mut hits = 0usize;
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
            for ch in children {
                hits += replace_node_recursive(ch, target_id, replacement);
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            hits += replace_node_recursive(matte, target_id, replacement);
            for ch in children {
                hits += replace_node_recursive(ch, target_id, replacement);
            }
        }
        SceneNode::Repeater { child, .. } => {
            hits += replace_node_recursive(child, target_id, replacement);
        }
        _ => {}
    }
    hits
}

fn remove_node_recursive(node: &mut SceneNode, target_id: &str) -> usize {
    let mut removed = 0usize;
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
            let before = children.len();
            children.retain(|c| !node_id_eq(c, target_id));
            removed += before.saturating_sub(children.len());
            for ch in children {
                removed += remove_node_recursive(ch, target_id);
            }
        }
        SceneNode::TrackMatteGroup {
            matte, children, ..
        } => {
            removed += remove_node_recursive(matte, target_id);
            let before = children.len();
            children.retain(|c| !node_id_eq(c, target_id));
            removed += before.saturating_sub(children.len());
            for ch in children {
                removed += remove_node_recursive(ch, target_id);
            }
        }
        SceneNode::Repeater { child, .. } => {
            removed += remove_node_recursive(child, target_id);
        }
        _ => {}
    }
    removed
}
