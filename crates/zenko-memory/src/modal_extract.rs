//! `HKUDS/RAG-Anything`-Inspired Context-Aware Multimodal Document Extraction
//! (100% pure Rust, zero external crates, zero regex, zero production `.unwrap()`).
//!
//! Decomposes rich Markdown / converted PDF / DOCX / XLSX documents into structured non-prose
//! artifacts bound to their active section heading and `±1` surrounding narrative paragraphs:
//! 1. **Tables (`ParsedTable`):** Pipe tables with per-column numeric summary stats
//!    (`min`, `max`, `mean`, `sum`) and RFC-4180 CSV export (`to_csv`).
//! 2. **Equations (`ParsedEquation`):** Display (`$$...$$`, `\[...\]`, `\begin{equation}`) and
//!    significant inline (`$...$`, skipping currency like `$19.99`) formulas with distinct math symbols.
//! 3. **Diagrams & Figures (`ParsedDiagram`):** Fenced `mermaid`/`dot`/`graphviz`/`plantuml`/`d2`
//!    blocks with extracted node labels + edge count, and Markdown image figures `![caption](uri)`.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use zenko_core::{MODAL_MAX_DIAGRAMS, MODAL_MAX_EQUATIONS, MODAL_MAX_TABLES};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentModality {
    Text,
    Table,
    Equation,
    Diagram,
    Figure,
}

impl ContentModality {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Table => "table",
            Self::Equation => "equation",
            Self::Diagram => "diagram",
            Self::Figure => "figure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnNumericStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub sum: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParsedTable {
    pub section_heading: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub numeric_stats: BTreeMap<String, ColumnNumericStats>,
    pub surrounding_context: String,
    pub line_start: usize,
}

impl ParsedTable {
    /// Exports this table in RFC-4180 CSV format (properly quoting commas, quotes, and newlines).
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        push_csv_row(&mut out, &self.headers);
        for row in &self.rows {
            push_csv_row(&mut out, row);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedEquation {
    pub section_heading: String,
    pub raw_latex: String,
    pub symbols: Vec<String>,
    pub is_display: bool,
    pub surrounding_context: String,
    pub line_start: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedDiagram {
    pub section_heading: String,
    pub modality: ContentModality,
    pub format: String,
    pub caption: String,
    pub extracted_labels: Vec<String>,
    pub edges_detected: usize,
    pub raw_source: String,
    pub surrounding_context: String,
    pub line_start: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocumentModalSummary {
    pub tables: Vec<ParsedTable>,
    pub equations: Vec<ParsedEquation>,
    pub diagrams: Vec<ParsedDiagram>,
}

impl DocumentModalSummary {
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.equations.is_empty() && self.diagrams.is_empty()
    }

    pub fn render_compact_summary(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Structured Modalities: {} table(s), {} equation(s), {} diagram/figure(s)",
            self.tables.len(),
            self.equations.len(),
            self.diagrams.len()
        );
        for (idx, tbl) in self.tables.iter().take(6).enumerate() {
            let mut num_notes = Vec::new();
            for (col, st) in tbl.numeric_stats.iter().take(4) {
                num_notes.push(format!(
                    "{col}[min={:.2}, max={:.2}, mean={:.2}, sum={:.2}]",
                    st.min, st.max, st.mean, st.sum
                ));
            }
            let stats_tail = match num_notes.is_empty() {
                true => String::new(),
                false => format!(" | stats: {}", num_notes.join("; ")),
            };
            let _ = writeln!(
                out,
                "  - Table #{} (L{}, {}x{}): [{}]{stats_tail}",
                idx + 1,
                tbl.line_start,
                tbl.rows.len(),
                tbl.headers.len(),
                tbl.headers.join(", ")
            );
        }
        for (idx, eq) in self.equations.iter().take(6).enumerate() {
            let kind = match eq.is_display {
                true => "display",
                false => "inline",
            };
            let preview = truncate_chars(&eq.raw_latex, 72);
            let _ = writeln!(
                out,
                "  - Equation #{} (L{}, {kind}): `{preview}` [symbols: {}]",
                idx + 1,
                eq.line_start,
                eq.symbols.join(", ")
            );
        }
        for (idx, dg) in self.diagrams.iter().take(6).enumerate() {
            let _ = writeln!(
                out,
                "  - {} #{} (L{}, {}, {} edges): {} [labels: {}]",
                dg.modality.as_str(),
                idx + 1,
                dg.line_start,
                dg.format,
                dg.edges_detected,
                dg.caption,
                dg.extracted_labels
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        out
    }
}

// ─── Shared Deterministic Scanners ───────────────────────────────────────────

fn push_csv_row(out: &mut String, cells: &[String]) {
    for (idx, cell) in cells.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let needs_quote = cell.contains([',', '"', '\n', '\r']);
        match needs_quote {
            false => out.push_str(cell),
            true => {
                out.push('"');
                for ch in cell.chars() {
                    if ch == '"' {
                        out.push('"');
                    }
                    out.push(ch);
                }
                out.push('"');
            }
        }
    }
    out.push('\n');
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn extract_surrounding_context(lines: &[&str], start_idx: usize, end_excl: usize) -> String {
    let mut before_lines = Vec::new();
    let mut i = start_idx;
    while i > 0 {
        i -= 1;
        let t = lines[i].trim();
        if t.is_empty() {
            if !before_lines.is_empty() {
                break;
            }
            continue;
        }
        if t.starts_with('#') || t.starts_with("```") || looks_like_table_row(t) {
            break;
        }
        before_lines.push(t);
        if before_lines.len() >= 3 {
            break;
        }
    }
    before_lines.reverse();

    let mut after_lines = Vec::new();
    let mut j = end_excl;
    while j < lines.len() {
        let t = lines[j].trim();
        if t.is_empty() {
            if !after_lines.is_empty() {
                break;
            }
            j += 1;
            continue;
        }
        if t.starts_with('#') || t.starts_with("```") || looks_like_table_row(t) {
            break;
        }
        after_lines.push(t);
        if after_lines.len() >= 3 {
            break;
        }
        j += 1;
    }

    let mut parts = Vec::new();
    if !before_lines.is_empty() {
        parts.push(before_lines.join(" "));
    }
    if !after_lines.is_empty() {
        parts.push(after_lines.join(" "));
    }
    truncate_chars(&parts.join(" | "), 320)
}

fn looks_like_table_row(line: &str) -> bool {
    line.chars().filter(|&c| c == '|').count() >= 2 && !line.starts_with('#')
}

fn is_table_separator(line: &str) -> bool {
    line.contains('-')
        && line.contains('|')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_matches('|');
    trimmed
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn parse_numeric_cell(cell: &str) -> Option<f64> {
    let mut cleaned = String::with_capacity(cell.len());
    for ch in cell.trim().chars() {
        if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+') {
            cleaned.push(ch);
        } else if matches!(ch, ',' | '$' | '€' | '£' | '%' | ' ' | '_') {
            continue;
        } else {
            return None;
        }
    }
    match cleaned.is_empty() || matches!(cleaned.as_str(), "-" | "+" | ".") {
        true => None,
        false => cleaned.parse::<f64>().ok().filter(|v| v.is_finite()),
    }
}

fn compute_table_numeric_stats(
    headers: &[String],
    rows: &[Vec<String>],
) -> BTreeMap<String, ColumnNumericStats> {
    let mut stats = BTreeMap::new();
    for (col_idx, header) in headers.iter().enumerate() {
        let mut vals = Vec::new();
        for row in rows {
            if let Some(cell) = row.get(col_idx)
                && let Some(num) = parse_numeric_cell(cell)
            {
                vals.push(num);
            }
        }
        if vals.is_empty() {
            continue;
        }
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0f64;
        for &v in &vals {
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
            sum += v;
        }
        let key = match header.is_empty() {
            true => format!("col_{col_idx}"),
            false => header.clone(),
        };
        stats.insert(
            key,
            ColumnNumericStats {
                count: vals.len(),
                min,
                max,
                mean: sum / vals.len() as f64,
                sum,
            },
        );
    }
    stats
}

const LATEX_LAYOUT_MACROS: &[&str] = &[
    "frac", "left", "right", "begin", "end", "text", "mathrm", "mathbf", "mathbb", "mathcal",
    "cdot", "times", "quad", "qquad", "displaystyle", "limits", "over", "sqrt", "hline",
];

fn extract_latex_symbols(expr: &str) -> Vec<String> {
    let mut symbols: BTreeSet<String> = BTreeSet::new();
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > start {
                let macro_name = &expr[start..j];
                if !LATEX_LAYOUT_MACROS.contains(&macro_name) {
                    symbols.insert(format!("\\{macro_name}"));
                }
            }
            i = j.max(i + 1);
            continue;
        }
        if bytes[i].is_ascii_alphabetic() {
            let start = i;
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let ident = &expr[start..j];
            if ident.len() <= 16 {
                symbols.insert(ident.to_string());
            }
            i = j;
            continue;
        }
        i += 1;
    }
    symbols.into_iter().take(24).collect()
}

fn extract_inline_latex(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            // Skip escaped `\$` or display `$$`
            if (i > 0 && bytes[i - 1] == b'\\') || bytes.get(i + 1) == Some(&b'$') {
                i += 2;
                continue;
            }
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'$' && bytes[j - 1] != b'\\' {
                    break;
                }
                j += 1;
            }
            if j < bytes.len() && j > start {
                let inner = line[start..j].trim();
                if !inner.is_empty() {
                    out.push(inner.to_string());
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn is_significant_math_expr(expr: &str) -> bool {
    let trimmed = expr.trim();
    if trimmed.len() < 3 {
        return false;
    }
    // Reject plain currency like `$19.99` or `$1,200`
    let has_math_op = trimmed.contains(['=', '^', '_', '\\', '+', '*', '/', '<', '>']);
    let has_alpha = trimmed.bytes().any(|b| b.is_ascii_alphabetic());
    has_math_op && has_alpha
}

const DIAGRAM_EDGE_TOKENS: &[&str] = &["-->", "---", "-.->", "==>", "->", "<->", "--", ":>"];

fn extract_diagram_labels_and_edges(src: &str) -> (Vec<String>, usize) {
    let mut labels: BTreeSet<String> = BTreeSet::new();
    let mut edges = 0usize;
    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("%%")
            || line.starts_with("//")
            || line.starts_with('#')
            || matches!(
                line.split_whitespace().next().unwrap_or(""),
                "graph" | "flowchart" | "sequenceDiagram" | "classDiagram" | "erDiagram"
                    | "stateDiagram" | "stateDiagram-v2" | "digraph" | "subgraph" | "end"
                    | "style" | "classDef" | "@startuml" | "@enduml"
            )
        {
            continue;
        }
        if DIAGRAM_EDGE_TOKENS.iter().any(|tok| line.contains(tok)) {
            edges += 1;
        }
        // Extract quoted or bracketed labels `[Label]` / `"Label"` / `(Label)`
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let close = match bytes[i] {
                b'[' => Some(b']'),
                b'"' => Some(b'"'),
                b'(' => Some(b')'),
                _ => None,
            };
            if let Some(c_byte) = close {
                let start = i + 1;
                if let Some(rel_end) = bytes[start..].iter().position(|&b| b == c_byte) {
                    let lbl = line[start..start + rel_end]
                        .trim()
                        .trim_matches('"')
                        .trim();
                    if lbl.len() >= 2 && lbl.len() <= 64 {
                        labels.insert(lbl.to_string());
                    }
                    i = start + rel_end + 1;
                    continue;
                }
            }
            i += 1;
        }
        // Also collect leading node identifiers on edge lines
        if let Some(first_word) = line
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .find(|w| w.len() >= 2)
        {
            labels.insert(first_word.to_string());
        }
    }
    (labels.into_iter().take(24).collect(), edges)
}

fn parse_markdown_image(line: &str) -> Option<(String, String)> {
    let bang = line.find("![")?;
    let rest = &line[bang + 2..];
    let close_br = rest.find("](")?;
    let caption = rest[..close_br].trim().to_string();
    let after = &rest[close_br + 2..];
    let close_paren = after.find(')')?;
    let uri = after[..close_paren].trim().to_string();
    match uri.is_empty() {
        true => None,
        false => Some((caption, uri)),
    }
}

// ─── Public Modality Extractors ──────────────────────────────────────────────

pub fn extract_markdown_tables(markdown: &str) -> Vec<ParsedTable> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut tables = Vec::new();
    let mut heading = String::new();
    let mut in_fence = false;
    let mut i = 0usize;

    while i < lines.len() && tables.len() < MODAL_MAX_TABLES {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            i += 1;
            continue;
        }
        if !in_fence && trimmed.starts_with('#') {
            heading = trimmed.trim_start_matches('#').trim().to_string();
            i += 1;
            continue;
        }
        if !in_fence
            && i + 1 < lines.len()
            && looks_like_table_row(trimmed)
            && is_table_separator(lines[i + 1].trim())
        {
            let start_idx = i;
            let headers = split_table_cells(trimmed);
            let mut rows = Vec::new();
            i += 2;
            while i < lines.len() && looks_like_table_row(lines[i].trim()) {
                let mut cells = split_table_cells(lines[i].trim());
                cells.resize(headers.len(), String::new());
                rows.push(cells);
                i += 1;
            }
            if !headers.is_empty() && !rows.is_empty() {
                let numeric_stats = compute_table_numeric_stats(&headers, &rows);
                let surrounding_context = extract_surrounding_context(&lines, start_idx, i);
                tables.push(ParsedTable {
                    section_heading: heading.clone(),
                    headers,
                    rows,
                    numeric_stats,
                    surrounding_context,
                    line_start: start_idx + 1,
                });
            }
            continue;
        }
        i += 1;
    }
    tables
}

pub fn extract_markdown_equations(markdown: &str) -> Vec<ParsedEquation> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut in_fence = false;
    let mut i = 0usize;

    while i < lines.len() && out.len() < MODAL_MAX_EQUATIONS {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            i += 1;
            continue;
        }
        if !in_fence && trimmed.starts_with('#') {
            heading = trimmed.trim_start_matches('#').trim().to_string();
            i += 1;
            continue;
        }
        if in_fence {
            i += 1;
            continue;
        }

        if let Some(after_open) = trimmed.strip_prefix("$$") {
            let start_idx = i;
            let raw = match after_open.strip_suffix("$$") {
                Some(inner) if !after_open.is_empty() => {
                    i += 1;
                    inner.trim().to_string()
                }
                _ => {
                    let mut acc = Vec::new();
                    if !after_open.trim().is_empty() {
                        acc.push(after_open.trim().to_string());
                    }
                    i += 1;
                    while i < lines.len() {
                        let lt = lines[i].trim();
                        if let Some(before_close) = lt.strip_suffix("$$") {
                            if !before_close.trim().is_empty() {
                                acc.push(before_close.trim().to_string());
                            }
                            i += 1;
                            break;
                        }
                        acc.push(lt.to_string());
                        i += 1;
                    }
                    acc.join(" ")
                }
            };
            if !raw.is_empty() {
                let symbols = extract_latex_symbols(&raw);
                let surrounding_context = extract_surrounding_context(&lines, start_idx, i);
                out.push(ParsedEquation {
                    section_heading: heading.clone(),
                    raw_latex: raw,
                    symbols,
                    is_display: true,
                    surrounding_context,
                    line_start: start_idx + 1,
                });
            }
            continue;
        }

        if trimmed.starts_with("\\begin{equation") || trimmed.starts_with("\\[") {
            let start_idx = i;
            let is_bracket = trimmed.starts_with("\\[");
            let mut acc = Vec::new();
            if is_bracket {
                let first = trimmed.trim_start_matches("\\[").trim_end_matches("\\]").trim();
                if !first.is_empty() {
                    acc.push(first.to_string());
                }
            }
            if is_bracket && trimmed.ends_with("\\]") && trimmed.len() > 4 {
                i += 1;
            } else {
                i += 1;
                while i < lines.len() {
                    let lt = lines[i].trim();
                    let is_end = match is_bracket {
                        true => lt.ends_with("\\]"),
                        false => lt.contains("\\end{equation"),
                    };
                    if is_end {
                        if is_bracket {
                            let pre = lt.trim_end_matches("\\]").trim();
                            if !pre.is_empty() {
                                acc.push(pre.to_string());
                            }
                        }
                        i += 1;
                        break;
                    }
                    acc.push(lt.to_string());
                    i += 1;
                }
            }
            let raw = acc.join(" ").trim().to_string();
            if !raw.is_empty() {
                let symbols = extract_latex_symbols(&raw);
                let surrounding_context = extract_surrounding_context(&lines, start_idx, i);
                out.push(ParsedEquation {
                    section_heading: heading.clone(),
                    raw_latex: raw,
                    symbols,
                    is_display: true,
                    surrounding_context,
                    line_start: start_idx + 1,
                });
            }
            continue;
        }

        for expr in extract_inline_latex(trimmed) {
            if out.len() >= MODAL_MAX_EQUATIONS {
                break;
            }
            if is_significant_math_expr(&expr) {
                let symbols = extract_latex_symbols(&expr);
                let surrounding_context = extract_surrounding_context(&lines, i, i + 1);
                out.push(ParsedEquation {
                    section_heading: heading.clone(),
                    raw_latex: expr,
                    symbols,
                    is_display: false,
                    surrounding_context,
                    line_start: i + 1,
                });
            }
        }
        i += 1;
    }
    out
}

pub fn extract_markdown_diagrams(markdown: &str) -> Vec<ParsedDiagram> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut i = 0usize;

    while i < lines.len() && out.len() < MODAL_MAX_DIAGRAMS {
        let trimmed = lines[i].trim();
        if trimmed.starts_with('#') {
            heading = trimmed.trim_start_matches('#').trim().to_string();
            i += 1;
            continue;
        }
        if let Some(lang_raw) = trimmed.strip_prefix("```") {
            let lang = lang_raw
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let start_idx = i;
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                body.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            if matches!(
                lang.as_str(),
                "mermaid" | "dot" | "graphviz" | "plantuml" | "d2"
            ) {
                let raw_source = body.join("\n");
                let (extracted_labels, edges_detected) =
                    extract_diagram_labels_and_edges(&raw_source);
                let caption = match heading.is_empty() {
                    true => format!("{lang} diagram"),
                    false => format!("{heading} ({lang} diagram)"),
                };
                let surrounding_context = extract_surrounding_context(&lines, start_idx, i);
                out.push(ParsedDiagram {
                    section_heading: heading.clone(),
                    modality: ContentModality::Diagram,
                    format: lang,
                    caption,
                    extracted_labels,
                    edges_detected,
                    raw_source,
                    surrounding_context,
                    line_start: start_idx + 1,
                });
            }
            continue;
        }

        if let Some((caption, uri)) = parse_markdown_image(trimmed) {
            let surrounding_context = extract_surrounding_context(&lines, i, i + 1);
            let extracted_labels: Vec<String> = caption
                .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                .filter(|w| w.len() >= 3)
                .map(ToString::to_string)
                .collect();
            out.push(ParsedDiagram {
                section_heading: heading.clone(),
                modality: ContentModality::Figure,
                format: "image".to_string(),
                caption,
                extracted_labels,
                edges_detected: 0,
                raw_source: uri,
                surrounding_context,
                line_start: i + 1,
            });
        }
        i += 1;
    }
    out
}

pub fn extract_all_modalities(markdown: &str) -> DocumentModalSummary {
    DocumentModalSummary {
        tables: extract_markdown_tables(markdown),
        equations: extract_markdown_equations(markdown),
        diagrams: extract_markdown_diagrams(markdown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_extract_parses_tables_stats_csv_equations_diagrams_and_context() {
        let md = r#"
# Revenue Analysis

Quarterly performance improved strongly across regions.

| Region | Revenue | Growth |
| --- | ---: | ---: |
| North, East | $1,200 | 12% |
| South | $800 | 8% |

Notice North led overall revenue while budget stayed $500 per unit.

## Loss Formula

We minimize cross-entropy loss with regularization:

$$
L(\theta) = \sum_{i=1}^{N} y_i \log(\hat{y}_i) + \lambda \|\theta\|^2
$$

For inline weight decay we set $\alpha = 0.01$ and ignore price $19.99.

## Pipeline Architecture

```mermaid
flowchart LR
  Ingest[Ingest Engine] --> Planner[Join Planner]
  Planner --> Executor[SQL Runner]
```

![Latency Chart](charts/latency.png)
"#;

        let summary = extract_all_modalities(md);
        assert_eq!(summary.tables.len(), 1);
        let tbl = &summary.tables[0];
        assert_eq!(tbl.headers, vec!["Region", "Revenue", "Growth"]);
        let rev = tbl.numeric_stats.get("Revenue").expect("revenue stats");
        assert_eq!(rev.count, 2);
        assert!((rev.sum - 2000.0).abs() < 1e-6);
        assert!((rev.mean - 1000.0).abs() < 1e-6);
        assert!(tbl.surrounding_context.contains("Quarterly performance"));
        let csv = tbl.to_csv();
        assert!(csv.contains("\"North, East\",$1,200") || csv.contains("\"North, East\",\"$1,200\""));

        // Display + inline math, excluding `$19.99` currency!
        assert_eq!(summary.equations.len(), 2);
        assert!(summary.equations[0].is_display);
        assert!(summary.equations[0].symbols.iter().any(|s| s == "\\theta"));
        assert!(!summary.equations[1].is_display);
        assert!(summary.equations[1].symbols.iter().any(|s| s == "\\alpha"));

        // Mermaid diagram + image figure
        assert_eq!(summary.diagrams.len(), 2);
        assert_eq!(summary.diagrams[0].modality, ContentModality::Diagram);
        assert_eq!(summary.diagrams[0].edges_detected, 2);
        assert!(summary.diagrams[0].extracted_labels.iter().any(|l| l == "Join Planner"));
        assert_eq!(summary.diagrams[1].modality, ContentModality::Figure);
        assert_eq!(summary.diagrams[1].caption, "Latency Chart");

        let rendered = summary.render_compact_summary();
        assert!(rendered.contains("1 table(s), 2 equation(s), 2 diagram/figure(s)"));
    }
}
