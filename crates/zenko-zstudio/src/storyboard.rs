//! HyperFrames-inspired Storyboard 3x3 Keyframe Contact Sheet & Deterministic Motion QA Gate.
//!
//! Renders a single fast visual contact-sheet PNG across milestone keyframes + runs
//! deterministic motion design lints (Single-Focus, Pacing, Overflow, Contrast, Dead-Frame
//! pixel variance) BEFORE expensive full-video encoding.

use crate::constants::{Rgba8, STORYBOARD_DEFAULT_COLS, STORYBOARD_DEFAULT_ROWS};
use zenko_zcraft::constants::resolve_theme;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene, resolve_scene};
use crate::qa_diff::{SafeZoneProfile, audit_scene_safe_zones};
use crate::render_raster::{StudioRasterSession, render_scene_to_png};
use crate::scene::{
    BackgroundSpec, BoxStyle, ImageFit, PaintSpec, SceneNode, StudioCanvasSpec, TextAlign,
};
use crate::timeline::StudioMotionSpec;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use vello_cpu::Pixmap;
use vello_cpu::peniko::ImageAlphaType;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionQaReport {
    pub passed: bool,
    pub score_0_100: u8,
    pub total_frames: u32,
    pub duration_sec: f64,
    pub scene_count: usize,
    pub sampled_keyframes: usize,
    pub blank_frame_count: usize,
    pub overflow_count: usize,
    pub clipped_text_count: usize,
    pub min_contrast_ratio: f32,
    pub single_focus_violations: usize,
    pub pacing_warnings: usize,
    pub safe_zone_profile: String,
    pub safe_zone_violations: usize,
    pub warnings: Vec<String>,
    pub fix_directives: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryboardReceipt {
    pub width: u32,
    pub height: u32,
    pub cols: usize,
    pub rows: usize,
    pub sampled_frames: Vec<u32>,
    pub bytes: usize,
    pub qa: MotionQaReport,
}

/// Renders a tiled keyframe contact sheet (default 3x3 = 9 frames) + runs deterministic
/// Motion QA + Platform Safe-Zone checks across all sampled frames.
pub fn render_motion_storyboard(
    spec: &StudioMotionSpec,
    cols: Option<usize>,
    rows: Option<usize>,
) -> ZStudioResult<(Vec<u8>, StoryboardReceipt)> {
    render_motion_storyboard_with_safe_zone(spec, cols, rows, SafeZoneProfile::Auto)
}

/// Renders a tiled keyframe contact sheet with an explicit `SafeZoneProfile`.
pub fn render_motion_storyboard_with_safe_zone(
    spec: &StudioMotionSpec,
    cols: Option<usize>,
    rows: Option<usize>,
    safe_zone: SafeZoneProfile,
) -> ZStudioResult<(Vec<u8>, StoryboardReceipt)> {
    let timeline = spec.compile()?;
    let c = cols.unwrap_or(STORYBOARD_DEFAULT_COLS).clamp(1, 5);
    let r = rows.unwrap_or(STORYBOARD_DEFAULT_ROWS).clamp(1, 5);
    let sample_count = (c * r).min(timeline.clock.total_frames as usize).max(1);

    let last_frame = timeline.clock.total_frames.saturating_sub(1);
    let sampled_frames: Vec<u32> = (0..sample_count)
        .map(|i| {
            if sample_count == 1 {
                0
            } else {
                ((f64::from(last_frame) * (i as f64) / ((sample_count - 1) as f64)).round()) as u32
            }
        })
        .collect();

    let mut session = StudioRasterSession::new(timeline.width, timeline.height)?;
    let mut tile_pngs: Vec<(u32, f64, Vec<u8>)> = Vec::with_capacity(sample_count);

    let mut blank_frames = 0usize;
    let mut overflow_total = 0usize;
    let mut clipped_total = 0usize;
    let mut min_contrast = 0.0_f32;
    let mut safe_zone_violations = 0usize;
    let mut fix_directives: Vec<String> = Vec::new();
    let resolved_sz_profile = safe_zone.resolve_for_canvas(timeline.width, timeline.height);

    for &frame_idx in &sampled_frames {
        let resolved = timeline.evaluate_frame(frame_idx)?;
        overflow_total += resolved.audit.overflow_count;
        clipped_total += resolved.audit.clipped_text_count;
        if resolved.audit.min_contrast_ratio > 0.0
            && (min_contrast == 0.0 || resolved.audit.min_contrast_ratio < min_contrast)
        {
            min_contrast = resolved.audit.min_contrast_ratio;
        }
        let sz_audit = audit_scene_safe_zones(&resolved, resolved_sz_profile);
        safe_zone_violations += sz_audit.violation_count;
        for fix in sz_audit.fix_directives {
            if !fix_directives.contains(&fix) {
                fix_directives.push(fix);
            }
        }
        let pm = timeline.render_frame_pixmap(&mut session, frame_idx)?;
        if is_pixmap_uniform_blank(&pm) {
            blank_frames += 1;
        }
        let png_bytes = pm
            .into_png()
            .map_err(|e| ZStudioError::encode(format!("storyboard tile PNG failed: {e}")))?;
        tile_pngs.push((frame_idx, timeline.clock.time_sec(frame_idx), png_bytes));
    }

    // Motion design heuristics (HyperFrames rules)
    let mut warnings = Vec::new();
    let mut single_focus_violations = 0usize;
    let mut pacing_warnings = 0usize;
    for (idx, sc) in timeline.scenes.iter().enumerate() {
        if sc.tracks.len() > 4 {
            single_focus_violations += 1;
            warnings.push(format!(
                "scene {} has {} concurrent tracks (> 4 violates Single-Focus motion rule)",
                idx + 1,
                sc.tracks.len()
            ));
            fix_directives.push(format!(
                "Fix: Reduce scene {} concurrent tracks from {} to <= 4 to maintain Single-Focus clarity.",
                idx + 1,
                sc.tracks.len()
            ));
        }
        if sc.duration_sec < 0.6 {
            pacing_warnings += 1;
            warnings.push(format!(
                "scene {} is too brief ({:.2}s < 0.60s minimum readable hold)",
                idx + 1,
                sc.duration_sec
            ));
            fix_directives.push(format!(
                "Fix: Increase scene {} `duration_sec` to at least 0.8s for readable hold.",
                idx + 1
            ));
        } else if sc.duration_sec > 12.0 && sc.tracks.is_empty() {
            pacing_warnings += 1;
            warnings.push(format!(
                "scene {} holds static for {:.1}s (> 12s without animation)",
                idx + 1,
                sc.duration_sec
            ));
            fix_directives.push(format!(
                "Fix: Split scene {} or add motion tracks so static hold stays <= 12s.",
                idx + 1
            ));
        }
    }
    if blank_frames > 0 {
        warnings.push(format!(
            "{blank_frames} sampled keyframe(s) appear blank/uniform solid color"
        ));
        fix_directives.push(
            "Fix: Ensure frame 0 has visible foreground content (non-zero initial opacity or non-empty root)."
                .into(),
        );
    }
    if overflow_total > 0 {
        warnings.push(format!(
            "{overflow_total} layout overflow(s) detected across sampled keyframes"
        ));
        fix_directives.push(
            "Fix: Increase canvas size, reduce font sizes, or enable `fit_text: true` on overflowing nodes."
                .into(),
        );
    }
    if clipped_total > 0 {
        warnings.push(format!(
            "{clipped_total} text clipping event(s) detected across sampled keyframes"
        ));
        fix_directives.push(
            "Fix: Set `fit_text: true` on truncated text nodes or raise `max_lines`.".into(),
        );
    }
    if min_contrast > 0.0 && min_contrast < 3.0 {
        warnings.push(format!(
            "low minimum contrast ratio ({min_contrast:.2}:1 < 3.0:1)"
        ));
        fix_directives.push(
            "Fix: Use semantic theme tokens (`fg`, `muted`, `accent`) on contrasting `bg`/`surface` layers."
                .into(),
        );
    }
    if safe_zone_violations > 0 {
        warnings.push(format!(
            "{safe_zone_violations} text element(s) enter {} platform UI overlay zones",
            resolved_sz_profile.as_str()
        ));
    }

    let mut score: i32 = 100;
    score -= (blank_frames as i32) * 25;
    score -= (overflow_total.min(5) as i32) * 8;
    score -= (clipped_total.min(5) as i32) * 5;
    score -= (single_focus_violations as i32) * 6;
    score -= (pacing_warnings as i32) * 5;
    if matches!(
        resolved_sz_profile,
        SafeZoneProfile::Tiktok9x16 | SafeZoneProfile::Reels9x16 | SafeZoneProfile::YoutubeShorts9x16
    ) {
        score -= (safe_zone_violations.min(4) as i32) * 4;
    }
    if min_contrast > 0.0 && min_contrast < 3.0 {
        score -= 12;
    }
    let final_score = score.clamp(0, 100) as u8;
    let qa = MotionQaReport {
        passed: final_score >= 75 && blank_frames == 0,
        score_0_100: final_score,
        total_frames: timeline.clock.total_frames,
        duration_sec: timeline.clock.duration_sec(),
        scene_count: timeline.scenes.len(),
        sampled_keyframes: sample_count,
        blank_frame_count: blank_frames,
        overflow_count: overflow_total,
        clipped_text_count: clipped_total,
        min_contrast_ratio: min_contrast,
        single_focus_violations,
        pacing_warnings,
        safe_zone_profile: resolved_sz_profile.as_str().to_string(),
        safe_zone_violations,
        warnings,
        fix_directives,
    };

    // Compose crisp tiled contact sheet PNG
    let aspect = (timeline.width as f32 / timeline.height.max(1) as f32).clamp(0.45, 2.4);
    let tile_w = 380.0_f32;
    let tile_h = (tile_w / aspect).clamp(180.0, 420.0);
    let gap = 18.0_f32;
    let pad = 32.0_f32;
    let header_h = 64.0_f32;
    let label_h = 26.0_f32;
    let sheet_w = (pad * 2.0 + (c as f32) * tile_w + ((c - 1) as f32) * gap).round() as u32;
    let sheet_h =
        (pad * 2.0 + header_h + (r as f32) * (tile_h + label_h) + ((r - 1) as f32) * gap).round()
            as u32;

    let mut layers = vec![
        SceneNode::Text {
            text: format!(
                "{}  —  Storyboard ({} frames · {:.2}s · QA {}/100)",
                timeline.title.as_deref().unwrap_or("ZStudio Motion"),
                timeline.clock.total_frames,
                timeline.clock.duration_sec(),
                qa.score_0_100
            ),
            size: Some(20.0),
            bold: true,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(pad),
                y: Some(pad),
                width: Some(sheet_w as f32 - pad * 2.0),
                height: Some(28.0),
                ..Default::default()
            },
        },
        SceneNode::Text {
            text: format!(
                "{}x{} @ {} fps  ·  {} scene(s)  ·  {} warning(s)",
                timeline.width,
                timeline.height,
                timeline.clock.fps,
                timeline.scenes.len(),
                qa.warnings.len()
            ),
            size: Some(13.0),
            bold: false,
            italic: false,
            mono: true,
            color: Some("muted".into()),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(pad),
                y: Some(pad + 30.0),
                width: Some(sheet_w as f32 - pad * 2.0),
                height: Some(20.0),
                ..Default::default()
            },
        },
    ];

    // Pre-build contact sheet via ResolvedScene so we embed tile PNGs zero-copy (no base64 roundtrip!)
    for (idx, (frame_idx, t_sec, _)) in tile_pngs.iter().enumerate() {
        let col = idx % c;
        let row = idx / c;
        let tx = pad + (col as f32) * (tile_w + gap);
        let ty = pad + header_h + (row as f32) * (tile_h + label_h + gap);
        layers.push(SceneNode::Rect {
            dash: Vec::new(),
            style: BoxStyle {
                x: Some(tx),
                y: Some(ty),
                width: Some(tile_w),
                height: Some(tile_h + label_h),
                radius: Some(10.0),
                fill: Some(PaintSpec::Color("surface".into())),
                stroke: Some("border".into()),
                stroke_width: Some(1.0),
                ..Default::default()
            },
        });
        layers.push(SceneNode::Text {
            text: format!("#{frame_idx}  ·  {t_sec:.2}s"),
            size: Some(11.5),
            bold: false,
            italic: false,
            mono: true,
            color: Some("muted".into()),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(tx + 10.0),
                y: Some(ty + tile_h + 6.0),
                width: Some(tile_w - 20.0),
                height: Some(16.0),
                ..Default::default()
            },
        });
    }

    let sheet_spec = StudioCanvasSpec {
        preset: None,
        width: Some(sheet_w),
        height: Some(sheet_h),
        theme: timeline.theme.clone(),
        title: timeline.title.clone(),
        background: Some(BackgroundSpec::Solid { color: "bg".into() }),
        padding: Some(0.0),
        root: None,
        layers,
        ..Default::default()
    };
    let mut resolved: ResolvedScene = resolve_scene(&sheet_spec)?;
    for (idx, (_, _, png_bytes)) in tile_pngs.into_iter().enumerate() {
        let col = idx % c;
        let row = idx / c;
        let tx = pad + (col as f32) * (tile_w + gap);
        let ty = pad + header_h + (row as f32) * (tile_h + label_h + gap);
        resolved.commands.push(DrawCmd::RasterImage {
            x: tx + 1.0,
            y: ty + 1.0,
            w: tile_w - 2.0,
            h: tile_h - 2.0,
            radius: 9.0,
            png_bytes: Arc::new(png_bytes),
            fit: ImageFit::Contain,
            opacity: 1.0,
        });
    }

    let out_png = render_scene_to_png(&resolved)?;
    let receipt = StoryboardReceipt {
        width: sheet_w,
        height: sheet_h,
        cols: c,
        rows: r,
        sampled_frames,
        bytes: out_png.len(),
        qa,
    };
    Ok((out_png, receipt))
}

/// Checks sampled pixel RGB spread to catch broken uniform/blank frames cleanly.
fn is_pixmap_uniform_blank(pm: &Pixmap) -> bool {
    let rgba = pm.clone().take_rgba8(ImageAlphaType::Alpha);
    if rgba.len() < 16 {
        return true;
    }
    let pixel_count = rgba.len() / 4;
    let step = (pixel_count / 1024).max(1);
    let r0 = rgba[0];
    let g0 = rgba[1];
    let b0 = rgba[2];
    let mut i = 0usize;
    while i < pixel_count {
        let base = i * 4;
        let diff = rgba[base]
            .abs_diff(r0)
            .max(rgba[base + 1].abs_diff(g0))
            .max(rgba[base + 2].abs_diff(b0));
        if diff >= 6 {
            return false;
        }
        i += step;
    }
    true
}

/// Composes up to 4 evenly-spaced rendered `Pixmap` frames into a fast, lightweight 2x2 RGBA8
/// visual QA contact-sheet PNG (zero re-rendering; ideal for automatic multimodal inspection of
/// rendered 3D animations and videos).
pub fn compose_pixmaps_contact_sheet_png(frames: &[Pixmap]) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::render("cannot compose contact sheet from 0 frames"));
    }
    let last = frames.len().saturating_sub(1);
    let picks: [usize; 4] = [
        0,
        (last / 3).min(last),
        ((last * 2) / 3).min(last),
        last,
    ];
    let selected: Vec<Pixmap> = picks.iter().map(|&idx| frames[idx].clone()).collect();
    compose_pixmaps_contact_sheet_grid_png(&selected, 2, 2)
}

/// Composes an explicit list of rendered `Pixmap` frames into a `cols × rows` RGBA8 contact-sheet
/// PNG (clamped to `1..=4` on each axis), preserving exact frame ordering for timestamped QA.
pub fn compose_pixmaps_contact_sheet_grid_png(
    frames: &[Pixmap],
    cols: usize,
    rows: usize,
) -> ZStudioResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(ZStudioError::render("cannot compose contact sheet from 0 frames"));
    }
    let cols = cols.clamp(1, 4);
    let rows = rows.clamp(1, 4);
    let capacity = (cols * rows).max(1);
    let count = frames.len().min(capacity);
    let eff_cols = cols.min(count).max(1);
    let eff_rows = count.div_ceil(eff_cols).min(rows).max(1);

    let indices: Vec<usize> = if frames.len() <= capacity {
        (0..frames.len()).collect()
    } else {
        let last = frames.len() - 1;
        let denom = capacity.saturating_sub(1).max(1);
        (0..capacity)
            .map(|slot| ((slot * last) / denom).min(last))
            .collect()
    };

    let src_w = usize::from(frames[0].width()).max(1);
    let src_h = usize::from(frames[0].height()).max(1);
    let tile_w = src_w.min(480).max(64);
    let tile_h = ((src_h * tile_w) / src_w).clamp(48, 360);
    let gap = 4usize;
    let out_w = tile_w * eff_cols + gap * eff_cols.saturating_sub(1);
    let out_h = tile_h * eff_rows + gap * eff_rows.saturating_sub(1);
    let bg_rgba = Rgba8::from_rgb(resolve_theme(Some("obsidian_vermilion")).surface);
    let mut canvas = vec![0u8; out_w * out_h * 4];
    for px in canvas.chunks_exact_mut(4) {
        px.copy_from_slice(&[bg_rgba.r, bg_rgba.g, bg_rgba.b, 255]);
    }

    for (slot, &fi) in indices.iter().enumerate() {
        let pm = &frames[fi];
        let fw = usize::from(pm.width()).max(1);
        let fh = usize::from(pm.height()).max(1);
        let rgba = pm.clone().take_rgba8(ImageAlphaType::Alpha);
        let ox = (slot % eff_cols) * (tile_w + gap);
        let oy = (slot / eff_cols) * (tile_h + gap);
        for ty in 0..tile_h {
            let sy = ((ty * fh) / tile_h).min(fh - 1);
            let dst_row = (oy + ty) * out_w + ox;
            let src_row = sy * fw;
            for tx in 0..tile_w {
                let sx = ((tx * fw) / tile_w).min(fw - 1);
                let s = (src_row + sx) * 4;
                let d = (dst_row + tx) * 4;
                if s + 3 < rgba.len() && d + 3 < canvas.len() {
                    canvas[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
                }
            }
        }
    }

    let mut png_out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_out, out_w as u32, out_h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| ZStudioError::encode(format!("contact sheet PNG header failed: {e}")))?;
        writer
            .write_image_data(&canvas)
            .map_err(|e| ZStudioError::encode(format!("contact sheet PNG encode failed: {e}")))?;
    }
    Ok(png_out)
}
