//! 100% pure-Rust `LaTeX ↔ OMML` (ECMA-376 Office Math Markup Language) bidirectional engine
//! + Unicode mathematical typography formatter (zero external crates, zero regex, zero `.unwrap()`).
//!
//! Supports:
//! - Fractions (`\frac{a}{b}` ↔ `<m:f>`)
//! - Radicals (`\sqrt{x}`, `\sqrt[n]{x}` ↔ `<m:rad>`)
//! - Subscripts, superscripts, and combined scripts (`x_{i}`, `x^{2}`, `x_{i}^{2}` ↔ `<m:sSub>`/`<m:sSup>`/`<m:sSubSup>`)
//! - N-ary operators (`\sum_{i=1}^{n}`, `\prod`, `\int_{a}^{b}` ↔ `<m:nary>`)
//! - Delimiters (`\left(...\right)`, `(...)`, `[...]`, `\{...\}` ↔ `<m:d>`)
//! - Full Greek alphabet (`\alpha`..`\Omega`) & mathematical operators (`\pm`, `\times`, `\le`, `\ge`, `\neq`, `\infty`, `\approx`, `\to`, etc.)
//! - Text runs (`\text{...}`, `\mathrm{...}`, `\mathbf{...}`)

use crate::constants::ooxml_ns;
use crate::ooxml::{XmlEvent, decode_xml_entities, escape_xml, scan_xml_events};
use crate::word::inspect::{extract_xml_attr, local_name};

/// Declarative LaTeX control-sequence -> Unicode symbol table (used bidirectionally!).
const LATEX_SYMBOLS: &[(&str, &str)] = &[
    // Lowercase Greek
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "ϑ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("varphi", "ϕ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    // Uppercase Greek
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Upsilon", "Υ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    // Relations & Operators
    ("pm", "±"),
    ("mp", "∓"),
    ("times", "×"),
    ("div", "÷"),
    ("cdot", "·"),
    ("ast", "∗"),
    ("star", "⋆"),
    ("circ", "∘"),
    ("le", "≤"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("geq", "≥"),
    ("ne", "≠"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("simeq", "≃"),
    ("cong", "≅"),
    ("propto", "∝"),
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("in", "∈"),
    ("notin", "∉"),
    ("subset", "⊂"),
    ("subseteq", "⊆"),
    ("supset", "⊃"),
    ("supseteq", "⊇"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("emptyset", "∅"),
    ("varnothing", "∅"),
    ("land", "∧"),
    ("lor", "∨"),
    ("neg", "¬"),
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("leftrightarrow", "↔"),
    ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("mapsto", "↦"),
    ("ldots", "…"),
    ("cdots", "⋯"),
    ("dots", "…"),
    ("angle", "∠"),
    ("deg", "°"),
    ("prime", "′"),
    ("therefore", "∴"),
    ("because", "∵"),
    ("perp", "⊥"),
    ("parallel", "∥"),
];

const NARY_OPERATORS: &[(&str, &str)] = &[
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("iint", "∬"),
    ("iiint", "∭"),
    ("oint", "∮"),
    ("bigcup", "⋃"),
    ("bigcap", "⋂"),
];

const NAMED_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "exp", "lim", "min", "max", "sup", "inf", "det", "gcd", "mod", "arg", "deg",
    "dim", "hom", "ker", "Pr",
];

#[derive(Debug, Clone, PartialEq)]
pub enum MathNode {
    Seq(Vec<MathNode>),
    Run(String),
    Text(String),
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        radicand: Box<MathNode>,
    },
    SubSup {
        base: Box<MathNode>,
        sub: Option<Box<MathNode>>,
        sup: Option<Box<MathNode>>,
    },
    Nary {
        op: String,
        lower: Option<Box<MathNode>>,
        upper: Option<Box<MathNode>>,
        body: Box<MathNode>,
    },
    Delim {
        open: String,
        close: String,
        inner: Box<MathNode>,
    },
}

/// Parses a LaTeX math string into a structured `MathNode` AST (zero regex, zero panics).
pub fn parse_latex_math(input: &str) -> MathNode {
    let trimmed = input
        .trim()
        .trim_start_matches("$$")
        .trim_end_matches("$$")
        .trim_start_matches('$')
        .trim_end_matches('$')
        .trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut parser = LatexParser {
        chars: &chars,
        pos: 0,
        depth: 0,
    };
    parser.parse_seq(None)
}

/// Compiles LaTeX math into ECMA-376 Office Math Markup Language (`<m:oMath>` or `<m:oMathPara>`).
pub fn latex_to_omml(latex: &str, display: bool) -> String {
    let ast = parse_latex_math(latex);
    let mut inner = String::with_capacity(latex.len() * 4 + 64);
    emit_omml_node(&ast, &mut inner);
    if display {
        format!(
            r#"<m:oMathPara xmlns:m="{ns}"><m:oMath>{inner}</m:oMath></m:oMathPara>"#,
            ns = ooxml_ns::NS_OFFICE_MATH,
            inner = inner
        )
    } else {
        format!(
            r#"<m:oMath xmlns:m="{ns}">{inner}</m:oMath>"#,
            ns = ooxml_ns::NS_OFFICE_MATH,
            inner = inner
        )
    }
}

/// Renders a LaTeX math string into crisp Unicode mathematical typography (used for PDF/plain text).
pub fn latex_to_unicode(latex: &str) -> String {
    let ast = parse_latex_math(latex);
    let mut out = String::with_capacity(latex.len() + 16);
    emit_unicode_node(&ast, &mut out);
    out.trim().to_string()
}

/// If the top-level expression is a single fraction `\frac{num}{den}` (or `lhs = \frac{num}{den}`),
/// returns `(prefix, numerator_unicode, denominator_unicode)` so PDF layout can render a stacked bar!
pub fn split_top_level_fraction_for_pdf(latex: &str) -> Option<(String, String, String)> {
    let ast = parse_latex_math(latex);
    match &ast {
        MathNode::Frac { num, den } => {
            let mut n = String::new();
            let mut d = String::new();
            emit_unicode_node(num, &mut n);
            emit_unicode_node(den, &mut d);
            Some((String::new(), n.trim().to_string(), d.trim().to_string()))
        }
        MathNode::Seq(items) => {
            let frac_idx = items.iter().position(|n| matches!(n, MathNode::Frac { .. }))?;
            // Only use stacked layout when the fraction is the final major term (e.g. `x = \frac{...}{...}`)
            if frac_idx + 1 != items.len() {
                return None;
            }
            let mut prefix = String::new();
            for item in &items[..frac_idx] {
                emit_unicode_node(item, &mut prefix);
            }
            if let MathNode::Frac { num, den } = &items[frac_idx] {
                let mut n = String::new();
                let mut d = String::new();
                emit_unicode_node(num, &mut n);
                emit_unicode_node(den, &mut d);
                return Some((prefix.trim().to_string(), n.trim().to_string(), d.trim().to_string()));
            }
            None
        }
        _ => None,
    }
}

/// Converts an ECMA-376 OMML XML fragment (`<m:oMath>...</m:oMath>`) back into clean LaTeX!
pub fn omml_to_latex(omml_xml: &str) -> String {
    let events = scan_xml_events(omml_xml);
    let mut idx = 0usize;
    let out = parse_omml_children(&events, &mut idx, None, 0);
    out.trim().to_string()
}

// ── Recursive-Descent LaTeX Parser ───────────────────────────────────────────

struct LatexParser<'a> {
    chars: &'a [char],
    pos: usize,
    depth: usize,
}

impl<'a> LatexParser<'a> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_seq(&mut self, stop_char: Option<char>) -> MathNode {
        if self.depth >= crate::constants::MAX_MATH_DEPTH {
            return MathNode::Seq(Vec::new());
        }
        self.depth += 1;
        let mut nodes = Vec::new();
        while self.pos < self.chars.len() {
            self.skip_ws();
            let Some(ch) = self.peek() else {
                break;
            };
            if Some(ch) == stop_char {
                self.pos += 1;
                break;
            }
            // Stop before `\right` when inside a `\left...\right` delimiter
            if ch == '\\' && self.starts_with_cmd("right") {
                break;
            }
            if let Some(node) = self.parse_scripted_atom() {
                nodes.push(node);
            } else {
                break;
            }
        }
        self.depth = self.depth.saturating_sub(1);
        if nodes.len() == 1 {
            nodes.into_iter().next().unwrap_or(MathNode::Seq(Vec::new()))
        } else {
            MathNode::Seq(nodes)
        }
    }

    fn starts_with_cmd(&self, cmd: &str) -> bool {
        if self.chars.get(self.pos) != Some(&'\\') {
            return false;
        }
        let cmd_chars: Vec<char> = cmd.chars().collect();
        let start = self.pos + 1;
        let end = start + cmd_chars.len();
        if end > self.chars.len() {
            return false;
        }
        if self.chars[start..end] != cmd_chars[..] {
            return false;
        }
        self.chars
            .get(end)
            .is_none_or(|next| !next.is_ascii_alphabetic())
    }

    fn parse_scripted_atom(&mut self) -> Option<MathNode> {
        let mut base = self.parse_atom()?;
        // If base is already an Nary operator, attach its limits + body inside parse_nary
        if matches!(base, MathNode::Nary { .. }) {
            return Some(base);
        }
        let mut sub: Option<Box<MathNode>> = None;
        let mut sup: Option<Box<MathNode>> = None;
        loop {
            self.skip_ws();
            match self.peek() {
                Some('_') => {
                    self.pos += 1;
                    if let Some(arg) = self.parse_group_or_atom() {
                        sub = Some(Box::new(arg));
                    }
                }
                Some('^') => {
                    self.pos += 1;
                    if let Some(arg) = self.parse_group_or_atom() {
                        sup = Some(Box::new(arg));
                    }
                }
                _ => break,
            }
        }
        if sub.is_some() || sup.is_some() {
            base = MathNode::SubSup {
                base: Box::new(base),
                sub,
                sup,
            };
        }
        Some(base)
    }

    fn parse_group_or_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        if self.peek() == Some('{') {
            self.pos += 1;
            Some(self.parse_seq(Some('}')))
        } else {
            self.parse_atom()
        }
    }

    fn parse_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let ch = self.peek()?;
        match ch {
            '{' => {
                self.pos += 1;
                Some(self.parse_seq(Some('}')))
            }
            '}' => None,
            '\\' => Some(self.parse_command()),
            '(' => {
                self.pos += 1;
                let inner = self.parse_seq(Some(')'));
                Some(MathNode::Delim {
                    open: "(".into(),
                    close: ")".into(),
                    inner: Box::new(inner),
                })
            }
            '[' => {
                self.pos += 1;
                let inner = self.parse_seq(Some(']'));
                Some(MathNode::Delim {
                    open: "[".into(),
                    close: "]".into(),
                    inner: Box::new(inner),
                })
            }
            c if c.is_ascii_digit() => {
                let mut num = String::new();
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() || d == '.' {
                        num.push(d);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Some(MathNode::Run(num))
            }
            _ => {
                self.pos += 1;
                let s = match ch {
                    '-' => "−".to_string(),
                    _ => ch.to_string(),
                };
                Some(MathNode::Run(s))
            }
        }
    }

    fn parse_command(&mut self) -> MathNode {
        // Skip leading `\`
        self.pos += 1;
        let Some(first) = self.peek() else {
            return MathNode::Run(String::new());
        };
        if !first.is_ascii_alphabetic() {
            self.pos += 1;
            return match first {
                '{' | '}' | '%' | '#' | '&' | '_' | '$' => MathNode::Run(first.to_string()),
                ',' | ';' | ':' | ' ' => MathNode::Run(" ".to_string()),
                '!' => MathNode::Run(String::new()),
                _ => MathNode::Run(first.to_string()),
            };
        }
        let mut cmd = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                cmd.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }

        match cmd.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let num = self.parse_group_or_atom().unwrap_or(MathNode::Run(String::new()));
                let den = self.parse_group_or_atom().unwrap_or(MathNode::Run(String::new()));
                MathNode::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                }
            }
            "sqrt" => {
                self.skip_ws();
                let index = if self.peek() == Some('[') {
                    self.pos += 1;
                    Some(Box::new(self.parse_seq(Some(']'))))
                } else {
                    None
                };
                let radicand = self.parse_group_or_atom().unwrap_or(MathNode::Run(String::new()));
                MathNode::Sqrt {
                    index,
                    radicand: Box::new(radicand),
                }
            }
            "text" | "mathrm" | "textrm" | "mathbf" | "operatorname" => {
                self.skip_ws();
                let txt = if self.peek() == Some('{') {
                    self.pos += 1;
                    self.read_raw_brace_text()
                } else {
                    self.next().map(|c| c.to_string()).unwrap_or_default()
                };
                MathNode::Text(txt)
            }
            "left" => {
                let open = self.read_delim_char();
                let inner = self.parse_seq(None);
                let close = if self.starts_with_cmd("right") {
                    self.pos += 6; // `\right`
                    self.read_delim_char()
                } else {
                    ")".to_string()
                };
                MathNode::Delim {
                    open,
                    close,
                    inner: Box::new(inner),
                }
            }
            "quad" => MathNode::Run("  ".into()),
            "qquad" => MathNode::Run("    ".into()),
            other => {
                if let Some(&(_, sym)) = NARY_OPERATORS.iter().find(|(k, _)| *k == other) {
                    return self.parse_nary(sym);
                }
                if let Some(&(_, sym)) = LATEX_SYMBOLS.iter().find(|(k, _)| *k == other) {
                    return MathNode::Run(sym.to_string());
                }
                if NAMED_FUNCTIONS.contains(&other) {
                    return MathNode::Text(other.to_string());
                }
                MathNode::Run(other.to_string())
            }
        }
    }

    fn parse_nary(&mut self, sym: &str) -> MathNode {
        let mut lower: Option<Box<MathNode>> = None;
        let mut upper: Option<Box<MathNode>> = None;
        loop {
            self.skip_ws();
            match self.peek() {
                Some('_') => {
                    self.pos += 1;
                    if let Some(arg) = self.parse_group_or_atom() {
                        lower = Some(Box::new(arg));
                    }
                }
                Some('^') => {
                    self.pos += 1;
                    if let Some(arg) = self.parse_group_or_atom() {
                        upper = Some(Box::new(arg));
                    }
                }
                _ => break,
            }
        }
        // Attach the immediately following scripted atom as the n-ary body (if present)
        let body = self
            .parse_scripted_atom()
            .unwrap_or(MathNode::Run(String::new()));
        MathNode::Nary {
            op: sym.to_string(),
            lower,
            upper,
            body: Box::new(body),
        }
    }

    fn read_delim_char(&mut self) -> String {
        self.skip_ws();
        match self.next() {
            Some('.') => String::new(),
            Some('\\') => match self.next() {
                Some('{') => "{".into(),
                Some('}') => "}".into(),
                Some('|') => "‖".into(),
                Some(c) => c.to_string(),
                None => String::new(),
            },
            Some(c) => c.to_string(),
            None => String::new(),
        }
    }

    fn read_raw_brace_text(&mut self) -> String {
        let mut out = String::new();
        let mut depth = 1usize;
        while let Some(c) = self.next() {
            match c {
                '{' => {
                    depth += 1;
                    out.push(c);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
        out
    }
}

// ── OMML XML Emitter ─────────────────────────────────────────────────────────

fn emit_omml_node(node: &MathNode, out: &mut String) {
    match node {
        MathNode::Seq(items) => {
            for item in items {
                emit_omml_node(item, out);
            }
        }
        MathNode::Run(s) => {
            if !s.is_empty() {
                out.push_str("<m:r><m:t>");
                out.push_str(&escape_xml(s));
                out.push_str("</m:t></m:r>");
            }
        }
        MathNode::Text(s) => {
            if !s.is_empty() {
                out.push_str(r#"<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space="preserve">"#);
                out.push_str(&escape_xml(s));
                out.push_str("</m:t></m:r>");
            }
        }
        MathNode::Frac { num, den } => {
            out.push_str("<m:f><m:num>");
            emit_omml_node(num, out);
            out.push_str("</m:num><m:den>");
            emit_omml_node(den, out);
            out.push_str("</m:den></m:f>");
        }
        MathNode::Sqrt { index, radicand } => {
            out.push_str("<m:rad>");
            if let Some(deg) = index {
                out.push_str("<m:deg>");
                emit_omml_node(deg, out);
                out.push_str("</m:deg>");
            } else {
                out.push_str(r#"<m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#);
            }
            out.push_str("<m:e>");
            emit_omml_node(radicand, out);
            out.push_str("</m:e></m:rad>");
        }
        MathNode::SubSup { base, sub, sup } => match (sub.as_deref(), sup.as_deref()) {
            (Some(sb), Some(sp)) => {
                out.push_str("<m:sSubSup><m:e>");
                emit_omml_node(base, out);
                out.push_str("</m:e><m:sub>");
                emit_omml_node(sb, out);
                out.push_str("</m:sub><m:sup>");
                emit_omml_node(sp, out);
                out.push_str("</m:sup></m:sSubSup>");
            }
            (Some(sb), None) => {
                out.push_str("<m:sSub><m:e>");
                emit_omml_node(base, out);
                out.push_str("</m:e><m:sub>");
                emit_omml_node(sb, out);
                out.push_str("</m:sub></m:sSub>");
            }
            (None, Some(sp)) => {
                out.push_str("<m:sSup><m:e>");
                emit_omml_node(base, out);
                out.push_str("</m:e><m:sup>");
                emit_omml_node(sp, out);
                out.push_str("</m:sup></m:sSup>");
            }
            (None, None) => emit_omml_node(base, out),
        },
        MathNode::Nary {
            op,
            lower,
            upper,
            body,
        } => {
            out.push_str(&format!(
                r#"<m:nary><m:naryPr><m:chr m:val="{}"/>"#,
                escape_xml(op)
            ));
            if lower.is_none() {
                out.push_str(r#"<m:subHide m:val="1"/>"#);
            }
            if upper.is_none() {
                out.push_str(r#"<m:supHide m:val="1"/>"#);
            }
            out.push_str("</m:naryPr><m:sub>");
            if let Some(lo) = lower {
                emit_omml_node(lo, out);
            }
            out.push_str("</m:sub><m:sup>");
            if let Some(hi) = upper {
                emit_omml_node(hi, out);
            }
            out.push_str("</m:sup><m:e>");
            emit_omml_node(body, out);
            out.push_str("</m:e></m:nary>");
        }
        MathNode::Delim { open, close, inner } => {
            out.push_str(&format!(
                r#"<m:d><m:dPr><m:begChr m:val="{}"/><m:endChr m:val="{}"/></m:dPr><m:e>"#,
                escape_xml(open),
                escape_xml(close)
            ));
            emit_omml_node(inner, out);
            out.push_str("</m:e></m:d>");
        }
    }
}

// ── Unicode Mathematical Typography Emitter ──────────────────────────────────

fn emit_unicode_node(node: &MathNode, out: &mut String) {
    match node {
        MathNode::Seq(items) => {
            for (idx, item) in items.iter().enumerate() {
                let needs_pad = matches!(
                    item,
                    MathNode::Run(s) if matches!(s.as_str(), "=" | "+" | "−" | "±" | "∓" | "×" | "÷" | "≤" | "≥" | "≠" | "≈" | "≡" | "→" | "⇒" | "⇔")
                );
                if needs_pad && idx > 0 && !out.ends_with(' ') {
                    out.push(' ');
                }
                emit_unicode_node(item, out);
                if needs_pad && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
        }
        MathNode::Run(s) | MathNode::Text(s) => out.push_str(s),
        MathNode::Frac { num, den } => {
            let mut n = String::new();
            let mut d = String::new();
            emit_unicode_node(num, &mut n);
            emit_unicode_node(den, &mut d);
            let nt = n.trim();
            let dt = d.trim();
            if nt.len() > 2 || nt.contains(' ') {
                out.push('(');
                out.push_str(nt);
                out.push(')');
            } else {
                out.push_str(nt);
            }
            out.push('/');
            if dt.len() > 2 || dt.contains(' ') {
                out.push('(');
                out.push_str(dt);
                out.push(')');
            } else {
                out.push_str(dt);
            }
        }
        MathNode::Sqrt { index, radicand } => {
            if let Some(deg) = index {
                let mut idx_s = String::new();
                emit_unicode_node(deg, &mut idx_s);
                out.push_str(&to_unicode_superscript(idx_s.trim()));
            }
            out.push('√');
            let mut rad = String::new();
            emit_unicode_node(radicand, &mut rad);
            let rt = rad.trim();
            if rt.chars().count() > 1 {
                out.push('(');
                out.push_str(rt);
                out.push(')');
            } else {
                out.push_str(rt);
            }
        }
        MathNode::SubSup { base, sub, sup } => {
            emit_unicode_node(base, out);
            if let Some(sb) = sub {
                let mut s = String::new();
                emit_unicode_node(sb, &mut s);
                out.push_str(&to_unicode_subscript(s.trim()));
            }
            if let Some(sp) = sup {
                let mut s = String::new();
                emit_unicode_node(sp, &mut s);
                out.push_str(&to_unicode_superscript(s.trim()));
            }
        }
        MathNode::Nary {
            op,
            lower,
            upper,
            body,
        } => {
            out.push_str(op);
            if let Some(lo) = lower {
                let mut s = String::new();
                emit_unicode_node(lo, &mut s);
                out.push_str(&to_unicode_subscript(s.trim()));
            }
            if let Some(hi) = upper {
                let mut s = String::new();
                emit_unicode_node(hi, &mut s);
                out.push_str(&to_unicode_superscript(s.trim()));
            }
            out.push(' ');
            emit_unicode_node(body, out);
        }
        MathNode::Delim { open, close, inner } => {
            out.push_str(open);
            emit_unicode_node(inner, out);
            out.push_str(close);
        }
    }
}

fn to_unicode_superscript(s: &str) -> String {
    let mut mapped = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(sup) = match ch {
            '0' => Some('⁰'),
            '1' => Some('¹'),
            '2' => Some('²'),
            '3' => Some('³'),
            '4' => Some('⁴'),
            '5' => Some('⁵'),
            '6' => Some('⁶'),
            '7' => Some('⁷'),
            '8' => Some('⁸'),
            '9' => Some('⁹'),
            '+' => Some('⁺'),
            '-' | '−' => Some('⁻'),
            '=' => Some('⁼'),
            '(' => Some('⁽'),
            ')' => Some('⁾'),
            'n' => Some('ⁿ'),
            'i' => Some('ⁱ'),
            _ => None,
        } {
            mapped.push(sup);
        } else {
            return format!("^({s})");
        }
    }
    mapped
}

fn to_unicode_subscript(s: &str) -> String {
    let mut mapped = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(sub) = match ch {
            '0' => Some('₀'),
            '1' => Some('₁'),
            '2' => Some('₂'),
            '3' => Some('₃'),
            '4' => Some('₄'),
            '5' => Some('₅'),
            '6' => Some('₆'),
            '7' => Some('₇'),
            '8' => Some('₈'),
            '9' => Some('₉'),
            '+' => Some('₊'),
            '-' | '−' => Some('₋'),
            '=' => Some('₌'),
            '(' => Some('₍'),
            ')' => Some('₎'),
            'a' => Some('ₐ'),
            'e' => Some('ₑ'),
            'i' => Some('ᵢ'),
            'j' => Some('ⱼ'),
            'k' => Some('ₖ'),
            'm' => Some('ₘ'),
            'n' => Some('ₙ'),
            'o' => Some('ₒ'),
            'r' => Some('ᵣ'),
            't' => Some('ₜ'),
            'x' => Some('ₓ'),
            _ => None,
        } {
            mapped.push(sub);
        } else {
            return format!("_({s})");
        }
    }
    mapped
}

// ── Reverse OMML XML -> LaTeX Converter ──────────────────────────────────────

fn parse_omml_children(
    events: &[XmlEvent<'_>],
    idx: &mut usize,
    end_tag: Option<&str>,
    depth: usize,
) -> String {
    if depth >= crate::constants::MAX_MATH_DEPTH {
        *idx = events.len();
        return String::new();
    }
    let mut out = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } => {
                *idx += 1;
                if end_tag.is_some_and(|e| local_name(name) == e) {
                    break;
                }
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "f" => out.push_str(&parse_omml_frac(events, idx, depth + 1)),
                    "rad" => out.push_str(&parse_omml_rad(events, idx, depth + 1)),
                    "sSup" => out.push_str(&parse_omml_script(events, idx, "sSup", depth + 1)),
                    "sSub" => out.push_str(&parse_omml_script(events, idx, "sSub", depth + 1)),
                    "sSubSup" => out.push_str(&parse_omml_script(events, idx, "sSubSup", depth + 1)),
                    "nary" => out.push_str(&parse_omml_nary(events, idx, depth + 1)),
                    "d" => out.push_str(&parse_omml_delim(events, idx, depth + 1)),
                    "t" => {
                        let txt = collect_omml_text(events, idx);
                        out.push_str(&unicode_math_to_latex(&txt));
                    }
                    "rPr" | "fPr" | "radPr" | "sSupPr" | "sSubPr" | "sSubSupPr" | "naryPr"
                    | "dPr" | "oMathParaPr" => {
                        skip_omml_element(events, idx, loc);
                    }
                    _ => {
                        out.push_str(&parse_omml_children(events, idx, Some(loc), depth + 1));
                    }
                }
            }
            _ => {
                *idx += 1;
            }
        }
    }
    out
}

fn collect_omml_text(events: &[XmlEvent<'_>], idx: &mut usize) -> String {
    let mut buf = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::Text(raw) => {
                buf.push_str(&decode_xml_entities(raw));
                *idx += 1;
            }
            XmlEvent::EndTag { name } if local_name(name) == "t" => {
                *idx += 1;
                break;
            }
            _ => {
                *idx += 1;
            }
        }
    }
    buf
}

fn skip_omml_element(events: &[XmlEvent<'_>], idx: &mut usize, tag: &str) {
    let mut depth = 1usize;
    while *idx < events.len() && depth > 0 {
        match events[*idx] {
            XmlEvent::StartTag { name, .. } if local_name(name) == tag => depth += 1,
            XmlEvent::EndTag { name } if local_name(name) == tag => depth -= 1,
            _ => {}
        }
        *idx += 1;
    }
}

fn parse_omml_frac(events: &[XmlEvent<'_>], idx: &mut usize, depth: usize) -> String {
    let mut num = String::new();
    let mut den = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } if local_name(name) == "f" => {
                *idx += 1;
                break;
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "num" => num = parse_omml_children(events, idx, Some("num"), depth + 1),
                    "den" => den = parse_omml_children(events, idx, Some("den"), depth + 1),
                    _ => skip_omml_element(events, idx, loc),
                }
            }
            _ => *idx += 1,
        }
    }
    format!("\\frac{{{num}}}{{{den}}}")
}

fn parse_omml_rad(events: &[XmlEvent<'_>], idx: &mut usize, depth: usize) -> String {
    let mut deg = String::new();
    let mut body = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } if local_name(name) == "rad" => {
                *idx += 1;
                break;
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "deg" => deg = parse_omml_children(events, idx, Some("deg"), depth + 1),
                    "e" => body = parse_omml_children(events, idx, Some("e"), depth + 1),
                    _ => skip_omml_element(events, idx, loc),
                }
            }
            _ => *idx += 1,
        }
    }
    if deg.trim().is_empty() {
        format!("\\sqrt{{{body}}}")
    } else {
        format!("\\sqrt[{}]{{{body}}}", deg.trim())
    }
}

fn parse_omml_script(events: &[XmlEvent<'_>], idx: &mut usize, tag: &str, depth: usize) -> String {
    let mut base = String::new();
    let mut sub = String::new();
    let mut sup = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } if local_name(name) == tag => {
                *idx += 1;
                break;
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "e" => base = parse_omml_children(events, idx, Some("e"), depth + 1),
                    "sub" => sub = parse_omml_children(events, idx, Some("sub"), depth + 1),
                    "sup" => sup = parse_omml_children(events, idx, Some("sup"), depth + 1),
                    _ => skip_omml_element(events, idx, loc),
                }
            }
            _ => *idx += 1,
        }
    }
    let mut out = base;
    if !sub.is_empty() {
        out.push_str(&format!("_{{{sub}}}"));
    }
    if !sup.is_empty() {
        out.push_str(&format!("^{{{sup}}}"));
    }
    out
}

fn parse_omml_nary(events: &[XmlEvent<'_>], idx: &mut usize, depth: usize) -> String {
    let mut op_sym = "∫".to_string();
    let mut sub = String::new();
    let mut sup = String::new();
    let mut body = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } if local_name(name) == "nary" => {
                *idx += 1;
                break;
            }
            XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw }
                if local_name(name) == "chr" =>
            {
                if let Some(v) = extract_xml_attr(attrs_raw, "m:val")
                    .or_else(|| extract_xml_attr(attrs_raw, "val"))
                {
                    op_sym = v;
                }
                *idx += 1;
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "naryPr" => {
                        // Scan inside naryPr for `<m:chr m:val="..."/>`
                        while *idx < events.len() {
                            match events[*idx] {
                                XmlEvent::EndTag { name: en } if local_name(en) == "naryPr" => {
                                    *idx += 1;
                                    break;
                                }
                                XmlEvent::EmptyTag { name: cn, attrs_raw: ar }
                                | XmlEvent::StartTag { name: cn, attrs_raw: ar }
                                    if local_name(cn) == "chr" =>
                                {
                                    if let Some(v) = extract_xml_attr(ar, "m:val")
                                        .or_else(|| extract_xml_attr(ar, "val"))
                                    {
                                        op_sym = v;
                                    }
                                    *idx += 1;
                                }
                                _ => *idx += 1,
                            }
                        }
                    }
                    "sub" => sub = parse_omml_children(events, idx, Some("sub"), depth + 1),
                    "sup" => sup = parse_omml_children(events, idx, Some("sup"), depth + 1),
                    "e" => body = parse_omml_children(events, idx, Some("e"), depth + 1),
                    _ => skip_omml_element(events, idx, loc),
                }
            }
            _ => *idx += 1,
        }
    }
    let cmd = NARY_OPERATORS
        .iter()
        .find(|(_, sym)| *sym == op_sym.as_str())
        .map(|(k, _)| format!("\\{k}"))
        .unwrap_or(op_sym);
    let mut out = cmd;
    if !sub.is_empty() {
        out.push_str(&format!("_{{{sub}}}"));
    }
    if !sup.is_empty() {
        out.push_str(&format!("^{{{sup}}}"));
    }
    if !body.is_empty() {
        out.push(' ');
        out.push_str(&body);
    }
    out
}

fn parse_omml_delim(events: &[XmlEvent<'_>], idx: &mut usize, depth: usize) -> String {
    let mut open = "(".to_string();
    let mut close = ")".to_string();
    let mut inner = String::new();
    while *idx < events.len() {
        match events[*idx] {
            XmlEvent::EndTag { name } if local_name(name) == "d" => {
                *idx += 1;
                break;
            }
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                *idx += 1;
                match loc {
                    "dPr" => {
                        while *idx < events.len() {
                            match events[*idx] {
                                XmlEvent::EndTag { name: en } if local_name(en) == "dPr" => {
                                    *idx += 1;
                                    break;
                                }
                                XmlEvent::EmptyTag { name: cn, attrs_raw: ar }
                                | XmlEvent::StartTag { name: cn, attrs_raw: ar } => {
                                    let cloc = local_name(cn);
                                    if cloc == "begChr"
                                        && let Some(v) = extract_xml_attr(ar, "m:val")
                                            .or_else(|| extract_xml_attr(ar, "val"))
                                    {
                                        open = v;
                                    } else if cloc == "endChr"
                                        && let Some(v) = extract_xml_attr(ar, "m:val")
                                            .or_else(|| extract_xml_attr(ar, "val"))
                                    {
                                        close = v;
                                    }
                                    *idx += 1;
                                }
                                _ => *idx += 1,
                            }
                        }
                    }
                    "e" => {
                        if !inner.is_empty() {
                            inner.push_str(", ");
                        }
                        inner.push_str(&parse_omml_children(events, idx, Some("e"), depth + 1));
                    }
                    _ => skip_omml_element(events, idx, loc),
                }
            }
            _ => *idx += 1,
        }
    }
    format!("{open}{inner}{close}")
}

fn unicode_math_to_latex(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii() {
            out.push(ch);
            continue;
        }
        if ch == '−' {
            out.push('-');
            continue;
        }
        let mut s_buf = [0u8; 4];
        let s = ch.encode_utf8(&mut s_buf);
        if let Some((cmd, _)) = LATEX_SYMBOLS.iter().find(|(_, sym)| *sym == s) {
            if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('{') {
                out.push(' ');
            }
            out.push('\\');
            out.push_str(cmd);
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Deterministic detector for inline `$...$` LaTeX math segments inside prose without misclassifying
/// currency values such as `$5,000` or `$1.2M`. Returns `(before, latex, after)` for the first
/// genuine inline math span found in `text`.
pub fn split_first_inline_math(text: &str) -> Option<(&str, &str, &str)> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            // Skip escaped `\$` or display `$$`
            if (i > 0 && bytes[i - 1] == b'\\') || bytes.get(i + 1) == Some(&b'$') {
                i += 2;
                continue;
            }
            let start = i + 1;
            if start >= bytes.len() || bytes[start].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            // Find matching closing `$` on the same line
            let mut j = start;
            let mut found_end = None;
            while j < bytes.len() {
                if bytes[j] == b'\n' {
                    break;
                }
                if bytes[j] == b'$' && bytes[j - 1] != b'\\' && bytes.get(j + 1) != Some(&b'$') {
                    if !bytes[j - 1].is_ascii_whitespace() {
                        found_end = Some(j);
                    }
                    break;
                }
                j += 1;
            }
            if let Some(end) = found_end {
                let inner = &text[start..end];
                if looks_like_inline_math(inner) {
                    return Some((&text[..i], inner, &text[end + 1..]));
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    None
}

fn looks_like_inline_math(inner: &str) -> bool {
    if inner.is_empty() || inner.len() > 240 {
        return false;
    }
    // Reject currency-looking values like `5,000` or `12.50`
    let has_math_syntax = inner.contains('\\')
        || inner.contains('^')
        || inner.contains('_')
        || inner.contains('=')
        || inner.contains('+')
        || inner.contains('<')
        || inner.contains('>');
    if has_math_syntax {
        return true;
    }
    // Allow short single-variable or algebraic terms like `$x$`, `$a - b$`, `$f(x)$`
    let has_alpha = inner.chars().any(|c| c.is_ascii_alphabetic());
    let starts_digit_currency = inner.chars().next().is_some_and(|c| c.is_ascii_digit())
        && !inner.contains(' ')
        && !inner.chars().any(|c| matches!(c, '*' | '/' | '-' | '('));
    has_alpha && !starts_digit_currency && inner.len() <= 24
}
