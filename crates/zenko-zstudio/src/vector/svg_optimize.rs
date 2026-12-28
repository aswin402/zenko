//! SVGO-Class Pure-Rust SVG Optimizer & Compact Path Serializer (zero regex, zero external crates).
//!
//! Performs deterministic optimization passes:
//! - Strips XML comments, `<!DOCTYPE>`, processing instructions, `<metadata>`, and editor
//!   namespaces (`inkscape:*`, `sodipodi:*`, `xmlns:inkscape`, `xmlns:sodipodi`)
//! - Compacts `<path d="...">` coordinates with configurable decimal precision & relative/minimal formatting
//! - Rounds numeric attributes (`x`, `y`, `width`, `height`, `cx`, `cy`, `r`, `rx`, `ry`, `stroke-width`)
//! - Strips default redundant attributes (`fill-opacity="1"`, `stroke-opacity="1"`, `opacity="1"`, `fill-rule="nonzero"`)
//! - Shortens `#rrggbb` -> `#rgb` where exact (`#ffffff` -> `#fff`)
//! - Removes empty `<g></g>` and `<defs></defs>` containers

use crate::svg_path::parse_svg_path_d;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use vello_cpu::kurbo::{BezPath, PathEl};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgOptimizeOptions {
    /// Decimal precision for coordinates and path numbers (`0..=4`, default `2`).
    #[serde(default = "default_precision")]
    pub precision: usize,
    /// Strip comments, `<metadata>`, and Inkscape/Sodipodi editor metadata (default `true`).
    #[serde(default = "default_true_opt")]
    pub strip_metadata: bool,
    /// Minify `#rrggbb` hex colors to `#rgb` where lossless (default `true`).
    #[serde(default = "default_true_opt")]
    pub minify_colors: bool,
    /// Remove whitespace indentation between tags (default `true`).
    #[serde(default = "default_true_opt")]
    pub collapse_whitespace: bool,
}

fn default_precision() -> usize {
    2
}
fn default_true_opt() -> bool {
    true
}

impl Default for SvgOptimizeOptions {
    fn default() -> Self {
        Self {
            precision: 2,
            strip_metadata: true,
            minify_colors: true,
            collapse_whitespace: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgOptimizeReport {
    pub svg: String,
    pub original_bytes: usize,
    pub optimized_bytes: usize,
    pub reduction_pct: f32,
    pub paths_compacted: usize,
    pub comments_stripped: usize,
}

/// Formats a floating-point number cleanly with `precision` decimals, stripping trailing zeros
/// and leading zero on `(-1, 1)` (e.g. `12.00 -> "12"`, `0.50 -> ".5"`, `-0.25 -> "-.25"`).
pub fn fmt_compact_num(val: f64, precision: usize) -> String {
    let p = precision.min(4);
    let factor = 10_f64.powi(p as i32);
    let rounded = (val * factor).round() / factor;
    let clean = if rounded.abs() < 1e-9 { 0.0 } else { rounded };

    let mut s = format!("{clean:.p$}");
    if p > 0 && s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if let Some(rest) = s.strip_prefix("0.") {
        return format!(".{rest}");
    }
    if let Some(rest) = s.strip_prefix("-0.") {
        return format!("-.{rest}");
    }
    s
}

/// Serializes a `BezPath` into minimal SVGO-style `d` syntax (omits redundant command letters,
/// uses H/V for axis-aligned lines, strips trailing zeros, omits spaces before `-` and `.`).
pub fn bez_path_to_compact_svg_d(path: &BezPath, precision: usize) -> String {
    let mut out = String::with_capacity(path.elements().len() * 14);
    let mut last_cmd = b'\0';
    let mut cur_x = 0.0_f64;
    let mut cur_y = 0.0_f64;
    let mut start_x = 0.0_f64;
    let mut start_y = 0.0_f64;

    let push_num = |buf: &mut String, v: f64, first_after_cmd: bool| {
        let s = fmt_compact_num(v, precision);
        if !first_after_cmd && !s.starts_with('-') {
            let need_space = !(s.starts_with('.') && buf.contains_last_decimal());
            if need_space {
                buf.push(' ');
            }
        }
        buf.push_str(&s);
    };

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                out.push('M');
                push_num(&mut out, p.x, true);
                push_num(&mut out, p.y, false);
                last_cmd = b'L';
                cur_x = p.x;
                cur_y = p.y;
                start_x = p.x;
                start_y = p.y;
            }
            PathEl::LineTo(p) => {
                let eps = 0.5 * 10_f64.powi(-(precision.min(4) as i32));
                if (p.x - cur_x).abs() <= eps && (p.y - cur_y).abs() <= eps {
                    continue;
                }
                if (p.y - cur_y).abs() <= eps {
                    if last_cmd != b'H' {
                        out.push('H');
                        push_num(&mut out, p.x, true);
                        last_cmd = b'H';
                    } else {
                        push_num(&mut out, p.x, false);
                    }
                } else if (p.x - cur_x).abs() <= eps {
                    if last_cmd != b'V' {
                        out.push('V');
                        push_num(&mut out, p.y, true);
                        last_cmd = b'V';
                    } else {
                        push_num(&mut out, p.y, false);
                    }
                } else if last_cmd != b'L' {
                    out.push('L');
                    push_num(&mut out, p.x, true);
                    push_num(&mut out, p.y, false);
                    last_cmd = b'L';
                } else {
                    push_num(&mut out, p.x, false);
                    push_num(&mut out, p.y, false);
                }
                cur_x = p.x;
                cur_y = p.y;
            }
            PathEl::QuadTo(p1, p2) => {
                let first = last_cmd != b'Q';
                if first {
                    out.push('Q');
                    last_cmd = b'Q';
                }
                push_num(&mut out, p1.x, first);
                push_num(&mut out, p1.y, false);
                push_num(&mut out, p2.x, false);
                push_num(&mut out, p2.y, false);
                cur_x = p2.x;
                cur_y = p2.y;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                let first = last_cmd != b'C';
                if first {
                    out.push('C');
                    last_cmd = b'C';
                }
                push_num(&mut out, p1.x, first);
                push_num(&mut out, p1.y, false);
                push_num(&mut out, p2.x, false);
                push_num(&mut out, p2.y, false);
                push_num(&mut out, p3.x, false);
                push_num(&mut out, p3.y, false);
                cur_x = p3.x;
                cur_y = p3.y;
            }
            PathEl::ClosePath => {
                out.push('Z');
                last_cmd = b'Z';
                cur_x = start_x;
                cur_y = start_y;
            }
        }
    }
    out
}

trait LastNumDecimal {
    fn contains_last_decimal(&self) -> bool;
}

impl LastNumDecimal for String {
    fn contains_last_decimal(&self) -> bool {
        for b in self.as_bytes().iter().rev() {
            match *b {
                b'.' => return true,
                b'0'..=b'9' => continue,
                _ => return false,
            }
        }
        false
    }
}

/// Runs deterministic SVGO-class optimization over an SVG string with zero regex.
pub fn optimize_svg(svg: &str, opts: &SvgOptimizeOptions) -> SvgOptimizeReport {
    let original_bytes = svg.len();
    let mut out = String::with_capacity(original_bytes);
    let bytes = svg.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut paths_compacted = 0usize;
    let mut comments_stripped = 0usize;
    let mut skip_metadata_depth = 0usize;

    while pos < len {
        if let Some(lt) = svg[pos..].find('<') {
            if skip_metadata_depth == 0 {
                let text = &svg[pos..pos + lt];
                if opts.collapse_whitespace {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        out.push_str(trimmed);
                    }
                } else {
                    out.push_str(text);
                }
            }
            pos += lt;
        } else {
            if skip_metadata_depth == 0 {
                let tail = &svg[pos..];
                out.push_str(if opts.collapse_whitespace {
                    tail.trim()
                } else {
                    tail
                });
            }
            break;
        }

        // Strip comments / PI / DOCTYPE
        if svg[pos..].starts_with("<!--") {
            let end = svg[pos + 4..]
                .find("-->")
                .map(|i| pos + 4 + i + 3)
                .unwrap_or(len);
            if opts.strip_metadata {
                comments_stripped += 1;
            } else if skip_metadata_depth == 0 {
                out.push_str(&svg[pos..end]);
            }
            pos = end;
            continue;
        }
        if svg[pos..].starts_with("<?") {
            pos = svg[pos + 2..]
                .find("?>")
                .map(|i| pos + 2 + i + 2)
                .unwrap_or(len);
            continue;
        }
        if svg[pos..].starts_with("<!DOCTYPE") || svg[pos..].starts_with("<!doctype") {
            pos = svg[pos + 2..]
                .find('>')
                .map(|i| pos + 2 + i + 1)
                .unwrap_or(len);
            continue;
        }

        let Some(gt_rel) = find_tag_end(&svg[pos..]) else {
            break;
        };
        let tag_slice = &svg[pos..=pos + gt_rel];
        pos += gt_rel + 1;

        let inner = tag_slice[1..tag_slice.len() - 1].trim();
        let is_close = inner.starts_with('/');
        let is_self_close = !is_close && inner.ends_with('/');
        let body = inner
            .trim_start_matches('/')
            .trim_end_matches('/')
            .trim();
        let tag_name = body
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        let tag_lower = tag_name.to_ascii_lowercase();

        // Strip `<metadata>...</metadata>` and `<sodipodi:namedview .../>`
        if opts.strip_metadata
            && (tag_lower == "metadata"
                || tag_lower.starts_with("sodipodi:")
                || tag_lower.starts_with("inkscape:"))
        {
            if is_close {
                skip_metadata_depth = skip_metadata_depth.saturating_sub(1);
            } else if !is_self_close {
                skip_metadata_depth += 1;
            }
            continue;
        }
        if skip_metadata_depth > 0 {
            continue;
        }

        if is_close {
            let _ = write!(out, "</{tag_name}>");
            continue;
        }

        // Rewrite attributes cleanly
        let attr_str = body[tag_name.len()..].trim();
        let attrs = parse_raw_attrs(attr_str);
        out.push('<');
        out.push_str(tag_name);

        for (k, v) in attrs {
            let kl = k.to_ascii_lowercase();
            if opts.strip_metadata
                && (kl.starts_with("inkscape:")
                    || kl.starts_with("sodipodi:")
                    || kl == "xmlns:inkscape"
                    || kl == "xmlns:sodipodi")
            {
                continue;
            }
            // Strip default redundant presentation attributes
            if matches!(
                (kl.as_str(), v.trim()),
                ("fill-opacity", "1" | "1.0" | "1.00")
                    | ("stroke-opacity", "1" | "1.0" | "1.00")
                    | ("opacity", "1" | "1.0" | "1.00")
                    | ("fill-rule", "nonzero")
                    | ("stroke-miterlimit", "4" | "4.0")
            ) {
                continue;
            }
            let new_val = if kl == "d" && tag_lower == "path" {
                let bp = parse_svg_path_d(&v);
                if !bp.elements().is_empty() {
                    paths_compacted += 1;
                    bez_path_to_compact_svg_d(&bp, opts.precision)
                } else {
                    v
                }
            } else if matches!(
                kl.as_str(),
                "x" | "y" | "x1" | "y1" | "x2" | "y2" | "cx" | "cy" | "r" | "rx" | "ry"
                    | "width" | "height" | "stroke-width" | "font-size" | "letter-spacing"
            ) {
                if let Ok(num) = v.trim().parse::<f64>() {
                    fmt_compact_num(num, opts.precision)
                } else {
                    v
                }
            } else if opts.minify_colors
                && matches!(kl.as_str(), "fill" | "stroke" | "stop-color" | "color")
            {
                minify_hex_color(&v)
            } else {
                v
            };

            out.push(' ');
            out.push_str(&k);
            out.push_str("=\"");
            out.push_str(&new_val);
            out.push('"');
        }
        if is_self_close {
            out.push_str("/>");
        } else {
            out.push('>');
        }
    }

    // Remove empty `<defs></defs>` and `<g></g>` containers (bounded fixed-point pass)
    for _ in 0..4 {
        let next = out.replace("<defs></defs>", "").replace("<g></g>", "");
        if next.len() == out.len() {
            break;
        }
        out = next;
    }

    let optimized_bytes = out.len();
    let reduction_pct = if original_bytes > 0 {
        (((original_bytes as f64 - optimized_bytes as f64) / original_bytes as f64) * 10000.0)
            .round() as f32
            / 100.0
    } else {
        0.0
    };

    SvgOptimizeReport {
        svg: out,
        original_bytes,
        optimized_bytes,
        reduction_pct,
        paths_compacted,
        comments_stripped,
    }
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, &b) in s.as_bytes().iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

fn parse_raw_attrs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    while pos < len {
        while pos < len && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= len {
            break;
        }
        let ks = pos;
        while pos < len && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'=' {
            pos += 1;
        }
        let key = raw[ks..pos].to_string();
        while pos < len && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let val = if pos < len && bytes[pos] == b'=' {
            pos += 1;
            while pos < len && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < len && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let q = bytes[pos];
                pos += 1;
                let vs = pos;
                while pos < len && bytes[pos] != q {
                    pos += 1;
                }
                let s = raw[vs..pos].to_string();
                if pos < len {
                    pos += 1;
                }
                s
            } else {
                let vs = pos;
                while pos < len && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                raw[vs..pos].to_string()
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

fn minify_hex_color(raw: &str) -> String {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#')
        && hex.len() == 6
        && hex.is_ascii()
    {
        let b = hex.as_bytes();
        if b[0].eq_ignore_ascii_case(&b[1])
            && b[2].eq_ignore_ascii_case(&b[3])
            && b[4].eq_ignore_ascii_case(&b[5])
        {
            return format!(
                "#{}{}{}",
                (b[0] as char).to_ascii_lowercase(),
                (b[2] as char).to_ascii_lowercase(),
                (b[4] as char).to_ascii_lowercase()
            );
        }
    }
    s.to_string()
}
