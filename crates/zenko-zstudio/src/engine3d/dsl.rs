//! `ZStudio-Pipe`: Pure-Rust Zero-Regex Parametric 3D Modeling & Animation DSL Compiler.
//!
//! Inspired by `Sculta-Pipe` (`sculta-lang`), cutting LLM 3D authoring output by 5x-15x while
//! compiling directly into Zenko's native `Scene3DSpec` (full PBR/IBL, PathTrace, CSG, rigged
//! `pivot` + `keyframes` + `part_animations`, and glTF 2.0 `animations[]`).
//!
//! Zero regex, zero `.unwrap()` in production, bounded tokens/depth/steps/loops:
//! ```text
//! # Compact parametric assembly example
//! _wing = [[0.06,-0.2],[1.4,-0.1],[2.9,1.8],[1.2,1.6]]
//! forewing = extrude(_wing, 0.08) | mat(color="#e65c19", rough=0.45) | pivot(0.06,0.2,0.04) | sway(0,48,0, freq=4.2) | mirror("x")
//! body = capsule(0.14, 0.9) | rot(90,0,0) | mat(color="#1a1216", rough=0.6)
//! env("studio")
//! ```

use super::cad_ops::{DeformKind3D, MeshOp3D, SemanticSelector3D};
use super::constants::{
    DEFAULT_PARAMETRIC_U_STEPS, DEFAULT_PARAMETRIC_V_STEPS, DEFAULT_UV_PAINT_DIM,
    MAX_DSL_AST_DEPTH, MAX_DSL_EVAL_STEPS, MAX_DSL_LOOP_ITEMS, MAX_DSL_MACRO_DEPTH,
    MAX_DSL_SOURCE_BYTES, MAX_DSL_TOKENS, MAX_PARAMETRIC_SURFACE_STEPS,
    MIN_PARAMETRIC_SURFACE_STEPS,
};
use super::environment::{Environment3DSpec, EnvironmentPreset3D};
use super::math::Vec3;
use super::organic::{UvPaintLayer, UvPaintSpec, build_parametric_grid_mesh};
use super::rigging::{
    AnimationClip3D, Bone3D, IkChain3D, KeyframeInterpolation3D, MixerAction3D, MorphTarget3D,
    Skeleton3D,
};
use super::scene_extras::{ClippingPlane3D, Decal3D, LodLevel3D, PointShape3D, ScatterConfig3D};
use super::sdf::{BooleanOp3D, SdfNode3D};
use super::texture_stack::{
    DecalStampShape, HeightBlendMode, MaskCombineMode, ProjectionMode3D, SmartMaskOp,
    SymmetryMode3D, TextureLayer3D, TextureLayerKind, TextureStackSpec,
};
use super::{
    Axis3D, Camera3DSpec, Easing3D, Export3DFormat, Fog3DSpec, Keyframe3D, Light3D,
    LinearPattern3D, LoopMode3D, Material3D, Object3D, PartAnimation3D, PartGroup3D,
    PartMatchMode3D, PostFx3D, Primitive3D, ProceduralTexture3D, RadialPattern3D, Scene3DSpec,
    ShadingMode3D, ToneMapping3D, UvTransform2D, ViewPreset3D, flatten_object_aabb_t0,
};
use crate::error::{ZStudioError, ZStudioResult};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

/// CSG boolean pipe stages whose named geometry operands are consumed into the resulting solid
/// rather than remaining as separate overlapping scene parts (prevents Z-fighting & plugged holes).
const CSG_CONSUMING_STAGES: &[&str] = &["union", "cut", "sub", "subtract", "intersect"];

fn expr_pipe_root_var(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Var(name) => Some(name.as_str()),
        Expr::Pipe { lhs, .. } => expr_pipe_root_var(lhs),
        _ => None,
    }
}

// ============================================================================
// Deterministic Byte-Level Lexer (Zero Regex)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum TokKind {
    Ident(String),
    Num(f64),
    Str(String),
    Pipe,
    Eq,
    Comma,
    Colon,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Newline,
    Semi,
    KwDef,
    KwFor,
    KwIn,
    KwTrue,
    KwFalse,
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokKind,
    line: usize,
}

fn lex_dsl(src: &str) -> ZStudioResult<Vec<Token>> {
    if src.len() > MAX_DSL_SOURCE_BYTES {
        return Err(ZStudioError::invalid_arg(
            format!("3D DSL script exceeds {MAX_DSL_SOURCE_BYTES} byte limit"),
            "Keep `script` concise using `def` macros and list comprehensions.",
        ));
    }
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut out = Vec::with_capacity(256);

    while i < len {
        if out.len() >= MAX_DSL_TOKENS {
            return Err(ZStudioError::invalid_arg(
                format!("3D DSL exceeded {MAX_DSL_TOKENS} tokens"),
                "Use loops or `def` macros instead of repeating tokens.",
            ));
        }
        let b = bytes[i];
        match b {
            b' ' | b'\t' | b'\r' => {
                i += 1;
            }
            b'\n' => {
                if paren_depth == 0 && bracket_depth == 0 {
                    out.push(Token {
                        kind: TokKind::Newline,
                        line,
                    });
                }
                line += 1;
                i += 1;
            }
            b'#' => {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'|' => {
                out.push(Token { kind: TokKind::Pipe, line });
                i += 1;
            }
            b'=' => {
                out.push(Token { kind: TokKind::Eq, line });
                i += 1;
            }
            b',' => {
                out.push(Token { kind: TokKind::Comma, line });
                i += 1;
            }
            b':' => {
                out.push(Token { kind: TokKind::Colon, line });
                i += 1;
            }
            b';' => {
                out.push(Token { kind: TokKind::Semi, line });
                i += 1;
            }
            b'(' => {
                paren_depth += 1;
                out.push(Token { kind: TokKind::LParen, line });
                i += 1;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                out.push(Token { kind: TokKind::RParen, line });
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                out.push(Token { kind: TokKind::LBracket, line });
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                out.push(Token { kind: TokKind::RBracket, line });
                i += 1;
            }
            b'+' => {
                out.push(Token { kind: TokKind::Plus, line });
                i += 1;
            }
            b'-' => {
                out.push(Token { kind: TokKind::Minus, line });
                i += 1;
            }
            b'*' => {
                out.push(Token { kind: TokKind::Star, line });
                i += 1;
            }
            b'/' => {
                out.push(Token { kind: TokKind::Slash, line });
                i += 1;
            }
            b'%' => {
                out.push(Token { kind: TokKind::Percent, line });
                i += 1;
            }
            b'"' | b'\'' => {
                let quote = b;
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < len {
                    let c = bytes[i];
                    if c == b'\\' && i + 1 < len {
                        let esc = bytes[i + 1];
                        match esc {
                            b'n' => {
                                s.push('\n');
                                i += 2;
                            }
                            b't' => {
                                s.push('\t');
                                i += 2;
                            }
                            b'\\' => {
                                s.push('\\');
                                i += 2;
                            }
                            b'"' => {
                                s.push('"');
                                i += 2;
                            }
                            b'\'' => {
                                s.push('\'');
                                i += 2;
                            }
                            _ => {
                                if let Some(ch) = src[i + 1..].chars().next() {
                                    s.push(ch);
                                    i += 1 + ch.len_utf8();
                                } else {
                                    i += 1;
                                }
                            }
                        }
                        continue;
                    }
                    if c == quote {
                        i += 1;
                        closed = true;
                        break;
                    }
                    if c == b'\n' {
                        line += 1;
                    }
                    if let Some(ch) = src[i..].chars().next() {
                        s.push(ch);
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if !closed {
                    return Err(ZStudioError::invalid_arg(
                        format!("DSL syntax error at line {line}: unterminated string literal"),
                        "Close all string quotes in `script`.",
                    ));
                }
                out.push(Token {
                    kind: TokKind::Str(s),
                    line,
                });
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut saw_dot = b == b'.';
                i += 1;
                while i < len {
                    let c = bytes[i];
                    if c.is_ascii_digit() {
                        i += 1;
                    } else if c == b'.' && !saw_dot {
                        saw_dot = true;
                        i += 1;
                    } else if (c == b'e' || c == b'E') && i + 1 < len {
                        i += 1;
                        if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                let raw = &src[start..i];
                let val = raw.parse::<f64>().map_err(|_| {
                    ZStudioError::invalid_arg(
                        format!("DSL syntax error at line {line}: invalid number `{raw}`"),
                        "Check numeric literals in `script`.",
                    )
                })?;
                out.push(Token {
                    kind: TokKind::Num(val),
                    line,
                });
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                i += 1;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
                {
                    // Allow hyphen inside identifiers ONLY if not acting as minus operator:
                    // keep `-` strictly as operator so `a-b` parses as subtraction!
                    if bytes[i] == b'-' {
                        break;
                    }
                    i += 1;
                }
                let word = &src[start..i];
                let kind = match word {
                    "def" => TokKind::KwDef,
                    "for" => TokKind::KwFor,
                    "in" => TokKind::KwIn,
                    "true" | "True" => TokKind::KwTrue,
                    "false" | "False" => TokKind::KwFalse,
                    _ => TokKind::Ident(word.to_string()),
                };
                out.push(Token { kind, line });
            }
            other => {
                return Err(ZStudioError::invalid_arg(
                    format!(
                        "DSL syntax error at line {line}: unexpected character `{}`",
                        other as char
                    ),
                    "Use standard ZStudio-Pipe syntax (`box(1,1,1) | at(0,1,0) | mat(color=\"#ea5829\")`).",
                ));
            }
        }
    }

    out.push(Token {
        kind: TokKind::Eof,
        line,
    });
    Ok(out)
}

// ============================================================================
// AST & Recursive-Descent Parser
// ============================================================================

#[derive(Debug, Clone)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone)]
enum Arg {
    Pos(Expr),
    Kw(String, Expr),
}

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Var(String),
    UnaryNeg(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    List(Vec<Expr>),
    ListComp {
        elem: Box<Expr>,
        var: String,
        iter_expr: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Arg>,
    },
    Pipe {
        lhs: Box<Expr>,
        stage_name: String,
        args: Vec<Arg>,
    },
}

#[derive(Debug, Clone)]
enum Stmt {
    Def {
        name: String,
        params: Vec<(String, Option<Expr>)>,
        body: Expr,
    },
    Assign {
        name: String,
        expr: Expr,
    },
    Expr(Expr),
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| &self.tokens[self.tokens.len().saturating_sub(1)])
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_seps(&mut self) {
        while matches!(self.peek().kind, TokKind::Newline | TokKind::Semi) {
            self.bump();
        }
    }

    fn expect(&mut self, expected: &TokKind, desc: &str) -> ZStudioResult<()> {
        if &self.peek().kind == expected {
            self.bump();
            Ok(())
        } else {
            Err(ZStudioError::invalid_arg(
                format!(
                    "DSL syntax error at line {}: expected {desc}, found {:?}",
                    self.peek().line,
                    self.peek().kind
                ),
                "Check parentheses, commas, and pipe syntax in `script`.",
            ))
        }
    }

    fn parse_program(&mut self) -> ZStudioResult<Vec<Stmt>> {
        let mut stmts = Vec::new();
        self.skip_seps();
        while !matches!(self.peek().kind, TokKind::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_seps();
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> ZStudioResult<Stmt> {
        match self.peek().kind.clone() {
            TokKind::KwDef => {
                self.bump();
                let name = match self.bump().kind {
                    TokKind::Ident(s) => s,
                    other => {
                        return Err(ZStudioError::invalid_arg(
                            format!("expected macro name after `def`, found {other:?}"),
                            "Syntax: `def my_part(w, h=1.0): box(w, h, 0.5)`",
                        ));
                    }
                };
                self.expect(&TokKind::LParen, "`(` after macro name")?;
                let mut params = Vec::new();
                while !matches!(self.peek().kind, TokKind::RParen | TokKind::Eof) {
                    let pname = match self.bump().kind {
                        TokKind::Ident(s) => s,
                        other => {
                            return Err(ZStudioError::invalid_arg(
                                format!("expected parameter name in `def {name}`, found {other:?}"),
                                "Macro parameters must be identifiers.",
                            ));
                        }
                    };
                    let default_val = if matches!(self.peek().kind, TokKind::Eq) {
                        self.bump();
                        Some(self.parse_expr(0)?)
                    } else {
                        None
                    };
                    params.push((pname, default_val));
                    if matches!(self.peek().kind, TokKind::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(&TokKind::RParen, "`)` after macro parameters")?;
                self.expect(&TokKind::Colon, "`:` after macro signature")?;
                self.skip_seps();
                let body = self.parse_expr(0)?;
                Ok(Stmt::Def { name, params, body })
            }
            TokKind::Ident(name)
                if self
                    .peek_next()
                    .is_some_and(|n| matches!(n.kind, TokKind::Eq)) =>
            {
                self.bump();
                self.bump(); // '='
                let expr = self.parse_expr(0)?;
                Ok(Stmt::Assign { name, expr })
            }
            _ => Ok(Stmt::Expr(self.parse_expr(0)?)),
        }
    }

    fn parse_expr(&mut self, depth: usize) -> ZStudioResult<Expr> {
        if depth > MAX_DSL_AST_DEPTH {
            return Err(ZStudioError::invalid_arg(
                "DSL expression nesting too deep",
                "Break nested expressions into `_tmp = ...` intermediate bindings.",
            ));
        }
        self.parse_pipe(depth + 1)
    }

    fn parse_pipe(&mut self, depth: usize) -> ZStudioResult<Expr> {
        let mut lhs = self.parse_add(depth + 1)?;
        loop {
            // Support multi-line fluent pipe chains (`box(...) \n  | cut(...) \n  | mat(...)`)
            let mut look = self.pos;
            while look < self.tokens.len() && matches!(self.tokens[look].kind, TokKind::Newline) {
                look += 1;
            }
            if look < self.tokens.len() && matches!(self.tokens[look].kind, TokKind::Pipe) {
                self.pos = look + 1;
            } else {
                break;
            }
            let stage_name = match self.bump().kind {
                TokKind::Ident(s) => s,
                other => {
                    return Err(ZStudioError::invalid_arg(
                        format!(
                            "DSL line {}: expected stage name after `|`, found {other:?}",
                            self.peek().line
                        ),
                        "Example: `box(1,1,1) | at(0,1,0) | mat(color=\"#ea5829\")`",
                    ));
                }
            };
            let args = if matches!(self.peek().kind, TokKind::LParen) {
                self.parse_call_args(depth + 1)?
            } else {
                Vec::new()
            };
            lhs = Expr::Pipe {
                lhs: Box::new(lhs),
                stage_name,
                args,
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self, depth: usize) -> ZStudioResult<Expr> {
        let mut lhs = self.parse_mul(depth + 1)?;
        loop {
            let op = match self.peek().kind {
                TokKind::Plus => BinOp::Add,
                TokKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul(depth + 1)?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self, depth: usize) -> ZStudioResult<Expr> {
        let mut lhs = self.parse_unary(depth + 1)?;
        loop {
            let op = match self.peek().kind {
                TokKind::Star => BinOp::Mul,
                TokKind::Slash => BinOp::Div,
                TokKind::Percent => BinOp::Rem,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_unary(depth + 1)?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, depth: usize) -> ZStudioResult<Expr> {
        match self.peek().kind {
            TokKind::Minus => {
                self.bump();
                Ok(Expr::UnaryNeg(Box::new(self.parse_unary(depth + 1)?)))
            }
            TokKind::Plus => {
                self.bump();
                self.parse_unary(depth + 1)
            }
            _ => self.parse_primary(depth + 1),
        }
    }

    fn parse_call_args(&mut self, depth: usize) -> ZStudioResult<Vec<Arg>> {
        self.expect(&TokKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !matches!(self.peek().kind, TokKind::RParen | TokKind::Eof) {
            let arg = match (self.peek().kind.clone(), self.peek_next().map(|t| &t.kind)) {
                (TokKind::Ident(k), Some(TokKind::Eq)) => {
                    self.bump();
                    self.bump();
                    Arg::Kw(k, self.parse_expr(depth + 1)?)
                }
                _ => Arg::Pos(self.parse_expr(depth + 1)?),
            };
            args.push(arg);
            if matches!(self.peek().kind, TokKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(&TokKind::RParen, "`)`")?;
        Ok(args)
    }

    fn parse_primary(&mut self, depth: usize) -> ZStudioResult<Expr> {
        let tok = self.bump();
        match tok.kind {
            TokKind::Num(v) => Ok(Expr::Num(v)),
            TokKind::Str(s) => Ok(Expr::Str(s)),
            TokKind::KwTrue => Ok(Expr::Bool(true)),
            TokKind::KwFalse => Ok(Expr::Bool(false)),
            TokKind::Ident(name) => {
                if matches!(self.peek().kind, TokKind::LParen) {
                    let args = self.parse_call_args(depth + 1)?;
                    Ok(Expr::Call { name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            TokKind::LParen => {
                if matches!(self.peek().kind, TokKind::RParen) {
                    self.bump();
                    return Ok(Expr::List(Vec::new()));
                }
                let first = self.parse_expr(depth + 1)?;
                if matches!(self.peek().kind, TokKind::Comma) {
                    let mut items = vec![first];
                    while matches!(self.peek().kind, TokKind::Comma) {
                        self.bump();
                        if matches!(self.peek().kind, TokKind::RParen) {
                            break;
                        }
                        items.push(self.parse_expr(depth + 1)?);
                    }
                    self.expect(&TokKind::RParen, "`)` closing tuple")?;
                    Ok(Expr::List(items))
                } else {
                    self.expect(&TokKind::RParen, "`)`")?;
                    Ok(first)
                }
            }
            TokKind::LBracket => {
                if matches!(self.peek().kind, TokKind::RBracket) {
                    self.bump();
                    return Ok(Expr::List(Vec::new()));
                }
                let first = self.parse_expr(depth + 1)?;
                if matches!(self.peek().kind, TokKind::KwFor) {
                    self.bump();
                    let var = match self.bump().kind {
                        TokKind::Ident(s) => s,
                        other => {
                            return Err(ZStudioError::invalid_arg(
                                format!("expected loop variable after `for`, found {other:?}"),
                                "Syntax: `[expr for i in range(6)]`",
                            ));
                        }
                    };
                    self.expect(&TokKind::KwIn, "`in` in list comprehension")?;
                    let iter_expr = self.parse_expr(depth + 1)?;
                    self.expect(&TokKind::RBracket, "`]` closing list comprehension")?;
                    return Ok(Expr::ListComp {
                        elem: Box::new(first),
                        var,
                        iter_expr: Box::new(iter_expr),
                    });
                }
                let mut items = vec![first];
                while matches!(self.peek().kind, TokKind::Comma) {
                    self.bump();
                    if matches!(self.peek().kind, TokKind::RBracket) {
                        break;
                    }
                    items.push(self.parse_expr(depth + 1)?);
                }
                self.expect(&TokKind::RBracket, "`]` closing list")?;
                Ok(Expr::List(items))
            }
            other => Err(ZStudioError::invalid_arg(
                format!(
                    "DSL syntax error at line {}: unexpected token {other:?}",
                    tok.line
                ),
                "Expected a literal, identifier, primitive call, or `[...]` list.",
            )),
        }
    }
}

// ============================================================================
// Evaluator -> `CompiledDsl3D` (Directly Compiles into `Scene3DSpec`)
// ============================================================================

#[derive(Debug, Clone)]
enum DslVal {
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<DslVal>),
    Obj(Box<Object3D>),
    Mat(Box<Material3D>),
    Unit,
}

impl DslVal {
    fn as_mat(&self) -> Option<&Material3D> {
        match self {
            Self::Mat(m) => Some(m.as_ref()),
            _ => None,
        }
    }
    fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Num(n) => Some(*n as f32),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Num(n) => Some(*n != 0.0),
            _ => None,
        }
    }

    fn as_vec2(&self) -> Option<[f32; 2]> {
        match self {
            Self::List(v) if v.len() >= 2 => Some([v[0].as_f32()?, v[1].as_f32()?]),
            _ => None,
        }
    }

    fn as_vec3(&self) -> Option<[f32; 3]> {
        match self {
            Self::List(v) if v.len() >= 3 => {
                Some([v[0].as_f32()?, v[1].as_f32()?, v[2].as_f32()?])
            }
            Self::Num(n) => {
                let s = *n as f32;
                Some([s, s, s])
            }
            _ => None,
        }
    }

    fn as_obj(&self) -> Option<&Object3D> {
        match self {
            Self::Obj(o) => Some(o.as_ref()),
            _ => None,
        }
    }

    fn collect_objects(&self, out: &mut Vec<Object3D>) {
        match self {
            Self::Obj(o) => out.push((**o).clone()),
            Self::List(items) => {
                for item in items {
                    item.collect_objects(out);
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
struct MacroDef {
    params: Vec<(String, Option<Expr>)>,
    body: Expr,
}

#[derive(Debug, Clone)]
pub struct CompiledDsl3D {
    pub named_parts: BTreeMap<String, Object3D>,
    pub anonymous_parts: Vec<Object3D>,
    pub part_animations: Vec<PartAnimation3D>,
    pub part_groups: Vec<PartGroup3D>,
    pub skeletons: Vec<Skeleton3D>,
    pub clips: Vec<AnimationClip3D>,
    pub mixer_actions: Vec<MixerAction3D>,
    pub clipping_planes: Vec<ClippingPlane3D>,
    pub decals: Vec<Decal3D>,
    pub camera: Option<Camera3DSpec>,
    pub view: Option<ViewPreset3D>,
    pub shading: Option<ShadingMode3D>,
    pub environment: Option<Environment3DSpec>,
    pub lights: Vec<Light3D>,
    pub fog: Option<Fog3DSpec>,
    pub background_top: Option<String>,
    pub background_bottom: Option<String>,
    pub ground_grid: Option<bool>,
    pub shadow_catcher_ground: Option<bool>,
    pub post: Option<PostFx3D>,
}

impl CompiledDsl3D {
    pub fn into_scene_spec(self, mut base: Scene3DSpec) -> Scene3DSpec {
        for (name, mut obj) in self.named_parts {
            if obj.id.is_none() {
                obj.id = Some(name);
            }
            base.objects.push(obj);
        }
        base.objects.extend(self.anonymous_parts);
        base.part_animations.extend(self.part_animations);
        base.part_groups.extend(self.part_groups);
        base.skeletons.extend(self.skeletons);
        base.clips.extend(self.clips);
        base.mixer_actions.extend(self.mixer_actions);
        base.clipping_planes.extend(self.clipping_planes);
        base.decals.extend(self.decals);
        if let Some(c) = self.camera {
            base.camera = c;
        }
        if let Some(v) = self.view {
            base.view = v;
        }
        if let Some(s) = self.shading {
            base.shading = s;
        }
        if let Some(e) = self.environment {
            base.environment = e;
        }
        if !self.lights.is_empty() {
            base.lights.extend(self.lights);
        }
        if let Some(f) = self.fog {
            base.fog = Some(f);
        }
        if let Some(bt) = self.background_top {
            base.background_top = Some(bt);
        }
        if let Some(bb) = self.background_bottom {
            base.background_bottom = Some(bb);
        }
        if let Some(g) = self.ground_grid {
            base.ground_grid = g;
        }
        if let Some(sc) = self.shadow_catcher_ground {
            base.shadow_catcher_ground = sc;
        }
        if let Some(p) = self.post {
            base.post = p;
        }
        base
    }
}

struct EvalCtx {
    vars: BTreeMap<String, DslVal>,
    macros: BTreeMap<String, MacroDef>,
    named_parts: BTreeMap<String, Object3D>,
    consumed_named_parts: BTreeSet<String>,
    anonymous_parts: Vec<Object3D>,
    part_animations: Vec<PartAnimation3D>,
    part_groups: Vec<PartGroup3D>,
    skeletons: Vec<Skeleton3D>,
    clips: Vec<AnimationClip3D>,
    mixer_actions: Vec<MixerAction3D>,
    clipping_planes: Vec<ClippingPlane3D>,
    decals: Vec<Decal3D>,
    camera: Option<Camera3DSpec>,
    view: Option<ViewPreset3D>,
    shading: Option<ShadingMode3D>,
    environment: Option<Environment3DSpec>,
    lights: Vec<Light3D>,
    fog: Option<Fog3DSpec>,
    background_top: Option<String>,
    background_bottom: Option<String>,
    ground_grid: Option<bool>,
    shadow_catcher_ground: Option<bool>,
    post: Option<PostFx3D>,
    steps: usize,
    macro_depth: usize,
}

impl EvalCtx {
    fn new(seed_parts: &BTreeMap<String, Object3D>) -> Self {
        let mut vars = BTreeMap::new();
        vars.insert("pi".into(), DslVal::Num(PI));
        vars.insert("tau".into(), DslVal::Num(TAU));
        for (name, obj) in seed_parts {
            vars.insert(name.clone(), DslVal::Obj(Box::new(obj.clone())));
        }
        Self {
            vars,
            macros: BTreeMap::new(),
            named_parts: BTreeMap::new(),
            consumed_named_parts: BTreeSet::new(),
            anonymous_parts: Vec::new(),
            part_animations: Vec::new(),
            part_groups: Vec::new(),
            skeletons: Vec::new(),
            clips: Vec::new(),
            mixer_actions: Vec::new(),
            clipping_planes: Vec::new(),
            decals: Vec::new(),
            camera: None,
            view: None,
            shading: None,
            environment: None,
            lights: Vec::new(),
            fog: None,
            background_top: None,
            background_bottom: None,
            ground_grid: None,
            shadow_catcher_ground: None,
            post: None,
            steps: 0,
            macro_depth: 0,
        }
    }

    fn tick(&mut self) -> ZStudioResult<()> {
        self.steps += 1;
        if self.steps > MAX_DSL_EVAL_STEPS {
            return Err(ZStudioError::SceneLimit {
                message: format!("3D DSL exceeded {MAX_DSL_EVAL_STEPS} evaluation steps"),
            });
        }
        Ok(())
    }

    fn eval_args(&mut self, args: &[Arg]) -> ZStudioResult<(Vec<DslVal>, BTreeMap<String, DslVal>)> {
        let mut pos = Vec::with_capacity(args.len());
        let mut kw = BTreeMap::new();
        for a in args {
            match a {
                Arg::Pos(e) => pos.push(self.eval_expr(e)?),
                Arg::Kw(k, e) => {
                    kw.insert(k.clone(), self.eval_expr(e)?);
                }
            }
        }
        Ok((pos, kw))
    }

    fn eval_expr(&mut self, expr: &Expr) -> ZStudioResult<DslVal> {
        self.tick()?;
        match expr {
            Expr::Num(n) => Ok(DslVal::Num(*n)),
            Expr::Str(s) => Ok(DslVal::Str(s.clone())),
            Expr::Bool(b) => Ok(DslVal::Bool(*b)),
            Expr::Var(name) => self.vars.get(name).cloned().ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("undefined 3D DSL variable `{name}`"),
                    "Define variables before use or check spelling.",
                )
            }),
            Expr::UnaryNeg(inner) => match self.eval_expr(inner)? {
                DslVal::Num(n) => Ok(DslVal::Num(-n)),
                other => Err(ZStudioError::invalid_arg(
                    format!("cannot negate value {other:?}"),
                    "Unary `-` applies only to numbers.",
                )),
            },
            Expr::Binary { op, lhs, rhs } => {
                let lv = self.eval_expr(lhs)?;
                let rv = self.eval_expr(rhs)?;
                match (op, lv, rv) {
                    (BinOp::Add, DslVal::Num(a), DslVal::Num(b)) => Ok(DslVal::Num(a + b)),
                    (BinOp::Sub, DslVal::Num(a), DslVal::Num(b)) => Ok(DslVal::Num(a - b)),
                    (BinOp::Mul, DslVal::Num(a), DslVal::Num(b)) => Ok(DslVal::Num(a * b)),
                    (BinOp::Div, DslVal::Num(a), DslVal::Num(b)) => {
                        if b.abs() < 1e-12 {
                            return Err(ZStudioError::invalid_arg(
                                "division by zero in 3D DSL",
                                "Guard denominators against 0.",
                            ));
                        }
                        Ok(DslVal::Num(a / b))
                    }
                    (BinOp::Rem, DslVal::Num(a), DslVal::Num(b)) => {
                        if b.abs() < 1e-12 {
                            return Err(ZStudioError::invalid_arg(
                                "modulo by zero in 3D DSL",
                                "Guard modulo divisor against 0.",
                            ));
                        }
                        Ok(DslVal::Num(a % b))
                    }
                    (BinOp::Add, DslVal::List(mut a), DslVal::List(b)) => {
                        a.extend(b);
                        Ok(DslVal::List(a))
                    }
                    (BinOp::Add, DslVal::Str(a), DslVal::Str(b)) => {
                        Ok(DslVal::Str(format!("{a}{b}")))
                    }
                    _ => Err(ZStudioError::invalid_arg(
                        "incompatible operand types in binary expression",
                        "Arithmetic operators apply to numbers; `+` also concatenates lists/strings.",
                    )),
                }
            }
            Expr::List(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(DslVal::List(out))
            }
            Expr::ListComp {
                elem,
                var,
                iter_expr,
            } => {
                let seq = match self.eval_expr(iter_expr)? {
                    DslVal::List(v) => v,
                    _ => {
                        return Err(ZStudioError::invalid_arg(
                            "list comprehension iterator must be a list or `range(...)`",
                            "Example: `[box(0.2,0.2,0.2) | at(i,0,0) for i in range(5)]`",
                        ));
                    }
                };
                if seq.len() > MAX_DSL_LOOP_ITEMS {
                    return Err(ZStudioError::SceneLimit {
                        message: format!(
                            "list comprehension length {} exceeds limit {MAX_DSL_LOOP_ITEMS}",
                            seq.len()
                        ),
                    });
                }
                let saved = self.vars.get(var).cloned();
                let mut out = Vec::with_capacity(seq.len());
                for val in seq {
                    self.vars.insert(var.clone(), val);
                    out.push(self.eval_expr(elem)?);
                }
                match saved {
                    Some(prev) => {
                        self.vars.insert(var.clone(), prev);
                    }
                    None => {
                        self.vars.remove(var);
                    }
                }
                Ok(DslVal::List(out))
            }
            Expr::Call { name, args } => {
                let (pos, kw) = self.eval_args(args)?;
                self.eval_call(name, None, &pos, &kw)
            }
            Expr::Pipe {
                lhs,
                stage_name,
                args,
            } => {
                if CSG_CONSUMING_STAGES.contains(&stage_name.as_str()) {
                    if let Some(lhs_var) = expr_pipe_root_var(lhs) {
                        self.consumed_named_parts.insert(lhs_var.to_string());
                    }
                    if let Some(first_arg) = args.first() {
                        let arg_expr = match first_arg {
                            Arg::Pos(e) | Arg::Kw(_, e) => e,
                        };
                        if let Some(rhs_var) = expr_pipe_root_var(arg_expr) {
                            self.consumed_named_parts.insert(rhs_var.to_string());
                        }
                    }
                }
                let piped = self.eval_expr(lhs)?;
                let (pos, kw) = self.eval_args(args)?;
                self.eval_call(stage_name, Some(piped), &pos, &kw)
            }
        }
    }

    fn eval_call(
        &mut self,
        name: &str,
        piped: Option<DslVal>,
        pos: &[DslVal],
        kw: &BTreeMap<String, DslVal>,
    ) -> ZStudioResult<DslVal> {
        // User-defined macro invocation
        if let Some(mdef) = self.macros.get(name).cloned() {
            if self.macro_depth >= MAX_DSL_MACRO_DEPTH {
                return Err(ZStudioError::SceneLimit {
                    message: format!("3D DSL macro recursion exceeded {MAX_DSL_MACRO_DEPTH}"),
                });
            }
            let mut all_pos = Vec::with_capacity(pos.len() + usize::from(piped.is_some()));
            if let Some(p) = piped {
                all_pos.push(p);
            }
            all_pos.extend(pos.iter().cloned());

            let mut saved_bindings: Vec<(String, Option<DslVal>)> =
                Vec::with_capacity(mdef.params.len());
            for (idx, (pname, default_expr)) in mdef.params.iter().enumerate() {
                let bound = if let Some(v) = kw.get(pname) {
                    v.clone()
                } else if let Some(v) = all_pos.get(idx) {
                    v.clone()
                } else if let Some(def_e) = default_expr {
                    self.eval_expr(def_e)?
                } else {
                    return Err(ZStudioError::invalid_arg(
                        format!("macro `{name}` missing required argument `{pname}`"),
                        "Pass all required macro parameters.",
                    ));
                };
                let prev = self.vars.insert(pname.clone(), bound);
                saved_bindings.push((pname.clone(), prev));
            }
            self.macro_depth += 1;
            let res = self.eval_expr(&mdef.body);
            self.macro_depth -= 1;
            for (pname, prev) in saved_bindings {
                match prev {
                    Some(v) => {
                        self.vars.insert(pname, v);
                    }
                    None => {
                        self.vars.remove(&pname);
                    }
                }
            }
            // Ergonomic pipe support: if a zero-arg material macro (`def skin(): mat(...)`)
            // is piped directly onto geometry (`head | skin()`), apply the returned material!
            if let Ok(DslVal::Mat(ref mat_val)) = res
                && mdef.params.is_empty()
                && let Some(lhs) = all_pos.first().cloned()
            {
                return apply_material_value_to_dsl(lhs, mat_val.as_ref());
            }
            return res;
        }

        // Dispatch pure math & list utilities
        match name {
            "range" => {
                let (start, end, step) = match pos.len() {
                    1 => (0i64, pos[0].as_f64().unwrap_or(0.0) as i64, 1i64),
                    2 => (
                        pos[0].as_f64().unwrap_or(0.0) as i64,
                        pos[1].as_f64().unwrap_or(0.0) as i64,
                        1i64,
                    ),
                    3 => {
                        let raw_step = pos[2].as_f64().unwrap_or(1.0) as i64;
                        let step = if raw_step == 0 { 1 } else { raw_step };
                        (
                            pos[0].as_f64().unwrap_or(0.0) as i64,
                            pos[1].as_f64().unwrap_or(0.0) as i64,
                            step,
                        )
                    }
                    _ => {
                        return Err(ZStudioError::invalid_arg(
                            "`range` expects 1 to 3 integer arguments",
                            "Usage: `range(n)` or `range(start, end, step)`.",
                        ));
                    }
                };
                let mut items = Vec::new();
                let mut cur = start;
                while ((step > 0 && cur < end) || (step < 0 && cur > end))
                    && items.len() < MAX_DSL_LOOP_ITEMS
                {
                    items.push(DslVal::Num(cur as f64));
                    cur = cur.saturating_add(step);
                }
                return Ok(DslVal::List(items));
            }
            "len" => {
                let n = match pos.first() {
                    Some(DslVal::List(v)) => v.len(),
                    Some(DslVal::Str(s)) => s.chars().count(),
                    _ => 0,
                };
                return Ok(DslVal::Num(n as f64));
            }
            "sin" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).sin())),
            "cos" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).cos())),
            "tan" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).tan())),
            "abs" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).abs())),
            "sqrt" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).max(0.0).sqrt())),
            "floor" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).floor())),
            "ceil" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).ceil())),
            "round" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).round())),
            "rad" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "deg", 0.0).to_radians())),
            "deg" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "rad", 0.0).to_degrees())),
            "min" => {
                return Ok(DslVal::Num(
                    arg_f64(pos, kw, 0, "a", 0.0).min(arg_f64(pos, kw, 1, "b", 0.0)),
                ));
            }
            "max" => {
                return Ok(DslVal::Num(
                    arg_f64(pos, kw, 0, "a", 0.0).max(arg_f64(pos, kw, 1, "b", 0.0)),
                ));
            }
            "pow" => {
                return Ok(DslVal::Num(
                    arg_f64(pos, kw, 0, "a", 0.0).powf(arg_f64(pos, kw, 1, "b", 1.0)),
                ));
            }
            "clamp" => {
                let x = arg_f64(pos, kw, 0, "x", 0.0);
                let lo = arg_f64(pos, kw, 1, "lo", 0.0);
                let hi = arg_f64(pos, kw, 2, "hi", 1.0);
                return Ok(DslVal::Num(x.clamp(lo, hi)));
            }
            "lerp" | "mix" => {
                let a = arg_f64(pos, kw, 0, "a", 0.0);
                let b = arg_f64(pos, kw, 1, "b", 1.0);
                let t = arg_f64(pos, kw, 2, "t", 0.5);
                return Ok(DslVal::Num(a + (b - a) * t));
            }
            "exp" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 0.0).clamp(-40.0, 40.0).exp())),
            "ln" | "log" => return Ok(DslVal::Num(arg_f64(pos, kw, 0, "x", 1.0).max(1e-12).ln())),
            "atan2" => {
                return Ok(DslVal::Num(
                    arg_f64(pos, kw, 0, "y", 0.0).atan2(arg_f64(pos, kw, 1, "x", 1.0)),
                ));
            }
            "smoothstep" | "sm" => {
                let e0 = arg_f64(pos, kw, 0, "e0", 0.0);
                let e1 = arg_f64(pos, kw, 1, "e1", 1.0);
                let x = arg_f64(pos, kw, 2, "x", 0.5);
                let span = e1 - e0;
                let t = if span.abs() < 1e-12 {
                    if x >= e0 { 1.0 } else { 0.0 }
                } else {
                    ((x - e0) / span).clamp(0.0, 1.0)
                };
                return Ok(DslVal::Num(t * t * (3.0 - 2.0 * t)));
            }
            _ => {}
        }

        // Dispatch scene-level configuration directives
        match name {
            "env" | "environment" => {
                let preset_str = arg_str(pos, kw, 0, "preset").unwrap_or("studio");
                let preset = parse_env_preset(preset_str);
                self.environment = Some(Environment3DSpec {
                    preset,
                    intensity: arg_f32(pos, kw, 1, "intensity", 1.0),
                    rotation_deg: kw.get("rotation_deg").or_else(|| kw.get("rot")).and_then(DslVal::as_f32).unwrap_or(0.0),
                    rotation_xyz_deg: kw.get("rot_xyz").or_else(|| kw.get("rotation_xyz_deg")).and_then(DslVal::as_vec3),
                    sun_elevation_deg: kw.get("sun_elevation").and_then(DslVal::as_f32),
                    sun_azimuth_deg: kw.get("sun_azimuth").and_then(DslVal::as_f32),
                    turbidity: kw.get("turbidity").and_then(DslVal::as_f32),
                    visible_background: kw
                        .get("bg")
                        .or_else(|| kw.get("visible_background"))
                        .and_then(DslVal::as_bool)
                        .unwrap_or(false),
                    background_blurriness: kw
                        .get("blur")
                        .or_else(|| kw.get("background_blurriness"))
                        .and_then(DslVal::as_f32)
                        .unwrap_or(0.0),
                    background_intensity: kw
                        .get("bg_intensity")
                        .or_else(|| kw.get("background_intensity"))
                        .and_then(DslVal::as_f32),
                    hdr_base64: kw.get("hdr_base64").and_then(DslVal::as_str).map(ToOwned::to_owned),
                });
                return Ok(DslVal::Unit);
            }
            "light" => {
                let kind = arg_str(pos, kw, 0, "kind")
                    .unwrap_or("dir")
                    .to_ascii_lowercase();
                let color = kw
                    .get("color")
                    .and_then(DslVal::as_str)
                    .unwrap_or("#ffffff")
                    .to_string();
                let intensity = kw.get("intensity").or_else(|| kw.get("i")).and_then(DslVal::as_f32);
                let shadow_radius = kw.get("shadow_radius").or_else(|| kw.get("radius")).and_then(DslVal::as_f32);
                let l = match kind.as_str() {
                    "point" => Light3D::Point {
                        position: kw.get("pos").or_else(|| kw.get("position")).or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([3.0, 4.0, 3.0]),
                        color,
                        intensity: intensity.unwrap_or(3.5),
                        distance: kw.get("distance").or_else(|| kw.get("dist")).and_then(DslVal::as_f32).unwrap_or(14.0),
                        shadow_radius,
                    },
                    "spot" => Light3D::Spot {
                        position: kw.get("pos").or_else(|| kw.get("position")).or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([3.0, 5.0, 3.0]),
                        target: kw.get("target").or_else(|| pos.get(2)).and_then(DslVal::as_vec3).unwrap_or([0.0, 0.0, 0.0]),
                        color,
                        intensity: intensity.unwrap_or(4.0),
                        angle_deg: kw.get("angle").or_else(|| kw.get("angle_deg")).and_then(DslVal::as_f32).unwrap_or(35.0),
                        penumbra: kw.get("penumbra").and_then(DslVal::as_f32).unwrap_or(0.35),
                        shadow_radius,
                    },
                    "rect" | "rect_area" | "area" => Light3D::RectArea {
                        position: kw.get("pos").or_else(|| kw.get("position")).or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([3.0, 4.0, 3.0]),
                        target: kw.get("target").or_else(|| pos.get(2)).and_then(DslVal::as_vec3).unwrap_or([0.0, 0.0, 0.0]),
                        width: kw.get("w").or_else(|| kw.get("width")).and_then(DslVal::as_f32).unwrap_or(3.0),
                        height: kw.get("h").or_else(|| kw.get("height")).and_then(DslVal::as_f32).unwrap_or(2.0),
                        color,
                        intensity: intensity.unwrap_or(3.0),
                    },
                    "hemi" | "hemisphere" => Light3D::Hemisphere {
                        sky_color: kw.get("sky").or_else(|| kw.get("sky_color")).and_then(DslVal::as_str).unwrap_or("#9db4d8").to_string(),
                        ground_color: kw.get("ground").or_else(|| kw.get("ground_color")).and_then(DslVal::as_str).unwrap_or("#282224").to_string(),
                        intensity: intensity.unwrap_or(0.55),
                    },
                    "ambient" => Light3D::Ambient {
                        color,
                        intensity: intensity.unwrap_or(0.4),
                    },
                    _ => Light3D::Directional {
                        direction: kw.get("dir").or_else(|| kw.get("direction")).or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([-0.6, -1.0, -0.5]),
                        color,
                        intensity: intensity.unwrap_or(2.5),
                        cast_shadow: kw.get("shadow").or_else(|| kw.get("cast_shadow")).and_then(DslVal::as_bool).unwrap_or(true),
                        shadow_radius,
                    },
                };
                self.lights.push(l);
                return Ok(DslVal::Unit);
            }
            "shadow_catcher" | "shadow_catcher_ground" => {
                self.shadow_catcher_ground = Some(
                    pos.first()
                        .and_then(DslVal::as_bool)
                        .or_else(|| kw.get("enabled").and_then(DslVal::as_bool))
                        .unwrap_or(true),
                );
                return Ok(DslVal::Unit);
            }
            "clip_plane" | "clipping_plane" => {
                let normal = kw
                    .get("normal")
                    .or_else(|| pos.first())
                    .and_then(DslVal::as_vec3)
                    .unwrap_or([0.0, 1.0, 0.0]);
                let constant = arg_f32(pos, kw, 1, "constant", 0.0);
                self.clipping_planes.push(ClippingPlane3D {
                    normal,
                    constant,
                    enabled: kw.get("enabled").and_then(DslVal::as_bool).unwrap_or(true),
                });
                return Ok(DslVal::Unit);
            }
            "decal" => {
                let target_object = arg_str(pos, kw, 0, "target").unwrap_or("").to_string();
                let position = kw
                    .get("pos")
                    .or_else(|| kw.get("position"))
                    .or_else(|| pos.get(1))
                    .and_then(DslVal::as_vec3)
                    .unwrap_or([0.0, 0.0, 0.0]);
                let size = kw
                    .get("size")
                    .or_else(|| pos.get(2))
                    .and_then(DslVal::as_vec3)
                    .unwrap_or([0.6, 0.6, 0.6]);
                let rotation_deg = kw
                    .get("rot")
                    .or_else(|| kw.get("rotation_deg"))
                    .and_then(DslVal::as_vec3)
                    .unwrap_or([0.0, 0.0, 0.0]);
                let mut material = Material3D::default();
                apply_material_args(&mut material, &[], kw);
                self.decals.push(Decal3D {
                    name: kw
                        .get("name")
                        .and_then(DslVal::as_str)
                        .unwrap_or("decal")
                        .to_string(),
                    target_object,
                    position,
                    rotation_deg,
                    size,
                    material,
                    depth_bias: kw
                        .get("bias")
                        .and_then(DslVal::as_f32)
                        .unwrap_or(0.0025),
                });
                return Ok(DslVal::Unit);
            }
            "ik_rig" | "skeleton" => {
                let rig_name = arg_str(pos, kw, 0, "name").unwrap_or("rig").to_string();
                let mut bones = Vec::new();
                if let Some(DslVal::List(pts)) = kw.get("joints").or_else(|| pos.get(1)) {
                    for (bi, item) in pts.iter().enumerate() {
                        if let Some(p) = item.as_vec3() {
                            let rest_pos = if bi == 0 {
                                p
                            } else {
                                let prev = pts[bi - 1].as_vec3().unwrap_or([0.0, 0.0, 0.0]);
                                [p[0] - prev[0], p[1] - prev[1], p[2] - prev[2]]
                            };
                            bones.push(Bone3D {
                                name: format!("{rig_name}_bone_{bi}"),
                                parent: if bi == 0 { None } else { Some(bi - 1) },
                                rest_position: rest_pos,
                                ..Default::default()
                            });
                        }
                    }
                }
                let mut ik_chains = Vec::new();
                if let Some(target) = kw.get("target").or_else(|| pos.get(2)).and_then(DslVal::as_vec3)
                    && bones.len() >= 2
                {
                    ik_chains.push(IkChain3D {
                        name: format!("{rig_name}_ik"),
                        bone_indices: (0..bones.len()).collect(),
                        target,
                        target_keyframes: Vec::new(),
                        pole_target: kw.get("pole").and_then(DslVal::as_vec3),
                        iterations: kw.get("iters").and_then(DslVal::as_f32).unwrap_or(12.0).clamp(1.0, 32.0) as u8,
                        tolerance: 0.002,
                    });
                }
                self.skeletons.push(Skeleton3D {
                    name: rig_name,
                    bones,
                    inverse_bind_matrices: Vec::new(),
                    ik_chains,
                });
                return Ok(DslVal::Unit);
            }
            "camera" => {
                let mut cam = self.camera.clone().unwrap_or_default();
                if let Some(p) = kw.get("pos").or_else(|| kw.get("position")).or_else(|| pos.first()).and_then(DslVal::as_vec3) {
                    cam.position = Some(p);
                }
                if let Some(t) = kw.get("target").or_else(|| pos.get(1)).and_then(DslVal::as_vec3) {
                    cam.target = Some(t);
                }
                if let Some(fov) = kw.get("fov").or_else(|| kw.get("fov_deg")).and_then(DslVal::as_f32) {
                    cam.fov_deg = fov;
                }
                if let Some(tt) = kw.get("turntable").or_else(|| kw.get("turntable_deg_per_sec")).and_then(DslVal::as_f32) {
                    cam.turntable_deg_per_sec = tt;
                }
                if let Some(d) = kw.get("dolly").and_then(DslVal::as_f32) {
                    cam.dolly = d;
                }
                self.camera = Some(cam);
                return Ok(DslVal::Unit);
            }
            "view" => {
                let v_str = arg_str(pos, kw, 0, "preset").unwrap_or("iso");
                self.view = Some(parse_view_preset(v_str));
                return Ok(DslVal::Unit);
            }
            "shading" => {
                let s_str = arg_str(pos, kw, 0, "mode").unwrap_or("pbr");
                self.shading = Some(parse_shading_mode(s_str));
                return Ok(DslVal::Unit);
            }
            "ground" | "ground_grid" => {
                self.ground_grid = Some(
                    pos.first()
                        .and_then(DslVal::as_bool)
                        .or_else(|| kw.get("enabled").and_then(DslVal::as_bool))
                        .unwrap_or(true),
                );
                return Ok(DslVal::Unit);
            }
            "bg" | "background" => {
                if let Some(top) = arg_str(pos, kw, 0, "top").or_else(|| kw.get("color").and_then(DslVal::as_str)) {
                    self.background_top = Some(top.to_string());
                    self.background_bottom = Some(
                        arg_str(pos, kw, 1, "bottom")
                            .unwrap_or(top)
                            .to_string(),
                    );
                }
                return Ok(DslVal::Unit);
            }
            "fog" => {
                self.fog = Some(Fog3DSpec {
                    density: arg_f32(pos, kw, 0, "density", 0.045),
                    start: arg_f32(pos, kw, 1, "start", 2.0),
                    height_falloff: kw.get("height_falloff").and_then(DslVal::as_f32).unwrap_or(0.0),
                    base_height: kw.get("base_height").and_then(DslVal::as_f32).unwrap_or(0.0),
                    color: kw.get("color").and_then(DslVal::as_str).map(ToOwned::to_owned),
                });
                return Ok(DslVal::Unit);
            }
            "post" => {
                let mut post = self.post.clone().unwrap_or_default();
                if let Some(v) = kw.get("exposure").and_then(DslVal::as_f32) {
                    post.exposure = v;
                }
                if let Some(v) = kw.get("bloom").or_else(|| kw.get("bloom_strength")).and_then(DslVal::as_f32) {
                    post.bloom_strength = v;
                }
                if let Some(v) = kw.get("ssao").and_then(DslVal::as_bool) {
                    post.ssao = v;
                }
                if let Some(v) = kw.get("rt_shadows").or_else(|| kw.get("raytraced_shadows")).and_then(DslVal::as_bool) {
                    post.raytraced_shadows = v;
                }
                if let Some(v) = kw.get("rt_reflections").or_else(|| kw.get("raytraced_reflections")).and_then(DslVal::as_bool) {
                    post.raytraced_reflections = v;
                }
                if let Some(v) = kw.get("rt_ao").or_else(|| kw.get("raytraced_ao")).and_then(DslVal::as_bool) {
                    post.raytraced_ao = v;
                }
                if let Some(v) = kw.get("pcss").or_else(|| kw.get("pcss_shadows")).and_then(DslVal::as_bool) {
                    post.pcss_shadows = v;
                }
                if let Some(v) = kw.get("ca").or_else(|| kw.get("chromatic_aberration")).and_then(DslVal::as_f32) {
                    post.chromatic_aberration = v;
                }
                if let Some(v) = kw.get("grain").or_else(|| kw.get("film_grain")).and_then(DslVal::as_f32) {
                    post.film_grain = v;
                }
                if let Some(v) = kw.get("fxaa").and_then(DslVal::as_bool) {
                    post.fxaa = v;
                }
                if let Some(g) = kw.get("grade").or_else(|| kw.get("color_grade")).and_then(DslVal::as_str) {
                    post.color_grade = Some(g.to_string());
                }
                if let Some(tm) = kw.get("tone_mapping").and_then(DslVal::as_str) {
                    post.tone_mapping = match tm.to_ascii_lowercase().as_str() {
                        "agx" => ToneMapping3D::Agx,
                        "pbr_neutral" | "neutral" => ToneMapping3D::PbrNeutral,
                        "reinhard" => ToneMapping3D::Reinhard,
                        "linear" => ToneMapping3D::Linear,
                        _ => ToneMapping3D::AcesFilmic,
                    };
                }
                self.post = Some(post);
                return Ok(DslVal::Unit);
            }
            "anim_part" => {
                let target = arg_str(pos, kw, 0, "target").unwrap_or("").to_string();
                let mode = parse_part_match_mode(kw.get("mode").or_else(|| kw.get("match_mode")).and_then(DslVal::as_str).unwrap_or("contains"));
                let pa = PartAnimation3D {
                    target,
                    match_mode: mode,
                    pivot: kw.get("pivot").and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    position: kw.get("pos").or_else(|| kw.get("position")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    rotation_deg: kw.get("rot").or_else(|| kw.get("rotation_deg")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    scale: kw.get("scale").and_then(DslVal::as_vec3).unwrap_or([1.0; 3]),
                    spin_deg_per_sec: kw.get("spin").and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    bob_amp: kw.get("bob").or_else(|| kw.get("bob_amp")).and_then(DslVal::as_f32).unwrap_or(0.0),
                    bob_freq: kw.get("bob_freq").or_else(|| kw.get("freq")).and_then(DslVal::as_f32).unwrap_or(1.0),
                    bob_phase: kw.get("phase").and_then(DslVal::as_f32).unwrap_or(0.0),
                    sway_deg: kw.get("sway").or_else(|| kw.get("sway_deg")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    sway_freq: kw.get("sway_freq").or_else(|| kw.get("freq")).and_then(DslVal::as_f32).unwrap_or(1.0),
                    keyframes: Vec::new(),
                    loop_mode: parse_loop_mode(kw.get("loop_mode").and_then(DslVal::as_str).unwrap_or("loop")),
                };
                self.part_animations.push(pa);
                return Ok(DslVal::Unit);
            }
            "part_group" | "anim_group" => {
                let gname = arg_str(pos, kw, 0, "name").unwrap_or("group").to_string();
                let mut members = Vec::new();
                if let Some(mval) = kw.get("members").or_else(|| pos.get(1)) {
                    match mval {
                        DslVal::Str(s) => {
                            if !s.trim().is_empty() {
                                members.push(s.clone());
                            }
                        }
                        DslVal::List(items) => {
                            for it in items {
                                if let Some(s) = it.as_str()
                                    && !s.trim().is_empty()
                                {
                                    members.push(s.to_string());
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let mode = parse_part_match_mode(
                    kw.get("mode")
                        .or_else(|| kw.get("match_mode"))
                        .and_then(DslVal::as_str)
                        .unwrap_or("contains"),
                );
                let pg = PartGroup3D {
                    name: gname,
                    parent: kw.get("parent").and_then(DslVal::as_str).map(ToOwned::to_owned),
                    members,
                    match_mode: mode,
                    pivot: kw.get("pivot").and_then(DslVal::as_vec3),
                    position: kw.get("pos").or_else(|| kw.get("position")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    rotation_deg: kw.get("rot").or_else(|| kw.get("rotation_deg")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    scale: kw.get("scale").and_then(DslVal::as_vec3).unwrap_or([1.0; 3]),
                    spin_deg_per_sec: kw.get("spin").and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    bob_amp: kw.get("bob").or_else(|| kw.get("bob_amp")).and_then(DslVal::as_f32).unwrap_or(0.0),
                    bob_freq: kw.get("bob_freq").or_else(|| kw.get("freq")).and_then(DslVal::as_f32).unwrap_or(1.0),
                    bob_phase: kw.get("phase").and_then(DslVal::as_f32).unwrap_or(0.0),
                    sway_deg: kw.get("sway").or_else(|| kw.get("sway_deg")).and_then(DslVal::as_vec3).unwrap_or([0.0; 3]),
                    sway_freq: kw.get("sway_freq").or_else(|| kw.get("freq")).and_then(DslVal::as_f32).unwrap_or(1.0),
                    keyframes: Vec::new(),
                    loop_mode: parse_loop_mode(kw.get("loop_mode").and_then(DslVal::as_str).unwrap_or("loop")),
                };
                self.part_groups.push(pg);
                return Ok(DslVal::Unit);
            }
            "kf_group" => {
                let gname = arg_str(pos, kw, 0, "name").unwrap_or("");
                let t = kw
                    .get("time_sec")
                    .or_else(|| kw.get("time"))
                    .or_else(|| kw.get("t"))
                    .or_else(|| pos.get(1))
                    .and_then(DslVal::as_f32)
                    .unwrap_or(0.0);
                let kf = build_dsl_keyframe(t, kw);
                if let Some(grp) = self
                    .part_groups
                    .iter_mut()
                    .rev()
                    .find(|g| g.name.eq_ignore_ascii_case(gname))
                {
                    grp.keyframes.push(kf);
                }
                return Ok(DslVal::Unit);
            }
            "kf_part" => {
                let target = arg_str(pos, kw, 0, "target").unwrap_or("");
                let t = kw
                    .get("time_sec")
                    .or_else(|| kw.get("time"))
                    .or_else(|| kw.get("t"))
                    .or_else(|| pos.get(1))
                    .and_then(DslVal::as_f32)
                    .unwrap_or(0.0);
                let kf = build_dsl_keyframe(t, kw);
                if let Some(pa) = self
                    .part_animations
                    .iter_mut()
                    .rev()
                    .find(|p| p.target.eq_ignore_ascii_case(target))
                {
                    pa.keyframes.push(kf);
                }
                return Ok(DslVal::Unit);
            }
            "surface_fn" => {
                let fn_name = arg_str(pos, kw, 0, "fn").unwrap_or("").to_string();
                if !self.macros.contains_key(&fn_name) {
                    return Err(ZStudioError::invalid_arg(
                        format!("`surface_fn` macro `{fn_name}` is not defined"),
                        "Define `def my_shape(u, v): [x, y, z]` before calling `surface_fn(\"my_shape\")`.",
                    ));
                }
                let u_steps = arg_f32(pos, kw, 1, "u", 32.0).clamp(4.0, 48.0) as u16;
                let v_steps = arg_f32(pos, kw, 2, "v", 24.0).clamp(4.0, 48.0) as u16;
                let u_range = kw.get("u_range").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]);
                let v_range = kw.get("v_range").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]);
                let closed_u = kw.get("closed_u").and_then(DslVal::as_bool).unwrap_or(true);
                let closed_v = kw.get("closed_v").and_then(DslVal::as_bool).unwrap_or(false);
                let cap_poles = kw.get("cap_poles").and_then(DslVal::as_bool).unwrap_or(false);
                let empty_kw = BTreeMap::new();
                let mut eval_err: Option<ZStudioError> = None;
                let raw = build_parametric_grid_mesh(
                    u_range,
                    v_range,
                    u_steps,
                    v_steps,
                    closed_u,
                    closed_v,
                    cap_poles,
                    |u_val, v_val| {
                        if eval_err.is_some() {
                            return [0.0, 0.0, 0.0];
                        }
                        match self.eval_call(
                            &fn_name,
                            None,
                            &[DslVal::Num(u_val), DslVal::Num(v_val)],
                            &empty_kw,
                        ) {
                            Ok(val) => val.as_vec3().unwrap_or([0.0, 0.0, 0.0]),
                            Err(e) => {
                                eval_err = Some(e);
                                [0.0, 0.0, 0.0]
                            }
                        }
                    },
                );
                if let Some(err) = eval_err {
                    return Err(err);
                }
                let positions: Vec<[f32; 3]> = raw.vertices.iter().map(|v| v.pos.to_array()).collect();
                let normals: Vec<[f32; 3]> = raw.vertices.iter().map(|v| v.normal.to_array()).collect();
                let uvs: Vec<[f32; 2]> = raw.vertices.iter().map(|v| [v.uv.x, v.uv.y]).collect();
                let mut indices = Vec::with_capacity(raw.indices.len() * 3);
                for tri in raw.indices {
                    indices.extend_from_slice(&tri);
                }
                return Ok(DslVal::Obj(Box::new(Object3D {
                    geometry: Some(Primitive3D::CustomMesh {
                        positions,
                        indices,
                        normals: Some(normals),
                        uvs: Some(uvs),
                    }),
                    ..Default::default()
                })));
            }
            _ => {}
        }

        // Dispatch pipe modifiers (operate on `piped` Object3D or list of Object3Ds)
        if let Some(lhs) = piped {
            return eval_pipe_stage(name, lhs, pos, kw);
        }

        // First-class reusable PBR material value constructor (`skin = mat(color="#ba805f", rough=0.58)`)
        if matches!(name, "mat" | "material") {
            let mut m = Material3D::default();
            apply_material_args(&mut m, pos, kw);
            return Ok(DslVal::Mat(Box::new(m)));
        }

        // Dispatch geometry constructors
        let obj = eval_geometry_constructor(name, pos, kw)?;
        Ok(DslVal::Obj(Box::new(obj)))
    }
}

fn eval_geometry_constructor(
    name: &str,
    pos: &[DslVal],
    kw: &BTreeMap<String, DslVal>,
) -> ZStudioResult<Object3D> {
    match name {
        "box" => {
            let w = arg_f32(pos, kw, 0, "w", 1.0);
            let h = arg_f32(pos, kw, 1, "h", w);
            let d = arg_f32(pos, kw, 2, "d", h);
            let bevel = arg_f32(pos, kw, 3, "bevel", 0.0);
            Ok(Object3D {
                geometry: Some(Primitive3D::Box {
                    size: [w, h, d],
                    bevel,
                }),
                ..Default::default()
            })
        }
        "sphere" => Ok(Object3D {
            geometry: Some(Primitive3D::Sphere {
                radius: arg_f32(pos, kw, 0, "r", 0.5),
                segments: arg_f32(pos, kw, 1, "seg", 32.0).clamp(6.0, 72.0) as u16,
                rings: arg_f32(pos, kw, 2, "rings", 20.0).clamp(4.0, 48.0) as u16,
            }),
            ..Default::default()
        }),
        "ico" | "icosphere" => Ok(Object3D {
            geometry: Some(Primitive3D::Icosphere {
                radius: arg_f32(pos, kw, 0, "r", 0.5),
                subdivisions: arg_f32(pos, kw, 1, "sub", 2.0).clamp(0.0, 4.0) as u8,
            }),
            ..Default::default()
        }),
        "cyl" | "cylinder" => {
            let r = arg_f32(pos, kw, 0, "r", 0.5);
            let h = arg_f32(pos, kw, 1, "h", 1.0);
            let r_top = kw.get("r_top").and_then(DslVal::as_f32).unwrap_or(r);
            let r_bot = kw.get("r_bot").and_then(DslVal::as_f32).unwrap_or(r);
            let seg = arg_f32(pos, kw, 2, "seg", 32.0).clamp(3.0, 96.0) as u16;
            let open_ended = kw.get("open").and_then(DslVal::as_bool).unwrap_or(false);
            Ok(Object3D {
                geometry: Some(Primitive3D::Cylinder {
                    radius_top: r_top,
                    radius_bottom: r_bot,
                    height: h,
                    segments: seg,
                    open_ended,
                }),
                ..Default::default()
            })
        }
        "cone" => Ok(Object3D {
            geometry: Some(Primitive3D::Cone {
                radius: arg_f32(pos, kw, 0, "r", 0.5),
                height: arg_f32(pos, kw, 1, "h", 1.0),
                segments: arg_f32(pos, kw, 2, "seg", 32.0).clamp(3.0, 96.0) as u16,
            }),
            ..Default::default()
        }),
        "capsule" => Ok(Object3D {
            geometry: Some(Primitive3D::Capsule {
                radius: arg_f32(pos, kw, 0, "r", 0.35),
                length: arg_f32(pos, kw, 1, "len", 1.0),
                segments: arg_f32(pos, kw, 2, "seg", 24.0).clamp(6.0, 64.0) as u16,
                rings: kw.get("rings").and_then(DslVal::as_f32).unwrap_or(10.0).clamp(3.0, 24.0) as u16,
            }),
            ..Default::default()
        }),
        "torus" => Ok(Object3D {
            geometry: Some(Primitive3D::Torus {
                major_radius: arg_f32(pos, kw, 0, "major", 1.0),
                minor_radius: arg_f32(pos, kw, 1, "minor", 0.3),
                radial_segments: kw.get("rseg").and_then(DslVal::as_f32).unwrap_or(20.0).clamp(6.0, 48.0) as u16,
                tubular_segments: kw.get("tseg").and_then(DslVal::as_f32).unwrap_or(32.0).clamp(8.0, 72.0) as u16,
            }),
            ..Default::default()
        }),
        "plane" => Ok(Object3D {
            geometry: Some(Primitive3D::Plane {
                width: arg_f32(pos, kw, 0, "w", 6.0),
                depth: arg_f32(pos, kw, 1, "d", arg_f32(pos, kw, 0, "w", 6.0)),
                subdivisions: arg_f32(pos, kw, 2, "sub", 1.0).clamp(1.0, 32.0) as u16,
            }),
            ..Default::default()
        }),
        "extrude" | "extrude2d" => {
            let mut pts = Vec::new();
            let mut svg_path = None;
            if let Some(first) = pos.first().or_else(|| kw.get("points")) {
                match first {
                    DslVal::List(arr) => {
                        for item in arr {
                            if let Some(p) = item.as_vec2() {
                                pts.push(p);
                            }
                        }
                    }
                    DslVal::Str(d) => svg_path = Some(d.clone()),
                    _ => {}
                }
            }
            if let Some(d) = kw.get("svg_path").and_then(DslVal::as_str) {
                svg_path = Some(d.to_string());
            }
            let mut holes = Vec::new();
            if let Some(DslVal::List(hole_list)) = kw.get("holes") {
                for hval in hole_list {
                    if let DslVal::List(hpts) = hval {
                        let ring: Vec<[f32; 2]> = hpts.iter().filter_map(DslVal::as_vec2).collect();
                        if ring.len() >= 3 {
                            holes.push(ring);
                        }
                    }
                }
            }
            Ok(Object3D {
                geometry: Some(Primitive3D::Extrude2d {
                    points: pts,
                    holes,
                    svg_path,
                    depth: arg_f32(pos, kw, 1, "depth", 0.2),
                    bevel: arg_f32(pos, kw, 2, "bevel", 0.0),
                }),
                ..Default::default()
            })
        }
        "lathe" => {
            let mut profile = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("profile")) {
                for item in arr {
                    if let Some(p) = item.as_vec2() {
                        profile.push(p);
                    }
                }
            }
            Ok(Object3D {
                geometry: Some(Primitive3D::Lathe {
                    profile,
                    segments: arg_f32(pos, kw, 1, "seg", 32.0).clamp(4.0, 96.0) as u16,
                }),
                ..Default::default()
            })
        }
        "tube" => {
            let mut path = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("path")) {
                for item in arr {
                    if let Some(p) = item.as_vec3() {
                        path.push(p);
                    }
                }
            }
            Ok(Object3D {
                geometry: Some(Primitive3D::Tube {
                    path,
                    radius: arg_f32(pos, kw, 1, "r", 0.12),
                    tubular_segments: kw.get("seg").and_then(DslVal::as_f32).unwrap_or(32.0).clamp(4.0, 128.0) as u16,
                    radial_segments: kw.get("rseg").and_then(DslVal::as_f32).unwrap_or(12.0).clamp(4.0, 36.0) as u16,
                    closed: kw.get("closed").and_then(DslVal::as_bool).unwrap_or(false),
                }),
                ..Default::default()
            })
        }
        "gear" => Ok(Object3D {
            geometry: Some(Primitive3D::Gear {
                teeth: arg_f32(pos, kw, 0, "teeth", 16.0).clamp(6.0, 48.0) as u16,
                module: arg_f32(pos, kw, 1, "module", 0.14),
                thickness: arg_f32(pos, kw, 2, "thick", 0.28),
                bore_radius: arg_f32(pos, kw, 3, "bore", 0.25),
            }),
            ..Default::default()
        }),
        "text3d" => Ok(Object3D {
            geometry: Some(Primitive3D::Text3D {
                text: arg_str(pos, kw, 0, "text").unwrap_or("ZENKO").to_string(),
                depth: arg_f32(pos, kw, 1, "depth", 0.28),
                bevel: arg_f32(pos, kw, 2, "bevel", 0.03),
                bold: kw.get("bold").and_then(DslVal::as_bool).unwrap_or(true),
                italic: kw.get("italic").and_then(DslVal::as_bool).unwrap_or(false),
                mono: kw.get("mono").and_then(DslVal::as_bool).unwrap_or(false),
                letter_spacing: kw.get("spacing").and_then(DslVal::as_f32).unwrap_or(0.04),
            }),
            ..Default::default()
        }),
        "loft" => {
            let mut profiles: Vec<Vec<[f32; 3]>> = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("profiles")) {
                for ring_val in arr {
                    if let DslVal::List(pts) = ring_val {
                        let ring: Vec<[f32; 3]> = pts.iter().filter_map(DslVal::as_vec3).collect();
                        if ring.len() >= 3 {
                            profiles.push(ring);
                        }
                    }
                }
            }
            let closed = kw
                .get("closed")
                .or_else(|| pos.get(1))
                .and_then(DslVal::as_bool)
                .unwrap_or(false);
            let cap_ends = kw
                .get("cap")
                .or_else(|| kw.get("cap_ends"))
                .or_else(|| pos.get(2))
                .and_then(DslVal::as_bool)
                .unwrap_or(true);
            Ok(Object3D {
                geometry: Some(Primitive3D::Loft {
                    profiles,
                    closed,
                    cap_ends,
                }),
                ..Default::default()
            })
        }
        "sweep" => {
            let mut profile = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("profile")) {
                for item in arr {
                    if let Some(p) = item.as_vec2() {
                        profile.push(p);
                    }
                }
            }
            let mut path = Vec::new();
            if let Some(DslVal::List(arr)) = pos.get(1).or_else(|| kw.get("path")) {
                for item in arr {
                    if let Some(p) = item.as_vec3() {
                        path.push(p);
                    }
                }
            }
            let scale_end = arg_f32(pos, kw, 2, "scale_end", 1.0);
            let twist_deg = arg_f32(pos, kw, 3, "twist", 0.0);
            let closed = kw.get("closed").and_then(DslVal::as_bool).unwrap_or(false);
            Ok(Object3D {
                geometry: Some(Primitive3D::Sweep {
                    profile,
                    path,
                    scale_end,
                    twist_deg,
                    closed,
                }),
                ..Default::default()
            })
        }
        "nurbs" | "nurbs_tube" => {
            let mut ctrl = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("points")) {
                for item in arr {
                    if let Some(p) = item.as_vec3() {
                        ctrl.push(p);
                    }
                }
            }
            Ok(Object3D {
                geometry: Some(Primitive3D::NurbsTube {
                    control_points: ctrl,
                    degree: kw.get("degree").and_then(DslVal::as_f32).unwrap_or(3.0).clamp(1.0, 5.0) as u8,
                    radius: arg_f32(pos, kw, 1, "r", 0.12),
                    samples: kw.get("samples").and_then(DslVal::as_f32).unwrap_or(32.0).clamp(8.0, 128.0) as u16,
                    radial_segments: kw.get("rseg").and_then(DslVal::as_f32).unwrap_or(12.0).clamp(6.0, 36.0) as u16,
                }),
                ..Default::default()
            })
        }
        "thread" => Ok(Object3D {
            geometry: Some(Primitive3D::Thread {
                radius_minor: arg_f32(pos, kw, 0, "r_minor", 0.4),
                radius_major: arg_f32(pos, kw, 1, "r_major", 0.5),
                pitch: arg_f32(pos, kw, 2, "pitch", 0.18),
                turns: arg_f32(pos, kw, 3, "turns", 4.0),
                segments_per_turn: kw.get("seg").and_then(DslVal::as_f32).unwrap_or(24.0).clamp(12.0, 48.0) as u16,
            }),
            ..Default::default()
        }),
        "torus_knot" | "knot" => Ok(Object3D {
            geometry: Some(Primitive3D::TorusKnot {
                radius: arg_f32(pos, kw, 0, "r", 1.0),
                tube: arg_f32(pos, kw, 1, "tube", 0.28),
                p: arg_f32(pos, kw, 2, "p", 2.0).clamp(1.0, 12.0) as u16,
                q: arg_f32(pos, kw, 3, "q", 3.0).clamp(1.0, 12.0) as u16,
                tubular_segments: kw.get("seg").and_then(DslVal::as_f32).unwrap_or(96.0).clamp(16.0, 256.0) as u16,
                radial_segments: kw.get("rseg").and_then(DslVal::as_f32).unwrap_or(18.0).clamp(6.0, 48.0) as u16,
            }),
            ..Default::default()
        }),
        "heightfield" | "terrain" => {
            let sub = kw.get("sub").and_then(DslVal::as_f32).unwrap_or(32.0).clamp(2.0, 128.0) as u16;
            let heights = kw.get("heights").and_then(|v| match v {
                DslVal::List(arr) => Some(arr.iter().filter_map(DslVal::as_f32).collect()),
                _ => None,
            });
            Ok(Object3D {
                geometry: Some(Primitive3D::Heightfield {
                    width: arg_f32(pos, kw, 0, "w", 6.0),
                    depth: arg_f32(pos, kw, 1, "d", 6.0),
                    subdivisions_x: kw.get("sub_x").and_then(DslVal::as_f32).map(|x| x.clamp(2.0, 128.0) as u16).unwrap_or(sub),
                    subdivisions_z: kw.get("sub_z").and_then(DslVal::as_f32).map(|z| z.clamp(2.0, 128.0) as u16).unwrap_or(sub),
                    height_scale: arg_f32(pos, kw, 2, "scale", 1.0),
                    noise_freq: arg_f32(pos, kw, 3, "freq", 0.55),
                    octaves: kw.get("octaves").and_then(DslVal::as_f32).unwrap_or(4.0).clamp(1.0, 6.0) as u8,
                    seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(7.0).max(0.0) as u32,
                    heights,
                }),
                ..Default::default()
            })
        }
        "points" | "particles" => {
            let mut positions = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("positions")) {
                for item in arr {
                    if let Some(p) = item.as_vec3() {
                        positions.push(p);
                    }
                }
            }
            let shape = match kw.get("shape").and_then(DslVal::as_str).unwrap_or("octahedron") {
                "cube" | "box" => PointShape3D::Cube,
                "quad" | "cross_quad" | "billboard" => PointShape3D::CrossQuad,
                _ => PointShape3D::Octahedron,
            };
            Ok(Object3D {
                geometry: Some(Primitive3D::Points {
                    positions,
                    size: arg_f32(pos, kw, 1, "size", 0.08),
                    shape,
                }),
                ..Default::default()
            })
        }
        "line2" | "curve" => {
            let mut points = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("points")) {
                for item in arr {
                    if let Some(p) = item.as_vec3() {
                        points.push(p);
                    }
                }
            }
            Ok(Object3D {
                geometry: Some(Primitive3D::Line2 {
                    points,
                    width: arg_f32(pos, kw, 1, "width", 0.05),
                    closed: kw.get("closed").and_then(DslVal::as_bool).unwrap_or(false),
                    smooth_catmull_rom: kw.get("smooth").and_then(DslVal::as_bool).unwrap_or(true),
                    subdivisions: kw.get("seg").and_then(DslVal::as_f32).unwrap_or(40.0).clamp(8.0, 256.0) as u16,
                }),
                ..Default::default()
            })
        }
        "material_ball" | "shader_ball" => Ok(Object3D {
            geometry: Some(Primitive3D::MaterialBall {
                radius: arg_f32(pos, kw, 0, "r", 1.0),
                segments: arg_f32(pos, kw, 1, "seg", 48.0).clamp(16.0, 96.0) as u16,
            }),
            ..Default::default()
        }),
        "rounded_cube" | "round_box" => {
            let sx = arg_f32(pos, kw, 0, "w", 1.5);
            let sy = arg_f32(pos, kw, 1, "h", sx);
            let sz = arg_f32(pos, kw, 2, "d", sy);
            Ok(Object3D {
                geometry: Some(Primitive3D::RoundedCube {
                    size: kw.get("size").and_then(DslVal::as_vec3).unwrap_or([sx, sy, sz]),
                    radius: kw.get("r").or_else(|| kw.get("bevel")).and_then(DslVal::as_f32).unwrap_or(0.18),
                    segments: kw.get("seg").and_then(DslVal::as_f32).unwrap_or(8.0).clamp(2.0, 24.0) as u16,
                }),
                ..Default::default()
            })
        }
        "cloth_drape" | "cloth" => Ok(Object3D {
            geometry: Some(Primitive3D::ClothDrape {
                width: arg_f32(pos, kw, 0, "w", 2.0),
                depth: arg_f32(pos, kw, 1, "d", arg_f32(pos, kw, 0, "w", 2.0)),
                subdivisions: kw.get("sub").or_else(|| kw.get("subdivisions")).and_then(DslVal::as_f32).unwrap_or(40.0).clamp(8.0, 96.0) as u16,
                folds: kw.get("folds").and_then(DslVal::as_f32).unwrap_or(9.0).clamp(3.0, 18.0) as u8,
            }),
            ..Default::default()
        }),
        "sdf" => {
            let kind = arg_str(pos, kw, 0, "kind").unwrap_or("sphere").to_ascii_lowercase();
            let r = arg_f32(pos, kw, 1, "r", 0.8);
            let k = kw.get("k").and_then(DslVal::as_f32).unwrap_or(0.25);
            let res = kw.get("res").or_else(|| kw.get("resolution")).and_then(DslVal::as_f32).map(|v| v.clamp(12.0, 72.0) as u16);
            let node = match kind.as_str() {
                "box" => SdfNode3D::Box {
                    size: kw.get("size").and_then(DslVal::as_vec3).unwrap_or([r * 2.0, r * 2.0, r * 2.0]),
                    round: kw.get("bevel").or_else(|| kw.get("round")).and_then(DslVal::as_f32).unwrap_or(0.12),
                    center: [0.0, 0.0, 0.0],
                },
                "torus" => SdfNode3D::Torus {
                    major_radius: r,
                    minor_radius: kw.get("minor").and_then(DslVal::as_f32).unwrap_or(r * 0.35),
                    center: [0.0, 0.0, 0.0],
                },
                "metaballs" | "smooth_union" => {
                    let r2 = kw.get("r2").and_then(DslVal::as_f32).unwrap_or(r * 0.8);
                    let off = kw.get("offset").and_then(DslVal::as_vec3).unwrap_or([r * 0.9, 0.0, 0.0]);
                    SdfNode3D::SmoothUnion {
                        k,
                        children: vec![
                            SdfNode3D::Sphere {
                                radius: r,
                                center: [0.0, 0.0, 0.0],
                            },
                            SdfNode3D::Sphere {
                                radius: r2,
                                center: off,
                            },
                        ],
                    }
                }
                _ => SdfNode3D::Sphere {
                    radius: r,
                    center: [0.0, 0.0, 0.0],
                },
            };
            Ok(Object3D {
                geometry: Some(Primitive3D::SdfTree {
                    node: Box::new(node),
                    resolution: res,
                    bounds_min: None,
                    bounds_max: None,
                }),
                ..Default::default()
            })
        }
        "import" => {
            let fmt_str = arg_str(pos, kw, 0, "format").unwrap_or("glb").to_ascii_lowercase();
            let format = match fmt_str.as_str() {
                "obj" => Export3DFormat::Obj,
                "stl" => Export3DFormat::Stl,
                _ => Export3DFormat::Glb,
            };
            let payload = arg_str(pos, kw, 1, "data").unwrap_or("").to_string();
            let (data_base64, text_data) = match format {
                Export3DFormat::Obj => (None, Some(payload)),
                _ => (Some(payload), None),
            };
            Ok(Object3D {
                geometry: Some(Primitive3D::ImportMesh {
                    format,
                    data_base64,
                    text_data,
                }),
                ..Default::default()
            })
        }
        "surface_uv" | "parametric" => {
            let x_expr = arg_str(pos, kw, 0, "x").unwrap_or("0").to_string();
            let y_expr = arg_str(pos, kw, 1, "y").unwrap_or("0").to_string();
            let z_expr = arg_str(pos, kw, 2, "z").unwrap_or("0").to_string();
            let u_steps = kw
                .get("u")
                .or_else(|| kw.get("u_steps"))
                .or_else(|| pos.get(3))
                .and_then(DslVal::as_f32)
                .map(|n| {
                    (n as u16).clamp(MIN_PARAMETRIC_SURFACE_STEPS, MAX_PARAMETRIC_SURFACE_STEPS)
                })
                .unwrap_or(DEFAULT_PARAMETRIC_U_STEPS);
            let v_steps = kw
                .get("v")
                .or_else(|| kw.get("v_steps"))
                .or_else(|| pos.get(4))
                .and_then(DslVal::as_f32)
                .map(|n| {
                    (n as u16).clamp(MIN_PARAMETRIC_SURFACE_STEPS, MAX_PARAMETRIC_SURFACE_STEPS)
                })
                .unwrap_or(DEFAULT_PARAMETRIC_V_STEPS);
            let u_range = kw.get("u_range").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]);
            let v_range = kw.get("v_range").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]);
            let closed_u = kw.get("closed_u").and_then(DslVal::as_bool).unwrap_or(true);
            let closed_v = kw.get("closed_v").and_then(DslVal::as_bool).unwrap_or(false);
            let cap_poles = kw.get("cap_poles").and_then(DslVal::as_bool).unwrap_or(false);
            Ok(Object3D {
                geometry: Some(Primitive3D::ParametricSurface {
                    x_expr,
                    y_expr,
                    z_expr,
                    u_range,
                    v_range,
                    u_steps,
                    v_steps,
                    closed_u,
                    closed_v,
                    cap_poles,
                }),
                ..Default::default()
            })
        }
        "group" => {
            let mut children = Vec::new();
            for item in pos {
                item.collect_objects(&mut children);
            }
            Ok(Object3D {
                children,
                ..Default::default()
            })
        }
        other => Err(ZStudioError::invalid_arg(
            format!("unknown 3D DSL constructor `{other}`"),
            "Use `box`, `sphere`, `ico`, `cyl`, `cone`, `capsule`, `torus`, `torus_knot`, `plane`, `heightfield`, `extrude`, `lathe`, `tube`, `gear`, `text3d`, `loft`, `sweep`, `nurbs`, `thread`, `surface_uv`, `surface_fn`, `points`, `line2`, `sdf`, `import`, or `group`.",
        )),
    }
}

fn eval_pipe_stage(
    name: &str,
    lhs: DslVal,
    pos: &[DslVal],
    kw: &BTreeMap<String, DslVal>,
) -> ZStudioResult<DslVal> {
    // Auto-wrap a list of objects (e.g. from `[... for i in range(n)]`) into a group Object3D
    let mut obj = match lhs {
        DslVal::Obj(o) => *o,
        DslVal::List(items) => {
            let mut children = Vec::new();
            for item in items {
                item.collect_objects(&mut children);
            }
            Object3D {
                children,
                ..Default::default()
            }
        }
        other => {
            return Err(ZStudioError::invalid_arg(
                format!("cannot pipe non-geometry value {other:?} into `{name}`"),
                "Pipe `|` stages operate on 3D geometry objects or lists of objects.",
            ));
        }
    };

    match name {
        "at" | "pos" | "position" => {
            let v = extract_vec3_args(pos, kw, obj.position);
            obj.position = v;
        }
        "move" | "translate" => {
            let d = extract_vec3_args(pos, kw, [0.0; 3]);
            obj.position = [
                obj.position[0] + d[0],
                obj.position[1] + d[1],
                obj.position[2] + d[2],
            ];
        }
        "rot" | "rotate" => {
            let r = extract_vec3_args(pos, kw, [0.0; 3]);
            obj.rotation_deg = [
                obj.rotation_deg[0] + r[0],
                obj.rotation_deg[1] + r[1],
                obj.rotation_deg[2] + r[2],
            ];
        }
        "scale" => {
            let s = match pos.len() {
                1 => {
                    let v = pos[0].as_vec3().unwrap_or([1.0; 3]);
                    v
                }
                _ => extract_vec3_args(pos, kw, [1.0; 3]),
            };
            obj.scale = [obj.scale[0] * s[0], obj.scale[1] * s[1], obj.scale[2] * s[2]];
        }
        "pivot" => {
            obj.pivot = extract_vec3_args(pos, kw, [0.0; 3]);
        }
        "id" | "name" => {
            if let Some(s) = arg_str(pos, kw, 0, "id") {
                obj.id = Some(s.to_string());
            }
        }
        "mirror" => {
            let axis = arg_str(pos, kw, 0, "axis").unwrap_or("x").to_ascii_lowercase();
            let keep_orig = kw.get("keep").and_then(DslVal::as_bool).unwrap_or(true);
            let mut twin = obj.clone();
            match axis.as_str() {
                "y" => {
                    twin.position[1] = -twin.position[1];
                    twin.pivot[1] = -twin.pivot[1];
                    twin.scale[1] = -twin.scale[1];
                    twin.sway_deg[0] = -twin.sway_deg[0];
                    twin.sway_deg[2] = -twin.sway_deg[2];
                }
                "z" => {
                    twin.position[2] = -twin.position[2];
                    twin.pivot[2] = -twin.pivot[2];
                    twin.scale[2] = -twin.scale[2];
                    twin.sway_deg[0] = -twin.sway_deg[0];
                    twin.sway_deg[1] = -twin.sway_deg[1];
                }
                _ => {
                    twin.position[0] = -twin.position[0];
                    twin.pivot[0] = -twin.pivot[0];
                    twin.scale[0] = -twin.scale[0];
                    twin.sway_deg[1] = -twin.sway_deg[1];
                    twin.sway_deg[2] = -twin.sway_deg[2];
                }
            }
            if let Some(ref base_id) = twin.id {
                twin.id = Some(format!("{base_id}_mirror_{axis}"));
            }
            if keep_orig {
                return Ok(DslVal::Obj(Box::new(Object3D {
                    children: vec![obj, twin],
                    ..Default::default()
                })));
            }
            return Ok(DslVal::Obj(Box::new(twin)));
        }
        "array_linear" | "linear" => {
            let count = arg_f32(pos, kw, 0, "count", 3.0).clamp(1.0, 64.0) as u16;
            let dx = arg_f32(pos, kw, 1, "dx", 1.0);
            let dy = arg_f32(pos, kw, 2, "dy", 0.0);
            let dz = arg_f32(pos, kw, 3, "dz", 0.0);
            obj.pattern_linear = Some(LinearPattern3D {
                count,
                step: [dx, dy, dz],
            });
        }
        "array_radial" | "radial" => {
            let count = arg_f32(pos, kw, 0, "count", 6.0).clamp(1.0, 64.0) as u16;
            let radius = arg_f32(pos, kw, 1, "radius", 1.0);
            let axis = parse_axis_3d(arg_str(pos, kw, 2, "axis").unwrap_or("y"));
            obj.pattern_radial = Some(RadialPattern3D {
                count,
                radius,
                axis,
            });
        }
        "on" => {
            let gap = arg_f32(pos, kw, 1, "gap", 0.0);
            if let Some(base_obj) = pos.first().and_then(DslVal::as_obj)
                && let (Some((my_lo, _)), Some((_, base_hi))) =
                    (flatten_object_aabb_t0(&obj), flatten_object_aabb_t0(base_obj))
            {
                let delta_y = (base_hi.y + gap) - my_lo.y;
                obj.position[1] += delta_y;
            }
        }
        "align" => {
            let axis_s = arg_str(pos, kw, 0, "axis").unwrap_or("y");
            let anchor = arg_str(pos, kw, 1, "anchor").unwrap_or("min");
            let target = arg_f32(pos, kw, 2, "val", 0.0);
            if let Some((lo, hi)) = flatten_object_aabb_t0(&obj) {
                let idx = match axis_s.to_ascii_lowercase().as_str() {
                    "x" => 0,
                    "z" => 2,
                    _ => 1,
                };
                let cur = match anchor.to_ascii_lowercase().as_str() {
                    "max" => hi.axis(idx),
                    "center" | "mid" => 0.5 * (lo.axis(idx) + hi.axis(idx)),
                    _ => lo.axis(idx),
                };
                obj.position[idx] += target - cur;
            }
        }
        "union" | "cut" | "sub" | "subtract" | "intersect" => {
            let op = match name {
                "union" => BooleanOp3D::Union,
                "intersect" => BooleanOp3D::Intersect,
                _ => BooleanOp3D::Subtract,
            };
            let Some(other) = pos.first().and_then(DslVal::as_obj) else {
                return Err(ZStudioError::invalid_arg(
                    format!("CSG `{name}` expects a second geometry operand"),
                    "Example: `box(2,1,2) | cut(cyl(0.4, 2))`",
                ));
            };
            let resolution = kw
                .get("res")
                .or_else(|| pos.get(1))
                .and_then(DslVal::as_f32)
                .map(|r| r.clamp(16.0, 64.0) as u16);
            let base_geom = obj.geometry.clone().unwrap_or(Primitive3D::Box {
                size: [1.0, 1.0, 1.0],
                bevel: 0.0,
            });
            let tool_geom = other.geometry.clone().unwrap_or(Primitive3D::Box {
                size: [1.0, 1.0, 1.0],
                bevel: 0.0,
            });
            obj.geometry = Some(Primitive3D::BooleanCsg {
                op,
                a: Box::new(base_geom),
                b: Box::new(tool_geom),
                a_offset: [0.0, 0.0, 0.0],
                a_rotation_deg: [0.0, 0.0, 0.0],
                a_scale: [1.0, 1.0, 1.0],
                b_offset: [
                    other.position[0] - obj.position[0],
                    other.position[1] - obj.position[1],
                    other.position[2] - obj.position[2],
                ],
                b_rotation_deg: other.rotation_deg,
                b_scale: other.scale,
                resolution,
            });
        }
        "bevel" | "fillet" | "chamfer" => {
            let is_csg = matches!(obj.geometry, Some(Primitive3D::BooleanCsg { .. }));
            let default_sel = if name == "fillet" && is_csg {
                "csg_seam"
            } else {
                "sharp"
            };
            let sel = SemanticSelector3D::parse(
                kw.get("sel")
                    .or_else(|| kw.get("selector"))
                    .and_then(DslVal::as_str)
                    .or_else(|| pos.first().and_then(DslVal::as_str))
                    .unwrap_or(default_sel),
            );
            let width = kw
                .get("r")
                .or_else(|| kw.get("radius"))
                .or_else(|| kw.get("w"))
                .or_else(|| kw.get("width"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.first().and_then(DslVal::as_f32))
                .or_else(|| pos.get(1).and_then(DslVal::as_f32))
                .unwrap_or(0.06);
            let default_segs = match name {
                "chamfer" => 1.0,
                "fillet" => 4.0,
                _ => 2.0,
            };
            let segments = kw
                .get("segs")
                .or_else(|| kw.get("segments"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.get(2).and_then(DslVal::as_f32))
                .unwrap_or(default_segs)
                .clamp(1.0, 6.0) as u8;
            let profile = match name {
                "chamfer" => super::cad_ops::BevelProfile3D::Chamfer,
                "fillet" => super::cad_ops::BevelProfile3D::Fillet,
                _ => match kw.get("profile").and_then(DslVal::as_str) {
                    Some("chamfer") => super::cad_ops::BevelProfile3D::Chamfer,
                    Some("fillet") => super::cad_ops::BevelProfile3D::Fillet,
                    _ => super::cad_ops::BevelProfile3D::Auto,
                },
            };
            push_mesh_op(
                &mut obj,
                MeshOp3D::Bevel {
                    selector: sel,
                    width,
                    segments,
                    profile,
                },
            );
        }
        "shell" => {
            let thickness = arg_f32(pos, kw, 0, "t", arg_f32(pos, kw, 0, "thickness", 0.08));
            let open_top = kw
                .get("open_top")
                .or_else(|| kw.get("open"))
                .or_else(|| pos.get(1))
                .and_then(DslVal::as_bool)
                .unwrap_or(true);
            push_mesh_op(&mut obj, MeshOp3D::Shell { thickness, open_top });
        }
        "solidify" => {
            let thickness = arg_f32(pos, kw, 0, "t", arg_f32(pos, kw, 0, "thickness", 0.08));
            let offset = arg_f32(pos, kw, 1, "offset", 0.0);
            push_mesh_op(&mut obj, MeshOp3D::Solidify { thickness, offset });
        }
        "subsurf" | "subdivide" => {
            let levels = arg_f32(pos, kw, 0, "levels", 1.0).clamp(1.0, 3.0) as u8;
            let crease_angle_deg = arg_f32(pos, kw, 1, "crease", 60.0);
            push_mesh_op(
                &mut obj,
                MeshOp3D::Subsurf {
                    levels,
                    crease_angle_deg,
                },
            );
        }
        "extrude_faces" => {
            let sel = SemanticSelector3D::parse(
                kw.get("sel")
                    .or_else(|| kw.get("selector"))
                    .and_then(DslVal::as_str)
                    .or_else(|| pos.first().and_then(DslVal::as_str))
                    .unwrap_or("top"),
            );
            let distance = kw
                .get("d")
                .or_else(|| kw.get("distance"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.get(1).and_then(DslVal::as_f32))
                .or_else(|| pos.first().and_then(DslVal::as_f32))
                .unwrap_or(0.35);
            push_mesh_op(&mut obj, MeshOp3D::ExtrudeFaces { selector: sel, distance });
        }
        "inset" | "inset_faces" => {
            let sel = SemanticSelector3D::parse(
                kw.get("sel")
                    .or_else(|| kw.get("selector"))
                    .and_then(DslVal::as_str)
                    .or_else(|| pos.first().and_then(DslVal::as_str))
                    .unwrap_or("top"),
            );
            let amount = kw
                .get("amt")
                .or_else(|| kw.get("amount"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.get(1).and_then(DslVal::as_f32))
                .or_else(|| pos.first().and_then(DslVal::as_f32))
                .unwrap_or(0.25);
            let depth = kw
                .get("depth")
                .or_else(|| kw.get("d"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.get(2).and_then(DslVal::as_f32))
                .unwrap_or(0.0);
            push_mesh_op(
                &mut obj,
                MeshOp3D::InsetFaces {
                    selector: sel,
                    amount,
                    depth,
                },
            );
        }
        "deform" => {
            let kind = DeformKind3D::parse(arg_str(pos, kw, 0, "kind").unwrap_or("bend"));
            let axis = parse_axis_3d(
                kw.get("axis")
                    .and_then(DslVal::as_str)
                    .or_else(|| pos.get(1).and_then(DslVal::as_str))
                    .unwrap_or("y"),
            );
            let amount = kw
                .get("amount")
                .or_else(|| kw.get("amt"))
                .and_then(DslVal::as_f32)
                .or_else(|| pos.get(2).and_then(DslVal::as_f32))
                .or_else(|| pos.get(1).and_then(DslVal::as_f32))
                .unwrap_or(45.0);
            push_mesh_op(&mut obj, MeshOp3D::Deform { kind, axis, amount });
        }
        "decimate" => {
            let target_ratio = arg_f32(pos, kw, 0, "ratio", 0.5).clamp(0.05, 0.98);
            push_mesh_op(&mut obj, MeshOp3D::Decimate { target_ratio });
        }
        "simplify" | "simplify_coplanar" => {
            push_mesh_op(&mut obj, MeshOp3D::SimplifyCoplanar);
        }
        "unwrap_uv" | "uv" => {
            push_mesh_op(&mut obj, MeshOp3D::UnwrapUv);
        }
        "mat" | "material" => {
            apply_material_args(&mut obj.material, pos, kw);
            // Propagate material down to children that haven't set a custom color yet when piping onto a group
            if obj.geometry.is_none() && !obj.children.is_empty() {
                for ch in &mut obj.children {
                    apply_material_args(&mut ch.material, pos, kw);
                }
            }
        }
        "spin" => {
            obj.spin_deg_per_sec = extract_vec3_args(pos, kw, [0.0; 3]);
        }
        "bob" => {
            obj.bob_amp = arg_f32(pos, kw, 0, "amp", 0.25);
            obj.bob_freq = arg_f32(pos, kw, 1, "freq", 1.0);
            obj.bob_phase = arg_f32(pos, kw, 2, "phase", 0.0);
        }
        "sway" => {
            obj.sway_deg = [
                arg_f32(pos, kw, 0, "rx", 0.0),
                arg_f32(pos, kw, 1, "ry", 0.0),
                arg_f32(pos, kw, 2, "rz", 0.0),
            ];
            if let Some(f) = kw.get("freq").or_else(|| pos.get(3)).and_then(DslVal::as_f32) {
                obj.sway_freq = f;
            }
            if let Some(p) = kw.get("phase").and_then(DslVal::as_f32) {
                obj.bob_phase = p;
            }
        }
        "kf" | "keyframe" => {
            let t = kw
                .get("time_sec")
                .or_else(|| kw.get("time"))
                .or_else(|| kw.get("t"))
                .or_else(|| pos.first())
                .and_then(DslVal::as_f32)
                .unwrap_or(0.0);
            obj.keyframes.push(build_dsl_keyframe(t, kw));
        }
        "loop_mode" => {
            let lm = arg_str(pos, kw, 0, "mode").unwrap_or("loop");
            obj.loop_mode = parse_loop_mode(lm);
        }
        "scatter" => {
            let count = arg_f32(pos, kw, 0, "count", 24.0).clamp(1.0, 4096.0) as u32;
            let bounds_min = kw.get("min").or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([-3.0, 0.0, -3.0]);
            let bounds_max = kw.get("max").or_else(|| pos.get(2)).and_then(DslVal::as_vec3).unwrap_or([3.0, 0.0, 3.0]);
            let min_spacing = kw.get("spacing").and_then(DslVal::as_f32).unwrap_or(0.0);
            let s_min = kw.get("scale_min").and_then(DslVal::as_f32).unwrap_or(0.85);
            let s_max = kw.get("scale_max").and_then(DslVal::as_f32).unwrap_or(1.15);
            let seed = kw.get("seed").and_then(DslVal::as_f32).unwrap_or(42.0).max(0.0) as u32;
            obj.scatter = Some(ScatterConfig3D {
                count,
                bounds_min,
                bounds_max,
                min_spacing,
                scale_range: [s_min, s_max],
                random_yaw: kw.get("random_yaw").and_then(DslVal::as_bool).unwrap_or(true),
                seed,
            });
        }
        "morph" => {
            let mname = arg_str(pos, kw, 0, "name").unwrap_or("morph").to_string();
            let scale_delta = kw.get("scale").or_else(|| pos.get(1)).and_then(DslVal::as_vec3).unwrap_or([0.2, 0.2, 0.2]);
            let weight = arg_f32(pos, kw, 2, "weight", 0.5);
            obj.morph_targets.push(MorphTarget3D {
                name: mname,
                position_deltas: Vec::new(),
                normal_deltas: None,
                uniform_scale_delta: Some(scale_delta),
                weight,
            });
        }
        "lod" => {
            let min_distance = arg_f32(pos, kw, 0, "dist", 8.0);
            let target_ratio = arg_f32(pos, kw, 1, "ratio", 0.4);
            obj.lod_levels.push(LodLevel3D {
                min_distance,
                target_ratio,
            });
        }
        "bind_skeleton" | "rig" => {
            if let Some(sname) = arg_str(pos, kw, 0, "skeleton") {
                obj.skeleton = Some(sname.to_string());
            }
        }
        "paint_layer" | "smart_mat" => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let preset = arg_str(pos, kw, 0, "preset").map(ToOwned::to_owned);
            let proj = parse_dsl_projection(kw);
            let layer = if let Some(slug) = preset {
                TextureLayer3D {
                    name: format!("preset_{slug}"),
                    visible: true,
                    opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Replace,
                    projection: proj,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::MaterialGraph {
                        preset: Some(slug),
                        graph: None,
                        seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(42.0).max(0.0) as u32,
                        height_scale: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.35),
                    },
                }
            } else {
                TextureLayer3D {
                    name: "fill_base".into(),
                    visible: true,
                    opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Replace,
                    projection: proj,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::Fill {
                        color: arg_str(pos, kw, 0, "color").unwrap_or("#8c94a3").to_string(),
                        roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32).unwrap_or(0.5),
                        metallic: kw.get("metal").or_else(|| kw.get("metallic")).and_then(DslVal::as_f32).unwrap_or(0.0),
                        height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.0),
                        emissive: None,
                        emissive_strength: 0.0,
                    },
                }
            };
            stack.layers.push(layer);
        }
        "wear" | "edge_wear" => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let color = arg_str(pos, kw, 0, "color").unwrap_or("#d4d8df").to_string();
            stack.layers.push(TextureLayer3D {
                name: "edge_wear".into(),
                visible: true,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                blend_mode: crate::photo_ops::BlendMode::Normal,
                height_blend: HeightBlendMode::Add,
                projection: ProjectionMode3D::Uv,
                uv_transform: UvTransform2D::default(),
                height_mask: None,
                masks: vec![SmartMaskOp::EdgeWear {
                    level: kw.get("level").and_then(DslVal::as_f32).unwrap_or(0.5),
                    contrast: kw.get("contrast").and_then(DslVal::as_f32).unwrap_or(0.55),
                    edges_smoothness: kw.get("smooth").and_then(DslVal::as_f32).unwrap_or(0.35),
                    ao_masking: kw.get("ao").and_then(DslVal::as_f32).unwrap_or(0.45),
                    grunge_amount: kw.get("grunge").and_then(DslVal::as_f32).unwrap_or(0.35),
                    grunge_scale: kw.get("scale").and_then(DslVal::as_f32).unwrap_or(4.0),
                    seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(42.0).max(0.0) as u32,
                    combine: MaskCombineMode::Multiply,
                }],
                kind: TextureLayerKind::Fill {
                    color,
                    roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32).unwrap_or(0.24),
                    metallic: kw.get("metal").or_else(|| kw.get("metallic")).and_then(DslVal::as_f32).unwrap_or(0.9),
                    height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(-0.08),
                    emissive: None,
                    emissive_strength: 0.0,
                },
            });
        }
        "dirt" | "cavity_dirt" => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let color = arg_str(pos, kw, 0, "color").unwrap_or("#362b22").to_string();
            stack.layers.push(TextureLayer3D {
                name: "cavity_dirt".into(),
                visible: true,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.85),
                blend_mode: crate::photo_ops::BlendMode::Normal,
                height_blend: HeightBlendMode::Add,
                projection: ProjectionMode3D::Uv,
                uv_transform: UvTransform2D::default(),
                height_mask: None,
                masks: vec![SmartMaskOp::CavityDirt {
                    level: kw.get("level").and_then(DslVal::as_f32).unwrap_or(0.45),
                    contrast: kw.get("contrast").and_then(DslVal::as_f32).unwrap_or(0.5),
                    edges_masking: kw.get("edges").and_then(DslVal::as_f32).unwrap_or(0.5),
                    grunge_amount: kw.get("grunge").and_then(DslVal::as_f32).unwrap_or(0.35),
                    grunge_scale: kw.get("scale").and_then(DslVal::as_f32).unwrap_or(4.5),
                    seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(17.0).max(0.0) as u32,
                    combine: MaskCombineMode::Multiply,
                }],
                kind: TextureLayerKind::Fill {
                    color,
                    roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32).unwrap_or(0.88),
                    metallic: kw.get("metal").or_else(|| kw.get("metallic")).and_then(DslVal::as_f32).unwrap_or(0.0),
                    height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.05),
                    emissive: None,
                    emissive_strength: 0.0,
                },
            });
        }
        stage_name @ ("dust" | "top_down" | "moss") => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let default_col = if stage_name == "moss" { "#4a6338" } else { "#ccc8be" };
            let color = arg_str(pos, kw, 0, "color").unwrap_or(default_col).to_string();
            let dir = kw.get("dir").and_then(DslVal::as_vec3).unwrap_or([0.0, 1.0, 0.0]);
            stack.layers.push(TextureLayer3D {
                name: stage_name.to_string(),
                visible: true,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.85),
                blend_mode: crate::photo_ops::BlendMode::Normal,
                height_blend: HeightBlendMode::Add,
                projection: ProjectionMode3D::Uv,
                uv_transform: UvTransform2D::default(),
                height_mask: None,
                masks: vec![SmartMaskOp::TopDown {
                    direction: dir,
                    threshold: kw.get("threshold").and_then(DslVal::as_f32).unwrap_or(0.6),
                    softness: kw.get("softness").and_then(DslVal::as_f32).unwrap_or(0.25),
                    height_bias: kw.get("height_bias").and_then(DslVal::as_f32).unwrap_or(0.15),
                    noise_breakup: kw.get("noise").and_then(DslVal::as_f32).unwrap_or(0.22),
                    seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(23.0).max(0.0) as u32,
                    combine: MaskCombineMode::Multiply,
                }],
                kind: TextureLayerKind::Fill {
                    color,
                    roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32).unwrap_or(0.92),
                    metallic: 0.0,
                    height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.06),
                    emissive: None,
                    emissive_strength: 0.0,
                },
            });
        }
        "rust" | "dripping_rust" => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let color = arg_str(pos, kw, 0, "color").unwrap_or("#8c381c").to_string();
            stack.layers.push(TextureLayer3D {
                name: "dripping_rust".into(),
                visible: true,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.9),
                blend_mode: crate::photo_ops::BlendMode::Normal,
                height_blend: HeightBlendMode::Add,
                projection: ProjectionMode3D::Uv,
                uv_transform: UvTransform2D::default(),
                height_mask: None,
                masks: vec![SmartMaskOp::DrippingRust {
                    spreading: kw.get("spreading").or_else(|| kw.get("level")).and_then(DslVal::as_f32).unwrap_or(0.5),
                    contrast: kw.get("contrast").and_then(DslVal::as_f32).unwrap_or(0.5),
                    drips_intensity: kw.get("drips").and_then(DslVal::as_f32).unwrap_or(0.6),
                    drips_samples: kw.get("samples").and_then(DslVal::as_f32).unwrap_or(14.0).clamp(4.0, 32.0) as u8,
                    axis: 1,
                    seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(31.0).max(0.0) as u32,
                    combine: MaskCombineMode::Multiply,
                }],
                kind: TextureLayerKind::Fill {
                    color,
                    roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32).unwrap_or(0.84),
                    metallic: kw.get("metal").or_else(|| kw.get("metallic")).and_then(DslVal::as_f32).unwrap_or(0.05),
                    height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.1),
                    emissive: None,
                    emissive_strength: 0.0,
                },
            });
        }
        "stamp" => {
            let stack = ensure_texture_stack(&mut obj, kw);
            let origin = pos.first().and_then(DslVal::as_vec3).or_else(|| kw.get("origin").and_then(DslVal::as_vec3)).unwrap_or([0.0, 0.0, 1.0]);
            let direction = pos.get(1).and_then(DslVal::as_vec3).or_else(|| kw.get("dir").and_then(DslVal::as_vec3)).unwrap_or([0.0, 0.0, 1.0]);
            let sz = kw.get("size").and_then(DslVal::as_f32).unwrap_or(0.4);
            let shape = match kw.get("shape").and_then(DslVal::as_str).unwrap_or("circle").to_ascii_lowercase().as_str() {
                "square" => DecalStampShape::Square,
                "ring" => DecalStampShape::Ring,
                "star" => DecalStampShape::Star,
                "cross" => DecalStampShape::Cross,
                "bolt" => DecalStampShape::Bolt,
                "scratch" => DecalStampShape::Scratch,
                _ => DecalStampShape::Circle,
            };
            let symmetry = if let Some(ax_s) = kw.get("mirror").and_then(DslVal::as_str) {
                let axis = match ax_s.to_ascii_lowercase().as_str() {
                    "y" => 1,
                    "z" => 2,
                    _ => 0,
                };
                SymmetryMode3D::Mirror { axis, plane_offset: 0.0 }
            } else if let Some(rad_n) = kw.get("radial").and_then(DslVal::as_f32) {
                SymmetryMode3D::Radial { axis: 1, count: rad_n.clamp(2.0, 16.0) as u8, center: [0.0; 3] }
            } else {
                SymmetryMode3D::None
            };
            stack.layers.push(TextureLayer3D {
                name: "stamp".into(),
                visible: true,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                blend_mode: crate::photo_ops::BlendMode::Normal,
                height_blend: HeightBlendMode::Add,
                projection: ProjectionMode3D::Uv,
                uv_transform: UvTransform2D::default(),
                height_mask: None,
                masks: Vec::new(),
                kind: TextureLayerKind::Decal {
                    origin,
                    direction,
                    up: kw.get("up").and_then(DslVal::as_vec3).unwrap_or([0.0, 1.0, 0.0]),
                    size: [sz, sz],
                    depth: kw.get("depth").and_then(DslVal::as_f32).unwrap_or(sz * 1.5),
                    shape,
                    image_path: kw.get("image").and_then(DslVal::as_str).map(ToOwned::to_owned),
                    color: kw.get("color").and_then(DslVal::as_str).unwrap_or("#ea5829").to_string(),
                    roughness: kw.get("rough").and_then(DslVal::as_f32).unwrap_or(0.35),
                    metallic: kw.get("metal").and_then(DslVal::as_f32).unwrap_or(0.0),
                    height: kw.get("height").and_then(DslVal::as_f32).unwrap_or(0.25),
                    symmetry,
                },
            });
        }
        "paint_uv" => {
            let paint = ensure_uv_paint(&mut obj);
            if let Some(base) = arg_str(pos, kw, 0, "base").or_else(|| kw.get("color").and_then(DslVal::as_str)) {
                paint.base_color = base.to_string();
            }
            if let Some(sz) = kw.get("size").or_else(|| pos.get(1)).and_then(DslVal::as_f32) {
                paint.size = sz.clamp(32.0, 1024.0) as u32;
            }
            if let Some(r) = kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32) {
                paint.base_roughness = Some(r);
            }
        }
        "paint_ellipse" => {
            let paint = ensure_uv_paint(&mut obj);
            let center = kw.get("center").and_then(DslVal::as_vec2).unwrap_or([
                arg_f32(pos, kw, 0, "u", 0.5),
                arg_f32(pos, kw, 1, "v", 0.5),
            ]);
            let radii = kw.get("radii").and_then(DslVal::as_vec2).unwrap_or([
                arg_f32(pos, kw, 2, "rx", 0.1),
                arg_f32(pos, kw, 3, "ry", 0.1),
            ]);
            paint.layers.push(UvPaintLayer::Ellipse {
                center,
                radii,
                rotation_deg: kw.get("rot").or_else(|| kw.get("rotation_deg")).and_then(DslVal::as_f32).unwrap_or(0.0),
                color: arg_str(pos, kw, 4, "color").unwrap_or("#f28a9a").to_string(),
                feather: kw.get("feather").and_then(DslVal::as_f32).unwrap_or(0.04),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                mirror_u: kw.get("mirror_u").or_else(|| kw.get("mirror")).and_then(DslVal::as_bool).unwrap_or(false),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_iris" => {
            let paint = ensure_uv_paint(&mut obj);
            let center = kw.get("center").and_then(DslVal::as_vec2).unwrap_or([
                arg_f32(pos, kw, 0, "u", 0.38),
                arg_f32(pos, kw, 1, "v", 0.52),
            ]);
            paint.layers.push(UvPaintLayer::RadialIris {
                center,
                radius: arg_f32(pos, kw, 2, "r", 0.08),
                iris_color: arg_str(pos, kw, 3, "color").or_else(|| kw.get("iris_color").and_then(DslVal::as_str)).unwrap_or("#3ca868").to_string(),
                outer_color: kw.get("outer").or_else(|| kw.get("outer_color")).and_then(DslVal::as_str).unwrap_or("#18242e").to_string(),
                pupil_color: kw.get("pupil").or_else(|| kw.get("pupil_color")).and_then(DslVal::as_str).unwrap_or("#08090c").to_string(),
                pupil_ratio: kw.get("pupil_ratio").and_then(DslVal::as_f32).unwrap_or(0.42),
                catchlight_offset: kw.get("catchlight_offset").and_then(DslVal::as_vec2).unwrap_or([-0.28, -0.28]),
                catchlight_radius: kw.get("catchlight_radius").and_then(DslVal::as_f32).unwrap_or(0.22),
                mirror_u: kw.get("mirror_u").or_else(|| kw.get("mirror")).and_then(DslVal::as_bool).unwrap_or(false),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_stripes" => {
            let paint = ensure_uv_paint(&mut obj);
            paint.layers.push(UvPaintLayer::StripeBand {
                axis: kw.get("axis").and_then(DslVal::as_str).unwrap_or("u").to_string(),
                frequency: kw.get("freq").or_else(|| kw.get("frequency")).and_then(DslVal::as_f32).unwrap_or(6.0),
                duty: kw.get("duty").and_then(DslVal::as_f32).unwrap_or(0.34),
                phase: kw.get("phase").and_then(DslVal::as_f32).unwrap_or(0.0),
                wave_amp: kw.get("wave").or_else(|| kw.get("wave_amp")).and_then(DslVal::as_f32).unwrap_or(0.0),
                wave_freq: kw.get("wave_freq").and_then(DslVal::as_f32).unwrap_or(2.0),
                u_bounds: kw.get("u_bounds").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]),
                v_bounds: kw.get("v_bounds").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]),
                color: arg_str(pos, kw, 0, "color").unwrap_or("#6b4423").to_string(),
                feather: kw.get("feather").and_then(DslVal::as_f32).unwrap_or(0.04),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.85),
                mirror_u: kw.get("mirror_u").or_else(|| kw.get("mirror")).and_then(DslVal::as_bool).unwrap_or(false),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_chevron" => {
            let paint = ensure_uv_paint(&mut obj);
            let center = kw.get("center").and_then(DslVal::as_vec2).unwrap_or([
                arg_f32(pos, kw, 0, "u", 0.5),
                arg_f32(pos, kw, 1, "v", 0.25),
            ]);
            paint.layers.push(UvPaintLayer::Chevron {
                center,
                width: arg_f32(pos, kw, 2, "w", 0.24),
                height: arg_f32(pos, kw, 3, "h", 0.14),
                thickness: kw.get("thickness").and_then(DslVal::as_f32).unwrap_or(0.018),
                count: kw.get("count").and_then(DslVal::as_f32).unwrap_or(3.0).clamp(1.0, 7.0) as u8,
                color: arg_str(pos, kw, 4, "color").unwrap_or("#5c381c").to_string(),
                feather: kw.get("feather").and_then(DslVal::as_f32).unwrap_or(0.015),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.9),
                mirror_u: kw.get("mirror_u").or_else(|| kw.get("mirror")).and_then(DslVal::as_bool).unwrap_or(false),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_gradient" => {
            let paint = ensure_uv_paint(&mut obj);
            paint.layers.push(UvPaintLayer::Gradient {
                start: kw.get("start").and_then(DslVal::as_vec2).unwrap_or([0.0, 0.0]),
                end: kw.get("end").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]),
                color_start: arg_str(pos, kw, 0, "color_start").unwrap_or("#ffffff").to_string(),
                color_end: arg_str(pos, kw, 1, "color_end").unwrap_or("#d4a472").to_string(),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_fur" => {
            let paint = ensure_uv_paint(&mut obj);
            paint.layers.push(UvPaintLayer::NoiseFur {
                color: arg_str(pos, kw, 0, "color").unwrap_or("#b87a42").to_string(),
                scale_u: kw.get("scale_u").and_then(DslVal::as_f32).unwrap_or(48.0),
                scale_v: kw.get("scale_v").and_then(DslVal::as_f32).unwrap_or(12.0),
                seed: kw.get("seed").and_then(DslVal::as_f32).unwrap_or(17.0).max(0.0) as u32,
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(0.22),
                u_bounds: kw.get("u_bounds").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]),
                v_bounds: kw.get("v_bounds").and_then(DslVal::as_vec2).unwrap_or([0.0, 1.0]),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        "paint_stroke" => {
            let paint = ensure_uv_paint(&mut obj);
            let mut pts = Vec::new();
            if let Some(DslVal::List(arr)) = pos.first().or_else(|| kw.get("points")) {
                for item in arr {
                    if let Some(p) = item.as_vec2() {
                        pts.push(p);
                    }
                }
            }
            paint.layers.push(UvPaintLayer::StrokePath {
                points: pts,
                width: kw.get("w").or_else(|| kw.get("width")).and_then(DslVal::as_f32).unwrap_or(0.016),
                color: arg_str(pos, kw, 1, "color").unwrap_or("#1a1216").to_string(),
                feather: kw.get("feather").and_then(DslVal::as_f32).unwrap_or(0.008),
                opacity: kw.get("opacity").and_then(DslVal::as_f32).unwrap_or(1.0),
                mirror_u: kw.get("mirror_u").or_else(|| kw.get("mirror")).and_then(DslVal::as_bool).unwrap_or(false),
                roughness: kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32),
            });
        }
        other => {
            return Err(ZStudioError::invalid_arg(
                format!("unknown 3D DSL pipe stage `{other}`"),
                "Valid stages: `at`, `move`, `rot`, `scale`, `pivot`, `mirror`, `on`, `align`, `array_linear`, `array_radial`, `scatter`, `morph`, `lod`, `rig`, `union`, `cut`, `intersect`, `bevel`, `shell`, `solidify`, `subsurf`, `extrude_faces`, `inset`, `deform`, `decimate`, `simplify`, `unwrap_uv`, `mat`, `paint_uv`, `paint_ellipse`, `paint_iris`, `paint_stripes`, `paint_chevron`, `paint_gradient`, `paint_fur`, `paint_stroke`, `paint_layer`, `wear`, `dirt`, `dust`, `moss`, `rust`, `stamp`, `spin`, `bob`, `sway`, `kf`, `loop_mode`.",
            ));
        }
    }

    Ok(DslVal::Obj(Box::new(obj)))
}

fn ensure_uv_paint(obj: &mut Object3D) -> &mut UvPaintSpec {
    obj.material.paint_uv.get_or_insert_with(|| {
        Box::new(UvPaintSpec {
            base_color: obj.material.color.clone(),
            size: DEFAULT_UV_PAINT_DIM,
            base_roughness: None,
            layers: Vec::new(),
        })
    })
}

fn build_dsl_keyframe(t: f32, kw: &BTreeMap<String, DslVal>) -> Keyframe3D {
    let interpolation = match kw
        .get("interp")
        .or_else(|| kw.get("interpolation"))
        .and_then(DslVal::as_str)
        .unwrap_or("linear")
        .to_ascii_lowercase()
        .as_str()
    {
        "step" => KeyframeInterpolation3D::Step,
        "cubic" | "cubic_spline" | "cubicspline" => KeyframeInterpolation3D::CubicSpline,
        _ => KeyframeInterpolation3D::Linear,
    };
    Keyframe3D {
        time_sec: t,
        position: kw
            .get("pos")
            .or_else(|| kw.get("position"))
            .or_else(|| kw.get("translation"))
            .and_then(DslVal::as_vec3),
        rotation_deg: kw
            .get("rot")
            .or_else(|| kw.get("rotation_deg"))
            .or_else(|| kw.get("rotation"))
            .and_then(DslVal::as_vec3),
        rotation_quat: None,
        scale: kw.get("scale").and_then(DslVal::as_vec3),
        easing: parse_easing_3d(
            kw.get("ease")
                .or_else(|| kw.get("easing"))
                .and_then(DslVal::as_str)
                .unwrap_or("ease_in_out"),
        ),
        interpolation,
        in_tangent: kw.get("in_tan").and_then(DslVal::as_vec3),
        out_tangent: kw.get("out_tan").and_then(DslVal::as_vec3),
    }
}

fn ensure_texture_stack<'a>(
    obj: &'a mut Object3D,
    kw: &BTreeMap<String, DslVal>,
) -> &'a mut TextureStackSpec {
    let stack = obj
        .texture_stack
        .get_or_insert_with(|| Box::new(TextureStackSpec {
            size: 256,
            ..Default::default()
        }));
    if let Some(sz) = kw.get("size").and_then(DslVal::as_f32)
        && sz >= 32.0
    {
        stack.size = (sz as u32).clamp(32, 1024);
    }
    stack
}

fn parse_dsl_projection(kw: &BTreeMap<String, DslVal>) -> ProjectionMode3D {
    let mode = kw
        .get("proj")
        .or_else(|| kw.get("projection"))
        .and_then(DslVal::as_str)
        .unwrap_or("uv")
        .to_ascii_lowercase();
    let scale = kw.get("scale").and_then(DslVal::as_f32).unwrap_or(1.5);
    match mode.as_str() {
        "triplanar" => ProjectionMode3D::Triplanar {
            scale,
            sharpness: kw.get("sharpness").and_then(DslVal::as_f32).unwrap_or(4.0),
            offset: [0.0; 3],
        },
        "cylindrical" | "cyl" => ProjectionMode3D::Cylindrical {
            axis: 1,
            scale_u: scale,
            scale_v: scale,
        },
        "spherical" | "sphere" => ProjectionMode3D::Spherical {
            scale_u: scale,
            scale_v: scale,
        },
        "box" | "box6" => ProjectionMode3D::Box6 {
            scale,
            offset: [0.0; 3],
        },
        "warp" => ProjectionMode3D::Warp {
            scale,
            warp_strength: 0.14,
            warp_freq: 3.5,
            seed: 42,
        },
        _ => ProjectionMode3D::Uv,
    }
}

fn push_mesh_op(obj: &mut Object3D, op: MeshOp3D) {
    match &mut obj.geometry {
        Some(Primitive3D::MeshOps { ops, .. }) => {
            ops.push(op);
        }
        Some(_) => {
            if let Some(base) = obj.geometry.take() {
                obj.geometry = Some(Primitive3D::MeshOps {
                    base: Box::new(base),
                    ops: vec![op],
                });
            }
        }
        None => {
            for ch in &mut obj.children {
                push_mesh_op(ch, op.clone());
            }
        }
    }
}

fn apply_material_value_to_dsl(lhs: DslVal, mat: &Material3D) -> ZStudioResult<DslVal> {
    let mut obj = match lhs {
        DslVal::Obj(o) => *o,
        DslVal::List(items) => {
            let mut children = Vec::new();
            for item in items {
                item.collect_objects(&mut children);
            }
            Object3D {
                children,
                ..Default::default()
            }
        }
        other => {
            return Err(ZStudioError::invalid_arg(
                format!("cannot pipe non-geometry value {other:?} into material"),
                "Pipe `|` material stages operate on 3D geometry objects or lists of objects.",
            ));
        }
    };
    obj.material = mat.clone();
    if obj.geometry.is_none() && !obj.children.is_empty() {
        for ch in &mut obj.children {
            ch.material = mat.clone();
        }
    }
    Ok(DslVal::Obj(Box::new(obj)))
}

fn apply_material_args(
    mat: &mut Material3D,
    pos: &[DslVal],
    kw: &BTreeMap<String, DslVal>,
) {
    if let Some(base) = pos
        .first()
        .and_then(DslVal::as_mat)
        .or_else(|| {
            kw.get("base")
                .or_else(|| kw.get("mat"))
                .or_else(|| kw.get("material"))
                .and_then(DslVal::as_mat)
        })
    {
        *mat = base.clone();
    }
    if let Some(c) = pos.first().and_then(DslVal::as_str)
        .or_else(|| kw.get("color").and_then(DslVal::as_str))
        .or_else(|| kw.get("albedo").and_then(DslVal::as_str))
    {
        mat.color = c.to_string();
    }
    if let Some(c) = kw.get("secondary").or_else(|| kw.get("secondary_color")).and_then(DslVal::as_str) {
        mat.secondary_color = Some(c.to_string());
    }
    if let Some(v) = kw.get("metal").or_else(|| kw.get("metallic")).and_then(DslVal::as_f32) {
        mat.metallic = v;
    }
    if let Some(v) = kw.get("rough").or_else(|| kw.get("roughness")).and_then(DslVal::as_f32) {
        mat.roughness = v;
    }
    if let Some(v) = kw.get("clearcoat").and_then(DslVal::as_f32) {
        mat.clearcoat = v;
    }
    if let Some(v) = kw.get("cc_rough").or_else(|| kw.get("clearcoat_roughness")).and_then(DslVal::as_f32) {
        mat.clearcoat_roughness = v;
    }
    if let Some(v) = kw.get("aniso").or_else(|| kw.get("anisotropy")).and_then(DslVal::as_f32) {
        mat.anisotropy = v;
    }
    if let Some(v) = kw.get("aniso_rot").or_else(|| kw.get("anisotropy_rotation_deg")).and_then(DslVal::as_f32) {
        mat.anisotropy_rotation_deg = v;
    }
    if let Some(v) = kw.get("dispersion").or_else(|| kw.get("disp")).and_then(DslVal::as_f32) {
        mat.dispersion = v;
    }
    if let Some(v) = kw.get("spec").or_else(|| kw.get("specular_intensity")).and_then(DslVal::as_f32) {
        mat.specular_intensity = v;
    }
    if let Some(c) = kw.get("spec_color").or_else(|| kw.get("specular_color")).and_then(DslVal::as_str) {
        mat.specular_color = Some(c.to_string());
    }
    if let Some(v) = kw.get("alpha_cutoff").and_then(DslVal::as_f32) {
        mat.alpha_cutoff = Some(v);
    }
    if let Some(v) = kw.get("shadow_catcher").and_then(DslVal::as_bool) {
        mat.shadow_catcher = v;
    }
    if let Some(v) = kw.get("unlit").and_then(DslVal::as_bool) {
        mat.unlit = v;
    }
    if let Some(v) = kw.get("trans").or_else(|| kw.get("transmission")).and_then(DslVal::as_f32) {
        mat.transmission = v;
    }
    if let Some(v) = kw.get("ior").and_then(DslVal::as_f32) {
        mat.ior = v;
    }
    if let Some(v) = kw.get("thickness").and_then(DslVal::as_f32) {
        mat.thickness = v;
    }
    if let Some(c) = kw.get("attenuation").or_else(|| kw.get("attenuation_color")).and_then(DslVal::as_str) {
        mat.attenuation_color = Some(c.to_string());
    }
    if let Some(v) = kw.get("atten_dist").or_else(|| kw.get("attenuation_distance")).and_then(DslVal::as_f32) {
        mat.attenuation_distance = v;
    }
    if let Some(v) = kw.get("sheen").and_then(DslVal::as_f32) {
        mat.sheen = v;
    }
    if let Some(v) = kw.get("sheen_rough").or_else(|| kw.get("sheen_roughness")).and_then(DslVal::as_f32) {
        mat.sheen_roughness = v;
    }
    if let Some(c) = kw.get("sheen_color").and_then(DslVal::as_str) {
        mat.sheen_color = Some(c.to_string());
    }
    if let Some(v) = kw.get("irid").or_else(|| kw.get("iridescence")).and_then(DslVal::as_f32) {
        mat.iridescence = v;
    }
    if let Some(v) = kw.get("irid_ior").or_else(|| kw.get("iridescence_ior")).and_then(DslVal::as_f32) {
        mat.iridescence_ior = v;
    }
    if let Some(v) = kw.get("irid_thickness").or_else(|| kw.get("iridescence_thickness_nm")).and_then(DslVal::as_f32) {
        mat.iridescence_thickness_nm = v;
    }
    if let Some(v) = kw.get("sss").or_else(|| kw.get("subsurface")).and_then(DslVal::as_f32) {
        mat.subsurface = v;
    }
    if let Some(c) = kw.get("sss_color").or_else(|| kw.get("subsurface_color")).and_then(DslVal::as_str) {
        mat.subsurface_color = Some(c.to_string());
    }
    if let Some(v) = kw.get("rim").or_else(|| kw.get("rim_strength")).and_then(DslVal::as_f32) {
        mat.rim_strength = v;
    }
    if let Some(v) = kw.get("bump").or_else(|| kw.get("bump_strength")).and_then(DslVal::as_f32) {
        mat.bump_strength = v;
    }
    if let Some(v) = kw.get("triplanar").and_then(DslVal::as_bool) {
        mat.triplanar = v;
    }
    if let Some(v) = kw.get("normal_scale").and_then(DslVal::as_f32) {
        mat.normal_scale = v;
    }
    if let Some(v) = kw.get("height_scale").and_then(DslVal::as_f32) {
        mat.height_scale = v;
    }
    if let Some(v) = kw.get("uv_scale") {
        if let Some(s) = v.as_f32() {
            mat.uv_transform.scale = [s, s];
        } else if let DslVal::List(ref items) = *v
            && items.len() >= 2
            && let (Some(sx), Some(sy)) = (items[0].as_f32(), items[1].as_f32())
        {
            mat.uv_transform.scale = [sx, sy];
        }
    }
    if let Some(v) = kw.get("uv_rot").or_else(|| kw.get("uv_rotation")).and_then(DslVal::as_f32) {
        mat.uv_transform.rotation_deg = v;
    }
    if let Some(DslVal::List(items)) = kw.get("uv_offset")
        && items.len() >= 2
        && let (Some(ox), Some(oy)) = (items[0].as_f32(), items[1].as_f32())
    {
        mat.uv_transform.offset = [ox, oy];
    }
    if let Some(p) = kw.get("map_albedo").or_else(|| kw.get("base_color_map")).and_then(DslVal::as_str) {
        mat.base_color_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_normal").or_else(|| kw.get("normal_map")).and_then(DslVal::as_str) {
        mat.normal_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_mr").or_else(|| kw.get("metallic_roughness_map")).and_then(DslVal::as_str) {
        mat.metallic_roughness_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_rough").or_else(|| kw.get("roughness_map")).and_then(DslVal::as_str) {
        mat.roughness_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_metal").or_else(|| kw.get("metallic_map")).and_then(DslVal::as_str) {
        mat.metallic_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_ao").or_else(|| kw.get("ao_map")).and_then(DslVal::as_str) {
        mat.ao_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_height").or_else(|| kw.get("height_map")).and_then(DslVal::as_str) {
        mat.height_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("map_emissive").or_else(|| kw.get("emissive_map")).and_then(DslVal::as_str) {
        mat.emissive_map_path = Some(p.to_string());
    }
    if let Some(p) = kw.get("preset").or_else(|| kw.get("mat_preset")).or_else(|| kw.get("material_preset")).and_then(DslVal::as_str) {
        mat.material_preset = Some(p.to_string());
    }
    if let Some(v) = kw.get("mat_seed").or_else(|| kw.get("material_seed")).and_then(DslVal::as_f32) {
        mat.material_seed = v.max(0.0) as u32;
    }
    if let Some(v) = kw.get("mat_size").or_else(|| kw.get("material_size")).and_then(DslVal::as_f32) {
        mat.material_size = v.max(32.0) as u32;
    }
    if let Some(c) = kw.get("emissive").and_then(DslVal::as_str) {
        mat.emissive = Some(c.to_string());
        if mat.emissive_strength <= 0.0 {
            mat.emissive_strength = 1.0;
        }
    }
    if let Some(v) = kw.get("emissive_strength").and_then(DslVal::as_f32) {
        mat.emissive_strength = v;
    }
    if let Some(v) = kw.get("opacity").and_then(DslVal::as_f32) {
        mat.opacity = v;
    }
    if let Some(v) = kw.get("double_sided").and_then(DslVal::as_bool) {
        mat.double_sided = v;
    }
    if let Some(v) = kw.get("flat").or_else(|| kw.get("flat_shading")).and_then(DslVal::as_bool) {
        mat.flat_shading = v;
    }
    if let Some(t) = kw.get("tex").or_else(|| kw.get("texture")).and_then(DslVal::as_str) {
        mat.texture = match t.to_ascii_lowercase().as_str() {
            "checker" => ProceduralTexture3D::Checker,
            "grid" => ProceduralTexture3D::Grid,
            "brushed_metal" | "brushed" => ProceduralTexture3D::BrushedMetal,
            "marble" => ProceduralTexture3D::Marble,
            "wood" => ProceduralTexture3D::Wood,
            "carbon" => ProceduralTexture3D::Carbon,
            "dots" => ProceduralTexture3D::Dots,
            "fbm" | "fbm_noise" | "noise" => ProceduralTexture3D::FbmNoise,
            "voronoi" | "cellular" | "stone" => ProceduralTexture3D::Voronoi,
            "brick" => ProceduralTexture3D::Brick,
            "fabric" | "cloth" | "weave" => ProceduralTexture3D::Fabric,
            _ => ProceduralTexture3D::None,
        };
    }
    if let Some(v) = kw.get("tex_scale").or_else(|| kw.get("texture_scale")).and_then(DslVal::as_f32) {
        mat.texture_scale = v;
    }
}

fn arg_f64(pos: &[DslVal], kw: &BTreeMap<String, DslVal>, idx: usize, key: &str, default: f64) -> f64 {
    kw.get(key)
        .and_then(DslVal::as_f64)
        .or_else(|| pos.get(idx).and_then(DslVal::as_f64))
        .unwrap_or(default)
}

fn arg_f32(pos: &[DslVal], kw: &BTreeMap<String, DslVal>, idx: usize, key: &str, default: f32) -> f32 {
    arg_f64(pos, kw, idx, key, f64::from(default)) as f32
}

fn arg_str<'a>(pos: &'a [DslVal], kw: &'a BTreeMap<String, DslVal>, idx: usize, key: &str) -> Option<&'a str> {
    kw.get(key)
        .and_then(DslVal::as_str)
        .or_else(|| pos.get(idx).and_then(DslVal::as_str))
}

fn extract_vec3_args(pos: &[DslVal], kw: &BTreeMap<String, DslVal>, fallback: [f32; 3]) -> [f32; 3] {
    if let Some(v) = pos.first().and_then(|v| match v {
        DslVal::List(_) => v.as_vec3(),
        _ => None,
    }) {
        return v;
    }
    [
        arg_f32(pos, kw, 0, "x", fallback[0]),
        arg_f32(pos, kw, 1, "y", fallback[1]),
        arg_f32(pos, kw, 2, "z", fallback[2]),
    ]
}

fn parse_env_preset(s: &str) -> EnvironmentPreset3D {
    match s.to_ascii_lowercase().as_str() {
        "daylight" => EnvironmentPreset3D::Daylight,
        "sunset" => EnvironmentPreset3D::Sunset,
        "overcast" => EnvironmentPreset3D::Overcast,
        "night_neon" | "neon" => EnvironmentPreset3D::NightNeon,
        "clean_white" | "white" => EnvironmentPreset3D::CleanWhite,
        "void" => EnvironmentPreset3D::Void,
        _ => EnvironmentPreset3D::Studio,
    }
}

fn parse_view_preset(s: &str) -> ViewPreset3D {
    match s.to_ascii_lowercase().as_str() {
        "front" => ViewPreset3D::Front,
        "back" => ViewPreset3D::Back,
        "left" => ViewPreset3D::Left,
        "right" => ViewPreset3D::Right,
        "top" => ViewPreset3D::Top,
        "quad" => ViewPreset3D::Quad,
        "custom" => ViewPreset3D::Custom,
        _ => ViewPreset3D::Iso,
    }
}

fn parse_shading_mode(s: &str) -> ShadingMode3D {
    match s.to_ascii_lowercase().as_str() {
        "path_trace" | "pathtrace" => ShadingMode3D::PathTrace,
        "cel_toon" | "toon" => ShadingMode3D::CelToon,
        "clay" => ShadingMode3D::Clay,
        "normal" => ShadingMode3D::Normal,
        "wireframe" => ShadingMode3D::Wireframe,
        _ => ShadingMode3D::Pbr,
    }
}

fn parse_axis_3d(s: &str) -> Axis3D {
    match s.to_ascii_lowercase().as_str() {
        "x" => Axis3D::X,
        "z" => Axis3D::Z,
        _ => Axis3D::Y,
    }
}

fn parse_easing_3d(s: &str) -> Easing3D {
    match s.to_ascii_lowercase().as_str() {
        "linear" => Easing3D::Linear,
        "ease_in" => Easing3D::EaseIn,
        "ease_out" => Easing3D::EaseOut,
        "smooth_step" | "smoothstep" => Easing3D::SmoothStep,
        "step" => Easing3D::Step,
        _ => Easing3D::EaseInOut,
    }
}

fn parse_loop_mode(s: &str) -> LoopMode3D {
    match s.to_ascii_lowercase().as_str() {
        "clamp" => LoopMode3D::Clamp,
        "ping_pong" | "pingpong" => LoopMode3D::PingPong,
        _ => LoopMode3D::Loop,
    }
}

fn parse_part_match_mode(s: &str) -> PartMatchMode3D {
    match s.to_ascii_lowercase().as_str() {
        "exact" => PartMatchMode3D::Exact,
        "prefix" => PartMatchMode3D::Prefix,
        "suffix" => PartMatchMode3D::Suffix,
        "glob" | "wildcard" => PartMatchMode3D::Glob,
        _ => PartMatchMode3D::Contains,
    }
}

/// Compiles a `ZStudio-Pipe` parametric 3D script (with optional existing scene part bindings
/// for incremental stateful editing) into a typed `CompiledDsl3D`.
pub fn compile_zstudio_dsl(
    src: &str,
    existing_parts: &BTreeMap<String, Object3D>,
) -> ZStudioResult<CompiledDsl3D> {
    let tokens = lex_dsl(src)?;
    let mut parser = Parser::new(tokens);
    let stmts = parser.parse_program()?;
    let mut ctx = EvalCtx::new(existing_parts);

    for stmt in stmts {
        match stmt {
            Stmt::Def { name, params, body } => {
                ctx.macros.insert(name, MacroDef { params, body });
            }
            Stmt::Assign { name, expr } => {
                let val = ctx.eval_expr(&expr)?;
                ctx.vars.insert(name.clone(), val.clone());
                // Re-assigning a variable (e.g. `a = a | cut(b)`) produces a fresh active part.
                ctx.consumed_named_parts.remove(&name);
                // Names starting with `_` are private local helpers (not emitted to scene).
                if !name.starts_with('_') {
                    let mut collected = Vec::new();
                    val.collect_objects(&mut collected);
                    if collected.len() == 1 {
                        let mut single = collected.remove(0);
                        if single.id.is_none() {
                            single.id = Some(name.clone());
                        }
                        ctx.named_parts.insert(name, single);
                    } else if !collected.is_empty() {
                        ctx.named_parts.insert(
                            name.clone(),
                            Object3D {
                                id: Some(name),
                                children: collected,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
            Stmt::Expr(expr) => {
                let val = ctx.eval_expr(&expr)?;
                val.collect_objects(&mut ctx.anonymous_parts);
            }
        }
    }

    for consumed in &ctx.consumed_named_parts {
        ctx.named_parts.remove(consumed);
    }

    let _ = Vec3::ZERO;
    Ok(CompiledDsl3D {
        named_parts: ctx.named_parts,
        anonymous_parts: ctx.anonymous_parts,
        part_animations: ctx.part_animations,
        part_groups: ctx.part_groups,
        skeletons: ctx.skeletons,
        clips: ctx.clips,
        mixer_actions: ctx.mixer_actions,
        clipping_planes: ctx.clipping_planes,
        decals: ctx.decals,
        camera: ctx.camera,
        view: ctx.view,
        shading: ctx.shading,
        environment: ctx.environment,
        lights: ctx.lights,
        fog: ctx.fog,
        background_top: ctx.background_top,
        background_bottom: ctx.background_bottom,
        ground_grid: ctx.ground_grid,
        shadow_catcher_ground: ctx.shadow_catcher_ground,
        post: ctx.post,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csg_consumes_named_operands_without_hiding_spatial_references() {
        let script = r##"
blank = box(8,2.4,5.6)
bore = cyl(1.35,4)
block = blank | cut(bore) | bevel("csg_seam", 0.16) | mat(color="#a8adb4", metal=0.88, rough=0.3)
"##;
        let compiled = compile_zstudio_dsl(script, &BTreeMap::new()).expect("compile csg dsl");
        let keys: Vec<&String> = compiled.named_parts.keys().collect();
        assert_eq!(keys, vec!["block"], "blank & bore must be consumed by cut()");

        // Spatial `on(...)` reference must NOT consume base object
        let stacked = "base = box(2,1,2)\ntop = box(1,1,1) | on(base)\n";
        let compiled_stack = compile_zstudio_dsl(stacked, &BTreeMap::new()).expect("compile stack");
        let stack_keys: Vec<&String> = compiled_stack.named_parts.keys().collect();
        assert_eq!(stack_keys, vec!["base", "top"]);

        // Re-assigning the same variable (`a = a | cut(b)`) keeps `a` active and hides `b`
        let reassign = "a = box(4,2,4)\nb = cyl(0.8,3)\na = a | cut(b)\n";
        let compiled_re = compile_zstudio_dsl(reassign, &BTreeMap::new()).expect("compile reassign");
        let re_keys: Vec<&String> = compiled_re.named_parts.keys().collect();
        assert_eq!(re_keys, vec!["a"]);
    }

    #[test]
    fn first_class_material_constructor_and_macro_pipe_work() {
        let script = r##"
def skin(): mat(color="#ba805f", rough=0.58)
cloth = mat(color="#efe9dc", rough=0.82)
head = sphere(0.5) | skin()
torso = box(1,1,0.5) | mat(cloth, rough=0.45)
"##;
        let compiled = compile_zstudio_dsl(script, &BTreeMap::new()).expect("compile mat dsl");
        let head = compiled.named_parts.get("head").expect("head part");
        assert_eq!(head.material.color, "#ba805f");
        assert!((head.material.roughness - 0.58).abs() < 1e-4);

        let torso = compiled.named_parts.get("torso").expect("torso part");
        assert_eq!(torso.material.color, "#efe9dc");
        assert!((torso.material.roughness - 0.45).abs() < 1e-4);
    }
}
