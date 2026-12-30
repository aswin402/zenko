//! Native Pure-Rust Organic Parametric `(u, v) -> (x, y, z)` Sculpting & Declarative UV Character Painting.
//!
//! Zero external crates, zero regex, zero `.unwrap()` in production:
//! - Compiled deterministic recursive-descent math expression engine (`MathExpr`) with `u`/`v` variables,
//!   trig/hyperbolic/smoothstep/mix/clamp/noise/fbm functions, and bounded AST depth.
//! - Generic parametric grid builder (`build_parametric_grid_mesh`) shared by both
//!   `Primitive3D::ParametricSurface` and `ZStudio-Pipe` `surface_fn("...")` DSL macros — with
//!   seam-free normal welding across closed `u`/`v`, optional polar end-caps, and outward winding verification.
//! - Parallel multi-core declarative UV texture painter (`UvPaintSpec` + `UvPaintLayer`) supporting
//!   feathered ellipses, multi-ring anime/stylized irises with catchlights, tabby stripes, forehead chevrons,
//!   directional gradients, anisotropic fur micro-strands, and tapered capsule brush strokes with optional
//!   `mirror_u` bilateral symmetry and per-layer roughness synthesis.

use super::constants::{
    DEFAULT_UV_PAINT_DIM, MAX_PARAMETRIC_SURFACE_STEPS, MAX_UV_PAINT_DIM, MAX_UV_PAINT_LAYERS,
    MIN_PARAMETRIC_SURFACE_STEPS, MIN_UV_PAINT_DIM,
};
use super::geometry::{RawMesh, Vertex3D};
use super::math::{Vec2, Vec3, resolve_linear_rgb};
use super::pbr_extra::Texture2D;
use crate::darkroom::par_for_rows;
use crate::motion::{noise_2d, noise_3d};
use serde::{Deserialize, Serialize};
use std::f64::consts::{E, PI, TAU};
use std::sync::Arc;
use zenko_zcraft::constants::DocumentTheme;

const MAX_MATH_EXPR_BYTES: usize = 2048;
const MAX_MATH_EXPR_DEPTH: usize = 32;
const GOLDEN_RATIO: f64 = 1.618_033_988_749_895;
const MATH_NOISE_SEED: u64 = 0x5EED_CAFE_1234_5678;
const UV_PAINT_PAR_MIN_ROWS: usize = 32;

// ============================================================================
// Compiled Pure-Rust Deterministic Math Expression Evaluator (`MathExpr`)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum MathTok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
    Eof,
}

#[derive(Debug, Clone, Copy)]
enum MathBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

#[derive(Debug, Clone, Copy)]
enum MathFn1 {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Sqrt,
    Abs,
    Floor,
    Ceil,
    Round,
    Fract,
    Sign,
    Rad,
    Deg,
    Saturate,
}

#[derive(Debug, Clone, Copy)]
enum MathFn2 {
    Pow,
    Min,
    Max,
    Atan2,
    Step,
    Mod,
    Noise2,
}

#[derive(Debug, Clone, Copy)]
enum MathFn3 {
    Clamp,
    Mix,
    SmoothStep,
    Noise3,
    Fbm3,
}

#[derive(Debug, Clone)]
enum MathNode {
    Const(f64),
    VarU,
    VarV,
    Neg(Box<MathNode>),
    Bin(MathBinOp, Box<MathNode>, Box<MathNode>),
    Call1(MathFn1, Box<MathNode>),
    Call2(MathFn2, Box<MathNode>, Box<MathNode>),
    Call3(MathFn3, Box<MathNode>, Box<MathNode>, Box<MathNode>),
}

/// Compiled mathematical expression over `(u, v)` with O(1) enum dispatch per AST node.
#[derive(Debug, Clone)]
pub struct MathExpr {
    root: MathNode,
}

fn lex_math_expr(src: &str) -> Result<Vec<MathTok>, String> {
    if src.len() > MAX_MATH_EXPR_BYTES {
        return Err(format!(
            "parametric math expression exceeds {MAX_MATH_EXPR_BYTES} bytes"
        ));
    }
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::with_capacity(64);

    while i < len {
        let b = bytes[i];
        match b {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'+' => {
                out.push(MathTok::Plus);
                i += 1;
            }
            b'-' => {
                out.push(MathTok::Minus);
                i += 1;
            }
            b'*' => {
                if i + 1 < len && bytes[i + 1] == b'*' {
                    out.push(MathTok::Caret);
                    i += 2;
                } else {
                    out.push(MathTok::Star);
                    i += 1;
                }
            }
            b'/' => {
                out.push(MathTok::Slash);
                i += 1;
            }
            b'%' => {
                out.push(MathTok::Percent);
                i += 1;
            }
            b'^' => {
                out.push(MathTok::Caret);
                i += 1;
            }
            b'(' => {
                out.push(MathTok::LParen);
                i += 1;
            }
            b')' => {
                out.push(MathTok::RParen);
                i += 1;
            }
            b',' => {
                out.push(MathTok::Comma);
                i += 1;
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
                    } else if (c == b'e' || c == b'E') && i > start {
                        i += 1;
                        if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                let val = src[start..i]
                    .parse::<f64>()
                    .map_err(|_| format!("invalid number `{}` in math expression", &src[start..i]))?;
                out.push(MathTok::Num(val));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(MathTok::Ident(src[start..i].to_ascii_lowercase()));
            }
            other => {
                return Err(format!(
                    "unexpected character `{}` in math expression",
                    other as char
                ));
            }
        }
    }
    out.push(MathTok::Eof);
    Ok(out)
}

struct MathParser {
    tokens: Vec<MathTok>,
    pos: usize,
    depth: usize,
}

impl MathParser {
    fn peek(&self) -> &MathTok {
        self.tokens.get(self.pos).unwrap_or(&MathTok::Eof)
    }

    fn bump(&mut self) -> MathTok {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn parse_add(&mut self) -> Result<MathNode, String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                MathTok::Plus => MathBinOp::Add,
                MathTok::Minus => MathBinOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul()?;
            lhs = MathNode::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<MathNode, String> {
        let mut lhs = self.parse_pow()?;
        loop {
            let op = match self.peek() {
                MathTok::Star => MathBinOp::Mul,
                MathTok::Slash => MathBinOp::Div,
                MathTok::Percent => MathBinOp::Rem,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_pow()?;
            lhs = MathNode::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<MathNode, String> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), MathTok::Caret) {
            self.bump();
            let exp = self.parse_pow()?;
            return Ok(MathNode::Bin(MathBinOp::Pow, Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<MathNode, String> {
        match self.peek() {
            MathTok::Plus => {
                self.bump();
                self.parse_unary()
            }
            MathTok::Minus => {
                self.bump();
                Ok(MathNode::Neg(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<MathNode, String> {
        self.depth += 1;
        if self.depth > MAX_MATH_EXPR_DEPTH {
            return Err(format!(
                "math expression nesting exceeded {MAX_MATH_EXPR_DEPTH}"
            ));
        }
        let res = match self.bump() {
            MathTok::Num(n) => Ok(MathNode::Const(n)),
            MathTok::LParen => {
                let inner = self.parse_add()?;
                if !matches!(self.peek(), MathTok::RParen) {
                    return Err("missing closing `)` in math expression".into());
                }
                self.bump();
                Ok(inner)
            }
            MathTok::Ident(ident) => {
                if matches!(self.peek(), MathTok::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), MathTok::RParen) {
                        loop {
                            args.push(self.parse_add()?);
                            if matches!(self.peek(), MathTok::Comma) {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.peek(), MathTok::RParen) {
                        return Err(format!("missing closing `)` after `{ident}(...)`"));
                    }
                    self.bump();
                    compile_math_call(&ident, args)
                } else {
                    match ident.as_str() {
                        "u" | "t" | "s" => Ok(MathNode::VarU),
                        "v" => Ok(MathNode::VarV),
                        "pi" => Ok(MathNode::Const(PI)),
                        "tau" => Ok(MathNode::Const(TAU)),
                        "e" => Ok(MathNode::Const(E)),
                        "phi" => Ok(MathNode::Const(GOLDEN_RATIO)),
                        other => Err(format!("unknown math identifier `{other}`")),
                    }
                }
            }
            other => Err(format!("unexpected token `{other:?}` in math expression")),
        };
        self.depth = self.depth.saturating_sub(1);
        res
    }
}

fn compile_math_call(name: &str, mut args: Vec<MathNode>) -> Result<MathNode, String> {
    let fn1 = match name {
        "sin" => Some(MathFn1::Sin),
        "cos" => Some(MathFn1::Cos),
        "tan" => Some(MathFn1::Tan),
        "asin" => Some(MathFn1::Asin),
        "acos" => Some(MathFn1::Acos),
        "atan" => Some(MathFn1::Atan),
        "sinh" => Some(MathFn1::Sinh),
        "cosh" => Some(MathFn1::Cosh),
        "tanh" => Some(MathFn1::Tanh),
        "exp" => Some(MathFn1::Exp),
        "ln" | "log" => Some(MathFn1::Ln),
        "sqrt" => Some(MathFn1::Sqrt),
        "abs" => Some(MathFn1::Abs),
        "floor" => Some(MathFn1::Floor),
        "ceil" => Some(MathFn1::Ceil),
        "round" => Some(MathFn1::Round),
        "fract" => Some(MathFn1::Fract),
        "sign" => Some(MathFn1::Sign),
        "rad" => Some(MathFn1::Rad),
        "deg" => Some(MathFn1::Deg),
        "saturate" => Some(MathFn1::Saturate),
        _ => None,
    };
    if let Some(f) = fn1 {
        let a = args
            .drain(..)
            .next()
            .ok_or_else(|| format!("`{name}` expects 1 argument"))?;
        return Ok(MathNode::Call1(f, Box::new(a)));
    }

    let fn2 = match name {
        "pow" => Some(MathFn2::Pow),
        "min" => Some(MathFn2::Min),
        "max" => Some(MathFn2::Max),
        "atan2" => Some(MathFn2::Atan2),
        "step" => Some(MathFn2::Step),
        "mod" => Some(MathFn2::Mod),
        "noise2" => Some(MathFn2::Noise2),
        _ => None,
    };
    if let Some(f) = fn2 {
        let mut it = args.drain(..);
        let a = it
            .next()
            .ok_or_else(|| format!("`{name}` expects 2 arguments"))?;
        let b = it
            .next()
            .ok_or_else(|| format!("`{name}` expects 2 arguments"))?;
        return Ok(MathNode::Call2(f, Box::new(a), Box::new(b)));
    }

    let fn3 = match name {
        "clamp" => Some(MathFn3::Clamp),
        "mix" | "lerp" => Some(MathFn3::Mix),
        "smoothstep" | "sm" => Some(MathFn3::SmoothStep),
        "noise" | "noise3" => Some(MathFn3::Noise3),
        "fbm" | "fbm3" => Some(MathFn3::Fbm3),
        _ => None,
    };
    if let Some(f) = fn3 {
        let mut it = args.drain(..);
        let a = it
            .next()
            .ok_or_else(|| format!("`{name}` expects 3 arguments"))?;
        let b = it
            .next()
            .ok_or_else(|| format!("`{name}` expects 3 arguments"))?;
        let c = it
            .next()
            .ok_or_else(|| format!("`{name}` expects 3 arguments"))?;
        return Ok(MathNode::Call3(f, Box::new(a), Box::new(b), Box::new(c)));
    }

    Err(format!("unknown math function `{name}`"))
}

impl MathExpr {
    pub fn compile(src: &str) -> Result<Self, String> {
        let tokens = lex_math_expr(src)?;
        let mut parser = MathParser {
            tokens,
            pos: 0,
            depth: 0,
        };
        let root = parser.parse_add()?;
        if !matches!(parser.peek(), MathTok::Eof) {
            return Err(format!(
                "unexpected trailing token `{:?}` in math expression",
                parser.peek()
            ));
        }
        Ok(Self { root })
    }

    #[inline]
    pub fn eval(&self, u: f64, v: f64) -> f64 {
        let val = eval_math_node(&self.root, u, v);
        if val.is_finite() { val } else { 0.0 }
    }
}

fn eval_math_node(node: &MathNode, u: f64, v: f64) -> f64 {
    match node {
        MathNode::Const(c) => *c,
        MathNode::VarU => u,
        MathNode::VarV => v,
        MathNode::Neg(inner) => -eval_math_node(inner, u, v),
        MathNode::Bin(op, lhs, rhs) => {
            let a = eval_math_node(lhs, u, v);
            let b = eval_math_node(rhs, u, v);
            match op {
                MathBinOp::Add => a + b,
                MathBinOp::Sub => a - b,
                MathBinOp::Mul => a * b,
                MathBinOp::Div => {
                    if b.abs() < 1e-12 {
                        0.0
                    } else {
                        a / b
                    }
                }
                MathBinOp::Rem => {
                    if b.abs() < 1e-12 {
                        0.0
                    } else {
                        a.rem_euclid(b)
                    }
                }
                MathBinOp::Pow => a.powf(b),
            }
        }
        MathNode::Call1(f, a_node) => {
            let a = eval_math_node(a_node, u, v);
            match f {
                MathFn1::Sin => a.sin(),
                MathFn1::Cos => a.cos(),
                MathFn1::Tan => a.tan(),
                MathFn1::Asin => a.clamp(-1.0, 1.0).asin(),
                MathFn1::Acos => a.clamp(-1.0, 1.0).acos(),
                MathFn1::Atan => a.atan(),
                MathFn1::Sinh => a.sinh(),
                MathFn1::Cosh => a.cosh(),
                MathFn1::Tanh => a.tanh(),
                MathFn1::Exp => a.clamp(-40.0, 40.0).exp(),
                MathFn1::Ln => a.max(1e-12).ln(),
                MathFn1::Sqrt => a.max(0.0).sqrt(),
                MathFn1::Abs => a.abs(),
                MathFn1::Floor => a.floor(),
                MathFn1::Ceil => a.ceil(),
                MathFn1::Round => a.round(),
                MathFn1::Fract => a.rem_euclid(1.0),
                MathFn1::Sign => {
                    if a > 0.0 {
                        1.0
                    } else if a < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                MathFn1::Rad => a.to_radians(),
                MathFn1::Deg => a.to_degrees(),
                MathFn1::Saturate => a.clamp(0.0, 1.0),
            }
        }
        MathNode::Call2(f, a_node, b_node) => {
            let a = eval_math_node(a_node, u, v);
            let b = eval_math_node(b_node, u, v);
            match f {
                MathFn2::Pow => a.powf(b),
                MathFn2::Min => a.min(b),
                MathFn2::Max => a.max(b),
                MathFn2::Atan2 => a.atan2(b),
                MathFn2::Step => {
                    if b >= a {
                        1.0
                    } else {
                        0.0
                    }
                }
                MathFn2::Mod => {
                    if b.abs() < 1e-12 {
                        0.0
                    } else {
                        a.rem_euclid(b)
                    }
                }
                MathFn2::Noise2 => noise_2d(MATH_NOISE_SEED, a, b),
            }
        }
        MathNode::Call3(f, a_node, b_node, c_node) => {
            let a = eval_math_node(a_node, u, v);
            let b = eval_math_node(b_node, u, v);
            let c = eval_math_node(c_node, u, v);
            match f {
                MathFn3::Clamp => {
                    let lo = b.min(c);
                    let hi = b.max(c);
                    a.clamp(lo, hi)
                }
                MathFn3::Mix => a + (b - a) * c,
                MathFn3::SmoothStep => {
                    let span = b - a;
                    let t = if span.abs() < 1e-12 {
                        if c >= a { 1.0 } else { 0.0 }
                    } else {
                        ((c - a) / span).clamp(0.0, 1.0)
                    };
                    t * t * (3.0 - 2.0 * t)
                }
                MathFn3::Noise3 => noise_3d(MATH_NOISE_SEED, a, b, c),
                MathFn3::Fbm3 => {
                    let (mut x, mut y, mut z) = (a, b, c);
                    let mut acc = 0.0_f64;
                    let mut amp = 0.5_f64;
                    for oct in 0..3u64 {
                        acc += amp * noise_3d(MATH_NOISE_SEED.wrapping_add(oct * 101), x, y, z);
                        x *= 2.03;
                        y *= 2.03;
                        z *= 2.03;
                        amp *= 0.5;
                    }
                    acc
                }
            }
        }
    }
}

// ============================================================================
// Parametric `(u, v) -> (x, y, z)` Surface Mesh Generator
// ============================================================================

/// Builds a smooth-normal, seam-averaged, optionally closed/capped parametric surface mesh
/// from any `(u_param, v_param) -> [x, y, z]` sampling closure.
#[allow(clippy::too_many_arguments)]
pub fn build_parametric_grid_mesh(
    u_range: [f32; 2],
    v_range: [f32; 2],
    u_steps: u16,
    v_steps: u16,
    closed_u: bool,
    closed_v: bool,
    cap_poles: bool,
    mut sample: impl FnMut(f64, f64) -> [f32; 3],
) -> RawMesh {
    let us = usize::from(u_steps.clamp(MIN_PARAMETRIC_SURFACE_STEPS, MAX_PARAMETRIC_SURFACE_STEPS));
    let vs = usize::from(v_steps.clamp(MIN_PARAMETRIC_SURFACE_STEPS, MAX_PARAMETRIC_SURFACE_STEPS));
    let u0 = f64::from(u_range[0]);
    let u1 = f64::from(u_range[1]);
    let v0 = f64::from(v_range[0]);
    let v1 = f64::from(v_range[1]);

    let stride = us + 1;
    let mut mesh = RawMesh {
        vertices: Vec::with_capacity(stride * (vs + 1) + 2),
        indices: Vec::with_capacity(us * vs * 2 + us * 2),
    };

    for iv in 0..=vs {
        let vf = iv as f64 / vs as f64;
        let v_val = v0 + (v1 - v0) * vf;
        for iu in 0..=us {
            let uf = iu as f64 / us as f64;
            let u_val = u0 + (u1 - u0) * uf;
            let raw_p = sample(u_val, v_val);
            let pos = Vec3::new(
                if raw_p[0].is_finite() { raw_p[0] } else { 0.0 },
                if raw_p[1].is_finite() { raw_p[1] } else { 0.0 },
                if raw_p[2].is_finite() { raw_p[2] } else { 0.0 },
            );
            mesh.vertices.push(Vertex3D {
                pos,
                normal: Vec3::UP,
                uv: Vec2::new(uf as f32, vf as f32),
            });
        }
    }

    // Emit non-degenerate triangles for every UV quad
    for iv in 0..vs {
        let row0 = iv * stride;
        let row1 = (iv + 1) * stride;
        for iu in 0..us {
            let i00 = (row0 + iu) as u32;
            let i10 = (row0 + iu + 1) as u32;
            let i01 = (row1 + iu) as u32;
            let i11 = (row1 + iu + 1) as u32;

            let p00 = mesh.vertices[i00 as usize].pos;
            let p10 = mesh.vertices[i10 as usize].pos;
            let p01 = mesh.vertices[i01 as usize].pos;
            let p11 = mesh.vertices[i11 as usize].pos;

            if p10.sub(p00).cross(p11.sub(p00)).len_sq() > 1e-14 {
                mesh.push_tri(i00, i10, i11);
            }
            if p11.sub(p00).cross(p01.sub(p00)).len_sq() > 1e-14 {
                mesh.push_tri(i00, i11, i01);
            }
        }
    }

    // Measure whether bottom & top rings are collapsed to poles (e.g. sculpted sphere/egg/head)
    let ring_avg_radius = |row_start: usize, verts: &[Vertex3D]| -> (Vec3, f32) {
        let mut c = Vec3::ZERO;
        for iu in 0..us {
            c = c.add(verts[row_start + iu].pos);
        }
        c = c.scale(1.0 / (us as f32));
        let mut r_sum = 0.0_f32;
        for iu in 0..us {
            r_sum += verts[row_start + iu].pos.sub(c).length();
        }
        (c, r_sum / (us as f32))
    };

    let (bot_c, bot_r) = ring_avg_radius(0, &mesh.vertices);
    let (top_c, top_r) = ring_avg_radius(vs * stride, &mesh.vertices);

    if cap_poles && !closed_v {
        if bot_r > 1e-4 {
            let center_idx = mesh.push_vert(bot_c, Vec3::new(0.0, -1.0, 0.0), Vec2::new(0.5, 0.0));
            for iu in 0..us {
                let a = iu as u32;
                let b = (iu + 1) as u32;
                mesh.push_tri(center_idx, b, a);
            }
        }
        if top_r > 1e-4 {
            let center_idx = mesh.push_vert(top_c, Vec3::new(0.0, 1.0, 0.0), Vec2::new(0.5, 1.0));
            let row_top = vs * stride;
            for iu in 0..us {
                let a = (row_top + iu) as u32;
                let b = (row_top + iu + 1) as u32;
                mesh.push_tri(center_idx, a, b);
            }
        }
    }

    let is_closed_solid = (closed_u && closed_v)
        || (closed_u && cap_poles)
        || (closed_u && bot_r <= 1e-3 && top_r <= 1e-3);

    if is_closed_solid {
        let mut vol6 = 0.0_f64;
        for &[a, b, c] in &mesh.indices {
            let pa = mesh.vertices[a as usize].pos;
            let pb = mesh.vertices[b as usize].pos;
            let pc = mesh.vertices[c as usize].pos;
            let cx = f64::from(pb.y) * f64::from(pc.z) - f64::from(pb.z) * f64::from(pc.y);
            let cy = f64::from(pb.z) * f64::from(pc.x) - f64::from(pb.x) * f64::from(pc.z);
            let cz = f64::from(pb.x) * f64::from(pc.y) - f64::from(pb.y) * f64::from(pc.x);
            vol6 += f64::from(pa.x) * cx + f64::from(pa.y) * cy + f64::from(pa.z) * cz;
        }
        if vol6 < -1e-6 {
            for tri in &mut mesh.indices {
                tri.swap(1, 2);
            }
        }
    }

    mesh.recompute_smooth_normals();

    // Seam-free normal averaging across periodic `u` / `v` boundaries
    if closed_u {
        for iv in 0..=vs {
            let a = iv * stride;
            let b = iv * stride + us;
            let avg = mesh.vertices[a].normal.add(mesh.vertices[b].normal);
            if avg.len_sq() > 1e-10 {
                let n = avg.normalize();
                mesh.vertices[a].normal = n;
                mesh.vertices[b].normal = n;
            }
        }
    }
    if closed_v {
        let last_row = vs * stride;
        for iu in 0..=us {
            let a = iu;
            let b = last_row + iu;
            let avg = mesh.vertices[a].normal.add(mesh.vertices[b].normal);
            if avg.len_sq() > 1e-10 {
                let n = avg.normalize();
                mesh.vertices[a].normal = n;
                mesh.vertices[b].normal = n;
            }
        }
    }

    mesh
}

/// Evaluates `Primitive3D::ParametricSurface` into a smooth watertight `RawMesh`.
#[allow(clippy::too_many_arguments)]
pub fn build_parametric_surface_mesh(
    x_expr: &str,
    y_expr: &str,
    z_expr: &str,
    u_range: [f32; 2],
    v_range: [f32; 2],
    u_steps: u16,
    v_steps: u16,
    closed_u: bool,
    closed_v: bool,
    cap_poles: bool,
) -> RawMesh {
    let fx = MathExpr::compile(x_expr).ok();
    let fy = MathExpr::compile(y_expr).ok();
    let fz = MathExpr::compile(z_expr).ok();
    build_parametric_grid_mesh(
        u_range,
        v_range,
        u_steps,
        v_steps,
        closed_u,
        closed_v,
        cap_poles,
        |u, v| {
            let x = fx.as_ref().map_or(0.0, |e| e.eval(u, v) as f32);
            let y = fy.as_ref().map_or(0.0, |e| e.eval(u, v) as f32);
            let z = fz.as_ref().map_or(0.0, |e| e.eval(u, v) as f32);
            [x, y, z]
        },
    )
}

// ============================================================================
// Declarative UV-Space Character Texture Painting (`UvPaintSpec`)
// ============================================================================

fn default_uv_paint_base() -> String {
    "#e6cfb0".to_string()
}
fn default_uv_paint_dim() -> u32 {
    DEFAULT_UV_PAINT_DIM
}
fn default_uv_feather() -> f32 {
    0.04
}
fn default_uv_one() -> f32 {
    1.0
}
fn default_uv_range() -> [f32; 2] {
    [0.0, 1.0]
}
fn default_iris_outer() -> String {
    "#18242e".to_string()
}
fn default_iris_pupil() -> String {
    "#08090c".to_string()
}
fn default_pupil_ratio() -> f32 {
    0.42
}
fn default_catchlight_offset() -> [f32; 2] {
    [-0.28, -0.28]
}
fn default_catchlight_radius() -> f32 {
    0.22
}
fn default_stripe_axis() -> String {
    "u".to_string()
}
fn default_stripe_freq() -> f32 {
    6.0
}
fn default_stripe_duty() -> f32 {
    0.34
}
fn default_stripe_wave_freq() -> f32 {
    2.0
}
fn default_chevron_thickness() -> f32 {
    0.018
}
fn default_chevron_reps() -> u8 {
    3
}
fn default_fur_scale_u() -> f32 {
    48.0
}
fn default_fur_scale_v() -> f32 {
    12.0
}
fn default_fur_seed() -> u32 {
    17
}
fn default_fur_strength() -> f32 {
    0.22
}
fn default_stroke_width() -> f32 {
    0.016
}

/// Declarative UV-space 2D character texture painter baked natively into linear `Texture2D`
/// (rendered by ZStudio's CPU PBR/PathTrace/CelToon rasterizer AND embedded as PNG inside `.glb`!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UvPaintSpec {
    #[serde(default = "default_uv_paint_base")]
    pub base_color: String,
    #[serde(default = "default_uv_paint_dim")]
    pub size: u32,
    /// Optional base roughness (`0.04..=1.0`); triggers synthesis of an ORM roughness map when set
    /// or when any layer overrides `roughness`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_roughness: Option<f32>,
    #[serde(default)]
    pub layers: Vec<UvPaintLayer>,
}

impl Default for UvPaintSpec {
    fn default() -> Self {
        Self {
            base_color: default_uv_paint_base(),
            size: DEFAULT_UV_PAINT_DIM,
            base_roughness: None,
            layers: Vec::new(),
        }
    }
}

/// Ordered UV-space paint primitives for characters, animals, props, decals, and stylized shading.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UvPaintLayer {
    /// Soft-feathered rotated ellipse (blush cheeks, paw pads, nose, belly patch, spots).
    Ellipse {
        center: [f32; 2],
        radii: [f32; 2],
        #[serde(default)]
        rotation_deg: f32,
        color: String,
        #[serde(default = "default_uv_feather")]
        feather: f32,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default)]
        mirror_u: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Multi-ring stylized/realistic eye iris with dark limbal ring, radial iris gradient,
    /// pupil, and dual glossy catchlights.
    RadialIris {
        center: [f32; 2],
        radius: f32,
        iris_color: String,
        #[serde(default = "default_iris_outer")]
        outer_color: String,
        #[serde(default = "default_iris_pupil")]
        pupil_color: String,
        #[serde(default = "default_pupil_ratio")]
        pupil_ratio: f32,
        #[serde(default = "default_catchlight_offset")]
        catchlight_offset: [f32; 2],
        #[serde(default = "default_catchlight_radius")]
        catchlight_radius: f32,
        #[serde(default)]
        mirror_u: bool,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Repeating wavy stripe bands (tabby fur, tiger markings, collars, sleeves, racing stripes).
    StripeBand {
        #[serde(default = "default_stripe_axis")]
        axis: String,
        #[serde(default = "default_stripe_freq")]
        frequency: f32,
        #[serde(default = "default_stripe_duty")]
        duty: f32,
        #[serde(default)]
        phase: f32,
        #[serde(default)]
        wave_amp: f32,
        #[serde(default = "default_stripe_wave_freq")]
        wave_freq: f32,
        #[serde(default = "default_uv_range")]
        u_bounds: [f32; 2],
        #[serde(default = "default_uv_range")]
        v_bounds: [f32; 2],
        color: String,
        #[serde(default = "default_uv_feather")]
        feather: f32,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default)]
        mirror_u: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Forehead M-mark / tabby chevrons / V-crest markings.
    Chevron {
        center: [f32; 2],
        width: f32,
        height: f32,
        #[serde(default = "default_chevron_thickness")]
        thickness: f32,
        #[serde(default = "default_chevron_reps")]
        count: u8,
        color: String,
        #[serde(default = "default_uv_feather")]
        feather: f32,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default)]
        mirror_u: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Smooth directional linear gradient across UV space (counter-shading, ear/tail dips).
    Gradient {
        start: [f32; 2],
        end: [f32; 2],
        color_start: String,
        color_end: String,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Anisotropic directional fur / feather / hair micro-strand modulation.
    NoiseFur {
        color: String,
        #[serde(default = "default_fur_scale_u")]
        scale_u: f32,
        #[serde(default = "default_fur_scale_v")]
        scale_v: f32,
        #[serde(default = "default_fur_seed")]
        seed: u32,
        #[serde(default = "default_fur_strength")]
        opacity: f32,
        #[serde(default = "default_uv_range")]
        u_bounds: [f32; 2],
        #[serde(default = "default_uv_range")]
        v_bounds: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
    /// Tapered smooth polyline / capsule stroke in UV space (mouth smile, whiskers, eyebrows, stitches).
    StrokePath {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_stroke_width")]
        width: f32,
        color: String,
        #[serde(default = "default_uv_feather")]
        feather: f32,
        #[serde(default = "default_uv_one")]
        opacity: f32,
        #[serde(default)]
        mirror_u: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roughness: Option<f32>,
    },
}

enum ResolvedUvLayer {
    Ellipse {
        center: [f32; 2],
        inv_rx: f32,
        inv_ry: f32,
        cos_r: f32,
        sin_r: f32,
        color: Vec3,
        feather: f32,
        opacity: f32,
        mirror_u: bool,
        roughness: Option<f32>,
    },
    RadialIris {
        center: [f32; 2],
        radius: f32,
        iris_color: Vec3,
        outer_color: Vec3,
        pupil_color: Vec3,
        pupil_ratio: f32,
        catchlight_offset: [f32; 2],
        catchlight_radius: f32,
        mirror_u: bool,
        opacity: f32,
        roughness: Option<f32>,
    },
    StripeBand {
        along_v: bool,
        frequency: f32,
        duty: f32,
        phase: f32,
        wave_amp: f32,
        wave_freq: f32,
        u_bounds: [f32; 2],
        v_bounds: [f32; 2],
        color: Vec3,
        feather: f32,
        opacity: f32,
        mirror_u: bool,
        roughness: Option<f32>,
    },
    Chevron {
        center: [f32; 2],
        half_w: f32,
        height: f32,
        thickness: f32,
        count: u8,
        color: Vec3,
        feather: f32,
        opacity: f32,
        mirror_u: bool,
        roughness: Option<f32>,
    },
    Gradient {
        start: [f32; 2],
        dir: [f32; 2],
        inv_len_sq: f32,
        color_start: Vec3,
        color_end: Vec3,
        opacity: f32,
        roughness: Option<f32>,
    },
    NoiseFur {
        color: Vec3,
        scale_u: f32,
        scale_v: f32,
        seed: u64,
        opacity: f32,
        u_bounds: [f32; 2],
        v_bounds: [f32; 2],
        roughness: Option<f32>,
    },
    StrokePath {
        points: Vec<[f32; 2]>,
        half_w: f32,
        color: Vec3,
        feather: f32,
        opacity: f32,
        mirror_u: bool,
        roughness: Option<f32>,
    },
}

#[inline]
fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < 1e-6 {
        return if x >= edge0 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn dist_point_to_seg_2d(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-10 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let qx = ax + abx * t;
    let qy = ay + aby * t;
    ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
}

#[inline]
fn bounds_soft_mask(u: f32, v: f32, u_bounds: [f32; 2], v_bounds: [f32; 2], feather: f32) -> f32 {
    let f = feather.clamp(0.002, 0.25);
    let um = smoothstep_f32(u_bounds[0] - f, u_bounds[0] + f, u)
        * (1.0 - smoothstep_f32(u_bounds[1] - f, u_bounds[1] + f, u));
    let vm = smoothstep_f32(v_bounds[0] - f, v_bounds[0] + f, v)
        * (1.0 - smoothstep_f32(v_bounds[1] - f, v_bounds[1] + f, v));
    (um * vm).clamp(0.0, 1.0)
}

fn eval_uv_layer(layer: &ResolvedUvLayer, u: f32, v: f32) -> (Vec3, f32, Option<f32>) {
    match layer {
        ResolvedUvLayer::Ellipse {
            center,
            inv_rx,
            inv_ry,
            cos_r,
            sin_r,
            color,
            feather,
            opacity,
            mirror_u,
            roughness,
        } => {
            let eval_one = |cu: f32| -> f32 {
                let dx = u - cu;
                let dy = v - center[1];
                let rx = (dx * cos_r + dy * sin_r) * inv_rx;
                let ry = (-dx * sin_r + dy * cos_r) * inv_ry;
                let d = (rx * rx + ry * ry).sqrt();
                1.0 - smoothstep_f32(1.0 - *feather, 1.0 + *feather, d)
            };
            let mut m = eval_one(center[0]);
            if *mirror_u {
                m = m.max(eval_one(1.0 - center[0]));
            }
            (*color, (m * *opacity).clamp(0.0, 1.0), *roughness)
        }
        ResolvedUvLayer::RadialIris {
            center,
            radius,
            iris_color,
            outer_color,
            pupil_color,
            pupil_ratio,
            catchlight_offset,
            catchlight_radius,
            mirror_u,
            opacity,
            roughness,
        } => {
            let eval_eye = |cu: f32| -> (Vec3, f32) {
                let dx = (u - cu) / (*radius).max(1e-4);
                let dy = (v - center[1]) / (*radius).max(1e-4);
                let r = (dx * dx + dy * dy).sqrt();
                let outer_alpha = 1.0 - smoothstep_f32(0.95, 1.04, r);
                if outer_alpha <= 1e-4 {
                    return (Vec3::ZERO, 0.0);
                }
                // Subtle anime/organic lower-iris glow + dark upper limbal ring
                let limb = smoothstep_f32(0.76, 0.96, r);
                let lower_glow = ((dy + 0.35) * 0.6).clamp(0.0, 0.45);
                let base_iris = iris_color
                    .scale(1.0 + lower_glow)
                    .lerp(*outer_color, limb * 0.85);
                let pupil_m = 1.0 - smoothstep_f32(*pupil_ratio - 0.04, *pupil_ratio + 0.04, r);
                let mut col = base_iris.lerp(*pupil_color, pupil_m);

                // Primary + secondary specular catchlights
                let cl_d = ((dx - catchlight_offset[0]).powi(2) + (dy - catchlight_offset[1]).powi(2)).sqrt();
                let cl1 = 1.0 - smoothstep_f32(*catchlight_radius * 0.72, *catchlight_radius * 1.08, cl_d);
                let cl2_d = ((dx + catchlight_offset[0] * 0.65).powi(2)
                    + (dy + catchlight_offset[1] * 0.72).powi(2))
                .sqrt();
                let cl2 = (1.0 - smoothstep_f32(*catchlight_radius * 0.32, *catchlight_radius * 0.54, cl2_d)) * 0.75;
                let spec = cl1.max(cl2).clamp(0.0, 1.0);
                col = col.lerp(Vec3::ONE, spec);
                (col, outer_alpha)
            };
            let (mut c, mut a) = eval_eye(center[0]);
            if *mirror_u {
                let (c2, a2) = eval_eye(1.0 - center[0]);
                if a2 > a {
                    c = c2;
                    a = a2;
                }
            }
            (c, (a * *opacity).clamp(0.0, 1.0), *roughness)
        }
        ResolvedUvLayer::StripeBand {
            along_v,
            frequency,
            duty,
            phase,
            wave_amp,
            wave_freq,
            u_bounds,
            v_bounds,
            color,
            feather,
            opacity,
            mirror_u,
            roughness,
        } => {
            let eval_s = |su: f32| -> f32 {
                let bm = bounds_soft_mask(su, v, *u_bounds, *v_bounds, *feather);
                if bm <= 1e-4 {
                    return 0.0;
                }
                let (primary, cross) = if *along_v { (v, su) } else { (su, v) };
                let wave = *wave_amp * (cross * *wave_freq * std::f32::consts::TAU).sin();
                let frac = (primary * *frequency + *phase + wave).rem_euclid(1.0);
                let dist_center = (frac - 0.5).abs() * 2.0;
                let half_duty = duty.clamp(0.05, 0.95);
                let sm = 1.0 - smoothstep_f32(half_duty - *feather, half_duty + *feather, dist_center);
                bm * sm
            };
            let mut m = eval_s(u);
            if *mirror_u {
                m = m.max(eval_s(1.0 - u));
            }
            (*color, (m * *opacity).clamp(0.0, 1.0), *roughness)
        }
        ResolvedUvLayer::Chevron {
            center,
            half_w,
            height,
            thickness,
            count,
            color,
            feather,
            opacity,
            mirror_u,
            roughness,
        } => {
            let eval_c = |cu: f32| -> f32 {
                let dx = u - cu;
                let adx = dx.abs();
                if adx > *half_w + *thickness + *feather {
                    return 0.0;
                }
                let reps = usize::from((*count).clamp(1, 7));
                let step = *height / (reps as f32).max(1.0);
                let mut best = 0.0_f32;
                let x_norm = (adx / (*half_w).max(1e-4)).clamp(0.0, 1.0);
                // M-shaped / V-shaped arch curve across width
                let arch_y = (1.0 - (x_norm * 2.0 - 0.5).abs().min(1.0)) * step * 0.65;
                for k in 0..reps {
                    let cy = center[1] + ((k as f32) - (reps as f32 - 1.0) * 0.5) * step + arch_y;
                    let d = (v - cy).abs();
                    let m = 1.0 - smoothstep_f32(*thickness - *feather, *thickness + *feather, d);
                    best = best.max(m);
                }
                let edge_fade = 1.0 - smoothstep_f32(*half_w * 0.85, *half_w + *feather, adx);
                best * edge_fade
            };
            let mut m = eval_c(center[0]);
            if *mirror_u {
                m = m.max(eval_c(1.0 - center[0]));
            }
            (*color, (m * *opacity).clamp(0.0, 1.0), *roughness)
        }
        ResolvedUvLayer::Gradient {
            start,
            dir,
            inv_len_sq,
            color_start,
            color_end,
            opacity,
            roughness,
        } => {
            let t = (((u - start[0]) * dir[0] + (v - start[1]) * dir[1]) * *inv_len_sq).clamp(0.0, 1.0);
            (color_start.lerp(*color_end, t), *opacity, *roughness)
        }
        ResolvedUvLayer::NoiseFur {
            color,
            scale_u,
            scale_v,
            seed,
            opacity,
            u_bounds,
            v_bounds,
            roughness,
        } => {
            let bm = bounds_soft_mask(u, v, *u_bounds, *v_bounds, 0.03);
            if bm <= 1e-4 {
                return (*color, 0.0, *roughness);
            }
            let n1 = noise_2d(*seed, f64::from(u * *scale_u), f64::from(v * *scale_v)) as f32;
            let n2 = noise_2d(
                seed.wrapping_add(97),
                f64::from(u * *scale_u * 2.1),
                f64::from(v * *scale_v * 1.9 + 11.3),
            ) as f32;
            let strand = (n1 * 0.65 + n2 * 0.35).clamp(0.0, 1.0);
            (*color, (strand * bm * *opacity).clamp(0.0, 1.0), *roughness)
        }
        ResolvedUvLayer::StrokePath {
            points,
            half_w,
            color,
            feather,
            opacity,
            mirror_u,
            roughness,
        } => {
            let eval_p = |su: f32| -> f32 {
                if points.is_empty() {
                    return 0.0;
                }
                let mut min_d = f32::INFINITY;
                if points.len() == 1 {
                    let p = points[0];
                    min_d = ((su - p[0]).powi(2) + (v - p[1]).powi(2)).sqrt();
                } else {
                    for seg in points.windows(2) {
                        let d = dist_point_to_seg_2d(su, v, seg[0][0], seg[0][1], seg[1][0], seg[1][1]);
                        min_d = min_d.min(d);
                    }
                }
                1.0 - smoothstep_f32(*half_w - *feather, *half_w + *feather, min_d)
            };
            let mut m = eval_p(u);
            if *mirror_u {
                m = m.max(eval_p(1.0 - u));
            }
            (*color, (m * *opacity).clamp(0.0, 1.0), *roughness)
        }
    }
}

/// Bakes a declarative `UvPaintSpec` into a linear `Texture2D` albedo map (plus optional glTF ORM
/// roughness map when `base_roughness` or any layer `roughness` is set) using multi-core row parallelism.
pub fn bake_uv_paint_textures(
    spec: &UvPaintSpec,
    theme: &DocumentTheme,
) -> (Arc<Texture2D>, Option<Arc<Texture2D>>) {
    let dim = spec.size.clamp(MIN_UV_PAINT_DIM, MAX_UV_PAINT_DIM) as usize;
    let base_col = resolve_linear_rgb(&spec.base_color, theme, Vec3::new(0.75, 0.65, 0.52));
    let mut emit_rough_map = spec.base_roughness.is_some();
    let base_rough = spec.base_roughness.unwrap_or(0.65).clamp(0.04, 1.0);

    let resolved: Vec<ResolvedUvLayer> = spec
        .layers
        .iter()
        .take(MAX_UV_PAINT_LAYERS)
        .map(|layer| match layer {
            UvPaintLayer::Ellipse {
                center,
                radii,
                rotation_deg,
                color,
                feather,
                opacity,
                mirror_u,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                let rad = rotation_deg.to_radians();
                ResolvedUvLayer::Ellipse {
                    center: *center,
                    inv_rx: 1.0 / radii[0].abs().max(1e-4),
                    inv_ry: 1.0 / radii[1].abs().max(1e-4),
                    cos_r: rad.cos(),
                    sin_r: rad.sin(),
                    color: resolve_linear_rgb(color, theme, Vec3::ONE),
                    feather: feather.clamp(0.002, 0.5),
                    opacity: opacity.clamp(0.0, 1.0),
                    mirror_u: *mirror_u,
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::RadialIris {
                center,
                radius,
                iris_color,
                outer_color,
                pupil_color,
                pupil_ratio,
                catchlight_offset,
                catchlight_radius,
                mirror_u,
                opacity,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                ResolvedUvLayer::RadialIris {
                    center: *center,
                    radius: radius.abs().max(0.005),
                    iris_color: resolve_linear_rgb(iris_color, theme, Vec3::new(0.2, 0.65, 0.35)),
                    outer_color: resolve_linear_rgb(outer_color, theme, Vec3::new(0.04, 0.06, 0.08)),
                    pupil_color: resolve_linear_rgb(pupil_color, theme, Vec3::new(0.01, 0.01, 0.015)),
                    pupil_ratio: pupil_ratio.clamp(0.1, 0.85),
                    catchlight_offset: *catchlight_offset,
                    catchlight_radius: catchlight_radius.clamp(0.04, 0.5),
                    mirror_u: *mirror_u,
                    opacity: opacity.clamp(0.0, 1.0),
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::StripeBand {
                axis,
                frequency,
                duty,
                phase,
                wave_amp,
                wave_freq,
                u_bounds,
                v_bounds,
                color,
                feather,
                opacity,
                mirror_u,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                ResolvedUvLayer::StripeBand {
                    along_v: axis.trim().eq_ignore_ascii_case("v"),
                    frequency: frequency.abs().clamp(0.25, 64.0),
                    duty: duty.clamp(0.05, 0.95),
                    phase: *phase,
                    wave_amp: wave_amp.clamp(-1.0, 1.0),
                    wave_freq: wave_freq.abs().clamp(0.0, 32.0),
                    u_bounds: [u_bounds[0].min(u_bounds[1]), u_bounds[0].max(u_bounds[1])],
                    v_bounds: [v_bounds[0].min(v_bounds[1]), v_bounds[0].max(v_bounds[1])],
                    color: resolve_linear_rgb(color, theme, Vec3::new(0.22, 0.14, 0.09)),
                    feather: feather.clamp(0.002, 0.35),
                    opacity: opacity.clamp(0.0, 1.0),
                    mirror_u: *mirror_u,
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::Chevron {
                center,
                width,
                height,
                thickness,
                count,
                color,
                feather,
                opacity,
                mirror_u,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                ResolvedUvLayer::Chevron {
                    center: *center,
                    half_w: (width.abs() * 0.5).max(0.005),
                    height: height.abs().max(0.005),
                    thickness: thickness.abs().clamp(0.002, 0.2),
                    count: *count,
                    color: resolve_linear_rgb(color, theme, Vec3::new(0.20, 0.12, 0.08)),
                    feather: feather.clamp(0.001, 0.15),
                    opacity: opacity.clamp(0.0, 1.0),
                    mirror_u: *mirror_u,
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::Gradient {
                start,
                end,
                color_start,
                color_end,
                opacity,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                let dir = [end[0] - start[0], end[1] - start[1]];
                let len_sq = (dir[0] * dir[0] + dir[1] * dir[1]).max(1e-6);
                ResolvedUvLayer::Gradient {
                    start: *start,
                    dir,
                    inv_len_sq: 1.0 / len_sq,
                    color_start: resolve_linear_rgb(color_start, theme, base_col),
                    color_end: resolve_linear_rgb(color_end, theme, base_col),
                    opacity: opacity.clamp(0.0, 1.0),
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::NoiseFur {
                color,
                scale_u,
                scale_v,
                seed,
                opacity,
                u_bounds,
                v_bounds,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                ResolvedUvLayer::NoiseFur {
                    color: resolve_linear_rgb(color, theme, base_col.scale(0.65)),
                    scale_u: scale_u.abs().clamp(1.0, 256.0),
                    scale_v: scale_v.abs().clamp(1.0, 256.0),
                    seed: u64::from(*seed).wrapping_add(1),
                    opacity: opacity.clamp(0.0, 1.0),
                    u_bounds: [u_bounds[0].min(u_bounds[1]), u_bounds[0].max(u_bounds[1])],
                    v_bounds: [v_bounds[0].min(v_bounds[1]), v_bounds[0].max(v_bounds[1])],
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
            UvPaintLayer::StrokePath {
                points,
                width,
                color,
                feather,
                opacity,
                mirror_u,
                roughness,
            } => {
                if roughness.is_some() {
                    emit_rough_map = true;
                }
                ResolvedUvLayer::StrokePath {
                    points: points.clone(),
                    half_w: (width.abs() * 0.5).clamp(0.001, 0.25),
                    color: resolve_linear_rgb(color, theme, Vec3::new(0.08, 0.06, 0.06)),
                    feather: feather.clamp(0.001, 0.15),
                    opacity: opacity.clamp(0.0, 1.0),
                    mirror_u: *mirror_u,
                    roughness: roughness.map(|r| r.clamp(0.04, 1.0)),
                }
            }
        })
        .collect();

    let mut albedo_pixels = vec![[base_col.x, base_col.y, base_col.z, 1.0]; dim * dim];
    let mut orm_pixels = if emit_rough_map {
        vec![[1.0, base_rough, 0.0, 1.0]; dim * dim]
    } else {
        Vec::new()
    };

    if !resolved.is_empty() {
        let inv_dim = 1.0 / (dim as f32);
        if emit_rough_map {
            // Pack both albedo and ORM rows in a single parallel pass via combined buffer
            let mut combined = vec![([0.0_f32; 4], [1.0_f32, base_rough, 0.0, 1.0]); dim * dim];
            par_for_rows(&mut combined, dim, UV_PAINT_PAR_MIN_ROWS, |y, row| {
                let v = (y as f32 + 0.5) * inv_dim;
                for (x, slot) in row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) * inv_dim;
                    let mut col = base_col;
                    let mut rough = base_rough;
                    for layer in &resolved {
                        let (lc, alpha, lr) = eval_uv_layer(layer, u, v);
                        if alpha > 1e-4 {
                            col = col.lerp(lc, alpha);
                            if let Some(r_val) = lr {
                                rough = rough + (r_val - rough) * alpha;
                            }
                        }
                    }
                    let c = col.clamp01();
                    slot.0 = [c.x, c.y, c.z, 1.0];
                    slot.1 = [1.0, rough.clamp(0.04, 1.0), 0.0, 1.0];
                }
            });
            for (idx, (a_px, o_px)) in combined.into_iter().enumerate() {
                albedo_pixels[idx] = a_px;
                orm_pixels[idx] = o_px;
            }
        } else {
            par_for_rows(&mut albedo_pixels, dim, UV_PAINT_PAR_MIN_ROWS, |y, row| {
                let v = (y as f32 + 0.5) * inv_dim;
                for (x, px) in row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) * inv_dim;
                    let mut col = base_col;
                    for layer in &resolved {
                        let (lc, alpha, _) = eval_uv_layer(layer, u, v);
                        if alpha > 1e-4 {
                            col = col.lerp(lc, alpha);
                        }
                    }
                    let c = col.clamp01();
                    *px = [c.x, c.y, c.z, 1.0];
                }
            });
        }
    }

    let albedo_tex = Arc::new(Texture2D {
        width: dim,
        height: dim,
        pixels: albedo_pixels,
    });
    let orm_tex = emit_rough_map.then(|| {
        Arc::new(Texture2D {
            width: dim,
            height: dim,
            pixels: orm_pixels,
        })
    });
    (albedo_tex, orm_tex)
}
