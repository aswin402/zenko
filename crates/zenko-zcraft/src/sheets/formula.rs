//! Pure-Rust recursive-descent Excel formula evaluator & deterministic dependency-graph
//! cycle / error linter (`#DIV/0!`, `#REF!`, `#NAME?`, `#VALUE!`, `#N/A`, `#NUM!`, `#CYCLE!`).
//!
//! Zero regex, zero `.unwrap()`, zero external crates. Supports 90+ Excel functions including
//! financial (`NPV`, `IRR`, `PMT`, `FV`, `PV`), lookup (`VLOOKUP`, `HLOOKUP`, `XLOOKUP`,
//! `INDEX`, `MATCH`, `CHOOSE`, `SWITCH`), conditional aggregation (`SUMIF`, `COUNTIF`,
//! `AVERAGEIF`, `SUMIFS`, `COUNTIFS`, `AVERAGEIFS`, `MAXIFS`, `MINIFS`, `SUMPRODUCT`),
//! logic & bindings (`IF`, `IFS`, `IFERROR`, `IFNA`, `LET`, `AND`, `OR`, `XOR`, `NOT`,
//! `ISBLANK`, `ISNUMBER`, `ISTEXT`, `ISERROR`, `ISNA`, `ISLOGICAL`, `ISNONTEXT`, `NA`, `N`),
//! aggregation & stats (`SUM`, `AVERAGE`, `MIN`, `MAX`, `COUNT`, `COUNTA`, `COUNTBLANK`,
//! `MEDIAN`, `PRODUCT`, `STDEV`, `STDEV.P`, `VAR`, `VAR.P`, `RANK`, `PERCENTILE`, `LARGE`,
//! `SMALL`), math (`ROUND`, `ROUNDUP`, `ROUNDDOWN`, `INT`, `TRUNC`, `CEILING`, `FLOOR`, `MROUND`,
//! `ABS`, `SIGN`, `SQRT`, `POWER`, `MOD`, `QUOTIENT`, `LN`, `LOG`, `LOG10`, `EXP`, `PI`, `EVEN`,
//! `ODD`), dates (`DATE`, `YEAR`, `MONTH`, `DAY`, `DAYS`, `EDATE`, `EOMONTH`, `WEEKDAY`,
//! `DATEVALUE`, `TODAY`), and text (`LEN`, `LOWER`, `UPPER`, `PROPER`, `TRIM`, `CLEAN`, `LEFT`,
//! `RIGHT`, `MID`, `CONCAT`, `TEXTJOIN`, `SUBSTITUTE`, `REPLACE`, `FIND`, `SEARCH`, `VALUE`,
//! `TEXT`, `REPT`, `EXACT`).

use crate::sheets::model::{CellCoord, CellValue, WorkbookModel, format_a1, parse_a1};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormulaErrorKind {
    DivZero,
    Ref,
    Name,
    Value,
    Na,
    Num,
    Cycle,
    Syntax,
}

impl FormulaErrorKind {
    pub fn excel_code(self) -> &'static str {
        match self {
            Self::DivZero => "#DIV/0!",
            Self::Ref => "#REF!",
            Self::Name => "#NAME?",
            Self::Value => "#VALUE!",
            Self::Na => "#N/A",
            Self::Num => "#NUM!",
            Self::Cycle => "#CYCLE!",
            Self::Syntax => "#VALUE!",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellFormulaDiag {
    pub cell_ref: String,
    pub formula: String,
    pub evaluated: CellValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<FormulaErrorKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub cache_stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormulaCheckReport {
    pub zero_errors: bool,
    pub formula_count: usize,
    pub error_count: usize,
    pub cycle_count: usize,
    pub stale_cache_count: usize,
    pub errors: Vec<CellFormulaDiag>,
    pub evaluated_cells: BTreeMap<String, CellValue>,
}

type CellKey = (usize, CellCoord);

/// Evaluates all formulas in `wb`, updates cached `cell.value` in-place when `update_cache == true`,
/// and returns a complete deterministic `FormulaCheckReport`.
pub fn evaluate_workbook_formulas(wb: &mut WorkbookModel, update_cache: bool) -> FormulaCheckReport {
    let mut formula_cells: Vec<(CellKey, String, CellValue)> = Vec::new();
    for (s_idx, sheet) in wb.sheets.iter().enumerate() {
        for (&coord, cell) in &sheet.cells {
            if let Some(ref f) = cell.formula {
                formula_cells.push(((s_idx, coord), f.clone(), cell.value.clone()));
            }
        }
    }

    let mut memo: HashMap<CellKey, EvalOutcome> = HashMap::new();
    let mut visiting: HashSet<CellKey> = HashSet::new();
    let mut stack: Vec<CellKey> = Vec::new();

    for (key, _, _) in &formula_cells {
        if !memo.contains_key(key) {
            let outcome = eval_cell(wb, *key, &mut memo, &mut visiting, &mut stack);
            memo.insert(*key, outcome);
        }
    }

    let mut errors = Vec::new();
    let mut evaluated_cells = BTreeMap::new();
    let mut cycle_count = 0usize;
    let mut stale_cache_count = 0usize;

    for (key, formula, old_cached) in &formula_cells {
        let sheet_name = wb
            .sheets
            .get(key.0)
            .map_or("Sheet1", |s| s.name.as_str());
        let cell_ref = format!("{sheet_name}!{}", key.1.to_a1());
        let outcome = memo.get(key).cloned().unwrap_or_else(|| EvalOutcome {
            value: CellValue::Error("#VALUE!".into()),
            error_kind: Some(FormulaErrorKind::Syntax),
            detail: Some("formula evaluation missing".into()),
        });

        let cache_stale = !old_cached.is_empty() && !values_approx_equal(old_cached, &outcome.value);
        if cache_stale {
            stale_cache_count += 1;
        }
        if outcome.error_kind == Some(FormulaErrorKind::Cycle) {
            cycle_count += 1;
        }
        evaluated_cells.insert(cell_ref.clone(), outcome.value.clone());

        if outcome.error_kind.is_some() {
            errors.push(CellFormulaDiag {
                cell_ref,
                formula: format!("={formula}"),
                evaluated: outcome.value.clone(),
                error_kind: outcome.error_kind,
                detail: outcome.detail.clone(),
                cache_stale,
            });
        }

        if update_cache
            && let Some(cell) = wb
                .sheets
                .get_mut(key.0)
                .and_then(|s| s.cells.get_mut(&key.1))
        {
            cell.value = outcome.value;
        }
    }

    FormulaCheckReport {
        zero_errors: errors.is_empty(),
        formula_count: formula_cells.len(),
        error_count: errors.len(),
        cycle_count,
        stale_cache_count,
        errors,
        evaluated_cells,
    }
}

fn values_approx_equal(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0),
        _ => a == b,
    }
}

#[derive(Debug, Clone)]
struct EvalOutcome {
    value: CellValue,
    error_kind: Option<FormulaErrorKind>,
    detail: Option<String>,
}

impl EvalOutcome {
    fn ok(value: CellValue) -> Self {
        let error_kind = match &value {
            CellValue::Error(code) => error_kind_from_code(code),
            _ => None,
        };
        Self {
            value,
            error_kind,
            detail: None,
        }
    }

    fn err(kind: FormulaErrorKind, detail: impl Into<String>) -> Self {
        Self {
            value: CellValue::Error(kind.excel_code().to_string()),
            error_kind: Some(kind),
            detail: Some(detail.into()),
        }
    }
}

fn error_kind_from_code(code: &str) -> Option<FormulaErrorKind> {
    match code.trim().to_ascii_uppercase().as_str() {
        "#DIV/0!" => Some(FormulaErrorKind::DivZero),
        "#REF!" => Some(FormulaErrorKind::Ref),
        "#NAME?" => Some(FormulaErrorKind::Name),
        "#VALUE!" => Some(FormulaErrorKind::Value),
        "#N/A" => Some(FormulaErrorKind::Na),
        "#NUM!" => Some(FormulaErrorKind::Num),
        "#CYCLE!" => Some(FormulaErrorKind::Cycle),
        _ => Some(FormulaErrorKind::Value),
    }
}

fn eval_cell(
    wb: &WorkbookModel,
    key: CellKey,
    memo: &mut HashMap<CellKey, EvalOutcome>,
    visiting: &mut HashSet<CellKey>,
    stack: &mut Vec<CellKey>,
) -> EvalOutcome {
    if let Some(cached) = memo.get(&key) {
        return cached.clone();
    }
    if visiting.contains(&key) {
        let cycle_path: Vec<String> = stack
            .iter()
            .chain(std::iter::once(&key))
            .map(|(si, c)| {
                let name = wb.sheets.get(*si).map_or("Sheet", |s| s.name.as_str());
                format!("{name}!{}", c.to_a1())
            })
            .collect();
        return EvalOutcome::err(
            FormulaErrorKind::Cycle,
            format!("circular reference: {}", cycle_path.join(" -> ")),
        );
    }

    let Some(sheet) = wb.sheets.get(key.0) else {
        return EvalOutcome::err(FormulaErrorKind::Ref, "sheet index out of bounds");
    };
    let Some(cell) = sheet.cells.get(&key.1) else {
        return EvalOutcome::ok(CellValue::Empty);
    };
    let Some(formula) = cell.formula.as_deref() else {
        return EvalOutcome::ok(cell.value.clone());
    };

    visiting.insert(key);
    stack.push(key);
    let tokens = match tokenize_formula(formula) {
        Ok(t) => t,
        Err(msg) => {
            stack.pop();
            visiting.remove(&key);
            return EvalOutcome::err(FormulaErrorKind::Syntax, msg);
        }
    };
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
        wb,
        sheet_idx: key.0,
        memo,
        visiting,
        stack,
        locals: Vec::new(),
    };
    let outcome = match parser.parse_expr() {
        Ok(val) => {
            if parser.pos < parser.tokens.len() {
                EvalOutcome::err(
                    FormulaErrorKind::Syntax,
                    format!("unexpected trailing token `{:?}`", parser.tokens[parser.pos]),
                )
            } else {
                val.into_scalar()
            }
        }
        Err(err_out) => err_out,
    };
    stack.pop();
    visiting.remove(&key);
    memo.insert(key, outcome.clone());
    outcome
}

// ── Tokenizer (Zero Regex) ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    StringLit(String),
    Ident(String),
    QuotedSheet(String),
    ErrorLit(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Amp,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LParen,
    RParen,
    Comma,
    Colon,
    Bang,
}

fn tokenize_formula(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            b'-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            b'/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            b'^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            b'&' => {
                tokens.push(Token::Amp);
                i += 1;
            }
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            b':' => {
                tokens.push(Token::Colon);
                i += 1;
            }
            b'!' => {
                tokens.push(Token::Bang);
                i += 1;
            }
            b'=' => {
                tokens.push(Token::Eq);
                i += 1;
            }
            b'<' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Le);
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    tokens.push(Token::Ne);
                    i += 2;
                } else {
                    tokens.push(Token::Lt);
                    i += 1;
                }
            }
            b'>' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Ge);
                    i += 2;
                } else {
                    tokens.push(Token::Gt);
                    i += 1;
                }
            }
            b'"' => {
                i += 1;
                let mut s = String::new();
                while i < bytes.len() {
                    if bytes[i] == b'"' {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                            s.push('"');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    let ch = input[i..].chars().next().unwrap_or('\0');
                    s.push(ch);
                    i += ch.len_utf8();
                }
                tokens.push(Token::StringLit(s));
            }
            b'\'' => {
                i += 1;
                let mut s = String::new();
                while i < bytes.len() {
                    if bytes[i] == b'\'' {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                            s.push('\'');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    let ch = input[i..].chars().next().unwrap_or('\0');
                    s.push(ch);
                    i += ch.len_utf8();
                }
                tokens.push(Token::QuotedSheet(s));
            }
            b'#' => {
                let start = i;
                i += 1;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || matches!(bytes[i], b'/' | b'!' | b'?' | b'_'))
                {
                    let is_term = matches!(bytes[i], b'!' | b'?');
                    i += 1;
                    if is_term {
                        break;
                    }
                }
                tokens.push(Token::ErrorLit(input[start..i].to_ascii_uppercase()));
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
                    let save = i;
                    i += 1;
                    if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
                        i += 1;
                    }
                    let dig_start = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == dig_start {
                        i = save;
                    }
                }
                let mut num: f64 = input[start..i]
                    .parse()
                    .map_err(|_| format!("invalid number `{}`", &input[start..i]))?;
                if i < bytes.len() && bytes[i] == b'%' {
                    num /= 100.0;
                    i += 1;
                }
                tokens.push(Token::Number(num));
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'$' | b'_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || matches!(bytes[i], b'$' | b'_' | b'.'))
                {
                    i += 1;
                }
                tokens.push(Token::Ident(input[start..i].to_string()));
            }
            other => {
                return Err(format!("unexpected character `{}` in formula", other as char));
            }
        }
    }
    Ok(tokens)
}

// ── Recursive-Descent Parser & Evaluator ─────────────────────────────────────

enum ExprVal {
    Scalar(EvalOutcome),
    Range {
        sheet_idx: usize,
        start: CellCoord,
        end: CellCoord,
    },
}

impl ExprVal {
    fn into_scalar(self) -> EvalOutcome {
        match self {
            Self::Scalar(o) => o,
            Self::Range { .. } => EvalOutcome::err(
                FormulaErrorKind::Value,
                "range expression used where scalar value expected",
            ),
        }
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
    wb: &'a WorkbookModel,
    sheet_idx: usize,
    memo: &'a mut HashMap<CellKey, EvalOutcome>,
    visiting: &'a mut HashSet<CellKey>,
    stack: &'a mut Vec<CellKey>,
    locals: Vec<(String, EvalOutcome)>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_expr(&mut self) -> Result<ExprVal, EvalOutcome> {
        if self.depth >= crate::constants::MAX_FORMULA_DEPTH {
            return Err(EvalOutcome::err(
                FormulaErrorKind::Num,
                format!(
                    "formula nesting exceeded {} levels",
                    crate::constants::MAX_FORMULA_DEPTH
                ),
            ));
        }
        self.depth += 1;
        let res = self.parse_comparison();
        self.depth = self.depth.saturating_sub(1);
        res
    }

    fn parse_comparison(&mut self) -> Result<ExprVal, EvalOutcome> {
        let mut lhs = self.parse_concat()?;
        while let Some(op) = self.peek().cloned() {
            if !matches!(
                op,
                Token::Eq | Token::Ne | Token::Lt | Token::Le | Token::Gt | Token::Ge
            ) {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_concat()?;
            let a = lhs.into_scalar();
            if a.error_kind.is_some() {
                return Ok(ExprVal::Scalar(a));
            }
            let b = rhs.into_scalar();
            if b.error_kind.is_some() {
                return Ok(ExprVal::Scalar(b));
            }
            let res = compare_values(&a.value, &b.value, &op);
            lhs = ExprVal::Scalar(EvalOutcome::ok(CellValue::Bool(res)));
        }
        Ok(lhs)
    }

    fn parse_concat(&mut self) -> Result<ExprVal, EvalOutcome> {
        let mut lhs = self.parse_add_sub()?;
        while matches!(self.peek(), Some(Token::Amp)) {
            self.pos += 1;
            let rhs = self.parse_add_sub()?;
            let a = lhs.into_scalar();
            if a.error_kind.is_some() {
                return Ok(ExprVal::Scalar(a));
            }
            let b = rhs.into_scalar();
            if b.error_kind.is_some() {
                return Ok(ExprVal::Scalar(b));
            }
            lhs = ExprVal::Scalar(EvalOutcome::ok(CellValue::Text(format!(
                "{}{}",
                a.value.display_string(),
                b.value.display_string()
            ))));
        }
        Ok(lhs)
    }

    fn parse_add_sub(&mut self) -> Result<ExprVal, EvalOutcome> {
        let mut lhs = self.parse_mul_div()?;
        while let Some(op) = self.peek().cloned() {
            if !matches!(op, Token::Plus | Token::Minus) {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_mul_div()?;
            lhs = ExprVal::Scalar(apply_binary_arith(lhs.into_scalar(), rhs.into_scalar(), &op));
        }
        Ok(lhs)
    }

    fn parse_mul_div(&mut self) -> Result<ExprVal, EvalOutcome> {
        let mut lhs = self.parse_power()?;
        while let Some(op) = self.peek().cloned() {
            if !matches!(op, Token::Star | Token::Slash) {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_power()?;
            lhs = ExprVal::Scalar(apply_binary_arith(lhs.into_scalar(), rhs.into_scalar(), &op));
        }
        Ok(lhs)
    }

    fn parse_power(&mut self) -> Result<ExprVal, EvalOutcome> {
        // Excel `^` is left-associative: `2^3^2 == (2^3)^2 == 64`.
        let mut lhs = self.parse_unary()?;
        while matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let rhs = self.parse_unary()?;
            lhs = ExprVal::Scalar(apply_binary_arith(
                lhs.into_scalar(),
                rhs.into_scalar(),
                &Token::Caret,
            ));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<ExprVal, EvalOutcome> {
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.pos += 1;
                let inner = self.parse_unary()?.into_scalar();
                if inner.error_kind.is_some() {
                    return Ok(ExprVal::Scalar(inner));
                }
                match coerce_num(&inner.value) {
                    Ok(n) => Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Number(-n)))),
                    Err(err_val) => Ok(ExprVal::Scalar(err_val)),
                }
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<ExprVal, EvalOutcome> {
        let Some(tok) = self.next() else {
            return Err(EvalOutcome::err(
                FormulaErrorKind::Syntax,
                "unexpected end of formula",
            ));
        };
        match tok {
            Token::Number(n) => Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Number(n)))),
            Token::StringLit(s) => Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Text(s)))),
            Token::ErrorLit(code) => {
                let kind = error_kind_from_code(&code).unwrap_or(FormulaErrorKind::Value);
                Ok(ExprVal::Scalar(EvalOutcome::err(
                    kind,
                    format!("literal error {code}"),
                )))
            }
            Token::LParen => {
                let val = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(EvalOutcome::err(
                        FormulaErrorKind::Syntax,
                        "missing closing `)`",
                    ));
                }
                Ok(val)
            }
            Token::QuotedSheet(sheet_name) => {
                if !matches!(self.next(), Some(Token::Bang)) {
                    return Err(EvalOutcome::err(
                        FormulaErrorKind::Syntax,
                        "expected `!` after quoted sheet name",
                    ));
                }
                match self.resolve_sheet_index(&sheet_name) {
                    Ok(target_sheet) => self.parse_cell_or_range_on_sheet(target_sheet),
                    Err(ref_err) => {
                        self.skip_cell_or_range_tokens();
                        Ok(ExprVal::Scalar(ref_err))
                    }
                }
            }
            Token::Ident(ident) => {
                // Function call: `IDENT(...)`
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
                    // Special lazy lexical-scope handling for `LET(name1, val1, ..., expr)`
                    if ident.eq_ignore_ascii_case("LET") {
                        return Ok(ExprVal::Scalar(self.parse_let_call()));
                    }
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_expr()?);
                            match self.peek() {
                                Some(Token::Comma) => self.pos += 1,
                                Some(Token::RParen) => break,
                                _ => {
                                    return Err(EvalOutcome::err(
                                        FormulaErrorKind::Syntax,
                                        format!("missing `,` or `)` in call `{ident}(...)`"),
                                    ));
                                }
                            }
                        }
                    }
                    self.pos += 1; // consume `)`
                    let out = self.eval_function(&ident.to_ascii_uppercase(), args);
                    return Ok(ExprVal::Scalar(out));
                }

                // Cross-sheet reference: `Sheet2!A1` or `Sheet2!A1:B5`
                if matches!(self.peek(), Some(Token::Bang)) {
                    self.pos += 1;
                    return match self.resolve_sheet_index(&ident) {
                        Ok(target_sheet) => self.parse_cell_or_range_on_sheet(target_sheet),
                        Err(ref_err) => {
                            self.skip_cell_or_range_tokens();
                            Ok(ExprVal::Scalar(ref_err))
                        }
                    };
                }

                // Lexically scoped `LET` variable binding
                if let Some((_, bound)) = self
                    .locals
                    .iter()
                    .rev()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&ident))
                {
                    return Ok(ExprVal::Scalar(bound.clone()));
                }

                // Boolean literals
                if ident.eq_ignore_ascii_case("TRUE") {
                    return Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Bool(true))));
                }
                if ident.eq_ignore_ascii_case("FALSE") {
                    return Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Bool(false))));
                }

                // Local cell or range reference (`A1` or `A1:C10`)
                if let Ok(start) = parse_a1(&ident) {
                    if matches!(self.peek(), Some(Token::Colon)) {
                        self.pos += 1;
                        let Some(Token::Ident(end_ident)) = self.next() else {
                            return Err(EvalOutcome::err(
                                FormulaErrorKind::Ref,
                                "expected cell coordinate after `:`",
                            ));
                        };
                        let end = parse_a1(&end_ident).map_err(|_| {
                            EvalOutcome::err(
                                FormulaErrorKind::Ref,
                                format!("invalid range end `{end_ident}`"),
                            )
                        })?;
                        return Ok(ExprVal::Range {
                            sheet_idx: self.sheet_idx,
                            start,
                            end,
                        });
                    }
                    let outcome = eval_cell(
                        self.wb,
                        (self.sheet_idx, start),
                        self.memo,
                        self.visiting,
                        self.stack,
                    );
                    return Ok(ExprVal::Scalar(outcome));
                }

                // Return `#NAME?` as a scalar value so `IFERROR`/`ISERROR` can catch it.
                Ok(ExprVal::Scalar(EvalOutcome::err(
                    FormulaErrorKind::Name,
                    format!("unknown identifier `{ident}`"),
                )))
            }
            other => Err(EvalOutcome::err(
                FormulaErrorKind::Syntax,
                format!("unexpected token `{other:?}`"),
            )),
        }
    }

    /// Consumes a trailing `A1` or `A1:B5` coordinate pair after a missing sheet `#REF!`
    /// so `IFERROR(MissingSheet!A1, 0)` parses cleanly to the `,` separator.
    fn skip_cell_or_range_tokens(&mut self) {
        if matches!(self.peek(), Some(Token::Ident(_))) {
            self.pos += 1;
            if matches!(self.peek(), Some(Token::Colon)) {
                self.pos += 1;
                if matches!(self.peek(), Some(Token::Ident(_))) {
                    self.pos += 1;
                }
            }
        }
    }

    fn resolve_sheet_index(&self, name: &str) -> Result<usize, EvalOutcome> {
        self.wb
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                EvalOutcome::err(
                    FormulaErrorKind::Ref,
                    format!("referenced sheet `{name}` does not exist"),
                )
            })
    }

    fn parse_cell_or_range_on_sheet(&mut self, target_sheet: usize) -> Result<ExprVal, EvalOutcome> {
        let Some(Token::Ident(start_ident)) = self.next() else {
            return Err(EvalOutcome::err(
                FormulaErrorKind::Ref,
                "expected cell coordinate after `!`",
            ));
        };
        let start = parse_a1(&start_ident).map_err(|_| {
            EvalOutcome::err(
                FormulaErrorKind::Ref,
                format!("invalid cell reference `{start_ident}`"),
            )
        })?;
        if matches!(self.peek(), Some(Token::Colon)) {
            self.pos += 1;
            let Some(Token::Ident(end_ident)) = self.next() else {
                return Err(EvalOutcome::err(
                    FormulaErrorKind::Ref,
                    "expected range end after `:`",
                ));
            };
            let end = parse_a1(&end_ident).map_err(|_| {
                EvalOutcome::err(
                    FormulaErrorKind::Ref,
                    format!("invalid range end `{end_ident}`"),
                )
            })?;
            return Ok(ExprVal::Range {
                sheet_idx: target_sheet,
                start,
                end,
            });
        }
        let outcome = eval_cell(
            self.wb,
            (target_sheet, start),
            self.memo,
            self.visiting,
            self.stack,
        );
        Ok(ExprVal::Scalar(outcome))
    }

    fn collect_values(&mut self, args: &[ExprVal]) -> Result<Vec<CellValue>, EvalOutcome> {
        let mut out = Vec::new();
        for arg in args {
            match arg {
                ExprVal::Scalar(o) => {
                    if o.error_kind.is_some() {
                        return Err(o.clone());
                    }
                    out.push(o.value.clone());
                }
                ExprVal::Range {
                    sheet_idx,
                    start,
                    end,
                } => {
                    let r0 = start.row.min(end.row);
                    let r1 = start.row.max(end.row);
                    let c0 = start.col.min(end.col);
                    let c1 = start.col.max(end.col);
                    if u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1)
                        > crate::constants::MAX_FORMULA_RANGE_CELLS
                    {
                        return Err(EvalOutcome::err(
                            FormulaErrorKind::Num,
                            format!(
                                "range exceeds {} cell evaluation cap",
                                crate::constants::MAX_FORMULA_RANGE_CELLS
                            ),
                        ));
                    }
                    let sheet_cells = self.wb.sheets.get(*sheet_idx).map(|s| &s.cells);
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            let coord = CellCoord::new(r, c);
                            // Fast-path absent cells without touching memo/visiting/stack maps.
                            if sheet_cells.is_some_and(|m| !m.contains_key(&coord)) {
                                out.push(CellValue::Empty);
                                continue;
                            }
                            let res = eval_cell(
                                self.wb,
                                (*sheet_idx, coord),
                                self.memo,
                                self.visiting,
                                self.stack,
                            );
                            if res.error_kind.is_some() {
                                return Err(res);
                            }
                            out.push(res.value);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    fn collect_range_grid(&mut self, arg: &ExprVal) -> Result<Vec<Vec<CellValue>>, EvalOutcome> {
        match arg {
            ExprVal::Range {
                sheet_idx,
                start,
                end,
            } => {
                let r0 = start.row.min(end.row);
                let r1 = start.row.max(end.row);
                let c0 = start.col.min(end.col);
                let c1 = start.col.max(end.col);
                if u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1)
                    > crate::constants::MAX_FORMULA_RANGE_CELLS
                {
                    return Err(EvalOutcome::err(
                        FormulaErrorKind::Num,
                        format!(
                            "lookup range exceeds {} cell evaluation cap",
                            crate::constants::MAX_FORMULA_RANGE_CELLS
                        ),
                    ));
                }
                let mut rows = Vec::with_capacity((r1 - r0 + 1) as usize);
                for r in r0..=r1 {
                    let mut row = Vec::with_capacity(usize::from(c1 - c0 + 1));
                    for c in c0..=c1 {
                        let res = eval_cell(
                            self.wb,
                            (*sheet_idx, CellCoord::new(r, c)),
                            self.memo,
                            self.visiting,
                            self.stack,
                        );
                        if res.error_kind.is_some() {
                            return Err(res);
                        }
                        row.push(res.value);
                    }
                    rows.push(row);
                }
                Ok(rows)
            }
            ExprVal::Scalar(o) => {
                if o.error_kind.is_some() {
                    return Err(o.clone());
                }
                Ok(vec![vec![o.value.clone()]])
            }
        }
    }

    fn eval_function(&mut self, name: &str, args: Vec<ExprVal>) -> EvalOutcome {
        match name {
            "IFERROR" => {
                if args.len() != 2 {
                    return EvalOutcome::err(FormulaErrorKind::Value, "IFERROR requires 2 args");
                }
                let mut iter = args.into_iter();
                let first = iter.next().map_or_else(
                    || EvalOutcome::ok(CellValue::Empty),
                    ExprVal::into_scalar,
                );
                let fallback = iter.next().map_or_else(
                    || EvalOutcome::ok(CellValue::Empty),
                    ExprVal::into_scalar,
                );
                match first.error_kind.is_some() {
                    true => fallback,
                    false => first,
                }
            }
            "ISERROR" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(first.error_kind.is_some()))
            }
            "ISBLANK" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(first.value.is_empty()))
            }
            "ISNUMBER" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(matches!(first.value, CellValue::Number(_))))
            }
            "IF" => {
                if args.len() < 2 || args.len() > 3 {
                    return EvalOutcome::err(FormulaErrorKind::Value, "IF requires 2 or 3 args");
                }
                let mut iter = args.into_iter();
                let cond = iter
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                if cond.error_kind.is_some() {
                    return cond;
                }
                let t_val = iter
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Bool(true)), ExprVal::into_scalar);
                let f_val = iter
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Bool(false)), ExprVal::into_scalar);
                match value_to_bool(&cond.value) {
                    Ok(true) => t_val,
                    Ok(false) => f_val,
                    Err(e) => e,
                }
            }
            "IFS" => {
                if args.len() < 2 || args.len() % 2 != 0 {
                    return EvalOutcome::err(
                        FormulaErrorKind::Value,
                        "IFS requires pairs of (condition, value)",
                    );
                }
                let mut iter = args.into_iter();
                while let (Some(c), Some(v)) = (iter.next(), iter.next()) {
                    let co = c.into_scalar();
                    if co.error_kind.is_some() {
                        return co;
                    }
                    match value_to_bool(&co.value) {
                        Ok(true) => return v.into_scalar(),
                        Ok(false) => {}
                        Err(e) => return e,
                    }
                }
                EvalOutcome::err(FormulaErrorKind::Na, "no IFS condition matched")
            }
            "AND" | "OR" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) => v,
                    Err(e) => return e,
                };
                let mut acc = name == "AND";
                let mut seen = false;
                for v in vals {
                    if matches!(v, CellValue::Empty | CellValue::Text(_)) {
                        continue;
                    }
                    seen = true;
                    let b = match value_to_bool(&v) {
                        Ok(b) => b,
                        Err(e) => return e,
                    };
                    acc = match name {
                        "AND" => acc && b,
                        _ => acc || b,
                    };
                }
                match seen {
                    true => EvalOutcome::ok(CellValue::Bool(acc)),
                    false => EvalOutcome::err(FormulaErrorKind::Value, "no logical values"),
                }
            }
            "NOT" => {
                let Some(first) = args.into_iter().next() else {
                    return EvalOutcome::err(FormulaErrorKind::Value, "NOT requires 1 arg");
                };
                let o = first.into_scalar();
                if o.error_kind.is_some() {
                    return o;
                }
                match value_to_bool(&o.value) {
                    Ok(b) => EvalOutcome::ok(CellValue::Bool(!b)),
                    Err(e) => e,
                }
            }
            "SUM" => match self.collect_values(&args) {
                Ok(vals) => {
                    let sum: f64 = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .sum();
                    EvalOutcome::ok(CellValue::Number(sum))
                }
                Err(e) => e,
            },
            "AVERAGE" | "AVG" => match self.collect_values(&args) {
                Ok(vals) => {
                    let nums: Vec<f64> = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .collect();
                    if nums.is_empty() {
                        EvalOutcome::err(FormulaErrorKind::DivZero, "AVERAGE of 0 numbers")
                    } else {
                        EvalOutcome::ok(CellValue::Number(
                            nums.iter().sum::<f64>() / (nums.len() as f64),
                        ))
                    }
                }
                Err(e) => e,
            },
            "MIN" | "MAX" => match self.collect_values(&args) {
                Ok(vals) => {
                    let nums: Vec<f64> = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .collect();
                    if nums.is_empty() {
                        return EvalOutcome::ok(CellValue::Number(0.0));
                    }
                    let res = match name {
                        "MIN" => nums.into_iter().fold(f64::INFINITY, f64::min),
                        _ => nums.into_iter().fold(f64::NEG_INFINITY, f64::max),
                    };
                    EvalOutcome::ok(CellValue::Number(res))
                }
                Err(e) => e,
            },
            "COUNT" => match self.collect_values(&args) {
                Ok(vals) => {
                    let c = vals
                        .iter()
                        .filter(|v| matches!(v, CellValue::Number(_)))
                        .count();
                    EvalOutcome::ok(CellValue::Number(c as f64))
                }
                Err(e) => e,
            },
            "COUNTA" => match self.collect_values(&args) {
                Ok(vals) => {
                    let c = vals.iter().filter(|v| !v.is_empty()).count();
                    EvalOutcome::ok(CellValue::Number(c as f64))
                }
                Err(e) => e,
            },
            "COUNTBLANK" => match self.collect_values(&args) {
                Ok(vals) => {
                    let c = vals.iter().filter(|v| v.is_empty()).count();
                    EvalOutcome::ok(CellValue::Number(c as f64))
                }
                Err(e) => e,
            },
            "MEDIAN" => match self.collect_values(&args) {
                Ok(vals) => {
                    let mut nums: Vec<f64> = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .collect();
                    if nums.is_empty() {
                        return EvalOutcome::err(FormulaErrorKind::Num, "MEDIAN of 0 numbers");
                    }
                    nums.sort_by(|a, b| a.total_cmp(b));
                    let mid = nums.len() / 2;
                    let med = match nums.len() % 2 == 1 {
                        true => nums[mid],
                        false => (nums[mid - 1] + nums[mid]) * 0.5,
                    };
                    EvalOutcome::ok(CellValue::Number(med))
                }
                Err(e) => e,
            },
            "PRODUCT" => match self.collect_values(&args) {
                Ok(vals) => {
                    let nums: Vec<f64> = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .collect();
                    let prod = match nums.is_empty() {
                        true => 0.0,
                        false => nums.into_iter().product(),
                    };
                    EvalOutcome::ok(CellValue::Number(prod))
                }
                Err(e) => e,
            },
            "STDEV" | "STDEV.S" => match self.collect_values(&args) {
                Ok(vals) => {
                    let nums: Vec<f64> = vals
                        .iter()
                        .filter_map(|v| match v {
                            CellValue::Number(n) => Some(*n),
                            _ => None,
                        })
                        .collect();
                    if nums.len() < 2 {
                        return EvalOutcome::err(
                            FormulaErrorKind::DivZero,
                            "STDEV requires >= 2 numbers",
                        );
                    }
                    let mean = nums.iter().sum::<f64>() / (nums.len() as f64);
                    let var = nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
                        / ((nums.len() - 1) as f64);
                    EvalOutcome::ok(CellValue::Number(var.sqrt()))
                }
                Err(e) => e,
            },
            "SUMIF" | "COUNTIF" | "AVERAGEIF" => self.eval_conditional_agg(name, &args),
            "VLOOKUP" => self.eval_vlookup(&args),
            "HLOOKUP" => self.eval_hlookup(&args),
            "XLOOKUP" => self.eval_xlookup(&args),
            "INDEX" => self.eval_index(&args),
            "MATCH" => self.eval_match(&args),
            "NPV" => self.eval_npv(&args),
            "IRR" => self.eval_irr(&args),
            "PMT" => self.eval_pmt(&args),
            "FV" => self.eval_fv(&args),
            "PV" => self.eval_pv(&args),
            "ROUND" | "ROUNDUP" | "ROUNDDOWN" => self.eval_round(name, &args),
            "ABS" | "SQRT" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 1 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 1 arg")),
                    Err(e) => return e,
                };
                let n = match coerce_num(&vals[0]) {
                    Ok(n) => n,
                    Err(e) => return e,
                };
                match name {
                    "ABS" => EvalOutcome::ok(CellValue::Number(n.abs())),
                    _ if n < 0.0 => EvalOutcome::err(FormulaErrorKind::Num, "SQRT of negative number"),
                    _ => EvalOutcome::ok(CellValue::Number(n.sqrt())),
                }
            }
            "POWER" | "MOD" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 2 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 2 args")),
                    Err(e) => return e,
                };
                let (a, b) = match (coerce_num(&vals[0]), coerce_num(&vals[1])) {
                    (Ok(x), Ok(y)) => (x, y),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                match name {
                    "POWER" => EvalOutcome::ok(CellValue::Number(a.powf(b))),
                    _ if b == 0.0 => EvalOutcome::err(FormulaErrorKind::DivZero, "MOD division by zero"),
                    _ => EvalOutcome::ok(CellValue::Number(a - b * (a / b).floor())),
                }
            }
            "LEN" | "LOWER" | "UPPER" | "TRIM" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 1 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 1 arg")),
                    Err(e) => return e,
                };
                let s = vals[0].display_string();
                match name {
                    "LEN" => EvalOutcome::ok(CellValue::Number(s.chars().count() as f64)),
                    "LOWER" => EvalOutcome::ok(CellValue::Text(s.to_lowercase())),
                    "UPPER" => EvalOutcome::ok(CellValue::Text(s.to_uppercase())),
                    _ => EvalOutcome::ok(CellValue::Text(
                        s.split_whitespace().collect::<Vec<_>>().join(" "),
                    )),
                }
            }
            "LEFT" | "RIGHT" | "MID" => self.eval_substring(name, &args),
            "CONCAT" | "CONCATENATE" => match self.collect_values(&args) {
                Ok(vals) => {
                    let joined: String = vals.iter().map(CellValue::display_string).collect();
                    EvalOutcome::ok(CellValue::Text(joined))
                }
                Err(e) => e,
            },
            // ── Wave 5 Extended Multi-Criteria, Array, Lookup, Math, Date, Text & Info ──
            "SUMIFS" | "COUNTIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => {
                self.eval_multi_criteria_agg(name, &args)
            }
            "SUMPRODUCT" => self.eval_sumproduct(&args),
            "IFNA" => {
                if args.len() != 2 {
                    return EvalOutcome::err(FormulaErrorKind::Value, "IFNA requires 2 args");
                }
                let mut iter = args.into_iter();
                let first = iter.next().map_or_else(
                    || EvalOutcome::ok(CellValue::Empty),
                    ExprVal::into_scalar,
                );
                let fallback = iter.next().map_or_else(
                    || EvalOutcome::ok(CellValue::Empty),
                    ExprVal::into_scalar,
                );
                match first.error_kind == Some(FormulaErrorKind::Na) {
                    true => fallback,
                    false => first,
                }
            }
            "SWITCH" => self.eval_switch(&args),
            "CHOOSE" => self.eval_choose(&args),
            "RANK" | "RANK.EQ" => self.eval_rank(&args),
            "PERCENTILE" | "PERCENTILE.INC" => self.eval_percentile(&args),
            "LARGE" | "SMALL" => self.eval_kth_extreme(name, &args),
            "STDEV.P" | "STDEVP" | "VAR" | "VAR.S" | "VAR.P" | "VARP" => {
                self.eval_variance_family(name, &args)
            }
            "INT" | "TRUNC" | "SIGN" | "LN" | "LOG10" | "EXP" | "EVEN" | "ODD" => {
                self.eval_unary_math(name, &args)
            }
            "LOG" | "CEILING" | "CEILING.MATH" | "FLOOR" | "FLOOR.MATH" | "MROUND" | "QUOTIENT" => {
                self.eval_binary_math(name, &args)
            }
            "PI" => EvalOutcome::ok(CellValue::Number(std::f64::consts::PI)),
            "DATE" | "YEAR" | "MONTH" | "DAY" | "DAYS" | "EDATE" | "EOMONTH" | "WEEKDAY"
            | "DATEVALUE" | "TODAY" => self.eval_date_function(name, &args),
            "TEXTJOIN" => self.eval_textjoin(&args),
            "SUBSTITUTE" => self.eval_substitute(&args),
            "REPLACE" => self.eval_replace(&args),
            "FIND" | "SEARCH" => self.eval_find_search(name, &args),
            "VALUE" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 1 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "VALUE requires 1 arg"),
                    Err(e) => return e,
                };
                match coerce_num_clean(&vals[0]) {
                    Ok(n) => EvalOutcome::ok(CellValue::Number(n)),
                    Err(e) => e,
                }
            }
            "TEXT" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 2 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "TEXT requires 2 args"),
                    Err(e) => return e,
                };
                let fmt = vals[1].display_string();
                match coerce_num(&vals[0]) {
                    Ok(n) => EvalOutcome::ok(CellValue::Text(
                        crate::sheets::numfmt::format_excel_number(n, &fmt),
                    )),
                    Err(e) => e,
                }
            }
            "REPT" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 2 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "REPT requires 2 args"),
                    Err(e) => return e,
                };
                let s = vals[0].display_string();
                let count = match coerce_num(&vals[1]) {
                    Ok(n) if n >= 0.0 && n <= 10_000.0 => n as usize,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "REPT count out of range"),
                    Err(e) => return e,
                };
                EvalOutcome::ok(CellValue::Text(s.repeat(count)))
            }
            "PROPER" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 1 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "PROPER requires 1 arg"),
                    Err(e) => return e,
                };
                EvalOutcome::ok(CellValue::Text(to_proper_case(&vals[0].display_string())))
            }
            "CLEAN" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 1 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "CLEAN requires 1 arg"),
                    Err(e) => return e,
                };
                let cleaned: String = vals[0]
                    .display_string()
                    .chars()
                    .filter(|&c| c as u32 >= 32)
                    .collect();
                EvalOutcome::ok(CellValue::Text(cleaned))
            }
            "EXACT" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) if v.len() == 2 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "EXACT requires 2 args"),
                    Err(e) => return e,
                };
                EvalOutcome::ok(CellValue::Bool(
                    vals[0].display_string() == vals[1].display_string(),
                ))
            }
            "ISTEXT" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(matches!(first.value, CellValue::Text(_))))
            }
            "ISNONTEXT" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(!matches!(first.value, CellValue::Text(_))))
            }
            "ISLOGICAL" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(matches!(first.value, CellValue::Bool(_))))
            }
            "ISNA" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                EvalOutcome::ok(CellValue::Bool(first.error_kind == Some(FormulaErrorKind::Na)))
            }
            "XOR" => {
                let vals = match self.collect_values(&args) {
                    Ok(v) => v,
                    Err(e) => return e,
                };
                let mut true_count = 0usize;
                let mut seen = false;
                for v in vals {
                    if matches!(v, CellValue::Empty | CellValue::Text(_)) {
                        continue;
                    }
                    seen = true;
                    match value_to_bool(&v) {
                        Ok(true) => true_count += 1,
                        Ok(false) => {}
                        Err(e) => return e,
                    }
                }
                match seen {
                    true => EvalOutcome::ok(CellValue::Bool(true_count % 2 == 1)),
                    false => EvalOutcome::err(FormulaErrorKind::Value, "XOR found no logical values"),
                }
            }
            "NA" => EvalOutcome::err(FormulaErrorKind::Na, "NA()"),
            "N" => {
                let first = args
                    .into_iter()
                    .next()
                    .map_or_else(|| EvalOutcome::ok(CellValue::Empty), ExprVal::into_scalar);
                if first.error_kind.is_some() {
                    return first;
                }
                let n = match first.value {
                    CellValue::Number(x) => x,
                    CellValue::Bool(true) => 1.0,
                    _ => 0.0,
                };
                EvalOutcome::ok(CellValue::Number(n))
            }
            unknown => EvalOutcome::err(
                FormulaErrorKind::Name,
                format!("unsupported or unknown Excel function `{unknown}`"),
            ),
        }
    }

    fn eval_conditional_agg(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 || args.len() > 3 {
            return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 2 or 3 args"));
        }
        let crit_range = match self.collect_values(&args[0..1]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let criteria_val = match self.collect_values(&args[1..2]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let sum_range = match args.get(2) {
            Some(sr) => match self.collect_values(std::slice::from_ref(sr)) {
                Ok(v) => v,
                Err(e) => return e,
            },
            None => crit_range.clone(),
        };

        let mut total = 0.0_f64;
        let mut count = 0usize;
        for (idx, val) in crit_range.iter().enumerate() {
            if matches_criteria(val, &criteria_val) {
                if name == "COUNTIF" {
                    count += 1;
                } else if let Some(CellValue::Number(n)) = sum_range.get(idx) {
                    total += *n;
                    count += 1;
                }
            }
        }
        match name {
            "COUNTIF" => EvalOutcome::ok(CellValue::Number(count as f64)),
            "SUMIF" => EvalOutcome::ok(CellValue::Number(total)),
            _ if count == 0 => EvalOutcome::err(FormulaErrorKind::DivZero, "AVERAGEIF matched 0 cells"),
            _ => EvalOutcome::ok(CellValue::Number(total / (count as f64))),
        }
    }

    fn eval_vlookup(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 || args.len() > 4 {
            return EvalOutcome::err(FormulaErrorKind::Value, "VLOOKUP requires 3 or 4 args");
        }
        let needle = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let grid = match self.collect_range_grid(&args[1]) {
            Ok(g) => g,
            Err(e) => return e,
        };
        let col_idx = match self.collect_values(&args[2..3]).and_then(|v| coerce_num(&v[0])) {
            Ok(n) if n >= 1.0 => (n as usize) - 1,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "VLOOKUP col_index must be >= 1"),
            Err(e) => return e,
        };
        let approx = args
            .get(3)
            .and_then(|a| self.collect_values(std::slice::from_ref(a)).ok())
            .and_then(|v| v.first().and_then(|c| value_to_bool(c).ok()))
            .unwrap_or(true);

        let mut best_approx: Option<&Vec<CellValue>> = None;
        for row in &grid {
            let Some(first) = row.first() else {
                continue;
            };
            if compare_values(first, &needle, &Token::Eq) {
                return match row.get(col_idx) {
                    Some(val) => EvalOutcome::ok(val.clone()),
                    None => EvalOutcome::err(FormulaErrorKind::Ref, "VLOOKUP col_index exceeds range"),
                };
            }
            if approx && compare_values(first, &needle, &Token::Le) {
                best_approx = Some(row);
            }
        }
        if let Some(row) = best_approx {
            return match row.get(col_idx) {
                Some(val) => EvalOutcome::ok(val.clone()),
                None => EvalOutcome::err(FormulaErrorKind::Ref, "VLOOKUP col_index exceeds range"),
            };
        }
        EvalOutcome::err(FormulaErrorKind::Na, "VLOOKUP value not found")
    }

    fn eval_hlookup(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 || args.len() > 4 {
            return EvalOutcome::err(FormulaErrorKind::Value, "HLOOKUP requires 3 or 4 args");
        }
        let needle = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let grid = match self.collect_range_grid(&args[1]) {
            Ok(g) => g,
            Err(e) => return e,
        };
        let row_idx = match self.collect_values(&args[2..3]).and_then(|v| coerce_num(&v[0])) {
            Ok(n) if n >= 1.0 => (n as usize) - 1,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "HLOOKUP row_index must be >= 1"),
            Err(e) => return e,
        };
        let Some(first_row) = grid.first() else {
            return EvalOutcome::err(FormulaErrorKind::Na, "empty HLOOKUP range");
        };
        for (c_idx, cell) in first_row.iter().enumerate() {
            if compare_values(cell, &needle, &Token::Eq) {
                return match grid.get(row_idx).and_then(|r| r.get(c_idx)) {
                    Some(v) => EvalOutcome::ok(v.clone()),
                    None => EvalOutcome::err(FormulaErrorKind::Ref, "HLOOKUP row_index exceeds range"),
                };
            }
        }
        EvalOutcome::err(FormulaErrorKind::Na, "HLOOKUP value not found")
    }

    fn eval_xlookup(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 {
            return EvalOutcome::err(FormulaErrorKind::Value, "XLOOKUP requires at least 3 args");
        }
        let needle = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let lookup_arr = match self.collect_values(&args[1..2]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let return_arr = match self.collect_values(&args[2..3]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        for (idx, item) in lookup_arr.iter().enumerate() {
            if compare_values(item, &needle, &Token::Eq) {
                return match return_arr.get(idx) {
                    Some(v) => EvalOutcome::ok(v.clone()),
                    None => EvalOutcome::err(FormulaErrorKind::Ref, "XLOOKUP return array too short"),
                };
            }
        }
        if let Some(nf) = args.get(3) {
            if let Ok(v) = self.collect_values(std::slice::from_ref(nf))
                && let Some(first) = v.into_iter().next()
            {
                return EvalOutcome::ok(first);
            }
        }
        EvalOutcome::err(FormulaErrorKind::Na, "XLOOKUP value not found")
    }

    fn eval_index(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 || args.len() > 3 {
            return EvalOutcome::err(FormulaErrorKind::Value, "INDEX requires 2 or 3 args");
        }
        let grid = match self.collect_range_grid(&args[0]) {
            Ok(g) => g,
            Err(e) => return e,
        };
        let row_1 = match self.collect_values(&args[1..2]).and_then(|v| coerce_num(&v[0])) {
            Ok(n) if n >= 1.0 => (n as usize) - 1,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "INDEX row must be >= 1"),
            Err(e) => return e,
        };
        let col_1 = match args.get(2) {
            Some(c_arg) => match self
                .collect_values(std::slice::from_ref(c_arg))
                .and_then(|v| coerce_num(&v[0]))
            {
                Ok(n) if n >= 1.0 => (n as usize) - 1,
                Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "INDEX col must be >= 1"),
                Err(e) => return e,
            },
            None => 0,
        };
        match grid.get(row_1).and_then(|r| r.get(col_1)) {
            Some(v) => EvalOutcome::ok(v.clone()),
            None => EvalOutcome::err(FormulaErrorKind::Ref, "INDEX coordinates out of range"),
        }
    }

    fn eval_match(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 || args.len() > 3 {
            return EvalOutcome::err(FormulaErrorKind::Value, "MATCH requires 2 or 3 args");
        }
        let needle = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let arr = match self.collect_values(&args[1..2]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        for (idx, item) in arr.iter().enumerate() {
            if compare_values(item, &needle, &Token::Eq) {
                return EvalOutcome::ok(CellValue::Number((idx + 1) as f64));
            }
        }
        EvalOutcome::err(FormulaErrorKind::Na, "MATCH value not found")
    }

    fn eval_npv(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, "NPV requires rate and cashflows");
        }
        let rate = match self.collect_values(&args[0..1]).and_then(|v| coerce_num(&v[0])) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if (1.0 + rate).abs() < 1e-12 {
            return EvalOutcome::err(FormulaErrorKind::DivZero, "NPV rate cannot be -100%");
        }
        let vals = match self.collect_values(&args[1..]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let mut npv = 0.0_f64;
        let mut t = 1i32;
        for v in vals {
            if let CellValue::Number(cf) = v {
                npv += cf / (1.0 + rate).powi(t);
                t += 1;
            }
        }
        EvalOutcome::ok(CellValue::Number(npv))
    }

    fn eval_irr(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.is_empty() || args.len() > 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, "IRR requires cashflow range");
        }
        let vals = match self.collect_values(&args[0..1]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let cfs: Vec<f64> = vals
            .into_iter()
            .filter_map(|v| match v {
                CellValue::Number(n) => Some(n),
                _ => None,
            })
            .collect();
        if cfs.len() < 2
            || !cfs.iter().any(|&c| c < 0.0)
            || !cfs.iter().any(|&c| c > 0.0)
        {
            return EvalOutcome::err(
                FormulaErrorKind::Num,
                "IRR requires at least one positive and one negative cashflow",
            );
        }
        let mut r = args
            .get(1)
            .and_then(|g| self.collect_values(std::slice::from_ref(g)).ok())
            .and_then(|v| v.first().and_then(CellValue::as_f64))
            .unwrap_or(0.1);

        // Newton-Raphson with safe clamping
        for _ in 0..80 {
            let mut f = 0.0_f64;
            let mut df = 0.0_f64;
            let denom = 1.0 + r;
            if denom.abs() < 1e-9 {
                break;
            }
            for (t, &cf) in cfs.iter().enumerate() {
                let pow = denom.powi(t as i32);
                f += cf / pow;
                if t > 0 {
                    df -= (t as f64) * cf / (pow * denom);
                }
            }
            if f.abs() < 1e-10 {
                return EvalOutcome::ok(CellValue::Number(r));
            }
            if df.abs() < 1e-12 {
                break;
            }
            let next = (r - f / df).clamp(-0.999, 100.0);
            if (next - r).abs() < 1e-10 {
                return EvalOutcome::ok(CellValue::Number(next));
            }
            r = next;
        }
        EvalOutcome::err(FormulaErrorKind::Num, "IRR failed to converge")
    }

    fn eval_pmt(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 || args.len() > 5 {
            return EvalOutcome::err(FormulaErrorKind::Value, "PMT requires 3..5 args");
        }
        let vals = match self.collect_values(&args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (rate, nper, pv) = match (
            coerce_num(&vals[0]),
            coerce_num(&vals[1]),
            coerce_num(&vals[2]),
        ) {
            (Ok(r), Ok(n), Ok(p)) => (r, n, p),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
        };
        let fv = vals.get(3).and_then(CellValue::as_f64).unwrap_or(0.0);
        if nper == 0.0 {
            return EvalOutcome::err(FormulaErrorKind::DivZero, "PMT nper cannot be 0");
        }
        let pmt = if rate.abs() < 1e-12 {
            -(pv + fv) / nper
        } else {
            let pvif = (1.0 + rate).powf(nper);
            -rate * (pv * pvif + fv) / (pvif - 1.0)
        };
        EvalOutcome::ok(CellValue::Number(pmt))
    }

    fn eval_fv(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 || args.len() > 5 {
            return EvalOutcome::err(FormulaErrorKind::Value, "FV requires 3..5 args");
        }
        let vals = match self.collect_values(&args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (rate, nper, pmt) = match (
            coerce_num(&vals[0]),
            coerce_num(&vals[1]),
            coerce_num(&vals[2]),
        ) {
            (Ok(r), Ok(n), Ok(p)) => (r, n, p),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
        };
        let pv = vals.get(3).and_then(CellValue::as_f64).unwrap_or(0.0);
        let fv = if rate.abs() < 1e-12 {
            -(pv + pmt * nper)
        } else {
            let factor = (1.0 + rate).powf(nper);
            -(pv * factor + pmt * (factor - 1.0) / rate)
        };
        EvalOutcome::ok(CellValue::Number(fv))
    }

    fn eval_pv(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 || args.len() > 5 {
            return EvalOutcome::err(FormulaErrorKind::Value, "PV requires 3..5 args");
        }
        let vals = match self.collect_values(&args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (rate, nper, pmt) = match (
            coerce_num(&vals[0]),
            coerce_num(&vals[1]),
            coerce_num(&vals[2]),
        ) {
            (Ok(r), Ok(n), Ok(p)) => (r, n, p),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
        };
        let fv = vals.get(3).and_then(CellValue::as_f64).unwrap_or(0.0);
        let pv = if rate.abs() < 1e-12 {
            -(fv + pmt * nper)
        } else {
            let factor = (1.0 + rate).powf(nper);
            -(fv + pmt * (factor - 1.0) / rate) / factor
        };
        EvalOutcome::ok(CellValue::Number(pv))
    }

    fn eval_round(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(&args) {
            Ok(v) if v.len() == 2 => v,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 2 args")),
            Err(e) => return e,
        };
        let (n, digits) = match (coerce_num(&vals[0]), coerce_num(&vals[1])) {
            (Ok(x), Ok(d)) => (x, d as i32),
            (Err(e), _) | (_, Err(e)) => return e,
        };
        let scale = 10_f64.powi(digits);
        let out = match name {
            "ROUND" => (n * scale).round() / scale,
            "ROUNDUP" => {
                let s = n * scale;
                (match s >= 0.0 {
                    true => s.ceil(),
                    false => s.floor(),
                }) / scale
            }
            _ => (n * scale).trunc() / scale,
        };
        EvalOutcome::ok(CellValue::Number(out))
    }

    fn eval_substring(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(&args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        match name {
            "LEFT" | "RIGHT" if !vals.is_empty() && vals.len() <= 2 => {
                let s = vals[0].display_string();
                let n = vals
                    .get(1)
                    .and_then(CellValue::as_f64)
                    .unwrap_or(1.0)
                    .max(0.0) as usize;
                let chars: Vec<char> = s.chars().collect();
                let slice = match name {
                    "LEFT" => &chars[..n.min(chars.len())],
                    _ => &chars[chars.len().saturating_sub(n)..],
                };
                EvalOutcome::ok(CellValue::Text(slice.iter().collect()))
            }
            "MID" if vals.len() == 3 => {
                let s = vals[0].display_string();
                let start_1 = vals[1].as_f64().unwrap_or(1.0).max(1.0) as usize - 1;
                let len = vals[2].as_f64().unwrap_or(0.0).max(0.0) as usize;
                let out: String = s.chars().skip(start_1).take(len).collect();
                EvalOutcome::ok(CellValue::Text(out))
            }
            _ => EvalOutcome::err(FormulaErrorKind::Value, format!("invalid arg count for {name}")),
        }
    }

    // ── Wave 5 Extended Function Implementations ─────────────────────────────

    fn parse_let_call(&mut self) -> EvalOutcome {
        let saved_len = self.locals.len();
        let result = loop {
            // Look ahead: if current token is Ident followed by Comma, it's a `(name, expr)` binding;
            // otherwise it's the final calculation expression before `)`.
            if matches!(self.tokens.get(self.pos + 1), Some(Token::Comma))
                && let Some(Token::Ident(name)) = self.tokens.get(self.pos).cloned()
            {
                self.pos += 2; // consume `ident` and `,`
                let val_outcome = match self.parse_expr() {
                    Ok(v) => v.into_scalar(),
                    Err(e) => break e,
                };
                self.locals.push((name, val_outcome));
                match self.peek() {
                    Some(Token::Comma) => self.pos += 1,
                    _ => {
                        break EvalOutcome::err(
                            FormulaErrorKind::Syntax,
                            "LET requires a final calculation expression after variable bindings",
                        );
                    }
                }
            } else {
                let expr_out = match self.parse_expr() {
                    Ok(v) => v.into_scalar(),
                    Err(e) => break e,
                };
                if !matches!(self.next(), Some(Token::RParen)) {
                    break EvalOutcome::err(
                        FormulaErrorKind::Syntax,
                        "missing closing `)` in LET(...)",
                    );
                }
                break expr_out;
            }
        };
        self.locals.truncate(saved_len);
        result
    }

    fn eval_multi_criteria_agg(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let is_count = name == "COUNTIFS";
        let (target_vals, pair_args) = if is_count {
            if args.len() < 2 || args.len() % 2 != 0 {
                return EvalOutcome::err(
                    FormulaErrorKind::Value,
                    "COUNTIFS requires (criteria_range, criteria) pairs",
                );
            }
            (None, args)
        } else {
            if args.len() < 3 || (args.len() - 1) % 2 != 0 {
                return EvalOutcome::err(
                    FormulaErrorKind::Value,
                    format!("{name} requires target_range plus (criteria_range, criteria) pairs"),
                );
            }
            let target = match self.collect_values(&args[0..1]) {
                Ok(v) => v,
                Err(e) => return e,
            };
            (Some(target), &args[1..])
        };

        let mut criteria_pairs: Vec<(Vec<CellValue>, CellValue)> = Vec::new();
        for chunk in pair_args.chunks_exact(2) {
            let range = match self.collect_values(&chunk[0..1]) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let crit = match self.collect_values(&chunk[1..2]) {
                Ok(v) if !v.is_empty() => v[0].clone(),
                Ok(_) => CellValue::Empty,
                Err(e) => return e,
            };
            criteria_pairs.push((range, crit));
        }

        let len = target_vals
            .as_ref()
            .map(Vec::len)
            .or_else(|| criteria_pairs.first().map(|(r, _)| r.len()))
            .unwrap_or(0);

        for (r, _) in &criteria_pairs {
            if r.len() != len {
                return EvalOutcome::err(
                    FormulaErrorKind::Value,
                    format!("{name} ranges must have identical length"),
                );
            }
        }

        let mut sum = 0.0_f64;
        let mut count = 0usize;
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;

        for idx in 0..len {
            let matched = criteria_pairs
                .iter()
                .all(|(r, crit)| matches_criteria(&r[idx], crit));
            if !matched {
                continue;
            }
            if is_count {
                count += 1;
            } else if let Some(ref tv) = target_vals
                && let CellValue::Number(n) = tv[idx]
            {
                sum += n;
                count += 1;
                min_v = min_v.min(n);
                max_v = max_v.max(n);
            }
        }

        match name {
            "COUNTIFS" => EvalOutcome::ok(CellValue::Number(count as f64)),
            "SUMIFS" => EvalOutcome::ok(CellValue::Number(sum)),
            "AVERAGEIFS" => match count == 0 {
                true => EvalOutcome::err(FormulaErrorKind::DivZero, "AVERAGEIFS matched 0 cells"),
                false => EvalOutcome::ok(CellValue::Number(sum / (count as f64))),
            },
            "MAXIFS" => EvalOutcome::ok(CellValue::Number(match count == 0 {
                true => 0.0,
                false => max_v,
            })),
            "MINIFS" => EvalOutcome::ok(CellValue::Number(match count == 0 {
                true => 0.0,
                false => min_v,
            })),
            _ => EvalOutcome::err(FormulaErrorKind::Name, name),
        }
    }

    fn eval_sumproduct(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.is_empty() {
            return EvalOutcome::err(FormulaErrorKind::Value, "SUMPRODUCT requires >= 1 array");
        }
        let mut arrays: Vec<Vec<CellValue>> = Vec::with_capacity(args.len());
        for a in args {
            match self.collect_values(std::slice::from_ref(a)) {
                Ok(v) => arrays.push(v),
                Err(e) => return e,
            }
        }
        let len = arrays[0].len();
        if arrays.iter().any(|arr| arr.len() != len) {
            return EvalOutcome::err(
                FormulaErrorKind::Value,
                "SUMPRODUCT arrays must have identical length",
            );
        }
        let mut total = 0.0_f64;
        for i in 0..len {
            let mut prod = 1.0_f64;
            for arr in &arrays {
                let n = match &arr[i] {
                    CellValue::Number(x) => *x,
                    CellValue::Bool(true) => 1.0,
                    _ => 0.0,
                };
                prod *= n;
            }
            total += prod;
        }
        EvalOutcome::ok(CellValue::Number(total))
    }

    fn eval_switch(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 {
            return EvalOutcome::err(
                FormulaErrorKind::Value,
                "SWITCH requires expression plus at least one (value, result) pair",
            );
        }
        let target = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].clone(),
            Ok(_) => CellValue::Empty,
            Err(e) => return e,
        };
        let mut i = 1usize;
        while i + 1 < args.len() {
            let case_val = match self.collect_values(&args[i..i + 1]) {
                Ok(v) if !v.is_empty() => v[0].clone(),
                Ok(_) => CellValue::Empty,
                Err(e) => return e,
            };
            if compare_values(&target, &case_val, &Token::Eq) {
                return match self.collect_values(&args[i + 1..i + 2]) {
                    Ok(v) if !v.is_empty() => EvalOutcome::ok(v[0].clone()),
                    Ok(_) => EvalOutcome::ok(CellValue::Empty),
                    Err(e) => e,
                };
            }
            i += 2;
        }
        if i < args.len() {
            return match self.collect_values(&args[i..i + 1]) {
                Ok(v) if !v.is_empty() => EvalOutcome::ok(v[0].clone()),
                Ok(_) => EvalOutcome::ok(CellValue::Empty),
                Err(e) => e,
            };
        }
        EvalOutcome::err(FormulaErrorKind::Na, "no SWITCH case matched")
    }

    fn eval_choose(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, "CHOOSE requires index and values");
        }
        let idx = match self
            .collect_values(&args[0..1])
            .and_then(|v| coerce_num(&v[0]))
        {
            Ok(n) if n >= 1.0 && (n as usize) < args.len() => n as usize,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "CHOOSE index out of range"),
            Err(e) => return e,
        };
        match self.collect_values(&args[idx..idx + 1]) {
            Ok(v) if !v.is_empty() => EvalOutcome::ok(v[0].clone()),
            Ok(_) => EvalOutcome::ok(CellValue::Empty),
            Err(e) => e,
        }
    }

    fn eval_rank(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 2 || args.len() > 3 {
            return EvalOutcome::err(FormulaErrorKind::Value, "RANK requires 2 or 3 args");
        }
        let target = match self
            .collect_values(&args[0..1])
            .and_then(|v| coerce_num(&v[0]))
        {
            Ok(n) => n,
            Err(e) => return e,
        };
        let nums: Vec<f64> = match self.collect_values(&args[1..2]) {
            Ok(vals) => vals
                .into_iter()
                .filter_map(|v| match v {
                    CellValue::Number(n) => Some(n),
                    _ => None,
                })
                .collect(),
            Err(e) => return e,
        };
        let ascending = args
            .get(2)
            .and_then(|a| self.collect_values(std::slice::from_ref(a)).ok())
            .and_then(|v| v.first().and_then(CellValue::as_f64))
            .is_some_and(|n| n != 0.0);

        if !nums.iter().any(|&x| (x - target).abs() <= 1e-11) {
            return EvalOutcome::err(FormulaErrorKind::Na, "RANK number not found in range");
        }
        let ahead = nums
            .iter()
            .filter(|&&x| match ascending {
                true => x < target - 1e-11,
                false => x > target + 1e-11,
            })
            .count();
        EvalOutcome::ok(CellValue::Number((ahead + 1) as f64))
    }

    fn eval_percentile(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() != 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, "PERCENTILE requires 2 args");
        }
        let mut nums: Vec<f64> = match self.collect_values(&args[0..1]) {
            Ok(vals) => vals
                .into_iter()
                .filter_map(|v| match v {
                    CellValue::Number(n) => Some(n),
                    _ => None,
                })
                .collect(),
            Err(e) => return e,
        };
        let k = match self
            .collect_values(&args[1..2])
            .and_then(|v| coerce_num(&v[0]))
        {
            Ok(k) if (0.0..=1.0).contains(&k) => k,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Num, "PERCENTILE k must be 0..=1"),
            Err(e) => return e,
        };
        if nums.is_empty() {
            return EvalOutcome::err(FormulaErrorKind::Num, "PERCENTILE of empty range");
        }
        nums.sort_by(|a, b| a.total_cmp(b));
        let pos = k * ((nums.len() - 1) as f64);
        let lo = pos.floor() as usize;
        let hi = (lo + 1).min(nums.len() - 1);
        let frac = pos - (lo as f64);
        EvalOutcome::ok(CellValue::Number(nums[lo] + frac * (nums[hi] - nums[lo])))
    }

    fn eval_kth_extreme(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        if args.len() != 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 2 args"));
        }
        let mut nums: Vec<f64> = match self.collect_values(&args[0..1]) {
            Ok(vals) => vals
                .into_iter()
                .filter_map(|v| match v {
                    CellValue::Number(n) => Some(n),
                    _ => None,
                })
                .collect(),
            Err(e) => return e,
        };
        let k = match self
            .collect_values(&args[1..2])
            .and_then(|v| coerce_num(&v[0]))
        {
            Ok(n) if n >= 1.0 && (n as usize) <= nums.len() => n as usize,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Num, format!("{name} k out of bounds")),
            Err(e) => return e,
        };
        nums.sort_by(|a, b| a.total_cmp(b));
        let val = match name {
            "SMALL" => nums[k - 1],
            _ => nums[nums.len() - k],
        };
        EvalOutcome::ok(CellValue::Number(val))
    }

    fn eval_variance_family(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let nums: Vec<f64> = match self.collect_values(args) {
            Ok(vals) => vals
                .into_iter()
                .filter_map(|v| match v {
                    CellValue::Number(n) => Some(n),
                    _ => None,
                })
                .collect(),
            Err(e) => return e,
        };
        let is_pop = matches!(name, "STDEV.P" | "STDEVP" | "VAR.P" | "VARP");
        let min_len = match is_pop {
            true => 1,
            false => 2,
        };
        if nums.len() < min_len {
            return EvalOutcome::err(
                FormulaErrorKind::DivZero,
                format!("{name} requires >= {min_len} numbers"),
            );
        }
        let mean = nums.iter().sum::<f64>() / (nums.len() as f64);
        let denom = match is_pop {
            true => nums.len() as f64,
            false => (nums.len() - 1) as f64,
        };
        let var = nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / denom;
        let out = match name.starts_with("STDEV") {
            true => var.sqrt(),
            false => var,
        };
        EvalOutcome::ok(CellValue::Number(out))
    }

    fn eval_unary_math(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        if name == "TRUNC" && args.len() == 2 {
            return self.eval_round("ROUNDDOWN", args);
        }
        let vals = match self.collect_values(args) {
            Ok(v) if v.len() == 1 => v,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 1 arg")),
            Err(e) => return e,
        };
        let n = match coerce_num(&vals[0]) {
            Ok(n) => n,
            Err(e) => return e,
        };
        match name {
            "INT" => EvalOutcome::ok(CellValue::Number(n.floor())),
            "TRUNC" => EvalOutcome::ok(CellValue::Number(n.trunc())),
            "SIGN" => EvalOutcome::ok(CellValue::Number(if n > 0.0 {
                1.0
            } else if n < 0.0 {
                -1.0
            } else {
                0.0
            })),
            "LN" if n <= 0.0 => EvalOutcome::err(FormulaErrorKind::Num, "LN requires > 0"),
            "LN" => EvalOutcome::ok(CellValue::Number(n.ln())),
            "LOG10" if n <= 0.0 => EvalOutcome::err(FormulaErrorKind::Num, "LOG10 requires > 0"),
            "LOG10" => EvalOutcome::ok(CellValue::Number(n.log10())),
            "EXP" => EvalOutcome::ok(CellValue::Number(n.exp())),
            "EVEN" => {
                let abs_even = (n.abs() / 2.0).ceil() * 2.0;
                EvalOutcome::ok(CellValue::Number(if n < 0.0 { -abs_even } else { abs_even }))
            }
            "ODD" => {
                if n == 0.0 {
                    EvalOutcome::ok(CellValue::Number(1.0))
                } else {
                    let mut k = n.abs().ceil() as i64;
                    if k % 2 == 0 {
                        k += 1;
                    }
                    let res = k as f64;
                    EvalOutcome::ok(CellValue::Number(if n < 0.0 { -res } else { res }))
                }
            }
            _ => EvalOutcome::err(FormulaErrorKind::Name, name),
        }
    }

    fn eval_binary_math(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if name == "LOG" {
            if vals.is_empty() || vals.len() > 2 {
                return EvalOutcome::err(FormulaErrorKind::Value, "LOG requires 1 or 2 args");
            }
            let n = match coerce_num(&vals[0]) {
                Ok(n) if n > 0.0 => n,
                Ok(_) => return EvalOutcome::err(FormulaErrorKind::Num, "LOG requires > 0"),
                Err(e) => return e,
            };
            let base = match vals.get(1) {
                Some(b) => match coerce_num(b) {
                    Ok(v) if v > 0.0 && (v - 1.0).abs() > 1e-12 => v,
                    Ok(_) => return EvalOutcome::err(FormulaErrorKind::Num, "invalid LOG base"),
                    Err(e) => return e,
                },
                None => 10.0,
            };
            return EvalOutcome::ok(CellValue::Number(n.log(base)));
        }
        if vals.len() < 1 || vals.len() > 2 {
            return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 1 or 2 args"));
        }
        let n = match coerce_num(&vals[0]) {
            Ok(x) => x,
            Err(e) => return e,
        };
        let sig = match vals.get(1) {
            Some(s) => match coerce_num(s) {
                Ok(v) => v,
                Err(e) => return e,
            },
            None => 1.0,
        };
        if sig == 0.0 {
            return match name {
                "QUOTIENT" => EvalOutcome::err(FormulaErrorKind::DivZero, "QUOTIENT div by zero"),
                _ => EvalOutcome::ok(CellValue::Number(0.0)),
            };
        }
        match name {
            "CEILING" | "CEILING.MATH" => {
                EvalOutcome::ok(CellValue::Number((n / sig).ceil() * sig))
            }
            "FLOOR" | "FLOOR.MATH" => EvalOutcome::ok(CellValue::Number((n / sig).floor() * sig)),
            "MROUND" => EvalOutcome::ok(CellValue::Number((n / sig).round() * sig)),
            "QUOTIENT" => EvalOutcome::ok(CellValue::Number((n / sig).trunc())),
            _ => EvalOutcome::err(FormulaErrorKind::Name, name),
        }
    }

    fn eval_date_function(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        use crate::sheets::numfmt::{
            civil_from_days, days_in_month, excel_serial_to_ymd, excel_serial_weekday,
            ymd_to_excel_serial,
        };
        if name == "TODAY" {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
            return EvalOutcome::ok(CellValue::Number(ymd_to_excel_serial(y, m, d) as f64));
        }
        let vals = match self.collect_values(args) {
            Ok(v) => v,
            Err(e) => return e,
        };
        match name {
            "DATE" if vals.len() == 3 => {
                let (y, m, d) = match (
                    coerce_num(&vals[0]),
                    coerce_num(&vals[1]),
                    coerce_num(&vals[2]),
                ) {
                    (Ok(y), Ok(m), Ok(d)) => (y as i32, m as i32, d as i32),
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e,
                };
                let adj_y = match (0..1900).contains(&y) {
                    true => y + 1900,
                    false => y,
                };
                let total_months = (adj_y * 12) + (m - 1);
                let norm_y = total_months.div_euclid(12);
                let norm_m = (total_months.rem_euclid(12) + 1) as u32;
                let base_serial = ymd_to_excel_serial(norm_y, norm_m, 1);
                EvalOutcome::ok(CellValue::Number((base_serial + i64::from(d) - 1) as f64))
            }
            "YEAR" | "MONTH" | "DAY" if vals.len() == 1 => {
                let serial = match coerce_num(&vals[0]) {
                    Ok(n) => n.floor() as i64,
                    Err(e) => return e,
                };
                let (y, m, d) = excel_serial_to_ymd(serial);
                let out = match name {
                    "YEAR" => y as f64,
                    "MONTH" => m as f64,
                    _ => d as f64,
                };
                EvalOutcome::ok(CellValue::Number(out))
            }
            "DAYS" if vals.len() == 2 => {
                let (end_d, start_d) = match (coerce_num(&vals[0]), coerce_num(&vals[1])) {
                    (Ok(a), Ok(b)) => (a.floor(), b.floor()),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                EvalOutcome::ok(CellValue::Number(end_d - start_d))
            }
            "EDATE" | "EOMONTH" if vals.len() == 2 => {
                let (serial, months) = match (coerce_num(&vals[0]), coerce_num(&vals[1])) {
                    (Ok(a), Ok(b)) => (a.floor() as i64, b.trunc() as i32),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                let (y, m, d) = excel_serial_to_ymd(serial);
                let total_months = (y * 12) + (m as i32 - 1) + months;
                let ny = total_months.div_euclid(12);
                let nm = (total_months.rem_euclid(12) + 1) as u32;
                let max_d = days_in_month(ny, nm);
                let nd = match name {
                    "EOMONTH" => max_d,
                    _ => d.min(max_d),
                };
                EvalOutcome::ok(CellValue::Number(ymd_to_excel_serial(ny, nm, nd) as f64))
            }
            "WEEKDAY" if !vals.is_empty() && vals.len() <= 2 => {
                let serial = match coerce_num(&vals[0]) {
                    Ok(n) => n.floor() as i64,
                    Err(e) => return e,
                };
                let ret_type = vals
                    .get(1)
                    .and_then(CellValue::as_f64)
                    .unwrap_or(1.0) as i32;
                let sun1 = excel_serial_weekday(serial); // 1=Sun..7=Sat
                let out = match ret_type {
                    2 => match sun1 {
                        1 => 7,
                        d => d - 1,
                    },
                    3 => match sun1 {
                        1 => 6,
                        d => d - 2,
                    },
                    _ => sun1,
                };
                EvalOutcome::ok(CellValue::Number(out as f64))
            }
            "DATEVALUE" if vals.len() == 1 => {
                let s = vals[0].display_string();
                match parse_iso_or_slash_date(&s) {
                    Some((y, m, d)) => {
                        EvalOutcome::ok(CellValue::Number(ymd_to_excel_serial(y, m, d) as f64))
                    }
                    None => EvalOutcome::err(
                        FormulaErrorKind::Value,
                        format!("DATEVALUE cannot parse `{s}`"),
                    ),
                }
            }
            _ => EvalOutcome::err(FormulaErrorKind::Value, format!("invalid args for {name}")),
        }
    }

    fn eval_textjoin(&mut self, args: &[ExprVal]) -> EvalOutcome {
        if args.len() < 3 {
            return EvalOutcome::err(
                FormulaErrorKind::Value,
                "TEXTJOIN requires delimiter, ignore_empty, and text args",
            );
        }
        let delim = match self.collect_values(&args[0..1]) {
            Ok(v) if !v.is_empty() => v[0].display_string(),
            Ok(_) => String::new(),
            Err(e) => return e,
        };
        let ignore_empty = match self
            .collect_values(&args[1..2])
            .and_then(|v| value_to_bool(&v[0]))
        {
            Ok(b) => b,
            Err(e) => return e,
        };
        let items = match self.collect_values(&args[2..]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let parts: Vec<String> = items
            .into_iter()
            .filter_map(|v| {
                let s = v.display_string();
                if ignore_empty && s.is_empty() {
                    None
                } else {
                    Some(s)
                }
            })
            .collect();
        EvalOutcome::ok(CellValue::Text(parts.join(&delim)))
    }

    fn eval_substitute(&mut self, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(args) {
            Ok(v) if v.len() == 3 || v.len() == 4 => v,
            Ok(_) => {
                return EvalOutcome::err(FormulaErrorKind::Value, "SUBSTITUTE requires 3 or 4 args")
            }
            Err(e) => return e,
        };
        let text = vals[0].display_string();
        let old = vals[1].display_string();
        let new = vals[2].display_string();
        if old.is_empty() {
            return EvalOutcome::ok(CellValue::Text(text));
        }
        if let Some(inst_val) = vals.get(3) {
            let instance = match coerce_num(inst_val) {
                Ok(n) if n >= 1.0 => n as usize,
                Ok(_) => {
                    return EvalOutcome::err(
                        FormulaErrorKind::Value,
                        "SUBSTITUTE instance_num must be >= 1",
                    )
                }
                Err(e) => return e,
            };
            let mut out = String::with_capacity(text.len());
            let mut rest = text.as_str();
            let mut count = 0usize;
            while let Some(pos) = rest.find(&old) {
                count += 1;
                out.push_str(&rest[..pos]);
                if count == instance {
                    out.push_str(&new);
                    out.push_str(&rest[pos + old.len()..]);
                    return EvalOutcome::ok(CellValue::Text(out));
                }
                out.push_str(&old);
                rest = &rest[pos + old.len()..];
            }
            out.push_str(rest);
            return EvalOutcome::ok(CellValue::Text(out));
        }
        EvalOutcome::ok(CellValue::Text(text.replace(&old, &new)))
    }

    fn eval_replace(&mut self, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(args) {
            Ok(v) if v.len() == 4 => v,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "REPLACE requires 4 args"),
            Err(e) => return e,
        };
        let old_text = vals[0].display_string();
        let start_1 = match coerce_num(&vals[1]) {
            Ok(n) if n >= 1.0 => (n as usize) - 1,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "REPLACE start_num >= 1"),
            Err(e) => return e,
        };
        let num_chars = match coerce_num(&vals[2]) {
            Ok(n) if n >= 0.0 => n as usize,
            Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, "REPLACE num_chars >= 0"),
            Err(e) => return e,
        };
        let new_text = vals[3].display_string();
        let chars: Vec<char> = old_text.chars().collect();
        let start = start_1.min(chars.len());
        let end = (start + num_chars).min(chars.len());
        let mut out: String = chars[..start].iter().collect();
        out.push_str(&new_text);
        out.extend(&chars[end..]);
        EvalOutcome::ok(CellValue::Text(out))
    }

    fn eval_find_search(&mut self, name: &str, args: &[ExprVal]) -> EvalOutcome {
        let vals = match self.collect_values(args) {
            Ok(v) if v.len() == 2 || v.len() == 3 => v,
            Ok(_) => {
                return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} requires 2 or 3 args"))
            }
            Err(e) => return e,
        };
        let needle_raw = vals[0].display_string();
        let hay_raw = vals[1].display_string();
        let start_1 = match vals.get(2) {
            Some(v) => match coerce_num(v) {
                Ok(n) if n >= 1.0 => (n as usize) - 1,
                Ok(_) => return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} start >= 1")),
                Err(e) => return e,
            },
            None => 0,
        };
        let hay_chars: Vec<char> = hay_raw.chars().collect();
        if start_1 > hay_chars.len() {
            return EvalOutcome::err(FormulaErrorKind::Value, format!("{name} start out of bounds"));
        }
        let suffix: String = hay_chars[start_1..].iter().collect();
        let found_byte = match name {
            "SEARCH" => suffix
                .to_lowercase()
                .find(&needle_raw.to_lowercase()),
            _ => suffix.find(&needle_raw),
        };
        match found_byte {
            Some(byte_off) => {
                let char_off = match name {
                    "SEARCH" => suffix.to_lowercase()[..byte_off].chars().count(),
                    _ => suffix[..byte_off].chars().count(),
                };
                EvalOutcome::ok(CellValue::Number((start_1 + char_off + 1) as f64))
            }
            None => EvalOutcome::err(FormulaErrorKind::Value, format!("{name} substring not found")),
        }
    }
}

fn coerce_num_clean(v: &CellValue) -> Result<f64, EvalOutcome> {
    match v {
        CellValue::Text(s) => {
            let trimmed = s.trim();
            let is_pct = trimmed.ends_with('%');
            let cleaned: String = trimmed
                .trim_end_matches('%')
                .chars()
                .filter(|&c| !matches!(c, ',' | '$' | '€' | '£' | '¥' | '₹' | ' '))
                .collect();
            let mut n = cleaned.parse::<f64>().map_err(|_| {
                EvalOutcome::err(
                    FormulaErrorKind::Value,
                    format!("VALUE cannot parse `{s}`"),
                )
            })?;
            if is_pct {
                n /= 100.0;
            }
            Ok(n)
        }
        other => coerce_num(other),
    }
}

fn to_proper_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap_next = true;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if cap_next {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                cap_next = false;
            } else {
                for low in ch.to_lowercase() {
                    out.push(low);
                }
            }
        } else {
            out.push(ch);
            cap_next = true;
        }
    }
    out
}

fn parse_iso_or_slash_date(raw: &str) -> Option<(i32, u32, u32)> {
    let s = raw.trim();
    if let Some((y_s, rest)) = s.split_once('-')
        && let Some((m_s, d_s)) = rest.split_once('-')
    {
        let y: i32 = y_s.parse().ok()?;
        let m: u32 = m_s.parse().ok()?;
        let d: u32 = d_s.split_whitespace().next()?.parse().ok()?;
        if (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some((y, m, d));
        }
    }
    if let Some((m_s, rest)) = s.split_once('/')
        && let Some((d_s, y_s)) = rest.split_once('/')
    {
        let m: u32 = m_s.parse().ok()?;
        let d: u32 = d_s.parse().ok()?;
        let y: i32 = y_s.split_whitespace().next()?.parse().ok()?;
        if (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some((y, m, d));
        }
    }
    None
}

fn coerce_num(v: &CellValue) -> Result<f64, EvalOutcome> {
    match v {
        CellValue::Empty => Ok(0.0),
        CellValue::Number(n) => Ok(*n),
        CellValue::Bool(b) => Ok(match b {
            true => 1.0,
            false => 0.0,
        }),
        CellValue::Text(s) => s.trim().parse::<f64>().map_err(|_| {
            EvalOutcome::err(
                FormulaErrorKind::Value,
                format!("cannot coerce text `{s}` to number"),
            )
        }),
        CellValue::Error(code) => Err(EvalOutcome::err(
            error_kind_from_code(code).unwrap_or(FormulaErrorKind::Value),
            code.clone(),
        )),
    }
}

fn value_to_bool(v: &CellValue) -> Result<bool, EvalOutcome> {
    match v {
        CellValue::Bool(b) => Ok(*b),
        CellValue::Number(n) => Ok(*n != 0.0),
        CellValue::Empty => Ok(false),
        CellValue::Text(s) if s.eq_ignore_ascii_case("TRUE") => Ok(true),
        CellValue::Text(s) if s.eq_ignore_ascii_case("FALSE") => Ok(false),
        _ => Err(EvalOutcome::err(
            FormulaErrorKind::Value,
            "expected boolean expression",
        )),
    }
}

fn apply_binary_arith(a: EvalOutcome, b: EvalOutcome, op: &Token) -> EvalOutcome {
    if a.error_kind.is_some() {
        return a;
    }
    if b.error_kind.is_some() {
        return b;
    }
    let (x, y) = match (coerce_num(&a.value), coerce_num(&b.value)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    match op {
        Token::Plus => EvalOutcome::ok(CellValue::Number(x + y)),
        Token::Minus => EvalOutcome::ok(CellValue::Number(x - y)),
        Token::Star => EvalOutcome::ok(CellValue::Number(x * y)),
        Token::Slash => {
            if y == 0.0 {
                EvalOutcome::err(FormulaErrorKind::DivZero, "division by zero")
            } else {
                EvalOutcome::ok(CellValue::Number(x / y))
            }
        }
        Token::Caret => {
            let res = x.powf(y);
            match res.is_finite() {
                true => EvalOutcome::ok(CellValue::Number(res)),
                false => EvalOutcome::err(FormulaErrorKind::Num, "numeric overflow in power"),
            }
        }
        _ => EvalOutcome::err(FormulaErrorKind::Syntax, "unsupported arithmetic operator"),
    }
}

fn compare_values(a: &CellValue, b: &CellValue, op: &Token) -> bool {
    let ord = match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => {
            if (x - y).abs() <= 1e-11 {
                std::cmp::Ordering::Equal
            } else {
                x.total_cmp(y)
            }
        }
        (CellValue::Empty, CellValue::Number(y)) => 0.0_f64.total_cmp(y),
        (CellValue::Number(x), CellValue::Empty) => x.total_cmp(&0.0),
        (CellValue::Empty, CellValue::Empty) => std::cmp::Ordering::Equal,
        (CellValue::Bool(x), CellValue::Bool(y)) => x.cmp(y),
        _ => a
            .display_string()
            .to_ascii_lowercase()
            .cmp(&b.display_string().to_ascii_lowercase()),
    };
    match op {
        Token::Eq => ord == std::cmp::Ordering::Equal,
        Token::Ne => ord != std::cmp::Ordering::Equal,
        Token::Lt => ord == std::cmp::Ordering::Less,
        Token::Le => ord != std::cmp::Ordering::Greater,
        Token::Gt => ord == std::cmp::Ordering::Greater,
        Token::Ge => ord != std::cmp::Ordering::Less,
        _ => false,
    }
}

fn matches_criteria(cell: &CellValue, criteria: &CellValue) -> bool {
    const CRITERIA_PREFIXES: &[(&str, Token)] = &[
        (">=", Token::Ge),
        ("<=", Token::Le),
        ("<>", Token::Ne),
        (">", Token::Gt),
        ("<", Token::Lt),
        ("=", Token::Eq),
    ];

    if let CellValue::Text(spec) = criteria {
        let s = spec.trim();
        let parsed_op = CRITERIA_PREFIXES
            .iter()
            .find_map(|(pfx, tok)| s.strip_prefix(pfx).map(|r| (tok.clone(), r.trim())));
        let (op, rhs_str) = match parsed_op {
            Some(pair) => pair,
            None => {
                if s.contains('*') || s.contains('?') {
                    return match cell {
                        CellValue::Text(t) => wildcard_match_ci(t, s),
                        CellValue::Empty => wildcard_match_ci("", s),
                        _ => wildcard_match_ci(&cell.display_string(), s),
                    };
                }
                if let Ok(n) = s.parse::<f64>() {
                    return matches!(cell, CellValue::Number(x) if (x - n).abs() <= 1e-11);
                }
                return compare_values(cell, criteria, &Token::Eq);
            }
        };

        if let Ok(n) = rhs_str.parse::<f64>() {
            // Excel relational criteria against numbers ONLY match numeric cells (never text headers!).
            return match op {
                Token::Ne => match cell {
                    CellValue::Number(x) => (x - n).abs() > 1e-11,
                    _ => true,
                },
                _ => match cell {
                    CellValue::Number(x) => compare_values(&CellValue::Number(*x), &CellValue::Number(n), &op),
                    _ => false,
                },
            };
        }

        if (op == Token::Eq || op == Token::Ne) && (rhs_str.contains('*') || rhs_str.contains('?')) {
            let matched = wildcard_match_ci(&cell.display_string(), rhs_str);
            return if op == Token::Ne { !matched } else { matched };
        }
        return compare_values(cell, &CellValue::Text(rhs_str.to_string()), &op);
    }
    compare_values(cell, criteria, &Token::Eq)
}

/// Deterministic zero-regex O(N*M) case-insensitive Excel wildcard matcher (`*` and `?`).
fn wildcard_match_ci(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[allow(dead_code)]
pub(crate) fn _format_a1_ref(row: u32, col: u16) -> String {
    format_a1(row, col)
}
