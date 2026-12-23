//! Pure-Rust ZCraft Slides (`.pptx`) Engine (zero extra third-party crates, zero regex).
//!
//! Capabilities:
//! - `model`: PresentationML coordinate algebra (EMU <-> pt), slide layouts, declarative deck IR
//! - `layout_solver`: Exact TrueType glyph-metric bounding-box overflow auto-fitter & AABB shape overlap detector
//! - `create`: Standards-compliant ECMA-376 `.pptx` compiler with 60/30/10 themes, SlideMaster, tables & speaker notes
//! - `inspect`: Lossless OOXML presentation parser preserving slide order, geometry, tables, notes, charts & media telemetry
//! - `surgical`: Byte-for-byte SlideMaster/chart/theme/media-preserving editor, cross-run template filler, and pure-Rust PPTX -> PDF (`krilla`) / PNG (`hayro`) / Markdown
//! - `validate`: Deterministic PresentationML structure, XML tag-balance, unresolved placeholder & bounding-box overflow/overlap QA validator

pub mod create;
pub mod inspect;
pub mod layout_solver;
pub mod model;
pub mod surgical;
pub mod svg_compile;
pub mod validate;

pub use create::{PptxBuildReceipt, build_pptx_bytes, markdown_to_slides};
pub use inspect::{PptxInspectSummary, SlideMetaSummary, inspect_pptx_bytes, parse_pptx_deck};
pub use layout_solver::{
    FittedTextLayout, SlideLayoutAudit, SlideOverflowDiag, SlideOverlapDiag, audit_deck_layout,
    check_shape_overlaps, fit_paragraphs_to_box,
};
pub use model::{
    DeckModel, ParsedShape, ParsedSlide, ParsedSlideChart, ParsedSlideImage, ParsedSlideTable,
    PptxCreateSpec, SlideAnimationKind, SlideAspect, SlideBox, SlideDiagramItem, SlideDiagramKind,
    SlideDiagramSpec, SlideLayoutKind, SlideMetric, SlideSpec, SlideTableSpec, SlideTransitionKind,
    emu_to_pt, pt_to_emu,
};
pub use surgical::{
    PptxEditReceipt, PptxEditRequest, PptxOrganizeReceipt, PptxOrganizeRequest, PptxPdfExportMode,
    PptxTemplateReceipt, edit_pptx_bytes, fill_pptx_template_bytes, organize_pptx_bytes,
    pptx_to_markdown, pptx_to_pdf_bytes, pptx_to_pdf_with_mode,
};
pub use svg_compile::{
    ParsedSvgCanvas, SvgColor, SvgCompileResult, SvgPrimitive, compile_svg_to_drawingml,
    draw_svg_canvas_on_surface, parse_svg_canvas, parse_svg_color,
};
pub use validate::{PptxValidationReport, validate_pptx_bytes};
