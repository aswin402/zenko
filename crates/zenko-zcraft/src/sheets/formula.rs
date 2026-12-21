//! Pure-Rust recursive-descent Excel formula evaluator & deterministic dependency-graph
//! cycle / error linter (`#DIV/0!`, `#REF!`, `#NAME?`, `#VALUE!`, `#N/A`, `#NUM!`, `#CYCLE!`).
//!
//! Zero regex, zero `.unwrap()`, zero external crates. Supports 35+ Excel functions including
//! financial (`NPV`, `IRR`, `PMT`, `FV`, `PV`), lookup (`VLOOKUP`, `HLOOKUP`, `XLOOKUP`,
//! `INDEX`, `MATCH`), conditional aggregation (`SUMIF`, `COUNTIF`, `AVERAGEIF`), logic
//! (`IF`, `IFS`, `AND`, `OR`, `NOT`, `IFERROR`), aggregation (`SUM`, `AVERAGE`, `MIN`, `MAX`,
//! `COUNT`, `COUNTA`, `MEDIAN`, `PRODUCT`, `STDEV`), math (`ROUND`, `ABS`, `SQRT`, `POWER`, `MOD`),
//! and text (`LEN`, `LOWER`, `UPPER`, `TRIM`, `LEFT`, `RIGHT`, `MID`, `CONCAT`).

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
        wb,
        sheet_idx: key.0,
        memo,
        visiting,
        stack,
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
    wb: &'a WorkbookModel,
    sheet_idx: usize,
    memo: &'a mut HashMap<CellKey, EvalOutcome>,
    visiting: &'a mut HashSet<CellKey>,
    stack: &'a mut Vec<CellKey>,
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
        self.parse_comparison()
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
        let lhs = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let rhs = self.parse_power()?;
            return Ok(ExprVal::Scalar(apply_binary_arith(
                lhs.into_scalar(),
                rhs.into_scalar(),
                &Token::Caret,
            )));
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
                let n = coerce_num(&inner.value)?;
                Ok(ExprVal::Scalar(EvalOutcome::ok(CellValue::Number(-n))))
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
                let target_sheet = self.resolve_sheet_index(&sheet_name)?;
                self.parse_cell_or_range_on_sheet(target_sheet)
            }
            Token::Ident(ident) => {
                // Function call: `IDENT(...)`
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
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
                    let target_sheet = self.resolve_sheet_index(&ident)?;
                    return self.parse_cell_or_range_on_sheet(target_sheet);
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

                Err(EvalOutcome::err(
                    FormulaErrorKind::Name,
                    format!("unknown identifier `{ident}`"),
                ))
            }
            other => Err(EvalOutcome::err(
                FormulaErrorKind::Syntax,
                format!("unexpected token `{other:?}`"),
            )),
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
                    if u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1) > 100_000 {
                        return Err(EvalOutcome::err(
                            FormulaErrorKind::Num,
                            "range exceeds 100,000 cell evaluation cap",
                        ));
                    }
                    for r in r0..=r1 {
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
    if let CellValue::Text(spec) = criteria {
        let s = spec.trim();
        let (op, rhs_str) = if let Some(r) = s.strip_prefix(">=") {
            (Token::Ge, r.trim())
        } else if let Some(r) = s.strip_prefix("<=") {
            (Token::Le, r.trim())
        } else if let Some(r) = s.strip_prefix("<>") {
            (Token::Ne, r.trim())
        } else if let Some(r) = s.strip_prefix('>') {
            (Token::Gt, r.trim())
        } else if let Some(r) = s.strip_prefix('<') {
            (Token::Lt, r.trim())
        } else if let Some(r) = s.strip_prefix('=') {
            (Token::Eq, r.trim())
        } else {
            return compare_values(cell, criteria, &Token::Eq);
        };
        let rhs = match rhs_str.parse::<f64>() {
            Ok(n) => CellValue::Number(n),
            Err(_) => CellValue::Text(rhs_str.to_string()),
        };
        return compare_values(cell, &rhs, &op);
    }
    compare_values(cell, criteria, &Token::Eq)
}

#[allow(dead_code)]
pub(crate) fn _format_a1_ref(row: u32, col: u16) -> String {
    format_a1(row, col)
}
