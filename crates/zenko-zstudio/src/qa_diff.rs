//! Wave 3 Visual QA, Platform Safe Zones, Surgical Frame Snapshots, Pure-Rust SSIM Visual Diff,
//! and Reference Video/GIF Pacing + 60/30/10 Palette Extraction (zero new crates).

use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene};
use crate::render_raster::StudioRasterSession;
use crate::timeline::StudioMotionSpec;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use vello_cpu::Pixmap;
use vello_cpu::peniko::ImageAlphaType;

/// Platform overlay safe-zone profiles (HyperFrames `check` safe-zone enforcement).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeZoneProfile {
    #[default]
    Auto,
    None,
    Youtube16x9,
    Tiktok9x16,
    Reels9x16,
    YoutubeShorts9x16,
    Square1x1,
}

impl SafeZoneProfile {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "none" | "off" => Some(Self::None),
            "youtube" | "youtube_16x9" | "youtube_16_9" | "16:9" => Some(Self::Youtube16x9),
            "tiktok" | "tiktok_9x16" | "tiktok_9_16" => Some(Self::Tiktok9x16),
            "reels" | "reels_9x16" | "reels_9_16" | "instagram" => Some(Self::Reels9x16),
            "shorts" | "youtube_shorts" | "youtube_shorts_9x16" | "youtube_shorts_9_16" => {
                Some(Self::YoutubeShorts9x16)
            }
            "square" | "square_1x1" | "1:1" => Some(Self::Square1x1),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::None => "none",
            Self::Youtube16x9 => "youtube_16x9",
            Self::Tiktok9x16 => "tiktok_9x16",
            Self::Reels9x16 => "reels_9x16",
            Self::YoutubeShorts9x16 => "youtube_shorts_9x16",
            Self::Square1x1 => "square_1x1",
        }
    }

    /// Resolves `Auto` from canvas aspect ratio (`height > width` -> `Tiktok9x16`, etc.).
    pub fn resolve_for_canvas(self, width: u32, height: u32) -> Self {
        if !matches!(self, Self::Auto) {
            return self;
        }
        if height > width {
            Self::Tiktok9x16
        } else if width == height {
            Self::Square1x1
        } else {
            Self::Youtube16x9
        }
    }

    /// Normalized `(left, top, right, bottom)` platform UI overlay exclusion fractions.
    pub const fn insets_frac(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Auto | Self::None => (0.0, 0.0, 0.0, 0.0),
            Self::Youtube16x9 => (0.03, 0.04, 0.03, 0.08),
            Self::Tiktok9x16 => (0.05, 0.10, 0.16, 0.22),
            Self::Reels9x16 => (0.05, 0.11, 0.14, 0.21),
            Self::YoutubeShorts9x16 => (0.05, 0.09, 0.15, 0.20),
            Self::Square1x1 => (0.04, 0.04, 0.04, 0.06),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SafeZoneAudit {
    pub profile: String,
    pub violation_count: usize,
    pub violations: Vec<String>,
    pub fix_directives: Vec<String>,
}

/// Checks every resolved text line against the active platform overlay safe zone and emits
/// concrete `Fix:` directives when titles/captions collide with platform UI chrome.
pub fn audit_scene_safe_zones(scene: &ResolvedScene, profile: SafeZoneProfile) -> SafeZoneAudit {
    let resolved = profile.resolve_for_canvas(scene.width, scene.height);
    if matches!(resolved, SafeZoneProfile::None) {
        return SafeZoneAudit {
            profile: "none".into(),
            ..Default::default()
        };
    }
    let w = scene.width as f32;
    let h = scene.height as f32;
    let (fl, ft, fr, fb) = resolved.insets_frac();
    let min_x = w * fl;
    let min_y = h * ft;
    let max_x = w * (1.0 - fr);
    let max_y = h * (1.0 - fb);

    let mut violations = Vec::new();
    let mut hit_top = false;
    let mut hit_bottom = false;
    let mut hit_right = false;
    let mut hit_left = false;

    for cmd in &scene.commands {
        if let DrawCmd::TextLine {
            text,
            x,
            baseline_y,
            size_px,
            opacity,
            ..
        } = cmd
        {
            if *opacity <= 0.05 || text.trim().is_empty() {
                continue;
            }
            let est_w = (text.chars().count() as f32) * (*size_px) * 0.52;
            let top_y = *baseline_y - (*size_px) * 0.85;
            let bot_y = *baseline_y + (*size_px) * 0.20;
            let right_x = *x + est_w;

            let mut zone = None;
            if top_y < min_y {
                hit_top = true;
                zone = Some("top overlay");
            } else if bot_y > max_y {
                hit_bottom = true;
                zone = Some("bottom caption/bar overlay");
            } else if right_x > max_x {
                hit_right = true;
                zone = Some("right action-button rail");
            } else if *x < min_x {
                hit_left = true;
                zone = Some("left margin");
            }
            if let Some(z) = zone
                && violations.len() < 8
            {
                let snippet: String = text.chars().take(28).collect();
                violations.push(format!("text \"{snippet}\" enters {} {z}", resolved.as_str()));
            }
        }
    }

    let mut fix_directives = Vec::new();
    if hit_top {
        fix_directives.push(format!(
            "Fix: Increase top canvas `padding` to at least {:.0}px to clear the {} top overlay.",
            min_y.ceil(),
            resolved.as_str()
        ));
    }
    if hit_bottom {
        fix_directives.push(format!(
            "Fix: Keep headlines & captions above y={:.0}px (or raise bottom margin >= {:.0}px) for {}.",
            max_y.floor(),
            (h - max_y).ceil(),
            resolved.as_str()
        ));
    }
    if hit_right {
        fix_directives.push(format!(
            "Fix: Narrow right-side text/widgets inside x <= {:.0}px or enable `fit_text: true` to avoid the {} action rail.",
            max_x.floor(),
            resolved.as_str()
        ));
    }
    if hit_left {
        fix_directives.push(format!(
            "Fix: Shift text right of x={:.0}px to respect the {} left safe margin.",
            min_x.ceil(),
            resolved.as_str()
        ));
    }

    SafeZoneAudit {
        profile: resolved.as_str().to_string(),
        violation_count: violations.len(),
        violations,
        fix_directives,
    }
}

// ── Surgical Frame Snapshots (`snapshot_frames`) ─────────────────────────────

#[derive(Debug, Clone)]
pub struct SnapshotFrameOutput {
    pub time_sec: f64,
    pub width: u32,
    pub height: u32,
    pub png_bytes: Vec<u8>,
}

/// Renders exact arbitrary timestamps (and optional pixel crop `(x, y, w, h)`) to crisp PNGs
/// for fast visual verification before compiling a full video.
pub fn render_snapshot_frames(
    spec: &StudioMotionSpec,
    at_secs: &[f64],
    crop: Option<(u32, u32, u32, u32)>,
) -> ZStudioResult<Vec<SnapshotFrameOutput>> {
    let timeline = spec.compile()?;
    let dur = timeline.clock.duration_sec();
    let times: Vec<f64> = if at_secs.is_empty() {
        vec![0.0, dur * 0.5, (dur - 0.05).max(0.0)]
    } else {
        at_secs.iter().take(12).map(|t| t.clamp(0.0, dur)).collect()
    };

    let mut session = StudioRasterSession::new(timeline.width, timeline.height)?;
    let mut out = Vec::with_capacity(times.len());
    for t in times {
        let pm = timeline.render_pixmap_at_sec(&mut session, t)?;
        let (final_pm, w, h) = if let Some((cx, cy, cw, ch)) = crop {
            let cropped = crop_pixmap(&pm, cx, cy, cw, ch)?;
            let cw_u = u32::from(cropped.width());
            let ch_u = u32::from(cropped.height());
            (cropped, cw_u, ch_u)
        } else {
            let w = u32::from(pm.width());
            let h = u32::from(pm.height());
            (pm, w, h)
        };
        let png_bytes = final_pm
            .into_png()
            .map_err(|e| ZStudioError::encode(format!("snapshot PNG encode failed: {e}")))?;
        out.push(SnapshotFrameOutput {
            time_sec: (t * 1000.0).round() / 1000.0,
            width: w,
            height: h,
            png_bytes,
        });
    }
    Ok(out)
}

fn crop_pixmap(pm: &Pixmap, x: u32, y: u32, w: u32, h: u32) -> ZStudioResult<Pixmap> {
    let src_w = u32::from(pm.width());
    let src_h = u32::from(pm.height());
    if src_w == 0 || src_h == 0 {
        return Err(ZStudioError::DimensionLimit {
            message: "cannot crop empty pixmap".into(),
        });
    }
    let sx = x.min(src_w.saturating_sub(1));
    let sy = y.min(src_h.saturating_sub(1));
    let max_w = src_w.saturating_sub(sx).max(1);
    let max_h = src_h.saturating_sub(sy).max(1);
    let cw = w.clamp(8.min(max_w), max_w);
    let ch = h.clamp(8.min(max_h), max_h);
    let mut out = Pixmap::new(cw as u16, ch as u16);
    let src = pm.data_as_u8_slice();
    let dst = out.data_as_u8_slice_mut();
    for row in 0..ch as usize {
        let src_off = ((sy as usize + row) * (src_w as usize) + (sx as usize)) * 4;
        let dst_off = row * (cw as usize) * 4;
        let len = (cw as usize) * 4;
        if src_off + len <= src.len() && dst_off + len <= dst.len() {
            dst[dst_off..dst_off + len].copy_from_slice(&src[src_off..src_off + len]);
        }
    }
    Ok(out)
}

// ── Pure-Rust SSIM Visual Diff + Perceptual Heatmap PNG ──────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualDiffReport {
    pub width: u32,
    pub height: u32,
    pub ssim_0_to_1: f64,
    pub psnr_db: f64,
    pub mae_0_to_255: f64,
    pub changed_pixel_pct: f64,
    pub identical: bool,
}

/// Decodes two PNG images in pure Rust, computes block-luminance **SSIM**, **PSNR**, **MAE**,
/// and **changed pixel %**, and generates a 60/30/10 vermilion-highlighted diff heatmap PNG.
pub fn compare_png_renders(a_png: &[u8], b_png: &[u8]) -> ZStudioResult<(VisualDiffReport, Vec<u8>)> {
    let (aw, ah, a_rgba) = decode_png_to_rgba8(a_png)?;
    let (bw, bh, b_rgba_raw) = decode_png_to_rgba8(b_png)?;
    let b_rgba = if aw == bw && ah == bh {
        b_rgba_raw
    } else {
        resize_rgba_nearest(&b_rgba_raw, bw, bh, aw, ah)
    };

    let pixels = (aw as usize) * (ah as usize);
    if pixels == 0 {
        return Err(ZStudioError::render("cannot compare empty images"));
    }

    let mut luma_a = Vec::with_capacity(pixels);
    let mut luma_b = Vec::with_capacity(pixels);
    let mut mae_sum = 0.0_f64;
    let mut mse_sum = 0.0_f64;
    let mut changed = 0usize;
    let mut heatmap = vec![0u8; pixels * 4];

    for p in 0..pixels {
        let o = p * 4;
        let dr = a_rgba[o].abs_diff(b_rgba[o]);
        let dg = a_rgba[o + 1].abs_diff(b_rgba[o + 1]);
        let db = a_rgba[o + 2].abs_diff(b_rgba[o + 2]);
        let max_d = dr.max(dg).max(db);
        let avg_d = (f64::from(dr) + f64::from(dg) + f64::from(db)) / 3.0;
        mae_sum += avg_d;
        mse_sum += (f64::from(dr) * f64::from(dr)
            + f64::from(dg) * f64::from(dg)
            + f64::from(db) * f64::from(db))
            / 3.0;

        let la = 0.2126 * f64::from(a_rgba[o])
            + 0.7152 * f64::from(a_rgba[o + 1])
            + 0.0722 * f64::from(a_rgba[o + 2]);
        let lb = 0.2126 * f64::from(b_rgba[o])
            + 0.7152 * f64::from(b_rgba[o + 1])
            + 0.0722 * f64::from(b_rgba[o + 2]);
        luma_a.push(la);
        luma_b.push(lb);

        if max_d >= 8 {
            changed += 1;
            // Highlight changed regions in Zenko vermilion (#ea5829) scaled by difference magnitude
            let intensity = ((f32::from(max_d) / 140.0).clamp(0.35, 1.0)).min(1.0);
            let base = (lb as f32 * 0.35).min(255.0);
            heatmap[o] = (base + (234.0 - base) * intensity).round().min(255.0) as u8;
            heatmap[o + 1] = (base + (88.0 - base) * intensity).round().min(255.0) as u8;
            heatmap[o + 2] = (base + (41.0 - base) * intensity).round().min(255.0) as u8;
            heatmap[o + 3] = 255;
        } else {
            // Muted desaturated grayscale backdrop so changed areas pop immediately
            let g = (lb * 0.42).round().min(255.0) as u8;
            heatmap[o] = g;
            heatmap[o + 1] = g;
            heatmap[o + 2] = g;
            heatmap[o + 3] = 255;
        }
    }

    // 8x8 block-luminance SSIM (Wang et al. 2004: C1=(0.01*255)^2, C2=(0.03*255)^2)
    let c1 = (0.01_f64 * 255.0).powi(2);
    let c2 = (0.03_f64 * 255.0).powi(2);
    let wi = aw as usize;
    let hi = ah as usize;
    let mut ssim_acc = 0.0_f64;
    let mut block_count = 0usize;
    let mut by = 0usize;
    while by < hi {
        let bh_blk = (hi - by).min(8);
        let mut bx = 0usize;
        while bx < wi {
            let bw_blk = (wi - bx).min(8);
            let n = (bw_blk * bh_blk) as f64;
            let mut mean_a = 0.0;
            let mut mean_b = 0.0;
            for y in by..by + bh_blk {
                let row = y * wi;
                for x in bx..bx + bw_blk {
                    mean_a += luma_a[row + x];
                    mean_b += luma_b[row + x];
                }
            }
            mean_a /= n;
            mean_b /= n;
            let mut var_a = 0.0;
            let mut var_b = 0.0;
            let mut cov = 0.0;
            for y in by..by + bh_blk {
                let row = y * wi;
                for x in bx..bx + bw_blk {
                    let da = luma_a[row + x] - mean_a;
                    let db = luma_b[row + x] - mean_b;
                    var_a += da * da;
                    var_b += db * db;
                    cov += da * db;
                }
            }
            var_a /= n;
            var_b /= n;
            cov /= n;
            let num = (2.0 * mean_a * mean_b + c1) * (2.0 * cov + c2);
            let den = (mean_a * mean_a + mean_b * mean_b + c1) * (var_a + var_b + c2);
            ssim_acc += (num / den.max(1e-9)).clamp(-1.0, 1.0);
            block_count += 1;
            bx += 8;
        }
        by += 8;
    }

    let ssim = (ssim_acc / (block_count.max(1) as f64)).clamp(0.0, 1.0);
    let mae = mae_sum / (pixels as f64);
    let mse = mse_sum / (pixels as f64);
    let psnr = if mse < 1e-9 {
        99.9
    } else {
        (10.0 * ((255.0 * 255.0) / mse).log10()).min(99.9)
    };
    let changed_pct = (changed as f64) * 100.0 / (pixels as f64);

    let heatmap_png = encode_rgba8_to_png(&heatmap, aw, ah)?;
    let report = VisualDiffReport {
        width: aw,
        height: ah,
        ssim_0_to_1: (ssim * 10_000.0).round() / 10_000.0,
        psnr_db: (psnr * 100.0).round() / 100.0,
        mae_0_to_255: (mae * 100.0).round() / 100.0,
        changed_pixel_pct: (changed_pct * 100.0).round() / 100.0,
        identical: changed == 0 && mae < 0.01,
    };
    Ok((report, heatmap_png))
}

// ── Reference Video / GIF Pacing & 60/30/10 Palette Extraction ───────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedPalette603010 {
    pub bg: String,
    pub surface: String,
    pub fg: String,
    pub muted: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceShotSegment {
    pub index: usize,
    pub start_sec: f64,
    pub end_sec: f64,
    pub duration_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferencePacingReport {
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: String,
    pub sampled_frames: usize,
    pub estimated_duration_sec: f64,
    pub shot_count: usize,
    pub avg_shot_duration_sec: f64,
    pub shots: Vec<ReferenceShotSegment>,
    pub extracted_palette: ExtractedPalette603010,
}

/// Analyzes an animated `.gif` (pure Rust `gif` decoder) or ordered RGBA8 frame list using
/// 16-bin RGB Chi-Square shot-boundary detection and luminance/chroma bucketing to extract a
/// pacing blueprint & 60/30/10 palette.
pub fn analyze_reference_gif_bytes(gif_bytes: &[u8]) -> ZStudioResult<ReferencePacingReport> {
    let mut dec_opts = gif::DecodeOptions::new();
    dec_opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = dec_opts
        .read_info(Cursor::new(gif_bytes))
        .map_err(|e| ZStudioError::invalid_arg(format!("invalid GIF: {e}"), "Provide a valid `.gif` file."))?;
    let w = u32::from(decoder.width());
    let h = u32::from(decoder.height());
    let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut frames = Vec::new();
    let mut timestamps = Vec::new();
    let mut cursor_sec = 0.0_f64;

    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|e| ZStudioError::render(format!("GIF frame decode error: {e}")))?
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
                let s_off = (row * fw + col) * 4;
                if frame.buffer.get(s_off + 3).copied().unwrap_or(0) > 0 {
                    let d_off = (cy * (w as usize) + cx) * 4;
                    if d_off + 4 <= canvas.len() && s_off + 4 <= frame.buffer.len() {
                        canvas[d_off..d_off + 4].copy_from_slice(&frame.buffer[s_off..s_off + 4]);
                    }
                }
            }
        }
        timestamps.push(cursor_sec);
        frames.push(canvas.clone());
        let delay_sec = (f64::from(frame.delay.max(2)) / 100.0).max(0.02);
        cursor_sec += delay_sec;
        if frames.len() >= 180 {
            break;
        }
    }

    if frames.is_empty() {
        return Err(ZStudioError::render("GIF contained 0 frames"));
    }
    Ok(analyze_reference_rgba_sequence(&frames, &timestamps, cursor_sec, w, h))
}

/// Analyzes an ordered sequence of RGBA8 frames + timestamps via RGB Chi-Square shot boundary
/// detection and dominant 60/30/10 palette extraction.
pub fn analyze_reference_rgba_sequence(
    frames: &[Vec<u8>],
    timestamps: &[f64],
    total_duration_sec: f64,
    width: u32,
    height: u32,
) -> ReferencePacingReport {
    let hists: Vec<[f64; 48]> = frames.iter().map(|f| rgb_16bin_hist(f)).collect();
    let mut cut_indices = vec![0usize];
    for i in 1..hists.len() {
        let dist = chi_square_dist(&hists[i - 1], &hists[i]);
        let prev_cut_t = timestamps.get(*cut_indices.last().unwrap_or(&0)).copied().unwrap_or(0.0);
        let cur_t = timestamps.get(i).copied().unwrap_or(0.0);
        if dist > 0.38 && (cur_t - prev_cut_t) >= 0.45 {
            cut_indices.push(i);
        }
    }

    let mut shots = Vec::with_capacity(cut_indices.len());
    for (idx, &start_i) in cut_indices.iter().enumerate() {
        let start_sec = timestamps.get(start_i).copied().unwrap_or(0.0);
        let end_sec = cut_indices
            .get(idx + 1)
            .and_then(|&next_i| timestamps.get(next_i).copied())
            .unwrap_or(total_duration_sec.max(start_sec + 0.1));
        shots.push(ReferenceShotSegment {
            index: idx + 1,
            start_sec: (start_sec * 100.0).round() / 100.0,
            end_sec: (end_sec * 100.0).round() / 100.0,
            duration_sec: ((end_sec - start_sec).max(0.05) * 100.0).round() / 100.0,
        });
    }

    let avg_shot = if shots.is_empty() {
        total_duration_sec
    } else {
        shots.iter().map(|s| s.duration_sec).sum::<f64>() / (shots.len() as f64)
    };
    let palette = extract_dominant_60_30_10_palette(frames);
    let aspect_ratio = classify_aspect_label(width, height).to_string();

    ReferencePacingReport {
        width,
        height,
        aspect_ratio,
        sampled_frames: frames.len(),
        estimated_duration_sec: (total_duration_sec * 100.0).round() / 100.0,
        shot_count: shots.len(),
        avg_shot_duration_sec: (avg_shot * 100.0).round() / 100.0,
        shots,
        extracted_palette: palette,
    }
}

/// Extracts a high-contrast 60/30/10 palette (`bg`, `surface`, `fg`, `muted`, `accent`)
/// from sampled RGBA8 frames via quantized 4-bit color histogramming & chroma ranking.
pub fn extract_dominant_60_30_10_palette(frames: &[Vec<u8>]) -> ExtractedPalette603010 {
    // 4096-bin 4-bit RGB histogram (4*4*4 bits = 4096 buckets, O(1) memory)
    let mut counts = vec![0u32; 4096];
    let mut sum_r = vec![0u64; 4096];
    let mut sum_g = vec![0u64; 4096];
    let mut sum_b = vec![0u64; 4096];

    for frame in frames.iter().take(24) {
        let px_count = frame.len() / 4;
        let step = (px_count / 2048).max(1);
        let mut i = 0usize;
        while i < px_count {
            let o = i * 4;
            if frame[o + 3] >= 128 {
                let r = frame[o];
                let g = frame[o + 1];
                let b = frame[o + 2];
                let bin = ((usize::from(r >> 4)) << 8)
                    | ((usize::from(g >> 4)) << 4)
                    | usize::from(b >> 4);
                counts[bin] += 1;
                sum_r[bin] += u64::from(r);
                sum_g[bin] += u64::from(g);
                sum_b[bin] += u64::from(b);
            }
            i += step;
        }
    }

    let mut dominant_bin = 0usize;
    let mut dominant_cnt = 0u32;
    let mut best_accent = Rgba8::new(234, 88, 41, 255);
    let mut best_accent_score = 0.0_f64;

    for bin in 0..4096 {
        let c = counts[bin];
        if c == 0 {
            continue;
        }
        if c > dominant_cnt {
            dominant_cnt = c;
            dominant_bin = bin;
        }
        let r = (sum_r[bin] / u64::from(c)) as u8;
        let g = (sum_g[bin] / u64::from(c)) as u8;
        let b = (sum_b[bin] / u64::from(c)) as u8;
        let max_ch = r.max(g).max(b);
        let min_ch = r.min(g).min(b);
        let chroma = f64::from(max_ch - min_ch) / 255.0;
        let score = chroma * chroma * (f64::from(c) + 1.0).ln();
        if chroma > 0.25 && score > best_accent_score {
            best_accent_score = score;
            best_accent = Rgba8::new(r, g, b, 255);
        }
    }

    let bg = if dominant_cnt > 0 {
        Rgba8::new(
            (sum_r[dominant_bin] / u64::from(dominant_cnt)) as u8,
            (sum_g[dominant_bin] / u64::from(dominant_cnt)) as u8,
            (sum_b[dominant_bin] / u64::from(dominant_cnt)) as u8,
            255,
        )
    } else {
        Rgba8::new(10, 10, 11, 255)
    };
    let bg_luma = 0.2126 * f32::from(bg.r) + 0.7152 * f32::from(bg.g) + 0.0722 * f32::from(bg.b);
    let is_dark = bg_luma < 128.0;
    let surface = if is_dark {
        Rgba8::new(bg.r.saturating_add(14), bg.g.saturating_add(14), bg.b.saturating_add(16), 255)
    } else {
        Rgba8::new(bg.r.saturating_sub(12), bg.g.saturating_sub(12), bg.b.saturating_sub(10), 255)
    };
    let fg = if is_dark {
        Rgba8::new(245, 245, 246, 255)
    } else {
        Rgba8::new(18, 18, 22, 255)
    };
    let muted = if is_dark {
        Rgba8::new(161, 161, 170, 255)
    } else {
        Rgba8::new(100, 102, 112, 255)
    };

    ExtractedPalette603010 {
        bg: bg.to_hex_rgb(),
        surface: surface.to_hex_rgb(),
        fg: fg.to_hex_rgb(),
        muted: muted.to_hex_rgb(),
        accent: best_accent.to_hex_rgb(),
    }
}

fn rgb_16bin_hist(rgba: &[u8]) -> [f64; 48] {
    let mut h = [0.0_f64; 48];
    let px = rgba.len() / 4;
    if px == 0 {
        return h;
    }
    let step = (px / 1024).max(1);
    let mut samples = 0.0_f64;
    let mut i = 0usize;
    while i < px {
        let o = i * 4;
        h[usize::from(rgba[o] >> 4)] += 1.0;
        h[16 + usize::from(rgba[o + 1] >> 4)] += 1.0;
        h[32 + usize::from(rgba[o + 2] >> 4)] += 1.0;
        samples += 1.0;
        i += step;
    }
    let norm = samples.max(1.0);
    for v in &mut h {
        *v /= norm;
    }
    h
}

fn chi_square_dist(a: &[f64; 48], b: &[f64; 48]) -> f64 {
    let mut acc = 0.0_f64;
    for i in 0..48 {
        let sum = a[i] + b[i];
        if sum > 1e-9 {
            let d = a[i] - b[i];
            acc += (d * d) / sum;
        }
    }
    acc * 0.5
}

const ASPECT_RATIO_LABELS: &[(f64, f64, &str)] = &[
    (16.0 / 9.0, 0.12, "16:9"),
    (9.0 / 16.0, 0.12, "9:16"),
    (1.0, 0.08, "1:1"),
    (4.0 / 3.0, 0.12, "4:3"),
];

fn classify_aspect_label(w: u32, h: u32) -> &'static str {
    if h == 0 {
        return "unknown";
    }
    let r = (w as f64) / (h as f64);
    ASPECT_RATIO_LABELS
        .iter()
        .find_map(|&(target, tol, label)| ((r - target).abs() < tol).then_some(label))
        .unwrap_or("custom")
}

pub fn decode_png_to_rgba8(bytes: &[u8]) -> ZStudioResult<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| ZStudioError::invalid_arg(format!("invalid PNG: {e}"), "Provide a valid PNG file."))?;
    let header_info = reader.info();
    crate::darkroom::validate_darkroom_dims(header_info.width, header_info.height)?;
    let Some(buf_size) = reader.output_buffer_size() else {
        return Err(ZStudioError::render("PNG output buffer size overflow"));
    };
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| ZStudioError::render(format!("PNG frame decode failed: {e}")))?;
    let raw = &buf[..info.buffer_size()];
    let pixels = (info.width as usize) * (info.height as usize);
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixels * 4);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixels * 4);
            for chunk in raw.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixels * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => {
            return Err(ZStudioError::render("unsupported PNG color layout"));
        }
    };
    Ok((info.width, info.height, rgba))
}

fn encode_rgba8_to_png(rgba: &[u8], w: u32, h: u32) -> ZStudioResult<Vec<u8>> {
    let mut out = Vec::with_capacity((w as usize * h as usize) / 2);
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| ZStudioError::encode(format!("diff PNG header failed: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| ZStudioError::encode(format!("diff PNG write failed: {e}")))?;
    }
    Ok(out)
}

fn resize_rgba_nearest(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    for y in 0..dh as usize {
        let sy = ((y as u64 * u64::from(sh)) / u64::from(dh.max(1))) as usize;
        for x in 0..dw as usize {
            let sx = ((x as u64 * u64::from(sw)) / u64::from(dw.max(1))) as usize;
            let s_off = (sy.min(sh as usize - 1) * (sw as usize) + sx.min(sw as usize - 1)) * 4;
            let d_off = (y * (dw as usize) + x) * 4;
            if s_off + 4 <= src.len() && d_off + 4 <= out.len() {
                out[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
            }
        }
    }
    out
}

/// Helper to read straight-RGBA8 bytes from a `Pixmap`.
pub fn pixmap_to_straight_rgba8(pm: &Pixmap) -> Vec<u8> {
    pm.clone().take_rgba8(ImageAlphaType::Alpha)
}
