//! Unified Closed-Loop ZCraft QA Gate across PDF, DOCX, XLSX, and PPTX.
//!
//! Computes a deterministic 0-100 quality score, structural/content/layout-or-formula gate
//! verdicts, optional pure-Rust Page-1 `hayro` PNG render smoke proof, and actionable
//! `next_actions` instructions for autonomous self-correction loops.

use crate::error::{ZCraftError, ZCraftResult};
use crate::pdf::{render_pdf_pages_to_png, validate_pdf_bytes};
use crate::sheets::{validate_xlsx_bytes, xlsx_to_pdf_bytes};
use crate::slides::{pptx_to_pdf_bytes, validate_pptx_bytes};
use crate::word::{docx_to_pdf_bytes, validate_docx_bytes};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftQaReport {
    pub format: String,
    pub passed: bool,
    pub score_0_100: u8,
    pub structural_ok: bool,
    pub content_ok: bool,
    pub layout_or_formula_ok: bool,
    pub unit_count: usize,
    pub unit_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_smoke_png_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_placeholders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_actions: Vec<String>,
}

/// Runs the deterministic closed-loop QA gate across `.pdf`, `.docx`, `.xlsx`, or `.pptx`.
/// When `render_smoke` is `true`, also verifies that Page/Slide 1 rasterizes cleanly via pure-Rust
/// `krilla` + `hayro` into a valid PNG image.
pub fn run_zcraft_qa_gate(
    format_ext: &str,
    bytes: &[u8],
    strict_pdf_a: bool,
    render_smoke: bool,
) -> ZCraftResult<ZCraftQaReport> {
    let ext = format_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => qa_pdf(bytes, strict_pdf_a, render_smoke),
        "docx" => qa_docx(bytes, render_smoke),
        "xlsx" => qa_xlsx(bytes, render_smoke),
        "pptx" => qa_pptx(bytes, render_smoke),
        other => Err(ZCraftError::invalid_arg(
            format!("QA gate supports `pdf`, `docx`, `xlsx`, and `pptx` (got `{other}`)"),
            "Pass a `.pdf`, `.docx`, `.xlsx`, or `.pptx` document to `verify` / `qa_gate`.",
        )),
    }
}

fn compute_score(errors: usize, unresolved: usize, layout_issues: usize, warnings: usize) -> u8 {
    let penalty = errors
        .saturating_mul(30)
        .saturating_add(unresolved.saturating_mul(12))
        .saturating_add(layout_issues.saturating_mul(10))
        .saturating_add(warnings.saturating_mul(4));
    100u8.saturating_sub(penalty.min(100) as u8)
}

fn smoke_png(pdf_bytes: Vec<u8>) -> Result<usize, String> {
    render_pdf_pages_to_png(pdf_bytes, Some("1"), Some(72.0))
        .map_err(|e| e.to_string())
        .and_then(|pages| {
            pages
                .first()
                .filter(|p| p.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
                .map(|p| p.byte_len)
                .ok_or_else(|| "rasterizer produced 0 valid PNG frames".to_string())
        })
}

fn qa_pdf(bytes: &[u8], strict_pdf_a: bool, render_smoke: bool) -> ZCraftResult<ZCraftQaReport> {
    let r = validate_pdf_bytes(bytes, strict_pdf_a)?;
    let mut errors = r.errors.clone();
    let warnings = r.warnings.clone();
    let mut next_actions = Vec::new();

    let preview_smoke_png_bytes = if render_smoke {
        match smoke_png(bytes.to_vec()) {
            Ok(n) => Some(n),
            Err(e) => {
                errors.push(format!("Page-1 rasterization smoke check failed: {e}"));
                None
            }
        }
    } else {
        None
    };

    let structural_ok = r.errors.is_empty() && r.page_count > 0;
    let content_ok = r.page_count > 0;
    let blocking_unembedded_fonts: Vec<&str> = r
        .unembedded_fonts
        .iter()
        .map(String::as_str)
        .filter(|f| strict_pdf_a || !crate::pdf::validate::is_pdf_standard_14_font(f))
        .collect();
    let layout_or_formula_ok =
        blocking_unembedded_fonts.is_empty() && (!strict_pdf_a || r.has_xmp_metadata);
    if !blocking_unembedded_fonts.is_empty() {
        next_actions.push("Re-compile PDF via `create_pdf` so all fonts embed cleanly.".into());
    }
    if strict_pdf_a && !r.has_xmp_metadata {
        next_actions.push("Regenerate with ZCraft `krilla` compiler to include XMP PDF/A metadata.".into());
    }

    let score = compute_score(errors.len(), 0, usize::from(!layout_or_formula_ok), warnings.len());
    Ok(ZCraftQaReport {
        format: "pdf".into(),
        passed: errors.is_empty() && structural_ok && layout_or_formula_ok,
        score_0_100: score,
        structural_ok,
        content_ok,
        layout_or_formula_ok,
        unit_count: r.page_count,
        unit_label: "pages".into(),
        preview_smoke_png_bytes,
        unresolved_placeholders: Vec::new(),
        errors,
        warnings,
        next_actions,
    })
}

fn qa_docx(bytes: &[u8], render_smoke: bool) -> ZCraftResult<ZCraftQaReport> {
    let r = validate_docx_bytes(bytes)?;
    let mut errors = r.errors.clone();
    let warnings = r.warnings.clone();
    let mut next_actions = Vec::new();

    let preview_smoke_png_bytes = if render_smoke {
        match docx_to_pdf_bytes(bytes, None, None).and_then(|(pdf, _)| {
            smoke_png(pdf).map_err(|e| ZCraftError::layout(e, "Check DOCX structure."))
        }) {
            Ok(n) => Some(n),
            Err(e) => {
                errors.push(format!("DOCX->PDF->PNG smoke check failed: {e}"));
                None
            }
        }
    } else {
        None
    };

    let structural_ok = r.valid;
    let content_ok = r.paragraph_count > 0 && r.unresolved_placeholders.is_empty();
    if !r.unresolved_placeholders.is_empty() {
        next_actions.push(format!(
            "Run `fill_template` to populate unresolved placeholders: {}.",
            r.unresolved_placeholders.join(", ")
        ));
    }

    let score = compute_score(
        errors.len(),
        r.unresolved_placeholders.len(),
        0,
        warnings.len(),
    );
    Ok(ZCraftQaReport {
        format: "docx".into(),
        passed: errors.is_empty() && structural_ok && r.unresolved_placeholders.is_empty(),
        score_0_100: score,
        structural_ok,
        content_ok,
        layout_or_formula_ok: preview_smoke_png_bytes.is_some() || !render_smoke,
        unit_count: r.paragraph_count,
        unit_label: "paragraphs".into(),
        preview_smoke_png_bytes,
        unresolved_placeholders: r.unresolved_placeholders,
        errors,
        warnings,
        next_actions,
    })
}

fn qa_xlsx(bytes: &[u8], render_smoke: bool) -> ZCraftResult<ZCraftQaReport> {
    let r = validate_xlsx_bytes(bytes)?;
    let mut errors = r.errors.clone();
    let warnings = r.warnings.clone();
    let mut next_actions = Vec::new();

    let preview_smoke_png_bytes = if render_smoke {
        match xlsx_to_pdf_bytes(bytes, None, None).and_then(|(pdf, _)| {
            smoke_png(pdf).map_err(|e| ZCraftError::layout(e, "Check XLSX structure."))
        }) {
            Ok(n) => Some(n),
            Err(e) => {
                errors.push(format!("XLSX->PDF->PNG smoke check failed: {e}"));
                None
            }
        }
    } else {
        None
    };

    let structural_ok = r.sheet_count > 0 && r.errors.iter().all(|e| !e.starts_with("Missing") && !e.starts_with("Malformed"));
    let content_ok = r.sheet_count > 0 && r.unresolved_placeholders.is_empty();
    let layout_or_formula_ok = r.formula_report.zero_errors && r.formula_report.cycle_count == 0;
    if !layout_or_formula_ok {
        next_actions.push(format!(
            "Fix {} Excel formula error(s) / {} cycle(s) via `edit_xlsx` and re-run `formula_check`.",
            r.formula_report.error_count, r.formula_report.cycle_count
        ));
    }
    if r.formula_report.stale_cache_count > 0 {
        next_actions.push("Run `edit_xlsx` to refresh stale formula cached values.".into());
    }

    let score = compute_score(
        errors.len(),
        r.unresolved_placeholders.len(),
        r.formula_report.error_count + r.formula_report.cycle_count,
        warnings.len(),
    );
    Ok(ZCraftQaReport {
        format: "xlsx".into(),
        passed: errors.is_empty() && structural_ok && layout_or_formula_ok && r.unresolved_placeholders.is_empty(),
        score_0_100: score,
        structural_ok,
        content_ok,
        layout_or_formula_ok,
        unit_count: r.sheet_count,
        unit_label: "sheets".into(),
        preview_smoke_png_bytes,
        unresolved_placeholders: r.unresolved_placeholders,
        errors,
        warnings,
        next_actions,
    })
}

fn qa_pptx(bytes: &[u8], render_smoke: bool) -> ZCraftResult<ZCraftQaReport> {
    let r = validate_pptx_bytes(bytes)?;
    let mut errors = r.errors.clone();
    let warnings = r.warnings.clone();
    let mut next_actions = Vec::new();

    let preview_smoke_png_bytes = if render_smoke {
        match pptx_to_pdf_bytes(bytes, None).and_then(|(pdf, _)| {
            smoke_png(pdf).map_err(|e| ZCraftError::layout(e, "Check PPTX geometry."))
        }) {
            Ok(n) => Some(n),
            Err(e) => {
                errors.push(format!("PPTX->PDF->PNG smoke check failed: {e}"));
                None
            }
        }
    } else {
        None
    };

    let structural_ok = r.valid && r.slide_count > 0;
    let content_ok = r.slide_count > 0 && r.unresolved_placeholders.is_empty();
    let layout_issues = r.layout_audit.overflow_count + r.layout_audit.overlap_count;
    let layout_or_formula_ok = layout_issues == 0;
    if !r.layout_audit.zero_overflows {
        next_actions.push(format!(
            "Resolve {} slide text overflow(s) via `edit_pptx` or split dense slides.",
            r.layout_audit.overflow_count
        ));
    }
    if !r.layout_audit.zero_overlaps {
        next_actions.push(format!(
            "Resolve {} overlapping shape pair(s) detected by AABB solver.",
            r.layout_audit.overlap_count
        ));
    }
    if !r.unresolved_placeholders.is_empty() {
        next_actions.push(format!(
            "Run `fill_template` to populate unresolved placeholders: {}.",
            r.unresolved_placeholders.join(", ")
        ));
    }

    let score = compute_score(
        errors.len(),
        r.unresolved_placeholders.len(),
        layout_issues,
        warnings.len(),
    );
    Ok(ZCraftQaReport {
        format: "pptx".into(),
        passed: errors.is_empty()
            && structural_ok
            && layout_or_formula_ok
            && r.unresolved_placeholders.is_empty(),
        score_0_100: score,
        structural_ok,
        content_ok,
        layout_or_formula_ok,
        unit_count: r.slide_count,
        unit_label: "slides".into(),
        preview_smoke_png_bytes,
        unresolved_placeholders: r.unresolved_placeholders,
        errors,
        warnings,
        next_actions,
    })
}
