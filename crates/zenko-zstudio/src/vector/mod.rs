//! VectorCraft-inspired Pure-Rust SVG & Vector Illustration Engine (Phase 2).
//!
//! Modular architecture (zero regex, zero external crates beyond workspace `vello_cpu`/`rustybuzz`):
//! - `curves`: Schneider cubic Bézier refitting, curve-preserving booleans, Expand Stroke
//!   (`kurbo::stroke`), Variable-Width Stroke profiles (Width Tool), parametric primitives
//!   (`Star`, `RegularPolygon`, `Arc`, `Spiral`, `Arrow`), Envelope Mesh Warp, Shape Blend,
//!   Vector Halftone, and Coons-Patch Mesh Gradients
//! - `svg_import`: Full-spec zero-regex pure-Rust SVG DOM importer preserving true Béziers,
//!   `<defs>` gradients/clipPaths/masks/filters/`<use>`, `<style>` CSS rules, hierarchical
//!   transforms, 16 `mix-blend-mode`s, and W3C color parsing
//! - `image_trace`: Pure-Rust Bitmap -> Multi-Layer Vector SVG tracer (Oklab K-Means++,
//!   crack-edge contour tracing, corner detection, Schneider cubic refitting)
//! - `text_outline`: OpenType Text-to-Outlines (`rustybuzz::ttf_parser::OutlineBuilder`) +
//!   custom `.ttf`/`.otf` font loading
//! - `svg_optimize`: SVGO-class zero-regex SVG minifier & path compactor

pub mod curves;
pub mod image_trace;
pub mod svg_import;
pub mod svg_optimize;
pub mod text_outline;

pub use curves::{
    EnvelopeWarpSpec, HalftoneShape, MeshCellPatch, MeshGradientSpec, ShapeBlendStep, StrokeCap,
    StrokeJoin, VectorFillRule, VectorFilterSpec, VectorPatternKind, VectorPatternSpec,
    WidthProfileStop, blend_bez_paths_steps, boolean_bez_paths_smooth, build_arc_path,
    build_arrow_path, build_regular_polygon_path, build_spiral_path, build_star_path,
    expand_stroke_to_path, expand_variable_width_stroke, fit_cubic_bezier_chain,
    generate_vector_halftone, refit_bez_path_cubics, tessellate_mesh_gradient,
    warp_bez_path_envelope,
};
pub use image_trace::{
    ImageTraceOptions, ImageTraceResult, TracedVectorLayer, trace_image_to_svg,
};
pub use svg_import::{ImportedSvgMeta, compile_svg_dom_to_commands};
pub use svg_optimize::{
    SvgOptimizeOptions, SvgOptimizeReport, bez_path_to_compact_svg_d, optimize_svg,
};
pub use text_outline::{TextOutlineOptions, text_to_bez_path};

/// Centralized safety bounds for all VectorCraft subsystems (zero scattered magic numbers).
pub const MAX_SVG_DOM_NODES: usize = 16_384;
pub const MAX_SVG_DOM_DEPTH: usize = 64;
pub const MAX_TRACE_COLORS: usize = 32;
pub const MAX_TRACE_PATHS: usize = 2_048;
pub const MAX_HALFTONE_DOTS: usize = 8_192;
pub const MAX_BLEND_STEPS: usize = 64;
pub const MAX_MESH_SUBDIV: usize = 24;
