//! FilmCraft-inspired Pure-Rust Computer Vision Ops for NLE Editing:
//! - **Scene Edit Detection:** 32-bin RGB histogram χ² + L1 frame MAD + 21-frame adaptive median
//! - **Auto Reframe (16:9 -> 9:16 / 1:1):** Sobel gradient + Oklab skin-tone saliency + forward-backward
//!   damped velocity-clamped spring pan smoothing (zero whip-pan jitter)
//! - **Pyramidal Lucas-Kanade Optical Flow:** 3-level Gaussian pyramid + 5×5 conditioned structure tensor
//! - **Bidirectional Linear-Light Morph Cut & Optical-Flow Interpolation:** Forward/backward flow warping
//!   with occlusion consistency weighting
//! - **Rich Media Prober (`probe_media_metadata`):** Container, video/audio codec, FPS, colorspace, and WAV loudness

use crate::audio::{decode_wav_stereo_f32, measure_bs1770_loudness};
use crate::error::{ZStudioError, ZStudioResult};
use crate::nle_ops::DEFAULT_OPTICAL_FLOW_LEVELS;
use crate::photo_ops::{RgbaImage, decode_image_rgba};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

// ── 1. Scene Edit Detection ──────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneCut {
    pub frame_index: usize,
    pub time_sec: f64,
    pub score: f32,
    pub histogram_diff: f32,
    pub luma_mad: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneCutReport {
    pub fps: f64,
    pub frames_analyzed: usize,
    pub threshold: f32,
    pub cut_count: usize,
    pub cuts: Vec<SceneCut>,
}

const HIST_BINS: usize = 32;

fn frame_rgb_hist_and_luma(rgb: &[u8], stride_channels: usize) -> ([f32; HIST_BINS * 3], Vec<u8>) {
    let px_count = rgb.len() / stride_channels;
    let mut hist = [0.0_f32; HIST_BINS * 3];
    let mut luma = Vec::with_capacity(px_count);
    let inv = 1.0 / (px_count.max(1) as f32);

    for px in rgb.chunks_exact(stride_channels) {
        let r = px[0];
        let g = px[1];
        let b = px[2];
        hist[usize::from(r >> 3)] += inv;
        hist[HIST_BINS + usize::from(g >> 3)] += inv;
        hist[HIST_BINS * 2 + usize::from(b >> 3)] += inv;
        let y = ((u32::from(r) * 54 + u32::from(g) * 183 + u32::from(b) * 19) >> 8) as u8;
        luma.push(y);
    }
    (hist, luma)
}

fn chi_squared_hist_diff(a: &[f32; HIST_BINS * 3], b: &[f32; HIST_BINS * 3]) -> f32 {
    let mut sum = 0.0_f32;
    for i in 0..(HIST_BINS * 3) {
        let denom = a[i] + b[i];
        if denom > 1e-6 {
            let d = a[i] - b[i];
            sum += (d * d) / denom;
        }
    }
    (sum / 6.0).clamp(0.0, 1.0)
}

fn luma_mad_diff(a: &[u8], b: &[u8]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let sum: u64 = a[..n]
        .iter()
        .zip(&b[..n])
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    (sum as f32) / ((n as f32) * 255.0)
}

fn detect_cuts_from_scores(
    hist_diffs: &[f32],
    mad_diffs: &[f32],
    fps: f64,
    threshold: f32,
    min_shot_sec: f64,
) -> SceneCutReport {
    let n_pairs = hist_diffs.len().min(mad_diffs.len());
    let combined: Vec<f32> = (0..n_pairs)
        .map(|i| 0.65 * hist_diffs[i] + 0.35 * mad_diffs[i])
        .collect();

    let thresh = threshold.clamp(0.08, 0.95);
    let min_gap = ((min_shot_sec.max(0.1) * fps).round() as usize).max(1);
    let mut cuts = Vec::new();
    let mut last_cut_frame: Option<usize> = None;
    let mut win_buf = Vec::with_capacity(21);

    for i in 0..n_pairs {
        let score = combined[i];
        if score < thresh {
            continue;
        }
        // Adaptive 21-frame local median check suppresses flashes / continuous fast pans
        win_buf.clear();
        let lo = i.saturating_sub(10);
        let hi = (i + 11).min(n_pairs);
        win_buf.extend_from_slice(&combined[lo..hi]);
        win_buf.sort_by(f32::total_cmp);
        let median = win_buf[win_buf.len() / 2];
        let adaptive_floor = (median * 2.5 + 0.08).max(thresh);

        let is_local_peak = (i == 0 || score >= combined[i - 1])
            && (i + 1 >= n_pairs || score > combined[i + 1]);
        let frame_idx = i + 1;
        let spacing_ok = last_cut_frame.is_none_or(|prev| frame_idx >= prev + min_gap);

        if score >= adaptive_floor && is_local_peak && spacing_ok {
            last_cut_frame = Some(frame_idx);
            cuts.push(SceneCut {
                frame_index: frame_idx,
                time_sec: (frame_idx as f64) / fps.max(1.0),
                score,
                histogram_diff: hist_diffs[i],
                luma_mad: mad_diffs[i],
            });
        }
    }

    SceneCutReport {
        fps,
        frames_analyzed: n_pairs + usize::from(n_pairs > 0),
        threshold: thresh,
        cut_count: cuts.len(),
        cuts,
    }
}

/// Pure-Rust FilmCraft Scene Edit Detector over RGBA frames.
pub fn detect_scene_cuts_rgba(
    frames: &[RgbaImage],
    fps: f64,
    threshold: f32,
    min_shot_sec: f64,
) -> SceneCutReport {
    if frames.len() < 2 {
        return SceneCutReport {
            fps: fps.max(1.0),
            frames_analyzed: frames.len(),
            threshold,
            cut_count: 0,
            cuts: Vec::new(),
        };
    }
    let mut hist_diffs = Vec::with_capacity(frames.len() - 1);
    let mut mad_diffs = Vec::with_capacity(frames.len() - 1);
    let (mut prev_h, mut prev_y) = frame_rgb_hist_and_luma(&frames[0].pixels, 4);

    for frame in frames.iter().skip(1) {
        let (h, y) = frame_rgb_hist_and_luma(&frame.pixels, 4);
        hist_diffs.push(chi_squared_hist_diff(&prev_h, &h));
        mad_diffs.push(luma_mad_diff(&prev_y, &y));
        prev_h = h;
        prev_y = y;
    }
    detect_cuts_from_scores(&hist_diffs, &mad_diffs, fps.max(1.0), threshold, min_shot_sec)
}

/// Streaming Scene Edit Detector for video/GIF files on disk (pipes downscaled 160×90 RGB24
/// frames via host `ffmpeg` in ~43 KB constant RAM, or decodes GIF purely in Rust).
pub fn detect_scene_cuts_file(
    path: &str,
    threshold: f32,
    min_shot_sec: f64,
) -> ZStudioResult<SceneCutReport> {
    let probe = probe_media_metadata(path)?;
    let fps = probe
        .video
        .as_ref()
        .and_then(|v| v.fps)
        .filter(|&f| f > 0.5 && f <= 240.0)
        .unwrap_or(24.0);

    // Pure-Rust path for GIF
    if Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
    {
        let bytes = std::fs::read(path)?;
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts
            .read_info(std::io::Cursor::new(&bytes))
            .map_err(|e| ZStudioError::render(format!("GIF scene-cut decode failed: {e}")))?;
        let w = u32::from(dec.width());
        let h = u32::from(dec.height());
        let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut frames = Vec::new();
        while let Some(frame) = dec
            .read_next_frame()
            .map_err(|e| ZStudioError::render(format!("GIF frame read failed: {e}")))?
        {
            let fw = usize::from(frame.width);
            let fh = usize::from(frame.height);
            let left = usize::from(frame.left);
            let top = usize::from(frame.top);
            for row in 0..fh {
                let cy = top + row;
                if cy >= h as usize {
                    break;
                }
                for col in 0..fw {
                    let cx = left + col;
                    if cx >= w as usize {
                        break;
                    }
                    let si = (row * fw + col) * 4;
                    let di = (cy * (w as usize) + cx) * 4;
                    if frame.buffer[si + 3] > 0 {
                        canvas[di..di + 4].copy_from_slice(&frame.buffer[si..si + 4]);
                    }
                }
            }
            frames.push(RgbaImage {
                width: w,
                height: h,
                pixels: canvas.clone(),
            });
        }
        return Ok(detect_scene_cuts_rgba(&frames, fps, threshold, min_shot_sec));
    }

    // Streaming ffmpeg 160x90 RGB24 pipe (zero frame buffering in RAM!)
    const PW: usize = 160;
    const PH: usize = 90;
    const FRAME_BYTES: usize = PW * PH * 3;
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            path,
            "-vf",
            "scale=160:90:flags=area",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| ZStudioError::encode(format!("ffmpeg scene-cut spawn failed: {e}")))?;

    let mut hist_diffs = Vec::new();
    let mut mad_diffs = Vec::new();
    let mut buf = vec![0u8; FRAME_BYTES];
    let mut prev: Option<([f32; HIST_BINS * 3], Vec<u8>)> = None;

    if let Some(mut stdout) = child.stdout.take() {
        while read_exact_or_eof(&mut stdout, &mut buf)? {
            let (h, y) = frame_rgb_hist_and_luma(&buf, 3);
            if let Some((ref ph, ref py)) = prev {
                hist_diffs.push(chi_squared_hist_diff(ph, &h));
                mad_diffs.push(luma_mad_diff(py, &y));
            }
            prev = Some((h, y));
        }
    }
    let _ = child.wait();
    Ok(detect_cuts_from_scores(
        &hist_diffs,
        &mad_diffs,
        fps,
        threshold,
        min_shot_sec,
    ))
}

fn read_exact_or_eof(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<bool> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match r.read(&mut buf[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

// ── 2. Auto Reframe (Sobel + Skin Saliency + Damped Velocity Spring) ─────────

pub(crate) fn compute_saliency_center(frame: &RgbaImage) -> (f32, f32) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 3 || h < 3 {
        return ((w as f32) * 0.5, (h as f32) * 0.5);
    }

    let step = (w.max(h) / 96).max(1);
    let luma_at = |x: usize, y: usize| -> f32 {
        let i = (y * w + x) * 4;
        0.2126 * f32::from(frame.pixels[i])
            + 0.7152 * f32::from(frame.pixels[i + 1])
            + 0.0722 * f32::from(frame.pixels[i + 2])
    };

    let mut sum_w = 0.0_f64;
    let mut sum_x = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let inv_w = 1.0 / (w as f32);
    let inv_h = 1.0 / (h as f32);

    let mut y = step;
    while y + step < h {
        let ny = (y as f32) * inv_h - 0.5;
        let mut x = step;
        while x + step < w {
            let gx = luma_at(x + step, y) - luma_at(x - step, y);
            let gy = luma_at(x, y + step) - luma_at(x, y - step);
            let grad = (gx * gx + gy * gy).sqrt() / 255.0;

            let idx = (y * w + x) * 4;
            let r = f32::from(frame.pixels[idx]) / 255.0;
            let g = f32::from(frame.pixels[idx + 1]) / 255.0;
            let b = f32::from(frame.pixels[idx + 2]) / 255.0;
            // Warm skin-tone / portrait prior (robust YCbCr skin gamut + saturation)
            let cb = -0.168736 * r - 0.331264 * g + 0.5 * b + 0.5;
            let cr = 0.5 * r - 0.418688 * g - 0.081312 * b + 0.5;
            let skin_bonus = if (0.30..=0.50).contains(&cb) && (0.52..=0.68).contains(&cr) && r > b {
                0.85_f32
            } else {
                0.0
            };

            let nx = (x as f32) * inv_w - 0.5;
            let center_prior = (-2.2 * (nx * nx + ny * ny)).exp();
            let weight = f64::from((grad * 1.4 + skin_bonus) * (0.45 + 0.55 * center_prior));
            sum_w += weight;
            sum_x += weight * (x as f64);
            sum_y += weight * (y as f64);
            x += step;
        }
        y += step;
    }

    if sum_w > 1e-6 {
        ((sum_x / sum_w) as f32, (sum_y / sum_w) as f32)
    } else {
        ((w as f32) * 0.5, (h as f32) * 0.5)
    }
}

/// Computes smooth, velocity-clamped Auto Reframe crop rectangles `[x, y, crop_w, crop_h]`
/// across `frames` targeting `target_aspect = out_w / out_h` (e.g. `9.0 / 16.0`).
pub fn compute_auto_reframe_crops(
    frames: &[RgbaImage],
    target_aspect: f32,
    smoothing: f32,
) -> Vec<[u32; 4]> {
    if frames.is_empty() {
        return Vec::new();
    }
    let aspect = target_aspect.clamp(0.2, 5.0);
    let alpha = (1.0 - smoothing.clamp(0.0, 0.96)).clamp(0.04, 1.0);

    let mut centers: Vec<(f32, f32)> = frames.iter().map(compute_saliency_center).collect();
    // Forward-backward zero-phase exponential damping with velocity clamp (eliminates camera whip)
    let max_vel = (frames[0].width.max(frames[0].height) as f32) * 0.035;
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

    frames
        .iter()
        .zip(centers.iter())
        .map(|(f, &(cx, cy))| {
            let sw = f.width.max(2) as f32;
            let sh = f.height.max(2) as f32;
            let src_aspect = sw / sh;
            let (cw, ch) = if src_aspect > aspect {
                ((sh * aspect).round().clamp(2.0, sw), sh)
            } else {
                (sw, (sw / aspect).round().clamp(2.0, sh))
            };
            let cw_u = (cw as u32).max(2).min(f.width);
            let ch_u = (ch as u32).max(2).min(f.height);
            let x = (cx - (cw_u as f32) * 0.5)
                .round()
                .clamp(0.0, (f.width - cw_u) as f32) as u32;
            let y = (cy - (ch_u as f32) * 0.5)
                .round()
                .clamp(0.0, (f.height - ch_u) as f32) as u32;
            [x, y, cw_u, ch_u]
        })
        .collect()
}

/// Applies Auto Reframe crops and bilinearly scales every frame cleanly to `out_w × out_h`.
pub fn apply_auto_reframe_frames(
    frames: &[RgbaImage],
    out_w: u32,
    out_h: u32,
    smoothing: f32,
) -> Vec<RgbaImage> {
    let target_aspect = (out_w.max(2) as f32) / (out_h.max(2) as f32);
    let crops = compute_auto_reframe_crops(frames, target_aspect, smoothing);
    frames
        .iter()
        .zip(crops.iter())
        .map(|(src, &[cx, cy, cw, ch])| crop_and_scale_bilinear(src, cx, cy, cw, ch, out_w, out_h))
        .collect()
}

fn crop_and_scale_bilinear(
    src: &RgbaImage,
    cx: u32,
    cy: u32,
    cw: u32,
    ch: u32,
    out_w: u32,
    out_h: u32,
) -> RgbaImage {
    let mut pixels = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let sx_ratio = (cw as f32) / (out_w.max(1) as f32);
    let sy_ratio = (ch as f32) / (out_h.max(1) as f32);
    for dy in 0..out_h {
        let sy = (cy as f32) + ((dy as f32) + 0.5) * sy_ratio - 0.5;
        for dx in 0..out_w {
            let sx = (cx as f32) + ((dx as f32) + 0.5) * sx_ratio - 0.5;
            let rgba = sample_rgba_bilinear(src, sx, sy);
            let di = ((dy as usize) * (out_w as usize) + (dx as usize)) * 4;
            pixels[di..di + 4].copy_from_slice(&rgba);
        }
    }
    RgbaImage {
        width: out_w,
        height: out_h,
        pixels,
    }
}

// ── 3. Pyramidal Lucas-Kanade Optical Flow & Morph Cut ───────────────────────

#[derive(Debug, Clone)]
pub struct OpticalFlowField {
    pub width: u32,
    pub height: u32,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
}

fn rgba_to_gray_f32(img: &RgbaImage) -> Vec<f32> {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
                * (1.0 / 255.0)
        })
        .collect()
}

fn downsample_gray_2x(src: &[f32], w: usize, h: usize) -> (Vec<f32>, usize, usize) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut out = vec![0.0_f32; nw * nh];
    for y in 0..nh {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (sy0 + 1).min(h - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (sx0 + 1).min(w - 1);
            out[y * nw + x] = 0.25
                * (src[sy0 * w + sx0]
                    + src[sy0 * w + sx1]
                    + src[sy1 * w + sx0]
                    + src[sy1 * w + sx1]);
        }
    }
    (out, nw, nh)
}

fn upsample_flow_2x(
    u: &[f32],
    v: &[f32],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut nu = vec![0.0_f32; dw * dh];
    let mut nv = vec![0.0_f32; dw * dh];
    let scale_x = (dw as f32) / (sw.max(1) as f32);
    let scale_y = (dh as f32) / (sh.max(1) as f32);
    for y in 0..dh {
        let sy = ((y as f32) / scale_y).clamp(0.0, (sh.saturating_sub(1)) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - (y0 as f32);
        for x in 0..dw {
            let sx = ((x as f32) / scale_x).clamp(0.0, (sw.saturating_sub(1)) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - (x0 as f32);
            let bilerp = |buf: &[f32]| -> f32 {
                let a = buf[y0 * sw + x0] * (1.0 - fx) + buf[y0 * sw + x1] * fx;
                let b = buf[y1 * sw + x0] * (1.0 - fx) + buf[y1 * sw + x1] * fx;
                a * (1.0 - fy) + b * fy
            };
            nu[y * dw + x] = bilerp(u) * scale_x;
            nv[y * dw + x] = bilerp(v) * scale_y;
        }
    }
    (nu, nv)
}

#[inline]
fn sample_gray_bilinear(img: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let cx = x.clamp(0.0, (w.saturating_sub(1)) as f32);
    let cy = y.clamp(0.0, (h.saturating_sub(1)) as f32);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = cx - (x0 as f32);
    let fy = cy - (y0 as f32);
    let top = img[y0 * w + x0] * (1.0 - fx) + img[y0 * w + x1] * fx;
    let bot = img[y1 * w + x0] * (1.0 - fx) + img[y1 * w + x1] * fx;
    top * (1.0 - fy) + bot * fy
}

/// Estimates dense motion vectors `(u, v)` from frame `a` to frame `b` using a
/// 3-level Gaussian pyramid and 5×5 conditioned Lucas-Kanade structure-tensor solver.
pub fn estimate_optical_flow_lk(
    a: &RgbaImage,
    b: &RgbaImage,
    levels: usize,
) -> OpticalFlowField {
    let w = a.width.min(b.width) as usize;
    let h = a.height.min(b.height) as usize;
    if w < 4 || h < 4 {
        return OpticalFlowField {
            width: w as u32,
            height: h as u32,
            u: vec![0.0; w * h],
            v: vec![0.0; w * h],
        };
    }

    let lvls = levels.clamp(1, 5);
    let mut pyr_a = vec![(rgba_to_gray_f32(a), w, h)];
    let mut pyr_b = vec![(rgba_to_gray_f32(b), w, h)];
    for _ in 1..lvls {
        let (ref prev_a, pw, ph) = pyr_a[pyr_a.len() - 1];
        if pw < 12 || ph < 12 {
            break;
        }
        let next_a = downsample_gray_2x(prev_a, pw, ph);
        let (ref prev_b, _, _) = pyr_b[pyr_b.len() - 1];
        let next_b = downsample_gray_2x(prev_b, pw, ph);
        pyr_a.push(next_a);
        pyr_b.push(next_b);
    }

    let top = pyr_a.len() - 1;
    let mut cur_w = pyr_a[top].1;
    let mut cur_h = pyr_a[top].2;
    let mut u = vec![0.0_f32; cur_w * cur_h];
    let mut v = vec![0.0_f32; cur_w * cur_h];

    for lvl in (0..=top).rev() {
        let (ref ga, lw, lh) = pyr_a[lvl];
        let (ref gb, _, _) = pyr_b[lvl];
        if lw != cur_w || lh != cur_h {
            let (nu, nv) = upsample_flow_2x(&u, &v, cur_w, cur_h, lw, lh);
            u = nu;
            v = nv;
            cur_w = lw;
            cur_h = lh;
        }

        // Spatial gradients on `ga`
        let mut ix = vec![0.0_f32; lw * lh];
        let mut iy = vec![0.0_f32; lw * lh];
        for y in 1..lh.saturating_sub(1) {
            for x in 1..lw.saturating_sub(1) {
                ix[y * lw + x] = 0.5 * (ga[y * lw + (x + 1)] - ga[y * lw + (x - 1)]);
                iy[y * lw + x] = 0.5 * (ga[(y + 1) * lw + x] - ga[(y - 1) * lw + x]);
            }
        }

        // 2 Gauss-Newton warping iterations per pyramid level
        for _iter in 0..2 {
            let mut du = vec![0.0_f32; lw * lh];
            let mut dv = vec![0.0_f32; lw * lh];
            let max_step = (lw.max(lh) as f32) * 0.15;

            for y in 2..lh.saturating_sub(2) {
                for x in 2..lw.saturating_sub(2) {
                    let c_idx = y * lw + x;
                    let ux = u[c_idx];
                    let vy = v[c_idx];
                    let mut sxx = 0.0_f32;
                    let mut syy = 0.0_f32;
                    let mut sxy = 0.0_f32;
                    let mut sxt = 0.0_f32;
                    let mut syt = 0.0_f32;

                    for wy in -2_isize..=2 {
                        let py = (y as isize + wy) as usize;
                        for wx in -2_isize..=2 {
                            let px = (x as isize + wx) as usize;
                            let idx = py * lw + px;
                            let gx = ix[idx];
                            let gy = iy[idx];
                            let b_val = sample_gray_bilinear(
                                gb,
                                lw,
                                lh,
                                (px as f32) + ux,
                                (py as f32) + vy,
                            );
                            let it = b_val - ga[idx];
                            sxx += gx * gx;
                            syy += gy * gy;
                            sxy += gx * gy;
                            sxt += gx * it;
                            syt += gy * it;
                        }
                    }

                    // Tikhonov regularization + determinant conditioning guard
                    let reg = 1e-3_f32;
                    let a11 = sxx + reg;
                    let a22 = syy + reg;
                    let det = a11 * a22 - sxy * sxy;
                    if det > 1e-5 {
                        let inv_det = -1.0 / det;
                        du[c_idx] = ((a22 * sxt - sxy * syt) * inv_det).clamp(-4.0, 4.0);
                        dv[c_idx] = ((a11 * syt - sxy * sxt) * inv_det).clamp(-4.0, 4.0);
                    }
                }
            }

            for i in 0..(lw * lh) {
                u[i] = (u[i] + du[i]).clamp(-max_step, max_step);
                v[i] = (v[i] + dv[i]).clamp(-max_step, max_step);
            }
        }
    }

    OpticalFlowField {
        width: w as u32,
        height: h as u32,
        u,
        v,
    }
}

#[inline]
fn sample_rgba_bilinear(img: &RgbaImage, x: f32, y: f32) -> [u8; 4] {
    let w = img.width.max(1) as usize;
    let h = img.height.max(1) as usize;
    let cx = x.clamp(0.0, (w - 1) as f32);
    let cy = y.clamp(0.0, (h - 1) as f32);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = cx - (x0 as f32);
    let fy = cy - (y0 as f32);
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let mut out = [0u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let top = f32::from(img.pixels[i00 + c]) * (1.0 - fx) + f32::from(img.pixels[i10 + c]) * fx;
        let bot = f32::from(img.pixels[i01 + c]) * (1.0 - fx) + f32::from(img.pixels[i11 + c]) * fx;
        *slot = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Backward-warps `src` along flow `(u, v)` scaled by `scale`.
pub fn warp_rgba_backward(src: &RgbaImage, u: &[f32], v: &[f32], scale: f32) -> RgbaImage {
    let w = src.width as usize;
    let h = src.height as usize;
    let mut pixels = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let sx = (x as f32) + u.get(idx).copied().unwrap_or(0.0) * scale;
            let sy = (y as f32) + v.get(idx).copied().unwrap_or(0.0) * scale;
            let px = sample_rgba_bilinear(src, sx, sy);
            let di = idx * 4;
            pixels[di..di + 4].copy_from_slice(&px);
        }
    }
    RgbaImage {
        width: src.width,
        height: src.height,
        pixels,
    }
}

/// Bidirectional linear-light optical-flow frame interpolation (used by `NleTransitionKind::MorphCut`
/// and optical-flow slow-motion retiming).
pub fn interpolate_frame_optical_flow(a: &RgbaImage, b: &RgbaImage, t: f32) -> RgbaImage {
    let frac = t.clamp(0.0, 1.0);
    if frac <= 1e-4 {
        return a.clone();
    }
    if frac >= 1.0 - 1e-4 {
        return b.clone();
    }
    let w = a.width.min(b.width) as usize;
    let h = a.height.min(b.height) as usize;
    let fwd = estimate_optical_flow_lk(a, b, DEFAULT_OPTICAL_FLOW_LEVELS);
    let bwd = estimate_optical_flow_lk(b, a, DEFAULT_OPTICAL_FLOW_LEVELS);

    let mut pixels = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let fx = fwd.u[idx];
            let fy = fwd.v[idx];
            let bx = bwd.u[idx];
            let by = bwd.v[idx];
            // Sample `a` warped forward by -t*fwd and `b` warped backward by -(1-t)*bwd
            let pa = sample_rgba_bilinear(a, (x as f32) - frac * fx, (y as f32) - frac * fy);
            let pb = sample_rgba_bilinear(
                b,
                (x as f32) - (1.0 - frac) * bx,
                (y as f32) - (1.0 - frac) * by,
            );
            // Forward-backward consistency smoothly falls back to unwarped linear crossfade on occluded edges
            let fb_err = ((fx + bx).powi(2) + (fy + by).powi(2)).sqrt();
            let warp_conf = (1.0 - ((fb_err - 2.0) / 6.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let di = idx * 4;
            let raw_a = &a.pixels[di..di + 4];
            let raw_b = &b.pixels[di..di + 4];
            for c in 0..3 {
                let wa = f32::from(pa[c]) * warp_conf + f32::from(raw_a[c]) * (1.0 - warp_conf);
                let wb = f32::from(pb[c]) * warp_conf + f32::from(raw_b[c]) * (1.0 - warp_conf);
                let la = (wa / 255.0).powf(2.2);
                let lb = (wb / 255.0).powf(2.2);
                let lin = la * (1.0 - frac) + lb * frac;
                pixels[di + c] = (lin.powf(1.0 / 2.2) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            pixels[di + 3] = (f32::from(pa[3]) * (1.0 - frac) + f32::from(pb[3]) * frac)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
    RgbaImage {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}

// ── 4. Rich Media Prober (`probe_media_metadata`) ────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaVideoProbe {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pix_fmt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_space: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAudioProbe {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_layout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrated_lufs: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_peak_dbtp: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProbeReport {
    pub format: String,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<MediaVideoProbe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<MediaAudioProbe>,
    pub backend: String,
}

fn parse_ffprobe_rate(raw: Option<&str>) -> Option<f64> {
    let s = raw?.trim();
    if let Some((n, d)) = s.split_once('/') {
        let nf: f64 = n.parse().ok()?;
        let df: f64 = d.parse().ok()?;
        if df > 0.0 && nf > 0.0 {
            Some(nf / df)
        } else {
            None
        }
    } else {
        s.parse::<f64>().ok().filter(|&v| v > 0.0)
    }
}

/// Inspects any video, audio, or image media file returning rich codec, dimensions, FPS,
/// pixel format, color space, sample rate, channel layout, and WAV BS.1770-4 loudness.
pub fn probe_media_metadata(path: &str) -> ZStudioResult<MediaProbeReport> {
    let meta = std::fs::metadata(path)?;
    let file_bytes = meta.len();
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".into());

    // Pure-Rust exact WAV probe (includes ITU-R BS.1770-4 LUFS & True Peak!)
    if ext == "wav" {
        let bytes = std::fs::read(path)?;
        let (stereo, ch) = decode_wav_stereo_f32(&bytes)?;
        let loud = measure_bs1770_loudness(&stereo);
        return Ok(MediaProbeReport {
            format: "wav".into(),
            bytes: file_bytes,
            duration_sec: Some(stereo.duration_sec()),
            bit_rate: if stereo.duration_sec() > 0.0 {
                Some(((file_bytes as f64) * 8.0 / stereo.duration_sec()).round() as u64)
            } else {
                None
            },
            video: None,
            audio: Some(MediaAudioProbe {
                codec: "pcm_wav".into(),
                sample_rate: stereo.sample_rate,
                channels: ch,
                channel_layout: Some(if ch == 1 { "mono".into() } else { "stereo".into() }),
                integrated_lufs: Some(loud.integrated_lufs),
                true_peak_dbtp: Some(loud.true_peak_dbtp),
            }),
            backend: "pure_rust_wav".into(),
        });
    }

    // Pure-Rust raster image probe
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        let bytes = std::fs::read(path)?;
        let img = decode_image_rgba(&bytes)?;
        return Ok(MediaProbeReport {
            format: ext.clone(),
            bytes: file_bytes,
            duration_sec: None,
            bit_rate: None,
            video: Some(MediaVideoProbe {
                codec: ext,
                width: img.width,
                height: img.height,
                fps: None,
                pix_fmt: Some("rgba".into()),
                color_space: Some("srgb".into()),
            }),
            audio: None,
            backend: "pure_rust_image".into(),
        });
    }

    // Structured `ffprobe` inspection for MP4/WebM/MOV/MKV/MP3/FLAC/OGG/GIF
    if let Ok(out) = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-of",
            "json",
            path,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        && out.status.success()
        && let Ok(val) = serde_json::from_slice::<Value>(&out.stdout)
    {
        let fmt_obj = val.get("format");
        let duration_sec = fmt_obj
            .and_then(|f| f.get("duration"))
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|d| d.is_finite() && *d >= 0.0);
        let bit_rate = fmt_obj
            .and_then(|f| f.get("bit_rate"))
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok());
        let format_name = fmt_obj
            .and_then(|f| f.get("format_name"))
            .and_then(Value::as_str)
            .unwrap_or(&ext)
            .to_string();

        let mut video = None;
        let mut audio = None;
        if let Some(streams) = val.get("streams").and_then(Value::as_array) {
            for st in streams {
                match st.get("codec_type").and_then(Value::as_str) {
                    Some("video") if video.is_none() => {
                        video = Some(MediaVideoProbe {
                            codec: st
                                .get("codec_name")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_string(),
                            width: st.get("width").and_then(Value::as_u64).unwrap_or(0) as u32,
                            height: st.get("height").and_then(Value::as_u64).unwrap_or(0) as u32,
                            fps: parse_ffprobe_rate(
                                st.get("avg_frame_rate")
                                    .and_then(Value::as_str)
                                    .filter(|s| *s != "0/0")
                                    .or_else(|| st.get("r_frame_rate").and_then(Value::as_str)),
                            ),
                            pix_fmt: st
                                .get("pix_fmt")
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned),
                            color_space: st
                                .get("color_space")
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned),
                        });
                    }
                    Some("audio") if audio.is_none() => {
                        audio = Some(MediaAudioProbe {
                            codec: st
                                .get("codec_name")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_string(),
                            sample_rate: st
                                .get("sample_rate")
                                .and_then(Value::as_str)
                                .and_then(|s| s.parse::<u32>().ok())
                                .unwrap_or(48_000),
                            channels: st.get("channels").and_then(Value::as_u64).unwrap_or(2)
                                as u16,
                            channel_layout: st
                                .get("channel_layout")
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned),
                            integrated_lufs: None,
                            true_peak_dbtp: None,
                        });
                    }
                    _ => {}
                }
            }
        }
        return Ok(MediaProbeReport {
            format: format_name,
            bytes: file_bytes,
            duration_sec,
            bit_rate,
            video,
            audio,
            backend: "ffprobe".into(),
        });
    }

    // Pure-Rust fallback for GIF when ffprobe is unavailable
    if ext == "gif" {
        let bytes = std::fs::read(path)?;
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts
            .read_info(std::io::Cursor::new(&bytes))
            .map_err(|e| ZStudioError::render(format!("GIF probe failed: {e}")))?;
        let w = u32::from(dec.width());
        let h = u32::from(dec.height());
        let mut dur = 0.0_f64;
        let mut count = 0usize;
        while let Some(fr) = dec
            .read_next_frame()
            .map_err(|e| ZStudioError::render(format!("GIF frame probe failed: {e}")))?
        {
            dur += f64::from(fr.delay.max(2)) / 100.0;
            count += 1;
        }
        return Ok(MediaProbeReport {
            format: "gif".into(),
            bytes: file_bytes,
            duration_sec: Some(dur),
            bit_rate: None,
            video: Some(MediaVideoProbe {
                codec: "gif".into(),
                width: w,
                height: h,
                fps: if dur > 0.0 && count > 0 {
                    Some((count as f64) / dur)
                } else {
                    None
                },
                pix_fmt: Some("rgba".into()),
                color_space: Some("srgb".into()),
            }),
            audio: None,
            backend: "pure_rust_gif".into(),
        });
    }

    Err(ZStudioError::encode(format!(
        "unable to probe `.{ext}` media without `ffprobe` installed"
    )))
}
