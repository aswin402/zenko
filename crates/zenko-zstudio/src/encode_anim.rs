//! 100% Pure-Rust Animation Encoders (GIF, APNG, Animated WebP, and Animated CSS-Keyframe SVG)
//! using zero new dependencies beyond our locked `gif`, `png`, and `image-webp` crates.

use crate::constants::StudioAnimFormat;
use crate::error::{ZStudioError, ZStudioResult};
use crate::render_svg::render_scene_to_svg;
use crate::timeline::{CompiledMotionTimeline, StudioMotionSpec};
use image_webp::{ColorType as WebpColorType, WebPEncoder};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use vello_cpu::Pixmap;

/// Unpremultiplies a premultiplied `Pixmap` directly into a reusable straight-RGBA8 scratch buffer
/// (zero per-frame `Pixmap::clone()` or buffer reallocations across animation encoders).
fn unpremul_pixmap_into(pm: &Pixmap, dst: &mut Vec<u8>) {
    let src = pm.data_as_u8_slice();
    dst.resize(src.len(), 0);
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = s[3];
        if a == 255 {
            d.copy_from_slice(s);
        } else if a == 0 {
            d.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            let a16 = u16::from(a);
            d[0] = ((u16::from(s[0]) * 255 + a16 / 2) / a16).min(255) as u8;
            d[1] = ((u16::from(s[1]) * 255 + a16 / 2) / a16).min(255) as u8;
            d[2] = ((u16::from(s[2]) * 255 + a16 / 2) / a16).min(255) as u8;
            d[3] = a;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioAnimReceipt {
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub fps: u16,
    pub total_frames: u32,
    pub duration_sec: f64,
    pub scene_count: usize,
    pub bytes: usize,
}

/// Compiles, rasterizes across CPU cores, and encodes a `StudioMotionSpec` into
/// GIF, APNG, Animated WebP, or Animated SVG.
pub fn render_studio_animation(
    spec: &StudioMotionSpec,
    format: StudioAnimFormat,
) -> ZStudioResult<(Vec<u8>, StudioAnimReceipt)> {
    let timeline = spec.compile()?;
    let bytes = match format {
        StudioAnimFormat::AnimatedSvg => encode_timeline_to_animated_svg(&timeline)?.into_bytes(),
        StudioAnimFormat::Lottie => {
            crate::compositor::encode_timeline_to_lottie_json(&timeline)?.into_bytes()
        }
        StudioAnimFormat::Gif => {
            let frames = timeline.render_all_pixmaps()?;
            encode_pixmaps_to_gif(&frames, timeline.width, timeline.height, timeline.clock.fps)?
        }
        StudioAnimFormat::Apng => {
            let frames = timeline.render_all_pixmaps()?;
            encode_pixmaps_to_apng(&frames, timeline.width, timeline.height, timeline.clock.fps)?
        }
        StudioAnimFormat::Webp => {
            let frames = timeline.render_all_pixmaps()?;
            encode_pixmaps_to_animated_webp(
                &frames,
                timeline.width,
                timeline.height,
                timeline.clock.fps,
            )?
        }
    };

    let receipt = StudioAnimReceipt {
        format: format.extension().to_string(),
        width: timeline.width,
        height: timeline.height,
        fps: timeline.clock.fps,
        total_frames: timeline.clock.total_frames,
        duration_sec: timeline.clock.duration_sec(),
        scene_count: timeline.scenes.len(),
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

/// Encodes premultiplied `Pixmap` frames to an infinite-loop GIF using fast NeuQuant quantization.
pub fn encode_pixmaps_to_gif(
    frames: &[Pixmap],
    width: u32,
    height: u32,
    fps: u16,
) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::encode("cannot encode 0 frames to GIF"));
    }
    let w = u16::try_from(width).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("GIF width {width} exceeds u16"),
    })?;
    let h = u16::try_from(height).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("GIF height {height} exceeds u16"),
    })?;
    let delay_cs = ((100.0 / f64::from(fps.max(1))).round() as u16).max(2);

    let mut out = Vec::with_capacity(frames.len() * 8 * 1024);
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, &[])
            .map_err(|e| ZStudioError::encode(format!("GIF encoder init failed: {e}")))?;
        encoder
            .set_repeat(gif::Repeat::Infinite)
            .map_err(|e| ZStudioError::encode(format!("GIF repeat failed: {e}")))?;

        let mut rgba = Vec::new();
        for pm in frames {
            unpremul_pixmap_into(pm, &mut rgba);
            let mut frame = gif::Frame::from_rgba_speed(w, h, &mut rgba, 12);
            frame.delay = delay_cs;
            encoder
                .write_frame(&frame)
                .map_err(|e| ZStudioError::encode(format!("GIF frame encode failed: {e}")))?;
        }
    }
    Ok(out)
}

/// Encodes premultiplied `Pixmap` frames to a lossless true-color Animated PNG (APNG).
pub fn encode_pixmaps_to_apng(
    frames: &[Pixmap],
    width: u32,
    height: u32,
    fps: u16,
) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::encode("cannot encode 0 frames to APNG"));
    }
    let frame_count = u32::try_from(frames.len()).map_err(|_| ZStudioError::SceneLimit {
        message: "APNG frame count overflow".into(),
    })?;
    let mut out = Vec::with_capacity(frames.len() * 16 * 1024);
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.set_filter(png::Filter::Sub);
        enc.set_animated(frame_count, 0)
            .map_err(|e| ZStudioError::encode(format!("APNG actl failed: {e}")))?;
        enc.set_frame_delay(1, fps.max(1))
            .map_err(|e| ZStudioError::encode(format!("APNG delay failed: {e}")))?;
        enc.set_blend_op(png::BlendOp::Source)
            .map_err(|e| ZStudioError::encode(format!("APNG blend op failed: {e}")))?;
        enc.set_dispose_op(png::DisposeOp::None)
            .map_err(|e| ZStudioError::encode(format!("APNG dispose op failed: {e}")))?;

        let mut writer = enc
            .write_header()
            .map_err(|e| ZStudioError::encode(format!("APNG header failed: {e}")))?;
        let mut rgba = Vec::new();
        for pm in frames {
            unpremul_pixmap_into(pm, &mut rgba);
            writer
                .write_image_data(&rgba)
                .map_err(|e| ZStudioError::encode(format!("APNG frame write failed: {e}")))?;
        }
        writer
            .finish()
            .map_err(|e| ZStudioError::encode(format!("APNG finish failed: {e}")))?;
    }
    Ok(out)
}

/// Encodes premultiplied `Pixmap` frames into a standards-compliant Extended RIFF Animated WebP
/// (`VP8X` + `ANIM` + per-frame `ANMF` wrapping lossless `VP8L` payloads from `image_webp`).
pub fn encode_pixmaps_to_animated_webp(
    frames: &[Pixmap],
    width: u32,
    height: u32,
    fps: u16,
) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::encode("cannot encode 0 frames to WebP"));
    }
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(ZStudioError::DimensionLimit {
            message: format!("WebP dimensions {width}x{height} out of bounds"),
        });
    }
    let frame_dur_ms = ((1000.0 / f64::from(fps.max(1))).round() as u32).max(16);

    let mut payload = Vec::with_capacity(frames.len() * 12 * 1024);

    // 1. VP8X extended header (flags: bit 1 = Animation, bit 4 = Alpha)
    let mut vp8x = [0u8; 10];
    vp8x[0] = 0x02 | 0x10;
    write_u24_le(&mut vp8x[4..7], width - 1);
    write_u24_le(&mut vp8x[7..10], height - 1);
    write_riff_chunk(&mut payload, b"VP8X", &vp8x);

    // 2. ANIM global animation header (opaque black bg, infinite loop = 0)
    let anim = [0u8, 0, 0, 255, 0, 0];
    write_riff_chunk(&mut payload, b"ANIM", &anim);

    // 3. Per-frame ANMF chunks wrapping each single-frame lossless VP8L chunk
    let mut single_webp = Vec::with_capacity(32 * 1024);
    let mut rgba = Vec::new();
    for pm in frames {
        single_webp.clear();
        unpremul_pixmap_into(pm, &mut rgba);
        WebPEncoder::new(&mut single_webp)
            .encode(&rgba, width, height, WebpColorType::Rgba8)
            .map_err(|e| ZStudioError::encode(format!("WebP frame encode failed: {e}")))?;

        // Strip 12-byte `RIFF....WEBP` wrapper to obtain inner `VP8L` chunk bytes
        if single_webp.len() <= 12 || &single_webp[0..4] != b"RIFF" || &single_webp[8..12] != b"WEBP" {
            return Err(ZStudioError::encode("unexpected single-frame WebP structure"));
        }
        let inner_chunk = &single_webp[12..];

        let mut anmf = Vec::with_capacity(16 + inner_chunk.len());
        anmf.extend_from_slice(&[0u8; 16]);
        // frame_x = 0, frame_y = 0
        write_u24_le(&mut anmf[6..9], width - 1);
        write_u24_le(&mut anmf[9..12], height - 1);
        write_u24_le(&mut anmf[12..15], frame_dur_ms);
        // Flags: bit 1 = do not alpha-blend (replace previous frame), bit 0 = dispose none
        anmf[15] = 0x02;
        anmf.extend_from_slice(inner_chunk);
        write_riff_chunk(&mut payload, b"ANMF", &anmf);
    }

    let riff_size = u32::try_from(4 + payload.len()).map_err(|_| ZStudioError::encode(
        "animated WebP exceeds 4 GiB RIFF container limit",
    ))?;
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Generates a lightweight, infinitely sharp self-contained Animated SVG using CSS `@keyframes`.
pub fn encode_timeline_to_animated_svg(timeline: &CompiledMotionTimeline) -> ZStudioResult<String> {
    let total_dur = timeline.clock.duration_sec().max(0.5);
    let mut css = String::new();
    let mut groups = String::new();

    for (idx, sc) in timeline.scenes.iter().enumerate() {
        let sample_frame = sc.start_frame + ((sc.end_frame - sc.start_frame) / 2);
        let resolved = timeline.evaluate_frame(sample_frame)?;
        let full_svg = render_scene_to_svg(&resolved);
        // Extract inner elements between `<svg ...>` and `</svg>`
        let inner = extract_svg_inner(&full_svg);

        let start_pct = (timeline.clock.time_sec(sc.start_frame) / total_dur) * 100.0;
        let end_pct = (timeline.clock.time_sec(sc.end_frame) / total_dur) * 100.0;
        let fade_in = (start_pct + 3.0).min(end_pct);
        let fade_out = (end_pct - 3.0).max(fade_in);

        let _ = writeln!(
            css,
            "@keyframes zs-scene-{idx} {{ 0% {{ opacity: 0; }} {start_pct:.2}% {{ opacity: 0; }} {fade_in:.2}% {{ opacity: 1; }} {fade_out:.2}% {{ opacity: 1; }} {end_pct:.2}% {{ opacity: 0; }} 100% {{ opacity: 0; }} }}"
        );
        let _ = writeln!(
            css,
            ".zs-sc-{idx} {{ animation: zs-scene-{idx} {total_dur:.2}s linear infinite; }}"
        );
        let _ = writeln!(groups, r#"  <g class="zs-sc-{idx}">{inner}</g>"#);
    }

    let mut out = String::with_capacity(css.len() + groups.len() + 256);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        timeline.width, timeline.height, timeline.width, timeline.height
    );
    let _ = writeln!(out, "  <style>\n{css}  </style>");
    out.push_str(&groups);
    out.push_str("</svg>\n");
    Ok(out)
}

fn extract_svg_inner(svg: &str) -> &str {
    let start = svg.find('>').map_or(0, |i| i + 1);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    if start <= end { &svg[start..end] } else { "" }
}

fn write_u24_le(dst: &mut [u8], v: u32) {
    dst[0] = (v & 0xff) as u8;
    dst[1] = ((v >> 8) & 0xff) as u8;
    dst[2] = ((v >> 16) & 0xff) as u8;
}

fn write_riff_chunk(dst: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8]) {
    dst.extend_from_slice(fourcc);
    dst.extend_from_slice(&(data.len() as u32).to_le_bytes());
    dst.extend_from_slice(data);
    if data.len() % 2 == 1 {
        dst.push(0);
    }
}
