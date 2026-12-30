//! FilmCraft-inspired Non-Destructive Multitrack NLE Edit Algebra & OpenTimelineIO (`.otio`) Importer.
//!
//! Supports multi-lane video tracks (`V1` base + `V2/V3..V8` overlay/PiP/blended lanes),
//! non-destructive timeline mutations (`RazorSplit`, `RippleDelete`, `LiftDelete`, `TrimIn`,
//! `TrimOut`, `RollEdit`, `SlipEdit`, `SlideEdit`, `SpeedRamp`, `Reorder`, `InsertClip`),
//! and lossless round-trip `.otio` (`Timeline.1`) import back into `NleEditSpec`.

use crate::constants::DEFAULT_SCENE_DURATION_SEC;
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle::{NleClip, NleColorGrade, NleEditSpec, NleOverlay, NleTransitionKind};
use crate::nle_ops::MAX_MULTITRACK_LANES;
use crate::photo_ops::BlendMode;
use crate::timeline::CaptionCue;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MIN_CLIP_DUR_SEC: f64 = 0.05;

/// Additional composited video lane (`V2`, `V3`, ...) rendered above `V1` (`spec.clips`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NleVideoTrack {
    #[serde(default = "default_track_id")]
    pub id: String,
    #[serde(default)]
    pub clips: Vec<NleClip>,
    #[serde(default = "default_track_opacity")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_true")]
    pub visible: bool,
}

fn default_track_id() -> String {
    "V2".into()
}

const fn default_track_opacity() -> f32 {
    1.0
}

const fn default_true() -> bool {
    true
}

impl Default for NleVideoTrack {
    fn default() -> Self {
        Self {
            id: default_track_id(),
            clips: Vec::new(),
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            muted: false,
            visible: true,
        }
    }
}

/// Declarative non-destructive NLE timeline edit operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum NleEditOp {
    /// Splits the clip covering timeline timestamp `at_sec` on `track_idx` (`0` = `V1`, `1..` = `tracks[i-1]`).
    RazorSplit {
        #[serde(default)]
        track_idx: usize,
        at_sec: f64,
    },
    /// Removes `clip_idx` and ripples downstream clips left to close the gap.
    RippleDelete {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
    },
    /// Removes `clip_idx` while keeping downstream upper-track clips anchored in place.
    LiftDelete {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
    },
    /// Adjusts a clip's in-point (`delta_sec > 0` trims head shorter, `< 0` extends earlier if source allows).
    TrimIn {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        delta_sec: f64,
        #[serde(default = "default_true")]
        ripple: bool,
    },
    /// Adjusts a clip's out-point (`delta_sec > 0` extends tail, `< 0` trims tail shorter).
    TrimOut {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        delta_sec: f64,
        #[serde(default = "default_true")]
        ripple: bool,
    },
    /// FilmCraft Roll Edit: shifts the boundary between `cut_idx - 1` and `cut_idx` by `delta_sec`
    /// while preserving total timeline duration.
    RollEdit {
        #[serde(default)]
        track_idx: usize,
        cut_idx: usize,
        delta_sec: f64,
    },
    /// FilmCraft Slip Edit: slides the source media in/out window by `delta_sec` inside a fixed timeline slot.
    SlipEdit {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        delta_sec: f64,
    },
    /// FilmCraft Slide Edit: shifts `clip_idx` by `delta_sec`, trimming left/right neighbors symmetrically.
    SlideEdit {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        delta_sec: f64,
    },
    /// Updates playback speed (`0.25..=4.0`) on `clip_idx`.
    SpeedRamp {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        speed: f32,
    },
    /// Sets incoming transition kind & duration on `clip_idx`.
    SetTransition {
        #[serde(default)]
        track_idx: usize,
        clip_idx: usize,
        transition_in: NleTransitionKind,
        #[serde(default)]
        transition_sec: Option<f32>,
    },
    /// Inserts or appends a clip onto `track_idx` (creating upper track lanes up to `MAX_MULTITRACK_LANES`).
    InsertClip {
        #[serde(default)]
        track_idx: usize,
        #[serde(default)]
        index: Option<usize>,
        clip: NleClip,
    },
    /// Reorders clips on `track_idx` according to permutation `order`.
    ReorderClips {
        #[serde(default)]
        track_idx: usize,
        order: Vec<usize>,
    },
    /// Sets clip-level grade (when `clip_idx` is `Some`) or master timeline grade (when `None`).
    SetGrade {
        #[serde(default)]
        track_idx: usize,
        #[serde(default)]
        clip_idx: Option<usize>,
        grade: Option<NleColorGrade>,
    },
    /// Adds a burned caption cue onto the NLE timeline.
    AddCaption { cue: CaptionCue },
    /// Clears all NLE timeline captions.
    ClearCaptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NleEditReceipt {
    pub ops_applied: usize,
    pub track_count: usize,
    pub v1_clip_count: usize,
    pub estimated_duration_sec: f64,
}

fn clip_source_span(clip: &NleClip) -> (f64, f64) {
    let start = clip.start_sec.unwrap_or(0.0).max(0.0);
    let dur = if let Some(d) = clip.duration_sec {
        d.max(MIN_CLIP_DUR_SEC)
    } else if let Some(end) = clip.end_sec
        && end > start + MIN_CLIP_DUR_SEC
    {
        end - start
    } else {
        f64::from(DEFAULT_SCENE_DURATION_SEC)
    };
    (start, dur)
}

fn clip_timeline_duration(clip: &NleClip) -> f64 {
    let (_, src_dur) = clip_source_span(clip);
    let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
    (src_dur / spd).max(MIN_CLIP_DUR_SEC)
}

fn set_clip_source_span(clip: &mut NleClip, start: f64, src_dur: f64) {
    let s = start.max(0.0);
    let d = src_dur.max(MIN_CLIP_DUR_SEC);
    clip.start_sec = Some(s);
    clip.end_sec = Some(s + d);
    clip.duration_sec = Some(d);
}

fn track_clips_mut(spec: &mut NleEditSpec, track_idx: usize) -> ZStudioResult<&mut Vec<NleClip>> {
    if track_idx == 0 {
        Ok(&mut spec.clips)
    } else {
        let lane = track_idx - 1;
        let track_len = spec.tracks.len();
        spec.tracks.get_mut(lane).map(|t| &mut t.clips).ok_or_else(|| {
            ZStudioError::invalid_arg(
                format!("NLE track_idx {track_idx} does not exist"),
                format!("Valid track indices: 0 (V1) through {track_len} (tracks)."),
            )
        })
    }
}

/// Atomically applies ordered non-destructive `NleEditOp`s onto `spec`.
pub fn apply_nle_edit_ops(
    spec: &mut NleEditSpec,
    ops: &[NleEditOp],
) -> ZStudioResult<NleEditReceipt> {
    let mut working = spec.clone();
    for op in ops {
        apply_single_nle_op(&mut working, op)?;
    }
    *spec = working;
    Ok(NleEditReceipt {
        ops_applied: ops.len(),
        track_count: 1 + spec.tracks.len(),
        v1_clip_count: spec.clips.len(),
        estimated_duration_sec: spec.estimate_duration_sec(),
    })
}

fn apply_single_nle_op(spec: &mut NleEditSpec, op: &NleEditOp) -> ZStudioResult<()> {
    match op {
        NleEditOp::RazorSplit { track_idx, at_sec } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let target = at_sec.max(0.0);
            let mut cursor = 0.0_f64;
            let mut split_pos = None;
            for (i, clip) in clips.iter().enumerate() {
                let c_start = if *track_idx > 0 {
                    clip.timeline_start_sec.unwrap_or(cursor)
                } else {
                    cursor
                };
                let c_dur = clip_timeline_duration(clip);
                let c_end = c_start + c_dur;
                if target > c_start + MIN_CLIP_DUR_SEC && target < c_end - MIN_CLIP_DUR_SEC {
                    split_pos = Some((i, target - c_start, c_start));
                    break;
                }
                cursor = c_end;
            }
            let Some((idx, local_tl_offset, clip_tl_start)) = split_pos else {
                return Err(ZStudioError::invalid_arg(
                    format!("no splittable clip covers timeline timestamp {target:.3}s on track {track_idx}"),
                    "Choose `at_sec` strictly inside an existing clip's timeline span.",
                ));
            };
            let orig = &clips[idx];
            let (src_start, src_dur) = clip_source_span(orig);
            let spd = f64::from(orig.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let max_split = (src_dur - MIN_CLIP_DUR_SEC).max(MIN_CLIP_DUR_SEC);
            let split_src_dur = (local_tl_offset * spd).clamp(MIN_CLIP_DUR_SEC, max_split);
            let right_src_dur = (src_dur - split_src_dur).max(MIN_CLIP_DUR_SEC);

            let mut left = orig.clone();
            set_clip_source_span(&mut left, src_start, split_src_dur);
            let mut right = orig.clone();
            right.transition_in = NleTransitionKind::Cut;
            right.transition_sec = None;
            set_clip_source_span(&mut right, src_start + split_src_dur, right_src_dur);
            if *track_idx > 0 {
                right.timeline_start_sec = Some(clip_tl_start + local_tl_offset);
            }
            clips[idx] = left;
            clips.insert(idx + 1, right);
            Ok(())
        }
        NleEditOp::RippleDelete {
            track_idx,
            clip_idx,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            if *clip_idx >= clips.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                ));
            }
            let removed = clips.remove(*clip_idx);
            let shift = clip_timeline_duration(&removed);
            if *track_idx > 0 {
                for c in clips.iter_mut().skip(*clip_idx) {
                    if let Some(ts) = c.timeline_start_sec {
                        c.timeline_start_sec = Some((ts - shift).max(0.0));
                    }
                }
            }
            Ok(())
        }
        NleEditOp::LiftDelete {
            track_idx,
            clip_idx,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            if *clip_idx >= clips.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                ));
            }
            let removed_dur = clip_timeline_duration(&clips[*clip_idx]);
            clips.remove(*clip_idx);
            // Preserve downstream timing on upper tracks without shifting them left;
            // on V1 shift next clip's explicit timeline marker if present.
            if *track_idx == 0
                && let Some(next) = clips.get_mut(*clip_idx)
                && let Some(ts) = next.timeline_start_sec
            {
                next.timeline_start_sec = Some(ts + removed_dur);
            }
            Ok(())
        }
        NleEditOp::TrimIn {
            track_idx,
            clip_idx,
            delta_sec,
            ripple,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let clip = clips.get_mut(*clip_idx).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                )
            })?;
            let (s, d) = clip_source_span(clip);
            let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let clamped_delta = (*delta_sec).clamp(-s, d - MIN_CLIP_DUR_SEC);
            set_clip_source_span(clip, s + clamped_delta, d - clamped_delta);
            if !*ripple && *track_idx > 0 {
                let tl_shift = clamped_delta / spd;
                let cur = clip.timeline_start_sec.unwrap_or(0.0);
                clip.timeline_start_sec = Some((cur + tl_shift).max(0.0));
            }
            Ok(())
        }
        NleEditOp::TrimOut {
            track_idx,
            clip_idx,
            delta_sec,
            ripple,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let clip = clips.get_mut(*clip_idx).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                )
            })?;
            let (s, d) = clip_source_span(clip);
            let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let new_d = (d + *delta_sec).max(MIN_CLIP_DUR_SEC);
            let tl_delta = (new_d - d) / spd;
            set_clip_source_span(clip, s, new_d);
            if *ripple && *track_idx > 0 {
                for c in clips.iter_mut().skip(*clip_idx + 1) {
                    if let Some(ts) = c.timeline_start_sec {
                        c.timeline_start_sec = Some((ts + tl_delta).max(0.0));
                    }
                }
            }
            Ok(())
        }
        NleEditOp::RollEdit {
            track_idx,
            cut_idx,
            delta_sec,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            if *cut_idx == 0 || *cut_idx >= clips.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("roll cut_idx {cut_idx} requires adjacent clips (1..{})", clips.len()),
                    "Provide `cut_idx >= 1` pointing to the right-hand clip of the edit cut.",
                ));
            }
            let (ls, ld) = clip_source_span(&clips[*cut_idx - 1]);
            let (rs, rd) = clip_source_span(&clips[*cut_idx]);
            let l_spd = f64::from(clips[*cut_idx - 1].speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let r_spd = f64::from(clips[*cut_idx].speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let max_left_trim = ((ld / l_spd) - MIN_CLIP_DUR_SEC).max(0.0);
            let max_right_trim = ((rd / r_spd) - MIN_CLIP_DUR_SEC).max(0.0);
            let max_right_extend = (rs / r_spd).max(0.0);
            let lo = -max_left_trim.min(max_right_extend);
            let hi = max_right_trim.max(lo);
            let tl_delta = (*delta_sec).clamp(lo, hi);

            set_clip_source_span(&mut clips[*cut_idx - 1], ls, ld + tl_delta * l_spd);
            set_clip_source_span(
                &mut clips[*cut_idx],
                rs + tl_delta * r_spd,
                rd - tl_delta * r_spd,
            );
            if *track_idx > 0
                && let Some(ts) = clips[*cut_idx].timeline_start_sec
            {
                clips[*cut_idx].timeline_start_sec = Some((ts + tl_delta).max(0.0));
            }
            Ok(())
        }
        NleEditOp::SlipEdit {
            track_idx,
            clip_idx,
            delta_sec,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let clip = clips.get_mut(*clip_idx).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                )
            })?;
            let (s, d) = clip_source_span(clip);
            let new_s = (s + *delta_sec).max(0.0);
            set_clip_source_span(clip, new_s, d);
            Ok(())
        }
        NleEditOp::SlideEdit {
            track_idx,
            clip_idx,
            delta_sec,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            if *clip_idx == 0 || *clip_idx + 1 >= clips.len() {
                return Err(ZStudioError::invalid_arg(
                    format!("slide clip_idx {clip_idx} requires both a left and right neighbor"),
                    "Choose a middle clip (`1 <= clip_idx < clips.len() - 1`).",
                ));
            }
            let (ls, ld) = clip_source_span(&clips[*clip_idx - 1]);
            let (rs, rd) = clip_source_span(&clips[*clip_idx + 1]);
            let l_spd = f64::from(clips[*clip_idx - 1].speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let r_spd = f64::from(clips[*clip_idx + 1].speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let min_delta = -((ld / l_spd) - MIN_CLIP_DUR_SEC).max(0.0).min((rs / r_spd).max(0.0));
            let max_delta = ((rd / r_spd) - MIN_CLIP_DUR_SEC).max(0.0).max(min_delta);
            let tl_delta = (*delta_sec).clamp(min_delta, max_delta);

            set_clip_source_span(&mut clips[*clip_idx - 1], ls, ld + tl_delta * l_spd);
            set_clip_source_span(
                &mut clips[*clip_idx + 1],
                rs + tl_delta * r_spd,
                rd - tl_delta * r_spd,
            );
            if *track_idx > 0 {
                if let Some(ts) = clips[*clip_idx].timeline_start_sec {
                    clips[*clip_idx].timeline_start_sec = Some((ts + tl_delta).max(0.0));
                }
                if let Some(ts) = clips[*clip_idx + 1].timeline_start_sec {
                    clips[*clip_idx + 1].timeline_start_sec = Some((ts + tl_delta).max(0.0));
                }
            }
            Ok(())
        }
        NleEditOp::SpeedRamp {
            track_idx,
            clip_idx,
            speed,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let clip = clips.get_mut(*clip_idx).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                )
            })?;
            clip.speed = Some(speed.clamp(0.25, 4.0));
            Ok(())
        }
        NleEditOp::SetTransition {
            track_idx,
            clip_idx,
            transition_in,
            transition_sec,
        } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            let clip = clips.get_mut(*clip_idx).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("clip_idx {clip_idx} out of bounds on track {track_idx}"),
                    "Use a valid zero-based clip index.",
                )
            })?;
            clip.transition_in = *transition_in;
            if let Some(ts) = transition_sec {
                clip.transition_sec = Some(ts.clamp(0.05, 2.0));
            }
            Ok(())
        }
        NleEditOp::InsertClip {
            track_idx,
            index,
            clip,
        } => {
            if *track_idx >= MAX_MULTITRACK_LANES {
                return Err(ZStudioError::SceneLimit {
                    message: format!(
                        "track_idx {track_idx} exceeds max {MAX_MULTITRACK_LANES} video lanes"
                    ),
                });
            }
            while *track_idx > spec.tracks.len() {
                let lane_num = spec.tracks.len() + 2;
                spec.tracks.push(NleVideoTrack {
                    id: format!("V{lane_num}"),
                    ..Default::default()
                });
            }
            let clips = track_clips_mut(spec, *track_idx)?;
            let pos = index.unwrap_or(clips.len()).min(clips.len());
            clips.insert(pos, clip.clone());
            Ok(())
        }
        NleEditOp::ReorderClips { track_idx, order } => {
            let clips = track_clips_mut(spec, *track_idx)?;
            if order.len() != clips.len() {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "`order` length ({}) must match clip count ({})",
                        order.len(),
                        clips.len()
                    ),
                    "Provide a permutation containing every clip index once.",
                ));
            }
            let mut seen = vec![false; clips.len()];
            for &idx in order {
                if idx >= clips.len() || seen[idx] {
                    return Err(ZStudioError::invalid_arg(
                        format!("invalid permutation index {idx} in `order`"),
                        "Each clip index `0..len` must appear exactly once.",
                    ));
                }
                seen[idx] = true;
            }
            let reordered: Vec<NleClip> = order.iter().map(|&i| clips[i].clone()).collect();
            *clips = reordered;
            Ok(())
        }
        NleEditOp::SetGrade {
            track_idx,
            clip_idx,
            grade,
        } => {
            if let Some(ci) = clip_idx {
                let clips = track_clips_mut(spec, *track_idx)?;
                let clip = clips.get_mut(*ci).ok_or_else(|| {
                    ZStudioError::invalid_arg(
                        format!("clip_idx {ci} out of bounds on track {track_idx}"),
                        "Use a valid zero-based clip index.",
                    )
                })?;
                clip.grade = grade.clone();
            } else {
                spec.grade = grade.clone();
            }
            Ok(())
        }
        NleEditOp::AddCaption { cue } => {
            spec.captions.push(cue.clone());
            Ok(())
        }
        NleEditOp::ClearCaptions => {
            spec.captions.clear();
            Ok(())
        }
    }
}

// ── Bidirectional OpenTimelineIO (`Timeline.1` `.otio`) Importer ─────────────

fn parse_otio_rational_sec(val: Option<&Value>) -> Option<f64> {
    let obj = val?.as_object()?;
    let value = obj.get("value")?.as_f64()?;
    let rate = obj.get("rate")?.as_f64()?;
    if rate > 0.0 && value.is_finite() {
        Some(value / rate)
    } else {
        None
    }
}

fn parse_otio_time_range(val: Option<&Value>) -> Option<(f64, f64, f64)> {
    let obj = val?.as_object()?;
    let start_obj = obj.get("start_time")?;
    let dur_obj = obj.get("duration")?;
    let rate = dur_obj
        .get("rate")
        .or_else(|| start_obj.get("rate"))
        .and_then(Value::as_f64)
        .filter(|r| *r > 0.0)
        .unwrap_or(24.0);
    let start_sec = parse_otio_rational_sec(Some(start_obj)).unwrap_or(0.0);
    let dur_sec = parse_otio_rational_sec(Some(dur_obj)).unwrap_or(0.0);
    Some((start_sec, dur_sec, rate))
}

fn parse_otio_transition(item: &Value) -> (NleTransitionKind, f32) {
    let kind = item
        .get("metadata")
        .and_then(|m| m.get("zenko_transition"))
        .and_then(|v| serde_json::from_value::<NleTransitionKind>(v.clone()).ok())
        .unwrap_or_else(|| {
            match item
                .get("transition_type")
                .and_then(Value::as_str)
                .unwrap_or("")
            {
                "SMPTE_Dissolve" => NleTransitionKind::Crossfade,
                "Cut" => NleTransitionKind::Cut,
                _ => NleTransitionKind::Crossfade,
            }
        });
    let in_s = parse_otio_rational_sec(item.get("in_offset")).unwrap_or(0.2);
    let out_s = parse_otio_rational_sec(item.get("out_offset")).unwrap_or(0.2);
    (kind, ((in_s + out_s) as f32).clamp(0.05, 2.0))
}

/// Imports an OpenTimelineIO (`Timeline.1` `.otio`) JSON string cleanly into a multi-track `NleEditSpec`.
pub fn import_otio_to_nle_spec(otio_json: &str) -> ZStudioResult<NleEditSpec> {
    let root: Value = serde_json::from_str(otio_json).map_err(|e| {
        ZStudioError::invalid_arg(
            format!("invalid `.otio` JSON document: {e}"),
            "Provide a valid OpenTimelineIO `Timeline.1` JSON file.",
        )
    })?;
    let title = root
        .get("name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let mut detected_fps: Option<u16> = root
        .get("global_start_time")
        .and_then(|g| g.get("rate"))
        .and_then(Value::as_f64)
        .map(|r| r.round().clamp(1.0, 60.0) as u16);
    let master_grade: Option<NleColorGrade> = root
        .get("metadata")
        .and_then(|m| m.get("master_grade"))
        .and_then(|g| serde_json::from_value(g.clone()).ok());

    let tracks_arr = root
        .get("tracks")
        .and_then(|t| t.get("children"))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ZStudioError::invalid_arg(
                "`.otio` document is missing `tracks.children` array",
                "Export from Zenko ZStudio, DaVinci Resolve, Premiere, or Kdenlive as OTIO `Timeline.1`.",
            )
        })?;

    let mut v1_clips = Vec::new();
    let mut upper_tracks = Vec::new();
    let mut overlays = Vec::new();
    let mut captions = Vec::new();
    let mut video_lane_idx = 0usize;

    for track in tracks_arr {
        let track_kind = track
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("Video");
        if !track_kind.eq_ignore_ascii_case("Video") {
            continue;
        }
        let track_name = track
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("V1")
            .to_string();

        // Collect caption markers from track
        if let Some(markers) = track.get("markers").and_then(Value::as_array) {
            for mk in markers {
                let text = mk.get("name").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty()
                    && let Some((s, d, _)) = parse_otio_time_range(mk.get("marked_range"))
                {
                    captions.push(CaptionCue {
                        start_sec: s as f32,
                        end_sec: (s + d.max(0.1)) as f32,
                        text: text.to_string(),
                    });
                }
            }
        }

        let Some(children) = track.get("children").and_then(Value::as_array) else {
            continue;
        };

        let mut lane_clips = Vec::new();
        let mut pending_transition: Option<(NleTransitionKind, f32)> = None;
        let mut cursor_sec = 0.0_f64;

        for item in children {
            let schema = item
                .get("OTIO_SCHEMA")
                .and_then(Value::as_str)
                .unwrap_or("");
            if schema.starts_with("Transition.") {
                pending_transition = Some(parse_otio_transition(item));
                continue;
            }
            if schema.starts_with("Gap.") {
                if let Some((_, d, r)) = parse_otio_time_range(item.get("source_range")) {
                    cursor_sec += d.max(0.0);
                    if detected_fps.is_none() {
                        detected_fps = Some(r.round().clamp(1.0, 60.0) as u16);
                    }
                }
                continue;
            }
            if !schema.starts_with("Clip.") {
                continue;
            }
            let target_url = item
                .get("media_reference")
                .and_then(|mr| mr.get("target_url"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if target_url.is_empty() {
                continue;
            }
            let (src_start, src_dur, rate) =
                parse_otio_time_range(item.get("source_range")).unwrap_or((
                    0.0,
                    f64::from(DEFAULT_SCENE_DURATION_SEC),
                    24.0,
                ));
            if detected_fps.is_none() {
                detected_fps = Some(rate.round().clamp(1.0, 60.0) as u16);
            }

            let speed = item
                .get("effects")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter().find_map(|ef| {
                        let es = ef.get("OTIO_SCHEMA").and_then(Value::as_str).unwrap_or("");
                        if es.starts_with("LinearTimeWarp.") {
                            ef.get("time_scalar").and_then(Value::as_f64)
                        } else {
                            None
                        }
                    })
                })
                .map(|s| (s as f32).clamp(0.25, 4.0));

            let meta = item.get("metadata");
            let mute = meta
                .and_then(|m| m.get("mute"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let volume_db = meta
                .and_then(|m| m.get("volume_db"))
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let grade: Option<NleColorGrade> = meta
                .and_then(|m| m.get("grade"))
                .and_then(|g| serde_json::from_value(g.clone()).ok());
            let x = meta.and_then(|m| m.get("x")).and_then(Value::as_i64).map(|v| v as i32);
            let y = meta.and_then(|m| m.get("y")).and_then(Value::as_i64).map(|v| v as i32);
            let opacity = meta
                .and_then(|m| m.get("opacity"))
                .and_then(Value::as_f64)
                .map(|v| v as f32);

            let (trans_in, trans_sec) = pending_transition
                .take()
                .map_or((NleTransitionKind::Cut, None), |(k, d)| (k, Some(d)));

            // Collect clip-local markers as timeline captions
            if let Some(markers) = item.get("markers").and_then(Value::as_array) {
                for mk in markers {
                    let text = mk.get("name").and_then(Value::as_str).unwrap_or("").trim();
                    if !text.is_empty()
                        && let Some((ms, md, _)) = parse_otio_time_range(mk.get("marked_range"))
                    {
                        captions.push(CaptionCue {
                            start_sec: (cursor_sec + ms) as f32,
                            end_sec: (cursor_sec + ms + md.max(0.1)) as f32,
                            text: text.to_string(),
                        });
                    }
                }
            }

            let eff_dur = (src_dur / f64::from(speed.unwrap_or(1.0))).max(MIN_CLIP_DUR_SEC);
            if track_name == "V2_Overlays" && !target_url.starts_with("zstudio://") {
                overlays.push(NleOverlay {
                    path: Some(target_url.to_string()),
                    canvas: None,
                    x: x.unwrap_or(0),
                    y: y.unwrap_or(0),
                    width: None,
                    height: None,
                    start_sec: Some(cursor_sec),
                    end_sec: Some(cursor_sec + eff_dur),
                    opacity,
                });
            } else {
                lane_clips.push(NleClip {
                    path: target_url.to_string(),
                    label: item.get("name").and_then(Value::as_str).map(ToOwned::to_owned),
                    start_sec: Some(src_start),
                    end_sec: Some(src_start + src_dur),
                    duration_sec: Some(src_dur),
                    speed,
                    mute,
                    volume_db,
                    transition_in: trans_in,
                    transition_sec: trans_sec,
                    timeline_start_sec: if video_lane_idx > 0 {
                        Some(cursor_sec)
                    } else {
                        None
                    },
                    x,
                    y,
                    opacity,
                    grade,
                    ..Default::default()
                });
            }
            cursor_sec += eff_dur;
        }

        if video_lane_idx == 0 {
            v1_clips = lane_clips;
        } else if !lane_clips.is_empty() && upper_tracks.len() + 1 < MAX_MULTITRACK_LANES {
            upper_tracks.push(NleVideoTrack {
                id: track_name,
                clips: lane_clips,
                ..Default::default()
            });
        }
        video_lane_idx += 1;
    }

    Ok(NleEditSpec {
        title,
        fps: detected_fps,
        clips: v1_clips,
        tracks: upper_tracks,
        overlays,
        grade: master_grade,
        captions,
        ..Default::default()
    })
}
