//! Direct SIMD `vello_cpu` rasterizer for ZStudio `ResolvedScene` -> `Pixmap`, PNG, and WebP
//! (zero headless browser, zero intermediate SVG round-trip).

use crate::compositor::{
    apply_adjustment_layer_to_pixmap, apply_track_matte_pixmaps, warp_pixmap_perspective_25d,
};
use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene};
use crate::photo_ops::{BlendMode, composite_premul_source_over};
use crate::scene::{ImageFit, ResolvedPaint};
use crate::text_shape::{StudioFontSet, StudioFontStyle};
use crate::timeline::SceneTransitionKind;
use crate::vector::{VectorFillRule, VectorFilterSpec, VectorPatternKind};
use image_webp::{ColorType as WebpColorType, WebPEncoder};
use std::io::Cursor;
use std::sync::Arc;
use vello_cpu::filter_effects::{EdgeMode, Filter, FilterPrimitive};
use vello_cpu::kurbo::{Affine, Circle, Ellipse, Line, PathEl, Point, Rect, RoundedRect, Shape, Stroke};
use vello_cpu::peniko::{
    BlendMode as PenikoBlendMode, ColorStop, ColorStops, Extend, Fill as PenikoFill, Gradient,
    ImageAlphaType, ImageSampler, LinearGradientPosition, Mix, RadialGradientPosition,
    SweepGradientPosition,
};
use vello_cpu::{
    Image, ImageSource, Level, Mask, Pixmap, RasterizerSettings, RenderContext, RenderMode,
    RenderSettings, Resources,
};

/// Reusable CPU rasterizer session with deterministic full-frame & static-prefix dirty-layer
/// caching (eliminates buffer reallocations and skips re-rasterizing unchanged background/static
/// layers across animation frames; bounded to at most 2 cached `Pixmap`s).
pub struct StudioRasterSession {
    pub ctx: RenderContext,
    pub resources: Resources,
    pub width: u16,
    pub height: u16,
    last_full_hash: Option<u64>,
    last_full_pixmap: Option<Pixmap>,
    last_cmd_hashes: Vec<u64>,
    prefix_cache: Option<(usize, u64, Pixmap)>,
    pub full_cache_hits: u64,
    pub prefix_cache_hits: u64,
}

impl StudioRasterSession {
    pub fn new(width: u32, height: u32) -> ZStudioResult<Self> {
        let w = u16::try_from(width).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("width {width} exceeds u16 rasterizer limit"),
        })?;
        let h = u16::try_from(height).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("height {height} exceeds u16 rasterizer limit"),
        })?;
        let settings = RenderSettings {
            level: Level::new(),
            num_threads: 0,
        };
        Ok(Self {
            ctx: RenderContext::new_with(w, h, settings),
            resources: Resources::new(),
            width: w,
            height: h,
            last_full_hash: None,
            last_full_pixmap: None,
            last_cmd_hashes: Vec::new(),
            prefix_cache: None,
            full_cache_hits: 0,
            prefix_cache_hits: 0,
        })
    }

    fn rasterize_slice(&mut self, fonts: &StudioFontSet, cmds: &[DrawCmd]) -> Pixmap {
        self.ctx.reset();
        draw_command_slice(&mut self.ctx, &mut self.resources, fonts, cmds);
        self.ctx.flush();
        let mut pixmap = Pixmap::new(self.width, self.height);
        self.ctx.render_with(
            &mut pixmap,
            &mut self.resources,
            RasterizerSettings {
                render_mode: RenderMode::OptimizeQuality,
                ..Default::default()
            },
        );
        pixmap
    }

    /// Renders `scene` into a `Pixmap`, reusing cached full frames and unchanged static prefixes
    /// across sequential animation frames with exact premultiplied SourceOver parity.
    pub fn render_pixmap(&mut self, scene: &ResolvedScene) -> ZStudioResult<Pixmap> {
        let fonts = StudioFontSet::load_cached()?;
        let cmd_hashes: Vec<u64> = scene.commands.iter().map(hash_draw_cmd).collect();
        let full_hash = fold_command_hashes(self.width, self.height, &cmd_hashes);

        // 1. Exact full-frame hit (hold frames, paused scenes, static slides)
        if self.last_full_hash == Some(full_hash)
            && let Some(ref cached) = self.last_full_pixmap
        {
            self.full_cache_hits += 1;
            return Ok(cached.clone());
        }

        // 1b. Segmented 32-bit linear compositor path when AdjustmentLayer / TrackMatte / Perspective25D present
        if has_compositor_cmds(&scene.commands) {
            let theme = zenko_zcraft::constants::resolve_theme(Some(scene.theme_id));
            let pixmap = self.render_segmented_slice(&fonts, &scene.commands, &[], theme)?;
            self.prefix_cache = None;
            self.last_full_hash = Some(full_hash);
            self.last_full_pixmap = Some(pixmap.clone());
            self.last_cmd_hashes = cmd_hashes;
            return Ok(pixmap);
        }

        // 2. Compute longest unchanged command prefix against previous frame,
        //    clamped back to a balanced clip boundary (net clip_depth == 0) so
        //    a PushClip/PopClip pair is never split across cached prefix & dynamic overlay.
        let raw_prefix = cmd_hashes
            .iter()
            .zip(self.last_cmd_hashes.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let mut shared_prefix = 0usize;
        let mut clip_depth = 0usize;
        let mut transform_depth = 0usize;
        let mut layer_depth = 0usize;
        for (idx, cmd) in scene.commands.iter().take(raw_prefix).enumerate() {
            match cmd {
                DrawCmd::PushClip { .. } => clip_depth += 1,
                DrawCmd::PopClip => clip_depth = clip_depth.saturating_sub(1),
                DrawCmd::PushTransform { .. } => transform_depth += 1,
                DrawCmd::PopTransform => transform_depth = transform_depth.saturating_sub(1),
                DrawCmd::PushLayer { .. } => layer_depth += 1,
                DrawCmd::PopLayer => layer_depth = layer_depth.saturating_sub(1),
                _ => {}
            }
            if clip_depth == 0 && transform_depth == 0 && layer_depth == 0 {
                shared_prefix = idx + 1;
            }
        }

        let pixmap = if shared_prefix >= 2 && shared_prefix < scene.commands.len() {
            let prefix_hash =
                fold_command_hashes(self.width, self.height, &cmd_hashes[..shared_prefix]);
            let mut base = if let Some((cached_len, cached_hash, ref cached_pm)) = self.prefix_cache
                && cached_len == shared_prefix
                && cached_hash == prefix_hash
            {
                self.prefix_cache_hits += 1;
                cached_pm.clone()
            } else {
                let rendered_prefix =
                    self.rasterize_slice(&fonts, &scene.commands[..shared_prefix]);
                self.prefix_cache = Some((shared_prefix, prefix_hash, rendered_prefix.clone()));
                rendered_prefix
            };
            let dynamic_layer = self.rasterize_slice(&fonts, &scene.commands[shared_prefix..]);
            composite_premul_source_over(&mut base, &dynamic_layer);
            base
        } else {
            self.prefix_cache = None;
            self.rasterize_slice(&fonts, &scene.commands)
        };

        self.last_full_hash = Some(full_hash);
        self.last_full_pixmap = Some(pixmap.clone());
        self.last_cmd_hashes = cmd_hashes;
        Ok(pixmap)
    }

    fn render_segmented_slice(
        &mut self,
        fonts: &StudioFontSet,
        cmds: &[DrawCmd],
        outer_transforms: &[[f64; 6]],
        theme: &'static zenko_zcraft::constants::DocumentTheme,
    ) -> ZStudioResult<Pixmap> {
        let mut dst = Pixmap::new(self.width, self.height);
        let mut pending: Vec<DrawCmd> = Vec::new();
        let mut tf_stack: Vec<[f64; 6]> = outer_transforms.to_vec();

        let flush_pending = |sess: &mut Self,
                             dst_pm: &mut Pixmap,
                             pend: &mut Vec<DrawCmd>,
                             tfs: &[[f64; 6]]| {
            if pend.is_empty() {
                return;
            }
            let mut batch = Vec::with_capacity(pend.len() + tfs.len() * 2);
            for &aff in tfs {
                batch.push(DrawCmd::PushTransform { affine: aff });
            }
            batch.append(pend);
            for _ in tfs {
                batch.push(DrawCmd::PopTransform);
            }
            let seg = sess.rasterize_slice(fonts, &batch);
            composite_premul_source_over(dst_pm, &seg);
        };

        let mut i = 0usize;
        while i < cmds.len() {
            match &cmds[i] {
                DrawCmd::PushTransform { affine } => {
                    flush_pending(self, &mut dst, &mut pending, &tf_stack);
                    tf_stack.push(*affine);
                    i += 1;
                }
                DrawCmd::PopTransform => {
                    flush_pending(self, &mut dst, &mut pending, &tf_stack);
                    let _ = tf_stack.pop();
                    i += 1;
                }
                DrawCmd::AdjustmentLayer {
                    ops,
                    mask_path,
                    blend_mode,
                    opacity,
                    time_sec,
                } => {
                    flush_pending(self, &mut dst, &mut pending, &tf_stack);
                    apply_adjustment_layer_to_pixmap(
                        &mut dst,
                        ops,
                        mask_path.as_ref(),
                        *blend_mode,
                        *opacity,
                        theme,
                        *time_sec,
                    )?;
                    i += 1;
                }
                DrawCmd::BeginTrackMatte { matte_kind } => {
                    flush_pending(self, &mut dst, &mut pending, &tf_stack);
                    let (split_idx, end_idx) = find_track_matte_span(cmds, i);
                    let matte_slice = &cmds[(i + 1)..split_idx];
                    let content_slice = if split_idx < end_idx {
                        &cmds[(split_idx + 1)..end_idx]
                    } else {
                        &[]
                    };
                    let matte_pm =
                        self.render_segmented_slice(fonts, matte_slice, &tf_stack, theme)?;
                    let content_pm =
                        self.render_segmented_slice(fonts, content_slice, &tf_stack, theme)?;
                    let modulated = apply_track_matte_pixmaps(&content_pm, &matte_pm, *matte_kind);
                    composite_premul_source_over(&mut dst, &modulated);
                    i = (end_idx + 1).min(cmds.len());
                }
                DrawCmd::BeginPerspective25D { spec, bounds } => {
                    flush_pending(self, &mut dst, &mut pending, &tf_stack);
                    let end_idx = find_perspective_end(cmds, i);
                    let inner_slice = &cmds[(i + 1)..end_idx];
                    let card_pm =
                        self.render_segmented_slice(fonts, inner_slice, &tf_stack, theme)?;
                    let warped = warp_pixmap_perspective_25d(&card_pm, *bounds, spec);
                    composite_premul_source_over(&mut dst, &warped);
                    i = (end_idx + 1).min(cmds.len());
                }
                DrawCmd::TrackMatteContent | DrawCmd::EndTrackMatte | DrawCmd::EndPerspective25D => {
                    i += 1;
                }
                other => {
                    pending.push(other.clone());
                    i += 1;
                }
            }
        }
        flush_pending(self, &mut dst, &mut pending, &tf_stack);
        Ok(dst)
    }
}

fn has_compositor_cmds(cmds: &[DrawCmd]) -> bool {
    cmds.iter().any(|c| {
        matches!(
            c,
            DrawCmd::AdjustmentLayer { .. }
                | DrawCmd::BeginTrackMatte { .. }
                | DrawCmd::BeginPerspective25D { .. }
        )
    })
}

fn find_track_matte_span(cmds: &[DrawCmd], begin_idx: usize) -> (usize, usize) {
    let mut depth = 0usize;
    let mut split_idx = cmds.len();
    for (idx, c) in cmds.iter().enumerate().skip(begin_idx + 1) {
        match c {
            DrawCmd::BeginTrackMatte { .. } => depth += 1,
            DrawCmd::TrackMatteContent if depth == 0 && split_idx == cmds.len() => {
                split_idx = idx;
            }
            DrawCmd::EndTrackMatte => {
                if depth == 0 {
                    return (split_idx.min(idx), idx);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    (split_idx.min(cmds.len()), cmds.len())
}

fn find_perspective_end(cmds: &[DrawCmd], begin_idx: usize) -> usize {
    let mut depth = 0usize;
    for (idx, c) in cmds.iter().enumerate().skip(begin_idx + 1) {
        match c {
            DrawCmd::BeginPerspective25D { .. } => depth += 1,
            DrawCmd::EndPerspective25D => {
                if depth == 0 {
                    return idx;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    cmds.len()
}

/// Renders a `ResolvedScene` directly to a premultiplied RGBA8 `vello_cpu::Pixmap`.
pub fn render_scene_to_pixmap(scene: &ResolvedScene) -> ZStudioResult<Pixmap> {
    let mut session = StudioRasterSession::new(scene.width, scene.height)?;
    session.render_pixmap(scene)
}

/// Renders a `ResolvedScene` directly to lossless PNG bytes.
pub fn render_scene_to_png(scene: &ResolvedScene) -> ZStudioResult<Vec<u8>> {
    let pixmap = render_scene_to_pixmap(scene)?;
    pixmap
        .into_png()
        .map_err(|e| ZStudioError::encode(format!("PNG encoding failed: {e}")))
}

/// Renders a `ResolvedScene` directly to pure-Rust WebP bytes.
pub fn render_scene_to_webp(scene: &ResolvedScene) -> ZStudioResult<Vec<u8>> {
    let pixmap = render_scene_to_pixmap(scene)?;
    let w = u32::from(pixmap.width());
    let h = u32::from(pixmap.height());
    let rgba = pixmap.take_rgba8(ImageAlphaType::Alpha);
    encode_rgba8_to_webp(w, h, &rgba)
}

/// Encodes straight RGBA8 pixels directly to pure-Rust lossless WebP bytes.
pub fn encode_rgba8_to_webp(width: u32, height: u32, rgba: &[u8]) -> ZStudioResult<Vec<u8>> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| ZStudioError::DimensionLimit {
            message: format!("WebP dimensions {width}x{height} overflow"),
        })?;
    if rgba.len() != expected {
        return Err(ZStudioError::encode(format!(
            "RGBA8 buffer length {} does not match {}x{} ({expected} bytes)",
            rgba.len(),
            width,
            height
        )));
    }
    let mut out = Vec::with_capacity((expected / 16).max(1024));
    WebPEncoder::new(&mut out)
        .encode(rgba, width, height, WebpColorType::Rgba8)
        .map_err(|e| ZStudioError::encode(format!("WebP encoding failed: {e}")))?;
    Ok(out)
}

/// Converts straight RGBA8 pixels (bilinearly resized if source and target dimensions differ)
/// into a premultiplied `vello_cpu::Pixmap` ready for GIF/APNG/WebP/MP4 encoding.
pub fn rgba8_to_premul_pixmap(
    src_w: u32,
    src_h: u32,
    rgba: &[u8],
    target_w: u32,
    target_h: u32,
) -> ZStudioResult<Pixmap> {
    let expected = (src_w as usize)
        .checked_mul(src_h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| ZStudioError::DimensionLimit {
            message: format!("source dimensions {src_w}x{src_h} overflow"),
        })?;
    if rgba.len() != expected {
        return Err(ZStudioError::render(format!(
            "RGBA8 buffer length {} does not match {}x{} ({expected} bytes)",
            rgba.len(),
            src_w,
            src_h
        )));
    }
    let tw = u16::try_from(target_w).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("width {target_w} exceeds u16 rasterizer limit"),
    })?;
    let th = u16::try_from(target_h).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("height {target_h} exceeds u16 rasterizer limit"),
    })?;
    if tw == 0 || th == 0 || src_w == 0 || src_h == 0 {
        return Err(ZStudioError::DimensionLimit {
            message: "zero-dimension RGBA8 frame cannot be converted to Pixmap".into(),
        });
    }

    let resized_owned;
    let src_buf: &[u8] = if src_w == target_w && src_h == target_h {
        rgba
    } else {
        resized_owned = resize_rgba8_bilinear(rgba, src_w, src_h, target_w, target_h);
        &resized_owned
    };

    let mut pm = Pixmap::new(tw, th);
    let dst = pm.data_as_u8_slice_mut();
    for (d, s) in dst.chunks_exact_mut(4).zip(src_buf.chunks_exact(4)) {
        let a = u16::from(s[3]);
        d[0] = ((u16::from(s[0]) * a + 127) / 255) as u8;
        d[1] = ((u16::from(s[1]) * a + 127) / 255) as u8;
        d[2] = ((u16::from(s[2]) * a + 127) / 255) as u8;
        d[3] = s[3];
    }
    Ok(pm)
}

fn resize_rgba8_bilinear(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let sw_i = sw as usize;
    let sh_i = sh as usize;
    let dw_i = dw as usize;
    let dh_i = dh as usize;
    let mut out = vec![0u8; dw_i * dh_i * 4];
    let scale_x = f64::from(sw) / f64::from(dw.max(1));
    let scale_y = f64::from(sh) / f64::from(dh.max(1));

    for dy in 0..dh_i {
        let sy = ((dy as f64 + 0.5) * scale_y - 0.5).clamp(0.0, (sh_i.saturating_sub(1)) as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh_i - 1);
        let fy = sy - (y0 as f64);
        let iy = 1.0 - fy;

        for dx in 0..dw_i {
            let sx = ((dx as f64 + 0.5) * scale_x - 0.5).clamp(0.0, (sw_i.saturating_sub(1)) as f64);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw_i - 1);
            let fx = sx - (x0 as f64);
            let ix = 1.0 - fx;

            let i00 = (y0 * sw_i + x0) * 4;
            let i10 = (y0 * sw_i + x1) * 4;
            let i01 = (y1 * sw_i + x0) * 4;
            let i11 = (y1 * sw_i + x1) * 4;
            let dst_i = (dy * dw_i + dx) * 4;

            for c in 0..4 {
                let top = f64::from(src[i00 + c]) * ix + f64::from(src[i10 + c]) * fx;
                let bot = f64::from(src[i01 + c]) * ix + f64::from(src[i11 + c]) * fx;
                out[dst_i + c] = (top * iy + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Blends multiple sub-frame premultiplied RGBA8 `Pixmap`s equally for deterministic shutter-angle
/// temporal motion blur (zero external dependencies).
pub fn blend_pixmaps_average(frames: &[Pixmap]) -> ZStudioResult<Pixmap> {
    let Some(first) = frames.first() else {
        return Err(ZStudioError::render("cannot average 0 pixmaps"));
    };
    if frames.len() == 1 {
        return Ok(first.clone());
    }
    let w = first.width();
    let h = first.height();
    let byte_len = usize::from(w) * usize::from(h) * 4;
    let mut accum = vec![0u32; byte_len];
    let mut valid_count = 0u32;
    for pm in frames {
        let slice = pm.data_as_u8_slice();
        if slice.len() != byte_len {
            continue;
        }
        valid_count += 1;
        for (acc, &b) in accum.iter_mut().zip(slice.iter()) {
            *acc += u32::from(b);
        }
    }
    let denom = valid_count.max(1);
    let half = denom / 2;
    let mut out = Pixmap::new(w, h);
    let dst = out.data_as_u8_slice_mut();
    for (d, &sum) in dst.iter_mut().zip(accum.iter()) {
        *d = ((sum + half) / denom).min(255) as u8;
    }
    Ok(out)
}

/// Pixel-exact geometric mask & blur compositor for rich Remotion/HyperFrames transitions
/// (`WipeLeft`, `WipeUp`, `ClockWipe`, `Iris`, `Flip`, `BlurDissolve`).
pub fn composite_pixmaps_transition(
    prev: &Pixmap,
    next: &Pixmap,
    kind: SceneTransitionKind,
    t: f32,
) -> Pixmap {
    let u = t.clamp(0.0, 1.0);
    if u <= 1e-4 {
        return prev.clone();
    }
    if u >= 1.0 - 1e-4 {
        return next.clone();
    }
    let w = next.width();
    let h = next.height();
    let wf = f32::from(w).max(1.0);
    let hf = f32::from(h).max(1.0);
    let a = prev.data_as_u8_slice();
    let b = next.data_as_u8_slice();
    if a.len() != b.len() {
        return next.clone();
    }

    let mut out = Pixmap::new(w, h);
    let dst = out.data_as_u8_slice_mut();
    let wi = usize::from(w);
    let hi = usize::from(h);

    match kind {
        SceneTransitionKind::WipeLeft => {
            let edge = wf * (1.0 - u);
            let feather = 6.0_f32;
            for y in 0..hi {
                let row = y * wi * 4;
                for x in 0..wi {
                    let m = (((x as f32) - edge) / feather + 0.5).clamp(0.0, 1.0);
                    blend_pixel_rgba8(&mut dst[row + x * 4..row + x * 4 + 4], &a[row + x * 4..row + x * 4 + 4], &b[row + x * 4..row + x * 4 + 4], m);
                }
            }
        }
        SceneTransitionKind::WipeUp => {
            let edge = hf * (1.0 - u);
            let feather = 6.0_f32;
            for y in 0..hi {
                let m = (((y as f32) - edge) / feather + 0.5).clamp(0.0, 1.0);
                let row = y * wi * 4;
                for x in 0..wi {
                    blend_pixel_rgba8(&mut dst[row + x * 4..row + x * 4 + 4], &a[row + x * 4..row + x * 4 + 4], &b[row + x * 4..row + x * 4 + 4], m);
                }
            }
        }
        SceneTransitionKind::ClockWipe => {
            let cx = wf * 0.5;
            let cy = hf * 0.5;
            let target_ang = u * std::f32::consts::TAU;
            let feather = 0.045_f32;
            for y in 0..hi {
                let dy = (y as f32) - cy;
                let row = y * wi * 4;
                for x in 0..wi {
                    let dx = (x as f32) - cx;
                    // Angle starts at 12 o'clock and sweeps clockwise in [0, TAU).
                    let mut ang = dx.atan2(-dy);
                    if ang < 0.0 {
                        ang += std::f32::consts::TAU;
                    }
                    let m = ((target_ang - ang) / feather + 0.5).clamp(0.0, 1.0);
                    blend_pixel_rgba8(&mut dst[row + x * 4..row + x * 4 + 4], &a[row + x * 4..row + x * 4 + 4], &b[row + x * 4..row + x * 4 + 4], m);
                }
            }
        }
        SceneTransitionKind::Iris => {
            let cx = wf * 0.5;
            let cy = hf * 0.5;
            let max_r = (cx * cx + cy * cy).sqrt() + 4.0;
            let cur_r = max_r * u;
            let feather = 6.0_f32;
            for y in 0..hi {
                let dy = (y as f32) - cy;
                let row = y * wi * 4;
                for x in 0..wi {
                    let dx = (x as f32) - cx;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let m = ((cur_r - dist) / feather + 0.5).clamp(0.0, 1.0);
                    blend_pixel_rgba8(&mut dst[row + x * 4..row + x * 4 + 4], &a[row + x * 4..row + x * 4 + 4], &b[row + x * 4..row + x * 4 + 4], m);
                }
            }
        }
        SceneTransitionKind::Flip => {
            // Horizontal perspective squeeze-flip: first half shrinks `prev`, second half expands `next`.
            let (src, scale_x) = if u < 0.5 {
                (a, (1.0 - u * 2.0).max(0.02))
            } else {
                (b, ((u - 0.5) * 2.0).max(0.02))
            };
            let cx = wf * 0.5;
            let shade = 0.72 + 0.28 * scale_x;
            for y in 0..hi {
                let row = y * wi * 4;
                for x in 0..wi {
                    let sx_f = cx + ((x as f32) - cx) / scale_x;
                    if sx_f >= 0.0 && sx_f < wf {
                        let sx = (sx_f as usize).min(wi - 1);
                        let s_idx = row + sx * 4;
                        let d_idx = row + x * 4;
                        dst[d_idx] = (f32::from(src[s_idx]) * shade).round() as u8;
                        dst[d_idx + 1] = (f32::from(src[s_idx + 1]) * shade).round() as u8;
                        dst[d_idx + 2] = (f32::from(src[s_idx + 2]) * shade).round() as u8;
                        dst[d_idx + 3] = src[s_idx + 3];
                    } else {
                        let d_idx = row + x * 4;
                        dst[d_idx] = 10;
                        dst[d_idx + 1] = 10;
                        dst[d_idx + 2] = 11;
                        dst[d_idx + 3] = 255;
                    }
                }
            }
        }
        SceneTransitionKind::BlurDissolve => {
            // Peak blur radius at u = 0.5, linearly crossfading blurred frames.
            let blur_r = (((1.0 - (u * 2.0 - 1.0).abs()) * 7.0).round() as usize).clamp(1, 8);
            let blur_a = separable_box_blur_rgba8(a, wi, hi, blur_r);
            let blur_b = separable_box_blur_rgba8(b, wi, hi, blur_r);
            for idx in (0..dst.len()).step_by(4) {
                blend_pixel_rgba8(&mut dst[idx..idx + 4], &blur_a[idx..idx + 4], &blur_b[idx..idx + 4], u);
            }
        }
        _ => {
            for idx in (0..dst.len()).step_by(4) {
                blend_pixel_rgba8(&mut dst[idx..idx + 4], &a[idx..idx + 4], &b[idx..idx + 4], u);
            }
        }
    }
    out
}

#[inline]
fn blend_pixel_rgba8(dst: &mut [u8], a: &[u8], b: &[u8], m: f32) {
    let inv = 1.0 - m;
    dst[0] = (f32::from(a[0]) * inv + f32::from(b[0]) * m).round() as u8;
    dst[1] = (f32::from(a[1]) * inv + f32::from(b[1]) * m).round() as u8;
    dst[2] = (f32::from(a[2]) * inv + f32::from(b[2]) * m).round() as u8;
    dst[3] = (f32::from(a[3]) * inv + f32::from(b[3]) * m).round() as u8;
}

/// Fast O(W*H) separable horizontal+vertical sliding-window box blur in pure Rust.
fn separable_box_blur_rgba8(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(w.max(h));
    let win = (2 * r + 1) as u32;
    let mut tmp = vec![0u8; src.len()];
    let mut out = vec![0u8; src.len()];

    // Horizontal pass
    for y in 0..h {
        let row = y * w * 4;
        let mut sums = [0u32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sx = k.clamp(0, (w - 1) as isize) as usize;
            let off = row + sx * 4;
            for c in 0..4 {
                sums[c] += u32::from(src[off + c]);
            }
        }
        for x in 0..w {
            let dst_off = row + x * 4;
            for c in 0..4 {
                tmp[dst_off + c] = (sums[c] / win) as u8;
            }
            let out_x = x.saturating_sub(r);
            let in_x = (x + r + 1).min(w - 1);
            let sub_off = row + out_x * 4;
            let add_off = row + in_x * 4;
            for c in 0..4 {
                sums[c] = sums[c] + u32::from(src[add_off + c]) - u32::from(src[sub_off + c]);
            }
        }
    }

    // Vertical pass
    for x in 0..w {
        let mut sums = [0u32; 4];
        for k in -(r as isize)..=(r as isize) {
            let sy = k.clamp(0, (h - 1) as isize) as usize;
            let off = (sy * w + x) * 4;
            for c in 0..4 {
                sums[c] += u32::from(tmp[off + c]);
            }
        }
        for y in 0..h {
            let dst_off = (y * w + x) * 4;
            for c in 0..4 {
                out[dst_off + c] = (sums[c] / win) as u8;
            }
            let out_y = y.saturating_sub(r);
            let in_y = (y + r + 1).min(h - 1);
            let sub_off = (out_y * w + x) * 4;
            let add_off = (in_y * w + x) * 4;
            for c in 0..4 {
                sums[c] = sums[c] + u32::from(tmp[add_off + c]) - u32::from(tmp[sub_off + c]);
            }
        }
    }
    out
}

struct Fnv64(u64);

impl Fnv64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    #[inline]
    fn new() -> Self {
        Self(Self::OFFSET)
    }

    #[inline]
    fn bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    #[inline]
    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }

    #[inline]
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    #[inline]
    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }

    #[inline]
    fn f32(&mut self, v: f32) {
        let canonical = if v == 0.0 { 0.0_f32 } else { v };
        self.u32(canonical.to_bits());
    }

    #[inline]
    fn f64(&mut self, v: f64) {
        let canonical = if v == 0.0 { 0.0_f64 } else { v };
        self.u64(canonical.to_bits());
    }

    #[inline]
    fn rgba(&mut self, c: Rgba8) {
        self.bytes(&[c.r, c.g, c.b, c.a]);
    }

    #[inline]
    fn paint(&mut self, p: &ResolvedPaint) {
        match p {
            ResolvedPaint::Solid(c) => {
                self.u8(1);
                self.rgba(*c);
            }
            ResolvedPaint::LinearGradient {
                x0,
                y0,
                x1,
                y1,
                stops,
            } => {
                self.u8(2);
                self.f32(*x0);
                self.f32(*y0);
                self.f32(*x1);
                self.f32(*y1);
                self.u32(stops.len() as u32);
                for &(off, col) in stops {
                    self.f32(off);
                    self.rgba(col);
                }
            }
            ResolvedPaint::RadialGradient { cx, cy, r, stops } => {
                self.u8(3);
                self.f32(*cx);
                self.f32(*cy);
                self.f32(*r);
                self.u32(stops.len() as u32);
                for &(off, col) in stops {
                    self.f32(off);
                    self.rgba(col);
                }
            }
            ResolvedPaint::ConicGradient {
                cx,
                cy,
                start_angle_deg,
                stops,
            } => {
                self.u8(4);
                self.f32(*cx);
                self.f32(*cy);
                self.f32(*start_angle_deg);
                self.u32(stops.len() as u32);
                for &(off, col) in stops {
                    self.f32(off);
                    self.rgba(col);
                }
            }
            ResolvedPaint::Pattern {
                kind,
                color,
                background,
                spacing,
                stroke_width,
                angle_deg,
            } => {
                self.u8(5);
                self.u8(*kind as u8);
                self.rgba(*color);
                if let Some(bg) = background {
                    self.u8(1);
                    self.rgba(*bg);
                } else {
                    self.u8(0);
                }
                self.f32(*spacing);
                self.f32(*stroke_width);
                self.f32(*angle_deg);
            }
        }
    }
}

fn fold_command_hashes(w: u16, h: u16, hashes: &[u64]) -> u64 {
    let mut hasher = Fnv64::new();
    hasher.u32(u32::from(w));
    hasher.u32(u32::from(h));
    hasher.u32(hashes.len() as u32);
    for &item in hashes {
        hasher.u64(item);
    }
    hasher.0
}

fn hash_draw_cmd(cmd: &DrawCmd) -> u64 {
    let mut h = Fnv64::new();
    match cmd {
        DrawCmd::FillRect {
            x,
            y,
            w,
            h: rh,
            radius,
            paint,
            opacity,
            rotation_deg,
        } => {
            h.u8(1);
            h.f32(*x);
            h.f32(*y);
            h.f32(*w);
            h.f32(*rh);
            h.f32(*radius);
            h.paint(paint);
            h.f32(*opacity);
            h.f32(*rotation_deg);
        }
        DrawCmd::StrokeRect {
            x,
            y,
            w,
            h: rh,
            radius,
            color,
            width,
            dash,
            opacity,
            rotation_deg,
        } => {
            h.u8(2);
            h.f32(*x);
            h.f32(*y);
            h.f32(*w);
            h.f32(*rh);
            h.f32(*radius);
            h.rgba(*color);
            h.f32(*width);
            h.u32(dash.len() as u32);
            for &d in dash {
                h.f32(d);
            }
            h.f32(*opacity);
            h.f32(*rotation_deg);
        }
        DrawCmd::BlurredShadow {
            x,
            y,
            w,
            h: rh,
            radius,
            blur,
            color,
        } => {
            h.u8(3);
            h.f32(*x);
            h.f32(*y);
            h.f32(*w);
            h.f32(*rh);
            h.f32(*radius);
            h.f32(*blur);
            h.rgba(*color);
        }
        DrawCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
            opacity,
        } => {
            h.u8(4);
            h.f32(*cx);
            h.f32(*cy);
            h.f32(*r);
            if let Some(f) = fill {
                h.u8(1);
                h.paint(f);
            } else {
                h.u8(0);
            }
            if let Some((c, sw)) = stroke {
                h.u8(1);
                h.rgba(*c);
                h.f32(*sw);
            } else {
                h.u8(0);
            }
            h.f32(*opacity);
        }
        DrawCmd::Ellipse {
            cx,
            cy,
            rx,
            ry,
            fill,
            stroke,
            opacity,
        } => {
            h.u8(5);
            h.f32(*cx);
            h.f32(*cy);
            h.f32(*rx);
            h.f32(*ry);
            if let Some(f) = fill {
                h.u8(1);
                h.paint(f);
            } else {
                h.u8(0);
            }
            if let Some((c, sw)) = stroke {
                h.u8(1);
                h.rgba(*c);
                h.f32(*sw);
            } else {
                h.u8(0);
            }
            h.f32(*opacity);
        }
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
            dashed,
            opacity,
        } => {
            h.u8(6);
            h.f32(*x1);
            h.f32(*y1);
            h.f32(*x2);
            h.f32(*y2);
            h.rgba(*color);
            h.f32(*width);
            h.u8(u8::from(*dashed));
            h.f32(*opacity);
        }
        DrawCmd::Path {
            path,
            fill,
            stroke,
            opacity,
        } => {
            h.u8(7);
            for el in path.elements() {
                match el {
                    PathEl::MoveTo(p) => {
                        h.u8(1);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::LineTo(p) => {
                        h.u8(2);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::QuadTo(p1, p2) => {
                        h.u8(3);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                    }
                    PathEl::CurveTo(p1, p2, p3) => {
                        h.u8(4);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                        h.f64(p3.x);
                        h.f64(p3.y);
                    }
                    PathEl::ClosePath => h.u8(5),
                }
            }
            if let Some(f) = fill {
                h.u8(1);
                h.paint(f);
            } else {
                h.u8(0);
            }
            if let Some((c, sw, dashed)) = stroke {
                h.u8(1);
                h.rgba(*c);
                h.f32(*sw);
                h.u8(u8::from(*dashed));
            } else {
                h.u8(0);
            }
            h.f32(*opacity);
        }
        DrawCmd::TextLine {
            text,
            x,
            baseline_y,
            size_px,
            style,
            color,
            letter_spacing,
            opacity,
        } => {
            h.u8(8);
            h.bytes(text.as_bytes());
            h.f32(*x);
            h.f32(*baseline_y);
            h.f32(*size_px);
            h.u8(match style {
                StudioFontStyle::Regular => 1,
                StudioFontStyle::Bold => 2,
                StudioFontStyle::Italic => 3,
                StudioFontStyle::Mono => 4,
            });
            h.rgba(*color);
            h.f32(*letter_spacing);
            h.f32(*opacity);
        }
        DrawCmd::RotatedText {
            text,
            x,
            baseline_y,
            size_px,
            style,
            color,
            rotation_deg,
            opacity,
        } => {
            h.u8(10);
            h.bytes(text.as_bytes());
            h.f32(*x);
            h.f32(*baseline_y);
            h.f32(*size_px);
            h.u8(match style {
                StudioFontStyle::Regular => 1,
                StudioFontStyle::Bold => 2,
                StudioFontStyle::Italic => 3,
                StudioFontStyle::Mono => 4,
            });
            h.rgba(*color);
            h.f32(*rotation_deg);
            h.f32(*opacity);
        }
        DrawCmd::RasterImage {
            x,
            y,
            w,
            h: rh,
            radius,
            png_bytes,
            fit,
            opacity,
        } => {
            h.u8(9);
            h.f32(*x);
            h.f32(*y);
            h.f32(*w);
            h.f32(*rh);
            h.f32(*radius);
            h.u32(png_bytes.len() as u32);
            // Content-hash prefix + midpoint + suffix so allocator pointer reuse never causes stale cache hits!
            let b: &[u8] = png_bytes.as_slice();
            if b.len() <= 256 {
                h.bytes(b);
            } else {
                h.bytes(&b[..96]);
                let mid = b.len() / 2;
                h.bytes(&b[mid - 32..mid + 32]);
                h.bytes(&b[b.len() - 96..]);
            }
            h.u8(match fit {
                ImageFit::Contain => 1,
                ImageFit::Cover => 2,
            });
            h.f32(*opacity);
        }
        DrawCmd::PushClip { path } => {
            h.u8(11);
            for el in path.elements() {
                match el {
                    PathEl::MoveTo(p) => {
                        h.u8(1);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::LineTo(p) => {
                        h.u8(2);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::QuadTo(p1, p2) => {
                        h.u8(3);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                    }
                    PathEl::CurveTo(p1, p2, p3) => {
                        h.u8(4);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                        h.f64(p3.x);
                        h.f64(p3.y);
                    }
                    PathEl::ClosePath => h.u8(5),
                }
            }
        }
        DrawCmd::PopClip => {
            h.u8(12);
        }
        DrawCmd::PushTransform { affine } => {
            h.u8(13);
            for &c in affine {
                h.f64(c);
            }
        }
        DrawCmd::PopTransform => {
            h.u8(14);
        }
        DrawCmd::StyledPath {
            path,
            fill,
            fill_rule,
            stroke_paint,
            stroke_width,
            stroke_cap,
            stroke_join,
            dash,
            opacity,
        } => {
            h.u8(15);
            for el in path.elements() {
                match el {
                    PathEl::MoveTo(p) => {
                        h.u8(1);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::LineTo(p) => {
                        h.u8(2);
                        h.f64(p.x);
                        h.f64(p.y);
                    }
                    PathEl::QuadTo(p1, p2) => {
                        h.u8(3);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                    }
                    PathEl::CurveTo(p1, p2, p3) => {
                        h.u8(4);
                        h.f64(p1.x);
                        h.f64(p1.y);
                        h.f64(p2.x);
                        h.f64(p2.y);
                        h.f64(p3.x);
                        h.f64(p3.y);
                    }
                    PathEl::ClosePath => h.u8(5),
                }
            }
            if let Some(f) = fill {
                h.u8(1);
                h.paint(f);
            } else {
                h.u8(0);
            }
            h.u8(*fill_rule as u8);
            if let Some(sp) = stroke_paint {
                h.u8(1);
                h.paint(sp);
            } else {
                h.u8(0);
            }
            h.f32(*stroke_width);
            h.u8(*stroke_cap as u8);
            h.u8(*stroke_join as u8);
            h.u32(dash.len() as u32);
            for &d in dash {
                h.f32(d);
            }
            h.f32(*opacity);
        }
        DrawCmd::PushLayer {
            blend_mode,
            opacity,
            filter,
            mask_path,
            mask_luminance,
        } => {
            h.u8(16);
            h.u8(*blend_mode as u8);
            h.f32(*opacity);
            if let Some(f) = filter {
                match f {
                    VectorFilterSpec::GaussianBlur { std_dev } => {
                        h.u8(1);
                        h.f32(*std_dev);
                    }
                    VectorFilterSpec::DropShadow {
                        dx,
                        dy,
                        std_dev,
                        color,
                    } => {
                        h.u8(2);
                        h.f32(*dx);
                        h.f32(*dy);
                        h.f32(*std_dev);
                        h.bytes(color.as_bytes());
                    }
                    VectorFilterSpec::Offset { dx, dy } => {
                        h.u8(3);
                        h.f32(*dx);
                        h.f32(*dy);
                    }
                }
            } else {
                h.u8(0);
            }
            h.u8(u8::from(*mask_luminance));
            if let Some(p) = mask_path {
                h.u8(1);
                for el in p.elements() {
                    match el {
                        PathEl::MoveTo(pt) => {
                            h.u8(1);
                            h.f64(pt.x);
                            h.f64(pt.y);
                        }
                        PathEl::LineTo(pt) => {
                            h.u8(2);
                            h.f64(pt.x);
                            h.f64(pt.y);
                        }
                        PathEl::QuadTo(p1, p2) => {
                            h.u8(3);
                            h.f64(p1.x);
                            h.f64(p1.y);
                            h.f64(p2.x);
                            h.f64(p2.y);
                        }
                        PathEl::CurveTo(p1, p2, p3) => {
                            h.u8(4);
                            h.f64(p1.x);
                            h.f64(p1.y);
                            h.f64(p2.x);
                            h.f64(p2.y);
                            h.f64(p3.x);
                            h.f64(p3.y);
                        }
                        PathEl::ClosePath => h.u8(5),
                    }
                }
            } else {
                h.u8(0);
            }
        }
        DrawCmd::PopLayer => {
            h.u8(17);
        }
        DrawCmd::AdjustmentLayer {
            ops,
            mask_path,
            blend_mode,
            opacity,
            time_sec,
        } => {
            h.u8(18);
            h.u32(ops.len() as u32);
            h.u8(*blend_mode as u8);
            h.f32(*opacity);
            h.f64(*time_sec);
            if let Some(p) = mask_path {
                h.u8(1);
                for el in p.elements() {
                    match el {
                        PathEl::MoveTo(pt) => {
                            h.u8(1);
                            h.f64(pt.x);
                            h.f64(pt.y);
                        }
                        PathEl::LineTo(pt) => {
                            h.u8(2);
                            h.f64(pt.x);
                            h.f64(pt.y);
                        }
                        PathEl::QuadTo(p1, p2) => {
                            h.u8(3);
                            h.f64(p1.x);
                            h.f64(p1.y);
                            h.f64(p2.x);
                            h.f64(p2.y);
                        }
                        PathEl::CurveTo(p1, p2, p3) => {
                            h.u8(4);
                            h.f64(p1.x);
                            h.f64(p1.y);
                            h.f64(p2.x);
                            h.f64(p2.y);
                            h.f64(p3.x);
                            h.f64(p3.y);
                        }
                        PathEl::ClosePath => h.u8(5),
                    }
                }
            } else {
                h.u8(0);
            }
            if let Ok(json_bytes) = serde_json::to_vec(ops) {
                h.bytes(&json_bytes);
            }
        }
        DrawCmd::BeginTrackMatte { matte_kind } => {
            h.u8(19);
            h.u8(*matte_kind as u8);
        }
        DrawCmd::TrackMatteContent => {
            h.u8(20);
        }
        DrawCmd::EndTrackMatte => {
            h.u8(21);
        }
        DrawCmd::BeginPerspective25D { spec, bounds } => {
            h.u8(22);
            h.f32(spec.rotate_x_deg);
            h.f32(spec.rotate_y_deg);
            h.f32(spec.rotate_z_deg);
            h.f32(spec.fov_deg);
            h.f32(spec.translate_z_px);
            h.f32(spec.lighting_sheen);
            h.f32(bounds.0);
            h.f32(bounds.1);
            h.f32(bounds.2);
            h.f32(bounds.3);
        }
        DrawCmd::EndPerspective25D => {
            h.u8(23);
        }
    }
    h.0
}

fn draw_command_slice(
    ctx: &mut RenderContext,
    resources: &mut Resources,
    fonts: &StudioFontSet,
    commands: &[DrawCmd],
) {
    let mut clip_depth = 0usize;
    let mut transform_stack: Vec<Affine> = Vec::new();
    for cmd in commands {
        let base_tf = transform_stack.last().copied().unwrap_or(Affine::IDENTITY);
        ctx.set_transform(base_tf);
        ctx.set_paint_transform(Affine::IDENTITY);

        match cmd {
            DrawCmd::BlurredShadow {
                x,
                y,
                w,
                h,
                radius,
                blur,
                color,
            } => {
                ctx.set_paint(color.to_vello_color());
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                ctx.fill_blurred_rounded_rect(&rect, *radius, (*blur * 0.5).max(1.0));
            }
            DrawCmd::FillRect {
                x,
                y,
                w,
                h,
                radius,
                paint,
                opacity,
                rotation_deg,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                apply_rotation(ctx, base_tf, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                apply_paint(ctx, paint, *opacity);
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                if *radius <= 0.5 {
                    ctx.fill_rect(&rect);
                } else {
                    let rr = RoundedRect::from_rect(rect, f64::from(*radius));
                    ctx.fill_path(&rr.to_path(0.15));
                }
            }
            DrawCmd::StrokeRect {
                x,
                y,
                w,
                h,
                radius,
                color,
                width,
                dash,
                opacity,
                rotation_deg,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                apply_rotation(ctx, base_tf, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let mut stroke = Stroke::new(f64::from(*width));
                if !dash.is_empty() {
                    let d64: Vec<f64> = dash.iter().map(|&v| f64::from(v)).collect();
                    stroke = stroke.with_dashes(0.0, d64);
                }
                ctx.set_stroke(stroke);
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                if *radius <= 0.5 {
                    ctx.stroke_rect(&rect);
                } else {
                    let rr = RoundedRect::from_rect(rect, f64::from(*radius));
                    ctx.stroke_path(&rr.to_path(0.15));
                }
            }
            DrawCmd::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                let path = Circle::new((f64::from(*cx), f64::from(*cy)), f64::from(*r)).to_path(0.15);
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(&path);
                }
                if let Some((c, sw)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    ctx.set_stroke(Stroke::new(f64::from(*sw)));
                    ctx.stroke_path(&path);
                }
            }
            DrawCmd::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                let path = Ellipse::new(
                    (f64::from(*cx), f64::from(*cy)),
                    (f64::from(*rx), f64::from(*ry)),
                    0.0,
                )
                .to_path(0.15);
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(&path);
                }
                if let Some((c, sw)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    ctx.set_stroke(Stroke::new(f64::from(*sw)));
                    ctx.stroke_path(&path);
                }
            }
            DrawCmd::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                width,
                dashed,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let mut stroke = Stroke::new(f64::from(*width));
                if *dashed {
                    stroke = stroke.with_dashes(0.0, [6.0, 5.0]);
                }
                ctx.set_stroke(stroke);
                let path =
                    Line::new((f64::from(*x1), f64::from(*y1)), (f64::from(*x2), f64::from(*y2)))
                        .to_path(0.15);
                ctx.stroke_path(&path);
            }
            DrawCmd::Path {
                path,
                fill,
                stroke,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(path);
                }
                if let Some((c, sw, dashed)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    let mut st = Stroke::new(f64::from(*sw));
                    if *dashed {
                        st = st.with_dashes(0.0, [6.0, 5.0]);
                    }
                    ctx.set_stroke(st);
                    ctx.stroke_path(path);
                }
            }
            DrawCmd::TextLine {
                text,
                x,
                baseline_y,
                size_px,
                style,
                color,
                letter_spacing,
                opacity,
            } => {
                if *opacity <= 0.001 || text.is_empty() {
                    continue;
                }
                let (glyphs, _) =
                    fonts.shape_line(text, *size_px, *style, *x, *baseline_y, *letter_spacing);
                if glyphs.is_empty() {
                    continue;
                }
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let font_data = fonts.font_data(*style);
                let _ = ctx
                    .glyph_run(resources, font_data)
                    .font_size(*size_px)
                    .fill_glyphs(glyphs.into_iter());
            }
            DrawCmd::RotatedText {
                text,
                x,
                baseline_y,
                size_px,
                style,
                color,
                rotation_deg,
                opacity,
            } => {
                if *opacity <= 0.001 || text.is_empty() {
                    continue;
                }
                let (glyphs, _) = fonts.shape_line(text, *size_px, *style, *x, *baseline_y, 0.0);
                if glyphs.is_empty() {
                    continue;
                }
                apply_rotation(ctx, base_tf, *x, *baseline_y, *rotation_deg);
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let font_data = fonts.font_data(*style);
                let _ = ctx
                    .glyph_run(resources, font_data)
                    .font_size(*size_px)
                    .fill_glyphs(glyphs.into_iter());
            }
            DrawCmd::RasterImage {
                x,
                y,
                w,
                h,
                radius,
                png_bytes,
                fit,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                if let Some(img_pm) = decode_embedded_pixmap(png_bytes) {
                    let iw = f64::from(img_pm.width()).max(1.0);
                    let ih = f64::from(img_pm.height()).max(1.0);
                    let bw = f64::from(*w).max(1.0);
                    let bh = f64::from(*h).max(1.0);
                    let scale = match fit {
                        ImageFit::Contain => (bw / iw).min(bh / ih),
                        ImageFit::Cover => (bw / iw).max(bh / ih),
                    };
                    let dx = f64::from(*x) + (bw - iw * scale) * 0.5;
                    let dy = f64::from(*y) + (bh - ih * scale) * 0.5;

                    let rect = Rect::new(
                        f64::from(*x),
                        f64::from(*y),
                        f64::from(*x + *w),
                        f64::from(*y + *h),
                    );
                    let clip_path = RoundedRect::from_rect(rect, f64::from(*radius)).to_path(0.15);
                    ctx.push_layer(Some(&clip_path), None, Some(*opacity), None, None);
                    ctx.set_paint(Image {
                        image: ImageSource::Pixmap(Arc::new(img_pm)),
                        sampler: ImageSampler {
                            x_extend: Extend::Pad,
                            y_extend: Extend::Pad,
                            ..Default::default()
                        },
                    });
                    ctx.set_paint_transform(Affine::translate((dx, dy)) * Affine::scale(scale));
                    ctx.fill_rect(&rect);
                    ctx.pop_layer();
                }
            }
            DrawCmd::PushClip { path } => {
                ctx.push_layer(Some(path), None, None, None, None);
                clip_depth += 1;
            }
            DrawCmd::PopClip => {
                if clip_depth > 0 {
                    ctx.pop_layer();
                    clip_depth -= 1;
                }
            }
            DrawCmd::PushTransform { affine } => {
                transform_stack.push(base_tf * Affine::new(*affine));
            }
            DrawCmd::PopTransform => {
                let _ = transform_stack.pop();
            }
            DrawCmd::StyledPath {
                path,
                fill,
                fill_rule,
                stroke_paint,
                stroke_width,
                stroke_cap,
                stroke_join,
                dash,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                ctx.set_fill_rule(match fill_rule {
                    VectorFillRule::EvenOdd => PenikoFill::EvenOdd,
                    VectorFillRule::NonZero => PenikoFill::NonZero,
                });
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(path);
                }
                ctx.set_fill_rule(PenikoFill::NonZero);
                if let Some(sp) = stroke_paint {
                    apply_paint(ctx, sp, *opacity);
                    let mut st = Stroke::new(f64::from(*stroke_width))
                        .with_caps(stroke_cap.to_kurbo())
                        .with_join(stroke_join.to_kurbo());
                    if !dash.is_empty() {
                        let d64: Vec<f64> = dash.iter().map(|&v| f64::from(v)).collect();
                        st = st.with_dashes(0.0, d64);
                    }
                    ctx.set_stroke(st);
                    ctx.stroke_path(path);
                }
            }
            DrawCmd::PushLayer {
                blend_mode,
                opacity,
                filter,
                mask_path,
                mask_luminance,
            } => {
                let peniko_bm = Some(to_peniko_blend(*blend_mode));
                let vello_filter = filter.as_ref().map(to_vello_filter);
                let vello_mask = mask_path.as_ref().map(|mp| {
                    rasterize_path_mask(ctx.width(), ctx.height(), mp, base_tf, *mask_luminance)
                });
                ctx.push_layer(None, peniko_bm, Some(*opacity), vello_mask, vello_filter);
                clip_depth += 1;
            }
            DrawCmd::PopLayer => {
                if clip_depth > 0 {
                    ctx.pop_layer();
                    clip_depth -= 1;
                }
            }
            DrawCmd::AdjustmentLayer { .. }
            | DrawCmd::BeginTrackMatte { .. }
            | DrawCmd::TrackMatteContent
            | DrawCmd::EndTrackMatte
            | DrawCmd::BeginPerspective25D { .. }
            | DrawCmd::EndPerspective25D => {}
        }
    }
    while clip_depth > 0 {
        ctx.pop_layer();
        clip_depth -= 1;
    }
}

fn decode_embedded_pixmap(bytes: &[u8]) -> Option<Pixmap> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Pixmap::from_png(Cursor::new(bytes)).ok();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut dec = image_webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
        let (w, h) = dec.dimensions();
        let w16 = u16::try_from(w).ok()?;
        let h16 = u16::try_from(h).ok()?;
        let has_alpha = dec.has_alpha();
        let mut raw = vec![0u8; dec.output_buffer_size()?];
        dec.read_image(&mut raw).ok()?;
        let rgba = if has_alpha {
            raw
        } else {
            let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        };
        return Some(Pixmap::from_parts(
            rgba,
            w16,
            h16,
            vello_cpu::PixelMetadata::new(ImageAlphaType::Alpha, has_alpha),
        ));
    }
    None
}

fn apply_rotation(
    ctx: &mut RenderContext,
    base_tf: Affine,
    cx: f32,
    cy: f32,
    rotation_deg: f32,
) {
    if rotation_deg.abs() > 1e-4 {
        let rad = f64::from(rotation_deg).to_radians();
        let cx = f64::from(cx);
        let cy = f64::from(cy);
        let local =
            Affine::translate((cx, cy)) * Affine::rotate(rad) * Affine::translate((-cx, -cy));
        ctx.set_transform(base_tf * local);
    }
}

fn apply_opacity(c: Rgba8, opacity: f32) -> Rgba8 {
    let a = ((f32::from(c.a) * opacity.clamp(0.0, 1.0)).round()).clamp(0.0, 255.0) as u8;
    c.with_alpha(a)
}

fn apply_paint(ctx: &mut RenderContext, paint: &ResolvedPaint, opacity: f32) {
    match paint {
        ResolvedPaint::Solid(c) => {
            ctx.set_paint(apply_opacity(*c, opacity).to_vello_color());
        }
        ResolvedPaint::LinearGradient {
            x0,
            y0,
            x1,
            y1,
            stops,
        } => {
            let color_stops: Vec<ColorStop> = stops
                .iter()
                .map(|&(off, col)| ColorStop::from((off, apply_opacity(col, opacity).to_vello_color())))
                .collect();
            let grad = Gradient {
                kind: LinearGradientPosition {
                    start: Point::new(f64::from(*x0), f64::from(*y0)),
                    end: Point::new(f64::from(*x1), f64::from(*y1)),
                }
                .into(),
                stops: ColorStops::from(color_stops.as_slice()),
                extend: Extend::Pad,
                ..Default::default()
            };
            ctx.set_paint(grad);
        }
        ResolvedPaint::RadialGradient { cx, cy, r, stops } => {
            let color_stops: Vec<ColorStop> = stops
                .iter()
                .map(|&(off, col)| ColorStop::from((off, apply_opacity(col, opacity).to_vello_color())))
                .collect();
            let center = Point::new(f64::from(*cx), f64::from(*cy));
            let grad = Gradient {
                kind: RadialGradientPosition {
                    start_center: center,
                    start_radius: 0.0,
                    end_center: center,
                    end_radius: r.max(1.0),
                }
                .into(),
                stops: ColorStops::from(color_stops.as_slice()),
                extend: Extend::Pad,
                ..Default::default()
            };
            ctx.set_paint(grad);
        }
        ResolvedPaint::ConicGradient {
            cx,
            cy,
            start_angle_deg,
            stops,
        } => {
            let color_stops: Vec<ColorStop> = stops
                .iter()
                .map(|&(off, col)| ColorStop::from((off, apply_opacity(col, opacity).to_vello_color())))
                .collect();
            let start_rad = start_angle_deg.to_radians();
            let end_rad = start_rad + std::f32::consts::TAU;
            let grad = Gradient {
                kind: SweepGradientPosition::new(
                    Point::new(f64::from(*cx), f64::from(*cy)),
                    start_rad,
                    end_rad,
                )
                .into(),
                stops: ColorStops::from(color_stops.as_slice()),
                extend: Extend::Repeat,
                ..Default::default()
            };
            ctx.set_paint(grad);
        }
        ResolvedPaint::Pattern {
            kind,
            color,
            background,
            spacing,
            stroke_width,
            angle_deg,
        } => {
            let tile = rasterize_pattern_tile(
                *kind,
                apply_opacity(*color, opacity),
                background.map(|b| apply_opacity(b, opacity)),
                *spacing,
                *stroke_width,
            );
            ctx.set_paint(Image {
                image: ImageSource::Pixmap(Arc::new(tile)),
                sampler: ImageSampler {
                    x_extend: Extend::Repeat,
                    y_extend: Extend::Repeat,
                    ..Default::default()
                },
            });
            if angle_deg.abs() > 1e-3 {
                ctx.set_paint_transform(Affine::rotate(f64::from(*angle_deg).to_radians()));
            }
        }
    }
}

fn to_peniko_blend(mode: BlendMode) -> PenikoBlendMode {
    let mix = match mode {
        BlendMode::Normal => Mix::Normal,
        BlendMode::Multiply => Mix::Multiply,
        BlendMode::Screen => Mix::Screen,
        BlendMode::Overlay => Mix::Overlay,
        BlendMode::SoftLight => Mix::SoftLight,
        BlendMode::HardLight => Mix::HardLight,
        BlendMode::ColorDodge => Mix::ColorDodge,
        BlendMode::ColorBurn => Mix::ColorBurn,
        BlendMode::Darken => Mix::Darken,
        BlendMode::Lighten => Mix::Lighten,
        BlendMode::Difference => Mix::Difference,
        BlendMode::Exclusion => Mix::Exclusion,
        BlendMode::Hue => Mix::Hue,
        BlendMode::Saturation => Mix::Saturation,
        BlendMode::Color => Mix::Color,
        BlendMode::Luminosity => Mix::Luminosity,
    };
    PenikoBlendMode::from(mix)
}

fn to_vello_filter(spec: &VectorFilterSpec) -> Filter {
    match spec {
        VectorFilterSpec::GaussianBlur { std_dev } => {
            let s = std_dev.clamp(0.0, 64.0);
            Filter::from_primitive(FilterPrimitive::GaussianBlur {
                std_deviation_x: s,
                std_deviation_y: s,
                edge_mode: EdgeMode::None,
            })
        }
        VectorFilterSpec::DropShadow {
            dx,
            dy,
            std_dev,
            color,
        } => {
            let theme = zenko_zcraft::constants::resolve_theme(None);
            let col = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(0, 0, 0, 140));
            Filter::from_primitive(FilterPrimitive::DropShadow {
                dx: *dx,
                dy: *dy,
                std_deviation: std_dev.clamp(0.0, 48.0),
                color: col.to_vello_color(),
                edge_mode: EdgeMode::None,
            })
        }
        VectorFilterSpec::Offset { dx, dy } => {
            Filter::from_primitive(FilterPrimitive::Offset { dx: *dx, dy: *dy })
        }
    }
}

fn rasterize_path_mask(
    width: u16,
    height: u16,
    path: &vello_cpu::kurbo::BezPath,
    tf: Affine,
    luminance: bool,
) -> Mask {
    let mut mctx = RenderContext::new_with(
        width,
        height,
        RenderSettings {
            level: Level::new(),
            num_threads: 0,
        },
    );
    let mut res = Resources::new();
    mctx.set_transform(tf);
    mctx.set_paint(Rgba8::new(255, 255, 255, 255).to_vello_color());
    mctx.fill_path(path);
    mctx.flush();
    let mut pm = Pixmap::new(width, height);
    mctx.render(&mut pm, &mut res);
    if luminance {
        Mask::new_luminance(&pm)
    } else {
        Mask::new_alpha(&pm)
    }
}

fn rasterize_pattern_tile(
    kind: VectorPatternKind,
    fg: Rgba8,
    bg: Option<Rgba8>,
    spacing: f32,
    stroke_width: f32,
) -> Pixmap {
    let sz = (spacing.round() as u16).clamp(6, 128);
    let sf = f64::from(sz);
    let mut pctx = RenderContext::new_with(
        sz,
        sz,
        RenderSettings {
            level: Level::new(),
            num_threads: 0,
        },
    );
    let mut res = Resources::new();
    if let Some(bg_col) = bg {
        pctx.set_paint(bg_col.to_vello_color());
        pctx.fill_rect(&Rect::new(0.0, 0.0, sf, sf));
    }
    pctx.set_paint(fg.to_vello_color());
    let sw = f64::from(stroke_width.clamp(0.5, 24.0));
    match kind {
        VectorPatternKind::Dots => {
            let c = Circle::new((sf * 0.5, sf * 0.5), (sw * 0.75).clamp(1.0, sf * 0.42));
            pctx.fill_path(&c.to_path(0.15));
        }
        VectorPatternKind::Lines => {
            pctx.set_stroke(Stroke::new(sw));
            pctx.stroke_path(&Line::new((0.0, sf * 0.5), (sf, sf * 0.5)).to_path(0.15));
        }
        VectorPatternKind::Crosshatch => {
            pctx.set_stroke(Stroke::new(sw));
            pctx.stroke_path(&Line::new((0.0, sf * 0.5), (sf, sf * 0.5)).to_path(0.15));
            pctx.stroke_path(&Line::new((sf * 0.5, 0.0), (sf * 0.5, sf)).to_path(0.15));
        }
        VectorPatternKind::Checker => {
            let h = sf * 0.5;
            pctx.fill_rect(&Rect::new(0.0, 0.0, h, h));
            pctx.fill_rect(&Rect::new(h, h, sf, sf));
        }
        VectorPatternKind::DiagonalStripes => {
            pctx.set_stroke(Stroke::new(sw));
            pctx.stroke_path(&Line::new((-sf * 0.5, sf), (sf, -sf * 0.5)).to_path(0.15));
            pctx.stroke_path(&Line::new((0.0, sf), (sf, 0.0)).to_path(0.15));
            pctx.stroke_path(&Line::new((0.0, sf * 1.5), (sf * 1.5, 0.0)).to_path(0.15));
        }
    }
    pctx.flush();
    let mut pm = Pixmap::new(sz, sz);
    pctx.render(&mut pm, &mut res);
    pm
}
