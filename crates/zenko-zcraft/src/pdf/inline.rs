//! Zero-regex deterministic inline Markdown span parser & TrueType mixed-font line wrapper.
//!
//! Supports:
//! - `**bold**` / `__bold__`
//! - `*italic*` / `_italic_`
//! - `***bold italic***`
//! - `` `inline code` `` (rendered in monospace inside a subtle tinted pill)
//! - `~~strikethrough~~`
//! - `[label](https://...)` / `mailto:` clickable PDF URI link annotations (safe schemes only)
//! - `[^id]` footnote superscript references
//! - Backslash escapes (`\*`, `\_`, `` \` ``, `\[`, `\\`)

use crate::fonts::{FontBundle, FontRole};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub superscript: bool,
    pub link_url: Option<String>,
}

impl InlineStyle {
    pub fn font_role(&self) -> FontRole {
        if self.code {
            FontRole::Mono
        } else if self.bold {
            FontRole::Bold
        } else if self.italic {
            FontRole::Italic
        } else {
            FontRole::Regular
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub text: String,
    pub style: InlineStyle,
}

#[derive(Debug, Clone)]
pub struct WrappedRichRun {
    pub x_offset: f32,
    pub width_pt: f32,
    pub role: FontRole,
    pub size_pt: f32,
    pub style: InlineStyle,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct WrappedRichLine {
    pub runs: Vec<WrappedRichRun>,
    pub width_pt: f32,
}

pub const INLINE_CODE_PAD_X: f32 = 2.6;
pub const INLINE_CODE_SIZE_SCALE: f32 = 0.88;
pub const SUPERSCRIPT_SIZE_SCALE: f32 = 0.68;

/// Returns true iff `url` uses a safe clickable PDF URI scheme (`http://`, `https://`, `mailto:`).
pub fn is_safe_pdf_uri(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
}

/// Parses inline Markdown into styled spans deterministically without regex.
pub fn parse_inline_spans(input: &str, base: InlineStyle) -> Vec<InlineSpan> {
    let mut out = Vec::new();
    parse_into(input, &base, &mut out, 0);
    if out.is_empty() && !input.is_empty() {
        out.push(InlineSpan {
            text: input.to_string(),
            style: base,
        });
    }
    coalesce_spans(out)
}

fn push_text(out: &mut Vec<InlineSpan>, buf: &mut String, style: &InlineStyle) {
    if !buf.is_empty() {
        out.push(InlineSpan {
            text: std::mem::take(buf),
            style: style.clone(),
        });
    }
}

fn parse_into(input: &str, style: &InlineStyle, out: &mut Vec<InlineSpan>, depth: usize) {
    if depth >= 6 {
        if !input.is_empty() {
            out.push(InlineSpan {
                text: input.to_string(),
                style: style.clone(),
            });
        }
        return;
    }

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain = String::new();

    while i < len {
        let b = bytes[i];

        // 1. Backslash escape
        if b == b'\\' && i + 1 < len {
            let next_str = &input[i + 1..];
            if let Some(ch) = next_str.chars().next() {
                plain.push(ch);
                i += 1 + ch.len_utf8();
                continue;
            }
        }

        // 2. Inline code span (`code`) — no nested inline parsing
        if b == b'`'
            && let Some(rel_end) = input[i + 1..].find('`')
            && rel_end > 0
        {
            push_text(out, &mut plain, style);
            let inner = &input[i + 1..i + 1 + rel_end];
            let mut code_style = style.clone();
            code_style.code = true;
            out.push(InlineSpan {
                text: inner.to_string(),
                style: code_style,
            });
            i += rel_end + 2;
            continue;
        }

        // 3. Footnote reference `[^id]`
        if b == b'['
            && i + 2 < len
            && bytes[i + 1] == b'^'
            && let Some(rel_end) = input[i + 2..].find(']')
            && rel_end > 0
            && rel_end <= 16
        {
            let id = &input[i + 2..i + 2 + rel_end];
            if id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            {
                push_text(out, &mut plain, style);
                let mut sup_style = style.clone();
                sup_style.superscript = true;
                out.push(InlineSpan {
                    text: format!("[{id}]"),
                    style: sup_style,
                });
                i += rel_end + 3;
                continue;
            }
        }

        // 4. Markdown link `[label](url)`
        if b == b'['
            && let Some((label, url, consumed)) = parse_md_link(&input[i..])
        {
            push_text(out, &mut plain, style);
            let mut link_style = style.clone();
            if is_safe_pdf_uri(url) {
                link_style.link_url = Some(url.trim().to_string());
            }
            parse_into(label, &link_style, out, depth + 1);
            i += consumed;
            continue;
        }

        // 5. Bold + Italic (`***...***`)
        if i + 3 < len
            && &bytes[i..i + 3] == b"***"
            && let Some(rel_end) = find_closing_delim(&input[i + 3..], "***")
            && rel_end > 0
        {
            push_text(out, &mut plain, style);
            let mut bi = style.clone();
            bi.bold = true;
            bi.italic = true;
            parse_into(&input[i + 3..i + 3 + rel_end], &bi, out, depth + 1);
            i += rel_end + 6;
            continue;
        }

        // 6. Bold (`**...**` or `__...__`)
        if i + 2 < len && (&bytes[i..i + 2] == b"**" || &bytes[i..i + 2] == b"__") {
            let delim = &input[i..i + 2];
            if let Some(rel_end) = find_closing_delim(&input[i + 2..], delim)
                && rel_end > 0
            {
                push_text(out, &mut plain, style);
                let mut bold_s = style.clone();
                bold_s.bold = true;
                parse_into(&input[i + 2..i + 2 + rel_end], &bold_s, out, depth + 1);
                i += rel_end + 4;
                continue;
            }
        }

        // 7. Strikethrough (`~~...~~`)
        if i + 2 < len
            && &bytes[i..i + 2] == b"~~"
            && let Some(rel_end) = find_closing_delim(&input[i + 2..], "~~")
            && rel_end > 0
        {
            push_text(out, &mut plain, style);
            let mut st = style.clone();
            st.strike = true;
            parse_into(&input[i + 2..i + 2 + rel_end], &st, out, depth + 1);
            i += rel_end + 4;
            continue;
        }

        // 8. Italic (`*...*` or word-bounded `_..._`)
        if (b == b'*' || b == b'_') && i + 1 < len && bytes[i + 1] != b' ' {
            let prev_alnum = i > 0 && bytes[i - 1].is_ascii_alphanumeric();
            // Do not break snake_case identifiers like `foo_bar_baz` into italics!
            if !(b == b'_' && prev_alnum) {
                let delim = &input[i..i + 1];
                if let Some(rel_end) = find_closing_single(&input[i + 1..], b)
                    && rel_end > 0
                {
                    let inner = &input[i + 1..i + 1 + rel_end];
                    if !inner.ends_with(' ') {
                        let _ = delim;
                        push_text(out, &mut plain, style);
                        let mut it = style.clone();
                        it.italic = true;
                        parse_into(inner, &it, out, depth + 1);
                        i += rel_end + 2;
                        continue;
                    }
                }
            }
        }

        // Regular UTF-8 char
        if let Some(ch) = input[i..].chars().next() {
            plain.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    push_text(out, &mut plain, style);
}

fn find_closing_delim(s: &str, delim: &str) -> Option<usize> {
    let mut pos = 0usize;
    while let Some(rel) = s[pos..].find(delim) {
        let idx = pos + rel;
        if idx > 0 && s.as_bytes()[idx - 1] == b'\\' {
            pos = idx + delim.len();
            continue;
        }
        return Some(idx);
    }
    None
}

fn find_closing_single(s: &str, delim_byte: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == delim_byte {
            if idx > 0 && bytes[idx - 1] == b'\\' {
                continue;
            }
            if idx + 1 < bytes.len() && bytes[idx + 1] == delim_byte {
                continue;
            }
            // For `_`, ensure closing isn't inside snake_case
            if delim_byte == b'_'
                && idx + 1 < bytes.len()
                && bytes[idx + 1].is_ascii_alphanumeric()
            {
                continue;
            }
            return Some(idx);
        }
    }
    None
}

fn parse_md_link(s: &str) -> Option<(&str, &str, usize)> {
    let rest = s.strip_prefix('[')?;
    let mut depth = 0usize;
    let mut close_bracket = None;
    for (idx, b) in rest.bytes().enumerate() {
        match b {
            b'[' => depth += 1,
            b']' if depth == 0 => {
                close_bracket = Some(idx);
                break;
            }
            b']' => depth -= 1,
            _ => {}
        }
    }
    let b_idx = close_bracket?;
    let label = &rest[..b_idx];
    let after_b = &rest[b_idx + 1..];
    let url_rest = after_b.strip_prefix('(')?;
    let mut p_depth = 0usize;
    let mut close_paren = None;
    for (idx, b) in url_rest.bytes().enumerate() {
        match b {
            b'(' => p_depth += 1,
            b')' if p_depth == 0 => {
                close_paren = Some(idx);
                break;
            }
            b')' => p_depth -= 1,
            _ => {}
        }
    }
    let p_idx = close_paren?;
    let url = &url_rest[..p_idx];
    if label.trim().is_empty() || url.trim().is_empty() {
        return None;
    }
    let consumed = 1 + b_idx + 1 + 1 + p_idx + 1;
    Some((label, url, consumed))
}

fn coalesce_spans(spans: Vec<InlineSpan>) -> Vec<InlineSpan> {
    let mut out: Vec<InlineSpan> = Vec::with_capacity(spans.len());
    for sp in spans {
        if sp.text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut()
            && last.style == sp.style
            && !sp.style.code
            && !sp.style.superscript
        {
            last.text.push_str(&sp.text);
            continue;
        }
        out.push(sp);
    }
    out
}

// ── TrueType-Accurate Mixed-Span Line Wrapper ────────────────────────────────

#[derive(Debug, Clone)]
struct WrapToken {
    text: String,
    style: InlineStyle,
    is_space: bool,
}

fn tokenize_spans(spans: &[InlineSpan]) -> Vec<WrapToken> {
    let mut tokens = Vec::new();
    for sp in spans {
        if sp.style.code || sp.style.superscript {
            // Keep inline code pills and footnote refs atomic unless they exceed max_w
            tokens.push(WrapToken {
                text: sp.text.clone(),
                style: sp.style.clone(),
                is_space: false,
            });
            continue;
        }
        let mut buf = String::new();
        let mut cur_space: Option<bool> = None;
        for ch in sp.text.chars() {
            let is_sp = ch.is_whitespace();
            if cur_space.is_some_and(|prev| prev != is_sp) && !buf.is_empty() {
                tokens.push(WrapToken {
                    text: std::mem::take(&mut buf),
                    style: sp.style.clone(),
                    is_space: cur_space.unwrap_or(false),
                });
            }
            cur_space = Some(is_sp);
            if is_sp {
                if buf.is_empty() {
                    buf.push(' ');
                }
            } else {
                buf.push(ch);
            }
        }
        if !buf.is_empty() {
            tokens.push(WrapToken {
                text: buf,
                style: sp.style.clone(),
                is_space: cur_space.unwrap_or(false),
            });
        }
    }
    tokens
}

fn span_size_pt(base_size_pt: f32, style: &InlineStyle) -> f32 {
    if style.superscript {
        (base_size_pt * SUPERSCRIPT_SIZE_SCALE).max(6.0)
    } else if style.code {
        (base_size_pt * INLINE_CODE_SIZE_SCALE).max(7.2)
    } else {
        base_size_pt
    }
}

fn measure_token(fonts: &FontBundle, base_size_pt: f32, style: &InlineStyle, text: &str) -> (FontRole, f32, f32) {
    let role = style.font_role();
    let sz = span_size_pt(base_size_pt, style);
    let mut w = fonts.face(role).measure_width_pt(sz, text);
    if style.code {
        w += INLINE_CODE_PAD_X * 2.0;
    }
    (role, sz, w)
}

/// Wraps mixed-style inline spans across lines of at most `max_w` PDF points using exact
/// TrueType glyph advance metrics.
pub fn wrap_inline_spans(
    fonts: &FontBundle,
    base_size_pt: f32,
    spans: &[InlineSpan],
    max_w: f32,
) -> Vec<WrappedRichLine> {
    let tokens = tokenize_spans(spans);
    let mut lines: Vec<WrappedRichLine> = Vec::new();
    let mut cur_runs: Vec<WrappedRichRun> = Vec::new();
    let mut cur_w = 0.0_f32;
    let bound = max_w.max(24.0);

    let flush_line = |lines: &mut Vec<WrappedRichLine>,
                      runs: &mut Vec<WrappedRichRun>,
                      width: &mut f32| {
        // Trim trailing whitespace run
        while runs.last().is_some_and(|r| r.text.trim().is_empty() && !r.style.code) {
            if let Some(popped) = runs.pop() {
                *width = (*width - popped.width_pt).max(0.0);
            }
        }
        let coalesced = coalesce_runs(std::mem::take(runs));
        lines.push(WrappedRichLine {
            runs: coalesced,
            width_pt: *width,
        });
        *width = 0.0;
    };

    for tok in tokens {
        if tok.is_space && cur_runs.is_empty() {
            continue;
        }
        let (role, sz, tok_w) = measure_token(fonts, base_size_pt, &tok.style, &tok.text);

        if cur_w + tok_w <= bound || (cur_runs.is_empty() && tok_w <= bound) {
            cur_runs.push(WrappedRichRun {
                x_offset: cur_w,
                width_pt: tok_w,
                role,
                size_pt: sz,
                style: tok.style,
                text: tok.text,
            });
            cur_w += tok_w;
            continue;
        }

        if !cur_runs.is_empty() {
            flush_line(&mut lines, &mut cur_runs, &mut cur_w);
            if tok.is_space {
                continue;
            }
        }

        // If a single token exceeds `bound`, break it cleanly by characters
        if tok_w > bound {
            let pad = if tok.style.code { INLINE_CODE_PAD_X * 2.0 } else { 0.0 };
            let mut piece = String::new();
            for ch in tok.text.chars() {
                let probe = format!("{piece}{ch}");
                let pw = fonts.face(role).measure_width_pt(sz, &probe) + pad;
                if pw > bound && !piece.is_empty() {
                    let exact_w = fonts.face(role).measure_width_pt(sz, &piece) + pad;
                    cur_runs.push(WrappedRichRun {
                        x_offset: cur_w,
                        width_pt: exact_w,
                        role,
                        size_pt: sz,
                        style: tok.style.clone(),
                        text: std::mem::take(&mut piece),
                    });
                    cur_w += exact_w;
                    flush_line(&mut lines, &mut cur_runs, &mut cur_w);
                }
                piece.push(ch);
            }
            if !piece.is_empty() {
                let exact_w = fonts.face(role).measure_width_pt(sz, &piece) + pad;
                cur_runs.push(WrappedRichRun {
                    x_offset: cur_w,
                    width_pt: exact_w,
                    role,
                    size_pt: sz,
                    style: tok.style,
                    text: piece,
                });
                cur_w += exact_w;
            }
        } else {
            cur_runs.push(WrappedRichRun {
                x_offset: cur_w,
                width_pt: tok_w,
                role,
                size_pt: sz,
                style: tok.style,
                text: tok.text,
            });
            cur_w += tok_w;
        }
    }

    if !cur_runs.is_empty() || lines.is_empty() {
        flush_line(&mut lines, &mut cur_runs, &mut cur_w);
    }
    lines
}

fn coalesce_runs(runs: Vec<WrappedRichRun>) -> Vec<WrappedRichRun> {
    let mut out: Vec<WrappedRichRun> = Vec::with_capacity(runs.len());
    for run in runs {
        if let Some(last) = out.last_mut()
            && last.style == run.style
            && last.role == run.role
            && (last.size_pt - run.size_pt).abs() < 0.01
            && !run.style.code
            && !run.style.superscript
        {
            last.text.push_str(&run.text);
            last.width_pt += run.width_pt;
            continue;
        }
        out.push(run);
    }
    out
}
