//! Pure-Rust ZCraft Sheets (`.xlsx` / `.csv`) Engine (zero extra third-party crates, zero regex).
//!
//! Capabilities:
//! - `model`: A1 coordinate algebra (`A1`, `$B$4`, `Sheet1!A1:D10`), typed cell values, RFC-4180 CSV FSM
//! - `formula`: Recursive-descent Excel formula evaluator (30+ financial, aggregation, lookup, logic, text functions) + deterministic cycle & `#DIV/0!`/`#REF!`/`#NAME?` linter
//! - `create`: ECMA-376 `.xlsx` generator with 60/30/10 themes, auto-column widths, freeze panes, auto-filter, conditional formatting, and pre-evaluated formula caches
//! - `inspect`: Lossless OOXML workbook parser preserving formulas, values, shared strings, and sheet metadata
//! - `surgical`: Byte-for-byte untouched-part preservation cell/row/sheet editor, formula recalculation, CSV <-> XLSX, and pure-Rust XLSX -> PDF/Markdown
//! - `validate`: Deterministic workbook structure, XML tag balance, and formula-error/cycle QA linter

pub mod create;
pub mod formula;
pub mod inspect;
pub mod model;
pub mod numfmt;
pub mod stream;
pub mod surgical;
pub mod transform;
pub mod validate;

pub use create::{
    ConditionalRuleSpec, DataValidationSpec, SheetSpec, XlsxBuildReceipt, XlsxCreateSpec,
    build_xlsx_bytes,
};
pub use formula::{
    CellFormulaDiag, FormulaCheckReport, FormulaErrorKind, evaluate_workbook_formulas,
};
pub use inspect::{XlsxInspectSummary, inspect_xlsx_bytes, parse_xlsx_workbook};
pub use model::{
    CellCoord, CellData, CellValue, SheetGrid, WorkbookModel, format_a1, parse_a1, parse_csv,
    parse_sheet_cell_ref, write_csv,
};
pub use numfmt::{
    builtin_numfmt_code, excel_serial_to_ymd, format_cell_value_with_numfmt, format_excel_number,
    parse_styles_numfmts, ymd_to_excel_serial,
};
pub use stream::{
    MAX_STREAM_ROWS_PER_CALL, StreamedXlsxRow, XlsxStreamChunk, XlsxStreamRequest,
    stream_xlsx_rows_bytes,
};
pub use surgical::{
    XlsxCellPatch, XlsxEditReceipt, XlsxEditRequest, csv_to_xlsx_bytes, edit_xlsx_bytes,
    xlsx_to_csv, xlsx_to_markdown, xlsx_to_pdf_bytes,
};
pub use transform::{
    PivotAgg, XlsxFilterOp, XlsxFilterSpec, XlsxPivotReceipt, XlsxPivotRequest, XlsxRangeSlice,
    XlsxSortSpec, XlsxTransformReceipt, XlsxTransformRequest, pivot_xlsx_bytes,
    read_xlsx_range_bytes, transform_xlsx_bytes,
};
pub use validate::{XlsxValidationReport, validate_xlsx_bytes};
