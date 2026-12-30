//! Pure-Rust Photo & Raster Image Processing Pipeline (zero external crates beyond `png` & `image-webp`).
//! Inspired by PhotoCraft & FilmCraft:
//! - 16 Photoshop / W3C Porter-Duff + HSL non-separable blend modes
//! - Per-channel Fritsch-Carlson monotone cubic spline Curves (256-entry LUT)
//! - Levels, Auto-Levels (cumulative histogram percentiles) & 256-bin RGB/Luma Histogram
//! - Björn Ottosson Oklab perceptual color grading (Lift/Gamma/Gain + Vibrance/Temp/Tint/Hue)
//! - Adobe `.cube` 3D LUT parser (zero regex) with exact 6-tetrahedra barycentric interpolation
//!   + 6 curated built-in cinematic/editorial LUT presets
//! - O(W*H) 3-pass separable Box-to-Gaussian blur & detail-preserving Unsharp Mask (Smart Sharpen)
//! - Vignette, seeded Film Grain, 60/30/10 Theme Duotone, anti-aliased SDF Rounded Corners,
//!   Borders, Auto-Trim, Resize (area-average downscale / bilinear upscale), Crop, Rotate, Flip,
//!   and Oklab perceptual Chroma-Key background removal.

use crate::constants::{MAX_CANVAS_DIM, MAX_CANVAS_PIXELS, Rgba8};
use crate::darkroom::{
    ColorWheelsSpec, HslColorMixerSpec, InpaintMode, InpaintRegion, LensCorrectionSpec,
    LinearImageF32, MaskSpec, PhotoScopesReport, ToneRecoverySpec, apply_chroma_key_despill_f32,
    apply_clarity_and_texture, apply_color_wheels_f32, apply_crystal_grain_f32, apply_dehaze,
    apply_denoise_2d, apply_highlight_vignette_f32, apply_hsl_mixer_f32, apply_inpaint_regions,
    apply_lens_correction_f32, apply_smart_sharpen_f32, apply_tone_recovery_f32,
    compute_photo_scopes, decode_jpeg_rgba_pure_rust, evaluate_mask_f32,
    fuse_exposure_bracket_mertens, resize_lanczos3_f32, rotate_arbitrary_f32,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::StudioRng;
use crate::render_raster::encode_rgba8_to_webp;
use crate::scene::ImageFit;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use vello_cpu::Pixmap;
use zenko_zcraft::constants::DocumentTheme;

/// Straight (non-premultiplied) RGBA8 raster image buffer with hard safety bounds.
#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// 256-bin RGB + Rec.709 luminance histogram & perceptual summary stats.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageHistogram {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub p01_luma: u8,
    pub p50_luma: u8,
    pub p99_luma: u8,
    pub transparent_ratio: f32,
}

/// Standard Photoshop / W3C Compositing & Blending modes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    HardLight,
    ColorDodge,
    ColorBurn,
    Darken,
    Lighten,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

pub const BLEND_MODE_NAMES: &[&str] = &[
    "normal",
    "multiply",
    "screen",
    "overlay",
    "soft_light",
    "hard_light",
    "color_dodge",
    "color_burn",
    "darken",
    "lighten",
    "difference",
    "exclusion",
    "hue",
    "saturation",
    "color",
    "luminosity",
];

pub const PHOTO_LUT_PRESETS: &[&str] = &[
    "obsidian_cinema",
    "vermilion_warm",
    "arctic_cool",
    "matte_film",
    "high_contrast_bw",
    "golden_hour",
];

/// Declarative, non-destructive photo edit operation applied sequentially in `edit_image`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PhotoOp {
    Resize {
        width: u32,
        height: u32,
        #[serde(default)]
        fit: Option<ImageFit>,
    },
    Crop {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Trim {
        #[serde(default = "default_trim_tolerance")]
        tolerance: u8,
        #[serde(default)]
        padding: u32,
    },
    Rotate {
        degrees: i32,
    },
    Flip {
        #[serde(default)]
        horizontal: bool,
        #[serde(default)]
        vertical: bool,
    },
    Adjust {
        #[serde(default)]
        exposure: f32,
        #[serde(default)]
        brightness: f32,
        #[serde(default)]
        contrast: f32,
        #[serde(default)]
        saturation: f32,
        #[serde(default)]
        vibrance: f32,
        #[serde(default)]
        temperature: f32,
        #[serde(default)]
        tint: f32,
        #[serde(default = "default_one_f32")]
        gamma: f32,
        #[serde(default)]
        hue_deg: f32,
    },
    Curves {
        #[serde(default)]
        rgb: Option<Vec<[f32; 2]>>,
        #[serde(default)]
        r: Option<Vec<[f32; 2]>>,
        #[serde(default)]
        g: Option<Vec<[f32; 2]>>,
        #[serde(default)]
        b: Option<Vec<[f32; 2]>>,
    },
    Levels {
        #[serde(default)]
        in_black: f32,
        #[serde(default = "default_one_f32")]
        in_white: f32,
        #[serde(default = "default_one_f32")]
        gamma: f32,
        #[serde(default)]
        out_black: f32,
        #[serde(default = "default_one_f32")]
        out_white: f32,
    },
    AutoLevels {
        #[serde(default = "default_clip_percent")]
        clip_percent: f32,
    },
    ColorGrade {
        #[serde(default)]
        lift: [f32; 3],
        #[serde(default)]
        gamma: [f32; 3],
        #[serde(default)]
        gain: [f32; 3],
        #[serde(default)]
        preset: Option<String>,
        #[serde(default = "default_one_f32")]
        strength: f32,
    },
    LutCube {
        cube_text: String,
        #[serde(default = "default_one_f32")]
        strength: f32,
    },
    Blur {
        radius: f32,
    },
    Sharpen {
        #[serde(default = "default_sharpen_amount")]
        amount: f32,
        #[serde(default = "default_sharpen_radius")]
        radius: f32,
        #[serde(default = "default_sharpen_threshold")]
        threshold: f32,
    },
    Vignette {
        #[serde(default = "default_vignette_strength")]
        strength: f32,
        #[serde(default = "default_vignette_softness")]
        softness: f32,
    },
    Grain {
        #[serde(default = "default_grain_amount")]
        amount: f32,
        #[serde(default = "default_grain_seed")]
        seed: u64,
    },
    Duotone {
        #[serde(default = "default_duotone_dark")]
        dark: String,
        #[serde(default = "default_duotone_light")]
        light: String,
        #[serde(default)]
        accent: Option<String>,
        #[serde(default = "default_one_f32")]
        strength: f32,
    },
    RoundedCorners {
        #[serde(default = "default_rounded_radius", alias = "radius")]
        radius_px: f32,
    },
    Border {
        #[serde(default = "default_border_width_px", alias = "width")]
        width_px: u32,
        #[serde(default = "default_border_token")]
        color: String,
        #[serde(default, alias = "radius")]
        radius_px: Option<f32>,
    },
    ChromaKey {
        #[serde(default = "default_chroma_color")]
        color: String,
        #[serde(default = "default_chroma_tolerance")]
        tolerance: f32,
        #[serde(default = "default_chroma_feather")]
        feather: f32,
        #[serde(default)]
        despill: f32,
    },
    /// Scene-referred 32-bit float tone recovery (Highlights/Shadows/Whites/Blacks + 4-split Parametric Curve).
    ToneRecovery {
        #[serde(flatten)]
        spec: ToneRecoverySpec,
    },
    /// 8-band perceptual OkLCh selective Hue/Saturation/Luminance mixer + skin-safe vibrance.
    HslMixer {
        #[serde(flatten)]
        spec: HslColorMixerSpec,
    },
    /// 3-way luminance-qualified Color Grading Wheels (Shadows / Midtones / Highlights / Global).
    ColorWheels {
        #[serde(flatten)]
        spec: ColorWheelsSpec,
    },
    /// Edge-aware He et al. Guided Filter Clarity & Texture + Dark-Channel Prior Dehaze.
    ClarityDehaze {
        #[serde(default)]
        clarity: f32,
        #[serde(default)]
        texture: f32,
        #[serde(default)]
        dehaze: f32,
        #[serde(default = "default_clarity_radius")]
        radius: u32,
    },
    /// Multi-scale edge-preserving Oklab À-trous luminance/chrominance noise reduction.
    Denoise {
        #[serde(default = "default_denoise_luma")]
        luma: f32,
        #[serde(default = "default_denoise_chroma")]
        chroma: f32,
        #[serde(default = "default_denoise_detail")]
        detail: f32,
    },
    /// Content-aware PatchMatch texture fill + SOR Poisson membrane seamless spot healing.
    Inpaint {
        regions: Vec<InpaintRegion>,
        #[serde(default)]
        mode: InpaintMode,
        #[serde(default = "default_inpaint_patch_radius")]
        patch_radius: u32,
        #[serde(default = "default_inpaint_iters")]
        iterations: u32,
        #[serde(default = "default_grain_seed")]
        seed: u64,
    },
    /// Brown–Conrady radial lens distortion, lateral CA defringing, and keystone tilt warp.
    LensCorrect {
        #[serde(flatten)]
        spec: LensCorrectionSpec,
    },
    /// Arbitrary-angle bicubic horizon straighten with optional inscribed auto-crop.
    Straighten {
        angle_deg: f32,
        #[serde(default = "default_true_photo")]
        auto_crop: bool,
    },
    /// High-precision separable Lanczos3 resampling in linear 32-bit float light.
    ResizeLanczos {
        width: u32,
        height: u32,
        #[serde(default)]
        fit: Option<ImageFit>,
    },
    /// Halo-damped Smart Sharpen with smooth-surface edge masking.
    SmartSharpen {
        #[serde(default = "default_sharpen_amount")]
        amount: f32,
        #[serde(default = "default_sharpen_radius")]
        radius: f32,
        #[serde(default = "default_smart_detail")]
        detail: f32,
        #[serde(default = "default_smart_masking")]
        masking: f32,
    },
    /// Highlight-priority post-crop vignette with midpoint, roundness, and feather control.
    ProVignette {
        #[serde(default = "default_vignette_strength")]
        strength: f32,
        #[serde(default = "default_vignette_midpoint")]
        midpoint: f32,
        #[serde(default)]
        roundness: f32,
        #[serde(default = "default_vignette_softness")]
        feather: f32,
        #[serde(default = "default_true_photo")]
        highlight_priority: bool,
    },
    /// Resolution-independent multi-scale organic silver-halide film grain.
    CrystalGrain {
        #[serde(default = "default_grain_amount")]
        amount: f32,
        #[serde(default = "default_one_f32")]
        size: f32,
        #[serde(default = "default_vignette_midpoint")]
        roughness: f32,
        #[serde(default = "default_grain_seed")]
        seed: u64,
    },
    /// Applies nested `ops` selectively through a composable Linear/Radial/Luminance/Color/Polygon mask.
    MaskedAdjust {
        mask: MaskSpec,
        ops: Vec<PhotoOp>,
    },
    /// Applies a 32-bit linear-light Cinema VFX operation (`glow_halation`, `chromatic_aberration`,
    /// `digital_glitch`, `turbulent_displace`, `directional_blur`, `radial_zoom_blur`, `ultra_key`,
    /// `logo_cutout`, `auto_color_match`, etc.).
    CinemaFx {
        fx: Box<crate::compositor::CinemaFxOp>,
        #[serde(default)]
        time_sec: f64,
    },
    /// Mertens multi-exposure HDR fusion merging `self` + additional exposure brackets (populated by tool handler).
    #[serde(skip)]
    HdrFuse {
        brackets: Vec<RgbaImage>,
    },
    /// Composites an embedded straight-RGBA8 layer (populated by the tool handler from a jailed path).
    #[serde(skip)]
    CompositeOverlay {
        overlay: RgbaImage,
        x: i32,
        y: i32,
        opacity: f32,
        blend_mode: BlendMode,
    },
    /// Zero-ML smart cutout (`subject | sky | focus_area | grabcut`) with Color Guided Filter +
    /// Levin Color-Line alpha matting + Voronoi color decontamination + optional backdrop replace.
    SmartCutout {
        #[serde(default)]
        mode: crate::photo_algo::SmartSelectMode,
        #[serde(default)]
        rect: Option<[f32; 4]>,
        #[serde(default = "default_cutout_threshold")]
        threshold: f32,
        #[serde(default = "default_cutout_softness")]
        softness: f32,
        #[serde(default = "default_cutout_focus_range")]
        range: f32,
        #[serde(default)]
        noise: f32,
        #[serde(default = "default_cutout_grabcut_iters")]
        iterations: u32,
        #[serde(default)]
        invert: bool,
        #[serde(default)]
        refine: crate::photo_algo::RefineEdgeParams,
        #[serde(default)]
        replace_background: Option<String>,
    },
    /// Exact GIMP/PhotoCraft Color-to-Alpha unmixing (`P = a*Q + (1-a)*C`).
    ColorToAlpha {
        #[serde(default = "default_c2a_color")]
        color: String,
        #[serde(default)]
        transparency: f32,
        #[serde(default = "default_one_f32")]
        opacity: f32,
    },
    /// Darabi Image Melding Content-Aware Fill with adaptive sampling window, color/rotation/mirror/
    /// scale adaptation, non-local patch voting, and Cascadic Multigrid Poisson harmonization.
    ContentAwareFill {
        regions: Vec<InpaintRegion>,
        #[serde(flatten)]
        options: crate::photo_algo::ContentAwareFillOptions,
    },
    /// Seamless Poisson / Mixed-Gradient Cloning of a source image patch into the canvas.
    #[serde(skip)]
    PoissonClone {
        source: RgbaImage,
        x: i32,
        y: i32,
        mixed_gradients: bool,
        feather_px: u32,
    },
    /// Zero-Copy Incremental DP Seam Carving (Content-Aware Scale) with subject/skin protection.
    SeamCarve {
        width: u32,
        height: u32,
        #[serde(default)]
        protect_subject: bool,
        #[serde(default = "default_true_photo")]
        protect_skin: bool,
    },
    /// Multi-Focus Laplacian Pyramid Focus Stacking (`self` + additional focus slices).
    #[serde(skip)]
    FocusStack {
        images: Vec<RgbaImage>,
        radius: u32,
    },
    /// 11-mode Statistical Smart-Object Image Stack (`self` + additional aligned frames).
    #[serde(skip)]
    ImageStack {
        images: Vec<RgbaImage>,
        mode: crate::photo_algo::ImageStackMode,
    },
    /// Harris + RANSAC + Gain + DP Seam + Multi-Band Pyramid Panorama Stitching (`self` + tiles).
    #[serde(skip)]
    PanoramaStitch {
        images: Vec<RgbaImage>,
        layout: crate::photo_algo::PanoramaLayout,
    },
    /// Automatic flatbed scan photo detection, straightening, and upright cropping.
    AutoScanCrop,
    /// Dense inverse-displacement Liquify brush warps (`ForwardWarp`, `Twirl`, `Pucker`, `Bloat`, etc.).
    Liquify {
        strokes: Vec<crate::photo_algo::LiquifyStroke>,
    },
    /// As-Rigid-As-Possible (ARAP) pin-driven Puppet Warp (`Rigid` / `Normal` / `Distort`).
    PuppetWarp {
        #[serde(flatten)]
        spec: crate::photo_algo::PuppetWarpSpec,
    },
    /// Multi-plane continuous Perspective Warp (piecewise homography with linked corners).
    PerspectiveWarp {
        planes: Vec<crate::photo_algo::PerspectivePlane>,
    },
    /// Retinex 3D Photographic Relighting (shading normal estimation + oriented Lambertian lamp).
    Relight3D {
        #[serde(flatten)]
        spec: crate::photo_algo::Relight3DSpec,
    },
    /// Blur Gallery (`TiltShift`, `IrisBlur`, `SpinBlur`, multi-pin `FieldBlur`) with bokeh boost.
    BlurGallery {
        #[serde(flatten)]
        spec: crate::photo_algo::BlurGallerySpec,
    },
    /// Durand–Dorsey 3D Bilateral-Grid Shadows/Highlights recovery with gamut-safe color restoration.
    ShadowsHighlights {
        #[serde(flatten)]
        spec: crate::photo_algo::ShadowsHighlightsBilateralSpec,
    },
    /// Replayable Protect-Tones Dodge / Burn / Sponge retouching strokes.
    Retouch {
        strokes: Vec<crate::photo_algo::RetouchStroke>,
    },
}

fn default_cutout_threshold() -> f32 {
    50.0
}
fn default_cutout_softness() -> f32 {
    50.0
}
fn default_cutout_focus_range() -> f32 {
    0.55
}
fn default_cutout_grabcut_iters() -> u32 {
    5
}
fn default_c2a_color() -> String {
    "#ffffff".to_string()
}

fn default_true_photo() -> bool {
    true
}
fn default_clarity_radius() -> u32 {
    16
}
fn default_denoise_luma() -> f32 {
    0.35
}
fn default_denoise_chroma() -> f32 {
    0.55
}
fn default_denoise_detail() -> f32 {
    0.5
}
fn default_inpaint_patch_radius() -> u32 {
    2
}
fn default_inpaint_iters() -> u32 {
    28
}
fn default_smart_detail() -> f32 {
    0.4
}
fn default_smart_masking() -> f32 {
    0.25
}
fn default_vignette_midpoint() -> f32 {
    0.5
}

fn default_trim_tolerance() -> u8 {
    10
}
fn default_rounded_radius() -> f32 {
    16.0
}
fn default_border_width_px() -> u32 {
    3
}
fn default_one_f32() -> f32 {
    1.0
}
fn default_clip_percent() -> f32 {
    0.5
}
fn default_sharpen_amount() -> f32 {
    0.8
}
fn default_sharpen_radius() -> f32 {
    1.5
}
fn default_sharpen_threshold() -> f32 {
    0.015
}
fn default_vignette_strength() -> f32 {
    0.45
}
fn default_vignette_softness() -> f32 {
    0.55
}
fn default_grain_amount() -> f32 {
    0.08
}
fn default_grain_seed() -> u64 {
    42
}
fn default_duotone_dark() -> String {
    "bg".into()
}
fn default_duotone_light() -> String {
    "fg".into()
}
fn default_border_token() -> String {
    "border".into()
}
fn default_chroma_color() -> String {
    "#00ff00".into()
}
fn default_chroma_tolerance() -> f32 {
    0.16
}
fn default_chroma_feather() -> f32 {
    0.06
}

/// Receipt returned after running a `PhotoOp` pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoEditReceipt {
    pub width: u32,
    pub height: u32,
    pub ops_applied: usize,
    pub histogram_before: ImageHistogram,
    pub histogram_after: ImageHistogram,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes_after: Option<PhotoScopesReport>,
}

impl RgbaImage {
    pub fn new_solid(width: u32, height: u32, color: Rgba8) -> ZStudioResult<Self> {
        validate_image_dims(width, height)?;
        let count = (width as usize) * (height as usize);
        let mut pixels = Vec::with_capacity(count * 4);
        for _ in 0..count {
            pixels.extend_from_slice(&[color.r, color.g, color.b, color.a]);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn from_raw(width: u32, height: u32, pixels: Vec<u8>) -> ZStudioResult<Self> {
        validate_image_dims(width, height)?;
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| ZStudioError::DimensionLimit {
                message: format!("image dimensions {width}x{height} overflow"),
            })?;
        if pixels.len() != expected {
            return Err(ZStudioError::render(format!(
                "RGBA buffer size {} does not match {}x{} ({expected} bytes)",
                pixels.len(),
                width,
                height
            )));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn from_pixmap(pm: &Pixmap) -> Self {
        let width = u32::from(pm.width());
        let height = u32::from(pm.height());
        let src = pm.data_as_u8_slice();
        let mut pixels = Vec::with_capacity(src.len());
        for px in src.chunks_exact(4) {
            let a = px[3];
            if a == 0 {
                pixels.extend_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                pixels.extend_from_slice(px);
            } else {
                let af = 255.0 / f32::from(a);
                let r = (f32::from(px[0]) * af).round().clamp(0.0, 255.0) as u8;
                let g = (f32::from(px[1]) * af).round().clamp(0.0, 255.0) as u8;
                let b = (f32::from(px[2]) * af).round().clamp(0.0, 255.0) as u8;
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn to_pixmap(&self) -> ZStudioResult<Pixmap> {
        let w = u16::try_from(self.width).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("width {} exceeds u16 limit", self.width),
        })?;
        let h = u16::try_from(self.height).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("height {} exceeds u16 limit", self.height),
        })?;
        let mut pm = Pixmap::new(w, h);
        let dst = pm.data_as_u8_slice_mut();
        for (d, s) in dst.chunks_exact_mut(4).zip(self.pixels.chunks_exact(4)) {
            let a = u16::from(s[3]);
            d[0] = ((u16::from(s[0]) * a + 127) / 255) as u8;
            d[1] = ((u16::from(s[1]) * a + 127) / 255) as u8;
            d[2] = ((u16::from(s[2]) * a + 127) / 255) as u8;
            d[3] = s[3];
        }
        Ok(pm)
    }

    pub fn encode_png(&self) -> ZStudioResult<Vec<u8>> {
        let mut out = Vec::with_capacity((self.pixels.len() / 4).max(1024));
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| ZStudioError::encode(format!("PNG header encode failed: {e}")))?;
            writer
                .write_image_data(&self.pixels)
                .map_err(|e| ZStudioError::encode(format!("PNG pixel encode failed: {e}")))?;
        }
        Ok(out)
    }

    pub fn encode_webp(&self) -> ZStudioResult<Vec<u8>> {
        encode_rgba8_to_webp(self.width, self.height, &self.pixels)
    }

    pub fn compute_histogram(&self) -> ImageHistogram {
        let mut luma_bins = [0u64; 256];
        let mut luma_sum = 0.0_f64;
        let mut transparent_count = 0u64;
        let total = (self.width as u64).saturating_mul(self.height as u64).max(1);

        for px in self.pixels.chunks_exact(4) {
            if px[3] < 16 {
                transparent_count += 1;
            }
            let l = 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
            let bin = (l.round().clamp(0.0, 255.0)) as usize;
            luma_bins[bin] += 1;
            luma_sum += l / 255.0;
        }

        let p01 = histogram_percentile(&luma_bins, total, 0.01);
        let p50 = histogram_percentile(&luma_bins, total, 0.50);
        let p99 = histogram_percentile(&luma_bins, total, 0.99);

        ImageHistogram {
            width: self.width,
            height: self.height,
            mean_luma: ((luma_sum / (total as f64)) * 1000.0).round() as f32 / 1000.0,
            p01_luma: p01,
            p50_luma: p50,
            p99_luma: p99,
            transparent_ratio: (((transparent_count as f64) / (total as f64)) * 1000.0).round()
                as f32
                / 1000.0,
        }
    }
}

fn validate_image_dims(width: u32, height: u32) -> ZStudioResult<()> {
    if width == 0 || height == 0 {
        return Err(ZStudioError::DimensionLimit {
            message: "image dimensions must be >= 1x1".into(),
        });
    }
    if width > MAX_CANVAS_DIM || height > MAX_CANVAS_DIM {
        return Err(ZStudioError::DimensionLimit {
            message: format!(
                "image dimensions {width}x{height} exceed max {MAX_CANVAS_DIM}x{MAX_CANVAS_DIM}"
            ),
        });
    }
    if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
        return Err(ZStudioError::DimensionLimit {
            message: format!("image pixel area {width}x{height} exceeds max {MAX_CANVAS_PIXELS}"),
        });
    }
    Ok(())
}

/// Decodes PNG, JPEG (with EXIF auto-orient), WebP, or GIF (frame 0) directly into straight RGBA8 in 100% pure Rust.
pub fn decode_image_rgba(bytes: &[u8]) -> ZStudioResult<RgbaImage> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return decode_jpeg_rgba_pure_rust(bytes);
    }

    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| ZStudioError::render(format!("PNG decode error: {e}")))?;
        let header_info = reader.info();
        validate_image_dims(header_info.width, header_info.height)?;
        let Some(buf_size) = reader.output_buffer_size() else {
            return Err(ZStudioError::render("PNG output buffer size overflow"));
        };
        let mut buf = vec![0u8; buf_size];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| ZStudioError::render(format!("PNG frame read failed: {e}")))?;
        validate_image_dims(info.width, info.height)?;
        let raw = &buf[..info.buffer_size()];
        let rgba = match info.color_type {
            png::ColorType::Rgba => raw.to_vec(),
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
                for px in raw.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
                for px in raw.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
                for &g in raw {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            png::ColorType::Indexed => {
                return Err(ZStudioError::render("unexpected indexed PNG after EXPAND"));
            }
        };
        return RgbaImage::from_raw(info.width, info.height, rgba);
    }

    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut dec = image_webp::WebPDecoder::new(Cursor::new(bytes))
            .map_err(|e| ZStudioError::render(format!("WebP decode error: {e}")))?;
        let (w, h) = dec.dimensions();
        validate_image_dims(w, h)?;
        let has_alpha = dec.has_alpha();
        let Some(buf_size) = dec.output_buffer_size() else {
            return Err(ZStudioError::render("WebP output buffer size overflow"));
        };
        let mut raw = vec![0u8; buf_size];
        dec.read_image(&mut raw)
            .map_err(|e| ZStudioError::render(format!("WebP pixel decode error: {e}")))?;
        let rgba = match has_alpha {
            true => raw,
            false => {
                let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
                for px in raw.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
        };
        return RgbaImage::from_raw(w, h, rgba);
    }

    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF89a" || &bytes[0..6] == b"GIF87a") {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut dec = opts
            .read_info(Cursor::new(bytes))
            .map_err(|e| ZStudioError::render(format!("GIF decode error: {e}")))?;
        let w = u32::from(dec.width());
        let h = u32::from(dec.height());
        validate_image_dims(w, h)?;
        let frame = dec
            .read_next_frame()
            .map_err(|e| ZStudioError::render(format!("GIF frame read error: {e}")))?
            .ok_or_else(|| ZStudioError::render("GIF contains 0 frames"))?;
        let mut canvas = vec![0u8; (w as usize) * (h as usize) * 4];
        let fw = usize::from(frame.width);
        let fh = usize::from(frame.height);
        let left = usize::from(frame.left);
        let top = usize::from(frame.top);
        for fy in 0..fh {
            let dy = top + fy;
            if dy >= h as usize {
                continue;
            }
            for fx in 0..fw {
                let dx = left + fx;
                if dx >= w as usize {
                    continue;
                }
                let si = (fy * fw + fx) * 4;
                let di = (dy * (w as usize) + dx) * 4;
                if si + 4 <= frame.buffer.len() && di + 4 <= canvas.len() {
                    canvas[di..di + 4].copy_from_slice(&frame.buffer[si..si + 4]);
                }
            }
        }
        return RgbaImage::from_raw(w, h, canvas);
    }

    Err(ZStudioError::render(
        "unsupported raster input format (native pure-Rust decoder supports PNG, JPEG, WebP, and GIF)",
    ))
}

/// Dual-mode working buffer: keeps legacy 8-bit pipelines zero-overhead and bit-exact, while
/// keeping chained 32-bit float darkroom operations in full scene-referred linear light with zero
/// intermediate 8-bit quantization.
enum PipelineBuf {
    U8(RgbaImage),
    LinearF32(LinearImageF32),
}

impl PipelineBuf {
    fn into_u8(self) -> RgbaImage {
        match self {
            Self::U8(img) => img,
            Self::LinearF32(lin) => lin.to_rgba8(),
        }
    }

    fn into_linear(self) -> LinearImageF32 {
        match self {
            Self::U8(img) => LinearImageF32::from_rgba8(&img),
            Self::LinearF32(lin) => lin,
        }
    }
}

fn is_linear_darkroom_op(op: &PhotoOp) -> bool {
    match op {
        PhotoOp::ToneRecovery { .. }
        | PhotoOp::HslMixer { .. }
        | PhotoOp::ColorWheels { .. }
        | PhotoOp::ClarityDehaze { .. }
        | PhotoOp::Denoise { .. }
        | PhotoOp::Inpaint { .. }
        | PhotoOp::LensCorrect { .. }
        | PhotoOp::Straighten { .. }
        | PhotoOp::ResizeLanczos { .. }
        | PhotoOp::SmartSharpen { .. }
        | PhotoOp::ProVignette { .. }
        | PhotoOp::CrystalGrain { .. }
        | PhotoOp::MaskedAdjust { .. }
        | PhotoOp::CinemaFx { .. }
        | PhotoOp::HdrFuse { .. }
        | PhotoOp::SmartCutout { .. }
        | PhotoOp::ColorToAlpha { .. }
        | PhotoOp::ContentAwareFill { .. }
        | PhotoOp::PoissonClone { .. }
        | PhotoOp::SeamCarve { .. }
        | PhotoOp::FocusStack { .. }
        | PhotoOp::ImageStack { .. }
        | PhotoOp::PanoramaStitch { .. }
        | PhotoOp::AutoScanCrop { .. }
        | PhotoOp::Liquify { .. }
        | PhotoOp::PuppetWarp { .. }
        | PhotoOp::PerspectiveWarp { .. }
        | PhotoOp::Relight3D { .. }
        | PhotoOp::BlurGallery { .. }
        | PhotoOp::ShadowsHighlights { .. }
        | PhotoOp::Retouch { .. } => true,
        PhotoOp::ChromaKey { despill, .. } => *despill > 1e-4,
        _ => false,
    }
}

fn apply_ops_to_buf(
    mut buf: PipelineBuf,
    ops: &[PhotoOp],
    theme: &DocumentTheme,
) -> ZStudioResult<PipelineBuf> {
    for op in ops {
        if is_linear_darkroom_op(op) {
            let mut lin = buf.into_linear();
            lin = apply_single_linear_op(lin, op, theme)?;
            buf = PipelineBuf::LinearF32(lin);
        } else {
            let u8_img = buf.into_u8();
            let next = apply_single_photo_op(u8_img, op, theme)?;
            buf = PipelineBuf::U8(next);
        }
    }
    Ok(buf)
}

/// Computes a 256-bin Rec.709 luminance histogram directly from `LinearImageF32` in parallel
/// (zero temporary `RgbaImage` allocation or IGN dithering overhead).
fn compute_histogram_linear(image: &LinearImageF32) -> ImageHistogram {
    let total = (image.width as u64).saturating_mul(image.height as u64).max(1);
    let threads = if image.pixels.len() < 32_768 {
        1
    } else {
        std::thread::available_parallelism()
            .map(|k| k.get())
            .unwrap_or(1)
            .clamp(1, crate::darkroom::MAX_STUDIO_WORKERS)
    };
    let accum = |slice: &[[f32; 4]]| -> ([u64; 256], f64, u64) {
        let mut bins = [0u64; 256];
        let mut luma_sum = 0.0_f64;
        let mut transparent = 0u64;
        for p in slice {
            if p[3] < (16.0 / 255.0) {
                transparent += 1;
            }
            let sr = crate::darkroom::linear_to_srgb(p[0]);
            let sg = crate::darkroom::linear_to_srgb(p[1]);
            let sb = crate::darkroom::linear_to_srgb(p[2]);
            let l = (0.2126 * sr + 0.7152 * sg + 0.0722 * sb).clamp(0.0, 1.0);
            let bin = ((l * 255.0 + 0.5) as usize).min(255);
            bins[bin] += 1;
            luma_sum += f64::from(l);
        }
        (bins, luma_sum, transparent)
    };
    let (luma_bins, luma_sum, transparent_count) = if threads <= 1 {
        accum(&image.pixels)
    } else {
        let chunk = image.pixels.len().div_ceil(threads);
        let parts: Vec<_> = std::thread::scope(|sc| {
            let handles: Vec<_> = image
                .pixels
                .chunks(chunk)
                .map(|sl| sc.spawn(move || accum(sl)))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut bins = [0u64; 256];
        let mut sum = 0.0_f64;
        let mut trans = 0u64;
        for (b, s, t) in parts {
            for i in 0..256 {
                bins[i] += b[i];
            }
            sum += s;
            trans += t;
        }
        (bins, sum, trans)
    };

    ImageHistogram {
        width: image.width,
        height: image.height,
        mean_luma: ((luma_sum / (total as f64)) * 1000.0).round() as f32 / 1000.0,
        p01_luma: histogram_percentile(&luma_bins, total, 0.01),
        p50_luma: histogram_percentile(&luma_bins, total, 0.50),
        p99_luma: histogram_percentile(&luma_bins, total, 0.99),
        transparent_ratio: (((transparent_count as f64) / (total as f64)) * 1000.0).round() as f32
            / 1000.0,
    }
}

/// Applies an ordered list of non-destructive `PhotoOp` operations end-to-end in 32-bit float
/// linear space (zero mid-pipeline 8-bit quantization across every op), returning full-precision
/// `LinearImageF32` suitable for 16-bit PNG, 16/32f TIFF, Radiance `.hdr`, and live scopes.
pub fn apply_photo_pipeline_f32(
    mut image: LinearImageF32,
    ops: &[PhotoOp],
    theme: &DocumentTheme,
) -> ZStudioResult<(LinearImageF32, PhotoEditReceipt)> {
    let histogram_before = compute_histogram_linear(&image);
    for op in ops {
        image = apply_single_linear_op(image, op, theme)?;
    }
    let (scopes_after_val, histogram_after) =
        crate::darkroom::masking_hdr_scopes::compute_photo_scopes_and_histogram(&image);
    let receipt = PhotoEditReceipt {
        width: image.width,
        height: image.height,
        ops_applied: ops.len(),
        histogram_before,
        histogram_after,
        scopes_after: Some(scopes_after_val),
    };
    Ok((image, receipt))
}

/// Applies an ordered list of non-destructive `PhotoOp` operations to an `RgbaImage`.
pub fn apply_photo_pipeline(
    image: RgbaImage,
    ops: &[PhotoOp],
    theme: &DocumentTheme,
) -> ZStudioResult<(RgbaImage, PhotoEditReceipt)> {
    let histogram_before = image.compute_histogram();
    let final_buf = apply_ops_to_buf(PipelineBuf::U8(image), ops, theme)?;
    let (out_u8, scopes_after) = match final_buf {
        PipelineBuf::U8(u8_img) => {
            let scopes = compute_photo_scopes(&LinearImageF32::from_rgba8(&u8_img));
            (u8_img, Some(scopes))
        }
        PipelineBuf::LinearF32(lin) => {
            let scopes = compute_photo_scopes(&lin);
            (lin.to_rgba8(), Some(scopes))
        }
    };
    let histogram_after = out_u8.compute_histogram();
    let receipt = PhotoEditReceipt {
        width: out_u8.width,
        height: out_u8.height,
        ops_applied: ops.len(),
        histogram_before,
        histogram_after,
        scopes_after,
    };
    Ok((out_u8, receipt))
}

fn apply_single_linear_op(
    mut img: LinearImageF32,
    op: &PhotoOp,
    theme: &DocumentTheme,
) -> ZStudioResult<LinearImageF32> {
    match op {
        PhotoOp::ToneRecovery { spec } => {
            apply_tone_recovery_f32(&mut img, spec);
            Ok(img)
        }
        PhotoOp::HslMixer { spec } => {
            apply_hsl_mixer_f32(&mut img, spec);
            Ok(img)
        }
        PhotoOp::ColorWheels { spec } => {
            apply_color_wheels_f32(&mut img, spec);
            Ok(img)
        }
        PhotoOp::ClarityDehaze {
            clarity,
            texture,
            dehaze,
            radius,
        } => {
            apply_clarity_and_texture(&mut img, *clarity, *texture, *radius);
            apply_dehaze(&mut img, *dehaze, *radius);
            Ok(img)
        }
        PhotoOp::Denoise {
            luma,
            chroma,
            detail,
        } => {
            apply_denoise_2d(&mut img, *luma, *chroma, *detail);
            Ok(img)
        }
        PhotoOp::Inpaint {
            regions,
            mode,
            patch_radius,
            iterations,
            seed,
        } => {
            apply_inpaint_regions(&mut img, regions, *mode, *patch_radius, *iterations, *seed);
            Ok(img)
        }
        PhotoOp::LensCorrect { spec } => apply_lens_correction_f32(&img, spec),
        PhotoOp::Straighten {
            angle_deg,
            auto_crop,
        } => rotate_arbitrary_f32(&img, *angle_deg, *auto_crop),
        PhotoOp::ResizeLanczos { width, height, fit } => {
            resize_lanczos3_f32(&img, *width, *height, *fit)
        }
        PhotoOp::SmartSharpen {
            amount,
            radius,
            detail,
            masking,
        } => {
            apply_smart_sharpen_f32(&mut img, *amount, *radius, *detail, *masking);
            Ok(img)
        }
        PhotoOp::ProVignette {
            strength,
            midpoint,
            roundness,
            feather,
            highlight_priority,
        } => {
            apply_highlight_vignette_f32(
                &mut img,
                *strength,
                *midpoint,
                *roundness,
                *feather,
                *highlight_priority,
            );
            Ok(img)
        }
        PhotoOp::CrystalGrain {
            amount,
            size,
            roughness,
            seed,
        } => {
            apply_crystal_grain_f32(&mut img, *amount, *size, *roughness, *seed);
            Ok(img)
        }
        PhotoOp::ChromaKey {
            color,
            tolerance,
            feather,
            despill,
        } => {
            let key = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(0, 255, 0, 255));
            if *despill > 1e-4 {
                apply_chroma_key_despill_f32(&mut img, key, *tolerance, *feather, *despill);
            } else {
                crate::darkroom::apply_chroma_key_linear_f32(&mut img, key, *tolerance, *feather);
            }
            Ok(img)
        }
        PhotoOp::MaskedAdjust { mask, ops } => {
            if ops.is_empty() {
                return Ok(img);
            }
            let mask_weights = evaluate_mask_f32(&img, mask, theme);
            let mut edited = img.clone();
            for sub_op in ops {
                edited = apply_single_linear_op(edited, sub_op, theme)?;
            }
            img.blend_with_mask(&edited, &mask_weights);
            Ok(img)
        }
        PhotoOp::CinemaFx { fx, time_sec } => {
            crate::compositor::apply_cinema_fx_op_linear(img, fx, theme, *time_sec)
        }
        PhotoOp::HdrFuse { brackets } => {
            let mut all = Vec::with_capacity(brackets.len() + 1);
            all.push(img);
            for b in brackets {
                all.push(LinearImageF32::from_rgba8(b));
            }
            fuse_exposure_bracket_mertens(&all)
        }
        PhotoOp::Resize { width, height, fit } => {
            crate::darkroom::resize_linear_f32(&img, *width, *height, *fit)
        }
        PhotoOp::Crop {
            x,
            y,
            width,
            height,
        } => crate::darkroom::crop_linear_f32(&img, *x, *y, *width, *height),
        PhotoOp::Trim { tolerance, padding } => {
            crate::darkroom::trim_linear_f32(&img, *tolerance, *padding)
        }
        PhotoOp::Rotate { degrees } => crate::darkroom::rotate_90s_linear_f32(&img, *degrees),
        PhotoOp::Flip {
            horizontal,
            vertical,
        } => {
            crate::darkroom::flip_linear_f32(&mut img, *horizontal, *vertical);
            Ok(img)
        }
        PhotoOp::Adjust {
            exposure,
            brightness,
            contrast,
            saturation,
            vibrance,
            temperature,
            tint,
            gamma,
            hue_deg,
        } => {
            crate::darkroom::adjust_linear_f32(
                &mut img,
                *exposure,
                *brightness,
                *contrast,
                *saturation,
                *vibrance,
                *temperature,
                *tint,
                *gamma,
                *hue_deg,
            );
            Ok(img)
        }
        PhotoOp::Curves { rgb, r, g, b } => {
            crate::darkroom::apply_curves_linear_f32(
                &mut img,
                rgb.as_deref(),
                r.as_deref(),
                g.as_deref(),
                b.as_deref(),
            );
            Ok(img)
        }
        PhotoOp::Levels {
            in_black,
            in_white,
            gamma,
            out_black,
            out_white,
        } => {
            crate::darkroom::apply_levels_linear_f32(
                &mut img, *in_black, *in_white, *gamma, *out_black, *out_white,
            );
            Ok(img)
        }
        PhotoOp::AutoLevels { clip_percent } => {
            crate::darkroom::apply_auto_levels_linear_f32(&mut img, *clip_percent);
            Ok(img)
        }
        PhotoOp::ColorGrade {
            lift,
            gamma,
            gain,
            preset,
            strength,
        } => {
            crate::darkroom::apply_color_grade_linear_f32(
                &mut img,
                *lift,
                *gamma,
                *gain,
                preset.as_deref(),
                *strength,
            )?;
            Ok(img)
        }
        PhotoOp::LutCube {
            cube_text,
            strength,
        } => {
            let lut = Lut3D::parse_cube(cube_text)?;
            crate::darkroom::apply_lut3d_linear_f32(&mut img, &lut, *strength);
            Ok(img)
        }
        PhotoOp::Blur { radius } => {
            crate::darkroom::gaussian_blur_linear_f32(&mut img, *radius);
            Ok(img)
        }
        PhotoOp::Sharpen {
            amount,
            radius,
            threshold,
        } => {
            crate::darkroom::unsharp_mask_linear_f32(&mut img, *amount, *radius, *threshold);
            Ok(img)
        }
        PhotoOp::Vignette { strength, softness } => {
            crate::darkroom::apply_vignette_linear_f32(&mut img, *strength, *softness);
            Ok(img)
        }
        PhotoOp::Grain { amount, seed } => {
            crate::darkroom::apply_film_grain_linear_f32(&mut img, *amount, *seed);
            Ok(img)
        }
        PhotoOp::Duotone {
            dark,
            light,
            accent,
            strength,
        } => {
            let c_dark = Rgba8::resolve(dark, theme).unwrap_or(Rgba8::from_rgb(theme.page_bg));
            let c_light = Rgba8::resolve(light, theme).unwrap_or(Rgba8::from_rgb(theme.ink_primary));
            let c_accent = accent.as_deref().and_then(|t| Rgba8::resolve(t, theme));
            crate::darkroom::apply_duotone_linear_f32(
                &mut img, c_dark, c_light, c_accent, *strength,
            );
            Ok(img)
        }
        PhotoOp::RoundedCorners { radius_px } => {
            crate::darkroom::apply_rounded_corners_linear_f32(&mut img, *radius_px);
            Ok(img)
        }
        PhotoOp::Border {
            width_px,
            color,
            radius_px,
        } => {
            let col = Rgba8::resolve(color, theme).unwrap_or(Rgba8::from_rgb(theme.border));
            crate::darkroom::add_border_linear_f32(&img, *width_px, col, *radius_px)
        }
        PhotoOp::CompositeOverlay {
            overlay,
            x,
            y,
            opacity,
            blend_mode,
        } => {
            let ov_lin = crate::darkroom::rgba_overlay_to_linear(overlay);
            crate::darkroom::composite_layer_linear_f32(
                &mut img,
                &ov_lin,
                *x,
                *y,
                *opacity,
                *blend_mode,
            );
            Ok(img)
        }
        PhotoOp::SmartCutout {
            mode,
            rect,
            threshold,
            softness,
            range,
            noise,
            iterations,
            invert,
            refine,
            replace_background,
        } => crate::photo_algo::apply_smart_cutout_linear(
            img,
            *mode,
            *rect,
            *threshold,
            *softness,
            *range,
            *noise,
            *iterations,
            *invert,
            *refine,
            replace_background.as_deref(),
            theme,
        ),
        PhotoOp::ColorToAlpha {
            color,
            transparency,
            opacity,
        } => {
            let key = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(255, 255, 255, 255));
            crate::photo_algo::apply_color_to_alpha_f32(&mut img, key, *transparency, *opacity);
            Ok(img)
        }
        PhotoOp::ContentAwareFill { regions, options } => {
            crate::photo_algo::content_aware_fill_melding(&mut img, regions, *options)?;
            Ok(img)
        }
        PhotoOp::PoissonClone {
            source,
            x,
            y,
            mixed_gradients,
            feather_px,
        } => {
            let src_lin = LinearImageF32::from_rgba8(source);
            crate::photo_algo::poisson_seamless_clone(
                &mut img,
                &src_lin,
                *x,
                *y,
                *mixed_gradients,
                *feather_px,
            )?;
            Ok(img)
        }
        PhotoOp::SeamCarve {
            width,
            height,
            protect_subject,
            protect_skin,
        } => crate::photo_algo::seam_carve_linear(
            &img,
            *width,
            *height,
            *protect_subject,
            *protect_skin,
        ),
        PhotoOp::FocusStack { images, radius } => {
            let mut all = Vec::with_capacity(images.len() + 1);
            all.push(img);
            for im in images {
                all.push(LinearImageF32::from_rgba8(im));
            }
            crate::photo_algo::fuse_focus_stack(&all, *radius)
        }
        PhotoOp::ImageStack { images, mode } => {
            let mut all = Vec::with_capacity(images.len() + 1);
            all.push(img);
            for im in images {
                all.push(LinearImageF32::from_rgba8(im));
            }
            crate::photo_algo::fuse_image_stack(&all, *mode)
        }
        PhotoOp::PanoramaStitch { images, layout } => {
            let mut all = Vec::with_capacity(images.len() + 1);
            all.push(img);
            for im in images {
                all.push(LinearImageF32::from_rgba8(im));
            }
            crate::photo_algo::stitch_panorama(&all, *layout)
        }
        PhotoOp::AutoScanCrop => Ok(crate::photo_algo::auto_scan_crop(&img)?.0),
        PhotoOp::Liquify { strokes } => crate::photo_algo::apply_liquify_linear(&img, strokes),
        PhotoOp::PuppetWarp { spec } => crate::photo_algo::apply_puppet_warp_linear(&img, spec),
        PhotoOp::PerspectiveWarp { planes } => {
            crate::photo_algo::apply_perspective_warp_linear(&img, planes)
        }
        PhotoOp::Relight3D { spec } => {
            crate::photo_algo::apply_relight_3d_linear(&mut img, *spec);
            Ok(img)
        }
        PhotoOp::BlurGallery { spec } => crate::photo_algo::apply_blur_gallery_linear(&img, spec),
        PhotoOp::ShadowsHighlights { spec } => {
            crate::photo_algo::apply_shadows_highlights_bilateral(&mut img, *spec);
            Ok(img)
        }
        PhotoOp::Retouch { strokes } => {
            crate::photo_algo::apply_retouch_strokes_linear(&mut img, strokes);
            Ok(img)
        }
    }
}

fn apply_single_photo_op(
    mut img: RgbaImage,
    op: &PhotoOp,
    theme: &DocumentTheme,
) -> ZStudioResult<RgbaImage> {
    match op {
        PhotoOp::Resize { width, height, fit } => resize_image(&img, *width, *height, *fit),
        PhotoOp::Crop {
            x,
            y,
            width,
            height,
        } => crop_image(&img, *x, *y, *width, *height),
        PhotoOp::Trim { tolerance, padding } => trim_image(&img, *tolerance, *padding),
        PhotoOp::Rotate { degrees } => rotate_image_90s(&img, *degrees),
        PhotoOp::Flip {
            horizontal,
            vertical,
        } => {
            flip_image_in_place(&mut img, *horizontal, *vertical);
            Ok(img)
        }
        PhotoOp::Adjust {
            exposure,
            brightness,
            contrast,
            saturation,
            vibrance,
            temperature,
            tint,
            gamma,
            hue_deg,
        } => {
            adjust_image_in_place(
                &mut img,
                *exposure,
                *brightness,
                *contrast,
                *saturation,
                *vibrance,
                *temperature,
                *tint,
                *gamma,
                *hue_deg,
            );
            Ok(img)
        }
        PhotoOp::Curves { rgb, r, g, b } => {
            apply_curves_in_place(
                &mut img,
                rgb.as_deref(),
                r.as_deref(),
                g.as_deref(),
                b.as_deref(),
            );
            Ok(img)
        }
        PhotoOp::Levels {
            in_black,
            in_white,
            gamma,
            out_black,
            out_white,
        } => {
            apply_levels_in_place(&mut img, *in_black, *in_white, *gamma, *out_black, *out_white);
            Ok(img)
        }
        PhotoOp::AutoLevels { clip_percent } => {
            apply_auto_levels_in_place(&mut img, *clip_percent);
            Ok(img)
        }
        PhotoOp::ColorGrade {
            lift,
            gamma,
            gain,
            preset,
            strength,
        } => {
            apply_color_grade_in_place(
                &mut img,
                *lift,
                *gamma,
                *gain,
                preset.as_deref(),
                *strength,
            )?;
            Ok(img)
        }
        PhotoOp::LutCube {
            cube_text,
            strength,
        } => {
            let lut = Lut3D::parse_cube(cube_text)?;
            lut.apply_in_place(&mut img, *strength);
            Ok(img)
        }
        PhotoOp::Blur { radius } => {
            gaussian_blur_in_place(&mut img, *radius);
            Ok(img)
        }
        PhotoOp::Sharpen {
            amount,
            radius,
            threshold,
        } => {
            unsharp_mask_in_place(&mut img, *amount, *radius, *threshold);
            Ok(img)
        }
        PhotoOp::Vignette { strength, softness } => {
            apply_vignette_in_place(&mut img, *strength, *softness);
            Ok(img)
        }
        PhotoOp::Grain { amount, seed } => {
            apply_film_grain_in_place(&mut img, *amount, *seed);
            Ok(img)
        }
        PhotoOp::Duotone {
            dark,
            light,
            accent,
            strength,
        } => {
            let c_dark = Rgba8::resolve(dark, theme).unwrap_or(Rgba8::from_rgb(theme.page_bg));
            let c_light = Rgba8::resolve(light, theme).unwrap_or(Rgba8::from_rgb(theme.ink_primary));
            let c_accent = accent
                .as_deref()
                .and_then(|t| Rgba8::resolve(t, theme));
            apply_duotone_in_place(&mut img, c_dark, c_light, c_accent, *strength);
            Ok(img)
        }
        PhotoOp::RoundedCorners { radius_px } => {
            apply_rounded_corners_in_place(&mut img, *radius_px);
            Ok(img)
        }
        PhotoOp::Border {
            width_px,
            color,
            radius_px,
        } => {
            let col = Rgba8::resolve(color, theme).unwrap_or(Rgba8::from_rgb(theme.border));
            add_border(&img, *width_px, col, *radius_px)
        }
        PhotoOp::ChromaKey {
            color,
            tolerance,
            feather,
            ..
        } => {
            let key = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(0, 255, 0, 255));
            apply_chroma_key_in_place(&mut img, key, *tolerance, *feather);
            Ok(img)
        }
        PhotoOp::CompositeOverlay {
            overlay,
            x,
            y,
            opacity,
            blend_mode,
        } => {
            composite_layer(&mut img, overlay, *x, *y, *opacity, *blend_mode);
            Ok(img)
        }
        linear_op => {
            let lin = apply_single_linear_op(LinearImageF32::from_rgba8(&img), linear_op, theme)?;
            Ok(lin.to_rgba8())
        }
    }
}

// ── 16 Photoshop / W3C Blend Modes ───────────────────────────────────────────

/// Composites `src` onto `dst` at `(offset_x, offset_y)` using Porter-Duff Source-Over with
/// Photoshop/W3C blend mode math in straight RGBA8 space.
pub fn composite_layer(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    offset_x: i32,
    offset_y: i32,
    opacity: f32,
    mode: BlendMode,
) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.0001 {
        return;
    }
    let dw = dst.width as i32;
    let dh = dst.height as i32;
    let sw = src.width as i32;
    let sh = src.height as i32;

    let x0 = offset_x.max(0);
    let y0 = offset_y.max(0);
    let x1 = (offset_x + sw).min(dw);
    let y1 = (offset_y + sh).min(dh);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for dy in y0..y1 {
        let sy = (dy - offset_y) as usize;
        for dx in x0..x1 {
            let sx = (dx - offset_x) as usize;
            let si = (sy * (src.width as usize) + sx) * 4;
            let di = ((dy as usize) * (dst.width as usize) + (dx as usize)) * 4;

            let sa = (f32::from(src.pixels[si + 3]) / 255.0) * op;
            if sa <= 0.0001 {
                continue;
            }
            let sr = f32::from(src.pixels[si]) / 255.0;
            let sg = f32::from(src.pixels[si + 1]) / 255.0;
            let sb = f32::from(src.pixels[si + 2]) / 255.0;

            let da = f32::from(dst.pixels[di + 3]) / 255.0;
            let dr = f32::from(dst.pixels[di]) / 255.0;
            let dg = f32::from(dst.pixels[di + 1]) / 255.0;
            let db = f32::from(dst.pixels[di + 2]) / 255.0;

            let (br, bg, bb) = blend_rgb(mode, (dr, dg, db), (sr, sg, sb));
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 1e-6 {
                dst.pixels[di..di + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            // Standard W3C compositing equation with blend function B(Cb, Cs):
            // Co = ((1 - as) * ab * Cb + (1 - ab) * as * Cs + ab * as * B(Cb, Cs)) / ao
            let inv_sa = 1.0 - sa;
            let inv_da = 1.0 - da;
            let w_b = da * inv_sa;
            let w_s = sa * inv_da;
            let w_m = da * sa;
            let or = (w_b * dr + w_s * sr + w_m * br) / out_a;
            let og = (w_b * dg + w_s * sg + w_m * bg) / out_a;
            let ob = (w_b * db + w_s * sb + w_m * bb) / out_a;

            dst.pixels[di] = (or * 255.0).round().clamp(0.0, 255.0) as u8;
            dst.pixels[di + 1] = (og * 255.0).round().clamp(0.0, 255.0) as u8;
            dst.pixels[di + 2] = (ob * 255.0).round().clamp(0.0, 255.0) as u8;
            dst.pixels[di + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[inline]
pub fn blend_rgb(mode: BlendMode, b: (f32, f32, f32), s: (f32, f32, f32)) -> (f32, f32, f32) {
    match mode {
        BlendMode::Normal => s,
        BlendMode::Multiply => (b.0 * s.0, b.1 * s.1, b.2 * s.2),
        BlendMode::Screen => (
            1.0 - (1.0 - b.0) * (1.0 - s.0),
            1.0 - (1.0 - b.1) * (1.0 - s.1),
            1.0 - (1.0 - b.2) * (1.0 - s.2),
        ),
        BlendMode::Overlay => (
            ch_overlay(b.0, s.0),
            ch_overlay(b.1, s.1),
            ch_overlay(b.2, s.2),
        ),
        BlendMode::SoftLight => (
            ch_soft_light(b.0, s.0),
            ch_soft_light(b.1, s.1),
            ch_soft_light(b.2, s.2),
        ),
        BlendMode::HardLight => (
            ch_overlay(s.0, b.0),
            ch_overlay(s.1, b.1),
            ch_overlay(s.2, b.2),
        ),
        BlendMode::ColorDodge => (
            ch_color_dodge(b.0, s.0),
            ch_color_dodge(b.1, s.1),
            ch_color_dodge(b.2, s.2),
        ),
        BlendMode::ColorBurn => (
            ch_color_burn(b.0, s.0),
            ch_color_burn(b.1, s.1),
            ch_color_burn(b.2, s.2),
        ),
        BlendMode::Darken => (b.0.min(s.0), b.1.min(s.1), b.2.min(s.2)),
        BlendMode::Lighten => (b.0.max(s.0), b.1.max(s.1), b.2.max(s.2)),
        BlendMode::Difference => ((b.0 - s.0).abs(), (b.1 - s.1).abs(), (b.2 - s.2).abs()),
        BlendMode::Exclusion => (
            b.0 + s.0 - 2.0 * b.0 * s.0,
            b.1 + s.1 - 2.0 * b.1 * s.1,
            b.2 + s.2 - 2.0 * b.2 * s.2,
        ),
        BlendMode::Hue => set_lum(set_sat(s, sat_of(b)), lum_of(b)),
        BlendMode::Saturation => set_lum(set_sat(b, sat_of(s)), lum_of(b)),
        BlendMode::Color => set_lum(s, lum_of(b)),
        BlendMode::Luminosity => set_lum(b, lum_of(s)),
    }
}

#[inline]
fn ch_overlay(b: f32, s: f32) -> f32 {
    if b <= 0.5 {
        2.0 * b * s
    } else {
        1.0 - 2.0 * (1.0 - b) * (1.0 - s)
    }
}

#[inline]
fn ch_soft_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 {
        b - (1.0 - 2.0 * s) * b * (1.0 - b)
    } else {
        let d = if b <= 0.25 {
            ((16.0 * b - 12.0) * b + 4.0) * b
        } else {
            b.sqrt()
        };
        b + (2.0 * s - 1.0) * (d - b)
    }
}

#[inline]
fn ch_color_dodge(b: f32, s: f32) -> f32 {
    if b <= 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}

#[inline]
fn ch_color_burn(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if s <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - b) / s).min(1.0)
    }
}

#[inline]
fn lum_of(c: (f32, f32, f32)) -> f32 {
    0.3 * c.0 + 0.59 * c.1 + 0.11 * c.2
}

#[inline]
fn sat_of(c: (f32, f32, f32)) -> f32 {
    c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2)
}

#[inline]
fn clip_color(c: (f32, f32, f32)) -> (f32, f32, f32) {
    let l = lum_of(c);
    let n = c.0.min(c.1).min(c.2);
    let x = c.0.max(c.1).max(c.2);
    let mut r = c.0;
    let mut g = c.1;
    let mut b = c.2;
    if n < 0.0 {
        let denom = (l - n).max(1e-6);
        r = l + ((r - l) * l) / denom;
        g = l + ((g - l) * l) / denom;
        b = l + ((b - l) * l) / denom;
    }
    if x > 1.0 {
        let denom = (x - l).max(1e-6);
        r = l + ((r - l) * (1.0 - l)) / denom;
        g = l + ((g - l) * (1.0 - l)) / denom;
        b = l + ((b - l) * (1.0 - l)) / denom;
    }
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

#[inline]
fn set_lum(c: (f32, f32, f32), l: f32) -> (f32, f32, f32) {
    let d = l - lum_of(c);
    clip_color((c.0 + d, c.1 + d, c.2 + d))
}

#[inline]
fn set_sat(c: (f32, f32, f32), s: f32) -> (f32, f32, f32) {
    let mut vals = [(0usize, c.0), (1, c.1), (2, c.2)];
    if vals[0].1 > vals[1].1 {
        vals.swap(0, 1);
    }
    if vals[1].1 > vals[2].1 {
        vals.swap(1, 2);
    }
    if vals[0].1 > vals[1].1 {
        vals.swap(0, 1);
    }
    let min_v = vals[0].1;
    let mid_v = vals[1].1;
    let max_v = vals[2].1;
    let mut out = [0.0_f32; 3];
    if max_v > min_v {
        out[vals[1].0] = ((mid_v - min_v) * s) / (max_v - min_v);
        out[vals[2].0] = s;
    }
    (out[0], out[1], out[2])
}

// ── Oklab Perceptual Color Space Math ────────────────────────────────────────

#[inline]
fn srgb_to_linear(u: f32) -> f32 {
    crate::darkroom::srgb_to_linear(u)
}

#[inline]
fn linear_to_srgb(u: f32) -> f32 {
    crate::darkroom::linear_to_srgb(u)
}

#[inline]
pub fn srgb_to_oklab(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);

    let l = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb;
    let m = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb;
    let s = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb;

    let l_ = l.max(0.0).cbrt();
    let m_ = m.max(0.0).cbrt();
    let s_ = s.max(0.0).cbrt();

    (
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    )
}

#[inline]
pub fn oklab_to_srgb(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.2914855480 * b;

    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;

    let lr = 4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3;
    let lg = -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3;
    let lb = -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3;

    (linear_to_srgb(lr), linear_to_srgb(lg), linear_to_srgb(lb))
}

// ── Curves (Fritsch-Carlson Monotone Cubic Spline -> 256 LUT) ────────────────

/// Builds a smooth, overshoot-free 256-entry lookup table from sorted control points `[x, y]` in `0..=1`.
pub fn build_curve_lut(points: &[[f32; 2]]) -> [u8; 256] {
    let mut lut = [0u8; 256];
    let mut pts: Vec<[f32; 2]> = points
        .iter()
        .map(|&[x, y]| [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)])
        .collect();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4);

    if pts.is_empty() {
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = i as u8;
        }
        return lut;
    }
    if pts[0][0] > 0.0 {
        pts.insert(0, [0.0, pts[0][1]]);
    }
    if let Some(&last) = pts.last()
        && last[0] < 1.0
    {
        pts.push([1.0, last[1]]);
    }

    let n = pts.len();
    if n == 1 {
        let v = (pts[0][1] * 255.0).round().clamp(0.0, 255.0) as u8;
        lut.fill(v);
        return lut;
    }

    // Secant slopes + Fritsch-Carlson monotone tangents (prevents spline overshoot)
    let mut d = vec![0.0_f32; n - 1];
    let mut h = vec![0.0_f32; n - 1];
    for i in 0..(n - 1) {
        h[i] = (pts[i + 1][0] - pts[i][0]).max(1e-6);
        d[i] = (pts[i + 1][1] - pts[i][1]) / h[i];
    }
    let mut m = vec![0.0_f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..(n - 1) {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            m[i] = 0.5 * (d[i - 1] + d[i]);
        }
    }
    for i in 0..(n - 1) {
        if d[i].abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let alpha = m[i] / d[i];
            let beta = m[i + 1] / d[i];
            let norm = (alpha * alpha + beta * beta).sqrt();
            if norm > 3.0 {
                let tau = 3.0 / norm;
                m[i] = tau * alpha * d[i];
                m[i + 1] = tau * beta * d[i];
            }
        }
    }

    let mut seg = 0usize;
    for (i, slot) in lut.iter_mut().enumerate() {
        let x = (i as f32) / 255.0;
        while seg + 1 < n - 1 && x > pts[seg + 1][0] {
            seg += 1;
        }
        let t = ((x - pts[seg][0]) / h[seg]).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let y = h00 * pts[seg][1]
            + h10 * h[seg] * m[seg]
            + h01 * pts[seg + 1][1]
            + h11 * h[seg] * m[seg + 1];
        *slot = (y * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    lut
}

fn apply_curves_in_place(
    img: &mut RgbaImage,
    rgb: Option<&[[f32; 2]]>,
    r: Option<&[[f32; 2]]>,
    g: Option<&[[f32; 2]]>,
    b: Option<&[[f32; 2]]>,
) {
    let lut_rgb = rgb.map(build_curve_lut);
    let lut_r = r.map(build_curve_lut);
    let lut_g = g.map(build_curve_lut);
    let lut_b = b.map(build_curve_lut);

    for px in img.pixels.chunks_exact_mut(4) {
        let mut cr = px[0];
        let mut cg = px[1];
        let mut cb = px[2];
        if let Some(ref l) = lut_rgb {
            cr = l[usize::from(cr)];
            cg = l[usize::from(cg)];
            cb = l[usize::from(cb)];
        }
        if let Some(ref l) = lut_r {
            cr = l[usize::from(cr)];
        }
        if let Some(ref l) = lut_g {
            cg = l[usize::from(cg)];
        }
        if let Some(ref l) = lut_b {
            cb = l[usize::from(cb)];
        }
        px[0] = cr;
        px[1] = cg;
        px[2] = cb;
    }
}

// ── Levels & Auto-Levels ─────────────────────────────────────────────────────

fn apply_levels_in_place(
    img: &mut RgbaImage,
    in_black: f32,
    in_white: f32,
    gamma: f32,
    out_black: f32,
    out_white: f32,
) {
    let ib = crate::darkroom::safe_clamp_f32(in_black, 0.0, 0.99);
    let iw = crate::darkroom::safe_clamp_f32(in_white, ib + 0.01, 1.0);
    let inv_gamma = 1.0 / crate::darkroom::safe_clamp_f32(gamma, 0.1, 10.0);
    let ob = crate::darkroom::safe_clamp_f32(out_black, 0.0, 1.0);
    let ow = crate::darkroom::safe_clamp_f32(out_white, 0.0, 1.0);

    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let u = (i as f32) / 255.0;
        let norm = ((u - ib) / (iw - ib)).clamp(0.0, 1.0);
        let curved = norm.powf(inv_gamma);
        let mapped = ob + curved * (ow - ob);
        *slot = (mapped * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    for px in img.pixels.chunks_exact_mut(4) {
        px[0] = lut[usize::from(px[0])];
        px[1] = lut[usize::from(px[1])];
        px[2] = lut[usize::from(px[2])];
    }
}

fn apply_auto_levels_in_place(img: &mut RgbaImage, clip_percent: f32) {
    let frac = (clip_percent.clamp(0.0, 15.0) / 100.0) as f64;
    let mut bins = [[0u64; 256]; 3];
    let mut opaque_total = 0u64;
    for px in img.pixels.chunks_exact(4) {
        if px[3] < 16 {
            continue;
        }
        bins[0][usize::from(px[0])] += 1;
        bins[1][usize::from(px[1])] += 1;
        bins[2][usize::from(px[2])] += 1;
        opaque_total += 1;
    }
    if opaque_total == 0 {
        return;
    }
    let mut luts = [[0u8; 256]; 3];
    for c in 0..3 {
        let lo = f32::from(histogram_percentile(&bins[c], opaque_total, frac)) / 255.0;
        let hi = f32::from(histogram_percentile(&bins[c], opaque_total, 1.0 - frac)) / 255.0;
        let span = (hi - lo).max(0.02);
        for i in 0..256 {
            let u = (i as f32) / 255.0;
            luts[c][i] = (((u - lo) / span).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    for px in img.pixels.chunks_exact_mut(4) {
        px[0] = luts[0][usize::from(px[0])];
        px[1] = luts[1][usize::from(px[1])];
        px[2] = luts[2][usize::from(px[2])];
    }
}

fn histogram_percentile(bins: &[u64; 256], total: u64, frac: f64) -> u8 {
    let target = ((total as f64) * frac.clamp(0.0, 1.0)).floor() as u64;
    let mut acc = 0u64;
    for (idx, &count) in bins.iter().enumerate() {
        acc += count;
        if acc >= target {
            return idx as u8;
        }
    }
    255
}

// ── Fused Oklab + sRGB Color Adjustments ─────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn adjust_image_in_place(
    img: &mut RgbaImage,
    exposure: f32,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    vibrance: f32,
    temperature: f32,
    tint: f32,
    gamma: f32,
    hue_deg: f32,
) {
    let exp_mul = 2.0_f32.powf(exposure.clamp(-4.0, 4.0));
    let bright = brightness.clamp(-1.0, 1.0);
    let cont = 1.0 + contrast.clamp(-0.95, 2.0);
    let sat = (1.0 + saturation.clamp(-1.0, 2.0)).max(0.0);
    let vib = vibrance.clamp(-1.0, 1.5);
    let temp = temperature.clamp(-1.0, 1.0) * 0.045;
    let tint_shift = tint.clamp(-1.0, 1.0) * 0.045;
    let inv_gamma = 1.0 / gamma.clamp(0.2, 5.0);
    let rad = hue_deg.to_radians();
    let cos_h = rad.cos();
    let sin_h = rad.sin();
    let needs_oklab = saturation.abs() > 1e-4
        || vibrance.abs() > 1e-4
        || temperature.abs() > 1e-4
        || tint.abs() > 1e-4
        || hue_deg.abs() > 1e-4;

    for px in img.pixels.chunks_exact_mut(4) {
        let mut r = ((f32::from(px[0]) / 255.0) * exp_mul + bright - 0.5) * cont + 0.5;
        let mut g = ((f32::from(px[1]) / 255.0) * exp_mul + bright - 0.5) * cont + 0.5;
        let mut b = ((f32::from(px[2]) / 255.0) * exp_mul + bright - 0.5) * cont + 0.5;

        r = r.clamp(0.0, 1.0).powf(inv_gamma);
        g = g.clamp(0.0, 1.0).powf(inv_gamma);
        b = b.clamp(0.0, 1.0).powf(inv_gamma);

        if needs_oklab {
            let (l, mut a, mut ob) = srgb_to_oklab(r, g, b);
            // Hue rotation in Oklab (a, b) plane
            if hue_deg.abs() > 1e-4 {
                let na = a * cos_h - ob * sin_h;
                let nb = a * sin_h + ob * cos_h;
                a = na;
                ob = nb;
            }
            // Saturation + perceptual vibrance (boosts muted chroma more than already-vivid pixels)
            let chroma = (a * a + ob * ob).sqrt();
            let vib_mul = 1.0 + vib * (1.0 - (chroma / 0.25).clamp(0.0, 1.0));
            let c_mul = (sat * vib_mul).max(0.0);
            a = a * c_mul + tint_shift;
            ob = ob * c_mul + temp;
            let (nr, ng, nb) = oklab_to_srgb(l, a, ob);
            r = nr;
            g = ng;
            b = nb;
        }

        px[0] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
        px[1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
        px[2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

// ── 3-Way Color Grading & Built-In Presets + `.cube` 3D LUT Tetrahedral ──────

fn apply_color_grade_in_place(
    img: &mut RgbaImage,
    lift: [f32; 3],
    gamma: [f32; 3],
    gain: [f32; 3],
    preset: Option<&str>,
    strength: f32,
) -> ZStudioResult<()> {
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return Ok(());
    }

    let (eff_lift, eff_gamma, eff_gain, sat_mul, contrast_mul) = match preset
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(name) => {
            let desc = crate::darkroom::resolve_color_grade_preset(name).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("unknown color grade preset `{name}`"),
                    format!("Valid presets: {}", PHOTO_LUT_PRESETS.join(", ")),
                )
            })?;
            (
                desc.lift,
                desc.gamma,
                desc.gain,
                desc.sat_mul,
                desc.contrast_mul,
            )
        }
        None => ([0.0; 3], [0.0; 3], [0.0; 3], 1.0, 1.0),
    };

    let l_vec = [
        eff_lift[0] + lift[0],
        eff_lift[1] + lift[1],
        eff_lift[2] + lift[2],
    ];
    let g_vec = [
        (1.0 + eff_gamma[0] + gamma[0]).clamp(0.25, 3.0),
        (1.0 + eff_gamma[1] + gamma[1]).clamp(0.25, 3.0),
        (1.0 + eff_gamma[2] + gamma[2]).clamp(0.25, 3.0),
    ];
    let hi_vec = [
        (1.0 + eff_gain[0] + gain[0]).clamp(0.2, 2.5),
        (1.0 + eff_gain[1] + gain[1]).clamp(0.2, 2.5),
        (1.0 + eff_gain[2] + gain[2]).clamp(0.2, 2.5),
    ];

    for px in img.pixels.chunks_exact_mut(4) {
        let orig = [
            f32::from(px[0]) / 255.0,
            f32::from(px[1]) / 255.0,
            f32::from(px[2]) / 255.0,
        ];
        let mut c = [0.0_f32; 3];
        for i in 0..3 {
            let v = (orig[i] * hi_vec[i] + l_vec[i] * (1.0 - orig[i])).clamp(0.0, 1.0);
            let gv = v.powf(1.0 / g_vec[i]);
            c[i] = ((gv - 0.5) * contrast_mul + 0.5).clamp(0.0, 1.0);
        }
        if (sat_mul - 1.0).abs() > 1e-4 {
            let (ol, oa, ob) = srgb_to_oklab(c[0], c[1], c[2]);
            let (nr, ng, nb) = oklab_to_srgb(ol, oa * sat_mul, ob * sat_mul);
            c = [nr, ng, nb];
        }
        for i in 0..3 {
            let blended = orig[i] * (1.0 - s) + c[i] * s;
            px[i] = (blended * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(())
}

/// Adobe/DaVinci `.cube` 3D Look-Up Table with exact 6-tetrahedra barycentric interpolation.
#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub table: Vec<[f32; 3]>,
}

impl Lut3D {
    /// Zero-regex deterministic parser for `.cube` 3D LUT text.
    pub fn parse_cube(text: &str) -> ZStudioResult<Self> {
        let mut size = 0usize;
        let mut domain_min = [0.0_f32; 3];
        let mut domain_max = [1.0_f32; 3];
        let mut table = Vec::new();

        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with("TITLE") {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(head) = parts.next() else { continue };
            match head {
                "LUT_3D_SIZE" => {
                    size = parts
                        .next()
                        .and_then(|v| v.parse::<usize>().ok())
                        .ok_or_else(|| ZStudioError::render("invalid LUT_3D_SIZE in .cube"))?;
                    if !(2..=65).contains(&size) {
                        return Err(ZStudioError::render(format!(
                            "LUT_3D_SIZE {size} out of supported range 2..=65"
                        )));
                    }
                    table.reserve(size * size * size);
                }
                "DOMAIN_MIN" => {
                    if let (Some(a), Some(b), Some(c)) = (
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                    ) {
                        domain_min = [a, b, c];
                    }
                }
                "DOMAIN_MAX" => {
                    if let (Some(a), Some(b), Some(c)) = (
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                    ) {
                        domain_max = [a, b, c];
                    }
                }
                _ => {
                    if let (Ok(r), Some(g), Some(b)) = (
                        head.parse::<f32>(),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                        parts.next().and_then(|v| v.parse::<f32>().ok()),
                    ) {
                        table.push([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]);
                    }
                }
            }
        }

        let expected = size.saturating_mul(size).saturating_mul(size);
        if size < 2 || table.len() != expected {
            return Err(ZStudioError::render(format!(
                ".cube 3D LUT expected {expected} RGB triplets for size {size}, found {}",
                table.len()
            )));
        }
        Ok(Self {
            size,
            domain_min,
            domain_max,
            table,
        })
    }

    #[inline]
    fn sample_grid(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        // Adobe .cube order: R varies fastest, then G, then B.
        let idx = (b * self.size + g) * self.size + r;
        self.table.get(idx).copied().unwrap_or([0.0; 3])
    }

    /// Exact 6-tetrahedra barycentric simplex lookup (eliminates trilinear diagonal banding).
    #[inline]
    pub fn lookup_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        let max_i = (self.size - 1) as f32;
        let rx = (((rgb[0] - self.domain_min[0]) / (self.domain_max[0] - self.domain_min[0]).max(1e-6))
            .clamp(0.0, 1.0))
            * max_i;
        let gx = (((rgb[1] - self.domain_min[1]) / (self.domain_max[1] - self.domain_min[1]).max(1e-6))
            .clamp(0.0, 1.0))
            * max_i;
        let bx = (((rgb[2] - self.domain_min[2]) / (self.domain_max[2] - self.domain_min[2]).max(1e-6))
            .clamp(0.0, 1.0))
            * max_i;

        let r0 = (rx.floor() as usize).min(self.size - 1);
        let g0 = (gx.floor() as usize).min(self.size - 1);
        let b0 = (bx.floor() as usize).min(self.size - 1);
        let r1 = (r0 + 1).min(self.size - 1);
        let g1 = (g0 + 1).min(self.size - 1);
        let b1 = (b0 + 1).min(self.size - 1);

        let fr = rx - (r0 as f32);
        let fg = gx - (g0 as f32);
        let fb = bx - (b0 as f32);

        let c000 = self.sample_grid(r0, g0, b0);
        let c111 = self.sample_grid(r1, g1, b1);

        // Declarative 6-simplex tetrahedral lookup indexed by 3-bit comparison code:
        // bit 2 = (fr >= fg), bit 1 = (fg >= fb), bit 0 = (fr >= fb).
        // Each entry stores (order_hi, order_mid, order_lo) channel indices in {0=r, 1=g, 2=b}.
        const SIMPLEX_ORDER: [[usize; 3]; 8] = [
            [2, 1, 0], // 0b000: b > g > r
            [2, 1, 0], // 0b001: impossible (fallback)
            [1, 2, 0], // 0b010: g >= b > r
            [1, 0, 2], // 0b011: g > r >= b
            [2, 0, 1], // 0b100: b > r >= g
            [0, 2, 1], // 0b101: r >= b > g
            [0, 1, 2], // 0b110: impossible (fallback)
            [0, 1, 2], // 0b111: r >= g >= b
        ];
        let code = (usize::from(fr >= fg) << 2)
            | (usize::from(fg >= fb) << 1)
            | usize::from(fr >= fb);
        let [hi, mid, lo] = SIMPLEX_ORDER[code];
        let f = [fr, fg, fb];
        let mut p_a = [r0, g0, b0];
        let hi_max = [r1, g1, b1];
        p_a[hi] = hi_max[hi];
        let mut p_b = p_a;
        p_b[mid] = hi_max[mid];

        let c_a = self.sample_grid(p_a[0], p_a[1], p_a[2]);
        let c_b = self.sample_grid(p_b[0], p_b[1], p_b[2]);
        let w0 = 1.0 - f[hi];
        let wa = f[hi] - f[mid];
        let wb = f[mid] - f[lo];
        let w1 = f[lo];

        [
            (c000[0] * w0 + c_a[0] * wa + c_b[0] * wb + c111[0] * w1).clamp(0.0, 1.0),
            (c000[1] * w0 + c_a[1] * wa + c_b[1] * wb + c111[1] * w1).clamp(0.0, 1.0),
            (c000[2] * w0 + c_a[2] * wa + c_b[2] * wb + c111[2] * w1).clamp(0.0, 1.0),
        ]
    }

    pub fn apply_in_place(&self, img: &mut RgbaImage, strength: f32) {
        let s = strength.clamp(0.0, 1.0);
        if s <= 1e-4 {
            return;
        }
        for px in img.pixels.chunks_exact_mut(4) {
            let orig = [
                f32::from(px[0]) / 255.0,
                f32::from(px[1]) / 255.0,
                f32::from(px[2]) / 255.0,
            ];
            let mapped = self.lookup_tetrahedral(orig);
            for i in 0..3 {
                let v = orig[i] * (1.0 - s) + mapped[i] * s;
                px[i] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

// ── O(W*H) 3-Pass Separable Box-Gaussian Blur & Smart Unsharp Mask ───────────

/// Fast `O(W * H)` Gaussian approximation via 3 separable sliding-window box passes
/// (time complexity is strictly independent of `radius`).
pub fn gaussian_blur_in_place(img: &mut RgbaImage, radius: f32) {
    let r = radius.clamp(0.0, 96.0);
    if r < 0.4 || img.width < 2 || img.height < 2 {
        return;
    }
    let boxes = boxes_for_gauss(r, 3);
    let mut scratch = vec![0u8; img.pixels.len()];
    let w = img.width as usize;
    let h = img.height as usize;

    for b_rad in boxes {
        if b_rad == 0 {
            continue;
        }
        box_blur_h(&img.pixels, &mut scratch, w, h, b_rad);
        box_blur_v(&scratch, &mut img.pixels, w, h, b_rad);
    }
}

fn boxes_for_gauss(sigma: f32, n: usize) -> [usize; 3] {
    let nf = n as f32;
    let w_ideal = ((12.0 * sigma * sigma / nf) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl % 2 == 0 {
        wl = wl.saturating_sub(1);
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal =
        (12.0 * sigma * sigma - nf * (wl as f32) * (wl as f32) - 4.0 * nf * (wl as f32) - 3.0 * nf)
            / (-4.0 * (wl as f32) - 4.0);
    let m = m_ideal.round().clamp(0.0, nf) as usize;
    let mut out = [0usize; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let width = if i < m { wl } else { wu };
        *slot = width / 2;
    }
    out
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let diam = (r * 2 + 1) as u32;
    let half = diam / 2;
    for y in 0..h {
        let row = y * w;
        let first = row * 4;
        let last = (row + w - 1) * 4;
        let mut acc = [
            u32::from(src[first]) * (r as u32 + 1),
            u32::from(src[first + 1]) * (r as u32 + 1),
            u32::from(src[first + 2]) * (r as u32 + 1),
            u32::from(src[first + 3]) * (r as u32 + 1),
        ];
        for x in 1..=r {
            let idx = (row + x.min(w - 1)) * 4;
            for c in 0..4 {
                acc[c] += u32::from(src[idx + c]);
            }
        }
        for x in 0..w {
            let di = (row + x) * 4;
            for c in 0..4 {
                dst[di + c] = ((acc[c] + half) / diam).min(255) as u8;
            }
            let add_x = x + r + 1;
            let add_idx = if add_x < w { (row + add_x) * 4 } else { last };
            let sub_idx = if x >= r { (row + x - r) * 4 } else { first };
            for c in 0..4 {
                acc[c] = acc[c] + u32::from(src[add_idx + c]) - u32::from(src[sub_idx + c]);
            }
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let diam = (r * 2 + 1) as u32;
    let half = diam / 2;
    for x in 0..w {
        let first = x * 4;
        let last = ((h - 1) * w + x) * 4;
        let mut acc = [
            u32::from(src[first]) * (r as u32 + 1),
            u32::from(src[first + 1]) * (r as u32 + 1),
            u32::from(src[first + 2]) * (r as u32 + 1),
            u32::from(src[first + 3]) * (r as u32 + 1),
        ];
        for y in 1..=r {
            let idx = (y.min(h - 1) * w + x) * 4;
            for c in 0..4 {
                acc[c] += u32::from(src[idx + c]);
            }
        }
        for y in 0..h {
            let di = (y * w + x) * 4;
            for c in 0..4 {
                dst[di + c] = ((acc[c] + half) / diam).min(255) as u8;
            }
            let add_y = y + r + 1;
            let add_idx = if add_y < h {
                (add_y * w + x) * 4
            } else {
                last
            };
            let sub_idx = if y >= r {
                ((y - r) * w + x) * 4
            } else {
                first
            };
            for c in 0..4 {
                acc[c] = acc[c] + u32::from(src[add_idx + c]) - u32::from(src[sub_idx + c]);
            }
        }
    }
}

/// Detail-preserving Unsharp Mask / Smart Sharpen (`amount` 0..4, `threshold` suppresses noise).
fn unsharp_mask_in_place(img: &mut RgbaImage, amount: f32, radius: f32, threshold: f32) {
    let amt = amount.clamp(0.0, 4.0);
    if amt <= 1e-4 {
        return;
    }
    let mut blurred = img.clone();
    gaussian_blur_in_place(&mut blurred, radius.clamp(0.5, 16.0));
    let thresh = threshold.clamp(0.0, 0.5) * 255.0;

    for (orig, blur) in img
        .pixels
        .chunks_exact_mut(4)
        .zip(blurred.pixels.chunks_exact(4))
    {
        for c in 0..3 {
            let diff = f32::from(orig[c]) - f32::from(blur[c]);
            if diff.abs() >= thresh {
                let sharpened = f32::from(orig[c]) + diff * amt;
                orig[c] = sharpened.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

// ── Vignette, Film Grain, Duotone, SDF Rounded Corners, Border, Chroma-Key ──

fn apply_vignette_in_place(img: &mut RgbaImage, strength: f32, softness: f32) {
    let st = strength.clamp(0.0, 1.0);
    let soft = softness.clamp(0.05, 1.0);
    let w = img.width as f32;
    let h = img.height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let inv_rx = 1.0 / (cx.max(1.0));
    let inv_ry = 1.0 / (cy.max(1.0));
    let inner = (1.0 - soft).clamp(0.0, 0.95);

    for y in 0..img.height {
        let ny = (y as f32 + 0.5 - cy) * inv_ry;
        for x in 0..img.width {
            let nx = (x as f32 + 0.5 - cx) * inv_rx;
            let d = (nx * nx + ny * ny).sqrt();
            let t = ((d - inner) / (1.42 - inner).max(0.05)).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let factor = 1.0 - st * smooth;
            let idx = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
            for c in 0..3 {
                img.pixels[idx + c] =
                    (f32::from(img.pixels[idx + c]) * factor).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn apply_film_grain_in_place(img: &mut RgbaImage, amount: f32, seed: u64) {
    let amt = amount.clamp(0.0, 0.6) * 255.0;
    if amt <= 0.1 {
        return;
    }
    let mut rng = StudioRng::new(seed ^ 0x4752_4149);
    for px in img.pixels.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        // Triangular-distribution noise (more organic than uniform white noise) weighted to midtones
        let n = (rng.next_f32() + rng.next_f32() - 1.0) * amt;
        let luma = (0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]))
            / 255.0;
        let mid_weight = 1.0 - 0.45 * (2.0 * luma - 1.0).abs();
        let delta = n * mid_weight;
        for c in 0..3 {
            px[c] = (f32::from(px[c]) + delta).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn apply_duotone_in_place(
    img: &mut RgbaImage,
    dark: Rgba8,
    light: Rgba8,
    accent: Option<Rgba8>,
    strength: f32,
) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return;
    }
    for px in img.pixels.chunks_exact_mut(4) {
        let l = (0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
            / 255.0;
        let target = match accent {
            Some(mid) => {
                if l < 0.5 {
                    lerp_rgb(dark, mid, l * 2.0)
                } else {
                    lerp_rgb(mid, light, (l - 0.5) * 2.0)
                }
            }
            None => lerp_rgb(dark, light, l),
        };
        for c in 0..3 {
            let v = f32::from(px[c]) * (1.0 - s) + target[c] * s;
            px[c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[inline]
fn lerp_rgb(a: Rgba8, b: Rgba8, t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        f32::from(a.r) * (1.0 - u) + f32::from(b.r) * u,
        f32::from(a.g) * (1.0 - u) + f32::from(b.g) * u,
        f32::from(a.b) * (1.0 - u) + f32::from(b.b) * u,
    ]
}

fn apply_rounded_corners_in_place(img: &mut RgbaImage, radius_px: f32) {
    let r = radius_px.clamp(0.0, (img.width.min(img.height) as f32) * 0.5);
    if r < 0.5 {
        return;
    }
    let hw = img.width as f32 * 0.5;
    let hh = img.height as f32 * 0.5;
    let bx = hw - r;
    let by = hh - r;

    for y in 0..img.height {
        let py = (y as f32 + 0.5 - hh).abs() - by;
        for x in 0..img.width {
            let px_c = (x as f32 + 0.5 - hw).abs() - bx;
            let qx = px_c.max(0.0);
            let qy = py.max(0.0);
            let sdf = (qx * qx + qy * qy).sqrt() + px_c.max(py).min(0.0) - r;
            if sdf > -0.75 {
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                let idx = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
                img.pixels[idx + 3] = (f32::from(img.pixels[idx + 3]) * cov).round() as u8;
            }
        }
    }
}

fn add_border(
    img: &RgbaImage,
    width_px: u32,
    color: Rgba8,
    radius_px: Option<f32>,
) -> ZStudioResult<RgbaImage> {
    if width_px == 0 {
        return Ok(img.clone());
    }
    let nw = img.width.saturating_add(width_px.saturating_mul(2));
    let nh = img.height.saturating_add(width_px.saturating_mul(2));
    let mut out = RgbaImage::new_solid(nw, nh, color)?;
    composite_layer(
        &mut out,
        img,
        width_px as i32,
        width_px as i32,
        1.0,
        BlendMode::Normal,
    );
    if let Some(rad) = radius_px {
        apply_rounded_corners_in_place(&mut out, rad);
    }
    Ok(out)
}

fn apply_chroma_key_in_place(img: &mut RgbaImage, key: Rgba8, tolerance: f32, feather: f32) {
    let tol = tolerance.clamp(0.01, 0.8);
    let feath = feather.clamp(0.005, 0.5);
    let (kl, ka, kb) = srgb_to_oklab(
        f32::from(key.r) / 255.0,
        f32::from(key.g) / 255.0,
        f32::from(key.b) / 255.0,
    );
    for px in img.pixels.chunks_exact_mut(4) {
        let (pl, pa, pb) = srgb_to_oklab(
            f32::from(px[0]) / 255.0,
            f32::from(px[1]) / 255.0,
            f32::from(px[2]) / 255.0,
        );
        let dist = ((pl - kl).powi(2) + (pa - ka).powi(2) + (pb - kb).powi(2)).sqrt();
        if dist <= tol {
            px[3] = 0;
        } else if dist < tol + feath {
            let t = (dist - tol) / feath;
            let smooth = t * t * (3.0 - 2.0 * t);
            px[3] = (f32::from(px[3]) * smooth).round().clamp(0.0, 255.0) as u8;
        }
    }
}

// ── Geometry: Resize, Crop, Auto-Trim, Rotate, Flip ──────────────────────────

fn resize_image(
    img: &RgbaImage,
    target_w: u32,
    target_h: u32,
    fit: Option<ImageFit>,
) -> ZStudioResult<RgbaImage> {
    validate_image_dims(target_w, target_h)?;
    if img.width == target_w && img.height == target_h {
        return Ok(img.clone());
    }
    if let Some(mode) = fit {
        let sw = f64::from(img.width);
        let sh = f64::from(img.height);
        let tw = f64::from(target_w);
        let th = f64::from(target_h);
        match mode {
            ImageFit::Contain => {
                let scale = (tw / sw).min(th / sh);
                let rw = ((sw * scale).round() as u32).clamp(1, target_w);
                let rh = ((sh * scale).round() as u32).clamp(1, target_h);
                let scaled = resize_rgba_quality(img, rw, rh)?;
                let mut canvas = RgbaImage::new_solid(target_w, target_h, Rgba8::TRANSPARENT)?;
                let ox = ((target_w - rw) / 2) as i32;
                let oy = ((target_h - rh) / 2) as i32;
                composite_layer(&mut canvas, &scaled, ox, oy, 1.0, BlendMode::Normal);
                return Ok(canvas);
            }
            ImageFit::Cover => {
                let scale = (tw / sw).max(th / sh);
                let rw = ((sw * scale).round() as u32).max(target_w);
                let rh = ((sh * scale).round() as u32).max(target_h);
                let scaled = resize_rgba_quality(img, rw, rh)?;
                let cx = (rw - target_w) / 2;
                let cy = (rh - target_h) / 2;
                return crop_image(&scaled, cx, cy, target_w, target_h);
            }
        }
    }
    resize_rgba_quality(img, target_w, target_h)
}

/// Area-averaging box filter when downscaling, smooth bilinear when upscaling.
fn resize_rgba_quality(img: &RgbaImage, dw: u32, dh: u32) -> ZStudioResult<RgbaImage> {
    validate_image_dims(dw, dh)?;
    let sw = img.width as usize;
    let sh = img.height as usize;
    let dw_i = dw as usize;
    let dh_i = dh as usize;
    let mut out = vec![0u8; dw_i * dh_i * 4];
    let sx_ratio = (sw as f64) / (dw_i as f64);
    let sy_ratio = (sh as f64) / (dh_i as f64);

    if sx_ratio > 1.25 || sy_ratio > 1.25 {
        for dy in 0..dh_i {
            let y0 = ((dy as f64) * sy_ratio).floor() as usize;
            let y1 = ((((dy + 1) as f64) * sy_ratio).ceil() as usize).clamp(y0 + 1, sh);
            for dx in 0..dw_i {
                let x0 = ((dx as f64) * sx_ratio).floor() as usize;
                let x1 = ((((dx + 1) as f64) * sx_ratio).ceil() as usize).clamp(x0 + 1, sw);
                let mut sum = [0u64; 4];
                let mut cnt = 0u64;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = (y * sw + x) * 4;
                        for c in 0..4 {
                            sum[c] += u64::from(img.pixels[i + c]);
                        }
                        cnt += 1;
                    }
                }
                let denom = cnt.max(1);
                let di = (dy * dw_i + dx) * 4;
                for c in 0..4 {
                    out[di + c] = ((sum[c] + denom / 2) / denom).min(255) as u8;
                }
            }
        }
    } else {
        for dy in 0..dh_i {
            let sy = ((dy as f64 + 0.5) * sy_ratio - 0.5).clamp(0.0, (sh.saturating_sub(1)) as f64);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(sh - 1);
            let fy = sy - (y0 as f64);
            let iy = 1.0 - fy;
            for dx in 0..dw_i {
                let sx =
                    ((dx as f64 + 0.5) * sx_ratio - 0.5).clamp(0.0, (sw.saturating_sub(1)) as f64);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(sw - 1);
                let fx = sx - (x0 as f64);
                let ix = 1.0 - fx;
                let i00 = (y0 * sw + x0) * 4;
                let i10 = (y0 * sw + x1) * 4;
                let i01 = (y1 * sw + x0) * 4;
                let i11 = (y1 * sw + x1) * 4;
                let di = (dy * dw_i + dx) * 4;
                for c in 0..4 {
                    let top = f64::from(img.pixels[i00 + c]) * ix + f64::from(img.pixels[i10 + c]) * fx;
                    let bot = f64::from(img.pixels[i01 + c]) * ix + f64::from(img.pixels[i11 + c]) * fx;
                    out[di + c] = (top * iy + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    RgbaImage::from_raw(dw, dh, out)
}

fn crop_image(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> ZStudioResult<RgbaImage> {
    if x >= img.width || y >= img.height {
        return Err(ZStudioError::invalid_arg(
            format!("crop origin ({x}, {y}) outside {}x{} image", img.width, img.height),
            "Ensure crop x < width and y < height.",
        ));
    }
    let cw = w.min(img.width - x);
    let ch = h.min(img.height - y);
    validate_image_dims(cw, ch)?;
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
    for row in 0..(ch as usize) {
        let src_start = (((y as usize) + row) * (img.width as usize) + (x as usize)) * 4;
        let dst_start = row * (cw as usize) * 4;
        let row_bytes = (cw as usize) * 4;
        out[dst_start..dst_start + row_bytes]
            .copy_from_slice(&img.pixels[src_start..src_start + row_bytes]);
    }
    RgbaImage::from_raw(cw, ch, out)
}

/// Auto-trims uniform border pixels (matching top-left corner or transparent alpha).
fn trim_image(img: &RgbaImage, tolerance: u8, padding: u32) -> ZStudioResult<RgbaImage> {
    if img.pixels.len() < 4 {
        return Ok(img.clone());
    }
    let bg = [img.pixels[0], img.pixels[1], img.pixels[2], img.pixels[3]];
    let tol = i32::from(tolerance);
    let mut min_x = img.width;
    let mut min_y = img.height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..img.height {
        for x in 0..img.width {
            let i = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
            let px = &img.pixels[i..i + 4];
            let matches_bg = if bg[3] <= tolerance {
                px[3] <= tolerance
            } else {
                (i32::from(px[0]) - i32::from(bg[0])).abs() <= tol
                    && (i32::from(px[1]) - i32::from(bg[1])).abs() <= tol
                    && (i32::from(px[2]) - i32::from(bg[2])).abs() <= tol
                    && (i32::from(px[3]) - i32::from(bg[3])).abs() <= tol
            };
            if !matches_bg {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if min_x > max_x || min_y > max_y {
        return Ok(img.clone());
    }
    let cx = min_x.saturating_sub(padding);
    let cy = min_y.saturating_sub(padding);
    let ex = max_x.saturating_add(1).saturating_add(padding).min(img.width);
    let ey = max_y.saturating_add(1).saturating_add(padding).min(img.height);
    crop_image(img, cx, cy, ex.saturating_sub(cx), ey.saturating_sub(cy))
}

fn rotate_image_90s(img: &RgbaImage, degrees: i32) -> ZStudioResult<RgbaImage> {
    let turns = degrees.rem_euclid(360) / 90;
    let w = img.width as usize;
    let h = img.height as usize;
    match turns {
        0 => Ok(img.clone()),
        1 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let si = (y * w + x) * 4;
                    let dx = h - 1 - y;
                    let dy = x;
                    let di = (dy * h + dx) * 4;
                    out[di..di + 4].copy_from_slice(&img.pixels[si..si + 4]);
                }
            }
            RgbaImage::from_raw(img.height, img.width, out)
        }
        2 => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let si = (y * w + x) * 4;
                    let di = ((h - 1 - y) * w + (w - 1 - x)) * 4;
                    out[di..di + 4].copy_from_slice(&img.pixels[si..si + 4]);
                }
            }
            RgbaImage::from_raw(img.width, img.height, out)
        }
        _ => {
            let mut out = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let si = (y * w + x) * 4;
                    let dx = y;
                    let dy = w - 1 - x;
                    let di = (dy * h + dx) * 4;
                    out[di..di + 4].copy_from_slice(&img.pixels[si..si + 4]);
                }
            }
            RgbaImage::from_raw(img.height, img.width, out)
        }
    }
}

fn flip_image_in_place(img: &mut RgbaImage, horizontal: bool, vertical: bool) {
    let w = img.width as usize;
    let h = img.height as usize;
    if horizontal {
        for y in 0..h {
            for x in 0..(w / 2) {
                let a = (y * w + x) * 4;
                let b = (y * w + (w - 1 - x)) * 4;
                for c in 0..4 {
                    img.pixels.swap(a + c, b + c);
                }
            }
        }
    }
    if vertical {
        let row_bytes = w * 4;
        for y in 0..(h / 2) {
            let (head, tail) = img.pixels.split_at_mut((h - 1 - y) * row_bytes);
            let top = &mut head[y * row_bytes..(y + 1) * row_bytes];
            let bot = &mut tail[..row_bytes];
            top.swap_with_slice(bot);
        }
    }
}

/// Premultiplied RGBA8 Porter-Duff Source-Over compositor used by `StudioRasterSession`'s
/// static-prefix dirty-layer cache (touches only non-transparent pixels in `overlay`).
pub fn composite_premul_source_over(base: &mut Pixmap, overlay: &Pixmap) {
    let dst = base.data_as_u8_slice_mut();
    let src = overlay.data_as_u8_slice();
    if dst.len() != src.len() {
        return;
    }
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let sa = s[3];
        if sa == 0 {
            continue;
        }
        if sa == 255 {
            d.copy_from_slice(s);
            continue;
        }
        let inv_a = 255 - u16::from(sa);
        d[0] = (u16::from(s[0]) + ((u16::from(d[0]) * inv_a + 127) / 255)).min(255) as u8;
        d[1] = (u16::from(s[1]) + ((u16::from(d[1]) * inv_a + 127) / 255)).min(255) as u8;
        d[2] = (u16::from(s[2]) + ((u16::from(d[2]) * inv_a + 127) / 255)).min(255) as u8;
        d[3] = (u16::from(sa) + ((u16::from(d[3]) * inv_a + 127) / 255)).min(255) as u8;
    }
}

/// Extracts straight RGBA8 bytes from a `Pixmap` without cloning the underlying buffer.
pub fn pixmap_to_rgba_image(pm: &Pixmap) -> RgbaImage {
    let w = u32::from(pm.width());
    let h = u32::from(pm.height());
    let src = pm.data_as_u8_slice();
    let mut pixels = Vec::with_capacity(src.len());
    for px in src.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            pixels.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            pixels.extend_from_slice(px);
        } else {
            let inv = 255.0 / f32::from(a);
            pixels.push((f32::from(px[0]) * inv + 0.5).min(255.0) as u8);
            pixels.push((f32::from(px[1]) * inv + 0.5).min(255.0) as u8);
            pixels.push((f32::from(px[2]) * inv + 0.5).min(255.0) as u8);
            pixels.push(a);
        }
    }
    RgbaImage {
        width: w,
        height: h,
        pixels,
    }
}
