//! Pure-Rust H.264 Baseline (`I_PCM` + `P_Skip`) Encoder + Fast-Start ISO-BMFF `.mp4` Muxer,
//! PCM WAV audio utilities, and optional host `ffmpeg` hardware/audio-muxing accelerator.
//!
//! Guarantees 100% zero-external-dependency `.mp4` generation on every platform via pure Rust,
//! while seamlessly leveraging host `ffmpeg` when available for broadcast-grade H.264+AAC /
//! VP9+Opus compression and synchronized Kokoro TTS voiceover muxing.

use crate::constants::{StudioVideoFormat, VideoEncoderMode};
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle_ops::STREAM_RENDER_CHUNK_FRAMES;
use crate::timeline::{CompiledMotionTimeline, StudioMotionSpec};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::{Command, Stdio};
use vello_cpu::Pixmap;
use vello_cpu::peniko::ImageAlphaType;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioVideoReceipt {
    pub format: String,
    pub encoder_used: String,
    pub width: u32,
    pub height: u32,
    pub fps: u16,
    pub total_frames: u32,
    pub duration_sec: f64,
    pub scene_count: usize,
    pub has_audio: bool,
    pub bytes: usize,
}

/// Compiles, streams bounded parallel chunks of frames (zero full-timeline RAM spike), and
/// encodes a `StudioMotionSpec` into `.mp4`, `.webm`, transparent `webm_alpha`, or `prores_4444` `.mov`
/// with optional synchronized PCM WAV narration audio.
pub fn render_studio_video(
    spec: &StudioMotionSpec,
    format: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, StudioVideoReceipt)> {
    let mut timeline = spec.compile()?;
    if let Some(wav) = audio_wav {
        timeline.attach_audio_wav(wav);
    }

    let (bytes, encoder_used, has_audio) =
        encode_timeline_streaming(&timeline, format, encoder_mode, audio_wav)?;

    let receipt = StudioVideoReceipt {
        format: format.extension().to_string(),
        encoder_used: encoder_used.to_string(),
        width: timeline.width,
        height: timeline.height,
        fps: timeline.clock.fps,
        total_frames: timeline.clock.total_frames,
        duration_sec: timeline.clock.duration_sec(),
        scene_count: timeline.scenes.len(),
        has_audio,
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

pub(crate) fn ffmpeg_encoder_tag(format: StudioVideoFormat) -> &'static str {
    match format {
        StudioVideoFormat::Mp4 => "ffmpeg_h264_mp4",
        StudioVideoFormat::Webm => "ffmpeg_vp9_webm",
        StudioVideoFormat::WebmAlpha => "ffmpeg_vp9_alpha_webm",
        StudioVideoFormat::MovAlpha => "ffmpeg_prores_4444_mov",
    }
}

/// Streams a compiled timeline in bounded parallel chunks (`STREAM_RENDER_CHUNK_FRAMES`) directly
/// into host `ffmpeg` stdin or frame-by-frame into pure-Rust H.264 Baseline MP4, keeping peak RAM
/// O(chunk_size) instead of O(total_frames).
pub fn encode_timeline_streaming(
    timeline: &CompiledMotionTimeline,
    format: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, &'static str, bool)> {
    let total_frames = timeline.clock.total_frames;
    if total_frames == 0 {
        return Err(ZStudioError::encode("cannot encode 0 frames to video"));
    }

    let try_ffmpeg = match encoder_mode {
        VideoEncoderMode::PureRust => false,
        VideoEncoderMode::Ffmpeg => true,
        VideoEncoderMode::Auto => ffmpeg_is_available(),
    };

    if try_ffmpeg {
        let stream_res = encode_stream_with_host_ffmpeg(
            timeline.width,
            timeline.height,
            timeline.clock.fps,
            format,
            audio_wav,
            |stdin| {
                let mut cursor = 0u32;
                let chunk = STREAM_RENDER_CHUNK_FRAMES as u32;
                while cursor < total_frames {
                    let count = chunk.min(total_frames - cursor);
                    let batch = timeline.render_frame_chunk(cursor, count)?;
                    for pm in batch {
                        let rgba = pm.take_rgba8(ImageAlphaType::Alpha);
                        if stdin.write_all(&rgba).is_err() {
                            return Ok(());
                        }
                    }
                    cursor += count;
                }
                Ok(())
            },
        );
        match stream_res {
            Ok(bytes) => return Ok((bytes, ffmpeg_encoder_tag(format), audio_wav.is_some())),
            Err(err) if matches!(encoder_mode, VideoEncoderMode::Ffmpeg) => return Err(err),
            Err(_) if format.requires_ffmpeg() => {
                return Err(ZStudioError::encode(format!(
                    "`{}` encoding requires host `ffmpeg` (use `format: \"mp4\"` for 100% pure-Rust encoding)",
                    format.extension()
                )));
            }
            Err(_) => {
                // Seamless fallback to pure-Rust streaming H.264 MP4!
            }
        }
    }

    if format.requires_ffmpeg() {
        return Err(ZStudioError::encode(format!(
            "`{}` encoding requires host `ffmpeg`; switch to `format: \"mp4\"` for 100% pure-Rust encoding",
            format.extension()
        )));
    }

    let mp4_bytes = encode_timeline_to_pure_rust_mp4_streaming(timeline)?;
    Ok((mp4_bytes, "pure_rust_h264_mp4", false))
}

/// Encodes ordered `Pixmap` frames into `.mp4`, `.webm`, `webm_alpha`, or `prores_4444` `.mov`
/// using either host `ffmpeg` (when selected/available) or the 100% pure-Rust H.264 Baseline MP4 muxer.
pub fn encode_pixmaps_to_video(
    frames: &[Pixmap],
    width: u32,
    height: u32,
    fps: u16,
    format: StudioVideoFormat,
    encoder_mode: VideoEncoderMode,
    audio_wav: Option<&[u8]>,
) -> ZStudioResult<(Vec<u8>, &'static str, bool)> {
    if frames.is_empty() {
        return Err(ZStudioError::encode("cannot encode 0 frames to video"));
    }

    let try_ffmpeg = match encoder_mode {
        VideoEncoderMode::PureRust => false,
        VideoEncoderMode::Ffmpeg => true,
        VideoEncoderMode::Auto => ffmpeg_is_available(),
    };

    if try_ffmpeg {
        let res = encode_stream_with_host_ffmpeg(width, height, fps, format, audio_wav, |stdin| {
            for pm in frames {
                let rgba = pm.clone().take_rgba8(ImageAlphaType::Alpha);
                if stdin.write_all(&rgba).is_err() {
                    break;
                }
            }
            Ok(())
        });
        match res {
            Ok(bytes) => return Ok((bytes, ffmpeg_encoder_tag(format), audio_wav.is_some())),
            Err(err) if matches!(encoder_mode, VideoEncoderMode::Ffmpeg) => return Err(err),
            Err(_) if format.requires_ffmpeg() => {
                return Err(ZStudioError::encode(format!(
                    "`{}` encoding requires host `ffmpeg` (use `format: \"mp4\"` for 100% pure-Rust encoding)",
                    format.extension()
                )));
            }
            Err(_) => {
                // Fall through seamlessly to 100% pure-Rust H.264 MP4!
            }
        }
    }

    if format.requires_ffmpeg() {
        return Err(ZStudioError::encode(format!(
            "`{}` encoding requires host `ffmpeg`; switch to `format: \"mp4\"` for 100% pure-Rust encoding",
            format.extension()
        )));
    }

    let mp4_bytes = encode_pixmaps_to_pure_rust_mp4(frames, width, height, fps)?;
    Ok((mp4_bytes, "pure_rust_h264_mp4", false))
}

pub fn ffmpeg_is_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(crate) fn append_ffmpeg_video_codec_args(
    cmd: &mut Command,
    format: StudioVideoFormat,
    gop_str: Option<&str>,
    has_audio: bool,
    shortest: bool,
) {
    match format {
        StudioVideoFormat::Mp4 => {
            cmd.args([
                "-c:v",
                "libx264",
                "-profile:v",
                "high",
                "-level",
                "4.2",
                "-preset",
                "medium",
                "-crf",
                "17",
            ]);
            if let Some(g) = gop_str {
                cmd.args(["-g", g]);
            }
            cmd.args([
                "-bf",
                "2",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-movflags",
                "+faststart",
            ]);
            if has_audio {
                cmd.args(["-c:a", "aac", "-b:a", "192k"]);
                if shortest {
                    cmd.arg("-shortest");
                }
            }
        }
        StudioVideoFormat::Webm => {
            cmd.args([
                "-c:v",
                "libvpx-vp9",
                "-crf",
                "24",
                "-b:v",
                "0",
                "-deadline",
                "good",
                "-cpu-used",
                "2",
            ]);
            if let Some(g) = gop_str {
                cmd.args(["-g", g]);
            }
            cmd.args([
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
            ]);
            if has_audio {
                cmd.args(["-c:a", "libopus", "-b:a", "128k"]);
                if shortest {
                    cmd.arg("-shortest");
                }
            }
        }
        StudioVideoFormat::WebmAlpha => {
            cmd.args([
                "-c:v",
                "libvpx-vp9",
                "-crf",
                "22",
                "-b:v",
                "0",
                "-auto-alt-ref",
                "0",
                "-deadline",
                "good",
                "-cpu-used",
                "2",
            ]);
            if let Some(g) = gop_str {
                cmd.args(["-g", g]);
            }
            cmd.args(["-pix_fmt", "yuva420p"]);
            if has_audio {
                cmd.args(["-c:a", "libopus", "-b:a", "128k"]);
                if shortest {
                    cmd.arg("-shortest");
                }
            }
        }
        StudioVideoFormat::MovAlpha => {
            cmd.args([
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4",
                "-vendor",
                "apl0",
                "-pix_fmt",
                "yuva444p10le",
            ]);
            if has_audio {
                cmd.args(["-c:a", "pcm_s16le"]);
                if shortest {
                    cmd.arg("-shortest");
                }
            }
        }
    }
}

pub(crate) fn encode_stream_with_host_ffmpeg<F>(
    width: u32,
    height: u32,
    fps: u16,
    format: StudioVideoFormat,
    audio_wav: Option<&[u8]>,
    write_frames: F,
) -> ZStudioResult<Vec<u8>>
where
    F: FnOnce(&mut std::process::ChildStdin) -> ZStudioResult<()>,
{
    let unique = format!(
        "zenko_zstudio_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let tmp_dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&tmp_dir)?;

    let result = (|| -> ZStudioResult<Vec<u8>> {
        let out_path = tmp_dir.join(format!("out.{}", format.extension()));
        let audio_path = if let Some(wav) = audio_wav {
            let p = tmp_dir.join("narration.wav");
            std::fs::write(&p, wav)?;
            Some(p)
        } else {
            None
        };

        let even_w = (width + 1) & !1;
        let even_h = (height + 1) & !1;
        let pad_color = if format.has_alpha() {
            "black@0.0"
        } else {
            "black"
        };
        let vf = if even_w != width || even_h != height {
            if format.has_alpha() {
                format!("pad={even_w}:{even_h}:0:0:color={pad_color}")
            } else {
                format!("pad={even_w}:{even_h}:0:0:color={pad_color},scale=out_color_matrix=bt709")
            }
        } else if format.has_alpha() {
            "null".to_string()
        } else {
            "scale=out_color_matrix=bt709".to_string()
        };
        let gop_str = (u32::from(fps.max(1)) * 2).clamp(24, 120).to_string();

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{width}x{height}"),
            "-framerate",
            &fps.max(1).to_string(),
            "-i",
            "pipe:0",
        ]);
        if let Some(ref ap) = audio_path {
            cmd.arg("-i").arg(ap);
        }
        cmd.args(["-vf", &vf]);
        append_ffmpeg_video_codec_args(&mut cmd, format, Some(&gop_str), audio_path.is_some(), true);

        cmd.arg(&out_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| ZStudioError::encode(format!("failed to spawn ffmpeg: {e}")))?;

        let mut stream_err: Option<ZStudioError> = None;
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(err) = write_frames(&mut stdin) {
                stream_err = Some(err);
            }
            let _ = stdin.flush();
        }

        let output = child
            .wait_with_output()
            .map_err(|e| ZStudioError::encode(format!("ffmpeg wait failed: {e}")))?;
        if let Some(err) = stream_err {
            return Err(err);
        }
        if !output.status.success() {
            let err_msg = String::from_utf8_lossy(&output.stderr);
            return Err(ZStudioError::encode(format!(
                "ffmpeg failed ({}): {}",
                output.status,
                err_msg.trim()
            )));
        }

        Ok(std::fs::read(&out_path)?)
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

fn encode_timeline_to_pure_rust_mp4_streaming(
    timeline: &CompiledMotionTimeline,
) -> ZStudioResult<Vec<u8>> {
    let total_frames = timeline.clock.total_frames;
    if total_frames == 0 {
        return Err(ZStudioError::encode("cannot encode 0 frames to MP4"));
    }
    let width = timeline.width;
    let height = timeline.height;
    let coded_w = (width + 1) & !1;
    let coded_h = (height + 1) & !1;
    let mb_w = coded_w.div_ceil(16);
    let mb_h = coded_h.div_ceil(16);
    let fps_u32 = u32::from(timeline.clock.fps.max(1));

    let sps = build_sps_nal(mb_w, mb_h, coded_w, coded_h, fps_u32);
    let pps = build_pps_nal();
    let gop = (fps_u32 * 2).clamp(12, 60);
    let mut prev_yuv: Option<Yuv420Frame> = None;
    let mut samples: Vec<Vec<u8>> = Vec::with_capacity(total_frames as usize);
    let mut sync_samples: Vec<u32> = Vec::new();
    let mut idr_id = 0u32;

    let chunk = STREAM_RENDER_CHUNK_FRAMES as u32;
    let mut cursor = 0u32;
    while cursor < total_frames {
        let count = chunk.min(total_frames - cursor);
        let batch = timeline.render_frame_chunk(cursor, count)?;
        for (local_i, pm) in batch.into_iter().enumerate() {
            let idx = (cursor as usize) + local_i;
            let rgba = pm.take_rgba8(ImageAlphaType::Alpha);
            let yuv = rgba_to_yuv420p(&rgba, width, height, mb_w * 16, mb_h * 16);
            let is_idr = idx == 0 || (idx as u32).is_multiple_of(gop);
            let nal = if is_idr {
                sync_samples.push((idx + 1) as u32);
                let n = encode_idr_i_slice(&yuv, mb_w, mb_h, idr_id);
                idr_id = (idr_id + 1) & 0xFFFF;
                n
            } else if let Some(ref prev) = prev_yuv {
                let frame_num = ((idx as u32) % gop) & 0xFF;
                encode_p_slice(&yuv, prev, mb_w, mb_h, frame_num)
            } else {
                sync_samples.push((idx + 1) as u32);
                encode_idr_i_slice(&yuv, mb_w, mb_h, 0)
            };
            let mut avcc_sample = Vec::with_capacity(4 + nal.len());
            avcc_sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            avcc_sample.extend_from_slice(&nal);
            samples.push(avcc_sample);
            prev_yuv = Some(yuv);
        }
        cursor += count;
    }

    Ok(mux_avc_to_faststart_mp4(
        coded_w,
        coded_h,
        fps_u32,
        &sps,
        &pps,
        &samples,
        &sync_samples,
    ))
}

// ============================================================================
// 100% Pure-Rust H.264 Baseline (I_PCM + P_Skip) + Fast-Start ISO-BMFF MP4
// ============================================================================

/// Encodes premultiplied `Pixmap` frames directly into a standards-compliant, fast-start
/// H.264 Baseline (`avc1.42c028`) `.mp4` file in 100% safe pure Rust (zero external binaries!).
///
/// Uses `I_PCM` macroblocks on keyframes and `mb_skip_run` (`P_Skip`) on subsequent frames so
/// unchanged screen regions compress to ~0 bytes while crisp vector text stays 100% lossless.
pub fn encode_pixmaps_to_pure_rust_mp4(
    frames: &[Pixmap],
    width: u32,
    height: u32,
    fps: u16,
) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::encode("cannot encode 0 frames to MP4"));
    }
    let coded_w = (width + 1) & !1;
    let coded_h = (height + 1) & !1;
    let mb_w = coded_w.div_ceil(16);
    let mb_h = coded_h.div_ceil(16);
    let fps_u32 = u32::from(fps.max(1));

    let sps = build_sps_nal(mb_w, mb_h, coded_w, coded_h, fps_u32);
    let pps = build_pps_nal();

    let gop = (fps_u32 * 2).clamp(12, 60);
    let mut prev_yuv: Option<Yuv420Frame> = None;
    let mut samples: Vec<Vec<u8>> = Vec::with_capacity(frames.len());
    let mut sync_samples: Vec<u32> = Vec::new();
    let mut idr_id = 0u32;

    for (idx, pm) in frames.iter().enumerate() {
        let rgba = pm.clone().take_rgba8(ImageAlphaType::Alpha);
        let yuv = rgba_to_yuv420p(&rgba, width, height, mb_w * 16, mb_h * 16);
        let is_idr = idx == 0 || (idx as u32).is_multiple_of(gop);
        let nal = if is_idr {
            sync_samples.push((idx + 1) as u32);
            let n = encode_idr_i_slice(&yuv, mb_w, mb_h, idr_id);
            idr_id = (idr_id + 1) & 0xFFFF;
            n
        } else if let Some(ref prev) = prev_yuv {
            let frame_num = ((idx as u32) % gop) & 0xFF;
            encode_p_slice(&yuv, prev, mb_w, mb_h, frame_num)
        } else {
            sync_samples.push((idx + 1) as u32);
            encode_idr_i_slice(&yuv, mb_w, mb_h, 0)
        };
        // Wrap single slice NAL in AVCC 4-byte length prefix
        let mut avcc_sample = Vec::with_capacity(4 + nal.len());
        avcc_sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        avcc_sample.extend_from_slice(&nal);
        samples.push(avcc_sample);
        prev_yuv = Some(yuv);
    }

    Ok(mux_avc_to_faststart_mp4(
        coded_w,
        coded_h,
        fps_u32,
        &sps,
        &pps,
        &samples,
        &sync_samples,
    ))
}

struct Yuv420Frame {
    stride_y: usize,
    stride_uv: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

fn rgba_to_yuv420p(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    padded_w: u32,
    padded_h: u32,
) -> Yuv420Frame {
    let sw = src_w as usize;
    let sh = src_h as usize;
    let pw = padded_w as usize;
    let ph = padded_h as usize;
    let uv_w = pw / 2;
    let uv_h = ph / 2;

    let mut y = vec![16u8; pw * ph];
    let mut u = vec![128u8; uv_w * uv_h];
    let mut v = vec![128u8; uv_w * uv_h];

    for py in 0..ph {
        let sy = py.min(sh.saturating_sub(1));
        for px in 0..pw {
            let sx = px.min(sw.saturating_sub(1));
            let base = (sy * sw + sx) * 4;
            let r = i32::from(rgba[base]);
            let g = i32::from(rgba[base + 1]);
            let b = i32::from(rgba[base + 2]);
            // BT.709 studio-swing Y' in [16, 235] (matches HD players and SPS VUI bt709 tags)
            let yy = ((47 * r + 157 * g + 16 * b + 128) >> 8) + 16;
            y[py * pw + px] = yy.clamp(16, 235) as u8;
        }
    }

    for uy in 0..uv_h {
        let sy0 = (uy * 2).min(sh.saturating_sub(1));
        let sy1 = (uy * 2 + 1).min(sh.saturating_sub(1));
        for ux in 0..uv_w {
            let sx0 = (ux * 2).min(sw.saturating_sub(1));
            let sx1 = (ux * 2 + 1).min(sw.saturating_sub(1));
            let mut r_sum = 0i32;
            let mut g_sum = 0i32;
            let mut b_sum = 0i32;
            for (sy, sx) in [(sy0, sx0), (sy0, sx1), (sy1, sx0), (sy1, sx1)] {
                let base = (sy * sw + sx) * 4;
                r_sum += i32::from(rgba[base]);
                g_sum += i32::from(rgba[base + 1]);
                b_sum += i32::from(rgba[base + 2]);
            }
            let r = r_sum >> 2;
            let g = g_sum >> 2;
            let b = b_sum >> 2;
            // BT.709 studio-swing Cb/Cr in [16, 240]
            let cb = ((-26 * r - 87 * g + 112 * b + 128) >> 8) + 128;
            let cr = ((112 * r - 102 * g - 10 * b + 128) >> 8) + 128;
            u[uy * uv_w + ux] = cb.clamp(16, 240) as u8;
            v[uy * uv_w + ux] = cr.clamp(16, 240) as u8;
        }
    }

    Yuv420Frame {
        stride_y: pw,
        stride_uv: uv_w,
        y,
        u,
        v,
    }
}

struct BitWriter {
    buf: Vec<u8>,
    cur: u8,
    bits: u8,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
            cur: 0,
            bits: 0,
        }
    }

    fn write_bit(&mut self, bit: bool) {
        self.cur = (self.cur << 1) | u8::from(bit);
        self.bits += 1;
        if self.bits == 8 {
            self.buf.push(self.cur);
            self.cur = 0;
            self.bits = 0;
        }
    }

    fn write_bits(&mut self, val: u32, count: u8) {
        for shift in (0..count).rev() {
            self.write_bit(((val >> shift) & 1) != 0);
        }
    }

    fn write_ue(&mut self, val: u32) {
        let code = u64::from(val) + 1;
        let bit_len = 64 - code.leading_zeros();
        let leading_zeros = bit_len - 1;
        for _ in 0..leading_zeros {
            self.write_bit(false);
        }
        for shift in (0..bit_len).rev() {
            self.write_bit(((code >> shift) & 1) != 0);
        }
    }

    fn write_se(&mut self, val: i32) {
        let code = if val <= 0 {
            (-val as u32) * 2
        } else {
            (val as u32) * 2 - 1
        };
        self.write_ue(code);
    }

    fn align_zero_bits(&mut self) {
        while self.bits != 0 {
            self.write_bit(false);
        }
    }

    fn write_raw_bytes_aligned(&mut self, bytes: &[u8]) {
        self.align_zero_bits();
        self.buf.extend_from_slice(bytes);
    }

    fn finish_rbsp(mut self, nal_header: u8) -> Vec<u8> {
        // RBSP stop one-bit + zero pad to byte boundary
        self.write_bit(true);
        self.align_zero_bits();
        // Emulation-prevention byte (`0x03`) escaping per ISO/IEC 14496-10 §7.4.1
        let mut nal = Vec::with_capacity(self.buf.len() + 16);
        nal.push(nal_header);
        let mut zeros = 0u8;
        for b in self.buf {
            if zeros == 2 && b <= 3 {
                nal.push(0x03);
                zeros = 0;
            }
            nal.push(b);
            if b == 0 {
                zeros = zeros.saturating_add(1).min(2);
            } else {
                zeros = 0;
            }
        }
        nal
    }
}

fn build_sps_nal(mb_w: u32, mb_h: u32, coded_w: u32, coded_h: u32, fps: u32) -> Vec<u8> {
    let mut bw = BitWriter::with_capacity(32);
    bw.write_bits(66, 8); // profile_idc = Baseline (66)
    bw.write_bits(0xC0, 8); // constraint_set0_flag=1, constraint_set1_flag=1
    bw.write_bits(40, 8); // level_idc = 4.0 (supports up to 1920x1088 @ 30fps)
    bw.write_ue(0); // seq_parameter_set_id
    bw.write_ue(4); // log2_max_frame_num_minus4 = 4 (8-bit frame_num 0..255; prevents wrap for gop <= 60)
    bw.write_ue(2); // pic_order_cnt_type = 2 (no POC fields in slice header)
    bw.write_ue(1); // max_num_ref_frames = 1
    bw.write_bit(false); // gaps_in_frame_num_value_allowed_flag
    bw.write_ue(mb_w.saturating_sub(1)); // pic_width_in_mbs_minus1
    bw.write_ue(mb_h.saturating_sub(1)); // pic_height_in_map_units_minus1
    bw.write_bit(true); // frame_mbs_only_flag = 1
    bw.write_bit(true); // direct_8x8_inference_flag = 1

    let crop_r = (mb_w * 16).saturating_sub(coded_w) / 2;
    let crop_b = (mb_h * 16).saturating_sub(coded_h) / 2;
    if crop_r > 0 || crop_b > 0 {
        bw.write_bit(true); // frame_cropping_flag
        bw.write_ue(0); // left
        bw.write_ue(crop_r); // right
        bw.write_ue(0); // top
        bw.write_ue(crop_b); // bottom
    } else {
        bw.write_bit(false);
    }

    // VUI colorimetry (BT.709) & exact frame rate timing info
    bw.write_bit(true); // vui_parameters_present_flag
    bw.write_bit(false); // aspect_ratio_info_present_flag
    bw.write_bit(false); // overscan_info_present_flag
    bw.write_bit(true); // video_signal_type_present_flag
    bw.write_bits(5, 3); // video_format = Unspecified (5)
    bw.write_bit(false); // video_full_range_flag = 0 (studio swing)
    bw.write_bit(true); // colour_description_present_flag
    bw.write_bits(1, 8); // colour_primaries = BT.709 (1)
    bw.write_bits(1, 8); // transfer_characteristics = BT.709 (1)
    bw.write_bits(1, 8); // matrix_coefficients = BT.709 (1)
    bw.write_bit(false); // chroma_loc_info_present_flag
    bw.write_bit(true); // timing_info_present_flag
    bw.write_bits(1, 32); // num_units_in_tick
    bw.write_bits(fps.saturating_mul(2), 32); // time_scale
    bw.write_bit(true); // fixed_frame_rate_flag
    bw.write_bit(false); // nal_hrd_parameters_present_flag
    bw.write_bit(false); // vcl_hrd_parameters_present_flag
    bw.write_bit(false); // pic_struct_present_flag
    bw.write_bit(false); // bitstream_restriction_flag

    bw.finish_rbsp(0x67)
}

fn build_pps_nal() -> Vec<u8> {
    let mut bw = BitWriter::with_capacity(16);
    bw.write_ue(0); // pic_parameter_set_id
    bw.write_ue(0); // seq_parameter_set_id
    bw.write_bit(false); // entropy_coding_mode_flag = 0 (CAVLC)
    bw.write_bit(false); // bottom_field_pic_order_in_frame_present_flag
    bw.write_ue(0); // num_slice_groups_minus1
    bw.write_ue(0); // num_ref_idx_l0_default_active_minus1
    bw.write_ue(0); // num_ref_idx_l1_default_active_minus1
    bw.write_bit(false); // weighted_pred_flag
    bw.write_bits(0, 2); // weighted_bipred_idc
    bw.write_se(0); // pic_init_qp_minus26
    bw.write_se(0); // pic_init_qs_minus26
    bw.write_se(0); // chroma_qp_index_offset
    bw.write_bit(true); // deblocking_filter_control_present_flag
    bw.write_bit(false); // constrained_intra_pred_flag
    bw.write_bit(false); // redundant_pic_cnt_present_flag
    bw.finish_rbsp(0x68)
}

fn write_macroblock_pcm(bw: &mut BitWriter, yuv: &Yuv420Frame, mb_x: usize, mb_y: usize) {
    bw.align_zero_bits();
    let y0 = mb_y * 16;
    let x0 = mb_x * 16;
    for row in 0..16 {
        let start = (y0 + row) * yuv.stride_y + x0;
        bw.write_raw_bytes_aligned(&yuv.y[start..start + 16]);
    }
    let uv_y0 = mb_y * 8;
    let uv_x0 = mb_x * 8;
    for row in 0..8 {
        let start = (uv_y0 + row) * yuv.stride_uv + uv_x0;
        bw.write_raw_bytes_aligned(&yuv.u[start..start + 8]);
    }
    for row in 0..8 {
        let start = (uv_y0 + row) * yuv.stride_uv + uv_x0;
        bw.write_raw_bytes_aligned(&yuv.v[start..start + 8]);
    }
}

fn macroblock_unchanged(
    cur: &Yuv420Frame,
    prev: &Yuv420Frame,
    mb_x: usize,
    mb_y: usize,
) -> bool {
    let y0 = mb_y * 16;
    let x0 = mb_x * 16;
    for row in 0..16 {
        let start = (y0 + row) * cur.stride_y + x0;
        if cur.y[start..start + 16] != prev.y[start..start + 16] {
            return false;
        }
    }
    let uv_y0 = mb_y * 8;
    let uv_x0 = mb_x * 8;
    for row in 0..8 {
        let start = (uv_y0 + row) * cur.stride_uv + uv_x0;
        if cur.u[start..start + 8] != prev.u[start..start + 8]
            || cur.v[start..start + 8] != prev.v[start..start + 8]
        {
            return false;
        }
    }
    true
}

fn encode_idr_i_slice(yuv: &Yuv420Frame, mb_w: u32, mb_h: u32, idr_pic_id: u32) -> Vec<u8> {
    let total_mbs = (mb_w * mb_h) as usize;
    let mut bw = BitWriter::with_capacity(total_mbs * 386 + 32);
    bw.write_ue(0); // first_mb_in_slice
    bw.write_ue(7); // slice_type = I (all I)
    bw.write_ue(0); // pic_parameter_set_id
    bw.write_bits(0, 8); // frame_num = 0 for IDR (8-bit)
    bw.write_ue(idr_pic_id);
    // dec_ref_pic_marking for IDR
    bw.write_bit(false); // no_output_of_prior_pics_flag
    bw.write_bit(false); // long_term_reference_flag
    bw.write_se(0); // slice_qp_delta
    bw.write_ue(1); // disable_deblocking_filter_idc = 1 (disabled for sharp lossless PCM)

    for mby in 0..(mb_h as usize) {
        for mbx in 0..(mb_w as usize) {
            bw.write_ue(25); // I_PCM
            write_macroblock_pcm(&mut bw, yuv, mbx, mby);
        }
    }
    bw.finish_rbsp(0x65)
}

fn encode_p_slice(
    cur: &Yuv420Frame,
    prev: &Yuv420Frame,
    mb_w: u32,
    mb_h: u32,
    frame_num: u32,
) -> Vec<u8> {
    let mut bw = BitWriter::with_capacity(((mb_w * mb_h) as usize) * 64 + 32);
    bw.write_ue(0); // first_mb_in_slice
    bw.write_ue(5); // slice_type = P (all P)
    bw.write_ue(0); // pic_parameter_set_id
    bw.write_bits(frame_num & 0xFF, 8); // frame_num (8-bit)
    bw.write_bit(false); // num_ref_idx_active_override_flag
    bw.write_bit(false); // ref_pic_list_modification_flag_l0
    bw.write_bit(false); // adaptive_ref_pic_marking_mode_flag (nal_ref_idc != 0)
    bw.write_se(0); // slice_qp_delta
    bw.write_ue(1); // disable_deblocking_filter_idc = 1

    let mut skip_run = 0u32;
    for mby in 0..(mb_h as usize) {
        for mbx in 0..(mb_w as usize) {
            if macroblock_unchanged(cur, prev, mbx, mby) {
                skip_run += 1;
            } else {
                bw.write_ue(skip_run);
                skip_run = 0;
                bw.write_ue(30); // P-slice I_PCM = 5 + 25
                write_macroblock_pcm(&mut bw, cur, mbx, mby);
            }
        }
    }
    if skip_run > 0 {
        bw.write_ue(skip_run);
    }
    bw.finish_rbsp(0x41)
}

fn mp4_box(fourcc: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let size = (8 + body.len()) as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(body);
    out
}

fn mp4_full_box(fourcc: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::with_capacity(4 + body.len());
    inner.push(version);
    inner.push(((flags >> 16) & 0xff) as u8);
    inner.push(((flags >> 8) & 0xff) as u8);
    inner.push((flags & 0xff) as u8);
    inner.extend_from_slice(body);
    mp4_box(fourcc, &inner)
}

fn mux_avc_to_faststart_mp4(
    width: u32,
    height: u32,
    fps: u32,
    sps: &[u8],
    pps: &[u8],
    samples: &[Vec<u8>],
    sync_samples: &[u32],
) -> Vec<u8> {
    let timescale = fps.saturating_mul(1000).max(1000);
    let sample_delta = 1000u32;
    let total_duration = (samples.len() as u32).saturating_mul(sample_delta);

    // 1. ftyp box
    let mut ftyp_body = Vec::with_capacity(20);
    ftyp_body.extend_from_slice(b"isom");
    ftyp_body.extend_from_slice(&512u32.to_be_bytes());
    ftyp_body.extend_from_slice(b"isomiso2avc1mp41");
    let ftyp = mp4_box(b"ftyp", &ftyp_body);

    // Helper to build moov with given mdat payload start offset
    let build_moov = |mdat_data_offset: u32| -> Vec<u8> {
        // mvhd (version 0)
        let mut mvhd_b = Vec::with_capacity(96);
        mvhd_b.extend_from_slice(&0u32.to_be_bytes()); // creation
        mvhd_b.extend_from_slice(&0u32.to_be_bytes()); // modification
        mvhd_b.extend_from_slice(&timescale.to_be_bytes());
        mvhd_b.extend_from_slice(&total_duration.to_be_bytes());
        mvhd_b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
        mvhd_b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
        mvhd_b.extend_from_slice(&[0u8; 10]); // reserved
        // unity 3x3 matrix
        for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            mvhd_b.extend_from_slice(&v.to_be_bytes());
        }
        mvhd_b.extend_from_slice(&[0u8; 24]); // pre_defined
        mvhd_b.extend_from_slice(&2u32.to_be_bytes()); // next_track_ID
        let mvhd = mp4_full_box(b"mvhd", 0, 0, &mvhd_b);

        // tkhd (version 0, flags = 3: enabled + in_movie)
        let mut tkhd_b = Vec::with_capacity(80);
        tkhd_b.extend_from_slice(&0u32.to_be_bytes());
        tkhd_b.extend_from_slice(&0u32.to_be_bytes());
        tkhd_b.extend_from_slice(&1u32.to_be_bytes()); // track_ID
        tkhd_b.extend_from_slice(&0u32.to_be_bytes()); // reserved
        tkhd_b.extend_from_slice(&total_duration.to_be_bytes());
        tkhd_b.extend_from_slice(&[0u8; 8]); // reserved
        tkhd_b.extend_from_slice(&0u16.to_be_bytes()); // layer
        tkhd_b.extend_from_slice(&0u16.to_be_bytes()); // alt group
        tkhd_b.extend_from_slice(&0u16.to_be_bytes()); // volume
        tkhd_b.extend_from_slice(&0u16.to_be_bytes()); // reserved
        for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            tkhd_b.extend_from_slice(&v.to_be_bytes());
        }
        tkhd_b.extend_from_slice(&(width << 16).to_be_bytes());
        tkhd_b.extend_from_slice(&(height << 16).to_be_bytes());
        let tkhd = mp4_full_box(b"tkhd", 0, 3, &tkhd_b);

        // mdhd
        let mut mdhd_b = Vec::with_capacity(20);
        mdhd_b.extend_from_slice(&0u32.to_be_bytes());
        mdhd_b.extend_from_slice(&0u32.to_be_bytes());
        mdhd_b.extend_from_slice(&timescale.to_be_bytes());
        mdhd_b.extend_from_slice(&total_duration.to_be_bytes());
        mdhd_b.extend_from_slice(&0x55C4u16.to_be_bytes()); // "und"
        mdhd_b.extend_from_slice(&0u16.to_be_bytes());
        let mdhd = mp4_full_box(b"mdhd", 0, 0, &mdhd_b);

        // hdlr
        let mut hdlr_b = Vec::with_capacity(32);
        hdlr_b.extend_from_slice(&0u32.to_be_bytes());
        hdlr_b.extend_from_slice(b"vide");
        hdlr_b.extend_from_slice(&[0u8; 12]);
        hdlr_b.extend_from_slice(b"Zenko ZStudio Video\0");
        let hdlr = mp4_full_box(b"hdlr", 0, 0, &hdlr_b);

        // vmhd (flags = 1)
        let vmhd = mp4_full_box(b"vmhd", 0, 1, &[0u8; 8]);

        // dinf -> dref -> url
        let url_box = mp4_full_box(b"url ", 0, 1, &[]);
        let mut dref_b = Vec::with_capacity(4 + url_box.len());
        dref_b.extend_from_slice(&1u32.to_be_bytes());
        dref_b.extend_from_slice(&url_box);
        let dref = mp4_full_box(b"dref", 0, 0, &dref_b);
        let dinf = mp4_box(b"dinf", &dref);

        // avcC configuration box
        let mut avcc_b = Vec::with_capacity(11 + sps.len() + pps.len());
        avcc_b.push(1); // configurationVersion
        avcc_b.push(*sps.get(1).unwrap_or(&66)); // AVCProfileIndication
        avcc_b.push(*sps.get(2).unwrap_or(&0xC0)); // profile_compatibility
        avcc_b.push(*sps.get(3).unwrap_or(&40)); // AVCLevelIndication
        avcc_b.push(0xFF); // 4-byte NAL length size minus 1 = 3
        avcc_b.push(0xE1); // 1 SPS
        avcc_b.extend_from_slice(&(sps.len() as u16).to_be_bytes());
        avcc_b.extend_from_slice(sps);
        avcc_b.push(1); // 1 PPS
        avcc_b.extend_from_slice(&(pps.len() as u16).to_be_bytes());
        avcc_b.extend_from_slice(pps);
        let avcc = mp4_box(b"avcC", &avcc_b);

        // avc1 visual sample entry
        let mut avc1_b = Vec::with_capacity(78 + avcc.len());
        avc1_b.extend_from_slice(&[0u8; 6]); // reserved
        avc1_b.extend_from_slice(&1u16.to_be_bytes()); // data_reference_index
        avc1_b.extend_from_slice(&[0u8; 16]); // pre_defined + reserved
        avc1_b.extend_from_slice(&(width as u16).to_be_bytes());
        avc1_b.extend_from_slice(&(height as u16).to_be_bytes());
        avc1_b.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi horiz
        avc1_b.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi vert
        avc1_b.extend_from_slice(&0u32.to_be_bytes()); // reserved
        avc1_b.extend_from_slice(&1u16.to_be_bytes()); // frame_count
        avc1_b.extend_from_slice(&[0u8; 32]); // compressorname
        avc1_b.extend_from_slice(&0x0018u16.to_be_bytes()); // depth = 24
        avc1_b.extend_from_slice(&(-1i16).to_be_bytes()); // pre_defined = -1
        avc1_b.extend_from_slice(&avcc);
        let avc1 = mp4_box(b"avc1", &avc1_b);

        let mut stsd_b = Vec::with_capacity(4 + avc1.len());
        stsd_b.extend_from_slice(&1u32.to_be_bytes());
        stsd_b.extend_from_slice(&avc1);
        let stsd = mp4_full_box(b"stsd", 0, 0, &stsd_b);

        // stts: single run of all frames at constant delta
        let mut stts_b = Vec::with_capacity(12);
        stts_b.extend_from_slice(&1u32.to_be_bytes());
        stts_b.extend_from_slice(&(samples.len() as u32).to_be_bytes());
        stts_b.extend_from_slice(&sample_delta.to_be_bytes());
        let stts = mp4_full_box(b"stts", 0, 0, &stts_b);

        // stss: keyframe sync table
        let mut stss_b = Vec::with_capacity(4 + sync_samples.len() * 4);
        stss_b.extend_from_slice(&(sync_samples.len() as u32).to_be_bytes());
        for &s in sync_samples {
            stss_b.extend_from_slice(&s.to_be_bytes());
        }
        let stss = mp4_full_box(b"stss", 0, 0, &stss_b);

        // stsc: 1 sample per chunk
        let mut stsc_b = Vec::with_capacity(16);
        stsc_b.extend_from_slice(&1u32.to_be_bytes());
        stsc_b.extend_from_slice(&1u32.to_be_bytes()); // first_chunk
        stsc_b.extend_from_slice(&1u32.to_be_bytes()); // samples_per_chunk
        stsc_b.extend_from_slice(&1u32.to_be_bytes()); // sample_description_index
        let stsc = mp4_full_box(b"stsc", 0, 0, &stsc_b);

        // stsz: per-sample byte lengths
        let mut stsz_b = Vec::with_capacity(8 + samples.len() * 4);
        stsz_b.extend_from_slice(&0u32.to_be_bytes()); // variable sizes
        stsz_b.extend_from_slice(&(samples.len() as u32).to_be_bytes());
        for s in samples {
            stsz_b.extend_from_slice(&(s.len() as u32).to_be_bytes());
        }
        let stsz = mp4_full_box(b"stsz", 0, 0, &stsz_b);

        // stco: chunk byte offsets into mdat
        let mut stco_b = Vec::with_capacity(4 + samples.len() * 4);
        stco_b.extend_from_slice(&(samples.len() as u32).to_be_bytes());
        let mut offset = mdat_data_offset;
        for s in samples {
            stco_b.extend_from_slice(&offset.to_be_bytes());
            offset = offset.saturating_add(s.len() as u32);
        }
        let stco = mp4_full_box(b"stco", 0, 0, &stco_b);

        let mut stbl_b = Vec::new();
        for b in [stsd, stts, stss, stsc, stsz, stco] {
            stbl_b.extend_from_slice(&b);
        }
        let stbl = mp4_box(b"stbl", &stbl_b);

        let mut minf_b = Vec::new();
        minf_b.extend_from_slice(&vmhd);
        minf_b.extend_from_slice(&dinf);
        minf_b.extend_from_slice(&stbl);
        let minf = mp4_box(b"minf", &minf_b);

        let mut mdia_b = Vec::new();
        mdia_b.extend_from_slice(&mdhd);
        mdia_b.extend_from_slice(&hdlr);
        mdia_b.extend_from_slice(&minf);
        let mdia = mp4_box(b"mdia", &mdia_b);

        let mut trak_b = Vec::new();
        trak_b.extend_from_slice(&tkhd);
        trak_b.extend_from_slice(&mdia);
        let trak = mp4_box(b"trak", &trak_b);

        let mut moov_b = Vec::new();
        moov_b.extend_from_slice(&mvhd);
        moov_b.extend_from_slice(&trak);
        mp4_box(b"moov", &moov_b)
    };

    // Pass 1: measure exact `moov` size so `stco` points straight to `mdat` payload bytes
    let moov_probe = build_moov(0);
    let mdat_data_offset = (ftyp.len() + moov_probe.len() + 8) as u32;
    let moov = build_moov(mdat_data_offset);

    let mdat_payload_len: usize = samples.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(ftyp.len() + moov.len() + 8 + mdat_payload_len);
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    out.extend_from_slice(&((8 + mdat_payload_len) as u32).to_be_bytes());
    out.extend_from_slice(b"mdat");
    for s in samples {
        out.extend_from_slice(s);
    }
    out
}

// ============================================================================
// Pure-Rust PCM16 Mono WAV Duration & Concatenation (for Kokoro Voiceover Sync)
// ============================================================================

/// Parses exact duration in seconds from a PCM WAV buffer (zero dependencies).
pub fn wav_duration_sec(wav: &[u8]) -> Option<f64> {
    let (sample_rate, channels, bits_per_sample, data) = parse_pcm_wav(wav)?;
    let bytes_per_sample = (usize::from(bits_per_sample) / 8).max(1) * usize::from(channels.max(1));
    let frames = data.len() / bytes_per_sample;
    Some(frames as f64 / f64::from(sample_rate.max(1)))
}

/// Concatenates per-scene PCM16 mono WAV narration clips with optional trailing silence padding
/// into a single synchronized WAV track so Kokoro voiceover aligns frame-accurately with scenes.
pub fn concat_scene_wav_tracks(segments: &[(Option<Vec<u8>>, f64)], default_sample_rate: u32) -> Option<Vec<u8>> {
    let mut target_sr = default_sample_rate.max(8000);
    let mut any_audio = false;
    for (wav_opt, _) in segments {
        if let Some(wav) = wav_opt
            && let Some((sr, _, _, _)) = parse_pcm_wav(wav)
        {
            target_sr = sr;
            any_audio = true;
            break;
        }
    }
    if !any_audio {
        return None;
    }

    let mut pcm_bytes: Vec<u8> = Vec::new();
    for (wav_opt, target_dur_sec) in segments {
        let target_samples = (target_dur_sec.max(0.25) * f64::from(target_sr)).round() as usize;
        let mut written_samples = 0usize;
        if let Some(wav) = wav_opt
            && let Some((sr, ch, bps, data)) = parse_pcm_wav(wav)
            && sr == target_sr
            && ch == 1
            && bps == 16
        {
            let take_samples = (data.len() / 2).min(target_samples);
            pcm_bytes.extend_from_slice(&data[..take_samples * 2]);
            written_samples = take_samples;
        }
        if written_samples < target_samples {
            pcm_bytes.resize(pcm_bytes.len() + (target_samples - written_samples) * 2, 0);
        }
    }

    Some(wrap_pcm16_mono_wav(&pcm_bytes, target_sr))
}

fn parse_pcm_wav(wav: &[u8]) -> Option<(u32, u16, u16, &[u8])> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let sz = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        pos += 8;
        let end = pos.saturating_add(sz).min(wav.len());
        if id == b"fmt " && end - pos >= 16 {
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]);
            sample_rate = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
        } else if id == b"data" {
            data_slice = Some(&wav[pos..end]);
        }
        pos = end + (sz & 1);
    }

    let data = data_slice?;
    if sample_rate == 0 || channels == 0 || bits_per_sample == 0 {
        return None;
    }
    Some((sample_rate, channels, bits_per_sample, data))
}

fn wrap_pcm16_mono_wav(pcm16_le: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm16_le.len() as u32;
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + pcm16_le.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data_len.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm16_le);
    out
}
