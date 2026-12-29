//! EffectCraft + FilmCraft inspired Unified Linear-Light VFX Compositor & Advanced Motion Engine
//! (100% pure Rust, zero external crates beyond locked workspace deps).
//!
//! Modular architecture:
//! - `cinema_fx`: 32-bit linear-light `Pixmap` <-> `LinearImageF32` bridge, keyframeable Cinema VFX
//!   (`GlowHalation`, `ChromaticAberration`, `DigitalGlitch`, `TurbulentDisplace`, `DirectionalBlur`,
//!   `RadialZoomBlur`, `UltraKey`, `LogoCutout`, `AutoColorMatch` Oklab Levenberg-Marquardt,
//!   and direct `Darkroom` 32-bit photo op bridge), Adjustment Layers, Track Mattes
//!   (`Alpha`/`AlphaInverted`/`Luma`/`LumaInverted`), 2.5D Perspective Card Homography warps,
//!   linear-light weighted motion blur accumulation, and Echo Trails.
//! - `shape_ops`: EffectCraft procedural vector shape operators (`TrimPaths` with offset wrap &
//!   per-subpath mode, `RoundCorners`, `PuckerBloat`, exact-Jacobian `Twist`, `ZigZag`,
//!   seeded `WigglePaths`, and `PathRepeater`).
//! - `motion_advanced`: 96-sample 5-point Gauss-Legendre arc-length spatial Bézier paths,
//!   Roving keyframe retiming, per-character Text Range & Wiggly Selectors, Responsive Design-Time,
//!   and EffectCraft 8-probe adaptive shutter-angle motion blur estimation.
//! - `lottie_export`: Pure-Rust Lottie / Bodymovin v5.9.6 JSON exporter.

pub mod cinema_fx;
pub mod lottie_export;
pub mod motion_advanced;
pub mod shape_ops;

pub use cinema_fx::{
    CinemaFxOp, ColorMatchStats, EchoOperator, EchoSpec, Perspective25DSpec, TrackMatteKind,
    apply_adjustment_layer_to_pixmap, apply_bt2390_hdr_tonemap_f32, apply_cinema_fx_op_linear,
    apply_cinema_fx_stack_linear, apply_cinema_fx_stack_pixmap, apply_track_matte_pixmaps,
    blend_pixmaps_linear_weighted, bt2390_eetf_nits, composite_echo_stack_linear,
    extract_color_match_stats, linear_f32_to_pixmap, pixmap_to_linear_f32,
    solve_and_apply_color_match, warp_pixmap_perspective_25d,
};
pub use lottie_export::encode_timeline_to_lottie_json;
pub use motion_advanced::{
    ResponsiveTimeSpec, SpatialKeyframe, SpatialMotionPath, SpatialSample, TextAnimatorSpec,
    TextAnimatorUnitResult, TextRangeShape, estimate_adaptive_blur_samples,
    eval_responsive_time_sec, eval_text_animator_unit, retime_roving_keyframes,
    retime_roving_spatial,
};
pub use shape_ops::{ShapeOperator, apply_shape_operators};

/// Centralized safety bounds for the unified compositor & motion engine.
pub const MAX_VFX_STACK_OPS: usize = 16;
pub const MAX_ECHO_COUNT: u8 = 16;
pub const MAX_SHAPE_OPS: usize = 8;
pub const MAX_SHAPE_OP_SEGMENTS: usize = 16_384;
pub const MAX_PERSPECTIVE_TILT_DEG: f32 = 78.0;
pub const MAX_TEXT_SELECTOR_UNITS: usize = 512;
pub const SPATIAL_ARC_SAMPLES: usize = 96;
pub const MAX_ADAPTIVE_BLUR_SAMPLES: u8 = 12;
pub const COLOR_MATCH_SAMPLE_MAX_DIM: u32 = 96;
pub const COLOR_MATCH_MAX_SKIN_HUE_DEG: f32 = 8.0;
