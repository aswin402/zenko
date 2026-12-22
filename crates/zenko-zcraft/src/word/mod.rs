//! Pure-Rust ZCraft Word (`.docx`) Surgical Engine (zero external DOCX crates, zero regex).
//!
//! Capabilities:
//! - `inspect`: Lossless OOXML inspection into `ZCraftDoc` IR + tracked-change/comment counts
//! - `create`: Standards-compliant ECMA-376 `.docx` creation with 60/30/10 themes, styles, numbering, headers/footers, and DXA tables
//! - `surgical`: Byte-for-byte untouched-part preservation, cross-run `<w:t>` coalescing, path-addressed edits (`p[N]`, `table[T].r[R].c[C]`), native Word Tracked Changes (`<w:ins>`/`<w:del>`) + `<w:comment>`, lossless template filling, and pure-Rust DOCX -> PDF/Markdown
//! - `validate`: Deterministic OOXML container, XML tag balance, and unresolved-placeholder linter

pub mod create;
pub mod inspect;
pub mod merge;
pub mod review;
pub mod surgical;
pub mod validate;

pub use create::{DocxBuildReceipt, DocxCreateSpec, build_docx_bytes};
pub use inspect::{DocxInspectSummary, inspect_docx_bytes, inspect_docx_with_media};
pub use merge::{
    MAX_MAIL_MERGE_RECORDS, MailMergeOutputMode, MailMergeReceipt, MailMergeRequest,
    csv_to_merge_records, mail_merge_docx_bytes,
};
pub use review::{
    DocxReviewMode, DocxReviewReceipt, DocxReviewRequest, TrackedChangeInfo, WordCommentInfo,
    review_docx_bytes,
};
pub use surgical::{
    DocxEditReceipt, DocxEditRequest, DocxRedlineReceipt, DocxRedlineRequest,
    DocxTemplateReceipt, docx_to_markdown, docx_to_pdf_bytes, edit_docx_bytes,
    fill_docx_template_bytes, redline_docx_bytes,
};
pub use validate::{DocxValidationReport, validate_docx_bytes};
