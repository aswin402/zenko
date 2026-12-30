//! Copy-on-Write (`Arc`) Transactional 3D Scene Store & Delta-First `observe()` Engine.
//!
//! Inspired by Sculta's `scene.rs` + `sculta-mcp`:
//! - O(1) `checkpoint` / `rollback` / `undo` via `BTreeMap<String, Arc<Object3D>>` structural sharing
//! - Strict `MeshInvariants` gate with automatic transaction rollback on manifold/winding failure
//! - Delta-first `observe()` (~100 tokens: collapses unchanged parts, surfaces only changes + QA lint)
//! - Bounded LRU session map (`MAX_3D_SESSION_SCENES`) for low-RAM discipline

use super::constants::{MAX_3D_SESSION_SCENES, MAX_3D_UNDO_DEPTH};
use super::dsl::CompiledDsl3D;
use super::environment::Environment3DSpec;
use super::invariants::{AssemblyLintReport, MeshInvariants, lint_assembly};
use super::rigging::{AnimationClip3D, MixerAction3D, Skeleton3D};
use super::scene_extras::{ClippingPlane3D, Decal3D};
use super::{
    Camera3DSpec, Fog3DSpec, Light3D, Object3D, PartAnimation3D, PartGroup3D, PostFx3D,
    Scene3DSpec, ShadingMode3D, ViewPreset3D, flatten_scene3d,
};
use crate::error::{ZStudioError, ZStudioResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use zenko_zcraft::constants::DocumentTheme;

/// Declarative transaction verbs for stateful `create_3d` editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scene3DTxOp {
    Eval,
    Observe,
    Checkpoint,
    Rollback,
    Undo,
    Reset,
    Inspect,
}

impl Scene3DTxOp {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "eval" | "apply" | "merge" => Some(Self::Eval),
            "observe" | "status" | "diff" => Some(Self::Observe),
            "checkpoint" | "save" => Some(Self::Checkpoint),
            "rollback" | "restore" => Some(Self::Rollback),
            "undo" => Some(Self::Undo),
            "reset" | "clear" => Some(Self::Reset),
            "inspect" | "features" | "clearance" | "section" => Some(Self::Inspect),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct Scene3DSnapshot {
    parts: BTreeMap<String, Arc<Object3D>>,
    part_animations: Arc<Vec<PartAnimation3D>>,
    part_groups: Arc<Vec<PartGroup3D>>,
    skeletons: Vec<Skeleton3D>,
    clips: Vec<AnimationClip3D>,
    mixer_actions: Vec<MixerAction3D>,
    clipping_planes: Vec<ClippingPlane3D>,
    decals: Vec<Decal3D>,
    camera: Camera3DSpec,
    view: ViewPreset3D,
    shading: ShadingMode3D,
    environment: Environment3DSpec,
    lights: Vec<Light3D>,
    fog: Option<Fog3DSpec>,
    background_top: Option<String>,
    background_bottom: Option<String>,
    transparent_bg: bool,
    ground_grid: bool,
    shadow_catcher_ground: bool,
    post: PostFx3D,
}

impl Default for Scene3DSnapshot {
    fn default() -> Self {
        Self {
            parts: BTreeMap::new(),
            part_animations: Arc::new(Vec::new()),
            part_groups: Arc::new(Vec::new()),
            skeletons: Vec::new(),
            clips: Vec::new(),
            mixer_actions: Vec::new(),
            clipping_planes: Vec::new(),
            decals: Vec::new(),
            camera: Camera3DSpec::default(),
            view: ViewPreset3D::default(),
            shading: ShadingMode3D::default(),
            environment: Environment3DSpec::default(),
            lights: Vec::new(),
            fog: None,
            background_top: None,
            background_bottom: None,
            transparent_bg: false,
            ground_grid: false,
            shadow_catcher_ground: false,
            post: PostFx3D::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3DObserveDelta {
    pub total_parts: usize,
    pub unchanged_count: usize,
    pub created: Vec<String>,
    pub modified: Vec<String>,
    pub deleted: Vec<String>,
    pub part_summaries: BTreeMap<String, String>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub triangle_count: usize,
    pub checkpoints: Vec<String>,
    pub undo_depth: usize,
    pub lint: AssemblyLintReport,
}

/// Single CoW transactional 3D scene held in session memory.
#[derive(Debug, Clone)]
pub struct TransactionalScene3D {
    state: Scene3DSnapshot,
    undo_stack: Vec<Scene3DSnapshot>,
    checkpoints: BTreeMap<String, Scene3DSnapshot>,
    last_observed_hashes: BTreeMap<String, u64>,
    last_touch_seq: u64,
}

impl Default for TransactionalScene3D {
    fn default() -> Self {
        Self {
            state: Scene3DSnapshot::default(),
            undo_stack: Vec::new(),
            checkpoints: BTreeMap::new(),
            last_observed_hashes: BTreeMap::new(),
            last_touch_seq: 0,
        }
    }
}

fn fingerprint_object3d(obj: &Object3D) -> u64 {
    let bytes = serde_json::to_vec(obj).unwrap_or_default();
    // Deterministic 64-bit FNV-1a hash (zero external crates)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

impl TransactionalScene3D {
    pub fn owned_parts_map(&self) -> BTreeMap<String, Object3D> {
        self.state
            .parts
            .iter()
            .map(|(k, v)| (k.clone(), (**v).clone()))
            .collect()
    }

    pub fn to_scene_spec(&self) -> Scene3DSpec {
        Scene3DSpec {
            objects: self.state.parts.values().map(|v| (**v).clone()).collect(),
            part_animations: (*self.state.part_animations).clone(),
            part_groups: (*self.state.part_groups).clone(),
            skeletons: self.state.skeletons.clone(),
            clips: self.state.clips.clone(),
            mixer_actions: self.state.mixer_actions.clone(),
            clipping_planes: self.state.clipping_planes.clone(),
            decals: self.state.decals.clone(),
            camera: self.state.camera.clone(),
            view: self.state.view,
            shading: self.state.shading,
            environment: self.state.environment.clone(),
            lights: self.state.lights.clone(),
            fog: self.state.fog.clone(),
            background_top: self.state.background_top.clone(),
            background_bottom: self.state.background_bottom.clone(),
            transparent_bg: self.state.transparent_bg,
            ground_grid: self.state.ground_grid,
            shadow_catcher_ground: self.state.shadow_catcher_ground,
            post: self.state.post.clone(),
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.state.clone());
        if self.undo_stack.len() > MAX_3D_UNDO_DEPTH {
            let excess = self.undo_stack.len() - MAX_3D_UNDO_DEPTH;
            self.undo_stack.drain(0..excess);
        }
    }

    pub fn checkpoint(&mut self, name: &str) {
        let key = if name.trim().is_empty() {
            "default".to_string()
        } else {
            name.trim().to_string()
        };
        self.checkpoints.insert(key, self.state.clone());
    }

    pub fn rollback(&mut self, name: &str) -> ZStudioResult<()> {
        let key = if name.trim().is_empty() {
            "default"
        } else {
            name.trim()
        };
        let Some(snap) = self.checkpoints.get(key).cloned() else {
            return Err(ZStudioError::invalid_arg(
                format!("3D checkpoint `{key}` not found"),
                "Create a checkpoint first via `tx: \"checkpoint\", checkpoint: \"name\"`.",
            ));
        };
        self.push_undo();
        self.state = snap;
        Ok(())
    }

    pub fn undo(&mut self) -> ZStudioResult<()> {
        let Some(prev) = self.undo_stack.pop() else {
            return Err(ZStudioError::invalid_arg(
                "3D scene undo stack is empty",
                "Nothing to undo in this 3D scene.",
            ));
        };
        self.state = prev;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.push_undo();
        self.state = Scene3DSnapshot::default();
    }

    /// Applies compiled DSL bindings and/or explicit `Scene3DSpec` deltas transactionally.
    /// When `strict` is true, validates `MeshInvariants` and auto-rolls back on any violation!
    pub fn apply_update(
        &mut self,
        dsl: Option<CompiledDsl3D>,
        spec_override: Option<&Scene3DSpec>,
        delete_parts: &[String],
        strict: bool,
        theme: &DocumentTheme,
    ) -> ZStudioResult<AssemblyLintReport> {
        let rollback_snap = self.state.clone();
        self.push_undo();

        for del in delete_parts {
            self.state.parts.remove(del.trim());
        }

        if let Some(compiled) = dsl {
            for (name, mut obj) in compiled.named_parts {
                if obj.id.is_none() {
                    obj.id = Some(name.clone());
                }
                self.state.parts.insert(name, Arc::new(obj));
            }
            for (idx, mut anon) in compiled.anonymous_parts.into_iter().enumerate() {
                let key = anon
                    .id
                    .clone()
                    .unwrap_or_else(|| format!("part_{}_{}", self.state.parts.len(), idx));
                anon.id = Some(key.clone());
                self.state.parts.insert(key, Arc::new(anon));
            }
            if !compiled.part_animations.is_empty() {
                let mut anims = (*self.state.part_animations).clone();
                anims.extend(compiled.part_animations);
                self.state.part_animations = Arc::new(anims);
            }
            if !compiled.part_groups.is_empty() {
                let mut groups = (*self.state.part_groups).clone();
                for g in compiled.part_groups {
                    if let Some(existing) = groups.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&g.name)) {
                        *existing = g;
                    } else {
                        groups.push(g);
                    }
                }
                self.state.part_groups = Arc::new(groups);
            }
            if let Some(c) = compiled.camera {
                self.state.camera = c;
            }
            if let Some(v) = compiled.view {
                self.state.view = v;
            }
            if let Some(s) = compiled.shading {
                self.state.shading = s;
            }
            if let Some(e) = compiled.environment {
                self.state.environment = e;
            }
            if !compiled.lights.is_empty() {
                self.state.lights = compiled.lights;
            }
            if !compiled.clipping_planes.is_empty() {
                self.state.clipping_planes.extend(compiled.clipping_planes);
            }
            if !compiled.decals.is_empty() {
                self.state.decals.extend(compiled.decals);
            }
            if !compiled.skeletons.is_empty() {
                self.state.skeletons.extend(compiled.skeletons);
            }
            if !compiled.clips.is_empty() {
                self.state.clips.extend(compiled.clips);
            }
            if !compiled.mixer_actions.is_empty() {
                self.state.mixer_actions.extend(compiled.mixer_actions);
            }
            if let Some(f) = compiled.fog {
                self.state.fog = Some(f);
            }
            if let Some(bt) = compiled.background_top {
                self.state.background_top = Some(bt);
            }
            if let Some(bb) = compiled.background_bottom {
                self.state.background_bottom = Some(bb);
            }
            if let Some(g) = compiled.ground_grid {
                self.state.ground_grid = g;
            }
            if let Some(sc) = compiled.shadow_catcher_ground {
                self.state.shadow_catcher_ground = sc;
            }
            if let Some(p) = compiled.post {
                self.state.post = p;
            }
        }

        if let Some(ov) = spec_override {
            for (idx, obj) in ov.objects.iter().enumerate() {
                let key = obj
                    .id
                    .clone()
                    .unwrap_or_else(|| format!("obj_{}_{}", self.state.parts.len(), idx));
                let mut cloned = obj.clone();
                cloned.id = Some(key.clone());
                self.state.parts.insert(key, Arc::new(cloned));
            }
            if !ov.part_animations.is_empty() {
                self.state.part_animations = Arc::new(ov.part_animations.clone());
            }
            if !ov.part_groups.is_empty() {
                self.state.part_groups = Arc::new(ov.part_groups.clone());
            }
            if !ov.skeletons.is_empty() {
                self.state.skeletons = ov.skeletons.clone();
            }
            if !ov.clips.is_empty() {
                self.state.clips = ov.clips.clone();
            }
            if !ov.mixer_actions.is_empty() {
                self.state.mixer_actions = ov.mixer_actions.clone();
            }
            if !ov.clipping_planes.is_empty() {
                self.state.clipping_planes = ov.clipping_planes.clone();
            }
            if !ov.decals.is_empty() {
                self.state.decals = ov.decals.clone();
            }
        }

        let spec = self.to_scene_spec();
        let flattened = match flatten_scene3d(&spec, 0.0, theme) {
            Ok(f) => f,
            Err(err) => {
                self.state = rollback_snap;
                self.undo_stack.pop();
                return Err(err);
            }
        };
        let lint = lint_assembly(&flattened.meshes);
        if strict && !lint.passed {
            self.state = rollback_snap;
            self.undo_stack.pop();
            return Err(ZStudioError::invalid_arg(
                format!(
                    "strict 3D invariant gate rolled back transaction: {}",
                    lint.warnings.join("; ")
                ),
                "Fix non-manifold or inverted geometry, or pass `strict: false`.",
            ));
        }
        Ok(lint)
    }

    /// Computes a compact delta-first observation report (~100 tokens), collapsing unchanged parts.
    pub fn observe(&mut self, theme: &DocumentTheme) -> ZStudioResult<Scene3DObserveDelta> {
        let mut current_hashes = BTreeMap::new();
        let mut created = Vec::new();
        let mut modified = Vec::new();
        let mut unchanged_count = 0usize;

        for (name, obj) in &self.state.parts {
            let h = fingerprint_object3d(obj);
            current_hashes.insert(name.clone(), h);
            match self.last_observed_hashes.get(name) {
                None => created.push(name.clone()),
                Some(&prev) if prev != h => modified.push(name.clone()),
                Some(_) => unchanged_count += 1,
            }
        }
        let deleted: Vec<String> = self
            .last_observed_hashes
            .keys()
            .filter(|k| !current_hashes.contains_key(*k))
            .cloned()
            .collect();
        self.last_observed_hashes = current_hashes;

        let spec = self.to_scene_spec();
        let flattened = flatten_scene3d(&spec, 0.0, theme)?;
        let lint = lint_assembly(&flattened.meshes);

        // Emit compact topological badges ONLY for newly created/modified parts (or all on first observe)
        let mut part_summaries = BTreeMap::new();
        for mesh in &flattened.meshes {
            if mesh.name == "studio_ground" {
                continue;
            }
            let is_changed = created.iter().any(|c| mesh.name.starts_with(c))
                || modified.iter().any(|m| mesh.name.starts_with(m));
            if is_changed || unchanged_count == 0 {
                let inv = MeshInvariants::compute_for_world_mesh(mesh);
                part_summaries.insert(mesh.name.clone(), inv.compact_badge());
            }
        }

        Ok(Scene3DObserveDelta {
            total_parts: self.state.parts.len(),
            unchanged_count,
            created,
            modified,
            deleted,
            part_summaries,
            bounds_min: flattened.bounds_min.to_array(),
            bounds_max: flattened.bounds_max.to_array(),
            triangle_count: flattened.total_triangles,
            checkpoints: self.checkpoints.keys().cloned().collect(),
            undo_depth: self.undo_stack.len(),
            lint,
        })
    }
}

/// Thread-safe bounded LRU session store for persistent CoW 3D scenes.
#[derive(Debug, Default)]
pub struct Scene3DSessionStore {
    inner: Mutex<(u64, BTreeMap<String, TransactionalScene3D>)>,
}

impl Scene3DSessionStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_scene<R>(
        &self,
        key: &str,
        f: impl FnOnce(&mut TransactionalScene3D) -> ZStudioResult<R>,
    ) -> ZStudioResult<R> {
        let mut guard = self.inner.lock().map_err(|_| {
            ZStudioError::render("3D session scene store lock poisoned")
        })?;
        guard.0 = guard.0.saturating_add(1);
        let seq = guard.0;
        if !guard.1.contains_key(key) && guard.1.len() >= MAX_3D_SESSION_SCENES {
            if let Some(oldest_key) = guard
                .1
                .iter()
                .min_by_key(|(_, sc)| sc.last_touch_seq)
                .map(|(k, _)| k.clone())
            {
                guard.1.remove(&oldest_key);
            }
        }
        let entry = guard.1.entry(key.to_string()).or_default();
        entry.last_touch_seq = seq;
        f(entry)
    }
}
