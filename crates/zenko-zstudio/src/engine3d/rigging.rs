//! Three.js-grade AnimationMixer, Skeletal Skinning, Morph Targets, and Live FABRIK IK Rigging.
//!
//! Provides:
//! - Exact shortest-path quaternion SLERP & glTF 2.0 cubic Hermite `CubicSpline` interpolation
//! - Multi-clip `AnimationMixer` with weighted crossfading across transform, morph weight,
//!   material (`opacity`/`roughness`/`metallic`/`emissive`/`base_color`), light, and camera tracks
//! - Hierarchical `Bone3D` / `Skeleton3D` inverse-bind calculation + 4-bone Linear Blend Skinning
//!   (with automatic capsule-distance weight generation when explicit `JOINTS_0`/`WEIGHTS_0` are absent)
//! - Live `IkChain3D` wiring directly onto `solve_fabrik_chain_3d` with optional pole-vector twist
//! - Weighted `MorphTarget3D` (blend shapes) position & normal deformation

use super::constants::{MAX_3D_ANIMATION_CLIPS, MAX_3D_BONES, MAX_3D_MORPH_TARGETS};
use super::geometry::RawMesh;
use super::math::{Mat4, Vec3};
use super::{Easing3D, Keyframe3D, LoopMode3D, solve_fabrik_chain_3d};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ============================================================================
// Quaternion Math (Shortest-Path SLERP, Multiplication, Vector Alignment)
// ============================================================================

#[inline]
pub fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-7 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

#[inline]
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    quat_normalize([
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ])
}

/// Shortest-path spherical linear interpolation between two unit quaternions `[x, y, z, w]`.
pub fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = t.clamp(0.0, 1.0);
    let mut bx = b[0];
    let mut by = b[1];
    let mut bz = b[2];
    let mut bw = b[3];
    let mut dot = a[0] * bx + a[1] * by + a[2] * bz + a[3] * bw;
    if dot < 0.0 {
        dot = -dot;
        bx = -bx;
        by = -by;
        bz = -bz;
        bw = -bw;
    }
    if dot > 0.9995 {
        return quat_normalize([
            a[0] + (bx - a[0]) * u,
            a[1] + (by - a[1]) * u,
            a[2] + (bz - a[2]) * u,
            a[3] + (bw - a[3]) * u,
        ]);
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin().max(1e-7);
    let w0 = ((1.0 - u) * theta).sin() / sin_theta;
    let w1 = (u * theta).sin() / sin_theta;
    quat_normalize([
        a[0] * w0 + bx * w1,
        a[1] * w0 + by * w1,
        a[2] * w0 + bz * w1,
        a[3] * w0 + bw * w1,
    ])
}

/// Computes the minimal rotation quaternion aligning unit vector `from` onto `to`.
pub fn quat_from_unit_vectors(from: Vec3, to: Vec3) -> [f32; 4] {
    let f = from.normalize();
    let t = to.normalize();
    let r = f.dot(t) + 1.0;
    if r < 1e-6 {
        let ortho = if f.x.abs() > f.z.abs() {
            Vec3::new(-f.y, f.x, 0.0)
        } else {
            Vec3::new(0.0, -f.z, f.y)
        };
        let a = ortho.normalize();
        [a.x, a.y, a.z, 0.0]
    } else {
        let c = f.cross(t);
        quat_normalize([c.x, c.y, c.z, r])
    }
}

/// Exact glTF 2.0 cubic Hermite basis evaluation on scalar components.
#[inline]
pub fn eval_cubic_hermite(v0: f32, out_tan0: f32, v1: f32, in_tan1: f32, s: f32, dt: f32) -> f32 {
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = s3 - 2.0 * s2 + s;
    let h01 = -2.0 * s3 + 3.0 * s2;
    let h11 = s3 - s2;
    h00 * v0 + h10 * dt * out_tan0 + h01 * v1 + h11 * dt * in_tan1
}

// ============================================================================
// Multi-Clip AnimationMixer & Property Tracks
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyframeInterpolation3D {
    #[default]
    Linear,
    Step,
    CubicSpline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationTargetProperty3D {
    Translation,
    Rotation,
    Scale,
    MorphWeights,
    MaterialOpacity,
    MaterialRoughness,
    MaterialMetallic,
    MaterialEmissive,
    MaterialBaseColor,
    LightIntensity,
    CameraFov,
    CameraPosition,
    CameraTarget,
}

/// Generic multi-component keyframe stop for an `AnimationTrack3D` (supports `Linear`, `Step`,
/// and exact glTF 2.0 Hermite `CubicSpline` tangents).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackKeyframe3D {
    pub time_sec: f32,
    /// Value components: 1 for scalars, 3 for Vec3/RGB, 4 for `[x,y,z,w]` quaternion, N for morph weights.
    pub value: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_tangent: Option<Vec<f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_tangent: Option<Vec<f32>>,
    #[serde(default)]
    pub easing: Easing3D,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationTrack3D {
    /// Target object ID, bone name, light index/name (`light_0`), or `"camera"`.
    pub target: String,
    pub property: AnimationTargetProperty3D,
    #[serde(default)]
    pub interpolation: KeyframeInterpolation3D,
    #[serde(default)]
    pub keyframes: Vec<TrackKeyframe3D>,
}

/// Named animation clip (Three.js `AnimationClip` equivalent), importable from & exportable to glTF `animations[]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationClip3D {
    pub name: String,
    #[serde(default)]
    pub duration_sec: f32,
    #[serde(default)]
    pub loop_mode: LoopMode3D,
    #[serde(default)]
    pub tracks: Vec<AnimationTrack3D>,
}

impl AnimationClip3D {
    pub fn effective_duration(&self) -> f32 {
        if self.duration_sec > 1e-4 {
            return self.duration_sec;
        }
        self.tracks
            .iter()
            .flat_map(|tr| tr.keyframes.iter().map(|k| k.time_sec))
            .fold(0.0_f32, f32::max)
    }
}

/// Weighted playback layer on the scene's `AnimationMixer` supporting crossfades & time scaling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixerAction3D {
    pub clip_name: String,
    #[serde(default = "default_one_f32")]
    pub weight: f32,
    #[serde(default = "default_one_f32")]
    pub time_scale: f32,
    #[serde(default)]
    pub time_offset_sec: f32,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default)]
    pub fade_in_sec: f32,
    #[serde(default)]
    pub fade_out_sec: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_sec: Option<f32>,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_true_bool() -> bool {
    true
}

fn default_scale_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_ik_iters() -> u8 {
    12
}

fn default_ik_tol() -> f32 {
    0.002
}

#[derive(Debug, Clone, Default)]
pub struct TargetTransformOverride {
    pub translation: Option<Vec3>,
    pub rotation_quat: Option<[f32; 4]>,
    pub scale: Option<Vec3>,
}

#[derive(Debug, Clone, Default)]
pub struct MaterialAnimOverride {
    pub opacity: Option<f32>,
    pub roughness: Option<f32>,
    pub metallic: Option<f32>,
    pub emissive: Option<Vec3>,
    pub base_color: Option<Vec3>,
}

#[derive(Debug, Clone, Default)]
pub struct CameraAnimOverride {
    pub fov_deg: Option<f32>,
    pub position: Option<Vec3>,
    pub target: Option<Vec3>,
}

/// Evaluated multi-clip blended state produced by `evaluate_animation_mixer` at timestamp `t`.
#[derive(Debug, Clone, Default)]
pub struct MixerFrameState {
    pub transforms: BTreeMap<String, TargetTransformOverride>,
    pub morph_weights: BTreeMap<String, Vec<f32>>,
    pub materials: BTreeMap<String, MaterialAnimOverride>,
    pub light_intensities: BTreeMap<String, f32>,
    pub camera: CameraAnimOverride,
}

/// Evaluates a single `AnimationTrack3D` at wrapped clip time `t` using Linear, Step, SLERP, or Hermite CubicSpline.
pub fn sample_animation_track(track: &AnimationTrack3D, t: f32) -> Option<Vec<f32>> {
    if track.keyframes.is_empty() {
        return None;
    }
    let mut sorted: Vec<&TrackKeyframe3D> = track.keyframes.iter().collect();
    sorted.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));

    if sorted.len() == 1 || t <= sorted[0].time_sec {
        return Some(sorted[0].value.clone());
    }
    let last = sorted[sorted.len() - 1];
    if t >= last.time_sec {
        return Some(last.value.clone());
    }

    // Binary search enclosing span
    let mut lo = 0usize;
    let mut hi = sorted.len() - 1;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if sorted[mid].time_sec <= t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let k0 = sorted[lo];
    let k1 = sorted[hi];
    let dt = (k1.time_sec - k0.time_sec).max(1e-6);
    let raw_s = ((t - k0.time_sec) / dt).clamp(0.0, 1.0);
    let s = k0.easing.apply(raw_s);
    let dim = k0.value.len().min(k1.value.len());
    if dim == 0 {
        return None;
    }

    match track.interpolation {
        KeyframeInterpolation3D::Step => Some(k0.value[..dim].to_vec()),
        KeyframeInterpolation3D::CubicSpline => {
            let mut out = Vec::with_capacity(dim);
            for i in 0..dim {
                let v0 = k0.value[i];
                let v1 = k1.value[i];
                let out_t = k0
                    .out_tangent
                    .as_ref()
                    .and_then(|v| v.get(i))
                    .copied()
                    .unwrap_or(0.0);
                let in_t = k1
                    .in_tangent
                    .as_ref()
                    .and_then(|v| v.get(i))
                    .copied()
                    .unwrap_or(0.0);
                out.push(eval_cubic_hermite(v0, out_t, v1, in_t, s, dt));
            }
            if matches!(track.property, AnimationTargetProperty3D::Rotation) && out.len() == 4 {
                let q = quat_normalize([out[0], out[1], out[2], out[3]]);
                return Some(q.to_vec());
            }
            Some(out)
        }
        KeyframeInterpolation3D::Linear => {
            if matches!(track.property, AnimationTargetProperty3D::Rotation) && dim == 4 {
                let qa = [k0.value[0], k0.value[1], k0.value[2], k0.value[3]];
                let qb = [k1.value[0], k1.value[1], k1.value[2], k1.value[3]];
                return Some(quat_slerp(qa, qb, s).to_vec());
            }
            let mut out = Vec::with_capacity(dim);
            for i in 0..dim {
                out.push(k0.value[i] + (k1.value[i] - k0.value[i]) * s);
            }
            Some(out)
        }
    }
}

/// Computes effective envelope weight of a `MixerAction3D` at global `time_sec` (handles fade-in/fade-out crossfades).
fn action_effective_weight(action: &MixerAction3D, time_sec: f32) -> f32 {
    if !action.enabled || action.weight <= 1e-5 || time_sec < action.start_sec {
        return 0.0;
    }
    if let Some(end) = action.end_sec
        && time_sec > end
    {
        return 0.0;
    }
    let mut w = action.weight.clamp(0.0, 4.0);
    if action.fade_in_sec > 1e-5 {
        let f = ((time_sec - action.start_sec) / action.fade_in_sec).clamp(0.0, 1.0);
        w *= f;
    }
    if let Some(end) = action.end_sec
        && action.fade_out_sec > 1e-5
    {
        let f = ((end - time_sec) / action.fade_out_sec).clamp(0.0, 1.0);
        w *= f;
    }
    w
}

/// Evaluates all active `AnimationClip3D` layers in `mixer_actions` (or falls back to playing
/// `clips[0]` at weight 1.0 when `mixer_actions` is empty) and blends overlapping tracks smoothly.
pub fn evaluate_animation_mixer(
    clips: &[AnimationClip3D],
    actions: &[MixerAction3D],
    time_sec: f32,
) -> MixerFrameState {
    let mut state = MixerFrameState::default();
    if clips.is_empty() {
        return state;
    }

    let capped_clips = &clips[..clips.len().min(MAX_3D_ANIMATION_CLIPS)];
    let fallback_action;
    let active_actions: &[MixerAction3D] = if actions.is_empty() {
        fallback_action = [MixerAction3D {
            clip_name: capped_clips[0].name.clone(),
            weight: 1.0,
            time_scale: 1.0,
            time_offset_sec: 0.0,
            start_sec: 0.0,
            fade_in_sec: 0.0,
            fade_out_sec: 0.0,
            end_sec: None,
            enabled: true,
        }];
        &fallback_action
    } else {
        actions
    };

    // Weighted accumulators per (target, property)
    let mut trans_acc: BTreeMap<String, (Vec3, f32)> = BTreeMap::new();
    let mut rot_acc: BTreeMap<String, ([f32; 4], f32)> = BTreeMap::new();
    let mut scale_acc: BTreeMap<String, (Vec3, f32)> = BTreeMap::new();
    let mut morph_acc: BTreeMap<String, (Vec<f32>, f32)> = BTreeMap::new();
    let mut mat_opacity_acc: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    let mut mat_rough_acc: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    let mut mat_metal_acc: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    let mut mat_emissive_acc: BTreeMap<String, (Vec3, f32)> = BTreeMap::new();
    let mut mat_base_acc: BTreeMap<String, (Vec3, f32)> = BTreeMap::new();
    let mut light_acc: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    let mut cam_fov_acc: (f32, f32) = (0.0, 0.0);
    let mut cam_pos_acc: (Vec3, f32) = (Vec3::ZERO, 0.0);
    let mut cam_tgt_acc: (Vec3, f32) = (Vec3::ZERO, 0.0);

    for act in active_actions {
        let eff_w = action_effective_weight(act, time_sec);
        if eff_w <= 1e-5 {
            continue;
        }
        let Some(clip) = capped_clips
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&act.clip_name))
        else {
            continue;
        };
        let dur = clip.effective_duration();
        let local_raw = (time_sec - act.start_sec) * act.time_scale + act.time_offset_sec;
        let clip_t = clip.loop_mode.wrap(local_raw, dur);

        for track in &clip.tracks {
            let Some(vals) = sample_animation_track(track, clip_t) else {
                continue;
            };
            match track.property {
                AnimationTargetProperty3D::Translation if vals.len() >= 3 => {
                    let v = Vec3::new(vals[0], vals[1], vals[2]);
                    let e = trans_acc.entry(track.target.clone()).or_insert((Vec3::ZERO, 0.0));
                    e.0 = e.0.add(v.scale(eff_w));
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::Rotation if vals.len() >= 3 => {
                    let q = if vals.len() >= 4 {
                        quat_normalize([vals[0], vals[1], vals[2], vals[3]])
                    } else {
                        Mat4::euler_deg_to_quat(Vec3::new(vals[0], vals[1], vals[2]))
                    };
                    let e = rot_acc
                        .entry(track.target.clone())
                        .or_insert(([0.0, 0.0, 0.0, 0.0], 0.0));
                    // Hemisphere alignment so blended quaternions never cancel out
                    let sign = if e.1 > 0.0
                        && (e.0[0] * q[0] + e.0[1] * q[1] + e.0[2] * q[2] + e.0[3] * q[3]) < 0.0
                    {
                        -1.0
                    } else {
                        1.0
                    };
                    for k in 0..4 {
                        e.0[k] += q[k] * sign * eff_w;
                    }
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::Scale if vals.len() >= 3 => {
                    let v = Vec3::new(vals[0], vals[1], vals[2]);
                    let e = scale_acc.entry(track.target.clone()).or_insert((Vec3::ZERO, 0.0));
                    e.0 = e.0.add(v.scale(eff_w));
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MorphWeights => {
                    let e = morph_acc
                        .entry(track.target.clone())
                        .or_insert_with(|| (vec![0.0; vals.len()], 0.0));
                    if e.0.len() < vals.len() {
                        e.0.resize(vals.len(), 0.0);
                    }
                    for (dst, &src) in e.0.iter_mut().zip(vals.iter()) {
                        *dst += src * eff_w;
                    }
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MaterialOpacity if !vals.is_empty() => {
                    let e = mat_opacity_acc.entry(track.target.clone()).or_insert((0.0, 0.0));
                    e.0 += vals[0] * eff_w;
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MaterialRoughness if !vals.is_empty() => {
                    let e = mat_rough_acc.entry(track.target.clone()).or_insert((0.0, 0.0));
                    e.0 += vals[0] * eff_w;
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MaterialMetallic if !vals.is_empty() => {
                    let e = mat_metal_acc.entry(track.target.clone()).or_insert((0.0, 0.0));
                    e.0 += vals[0] * eff_w;
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MaterialEmissive if vals.len() >= 3 => {
                    let v = Vec3::new(vals[0], vals[1], vals[2]);
                    let e = mat_emissive_acc
                        .entry(track.target.clone())
                        .or_insert((Vec3::ZERO, 0.0));
                    e.0 = e.0.add(v.scale(eff_w));
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::MaterialBaseColor if vals.len() >= 3 => {
                    let v = Vec3::new(vals[0], vals[1], vals[2]);
                    let e = mat_base_acc
                        .entry(track.target.clone())
                        .or_insert((Vec3::ZERO, 0.0));
                    e.0 = e.0.add(v.scale(eff_w));
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::LightIntensity if !vals.is_empty() => {
                    let e = light_acc.entry(track.target.clone()).or_insert((0.0, 0.0));
                    e.0 += vals[0] * eff_w;
                    e.1 += eff_w;
                }
                AnimationTargetProperty3D::CameraFov if !vals.is_empty() => {
                    cam_fov_acc.0 += vals[0] * eff_w;
                    cam_fov_acc.1 += eff_w;
                }
                AnimationTargetProperty3D::CameraPosition if vals.len() >= 3 => {
                    cam_pos_acc.0 = cam_pos_acc.0.add(Vec3::new(vals[0], vals[1], vals[2]).scale(eff_w));
                    cam_pos_acc.1 += eff_w;
                }
                AnimationTargetProperty3D::CameraTarget if vals.len() >= 3 => {
                    cam_tgt_acc.0 = cam_tgt_acc.0.add(Vec3::new(vals[0], vals[1], vals[2]).scale(eff_w));
                    cam_tgt_acc.1 += eff_w;
                }
                _ => {}
            }
        }
    }

    for (target, (v, w)) in trans_acc {
        if w > 1e-6 {
            state.transforms.entry(target).or_default().translation = Some(v.scale(1.0 / w));
        }
    }
    for (target, (q, w)) in rot_acc {
        if w > 1e-6 {
            state.transforms.entry(target).or_default().rotation_quat = Some(quat_normalize(q));
        }
    }
    for (target, (v, w)) in scale_acc {
        if w > 1e-6 {
            state.transforms.entry(target).or_default().scale = Some(v.scale(1.0 / w));
        }
    }
    for (target, (mut ws, w)) in morph_acc {
        if w > 1e-6 {
            for val in &mut ws {
                *val /= w;
            }
            state.morph_weights.insert(target, ws);
        }
    }
    for (target, (v, w)) in mat_opacity_acc {
        if w > 1e-6 {
            state.materials.entry(target).or_default().opacity = Some((v / w).clamp(0.0, 1.0));
        }
    }
    for (target, (v, w)) in mat_rough_acc {
        if w > 1e-6 {
            state.materials.entry(target).or_default().roughness = Some((v / w).clamp(0.04, 1.0));
        }
    }
    for (target, (v, w)) in mat_metal_acc {
        if w > 1e-6 {
            state.materials.entry(target).or_default().metallic = Some((v / w).clamp(0.0, 1.0));
        }
    }
    for (target, (v, w)) in mat_emissive_acc {
        if w > 1e-6 {
            state.materials.entry(target).or_default().emissive = Some(v.scale(1.0 / w));
        }
    }
    for (target, (v, w)) in mat_base_acc {
        if w > 1e-6 {
            state.materials.entry(target).or_default().base_color = Some(v.scale(1.0 / w).clamp01());
        }
    }
    for (target, (v, w)) in light_acc {
        if w > 1e-6 {
            state.light_intensities.insert(target, (v / w).max(0.0));
        }
    }
    if cam_fov_acc.1 > 1e-6 {
        state.camera.fov_deg = Some((cam_fov_acc.0 / cam_fov_acc.1).clamp(12.0, 110.0));
    }
    if cam_pos_acc.1 > 1e-6 {
        state.camera.position = Some(cam_pos_acc.0.scale(1.0 / cam_pos_acc.1));
    }
    if cam_tgt_acc.1 > 1e-6 {
        state.camera.target = Some(cam_tgt_acc.0.scale(1.0 / cam_tgt_acc.1));
    }

    state
}

// ============================================================================
// Skeletal Skinning (`Bone3D`, `Skeleton3D`, `IkChain3D`, Linear Blend Skinning)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bone3D {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    #[serde(default)]
    pub rest_position: [f32; 3],
    #[serde(default)]
    pub rest_rotation_deg: [f32; 3],
    #[serde(default = "default_scale_one")]
    pub rest_scale: [f32; 3],
    #[serde(default)]
    pub pose_position: [f32; 3],
    #[serde(default)]
    pub pose_rotation_deg: [f32; 3],
    #[serde(default = "default_scale_one")]
    pub pose_scale: [f32; 3],
    #[serde(default)]
    pub keyframes: Vec<Keyframe3D>,
    #[serde(default)]
    pub loop_mode: LoopMode3D,
}

impl Default for Bone3D {
    fn default() -> Self {
        Self {
            name: "bone".to_string(),
            parent: None,
            rest_position: [0.0, 0.0, 0.0],
            rest_rotation_deg: [0.0, 0.0, 0.0],
            rest_scale: [1.0, 1.0, 1.0],
            pose_position: [0.0, 0.0, 0.0],
            pose_rotation_deg: [0.0, 0.0, 0.0],
            pose_scale: [1.0, 1.0, 1.0],
            keyframes: Vec::new(),
            loop_mode: LoopMode3D::Loop,
        }
    }
}

/// Live FABRIK Inverse Kinematics chain attached to a `Skeleton3D`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IkChain3D {
    #[serde(default)]
    pub name: String,
    /// Ordered bone indices from chain root to end-effector.
    pub bone_indices: Vec<usize>,
    /// World/rig-space target position for the end-effector.
    pub target: [f32; 3],
    #[serde(default)]
    pub target_keyframes: Vec<Keyframe3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pole_target: Option<[f32; 3]>,
    #[serde(default = "default_ik_iters")]
    pub iterations: u8,
    #[serde(default = "default_ik_tol")]
    pub tolerance: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Skeleton3D {
    pub name: String,
    #[serde(default)]
    pub bones: Vec<Bone3D>,
    /// Optional explicit glTF `inverseBindMatrices` (column-major 16-float matrices).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inverse_bind_matrices: Vec<[f32; 16]>,
    /// Optional FABRIK IK chains evaluated after bone keyframe/mixer animation.
    #[serde(default)]
    pub ik_chains: Vec<IkChain3D>,
}

/// Up to 4 bone influences per vertex (glTF 2.0 `JOINTS_0` + `WEIGHTS_0`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SkinVertexInfluence {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

/// Computes rest-pose world matrices and inverse-bind matrices for every bone in `skel`.
pub fn compute_skeleton_bind_matrices(skel: &Skeleton3D) -> (Vec<Mat4>, Vec<Mat4>) {
    let count = skel.bones.len().min(MAX_3D_BONES);
    let mut rest_world = vec![Mat4::IDENTITY; count];
    for i in 0..count {
        let b = &skel.bones[i];
        let local = Mat4::from_trs(
            Vec3::from_array(b.rest_position),
            Vec3::from_array(b.rest_rotation_deg),
            Vec3::from_array(b.rest_scale),
        );
        rest_world[i] = match b.parent {
            Some(p) if p < i => rest_world[p].mul(local),
            _ => local,
        };
    }

    let inv_bind = (0..count)
        .map(|i| {
            skel.inverse_bind_matrices
                .get(i)
                .copied()
                .map(Mat4::from_cols_array)
                .or_else(|| rest_world[i].inverse())
                .unwrap_or(Mat4::IDENTITY)
        })
        .collect();

    (rest_world, inv_bind)
}

fn eval_bone_keyframe_trs(bone: &Bone3D, t: f32) -> (Vec3, [f32; 4], Vec3) {
    let base_pos = Vec3::from_array(bone.rest_position).add(Vec3::from_array(bone.pose_position));
    let base_rot = Vec3::from_array(bone.rest_rotation_deg).add(Vec3::from_array(bone.pose_rotation_deg));
    let base_scale = Vec3::from_array(bone.rest_scale).mul(Vec3::from_array(bone.pose_scale));

    if bone.keyframes.is_empty() {
        return (base_pos, Mat4::euler_deg_to_quat(base_rot), base_scale);
    }

    let mut sorted: Vec<&Keyframe3D> = bone.keyframes.iter().collect();
    sorted.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    let dur = sorted.last().map(|k| k.time_sec).unwrap_or(0.0);
    let tw = bone.loop_mode.wrap(t, dur);

    let pos = eval_keyframe_vec3_sl(&sorted, tw, base_pos, |k| k.position);
    let quat = eval_keyframe_quat_slerp(&sorted, tw, Mat4::euler_deg_to_quat(base_rot));
    let scale = eval_keyframe_vec3_sl(&sorted, tw, base_scale, |k| k.scale);
    (pos, quat, scale)
}

/// Evaluates Vec3 keyframe channel with Linear, Step, or Hermite CubicSpline interpolation.
pub fn eval_keyframe_vec3_sl(
    sorted: &[&Keyframe3D],
    t_wrapped: f32,
    fallback: Vec3,
    extract: impl Fn(&Keyframe3D) -> Option<[f32; 3]>,
) -> Vec3 {
    // If the earliest keyframe omits this channel, anchor it to `fallback` so partial keyframes
    // (e.g. `[{time_sec: 0}, {time_sec: 1, position: [0, 0.12, 0]}]`) interpolate cleanly from rest!
    let mut prev: Option<(&Keyframe3D, Vec3)> = sorted
        .first()
        .filter(|first| extract(first).is_none())
        .map(|&first| (first, fallback));
    for &kf in sorted {
        let Some(raw) = extract(kf) else {
            continue;
        };
        let v = Vec3::from_array(raw);
        if kf.time_sec >= t_wrapped {
            return match prev {
                None => v,
                Some((k0, v0)) => {
                    let dt = kf.time_sec - k0.time_sec;
                    if dt <= 1e-6 {
                        return v;
                    }
                    let u = k0.easing.apply(((t_wrapped - k0.time_sec) / dt).clamp(0.0, 1.0));
                    match k0.interpolation {
                        KeyframeInterpolation3D::Step => v0,
                        KeyframeInterpolation3D::CubicSpline => {
                            let ot = k0.out_tangent.map(Vec3::from_array).unwrap_or(Vec3::ZERO);
                            let it = kf.in_tangent.map(Vec3::from_array).unwrap_or(Vec3::ZERO);
                            Vec3::new(
                                eval_cubic_hermite(v0.x, ot.x, v.x, it.x, u, dt),
                                eval_cubic_hermite(v0.y, ot.y, v.y, it.y, u, dt),
                                eval_cubic_hermite(v0.z, ot.z, v.z, it.z, u, dt),
                            )
                        }
                        KeyframeInterpolation3D::Linear => v0.lerp(v, u),
                    }
                }
            };
        }
        prev = Some((kf, v));
    }
    prev.map(|(_, v)| v).unwrap_or(fallback)
}

/// Evaluates rotation keyframes using shortest-path quaternion SLERP (supports both `rotation_quat` and `rotation_deg`).
pub fn eval_keyframe_quat_slerp(
    sorted: &[&Keyframe3D],
    t_wrapped: f32,
    fallback_quat: [f32; 4],
) -> [f32; 4] {
    let extract_q = |kf: &Keyframe3D| -> Option<[f32; 4]> {
        if let Some(q) = kf.rotation_quat {
            Some(quat_normalize(q))
        } else {
            kf.rotation_deg
                .map(|r| Mat4::euler_deg_to_quat(Vec3::from_array(r)))
        }
    };

    let mut prev: Option<(&Keyframe3D, [f32; 4])> = sorted
        .first()
        .filter(|first| extract_q(first).is_none())
        .map(|&first| (first, fallback_quat));
    for &kf in sorted {
        let Some(q1) = extract_q(kf) else {
            continue;
        };
        if kf.time_sec >= t_wrapped {
            return match prev {
                None => q1,
                Some((k0, q0)) => {
                    let dt = kf.time_sec - k0.time_sec;
                    if dt <= 1e-6 {
                        return q1;
                    }
                    let u = k0.easing.apply(((t_wrapped - k0.time_sec) / dt).clamp(0.0, 1.0));
                    match k0.interpolation {
                        KeyframeInterpolation3D::Step => q0,
                        KeyframeInterpolation3D::Linear | KeyframeInterpolation3D::CubicSpline => {
                            quat_slerp(q0, q1, u)
                        }
                    }
                }
            };
        }
        prev = Some((kf, q1));
    }
    prev.map(|(_, q)| q).unwrap_or(fallback_quat)
}

/// Evaluates animated skeleton world matrices (`pose_world[i]`) at `time_sec`, applying
/// multi-clip `AnimationMixer` bone overrides and solving all `IkChain3D` constraints via FABRIK!
pub fn evaluate_skeleton_world_matrices(
    skel: &Skeleton3D,
    mixer: &MixerFrameState,
    time_sec: f32,
) -> Vec<Mat4> {
    let count = skel.bones.len().min(MAX_3D_BONES);
    if count == 0 {
        return Vec::new();
    }
    let mut pose_world = vec![Mat4::IDENTITY; count];

    for i in 0..count {
        let b = &skel.bones[i];
        let (mut pos, mut quat, mut scale) = eval_bone_keyframe_trs(b, time_sec);
        if let Some(ov) = mixer.transforms.get(&b.name) {
            if let Some(t_ov) = ov.translation {
                pos = t_ov;
            }
            if let Some(q_ov) = ov.rotation_quat {
                quat = q_ov;
            }
            if let Some(s_ov) = ov.scale {
                scale = s_ov;
            }
        }
        let local = Mat4::from_trs_quat_pivot(pos, quat, scale, Vec3::ZERO);
        pose_world[i] = match b.parent {
            Some(p) if p < i => pose_world[p].mul(local),
            _ => local,
        };
    }

    // Apply live FABRIK Inverse Kinematics chains
    for chain in &skel.ik_chains {
        let valid_indices: Vec<usize> = chain
            .bone_indices
            .iter()
            .copied()
            .filter(|&bi| bi < count)
            .collect();
        if valid_indices.len() < 2 {
            continue;
        }
        let target = if chain.target_keyframes.is_empty() {
            Vec3::from_array(chain.target)
        } else {
            let mut sorted: Vec<&Keyframe3D> = chain.target_keyframes.iter().collect();
            sorted.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
            let dur = sorted.last().map(|k| k.time_sec).unwrap_or(0.0);
            let tw = LoopMode3D::Loop.wrap(time_sec, dur);
            eval_keyframe_vec3_sl(&sorted, tw, Vec3::from_array(chain.target), |k| k.position)
        };

        let mut joint_positions: Vec<Vec3> = valid_indices
            .iter()
            .map(|&bi| pose_world[bi].transform_point(Vec3::ZERO))
            .collect();
        let orig_positions = joint_positions.clone();

        solve_fabrik_chain_3d(
            &mut joint_positions,
            target,
            chain.tolerance,
            usize::from(chain.iterations.clamp(1, 32)),
        );

        // Optional pole-vector bend alignment for middle joints (elbows / knees)
        if let Some(pole_arr) = chain.pole_target
            && joint_positions.len() >= 3
        {
            let root = joint_positions[0];
            let end = joint_positions[joint_positions.len() - 1];
            let axis = end.sub(root).normalize();
            let pole_vec = Vec3::from_array(pole_arr).sub(root);
            let pole_proj = pole_vec.sub(axis.scale(pole_vec.dot(axis)));
            if pole_proj.len_sq() > 1e-6 {
                let desired_dir = pole_proj.normalize();
                for j in 1..(joint_positions.len() - 1) {
                    let rel = joint_positions[j].sub(root);
                    let along = axis.scale(rel.dot(axis));
                    let perp = rel.sub(along);
                    let perp_len = perp.length();
                    if perp_len > 1e-5 {
                        joint_positions[j] = root.add(along).add(desired_dir.scale(perp_len));
                    }
                }
            }
        }

        // Convert solved joint positions back into bone world matrices preserving scale
        for idx in 0..valid_indices.len() {
            let bi = valid_indices[idx];
            let (_, orig_q, orig_s) = pose_world[bi].decompose_trs();
            let rot_q = if idx + 1 < valid_indices.len() {
                let old_dir = orig_positions[idx + 1].sub(orig_positions[idx]);
                let new_dir = joint_positions[idx + 1].sub(joint_positions[idx]);
                if old_dir.len_sq() > 1e-8 && new_dir.len_sq() > 1e-8 {
                    let delta_q = quat_from_unit_vectors(old_dir, new_dir);
                    quat_mul(delta_q, orig_q)
                } else {
                    orig_q
                }
            } else {
                orig_q
            };
            pose_world[bi] = Mat4::from_trs_quat_pivot(joint_positions[idx], rot_q, orig_s, Vec3::ZERO);
        }
    }

    pose_world
}

/// Evaluates animated skeleton skin matrices (`pose_world[i] * inv_bind[i]`), applying
/// multi-clip `AnimationMixer` bone overrides and solving all `IkChain3D` constraints via FABRIK!
pub fn evaluate_skeleton_skin_matrices(
    skel: &Skeleton3D,
    mixer: &MixerFrameState,
    time_sec: f32,
) -> Vec<Mat4> {
    let count = skel.bones.len().min(MAX_3D_BONES);
    if count == 0 {
        return Vec::new();
    }
    let (_rest_world, inv_bind) = compute_skeleton_bind_matrices(skel);
    let pose_world = evaluate_skeleton_world_matrices(skel, mixer, time_sec);
    (0..count)
        .map(|i| pose_world[i].mul(inv_bind[i]))
        .collect()
}

/// Evaluates parent-relative local `(translation, rotation_quat, scale)` per bone at `time_sec`
/// (including FABRIK IK solutions) for direct export to glTF 2.0 joint `animations[]` tracks!
pub fn evaluate_skeleton_local_poses(
    skel: &Skeleton3D,
    mixer: &MixerFrameState,
    time_sec: f32,
) -> Vec<(Vec3, [f32; 4], Vec3)> {
    let count = skel.bones.len().min(MAX_3D_BONES);
    if count == 0 {
        return Vec::new();
    }
    let pose_world = evaluate_skeleton_world_matrices(skel, mixer, time_sec);
    (0..count)
        .map(|i| {
            let local_m = match skel.bones[i].parent {
                Some(p) if p < count => pose_world[p]
                    .inverse()
                    .map(|inv_p| inv_p.mul(pose_world[i]))
                    .unwrap_or(pose_world[i]),
                _ => pose_world[i],
            };
            local_m.decompose_trs()
        })
        .collect()
}

/// Distance-to-segment helper for automatic bone weight binding.
fn point_to_segment_dist_sq(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b.sub(a);
    let len_sq = ab.len_sq();
    if len_sq <= 1e-8 {
        return p.sub(a).len_sq();
    }
    let t = (p.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a.add(ab.scale(t));
    p.sub(proj).len_sq()
}

/// Automatically computes smooth inverse-distance 4-bone Linear Blend Skinning weights for any
/// mesh bound to a `Skeleton3D` without manual weight-painting!
pub fn compute_automatic_bone_weights(mesh: &RawMesh, skel: &Skeleton3D) -> Vec<SkinVertexInfluence> {
    let b_count = skel.bones.len().min(MAX_3D_BONES);
    if b_count == 0 {
        return vec![SkinVertexInfluence::default(); mesh.vertices.len()];
    }
    let (rest_world, _) = compute_skeleton_bind_matrices(skel);
    let rest_pos: Vec<Vec3> = rest_world
        .iter()
        .map(|m| m.transform_point(Vec3::ZERO))
        .collect();

    // Build bone segments (parent -> child, or point for root)
    let segments: Vec<(Vec3, Vec3)> = (0..b_count)
        .map(|i| {
            let p = rest_pos[i];
            match skel.bones[i].parent {
                Some(par) if par < b_count => (rest_pos[par], p),
                _ => {
                    // Find first child if any to define root bone segment
                    let child = skel.bones.iter().position(|cb| cb.parent == Some(i));
                    match child {
                        Some(ci) if ci < b_count => (p, rest_pos[ci]),
                        _ => (p, p),
                    }
                }
            }
        })
        .collect();

    mesh.vertices
        .iter()
        .map(|v| {
            let mut scored: [(u16, f32); 4] = [(0, 0.0); 4];
            for (bi, &(sa, sb)) in segments.iter().enumerate() {
                let d2 = point_to_segment_dist_sq(v.pos, sa, sb);
                let w = 1.0 / (d2 + 0.015).powi(2);
                // Maintain top-4 weights without heap allocation
                let mut min_slot = 0usize;
                for s in 1..4 {
                    if scored[s].1 < scored[min_slot].1 {
                        min_slot = s;
                    }
                }
                if w > scored[min_slot].1 {
                    scored[min_slot] = (bi as u16, w);
                }
            }
            let sum: f32 = scored.iter().map(|(_, w)| *w).sum();
            let inv = if sum > 1e-8 { 1.0 / sum } else { 0.0 };
            SkinVertexInfluence {
                joints: [scored[0].0, scored[1].0, scored[2].0, scored[3].0],
                weights: [
                    scored[0].1 * inv,
                    scored[1].1 * inv,
                    scored[2].1 * inv,
                    scored[3].1 * inv,
                ],
            }
        })
        .collect()
}

/// Applies exact 4-bone Linear Blend Skinning (LBS) in-place to `mesh` using `skin_matrices`.
pub fn apply_linear_blend_skinning(
    mesh: &mut RawMesh,
    influences: &[SkinVertexInfluence],
    skin_matrices: &[Mat4],
) {
    if skin_matrices.is_empty() || influences.len() != mesh.vertices.len() {
        return;
    }
    for (v, inf) in mesh.vertices.iter_mut().zip(influences.iter()) {
        let mut p_acc = Vec3::ZERO;
        let mut n_acc = Vec3::ZERO;
        let mut w_sum = 0.0_f32;
        for slot in 0..4 {
            let w = inf.weights[slot];
            if w <= 1e-6 {
                continue;
            }
            let ji = usize::from(inf.joints[slot]);
            if let Some(&sm) = skin_matrices.get(ji) {
                p_acc = p_acc.add(sm.transform_point(v.pos).scale(w));
                n_acc = n_acc.add(sm.transform_normal(v.normal).scale(w));
                w_sum += w;
            }
        }
        if w_sum > 1e-5 {
            let inv = 1.0 / w_sum;
            v.pos = p_acc.scale(inv);
            if n_acc.len_sq() > 1e-8 {
                v.normal = n_acc.normalize();
            }
        }
    }
}

// ============================================================================
// Morph Targets / Blend Shapes (`MorphTarget3D`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MorphTarget3D {
    pub name: String,
    /// Per-vertex position offsets (`len == mesh.vertices.len()`, or empty for procedural `uniform_scale` fallback).
    #[serde(default)]
    pub position_deltas: Vec<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_deltas: Option<Vec<[f32; 3]>>,
    /// Optional uniform delta offset applied to all vertices when `position_deltas` is empty (DSL ergonomic shorthand).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uniform_scale_delta: Option<[f32; 3]>,
    #[serde(default)]
    pub weight: f32,
}

/// Deforms `mesh` in-place by accumulating weighted position and normal morph target deltas.
pub fn apply_morph_targets(
    mesh: &mut RawMesh,
    targets: &[MorphTarget3D],
    weight_overrides: Option<&[f32]>,
) {
    if targets.is_empty() {
        return;
    }
    let count = targets.len().min(MAX_3D_MORPH_TARGETS);
    let mut needs_normal_recompute = false;

    for (ti, target) in targets[..count].iter().enumerate() {
        let w = weight_overrides
            .and_then(|ov| ov.get(ti).copied())
            .unwrap_or(target.weight);
        if w.abs() <= 1e-6 {
            continue;
        }
        if !target.position_deltas.is_empty() {
            let n = mesh.vertices.len().min(target.position_deltas.len());
            for i in 0..n {
                let dp = Vec3::from_array(target.position_deltas[i]);
                mesh.vertices[i].pos = mesh.vertices[i].pos.add(dp.scale(w));
            }
            if let Some(ref nds) = target.normal_deltas {
                let nn = mesh.vertices.len().min(nds.len());
                for i in 0..nn {
                    let dn = Vec3::from_array(nds[i]);
                    mesh.vertices[i].normal =
                        mesh.vertices[i].normal.add(dn.scale(w)).normalize();
                }
            } else {
                needs_normal_recompute = true;
            }
        } else if let Some(sd) = target.uniform_scale_delta {
            for v in &mut mesh.vertices {
                v.pos = Vec3::new(
                    v.pos.x * (1.0 + sd[0] * w),
                    v.pos.y * (1.0 + sd[1] * w),
                    v.pos.z * (1.0 + sd[2] * w),
                );
            }
            needs_normal_recompute = true;
        }
    }

    if needs_normal_recompute {
        mesh.recompute_smooth_normals();
    }
}
