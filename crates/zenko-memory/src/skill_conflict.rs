//! Zero-regex structural code-vs-docs conflict detector (inspired by Skill_Seekers `conflict_detector`).
//!
//! Compares documented API calls/symbols inside a skill (`SKILL.md` + `references/*.md`) against
//! extracted code definitions in a target workspace/repo using deterministic byte/token scanning:
//! - `GhostApi` (High): documented project-specific API call or qualified symbol absent from code
//! - `SignatureDrift` (High): documented call parameter arity diverges from all code definitions
//! - `MissingInDocs` (Low): public workspace symbol matching the skill's domain prefix missing from docs
//!
//! Severities are resolved declaratively via `zenko_core::default_conflict_severity`.

use crate::snapshot::SkillDoc;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use zenko_core::{
    SKILL_COMPILE_MAX_CODE_FILES, SkillConflictItem, SkillConflictKind, SkillConflictReport,
    SkillConflictSeverity, default_conflict_severity,
};

#[derive(Debug, Clone)]
pub struct CodeSymbolDef {
    pub name: String,
    pub file: String,
    pub line: usize,
    pub min_params: usize,
    pub max_params: usize,
    pub is_public: bool,
}

#[derive(Debug, Clone)]
struct DocSymbolRef {
    symbol: String,
    call_arity: Option<usize>,
    location: String,
    explicit_call_or_qualified: bool,
}

const CODE_EXTENSIONS: &[&str] = &["rs", "ts", "tsx", "js", "jsx", "py", "go"];
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".next",
    "__pycache__",
    ".venv",
    "vendor",
];

/// Generic identifiers/commands/keywords never treated as ghost workspace APIs.
const GENERIC_SYMBOLS: &[&str] = &[
    "main", "new", "default", "clone", "from", "into", "get", "set", "run", "exec", "test",
    "build", "check", "init", "open", "close", "read", "write", "push", "pop", "len", "map",
    "filter", "collect", "unwrap", "expect", "ok", "err", "some", "none", "true", "false",
    "print", "println", "format", "vec", "json", "parse", "to_string", "as_str", "iter",
    "async", "await", "return", "match", "struct", "enum", "impl", "trait", "fn", "pub",
    "function", "const", "let", "var", "class", "def", "import", "export", "if", "else",
    "for", "while", "cargo", "npm", "bun", "git", "curl", "python", "node", "bash", "sh",
    "read_file", "write_file", "hash_edit", "apply_patch", "code_search", "shell_exec",
    "skill_view", "skill_manage", "skill_compile", "skill_eval", "tool_search", "invoke_tool",
    "batch_tools", "zsearch", "zcrawl", "zbrowser", "research_vault", "web_fetch",
];

/// Walks `root` (bounded by `max_files`) and extracts function/method/struct/class symbols
/// deterministically without regex.
pub fn extract_workspace_code_symbols(
    root: &Path,
    max_files: usize,
) -> BTreeMap<String, Vec<CodeSymbolDef>> {
    let mut symbols: BTreeMap<String, Vec<CodeSymbolDef>> = BTreeMap::new();
    let cap = max_files.clamp(1, SKILL_COMPILE_MAX_CODE_FILES.saturating_mul(4));
    let mut files = Vec::new();
    collect_source_files(root, root, cap, &mut files);

    for (rel, abs) in files {
        let Ok(raw) = std::fs::read_to_string(&abs) else {
            continue;
        };
        if raw.len() > 512 * 1024 {
            continue;
        }
        let ext = abs
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        for def in scan_source_file_symbols(&rel, &ext, &raw) {
            symbols.entry(def.name.clone()).or_default().push(def);
        }
    }
    symbols
}

fn collect_source_files(
    root: &Path,
    dir: &Path,
    cap: usize,
    out: &mut Vec<(String, std::path::PathBuf)>,
) {
    if out.len() >= cap {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.filter_map(std::result::Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= cap {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_source_files(root, &path, cap, out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && CODE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
        {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or(name);
            out.push((rel, path));
        }
    }
}

fn scan_source_file_symbols(rel: &str, ext: &str, raw: &str) -> Vec<CodeSymbolDef> {
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with('#')
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            continue;
        }
        let line_no = idx + 1;
        match ext {
            "rs" => {
                let is_public = trimmed.starts_with("pub ");
                if let Some((name, params)) = parse_fn_signature(trimmed, "fn ") {
                    let (min_p, max_p) = count_param_bounds(params, true);
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: min_p,
                        max_params: max_p,
                        is_public,
                    });
                } else if let Some(name) = parse_type_name(trimmed, &["struct ", "enum ", "trait "])
                {
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: 0,
                        max_params: 0,
                        is_public,
                    });
                }
            }
            "ts" | "tsx" | "js" | "jsx" => {
                let is_public = trimmed.starts_with("export ");
                if let Some((name, params)) = parse_fn_signature(trimmed, "function ") {
                    let (min_p, max_p) = count_param_bounds(params, false);
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: min_p,
                        max_params: max_p,
                        is_public,
                    });
                } else if let Some(name) =
                    parse_type_name(trimmed, &["class ", "interface ", "type "])
                {
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: 0,
                        max_params: 0,
                        is_public,
                    });
                }
            }
            "py" => {
                if let Some((name, params)) = parse_fn_signature(trimmed, "def ") {
                    let is_public = !name.starts_with('_');
                    let (min_p, max_p) = count_param_bounds(params, true);
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: min_p,
                        max_params: max_p,
                        is_public,
                    });
                } else if let Some(name) = parse_type_name(trimmed, &["class "]) {
                    let is_public = !name.starts_with('_');
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: 0,
                        max_params: 0,
                        is_public,
                    });
                }
            }
            "go" => {
                if let Some((name, params)) = parse_fn_signature(trimmed, "func ") {
                    let is_public = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
                    let (min_p, max_p) = count_param_bounds(params, false);
                    out.push(CodeSymbolDef {
                        name,
                        file: rel.to_string(),
                        line: line_no,
                        min_params: min_p,
                        max_params: max_p,
                        is_public,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_fn_signature<'a>(line: &'a str, kw: &str) -> Option<(String, &'a str)> {
    let pos = line.find(kw)?;
    if pos > 0 {
        let prev = line.as_bytes()[pos - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return None;
        }
    }
    let mut after = line[pos + kw.len()..].trim_start();
    // Handle Go method receiver `func (r *Recv) Name(...)`
    if kw == "func " && after.starts_with('(') {
        let close = after.find(')')?;
        after = after[close + 1..].trim_start();
    }
    let name_end = after
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(after.len());
    let name = &after[..name_end];
    if name.len() < 2 {
        return None;
    }
    let rest = &after[name_end..];
    let paren_open = rest.find('(')?;
    let inside = &rest[paren_open + 1..];
    let mut depth = 1usize;
    let mut close_idx = inside.len();
    for (idx, ch) in inside.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_idx = idx;
                    break;
                }
            }
            _ => {}
        }
    }
    Some((name.to_string(), &inside[..close_idx]))
}

fn parse_type_name(line: &str, keywords: &[&str]) -> Option<String> {
    for kw in keywords {
        let Some(pos) = line.find(kw) else {
            continue;
        };
        if pos > 0 {
            let prev = line.as_bytes()[pos - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                continue;
            }
        }
        let after = line[pos + kw.len()..].trim_start();
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let name = &after[..end];
        if name.len() >= 3 {
            return Some(name.to_string());
        }
    }
    None
}

fn count_param_bounds(params: &str, strip_self: bool) -> (usize, usize) {
    let trimmed = params.trim();
    if trimmed.is_empty() {
        return (0, 0);
    }
    let parts = split_top_level_commas(trimmed);
    let mut required = 0usize;
    let mut total = 0usize;
    for (idx, raw_p) in parts.iter().enumerate() {
        let p = raw_p.trim();
        if p.is_empty() {
            continue;
        }
        if strip_self
            && idx == 0
            && (p == "self"
                || p == "&self"
                || p == "&mut self"
                || p == "mut self"
                || p == "cls"
                || p.starts_with("self:"))
        {
            continue;
        }
        total += 1;
        let optional = p.contains('=') || p.contains("?:") || p.starts_with("...");
        if !optional {
            required += 1;
        }
    }
    (required, total)
}

fn split_top_level_commas(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth_paren = 0usize;
    let mut depth_angle = 0usize;
    let mut depth_bracket = 0usize;
    let mut depth_brace = 0usize;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            '{' => depth_brace += 1,
            '}' => depth_brace = depth_brace.saturating_sub(1),
            ',' if depth_paren == 0
                && depth_angle == 0
                && depth_bracket == 0
                && depth_brace == 0 =>
            {
                out.push(&raw[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= raw.len() {
        out.push(&raw[start..]);
    }
    out
}

/// Extracts inline-backtick API calls/qualified symbols from markdown text (zero regex).
fn extract_doc_api_refs(location_prefix: &str, markdown: &str) -> Vec<DocSymbolRef> {
    let mut refs = Vec::new();
    let mut in_fence = false;
    for (line_idx, line) in markdown.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find('`') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('`') else {
                break;
            };
            let span = after[..close].trim();
            rest = &after[close + 1..];
            if span.len() < 4 || span.len() > 140 || span.contains(' ') && !span.contains('(') {
                continue;
            }
            if let Some(parsed) = parse_doc_symbol_span(span, &format!("{location_prefix}:L{}", line_idx + 1)) {
                refs.push(parsed);
            }
        }
    }
    refs
}

fn parse_doc_symbol_span(span: &str, location: &str) -> Option<DocSymbolRef> {
    // Skip URLs, file paths, CLI flags, env vars
    if span.contains('/') || span.contains("://") || span.starts_with("--") || span.starts_with('$')
    {
        return None;
    }
    let (head, arity) = match span.find('(') {
        Some(open) => {
            let close = span.rfind(')')?;
            if close < open {
                return None;
            }
            let args_str = span[open + 1..close].trim();
            let count = match args_str.is_empty() {
                true => 0,
                false => split_top_level_commas(args_str)
                    .into_iter()
                    .filter(|s| !s.trim().is_empty() && s.trim() != "...")
                    .count(),
            };
            let has_ellipsis = args_str.contains("...");
            (span[..open].trim(), match has_ellipsis {
                true => None,
                false => Some(count),
            })
        }
        None => (span, None),
    };
    let explicit_call_or_qualified = span.contains('(') || head.contains("::");
    let sym = head
        .rsplit_once("::")
        .map(|(_, tail)| tail)
        .or_else(|| head.rsplit_once('.').map(|(_, tail)| tail))
        .unwrap_or(head)
        .trim();
    if sym.len() < 4
        || !sym
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || sym.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
    {
        return None;
    }
    if GENERIC_SYMBOLS
        .iter()
        .any(|g| g.eq_ignore_ascii_case(sym))
    {
        return None;
    }
    // Require snake_case or CamelCase signal so ordinary English words in backticks aren't flagged.
    let has_snake = sym.contains('_');
    let has_camel = sym.chars().any(|c| c.is_ascii_uppercase())
        && sym.chars().any(|c| c.is_ascii_lowercase());
    if !has_snake && !has_camel {
        return None;
    }
    Some(DocSymbolRef {
        symbol: sym.to_string(),
        call_arity: arity,
        location: location.to_string(),
        explicit_call_or_qualified,
    })
}

/// Audits `skill` (and optional `reference_docs`) against `workspace_symbols` to flag
/// `GhostApi`, `SignatureDrift`, and `MissingInDocs` conflicts deterministically.
pub fn detect_skill_code_conflicts(
    skill: &SkillDoc,
    reference_docs: &[(String, String)],
    workspace_symbols: &BTreeMap<String, Vec<CodeSymbolDef>>,
) -> SkillConflictReport {
    let mut doc_refs = extract_doc_api_refs("SKILL.md", &skill.content);
    for (rel, body) in reference_docs {
        doc_refs.extend(extract_doc_api_refs(rel, body));
    }

    let mut items = Vec::new();
    let mut seen_keys = BTreeSet::new();
    let mut documented_names = BTreeSet::new();
    let has_workspace = !workspace_symbols.is_empty();

    for r in &doc_refs {
        documented_names.insert(r.symbol.clone());
        if !has_workspace {
            continue;
        }
        match workspace_symbols.get(&r.symbol) {
            None => {
                // Only flag missing symbols when explicitly referenced as a function call or `::` path
                // AND the skill belongs to the workspace or shares at least one known symbol with it.
                let shares_any = doc_refs
                    .iter()
                    .any(|other| workspace_symbols.contains_key(&other.symbol));
                if r.explicit_call_or_qualified
                    && (shares_any || skill.source == zenko_core::SkillSource::Workspace)
                    && seen_keys.insert(format!("ghost:{}", r.symbol))
                {
                    let kind = SkillConflictKind::GhostApi;
                    items.push(SkillConflictItem {
                        kind,
                        severity: default_conflict_severity(kind),
                        symbol: r.symbol.clone(),
                        doc_location: r.location.clone(),
                        code_location: None,
                        detail: format!(
                            "Documented API `{}` was not found in scanned workspace symbols.",
                            r.symbol
                        ),
                    });
                }
            }
            Some(defs) => {
                if let Some(arity) = r.call_arity {
                    let any_matches = defs
                        .iter()
                        .any(|d| arity >= d.min_params && arity <= d.max_params);
                    if !any_matches && seen_keys.insert(format!("sig:{}", r.symbol)) {
                        let first = &defs[0];
                        let kind = SkillConflictKind::SignatureDrift;
                        items.push(SkillConflictItem {
                            kind,
                            severity: default_conflict_severity(kind),
                            symbol: r.symbol.clone(),
                            doc_location: r.location.clone(),
                            code_location: Some(format!("{}:{}", first.file, first.line)),
                            detail: format!(
                                "Docs invoke `{}` with {} arg(s), but code defines {}..={} param(s) at `{}:{}`.",
                                r.symbol, arity, first.min_params, first.max_params, first.file, first.line
                            ),
                        });
                    }
                }
            }
        }
    }

    // Surface up to 6 undocumented public symbols whose file path contains the skill slug stem.
    let slug_stem = skill.slug.replace('-', "_").to_ascii_lowercase();
    if slug_stem.len() >= 4 && has_workspace {
        let mut missing_added = 0usize;
        for (sym, defs) in workspace_symbols {
            if missing_added >= 6 || documented_names.contains(sym) {
                continue;
            }
            if let Some(pub_def) = defs
                .iter()
                .find(|d| d.is_public && d.file.to_ascii_lowercase().contains(&slug_stem))
                && seen_keys.insert(format!("missing:{sym}"))
            {
                let kind = SkillConflictKind::MissingInDocs;
                items.push(SkillConflictItem {
                    kind,
                    severity: default_conflict_severity(kind),
                    symbol: sym.clone(),
                    doc_location: "SKILL.md".into(),
                    code_location: Some(format!("{}:{}", pub_def.file, pub_def.line)),
                    detail: format!(
                        "Public symbol `{sym}` in `{}:{}` is not mentioned in skill `{}`.",
                        pub_def.file, pub_def.line, skill.slug
                    ),
                });
                missing_added += 1;
            }
        }
    }

    let high_count = items
        .iter()
        .filter(|i| i.severity == SkillConflictSeverity::High)
        .count();
    let medium_count = items
        .iter()
        .filter(|i| i.severity == SkillConflictSeverity::Medium)
        .count();
    let low_count = items
        .iter()
        .filter(|i| i.severity == SkillConflictSeverity::Low)
        .count();

    SkillConflictReport {
        slug: skill.slug.clone(),
        workspace_symbols_scanned: workspace_symbols.len(),
        doc_symbols_checked: doc_refs.len(),
        high_count,
        medium_count,
        low_count,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::{SkillAuthor, SkillSource, SkillStatus};

    #[test]
    fn detects_ghost_api_signature_drift_and_missing_docs_zero_regex() {
        let tmp = std::env::temp_dir().join(format!("zenko_conflict_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(tmp.join("src"));
        std::fs::write(
            tmp.join("src/billing_sync.rs"),
            "pub fn sync_invoice(id: &str, force: bool) -> bool { true }\npub fn purge_stale_invoices(days: u32) {}\n",
        )
        .expect("write rs");

        let syms = extract_workspace_code_symbols(&tmp, 32);
        assert!(syms.contains_key("sync_invoice"));
        assert!(syms.contains_key("purge_stale_invoices"));

        let skill = SkillDoc {
            slug: "billing-sync".into(),
            name: "Billing Sync".into(),
            description: "Sync billing invoices cleanly".into(),
            content: "1. Call `sync_invoice(id, force, extra_arg)` to update.\n2. Avoid calling removed `legacy_charge_card(id)`.\n".into(),
            enabled: true,
            status: SkillStatus::Active,
            author: SkillAuthor::User,
            source: SkillSource::Workspace,
            triggers: vec!["billing".into()],
            allowed_tools: vec![],
            paths: vec![],
            context_mode: zenko_core::SkillContextMode::Inline,
            token_estimate: 50,
            subfiles: vec![],
            source_dir: None,
            file_path: None,
        };
        let report = detect_skill_code_conflicts(&skill, &[], &syms);
        assert!(report
            .items
            .iter()
            .any(|i| i.kind == SkillConflictKind::SignatureDrift && i.symbol == "sync_invoice"));
        assert!(report
            .items
            .iter()
            .any(|i| i.kind == SkillConflictKind::GhostApi && i.symbol == "legacy_charge_card"));
        assert!(report
            .items
            .iter()
            .any(|i| i.kind == SkillConflictKind::MissingInDocs && i.symbol == "purge_stale_invoices"));
        assert_eq!(report.high_count, 2);

        let _ = std::fs::remove_dir_all(tmp);
    }
}
