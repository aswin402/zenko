//! Pure-Rust PDF engine combining:
//! - `layout`: High-craft multi-page PDF compiler over `krilla` + real glyph metrics
//! - `ops`: Structural PDF operations (inspect, merge, split, watermark, AcroForms) via `lopdf`
//! - `render`: 100% pure-Rust CPU PDF -> PNG visual rasterizer via `hayro` (zero Poppler/LibreOffice)
//! - `validate`: Deterministic structural & PDF/A compliance linter

pub mod inline;
pub mod layout;
pub mod ops;
pub mod render;
pub mod spatial;
pub mod validate;
pub mod workbench;

pub use inline::{InlineSpan, InlineStyle, parse_inline_spans};
pub use layout::{PdfBuildReceipt, PdfCreateSpec, PdfMargins, build_pdf_bytes};
pub use ops::{
    FormFieldInfo, ImagePageInput, PdfCompressReceipt, PdfImagesReceipt, PdfMergeReceipt,
    PdfOrganizeReceipt, PdfRedactReceipt, PdfSanitizeReceipt, PdfSplitReceipt, PdfStampReceipt,
    PdfStampRequest, PdfWatermarkReceipt, compress_pdf_bytes, fill_pdf_forms, images_to_pdf_bytes,
    inspect_pdf_bytes, list_pdf_forms_bytes, merge_pdf_bytes, organize_pdf_bytes, redact_pdf_bytes,
    sanitize_pdf_bytes, split_pdf_bytes, stamp_pdf_bytes, watermark_pdf_bytes,
};
pub use render::{RenderedPagePng, render_pdf_arc_pages_to_png, render_pdf_pages_to_png};
pub use spatial::{
    PdfBBox, PdfRagChunk, PdfSpatialBlock, PdfSpatialOptions, PdfSpatialReport, SpatialBlockKind,
    extract_pdf_spatial,
};
pub use validate::{PdfValidationReport, validate_pdf_bytes};
pub use workbench::{
    PdfAnnotateReceipt, PdfAnnotationInfo, PdfAnnotationKind, PdfAnnotationSpec,
    PdfAuthorFormsReceipt, PdfBookmarkReceipt, PdfBookmarkSpec, PdfFormFieldKind, PdfFormFieldSpec,
    PdfPageLabelRange, PdfPageLabelStyle, PdfPageLabelsReceipt, PdfProtectReceipt,
    PdfProtectRequest, PdfSearchHit, PdfSearchReport, PdfUnlockReceipt, add_pdf_form_fields_bytes,
    annotate_pdf_bytes, list_pdf_annotations_bytes, list_pdf_bookmarks_bytes, protect_pdf_bytes,
    search_pdf_bytes, set_pdf_bookmarks_bytes, set_pdf_page_labels_bytes, unlock_pdf_bytes,
};
