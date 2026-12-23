//! Atomic multi-operation `batch` transaction engine across `.docx`, `.xlsx`, and `.pptx`
//! (inspired by `iOfficeAI/OfficeCLI`).
//!
//! Execution modes:
//! - `Atomic` (default): Evaluates every operation on an in-memory working copy, verifies
//!   ECMA-376 OPC/OOXML schema integrity before commit, and rolls back byte-identically to the
//!   original document if ANY operation fails or introduces schema faults!
//! - `BestEffort`: Persists successful operations while collecting per-op error diagnostics.
//! - `StopOnError`: Halts immediately at the first failed operation and rolls back byte-identically.

use crate::constants::MAX_BATCH_OPS;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::OoxmlArchiveView;
use crate::ooxml_schema::{OoxmlFaultKind, OoxmlSchemaFault, audit_ooxml_schema};
use crate::qa::run_zcraft_qa_gate;
use crate::sheets::{XlsxEditRequest, edit_xlsx_bytes, evaluate_workbook_formulas, parse_xlsx_workbook};
use crate::slides::{
    PptxEditRequest, edit_pptx_bytes, fill_pptx_template_bytes, validate_pptx_bytes,
};
use crate::word::{
    DocxEditRequest, DocxRedlineRequest, edit_docx_bytes, fill_docx_template_bytes,
    redline_docx_bytes,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchMode {
    #[default]
    Atomic,
    BestEffort,
    StopOnError,
}

impl BatchMode {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("best_effort" | "best-effort") => Self::BestEffort,
            Some("stop_on_error" | "stop-on-error") => Self::StopOnError,
            _ => Self::Atomic,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ZCraftBatchOp {
    /// Surgical `.docx` edit (`selector`+`text`, `find`+`replace`, or `append_paragraph`)
    EditDocx(DocxEditRequest),
    /// Native Word Tracked Changes + optional margin comment
    RedlineDocx(DocxRedlineRequest),
    /// Cross-run zero-regex template rendering on `.docx` or `.pptx`
    FillTemplate { variables: Value },
    /// Surgical `.xlsx` cell/row/sheet update + cross-sheet formula recalculation
    EditXlsx(XlsxEditRequest),
    /// Assert zero Excel formula errors & zero cycles (fails op if any `#DIV/0!`/`#REF!`/`#CYCLE!`)
    AssertFormulasClean,
    /// Surgical `.pptx` slide edit, notes update, or slide append
    EditPptx(PptxEditRequest),
    /// Assert zero PPTX text overflows and zero AABB shape overlaps
    AssertLayoutClean,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ZCraftBatchRequest {
    #[serde(default)]
    pub mode: BatchMode,
    #[serde(default = "default_true")]
    pub verify_schema: bool,
    pub ops: Vec<ZCraftBatchOp>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftBatchOpResult {
    pub index: usize,
    pub op: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftBatchReceipt {
    pub format: String,
    pub mode: BatchMode,
    pub committed: bool,
    pub rolled_back: bool,
    pub ops_total: usize,
    pub ops_succeeded: usize,
    pub ops_failed: usize,
    pub bytes: usize,
    pub qa_score_0_100: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schema_faults: Vec<OoxmlSchemaFault>,
    pub results: Vec<ZCraftBatchOpResult>,
}

/// Executes a sequence of ZCraft operations against `source_bytes` in memory with deterministic
/// rollback guarantees. In `Atomic` or `StopOnError` mode, if any op fails or schema verification
/// fails, the returned bytes are guaranteed **byte-for-byte identical** to `source_bytes`!
pub fn execute_zcraft_batch(
    format_ext: &str,
    source_bytes: &[u8],
    req: &ZCraftBatchRequest,
) -> ZCraftResult<(Vec<u8>, ZCraftBatchReceipt)> {
    let ext = format_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if !matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
        return Err(ZCraftError::invalid_arg(
            format!("`batch` supports `.docx`, `.xlsx`, and `.pptx` (got `.{ext}`)"),
            "Pass a `.docx`, `.xlsx`, or `.pptx` document to `batch`.",
        ));
    }
    if req.ops.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "`batch` requires at least 1 operation in `ops`",
            "Pass `ops: [{ \"op\": \"edit_docx\" | \"redline_docx\" | \"fill_template\" | \"edit_xlsx\" | \"assert_formulas_clean\" | \"edit_pptx\" | \"assert_layout_clean\", ... }]`.",
        ));
    }
    if req.ops.len() > MAX_BATCH_OPS {
        return Err(ZCraftError::invalid_arg(
            format!("`batch` op count ({}) exceeds cap ({MAX_BATCH_OPS})", req.ops.len()),
            "Split large batches into chunks of at most 64 operations.",
        ));
    }

    let mut working = source_bytes.to_vec();
    let mut results = Vec::with_capacity(req.ops.len());
    let mut ops_succeeded = 0usize;
    let mut ops_failed = 0usize;

    for (idx, op) in req.ops.iter().enumerate() {
        let op_name = op_label(op);
        let outcome = apply_single_op(&ext, &working, op);
        match outcome {
            Ok((next_bytes, summary)) => {
                working = next_bytes;
                ops_succeeded += 1;
                results.push(ZCraftBatchOpResult {
                    index: idx,
                    op: op_name.to_string(),
                    ok: true,
                    summary: Some(summary),
                    error: None,
                });
            }
            Err(err) => {
                ops_failed += 1;
                results.push(ZCraftBatchOpResult {
                    index: idx,
                    op: op_name.to_string(),
                    ok: false,
                    summary: None,
                    error: Some(err.to_string()),
                });
                if req.mode == BatchMode::StopOnError {
                    break;
                }
            }
        }
    }

    // Verify OOXML OPC schema integrity before committing — corrupted containers MUST fail!
    let mut schema_faults = Vec::new();
    if req.verify_schema {
        match OoxmlArchiveView::from_bytes(&working) {
            Ok(arch) => {
                let report = audit_ooxml_schema(&arch, &ext);
                schema_faults = report.faults;
            }
            Err(err) => {
                schema_faults.push(OoxmlSchemaFault {
                    kind: OoxmlFaultKind::CorruptContainer,
                    part: format!("archive.{ext}"),
                    path: String::new(),
                    description: format!("batch output failed OOXML container verification: {err}"),
                });
            }
        }
    }

    let should_rollback = match req.mode {
        BatchMode::Atomic | BatchMode::StopOnError => ops_failed > 0 || !schema_faults.is_empty(),
        BatchMode::BestEffort => ops_succeeded == 0 || !schema_faults.is_empty(),
    };

    let final_bytes = if should_rollback {
        source_bytes.to_vec()
    } else {
        working
    };

    let qa_score_0_100 = run_zcraft_qa_gate(&ext, &final_bytes, false, false)
        .map(|q| q.score_0_100)
        .unwrap_or(0);

    let receipt = ZCraftBatchReceipt {
        format: ext,
        mode: req.mode,
        committed: !should_rollback,
        rolled_back: should_rollback,
        ops_total: req.ops.len(),
        ops_succeeded,
        ops_failed,
        bytes: final_bytes.len(),
        qa_score_0_100,
        schema_faults,
        results,
    };
    Ok((final_bytes, receipt))
}

fn op_label(op: &ZCraftBatchOp) -> &'static str {
    match op {
        ZCraftBatchOp::EditDocx(_) => "edit_docx",
        ZCraftBatchOp::RedlineDocx(_) => "redline_docx",
        ZCraftBatchOp::FillTemplate { .. } => "fill_template",
        ZCraftBatchOp::EditXlsx(_) => "edit_xlsx",
        ZCraftBatchOp::AssertFormulasClean => "assert_formulas_clean",
        ZCraftBatchOp::EditPptx(_) => "edit_pptx",
        ZCraftBatchOp::AssertLayoutClean => "assert_layout_clean",
    }
}

fn apply_single_op(
    ext: &str,
    current_bytes: &[u8],
    op: &ZCraftBatchOp,
) -> ZCraftResult<(Vec<u8>, Value)> {
    match (ext, op) {
        ("docx", ZCraftBatchOp::EditDocx(req)) => {
            let (b, r) = edit_docx_bytes(current_bytes, req)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("docx", ZCraftBatchOp::RedlineDocx(req)) => {
            let (b, r) = redline_docx_bytes(current_bytes, req)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("docx", ZCraftBatchOp::FillTemplate { variables }) => {
            let (b, r) = fill_docx_template_bytes(current_bytes, variables)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("xlsx", ZCraftBatchOp::EditXlsx(req)) => {
            let (b, r) = edit_xlsx_bytes(current_bytes, req)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("xlsx", ZCraftBatchOp::AssertFormulasClean) => {
            let mut wb = parse_xlsx_workbook(current_bytes)?;
            let r = evaluate_workbook_formulas(&mut wb, false);
            if !r.zero_errors || r.cycle_count > 0 {
                return Err(ZCraftError::validation(
                    format!(
                        "formula assertion failed: {} error(s), {} cycle(s)",
                        r.error_count, r.cycle_count
                    ),
                    "Fix broken Excel formulas before committing atomic batch.",
                ));
            }
            Ok((
                current_bytes.to_vec(),
                json!({ "formula_count": r.formula_count, "zero_errors": true }),
            ))
        }
        ("pptx", ZCraftBatchOp::EditPptx(req)) => {
            let (b, r) = edit_pptx_bytes(current_bytes, req)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("pptx", ZCraftBatchOp::FillTemplate { variables }) => {
            let (b, r) = fill_pptx_template_bytes(current_bytes, variables)?;
            Ok((b, serde_json::to_value(r).unwrap_or_default()))
        }
        ("pptx", ZCraftBatchOp::AssertLayoutClean) => {
            let val = validate_pptx_bytes(current_bytes)?;
            if !val.layout_audit.zero_overflows || !val.layout_audit.zero_overlaps {
                return Err(ZCraftError::validation(
                    format!(
                        "layout assertion failed: {} overflow(s), {} overlap(s)",
                        val.layout_audit.overflow_count, val.layout_audit.overlap_count
                    ),
                    "Tighten copy or adjust slide boxes before committing atomic batch.",
                ));
            }
            Ok((
                current_bytes.to_vec(),
                json!({ "slide_count": val.slide_count, "zero_overflows": true, "zero_overlaps": true }),
            ))
        }
        (fmt, other) => Err(ZCraftError::invalid_arg(
            format!("batch op `{}` is not valid for `.{fmt}` documents", op_label(other)),
            "Match batch operations to the target document format.",
        )),
    }
}
