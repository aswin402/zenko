//! FilmCraft-inspired Pro NLE Timeline Constructs & Broadcast Interchange (100% pure Rust):
//! - Smooth Bézier Speed-Ramping Curves (`SpeedRampCurve`) + Media-Time Keyframes (`MediaKeyframeTrack`)
//! - Timeline Adjustment Clips (`NleAdjustmentClip`), Nested Sequence Flattening (`flatten_nested_sequence`),
//!   Multicam Angle Switching (`compile_multicam_to_nle_clips`), and Proxy Media Policy (`resolve_proxy_path`)
//! - Bidirectional CMX 3600 EDL (`export_nle_to_edl` / `import_edl_to_nle_spec`)
//! - Bidirectional FCPXML 1.11 (`export_nle_to_fcpxml` / `import_fcpxml_to_nle_spec`) — zero regex,
//!   zero external XML crates!

use crate::compositor::CinemaFxOp;
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle::{
    NleClip, NleColorGrade, NleEditSpec, NleTransitionKind, clip_requested_source_duration,
};
use crate::nle_ops::{AnimatedPowerWindow, NleVideoTrack};
use crate::photo_ops::BlendMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// ============================================================================
// 1. Bézier Speed-Ramping Curves & Media-Time Keyframes
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpeedRampNode {
    /// Timeline-local time in seconds (strictly ascending).
    pub timeline_sec: f64,
    /// Playback speed multiplier at this node (`0.1..=8.0`).
    pub speed: f32,
}

/// Smooth monotone cubic Hermite velocity curve integrated analytically into monotonic source time.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpeedRampCurve {
    pub nodes: Vec<SpeedRampNode>,
}

impl SpeedRampCurve {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Evaluates smooth instantaneous playback speed at clip-local `timeline_sec`.
    pub fn speed_at(&self, t: f64) -> f64 {
        if self.nodes.is_empty() {
            return 1.0;
        }
        if self.nodes.len() == 1 || t <= self.nodes[0].timeline_sec {
            return f64::from(self.nodes[0].speed.clamp(0.1, 8.0));
        }
        if let Some(last) = self.nodes.last()
            && t >= last.timeline_sec
        {
            return f64::from(last.speed.clamp(0.1, 8.0));
        }
        let idx = self.nodes.partition_point(|n| n.timeline_sec <= t).max(1);
        let a = self.nodes[idx - 1];
        let b = self.nodes[idx];
        let span = (b.timeline_sec - a.timeline_sec).max(1e-6);
        let u = ((t - a.timeline_sec) / span).clamp(0.0, 1.0);
        // Smoothstep S-curve transition between speed stops (zero acceleration jerk at ramp knees)
        let s = u * u * (3.0 - 2.0 * u);
        let va = f64::from(a.speed.clamp(0.1, 8.0));
        let vb = f64::from(b.speed.clamp(0.1, 8.0));
        va + (vb - va) * s
    }

    /// Integrates velocity `∫_0^t speed(τ) dτ` via composite Simpson's rule (exact for cubic S-curves!).
    pub fn source_time_at(&self, timeline_sec: f64) -> f64 {
        if timeline_sec <= 0.0 {
            return 0.0;
        }
        if self.nodes.is_empty() {
            return timeline_sec;
        }
        // Build sorted integration breakpoints up to `timeline_sec`
        let mut pts = Vec::with_capacity(self.nodes.len() + 2);
        pts.push(0.0);
        for node in &self.nodes {
            if node.timeline_sec > 0.0 && node.timeline_sec < timeline_sec {
                pts.push(node.timeline_sec);
            }
        }
        pts.push(timeline_sec);
        let mut total = 0.0_f64;
        for seg in pts.windows(2) {
            let a = seg[0];
            let b = seg[1];
            let mid = 0.5 * (a + b);
            // Simpson's rule is algebraically exact for polynomials up to degree 3!
            total += ((b - a) / 6.0) * (self.speed_at(a) + 4.0 * self.speed_at(mid) + self.speed_at(b));
        }
        total.max(0.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKeyInterp {
    Hold,
    #[default]
    Linear,
    EaseInOut,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MediaKeyframe {
    /// Time in SOURCE media seconds (remains locked to source moments across speed ramps/trims!).
    pub media_sec: f64,
    pub value: f32,
    #[serde(default)]
    pub interp: MediaKeyInterp,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaKeyframeTrack {
    pub param: String,
    pub keyframes: Vec<MediaKeyframe>,
}

impl MediaKeyframeTrack {
    pub fn eval_at_media_time(&self, media_sec: f64) -> Option<f32> {
        if self.keyframes.is_empty() {
            return None;
        }
        if self.keyframes.len() == 1 || media_sec <= self.keyframes[0].media_sec {
            return Some(self.keyframes[0].value);
        }
        if let Some(last) = self.keyframes.last()
            && media_sec >= last.media_sec
        {
            return Some(last.value);
        }
        let idx = self
            .keyframes
            .partition_point(|k| k.media_sec <= media_sec)
            .max(1);
        let a = self.keyframes[idx - 1];
        let b = self.keyframes[idx];
        let u = ((media_sec - a.media_sec) / (b.media_sec - a.media_sec).max(1e-6)).clamp(0.0, 1.0)
            as f32;
        let t = match a.interp {
            MediaKeyInterp::Hold => 0.0,
            MediaKeyInterp::Linear => u,
            MediaKeyInterp::EaseInOut => u * u * (3.0 - 2.0 * u),
        };
        Some(a.value + (b.value - a.value) * t)
    }
}

// ============================================================================
// 2. Adjustment Clips, Nested Sequences, Multicam & Proxies
// ============================================================================

/// Non-destructive Timeline Adjustment Clip affecting every composited video layer underneath it
/// over `[timeline_start_sec, timeline_start_sec + duration_sec]` with optional animated Power Window.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NleAdjustmentClip {
    #[serde(default)]
    pub label: Option<String>,
    pub timeline_start_sec: f64,
    pub duration_sec: f64,
    #[serde(default)]
    pub grade: Option<NleColorGrade>,
    #[serde(default)]
    pub cinema_fx: Vec<CinemaFxOp>,
    #[serde(default = "default_one_adj")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub power_window: Option<AnimatedPowerWindow>,
}

fn default_one_adj() -> f32 {
    1.0
}

/// Flattens a nested `NleEditSpec` sequence into sequential V1 clips placed at `offset_sec`,
/// inheriting the nested sequence's master grade cleanly onto any ungraded inner clips.
pub fn flatten_nested_sequence(nested: &NleEditSpec, max_duration_sec: Option<f64>) -> Vec<NleClip> {
    let mut out = Vec::new();
    let mut elapsed = 0.0_f64;
    let cap = max_duration_sec.unwrap_or(f64::INFINITY);

    for clip in &nested.clips {
        if elapsed >= cap {
            break;
        }
        let mut c = clip.clone();
        let src_d = clip_requested_source_duration(&c).unwrap_or(2.0);
        let spd = f64::from(c.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let eff_d = (src_d / spd).max(0.05);
        let remaining = cap - elapsed;
        if eff_d > remaining {
            c.duration_sec = Some((remaining * spd).max(0.05));
            c.end_sec = None;
        }
        if c.grade.is_none()
            && let Some(ref ng) = nested.grade
            && !ng.is_noop()
        {
            c.grade = Some(ng.clone());
        }
        elapsed += eff_d.min(remaining);
        out.push(c);
    }
    out
}

/// One synchronized camera angle in a Multicam group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MulticamAngle {
    pub id: String,
    pub path: String,
    /// Sync offset in source seconds (e.g. measured via `sync_audio_gcc_phat`).
    #[serde(default)]
    pub sync_offset_sec: f64,
    #[serde(default)]
    pub grade: Option<NleColorGrade>,
}

/// One angle switch cue on the multicam master timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MulticamSwitch {
    pub timeline_sec: f64,
    pub angle_id: String,
    #[serde(default)]
    pub transition_in: NleTransitionKind,
    #[serde(default)]
    pub transition_sec: Option<f32>,
}

/// Compiles synchronized multicam angles + live angle-switch cues into a cut-ready V1 `Vec<NleClip>`.
pub fn compile_multicam_to_nle_clips(
    angles: &[MulticamAngle],
    switches: &[MulticamSwitch],
    total_duration_sec: f64,
) -> ZStudioResult<Vec<NleClip>> {
    if angles.is_empty() || switches.is_empty() || total_duration_sec <= 0.0 {
        return Err(ZStudioError::invalid_arg(
            "multicam compilation requires non-empty angles, switches, and positive duration",
            "Provide at least 1 camera angle and 1 switch cue.",
        ));
    }
    let mut sorted = switches.to_vec();
    sorted.sort_by(|a, b| a.timeline_sec.total_cmp(&b.timeline_sec));
    let mut clips = Vec::with_capacity(sorted.len());

    for i in 0..sorted.len() {
        let cur = &sorted[i];
        let start_tl = cur.timeline_sec.max(0.0);
        if start_tl >= total_duration_sec {
            break;
        }
        let end_tl = sorted
            .get(i + 1)
            .map(|n| n.timeline_sec.min(total_duration_sec))
            .unwrap_or(total_duration_sec);
        let dur = (end_tl - start_tl).max(0.05);
        let angle = angles
            .iter()
            .find(|a| a.id == cur.angle_id)
            .ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("multicam switch references unknown angle `{}`", cur.angle_id),
                    "Ensure every switch `angle_id` matches an angle `id`.",
                )
            })?;
        clips.push(NleClip {
            path: angle.path.clone(),
            label: Some(format!("MC:{}", angle.id)),
            start_sec: Some((start_tl + angle.sync_offset_sec).max(0.0)),
            duration_sec: Some(dur),
            transition_in: if i == 0 {
                NleTransitionKind::Cut
            } else {
                cur.transition_in
            },
            transition_sec: cur.transition_sec,
            grade: angle.grade.clone(),
            ..Default::default()
        });
    }
    Ok(clips)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyPolicy {
    #[default]
    OriginalOnly,
    PreferProxyIfPresent,
}

/// Resolves an optional sibling proxy media file (`<stem>.proxy.mp4`) when `PreferProxyIfPresent`
/// is active for fast interactive preview renders, falling back seamlessly to original media.
pub fn resolve_proxy_path(original_path: &str, policy: ProxyPolicy) -> String {
    if !matches!(policy, ProxyPolicy::PreferProxyIfPresent) {
        return original_path.to_string();
    }
    let p = Path::new(original_path);
    if let (Some(parent), Some(stem)) = (p.parent(), p.file_stem().and_then(|s| s.to_str())) {
        let proxy: PathBuf = parent.join(format!("{stem}.proxy.mp4"));
        if proxy.exists() {
            return proxy.display().to_string();
        }
    }
    original_path.to_string()
}

// ============================================================================
// 3. Bidirectional CMX 3600 EDL Interchange (Zero Regex)
// ============================================================================

fn format_smpte_ndf(sec: f64, fps: u16) -> String {
    let f_rate = u64::from(fps.max(1));
    let total_frames = (sec.max(0.0) * f_rate as f64).round() as u64;
    let frames = total_frames % f_rate;
    let total_secs = total_frames / f_rate;
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hrs = (total_secs / 3600) % 24;
    format!("{hrs:02}:{mins:02}:{secs:02}:{frames:02}")
}

fn parse_smpte_tc(tc: &str, fps: u16) -> Option<f64> {
    let parts: Vec<&str> = tc.trim().split([':', ';']).collect();
    if parts.len() != 4 {
        return None;
    }
    let h: u64 = parts[0].parse().ok()?;
    let m: u64 = parts[1].parse().ok()?;
    let s: u64 = parts[2].parse().ok()?;
    let f: u64 = parts[3].parse().ok()?;
    let fr = f64::from(fps.max(1));
    Some((h * 3600 + m * 60 + s) as f64 + (f as f64 / fr))
}

fn sanitize_edl_reel(path: &str, idx: usize) -> String {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("REEL");
    let clean: String = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_uppercase();
    if clean.is_empty() {
        format!("REEL{:04}", idx + 1)
    } else {
        clean
    }
}

/// Exports an `NleEditSpec` timeline into an industry-standard **CMX 3600 EDL** string
/// (compatible with DaVinci Resolve, Premiere Pro, Avid Media Composer, and FilmCraft).
pub fn export_nle_to_edl(spec: &NleEditSpec) -> String {
    let fps = spec.resolved_fps();
    let title = spec.title.as_deref().unwrap_or("ZENKO_SEQUENCE");
    let mut out = String::new();
    out.push_str(&format!("TITLE: {title}\n"));
    out.push_str("FCM: NON-DROP FRAME\n\n");

    let mut rec_cursor = 0.0_f64;
    for (idx, clip) in spec.clips.iter().enumerate() {
        let ev_num = idx + 1;
        let reel = sanitize_edl_reel(&clip.path, idx);
        let src_in = clip.start_sec.unwrap_or(0.0).max(0.0);
        let src_dur = clip_requested_source_duration(clip).unwrap_or(2.0);
        let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let rec_dur = (src_dur / spd).max(1.0 / f64::from(fps));
        let src_out = src_in + src_dur;

        let channel = if clip.mute { "V   " } else { "AA/V" };
        let trans_col = match clip.transition_in {
            NleTransitionKind::Cut => "C       ".to_string(),
            NleTransitionKind::Crossfade | NleTransitionKind::FadeBlack | NleTransitionKind::MorphCut => {
                let df = ((f64::from(clip.transition_sec.unwrap_or(0.4)) * f64::from(fps)).round() as u32)
                    .clamp(1, 999);
                format!("D    {df:03}")
            }
            NleTransitionKind::WipeLeft
            | NleTransitionKind::WipeUp
            | NleTransitionKind::SlideLeft
            | NleTransitionKind::Iris => {
                let wf = ((f64::from(clip.transition_sec.unwrap_or(0.4)) * f64::from(fps)).round() as u32)
                    .clamp(1, 999);
                format!("W001 {wf:03}")
            }
        };

        let rec_in = if idx > 0 && !matches!(clip.transition_in, NleTransitionKind::Cut) {
            let td = f64::from(clip.transition_sec.unwrap_or(0.4)).min(rec_cursor * 0.45);
            (rec_cursor - td).max(0.0)
        } else {
            rec_cursor
        };
        let rec_out = rec_in + rec_dur;
        rec_cursor = rec_out;

        out.push_str(&format!(
            "{ev_num:03}  {reel:<8} {channel} {trans_col} {} {} {} {}\n",
            format_smpte_ndf(src_in, fps),
            format_smpte_ndf(src_out, fps),
            format_smpte_ndf(rec_in, fps),
            format_smpte_ndf(rec_out, fps),
        ));
        if (spd - 1.0).abs() > 1e-3 {
            let eff_fps = f64::from(fps) * spd;
            out.push_str(&format!(
                "M2   {reel:<8}      {eff_fps:05.1}                       {}\n",
                format_smpte_ndf(src_in, fps)
            ));
        }
        let clip_name = clip.label.as_deref().unwrap_or(&clip.path);
        out.push_str(&format!("* FROM CLIP NAME: {clip_name}\n"));
        out.push_str(&format!("* SOURCE FILE: {}\n\n", clip.path));
    }
    out
}

/// Imports a CMX 3600 EDL back into an `NleEditSpec` (parsing events, Dissolve/Wipe durations,
/// `M2` speed lines, `* FROM CLIP NAME:`, and `* SOURCE FILE:` comments with zero regex!).
pub fn import_edl_to_nle_spec(edl_text: &str, fps: u16) -> ZStudioResult<NleEditSpec> {
    let rate = fps.max(1);
    let mut title = None;
    let mut clips: Vec<NleClip> = Vec::new();

    for raw_line in edl_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("TITLE:") {
            title = Some(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix("* FROM CLIP NAME:") {
            if let Some(last) = clips.last_mut() {
                last.label = Some(rest.trim().to_string());
                if last.path.is_empty() {
                    last.path = rest.trim().to_string();
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("* SOURCE FILE:") {
            if let Some(last) = clips.last_mut() {
                last.path = rest.trim().to_string();
            }
            continue;
        }
        if line.starts_with("M2 ") {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() >= 3
                && let Ok(eff_fps) = tokens[2].parse::<f64>()
                && let Some(last) = clips.last_mut()
            {
                let spd = (eff_fps / f64::from(rate)).clamp(0.25, 4.0) as f32;
                last.speed = Some(spd);
            }
            continue;
        }

        // Standard CMX 3600 event line starts with digits (`001  REEL  AA/V  C  TC1 TC2 TC3 TC4`)
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() >= 8 && tokens[0].chars().all(|c| c.is_ascii_digit()) {
            let reel = tokens[1];
            let chan = tokens[2];
            let tc_start = tokens.len() - 4;
            let (Some(src_in), Some(src_out)) = (
                parse_smpte_tc(tokens[tc_start], rate),
                parse_smpte_tc(tokens[tc_start + 1], rate),
            ) else {
                continue;
            };
            let edit_code = tokens[3];
            let (trans, trans_sec) = if edit_code == "C" {
                (NleTransitionKind::Cut, None)
            } else if edit_code == "D" {
                let frames = tokens.get(4).and_then(|t| t.parse::<u32>().ok()).unwrap_or(12);
                (
                    NleTransitionKind::Crossfade,
                    Some((frames as f32 / f32::from(rate)).clamp(0.05, 2.0)),
                )
            } else if edit_code.starts_with('W') {
                let frames = tokens.get(4).and_then(|t| t.parse::<u32>().ok()).unwrap_or(12);
                (
                    NleTransitionKind::WipeLeft,
                    Some((frames as f32 / f32::from(rate)).clamp(0.05, 2.0)),
                )
            } else {
                (NleTransitionKind::Cut, None)
            };
            let dur = (src_out - src_in).max(0.05);
            clips.push(NleClip {
                path: reel.to_string(),
                label: Some(reel.to_string()),
                start_sec: Some(src_in),
                duration_sec: Some(dur),
                mute: chan == "V",
                transition_in: trans,
                transition_sec: trans_sec,
                ..Default::default()
            });
        }
    }

    if clips.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "no valid CMX 3600 EDL events found",
            "Supply a valid CMX 3600 EDL with numbered event lines.",
        ));
    }

    Ok(NleEditSpec {
        title,
        fps: Some(rate),
        clips,
        ..Default::default()
    })
}

// ============================================================================
// 4. Bidirectional FCPXML 1.11 Interchange (Zero External XML Crates, Zero Regex)
// ============================================================================

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn fmt_fcpxml_time(sec: f64, fps: u16) -> String {
    let fr = i64::from(fps.max(1));
    let frames = (sec.max(0.0) * fr as f64).round() as i64;
    if frames == 0 {
        "0s".into()
    } else if frames % fr == 0 {
        format!("{}s", frames / fr)
    } else {
        format!("{frames}/{fr}s")
    }
}

fn parse_fcpxml_time(raw: &str) -> Option<f64> {
    let s = raw.trim().strip_suffix('s').unwrap_or(raw.trim());
    if let Some((a, b)) = s.split_once('/') {
        let num: f64 = a.trim().parse().ok()?;
        let den: f64 = b.trim().parse().ok()?;
        (den.abs() > 1e-9).then_some(num / den)
    } else {
        s.parse::<f64>().ok()
    }
}

/// Exports an `NleEditSpec` (V1 spine, transitions, V2..V8 connected lanes, speed ramps) to
/// valid Apple **FCPXML 1.11** (compatible with Final Cut Pro, DaVinci Resolve, and FilmCraft).
pub fn export_nle_to_fcpxml(spec: &NleEditSpec) -> ZStudioResult<String> {
    let (w, h) = spec.resolve_output_dims()?;
    let fps = spec.resolved_fps();
    let title = xml_escape(spec.title.as_deref().unwrap_or("Zenko Sequence"));
    let total_dur = spec.estimate_duration_sec();

    // Collect deduplicated media assets across V1 and upper tracks
    let mut assets: Vec<String> = Vec::new();
    for c in &spec.clips {
        if !assets.iter().any(|p| p == &c.path) {
            assets.push(c.path.clone());
        }
    }
    for t in &spec.tracks {
        for c in &t.clips {
            if !assets.iter().any(|p| p == &c.path) {
                assets.push(c.path.clone());
            }
        }
    }
    let asset_id_for = |path: &str| -> String {
        let pos = assets.iter().position(|p| p == path).unwrap_or(0);
        format!("r{}", pos + 2)
    };

    let mut xml = String::with_capacity(2048);
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<!DOCTYPE fcpxml>\n");
    xml.push_str("<fcpxml version=\"1.11\">\n");
    xml.push_str("  <resources>\n");
    xml.push_str(&format!(
        "    <format id=\"r1\" name=\"FFVideoFormat{w}x{h}p{fps}\" frameDuration=\"1/{fps}s\" width=\"{w}\" height=\"{h}\"/>\n"
    ));
    for (idx, path) in assets.iter().enumerate() {
        let rid = format!("r{}", idx + 2);
        let name = xml_escape(
            Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(path),
        );
        let src = xml_escape(path);
        xml.push_str(&format!(
            "    <asset id=\"{rid}\" name=\"{name}\" src=\"file://{src}\" hasVideo=\"1\" hasAudio=\"1\" format=\"r1\"/>\n"
        ));
    }
    xml.push_str("  </resources>\n");
    xml.push_str("  <library>\n    <event name=\"Zenko Export\">\n");
    xml.push_str(&format!("      <project name=\"{title}\">\n"));
    xml.push_str(&format!(
        "        <sequence format=\"r1\" duration=\"{}\">\n          <spine>\n",
        fmt_fcpxml_time(total_dur, fps)
    ));

    let mut cursor = 0.0_f64;
    for (idx, clip) in spec.clips.iter().enumerate() {
        let rid = asset_id_for(&clip.path);
        let start = clip.start_sec.unwrap_or(0.0).max(0.0);
        let src_dur = clip_requested_source_duration(clip).unwrap_or(2.0);
        let spd = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let eff_dur = (src_dur / spd).max(1.0 / f64::from(fps));

        if idx > 0 && !matches!(clip.transition_in, NleTransitionKind::Cut) {
            let td = f64::from(clip.transition_sec.unwrap_or(0.4));
            let t_off = (cursor - td * 0.5).max(0.0);
            xml.push_str(&format!(
                "            <transition name=\"{:?}\" offset=\"{}\" duration=\"{}\"/>\n",
                clip.transition_in,
                fmt_fcpxml_time(t_off, fps),
                fmt_fcpxml_time(td, fps),
            ));
        }

        let cname = xml_escape(clip.label.as_deref().unwrap_or(&clip.path));
        xml.push_str(&format!(
            "            <asset-clip ref=\"{rid}\" offset=\"{}\" name=\"{cname}\" start=\"{}\" duration=\"{}\">\n",
            fmt_fcpxml_time(cursor, fps),
            fmt_fcpxml_time(start, fps),
            fmt_fcpxml_time(eff_dur, fps),
        ));
        if (spd - 1.0).abs() > 1e-3 {
            xml.push_str(&format!(
                "              <timeMap>\n                <timept time=\"0s\" value=\"{}\" interp=\"linear\"/>\n                <timept time=\"{}\" value=\"{}\" interp=\"linear\"/>\n              </timeMap>\n",
                fmt_fcpxml_time(start, fps),
                fmt_fcpxml_time(eff_dur, fps),
                fmt_fcpxml_time(start + src_dur, fps),
            ));
        }
        // Attach connected upper-track clips on first V1 spine anchor
        if idx == 0 {
            for (ti, track) in spec.tracks.iter().enumerate() {
                let lane = ti + 1;
                for uclip in &track.clips {
                    let urid = asset_id_for(&uclip.path);
                    let ustart = uclip.start_sec.unwrap_or(0.0).max(0.0);
                    let udur = clip_requested_source_duration(uclip).unwrap_or(2.0);
                    let uoff = uclip.timeline_start_sec.unwrap_or(0.0).max(0.0);
                    let uname = xml_escape(uclip.label.as_deref().unwrap_or(&uclip.path));
                    xml.push_str(&format!(
                        "              <asset-clip ref=\"{urid}\" lane=\"{lane}\" offset=\"{}\" name=\"{uname}\" start=\"{}\" duration=\"{}\"/>\n",
                        fmt_fcpxml_time(uoff, fps),
                        fmt_fcpxml_time(ustart, fps),
                        fmt_fcpxml_time(udur, fps),
                    ));
                }
            }
        }
        xml.push_str("            </asset-clip>\n");
        cursor += eff_dur;
    }

    xml.push_str("          </spine>\n        </sequence>\n      </project>\n    </event>\n  </library>\n</fcpxml>\n");
    Ok(xml)
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(xml_unescape(&rest[..end]))
}

/// Imports an FCPXML 1.9–1.11 document back into an `NleEditSpec` (assets, format width/height/fps,
/// V1 spine clips, transitions, and connected `lane="1.."` upper video tracks) with zero regex.
pub fn import_fcpxml_to_nle_spec(xml: &str) -> ZStudioResult<NleEditSpec> {
    let mut width = None;
    let mut height = None;
    let mut fps = 30u16;
    let mut title = None;
    let mut asset_map: Vec<(String, String)> = Vec::new();
    let mut clips: Vec<NleClip> = Vec::new();
    let mut lane_clips: Vec<(usize, NleClip)> = Vec::new();
    let mut pending_trans: Option<(NleTransitionKind, f32)> = None;

    let bytes = xml.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(lt) = xml[i..].find('<') else {
            break;
        };
        let tag_start = i + lt + 1;
        let Some(gt) = xml[tag_start..].find('>') else {
            break;
        };
        let tag = xml[tag_start..tag_start + gt].trim();
        i = tag_start + gt + 1;

        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let name = tag.split_whitespace().next().unwrap_or("");
        match name {
            "format" => {
                if let Some(w) = extract_xml_attr(tag, "width").and_then(|s| s.parse::<u32>().ok()) {
                    width = Some(w);
                }
                if let Some(h) = extract_xml_attr(tag, "height").and_then(|s| s.parse::<u32>().ok()) {
                    height = Some(h);
                }
                if let Some(fd) = extract_xml_attr(tag, "frameDuration").and_then(|s| parse_fcpxml_time(&s))
                    && fd > 1e-4
                {
                    fps = (1.0 / fd).round().clamp(1.0, 120.0) as u16;
                }
            }
            "asset" => {
                if let (Some(id), Some(src)) = (extract_xml_attr(tag, "id"), extract_xml_attr(tag, "src")) {
                    let clean = src.strip_prefix("file://").unwrap_or(&src).to_string();
                    asset_map.push((id, clean));
                }
            }
            "project" => {
                if title.is_none() {
                    title = extract_xml_attr(tag, "name");
                }
            }
            "transition" => {
                let dur = extract_xml_attr(tag, "duration")
                    .and_then(|s| parse_fcpxml_time(&s))
                    .unwrap_or(0.4) as f32;
                let tname = extract_xml_attr(tag, "name")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let kind = if tname.contains("wipe") {
                    NleTransitionKind::WipeLeft
                } else if tname.contains("morph") {
                    NleTransitionKind::MorphCut
                } else {
                    NleTransitionKind::Crossfade
                };
                pending_trans = Some((kind, dur.clamp(0.05, 2.0)));
            }
            "asset-clip" => {
                let rid = extract_xml_attr(tag, "ref").unwrap_or_default();
                let path = asset_map
                    .iter()
                    .find(|(id, _)| id == &rid)
                    .map(|(_, p)| p.clone())
                    .unwrap_or(rid);
                let start = extract_xml_attr(tag, "start")
                    .and_then(|s| parse_fcpxml_time(&s))
                    .unwrap_or(0.0);
                let dur = extract_xml_attr(tag, "duration")
                    .and_then(|s| parse_fcpxml_time(&s))
                    .unwrap_or(2.0)
                    .max(0.05);
                let offset = extract_xml_attr(tag, "offset")
                    .and_then(|s| parse_fcpxml_time(&s))
                    .unwrap_or(0.0);
                let label = extract_xml_attr(tag, "name");

                if let Some(lane) = extract_xml_attr(tag, "lane").and_then(|s| s.parse::<i32>().ok())
                    && lane > 0
                {
                    lane_clips.push((
                        lane as usize,
                        NleClip {
                            path,
                            label,
                            start_sec: Some(start),
                            duration_sec: Some(dur),
                            timeline_start_sec: Some(offset),
                            ..Default::default()
                        },
                    ));
                } else {
                    let (trans_in, trans_sec) = pending_trans
                        .take()
                        .map_or((NleTransitionKind::Cut, None), |(k, d)| (k, Some(d)));
                    clips.push(NleClip {
                        path,
                        label,
                        start_sec: Some(start),
                        duration_sec: Some(dur),
                        transition_in: trans_in,
                        transition_sec: trans_sec,
                        ..Default::default()
                    });
                }
            }
            _ => {}
        }
    }

    if clips.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "no `<asset-clip>` items found in FCPXML",
            "Provide a valid FCPXML 1.9–1.11 document.",
        ));
    }

    let max_lane = lane_clips.iter().map(|(l, _)| *l).max().unwrap_or(0);
    let mut tracks = Vec::new();
    for lane in 1..=max_lane {
        let mut tclips: Vec<NleClip> = lane_clips
            .iter()
            .filter(|(l, _)| *l == lane)
            .map(|(_, c)| c.clone())
            .collect();
        if !tclips.is_empty() {
            tclips.sort_by(|a, b| {
                a.timeline_start_sec
                    .unwrap_or(0.0)
                    .total_cmp(&b.timeline_start_sec.unwrap_or(0.0))
            });
            tracks.push(NleVideoTrack {
                id: format!("V{}", lane + 1),
                clips: tclips,
                ..Default::default()
            });
        }
    }

    Ok(NleEditSpec {
        title,
        width,
        height,
        fps: Some(fps),
        clips,
        tracks,
        ..Default::default()
    })
}
