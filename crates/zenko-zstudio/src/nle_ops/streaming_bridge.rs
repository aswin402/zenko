//! Unified Bounded-RAM Streaming Video VFX, 32-Bit Linear Grading, 16-Mode Blend & Optical-Flow
//! `MorphCut` NLE Engine (`render_nle_unified_streaming`).
//!
//! Bridges compressed video containers (`.mp4`, `.mov`, `.webm`, `.mkv`) AND pure-Rust media
//! (`.gif`, `.webp`, `.png`, `.jpg`) through ONE unified 32-bit linear compositor:
//! - Streams 1 decoded frame at a time per active clip (`StreamingFrameSource`) — O(1) frame RAM
//! - Uses `Lz4FrameCache` for bounded-RAM transition tail rings (`MorphCut` / wipes / dissolves)
//!   and repeated overlay/caption reuse
//! - Executes `clip.cinema_fx`, 32-bit `NleColorGrade` (`ToneRecovery`/`HslMixer`/`ColorWheels`/
//!   `Curves`/`.cube`), all 16 W3C `BlendMode`s on `V2..V8` tracks, streaming `AutoReframe`,
//!   timed overlays, and burned captions identically on real compressed video files!

use crate::compositor::{CinemaFxOp, apply_cinema_fx_stack_linear};
use crate::constants::{StudioImageFormat, StudioVideoFormat};
use crate::darkroom::{LinearImageF32, composite_layer_linear_f32, crop_linear_f32, resize_linear_f32};
use crate::encode_video::{encode_stream_with_host_ffmpeg, ffmpeg_encoder_tag};
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle::{
    NleClip, NleColorGrade, NleEditSpec, NleReceipt, NleTransitionKind, append_atempo_chain,
    build_clip_photo_ops, build_clip_photo_ops_without_resize, clip_requested_source_duration,
    decode_pure_rust_clip_frames, grade_to_photo_ops, is_pure_rust_clip_path, is_still_image_path,
    prepare_overlay_canvas, probe_clip_meta, render_nle_caption_png, sample_timed_frame,
};
use crate::nle_ops::{
    Lz4FrameCache, compute_saliency_center, interpolate_frame_optical_flow,
    rasterize_power_window_mask, resolve_proxy_path, stabilize_frames_warp,
};
use crate::photo_ops::{
    BlendMode, PhotoOp, RgbaImage, apply_photo_pipeline_f32, decode_image_rgba,
    pixmap_to_rgba_image,
};
use crate::render_raster::{composite_pixmaps_transition, rgba8_to_premul_pixmap};
use crate::render_studio_scene;
use crate::scene::ImageFit;
use std::collections::VecDeque;
use std::io::{BufReader, Read, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, resolve_theme};

const REFRAME_PROBE_W: u32 = 160;
const REFRAME_PROBE_H: u32 = 90;
const REFRAME_SMOOTHING: f32 = 0.78;
const STREAM_CACHE_KEY_TRANS_BASE: u64 = 0x5452_414E_0000_0000;
const STREAM_CACHE_KEY_CAPTION_BASE: u64 = 0x4341_5054_0000_0000;

/// Streaming 1-frame-at-a-time RGBA frame reader (zero full-clip RAM buffering).
enum StreamingFrameSource {
    PureRust {
        frames: Vec<(RgbaImage, f64)>,
        cursor: usize,
        total_frames: usize,
        start_sec: f64,
        speed: f64,
        fps: u16,
    },
    FfmpegPipe {
        child: Child,
        stdout: BufReader<ChildStdout>,
        width: u32,
        height: u32,
        frame_bytes: usize,
        cursor: usize,
        total_frames: usize,
        last_frame: Option<RgbaImage>,
    },
}

impl Drop for StreamingFrameSource {
    fn drop(&mut self) {
        if let Self::FfmpegPipe { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl StreamingFrameSource {
    fn open(
        clip: &NleClip,
        out_w: u32,
        out_h: u32,
        fps: u16,
        preserve_source_aspect_for_reframe: bool,
    ) -> ZStudioResult<(Self, usize, (u32, u32))> {
        let start = clip.start_sec.unwrap_or(0.0).max(0.0);
        let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));

        if is_pure_rust_clip_path(&clip.path) {
            let frames = decode_pure_rust_clip_frames(clip)?;
            let src_total_dur: f64 = frames.iter().map(|(_, d)| *d).sum();
            let src_dur = clip_requested_source_duration(clip)
                .unwrap_or_else(|| (src_total_dur - start).max(0.15));
            let eff_dur = (src_dur / speed).max(1.0 / f64::from(fps));
            let total_frames = ((eff_dur * f64::from(fps)).round() as usize).max(1);
            let src_dims = frames
                .first()
                .map(|(f, _)| (f.width, f.height))
                .unwrap_or((out_w, out_h));
            return Ok((
                Self::PureRust {
                    frames,
                    cursor: 0,
                    total_frames,
                    start_sec: start,
                    speed,
                    fps,
                },
                total_frames,
                src_dims,
            ));
        }

        let meta = probe_clip_meta(&clip.path);
        let src_dur = clip_requested_source_duration(clip)
            .unwrap_or_else(|| (meta.duration_sec - start).max(0.2));
        let eff_dur = (src_dur / speed).max(1.0 / f64::from(fps));
        let total_frames = ((eff_dur * f64::from(fps)).round() as usize).max(1);

        // When AutoReframe is enabled on a compressed video clip, decode at a clean aspect-preserving
        // working size (matching source orientation up to max(out_w, out_h)) so our zero-phase
        // saliency crop window has full horizontal/vertical pan room!
        let (dec_w, dec_h) = if preserve_source_aspect_for_reframe {
            let probed_dims = probe_video_dimensions(&clip.path).unwrap_or((out_w, out_h));
            let max_edge = out_w.max(out_h).max(640);
            let (pw, ph) = probed_dims;
            if pw.max(ph) > max_edge {
                let s = f64::from(max_edge) / f64::from(pw.max(ph));
                (
                    (((f64::from(pw) * s).round() as u32) + 1) & !1,
                    (((f64::from(ph) * s).round() as u32) + 1) & !1,
                )
            } else {
                (((pw + 1) & !1).max(32), ((ph + 1) & !1).max(32))
            }
        } else {
            (out_w, out_h)
        };

        let mut vf = Vec::new();
        if let Some([cx, cy, cw, ch]) = clip.crop
            && cw > 0
            && ch > 0
        {
            vf.push(format!("crop={cw}:{ch}:{cx}:{cy}"));
        }
        if let Some(deg) = clip.rotate_deg {
            match deg.rem_euclid(360) {
                90 => vf.push("transpose=1".into()),
                180 => vf.push("hflip,vflip".into()),
                270 => vf.push("transpose=2".into()),
                _ => {}
            }
        }
        if clip.flip_h {
            vf.push("hflip".into());
        }
        if clip.flip_v {
            vf.push("vflip".into());
        }
        if preserve_source_aspect_for_reframe {
            vf.push(format!("scale={dec_w}:{dec_h}:flags=bicubic"));
        } else {
            vf.push(format!(
                "scale={dec_w}:{dec_h}:force_original_aspect_ratio=decrease:flags=bicubic,pad={dec_w}:{dec_h}:(ow-iw)/2:(oh-ih)/2:color=black@0.0"
            ));
        }
        if (speed - 1.0).abs() > 1e-3 {
            vf.push(format!("setpts=(PTS-STARTPTS)/{speed:.4}"));
        } else {
            vf.push("setpts=PTS-STARTPTS".into());
        }
        vf.push(format!("fps={fps}"));

        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-hide_banner"]);
        if !is_still_image_path(&clip.path) && start > 1e-4 {
            cmd.args(["-ss", &format!("{start:.4}")]);
        }
        if is_still_image_path(&clip.path) {
            cmd.args(["-loop", "1", "-t", &format!("{src_dur:.4}")]);
        } else {
            cmd.args(["-t", &format!("{src_dur:.4}")]);
        }
        cmd.args(["-i", &clip.path, "-vf", &vf.join(","), "-an", "-sn", "-dn"]);
        cmd.args([
            "-frames:v",
            &total_frames.to_string(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ]);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| ZStudioError::encode(format!("failed to spawn ffmpeg frame reader: {e}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ZStudioError::encode("ffmpeg decoder stdout pipe unavailable"))?;
        let frame_bytes = (dec_w as usize) * (dec_h as usize) * 4;
        Ok((
            Self::FfmpegPipe {
                child,
                stdout: BufReader::with_capacity(frame_bytes.min(4 * 1024 * 1024), stdout),
                width: dec_w,
                height: dec_h,
                frame_bytes,
                cursor: 0,
                total_frames,
                last_frame: None,
            },
            total_frames,
            (dec_w, dec_h),
        ))
    }

    fn next_frame(&mut self) -> ZStudioResult<Option<RgbaImage>> {
        match self {
            Self::PureRust {
                frames,
                cursor,
                total_frames,
                start_sec,
                speed,
                fps,
            } => {
                if *cursor >= *total_frames {
                    return Ok(None);
                }
                let src_t = *start_sec + (*cursor as f64 / f64::from(*fps)) * *speed;
                *cursor += 1;
                Ok(Some(sample_timed_frame(frames, src_t)))
            }
            Self::FfmpegPipe {
                stdout,
                width,
                height,
                frame_bytes,
                cursor,
                total_frames,
                last_frame,
                ..
            } => {
                if *cursor >= *total_frames {
                    return Ok(None);
                }
                *cursor += 1;
                let mut buf = vec![0u8; *frame_bytes];
                match read_exact_or_eof(stdout, &mut buf)? {
                    true => {
                        let img = RgbaImage::from_raw(*width, *height, buf)?;
                        *last_frame = Some(img.clone());
                        Ok(Some(img))
                    }
                    false => Ok(last_frame.clone()),
                }
            }
        }
    }
}

fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> ZStudioResult<bool> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(ZStudioError::encode(format!(
                    "streaming video frame read error: {e}"
                )));
            }
        }
    }
    Ok(true)
}

fn probe_video_dimensions(path: &str) -> Option<(u32, u32)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
            path,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.trim().split('x');
    let w = parts.next()?.parse::<u32>().ok()?;
    let h = parts.next()?.parse::<u32>().ok()?;
    (w >= 16 && h >= 16).then_some((w, h))
}

/// Computes a smooth zero-phase Auto-Reframe crop sequence `[x, y, crop_w, crop_h]` in constant
/// ~100 KiB RAM by streaming a tiny 160x90 saliency pass first.
fn compute_streaming_reframe_crops(
    clip: &NleClip,
    dec_w: u32,
    dec_h: u32,
    out_w: u32,
    out_h: u32,
    fps: u16,
    total_frames: usize,
) -> Vec<[u32; 4]> {
    let target_aspect = (out_w as f32 / out_h.max(1) as f32).clamp(0.2, 5.0);
    let sw = dec_w.max(2) as f32;
    let sh = dec_h.max(2) as f32;
    let src_aspect = sw / sh;
    let (cw_f, ch_f) = if src_aspect > target_aspect {
        ((sh * target_aspect).round().clamp(2.0, sw), sh)
    } else {
        (sw, (sw / target_aspect).round().clamp(2.0, sh))
    };
    let cw = (cw_f as u32).max(2).min(dec_w);
    let ch = (ch_f as u32).max(2).min(dec_h);

    let mut centers: Vec<(f32, f32)> = Vec::with_capacity(total_frames);
    if is_pure_rust_clip_path(&clip.path) {
        if let Ok(frames) = decode_pure_rust_clip_frames(clip) {
            let start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            for i in 0..total_frames {
                let src_t = start + (i as f64 / f64::from(fps)) * speed;
                let f = sample_timed_frame(&frames, src_t);
                let (cx, cy) = compute_saliency_center(&f);
                centers.push((
                    cx * (sw / f.width.max(1) as f32),
                    cy * (sh / f.height.max(1) as f32),
                ));
            }
        }
    } else if let Ok((mut probe_src, _, _)) =
        StreamingFrameSource::open(clip, REFRAME_PROBE_W, REFRAME_PROBE_H, fps, false)
    {
        while let Ok(Some(f)) = probe_src.next_frame() {
            let (cx, cy) = compute_saliency_center(&f);
            centers.push((
                cx * (sw / f.width.max(1) as f32),
                cy * (sh / f.height.max(1) as f32),
            ));
        }
    }

    if centers.is_empty() {
        centers.resize(total_frames, (sw * 0.5, sh * 0.5));
    } else if centers.len() < total_frames {
        let last = centers.last().copied().unwrap_or((sw * 0.5, sh * 0.5));
        centers.resize(total_frames, last);
    } else {
        centers.truncate(total_frames);
    }

    // Zero-phase forward-backward velocity-clamped spring damping
    let alpha = (1.0 - REFRAME_SMOOTHING).clamp(0.04, 1.0);
    let max_vel = sw.max(sh) * 0.035;
    for i in 1..centers.len() {
        let dx = ((centers[i].0 - centers[i - 1].0) * alpha).clamp(-max_vel, max_vel);
        let dy = ((centers[i].1 - centers[i - 1].1) * alpha).clamp(-max_vel, max_vel);
        centers[i] = (centers[i - 1].0 + dx, centers[i - 1].1 + dy);
    }
    for i in (0..centers.len().saturating_sub(1)).rev() {
        let dx = ((centers[i].0 - centers[i + 1].0) * alpha).clamp(-max_vel, max_vel);
        let dy = ((centers[i].1 - centers[i + 1].1) * alpha).clamp(-max_vel, max_vel);
        centers[i] = (centers[i + 1].0 + dx, centers[i + 1].1 + dy);
    }

    centers
        .into_iter()
        .map(|(cx, cy)| {
            let x = (cx - (cw as f32) * 0.5)
                .round()
                .clamp(0.0, (dec_w - cw) as f32) as u32;
            let y = (cy - (ch as f32) * 0.5)
                .round()
                .clamp(0.0, (dec_h - ch) as f32) as u32;
            [x, y, cw, ch]
        })
        .collect()
}

/// Extracts & stitches V1 source clip audio (matching trims, speeds, gains, and transition overlaps)
/// and optionally mixes an explicit `bgm_wav` track, returning a synchronized 48 kHz WAV buffer.
fn build_unified_audio_wav(
    spec: &NleEditSpec,
    bgm_wav: Option<&[u8]>,
) -> ZStudioResult<Option<Vec<u8>>> {
    let mut any_clip_audio = false;
    let mut clip_durs = Vec::with_capacity(spec.clips.len());
    let mut clip_has_audio = Vec::with_capacity(spec.clips.len());

    for clip in &spec.clips {
        let meta = probe_clip_meta(&clip.path);
        let start = clip.start_sec.unwrap_or(0.0).max(0.0);
        let src_dur = clip_requested_source_duration(clip)
            .unwrap_or_else(|| (meta.duration_sec - start).max(0.2));
        let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
        let eff_dur = (src_dur / speed).max(0.1);
        let has_a = meta.has_audio && !clip.mute && !is_still_image_path(&clip.path);
        if has_a {
            any_clip_audio = true;
        }
        clip_durs.push(eff_dur);
        clip_has_audio.push(has_a);
    }

    if !any_clip_audio {
        return Ok(bgm_wav.map(ToOwned::to_owned));
    }

    let unique = format!(
        "zenko_nle_audio_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let tmp_dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&tmp_dir)?;

    let res = (|| -> ZStudioResult<Option<Vec<u8>>> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
        for (i, clip) in spec.clips.iter().enumerate() {
            if clip_has_audio[i] {
                cmd.args(["-i", &clip.path]);
            } else {
                cmd.args([
                    "-f",
                    "lavfi",
                    "-t",
                    &format!("{:.4}", clip_durs[i]),
                    "-i",
                    "anullsrc=r=48000:cl=stereo",
                ]);
            }
        }
        let bgm_idx = if let Some(wav) = bgm_wav {
            let p = tmp_dir.join("bgm.wav");
            std::fs::write(&p, wav)?;
            cmd.arg("-i").arg(&p);
            Some(spec.clips.len())
        } else {
            None
        };

        let mut filter_parts: Vec<String> = Vec::new();
        for (i, clip) in spec.clips.iter().enumerate() {
            let base_start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let lead_in = clip.audio_lead_in_sec.unwrap_or(0.0).clamp(0.0, 5.0);
            let tail_out = clip.audio_tail_out_sec.unwrap_or(0.0).clamp(0.0, 5.0);
            let a_start = (base_start - lead_in * speed).max(0.0);
            let actual_lead = (base_start - a_start) / speed;
            let raw_dur = (clip_durs[i] + actual_lead + tail_out) * speed;
            let mut achain = Vec::new();
            if clip_has_audio[i] {
                achain.push(format!("atrim=start={a_start:.4}:duration={raw_dur:.4}"));
                achain.push("asetpts=PTS-STARTPTS".into());
                append_atempo_chain(&mut achain, speed);
                if let Some(db) = clip.volume_db
                    && db.abs() > 0.05
                {
                    achain.push(format!("volume={db:.2}dB"));
                }
            } else {
                achain.push("asetpts=PTS-STARTPTS".into());
            }
            achain.push("aformat=sample_rates=48000:channel_layouts=stereo".into());
            filter_parts.push(format!("[{i}:a]{}[a{i}]", achain.join(",")));
        }

        let mut cur_a = "[a0]".to_string();
        for i in 1..spec.clips.len() {
            let clip = &spec.clips[i];
            let prev_clip = &spec.clips[i - 1];
            let next_a = format!("[am{i}]");
            let jl_overlap = prev_clip.audio_tail_out_sec.unwrap_or(0.0).clamp(0.0, 5.0)
                + clip.audio_lead_in_sec.unwrap_or(0.0).clamp(0.0, 5.0);
            let trans_overlap = if matches!(clip.transition_in, NleTransitionKind::Cut) {
                0.0
            } else {
                f64::from(clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0))
            };
            let td = trans_overlap
                .max(jl_overlap)
                .min(clip_durs[i] * 0.45)
                .min(clip_durs[i - 1] * 0.45);
            if td >= 0.04 {
                filter_parts.push(format!(
                    "{cur_a}[a{i}]acrossfade=d={td:.4}:c1=tri:c2=tri{next_a}"
                ));
            } else {
                filter_parts.push(format!("{cur_a}[a{i}]concat=n=2:v=0:a=1{next_a}"));
            }
            cur_a = next_a;
        }

        let final_a = if let Some(bi) = bgm_idx {
            filter_parts.push(format!(
                "[{bi}:a]aformat=sample_rates=48000:channel_layouts=stereo[bgm_in]"
            ));
            filter_parts.push(format!(
                "{cur_a}[bgm_in]amix=inputs=2:duration=first:dropout_transition=2[aout]"
            ));
            "[aout]".to_string()
        } else {
            cur_a
        };

        let out_wav = tmp_dir.join("mixed.wav");
        cmd.args([
            "-filter_complex",
            &filter_parts.join(";"),
            "-map",
            &final_a,
            "-c:a",
            "pcm_s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
        ])
        .arg(&out_wav)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        let status = cmd.status();
        match status {
            Ok(s) if s.success() && out_wav.exists() => Ok(Some(std::fs::read(&out_wav)?)),
            _ => Ok(bgm_wav.map(ToOwned::to_owned)),
        }
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    res
}

struct LazyUpperLane {
    clip: NleClip,
    ops: Vec<PhotoOp>,
    cinema_fx: Vec<CinemaFxOp>,
    tl_start: f64,
    tl_end: f64,
    x: i32,
    y: i32,
    uw: u32,
    uh: u32,
    opacity: f32,
    blend_mode: BlendMode,
    source: Option<StreamingFrameSource>,
    exhausted: bool,
}

impl LazyUpperLane {
    fn sample_at(&mut self, t_sec: f64, fps: u16) -> ZStudioResult<Option<RgbaImage>> {
        if t_sec < self.tl_start || t_sec > self.tl_end {
            // Reap ffmpeg decoder immediately once playhead passes the clip's out point.
            if t_sec > self.tl_end && self.source.is_some() {
                self.source = None;
                self.exhausted = true;
            }
            return Ok(None);
        }
        if self.exhausted {
            return Ok(None);
        }
        if self.source.is_none() {
            let (src, _, _) =
                StreamingFrameSource::open(&self.clip, self.uw, self.uh, fps, false)?;
            self.source = Some(src);
        }
        if let Some(ref mut src) = self.source {
            match src.next_frame()? {
                Some(img) => Ok(Some(img)),
                None => {
                    self.source = None;
                    self.exhausted = true;
                    Ok(None)
                }
            }
        } else {
            Ok(None)
        }
    }
}

/// Unified bounded-RAM streaming NLE renderer supporting ALL compressed video formats
/// (`.mp4`/`.mov`/`.webm`/`.mkv`) and pure-Rust media with full 32-bit linear `cinema_fx`,
/// 32-bit darkroom `NleColorGrade`, 16-mode W3C multitrack compositing, pyramidal LK optical-flow
/// `MorphCut`, streaming `AutoReframe`, timed overlays, burned captions, and `Lz4FrameCache`.
pub fn render_nle_unified_streaming(
    spec: &NleEditSpec,
    width: u32,
    height: u32,
    fps: u16,
    format: StudioVideoFormat,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, NleReceipt)> {
    let theme = resolve_theme(spec.theme.as_deref().or(Some(DEFAULT_DECK_THEME_ID)));
    let cap_theme_id = spec
        .theme
        .clone()
        .or_else(|| Some(DEFAULT_DECK_THEME_ID.into()));

    // 1. Pre-compile overlays to LinearImageF32 (overlays are bounded <= MAX_NLE_OVERLAYS).
    let mut compiled_overlays: Vec<(LinearImageF32, i32, i32, f64, f64, f32)> =
        Vec::with_capacity(spec.overlays.len());
    for (oi, ov) in spec.overlays.iter().enumerate() {
        let mut lin = if let Some(ref p) = ov.path {
            let bytes = std::fs::read(p)?;
            crate::darkroom::decode_image_linear_f32(&bytes)?
        } else if let Some(ref canvas) = ov.canvas {
            let prepared = prepare_overlay_canvas(canvas);
            let (png, _) = render_studio_scene(&prepared, StudioImageFormat::Png)?;
            crate::darkroom::decode_image_linear_f32(&png)?
        } else {
            return Err(ZStudioError::invalid_arg(
                format!("overlays[{oi}] requires either `path` or `canvas`"),
                "Provide an image `path` or inline ZStudio `canvas` spec.",
            ));
        };
        if let (Some(ow), Some(oh)) = (ov.width, ov.height) {
            lin = resize_linear_f32(&lin, ow, oh, Some(ImageFit::Contain))?;
        }
        compiled_overlays.push((
            lin,
            ov.x,
            ov.y,
            ov.start_sec.unwrap_or(0.0).max(0.0),
            ov.end_sec.unwrap_or(f64::INFINITY),
            ov.opacity.unwrap_or(1.0).clamp(0.0, 1.0),
        ));
    }

    // 2. Prepare lazy multitrack upper lanes (`V2`, `V3`, ...) — zero upfront full-clip decoding!
    let mut upper_lanes: Vec<LazyUpperLane> = Vec::new();
    for track in spec.tracks.iter().filter(|t| t.visible) {
        let mut lane_cursor = 0.0_f64;
        for clip in &track.clips {
            let meta = probe_clip_meta(&clip.path);
            let src_start = clip.start_sec.unwrap_or(0.0).max(0.0);
            let src_dur = clip_requested_source_duration(clip)
                .unwrap_or_else(|| (meta.duration_sec - src_start).max(0.15));
            let speed = f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0));
            let eff_dur = (src_dur / speed).max(0.05);
            let tl_start = clip.timeline_start_sec.unwrap_or(lane_cursor).max(0.0);
            lane_cursor = tl_start + eff_dur;
            let uw = clip.width.unwrap_or(width);
            let uh = clip.height.unwrap_or(height);
            // FFmpeg pipe already applies crop/rotate/flip/scale for compressed clips; pure-Rust
            // clips run `build_clip_photo_ops` while compressed clips run only grade ops.
            let ops = if is_pure_rust_clip_path(&clip.path) {
                build_clip_photo_ops(clip, uw, uh)?
            } else {
                match &clip.grade {
                    Some(g) if !g.is_noop() => grade_to_photo_ops(g)?,
                    _ => Vec::new(),
                }
            };
            upper_lanes.push(LazyUpperLane {
                clip: clip.clone(),
                ops,
                cinema_fx: clip.cinema_fx.clone(),
                tl_start,
                tl_end: tl_start + eff_dur,
                x: clip.x.unwrap_or(0),
                y: clip.y.unwrap_or(0),
                uw,
                uh,
                opacity: (clip.opacity.unwrap_or(1.0) * track.opacity).clamp(0.0, 1.0),
                blend_mode: clip.blend_mode.unwrap_or(track.blend_mode),
                source: None,
                exhausted: false,
            });
        }
    }

    let master_ops = match &spec.grade {
        Some(g) if !g.is_noop() => grade_to_photo_ops(g)?,
        _ => Vec::new(),
    };

    // 3. Mix synchronized audio track (source clip audio + optional BGM/SFX) before streaming video.
    let mixed_audio = build_unified_audio_wav(spec, audio_wav)?;
    let has_audio = mixed_audio.is_some();

    let mut total_emitted: usize = 0;
    let mut cache = Lz4FrameCache::default();

    let bytes = encode_stream_with_host_ffmpeg(
        width,
        height,
        fps,
        format,
        mixed_audio.as_deref(),
        |stdin| {
            let mut emit_post_frame =
                |mut base: RgbaImage, cache: &mut Lz4FrameCache| -> ZStudioResult<()> {
                    let frame_idx = total_emitted;
                    let t_sec = frame_idx as f64 / f64::from(fps);
                let has_active_upper = upper_lanes
                    .iter()
                    .any(|u| t_sec >= u.tl_start && t_sec <= u.tl_end);
                let has_active_overlay = compiled_overlays
                    .iter()
                    .any(|(_, _, _, s, e, _)| t_sec >= *s && t_sec <= *e);
                let has_active_adj = spec.adjustment_clips.iter().any(|ac| {
                    t_sec >= ac.timeline_start_sec
                        && t_sec <= ac.timeline_start_sec + ac.duration_sec.max(0.0)
                });
                let active_cue_idx = spec.captions.iter().position(|c| {
                    t_sec >= f64::from(c.start_sec) && t_sec <= f64::from(c.end_sec)
                });

                if !master_ops.is_empty()
                    || has_active_upper
                    || has_active_overlay
                    || has_active_adj
                    || active_cue_idx.is_some()
                {
                    let mut lin = LinearImageF32::from_rgba8(&base);
                    if !master_ops.is_empty() {
                        lin = apply_photo_pipeline_f32(lin, &master_ops, theme)?.0;
                    }
                    for lane in &mut upper_lanes {
                        if let Some(u_raw) = lane.sample_at(t_sec, fps)? {
                            let mut u_lin = LinearImageF32::from_rgba8(&u_raw);
                            if !lane.ops.is_empty() {
                                u_lin = apply_photo_pipeline_f32(u_lin, &lane.ops, theme)?.0;
                            }
                            if !lane.cinema_fx.is_empty() {
                                u_lin =
                                    apply_cinema_fx_stack_linear(u_lin, &lane.cinema_fx, theme, t_sec)?;
                            }
                            composite_layer_linear_f32(
                                &mut lin,
                                &u_lin,
                                lane.x,
                                lane.y,
                                lane.opacity,
                                lane.blend_mode,
                            );
                        }
                    }
                    for (ov_lin, ox, oy, s, e, op) in &compiled_overlays {
                        if t_sec >= *s && t_sec <= *e {
                            composite_layer_linear_f32(
                                &mut lin,
                                ov_lin,
                                *ox,
                                *oy,
                                *op,
                                BlendMode::Normal,
                            );
                        }
                    }
                    // Apply non-destructive Timeline Adjustment Clips (`spec.adjustment_clips`)
                    for ac in &spec.adjustment_clips {
                        if t_sec < ac.timeline_start_sec
                            || t_sec > ac.timeline_start_sec + ac.duration_sec.max(0.0)
                        {
                            continue;
                        }
                        let ac_ops = match &ac.grade {
                            Some(g) if !g.is_noop() => grade_to_photo_ops(g)?,
                            _ => Vec::new(),
                        };
                        if ac_ops.is_empty() && ac.cinema_fx.is_empty() {
                            continue;
                        }
                        let mut graded = lin.clone();
                        if !ac_ops.is_empty() {
                            graded = apply_photo_pipeline_f32(graded, &ac_ops, theme)?.0;
                        }
                        if !ac.cinema_fx.is_empty() {
                            graded = apply_cinema_fx_stack_linear(
                                graded,
                                &ac.cinema_fx,
                                theme,
                                t_sec - ac.timeline_start_sec,
                            )?;
                        }
                        if let Some(ref pw) = ac.power_window {
                            let mw = rasterize_power_window_mask(
                                pw,
                                graded.width,
                                graded.height,
                                t_sec - ac.timeline_start_sec,
                            );
                            for (px, &m) in graded.pixels.iter_mut().zip(&mw) {
                                px[3] = (px[3] * m).clamp(0.0, 1.0);
                            }
                        }
                        composite_layer_linear_f32(
                            &mut lin,
                            &graded,
                            0,
                            0,
                            ac.opacity.clamp(0.0, 1.0),
                            ac.blend_mode,
                        );
                    }
                    if let Some(ci) = active_cue_idx {
                        let cue = &spec.captions[ci];
                        // Static captions (`LowerThird`) cache cleanly in `Lz4FrameCache`!
                        let cap_key = STREAM_CACHE_KEY_CAPTION_BASE
                            ^ ((ci as u64) << 16)
                            ^ (if matches!(spec.caption_style, crate::captions::CaptionStyle::LowerThird)
                            {
                                0
                            } else {
                                (frame_idx as u64) & 0xFFFF
                            });
                        let cap_rgba = if let Some(raw) = cache.get(cap_key) {
                            RgbaImage::from_raw(width, height, raw).ok()
                        } else if let Some(cap_png) = render_nle_caption_png(
                            cue,
                            t_sec,
                            width,
                            height,
                            spec.caption_style,
                            cap_theme_id.as_deref(),
                        )? {
                            let dec = decode_image_rgba(&cap_png)?;
                            cache.insert(cap_key, &dec.pixels);
                            Some(dec)
                        } else {
                            None
                        };
                        if let Some(cap_img) = cap_rgba {
                            let cap_lin = LinearImageF32::from_rgba8(&cap_img);
                            composite_layer_linear_f32(
                                &mut lin,
                                &cap_lin,
                                0,
                                0,
                                1.0,
                                BlendMode::Normal,
                            );
                        }
                    }
                    base = lin.to_rgba8();
                } else {
                    // Advance any out-of-range upper lanes to reap closed pipes promptly.
                    for lane in &mut upper_lanes {
                        let _ = lane.sample_at(t_sec, fps)?;
                    }
                }

                if base.width != width || base.height != height {
                    let pm = rgba8_to_premul_pixmap(
                        base.width,
                        base.height,
                        &base.pixels,
                        width,
                        height,
                    )?;
                    base = pixmap_to_rgba_image(&pm);
                }
                stdin
                    .write_all(&base.pixels)
                    .map_err(|e| ZStudioError::encode(format!("ffmpeg video stream write failed: {e}")))?;
                total_emitted += 1;
                Ok(())
            };

            // LZ4-compressed tail ring buffer holding ONLY the overlap frames for the next transition.
            let mut tail_keys: VecDeque<u64> = VecDeque::new();
            let mut next_cache_seq: u64 = 1;

            for clip_idx in 0..spec.clips.len() {
                let mut clip_owned = spec.clips[clip_idx].clone();
                clip_owned.path = resolve_proxy_path(&clip_owned.path, spec.proxy_policy);
                let clip = &clip_owned;
                let is_pure = is_pure_rust_clip_path(&clip.path);
                let (mut src, est_frames, (dec_w, dec_h)) =
                    StreamingFrameSource::open(clip, width, height, fps, spec.auto_reframe)?;

                let reframe_crops = if spec.auto_reframe {
                    Some(compute_streaming_reframe_crops(
                        clip, dec_w, dec_h, width, height, fps, est_frames,
                    ))
                } else {
                    None
                };

                // For pure-Rust clips apply full transform+grade ops; for ffmpeg-piped clips
                // crop/rotate/flip/scale already ran in the decoder so apply only color grade ops!
                let clip_ops = if is_pure {
                    if spec.auto_reframe {
                        build_clip_photo_ops_without_resize(clip)?
                    } else {
                        build_clip_photo_ops(clip, width, height)?
                    }
                } else {
                    match &clip.grade {
                        Some(g) if !g.is_noop() => grade_to_photo_ops(g)?,
                        _ => Vec::new(),
                    }
                };

                let incoming_trans = if clip_idx > 0 {
                    clip.transition_in
                } else {
                    NleTransitionKind::Cut
                };
                let outgoing_trans_frames = if clip_idx + 1 < spec.clips.len() {
                    let next_clip = &spec.clips[clip_idx + 1];
                    if matches!(next_clip.transition_in, NleTransitionKind::Cut) {
                        0usize
                    } else {
                        let td = f64::from(next_clip.transition_sec.unwrap_or(0.4).clamp(0.05, 2.0));
                        ((td * f64::from(fps)).round() as usize)
                            .min(est_frames / 2)
                            .max(usize::from(est_frames >= 2))
                    }
                } else {
                    0usize
                };

                // Helper to process 1 raw decoded clip frame through AutoReframe + 32f grade + CinemaFx + PowerWindow.
                let process_clip_frame = |raw: RgbaImage, local_idx: usize| -> ZStudioResult<RgbaImage> {
                    let mut lin = LinearImageF32::from_rgba8(&raw);
                    let local_t = local_idx as f64 / f64::from(fps);
                    let src_t = clip.start_sec.unwrap_or(0.0).max(0.0)
                        + if let Some(ref ramp) = clip.speed_ramp
                            && !ramp.is_empty()
                        {
                            ramp.source_time_at(local_t)
                        } else {
                            local_t * f64::from(clip.speed.unwrap_or(1.0).clamp(0.25, 4.0))
                        };
                    if !clip_ops.is_empty() || !clip.cinema_fx.is_empty() {
                        let before = clip.power_window.as_ref().map(|_| lin.clone());
                        if !clip_ops.is_empty() {
                            lin = apply_photo_pipeline_f32(lin, &clip_ops, theme)?.0;
                        }
                        if !clip.cinema_fx.is_empty() {
                            lin = apply_cinema_fx_stack_linear(lin, &clip.cinema_fx, theme, src_t)?;
                        }
                        if let (Some(mut base_lin), Some(pw)) = (before, &clip.power_window) {
                            let mw = rasterize_power_window_mask(pw, lin.width, lin.height, local_t);
                            base_lin.blend_with_mask(&lin, &mw);
                            lin = base_lin;
                        }
                    }
                    if let Some(ref crops) = reframe_crops {
                        let [cx, cy, cw, ch] = crops
                            .get(local_idx)
                            .or_else(|| crops.last())
                            .copied()
                            .unwrap_or([0, 0, lin.width, lin.height]);
                        if cw > 0 && ch > 0 && cx < lin.width && cy < lin.height {
                            lin = crop_linear_f32(&lin, cx, cy, cw, ch)?;
                        }
                        if lin.width != width || lin.height != height {
                            lin = resize_linear_f32(&lin, width, height, None)?;
                        }
                    } else if lin.width != width || lin.height != height {
                        lin = resize_linear_f32(&lin, width, height, Some(ImageFit::Contain))?;
                    }
                    Ok(lin.to_rgba8())
                };

                let mut pending_out: VecDeque<u64> = VecDeque::new();
                let incoming_overlap_total = tail_keys.len();
                let mut overlap_pos = 0usize;
                let mut local_idx = 0usize;

                let mut emit_clip_frame = |raw_frame: RgbaImage| -> ZStudioResult<()> {
                    let mut cur = process_clip_frame(raw_frame, local_idx)?;
                    local_idx += 1;

                    // Blend head of current clip with LZ4-cached tail of previous clip!
                    if let Some(prev_key) = tail_keys.pop_front() {
                        overlap_pos += 1;
                        let frac = (overlap_pos as f32) / ((incoming_overlap_total + 1) as f32);
                        if let Some(prev_raw) = cache.get(prev_key)
                            && let Ok(prev_img) = RgbaImage::from_raw(width, height, prev_raw)
                        {
                            cur = if matches!(incoming_trans, NleTransitionKind::MorphCut) {
                                interpolate_frame_optical_flow(&prev_img, &cur, frac)
                            } else {
                                let a_pm = rgba8_to_premul_pixmap(
                                    prev_img.width,
                                    prev_img.height,
                                    &prev_img.pixels,
                                    width,
                                    height,
                                )?;
                                let b_pm = rgba8_to_premul_pixmap(
                                    cur.width,
                                    cur.height,
                                    &cur.pixels,
                                    width,
                                    height,
                                )?;
                                let blended = composite_pixmaps_transition(
                                    &a_pm,
                                    &b_pm,
                                    incoming_trans.pure_rust_transition(),
                                    frac,
                                );
                                pixmap_to_rgba_image(&blended)
                            };
                        }
                    }

                    if outgoing_trans_frames == 0 {
                        emit_post_frame(cur, &mut cache)?;
                    } else {
                        let key = STREAM_CACHE_KEY_TRANS_BASE | next_cache_seq;
                        next_cache_seq += 1;
                        cache.insert(key, &cur.pixels);
                        pending_out.push_back(key);
                        while pending_out.len() > outgoing_trans_frames {
                            if let Some(flush_key) = pending_out.pop_front()
                                && let Some(raw) = cache.get(flush_key)
                            {
                                let img = RgbaImage::from_raw(width, height, raw)?;
                                emit_post_frame(img, &mut cache)?;
                            }
                        }
                    }
                    Ok(())
                };

                if let Some(stab_spec) = clip.stabilize {
                    // Bounded-RAM chunked Warp Stabilizer (<= 128 MiB per chunk even at 4K)
                    let bytes_per_f32_frame = (dec_w as usize * dec_h as usize * 16).max(1);
                    let chunk_cap = (128 * 1024 * 1024 / bytes_per_f32_frame).clamp(8, 64);
                    let mut chunk: Vec<LinearImageF32> = Vec::with_capacity(chunk_cap);
                    while let Some(raw_frame) = src.next_frame()? {
                        chunk.push(LinearImageF32::from_rgba8(&raw_frame));
                        if chunk.len() >= chunk_cap {
                            let (stab_frames, _) = stabilize_frames_warp(&chunk, stab_spec)?;
                            chunk.clear();
                            for sf in stab_frames {
                                emit_clip_frame(sf.to_rgba8())?;
                            }
                        }
                    }
                    if !chunk.is_empty() {
                        let (stab_frames, _) = stabilize_frames_warp(&chunk, stab_spec)?;
                        for sf in stab_frames {
                            emit_clip_frame(sf.to_rgba8())?;
                        }
                    }
                } else {
                    while let Some(raw_frame) = src.next_frame()? {
                        emit_clip_frame(raw_frame)?;
                    }
                }

                // If previous clip still had unconsumed tail frames (incoming clip shorter than transition), flush them cleanly.
                while let Some(rem_key) = tail_keys.pop_front() {
                    if let Some(raw) = cache.get(rem_key) {
                        let img = RgbaImage::from_raw(width, height, raw)?;
                        emit_post_frame(img, &mut cache)?;
                    }
                }
                tail_keys = pending_out;
            }

            // Flush any remaining frames (should be empty on final clip, safe guard).
            while let Some(rem_key) = tail_keys.pop_front() {
                if let Some(raw) = cache.get(rem_key) {
                    let img = RgbaImage::from_raw(width, height, raw)?;
                    emit_post_frame(img, &mut cache)?;
                }
            }
            Ok(())
        },
    )?;

    let duration_sec = total_emitted as f64 / f64::from(fps);
    let receipt = NleReceipt {
        format: format.extension().to_string(),
        encoder_used: format!("unified_streaming_{}", ffmpeg_encoder_tag(format)),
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

/// Ensures `NleColorGrade` fields are evaluated in 32-bit float linear space when darkroom specs are set.
pub fn grade_requires_rust_linear(grade: &NleColorGrade) -> bool {
    grade.needs_rust_darkroom()
}
