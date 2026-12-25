//! Zero-LSP File-Incremental **Stack Graphs** Symbol Resolution Engine
//! (GitHub `stack-graphs`-inspired, 100% pure Rust, zero regex, zero C/LSP dependencies).
//!
//! Solves ambiguous flat symbol searches (e.g. `Store::new` vs `Cache::new`, aliased imports
//! `use crate::storage::Store as S; S::new()`, or Python/TS `import { X as Y }`) without
//! spinning up external language servers or re-indexing unchanged files:
//! 1. Per-file isolated symbol & scope extraction keyed by FNV-1a 64-bit content hash.
//! 2. Cached per-file `PartialPath` export entries (`["Store", "new"]`, `["storage", "Store", "new"]`).
//! 3. Precedence-ordered Push/Pop symbol-stack resolution (`local_scope` > `import_alias_stack`
//!    > `qualified_partial_path` > `global_export`) for `goto_def` and `find_refs`.

use crate::struct_code::{FlatToken, FlatTokenKind, lex_code_tokens, syntax_for_path};
use ignore::WalkBuilder;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use zenko_core::{
    DEFAULT_SEARCH_MAX_FILE_BYTES, DEFAULT_SEARCH_SKIP_DIRS, STACK_GRAPH_MAX_FILES,
    STACK_GRAPH_MAX_RESULTS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SgSymbolKind {
    Function,
    Method,
    Struct,
    Enum,
    Trait,
    Class,
    Interface,
    TypeAlias,
    Const,
    Module,
}

impl SgSymbolKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Function => "fn",
            Self::Method => "method",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Trait => "trait",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::TypeAlias => "type",
            Self::Const => "const",
            Self::Module => "mod",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SgDefinition {
    pub file: String,
    pub line: usize,
    pub symbol: String,
    pub qualified_name: String,
    pub owner_type: Option<String>,
    pub kind: SgSymbolKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SgReference {
    pub file: String,
    pub line: usize,
    pub symbol: String,
    pub qualifier_chain: Vec<String>,
    pub caller_scope: String,
    pub expr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SgImportAlias {
    pub local_name: String,
    pub target_path: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialPath {
    /// Stack of symbols popped top-first to land on `def` (e.g. `["Store", "new"]`).
    pub required_stack: Vec<String>,
    pub def: SgDefinition,
}

#[derive(Debug, Clone)]
pub struct FileStackGraph {
    pub file: String,
    pub content_hash: u64,
    pub module_segments: Vec<String>,
    pub definitions: Vec<SgDefinition>,
    pub references: Vec<SgReference>,
    pub imports: Vec<SgImportAlias>,
    pub export_partial_paths: Vec<PartialPath>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedDefinition {
    pub file: String,
    pub line: usize,
    pub symbol: String,
    pub qualified_name: String,
    pub kind: &'static str,
    pub resolution_path: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedReference {
    pub file: String,
    pub line: usize,
    pub caller_scope: String,
    pub ref_expr: String,
    pub target_qualified: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StackGraphStats {
    pub files_indexed: usize,
    pub files_rebuilt: usize,
    pub files_skipped_unchanged: usize,
    pub total_definitions: usize,
    pub total_references: usize,
    pub total_partial_paths: usize,
}

#[derive(Debug, Clone, Default)]
pub struct StackGraphIndex {
    pub files: BTreeMap<String, FileStackGraph>,
    export_stitch_index: BTreeMap<String, Vec<PartialPath>>,
}

const SUPPORTED_EXTENSIONS: &[&str] = &["rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go"];

const NOISE_IDENTIFIERS: &[&str] = &[
    "let", "mut", "const", "var", "val", "fn", "func", "function", "def", "class", "struct",
    "enum", "trait", "impl", "interface", "type", "mod", "pub", "use", "import", "from", "export",
    "return", "if", "else", "match", "switch", "case", "for", "while", "loop", "in", "of", "as",
    "async", "await", "try", "catch", "finally", "throw", "true", "false", "null", "None",
    "Some", "Ok", "Err", "self", "Self", "super", "crate", "this", "where", "break", "continue",
    "yield", "pass", "and", "or", "not", "is", "with", "package", "defer", "go", "select",
];

fn is_supported_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn derive_module_segments(rel_path: &str) -> Vec<String> {
    let norm = rel_path.replace('\\', "/");
    let mut segs: Vec<String> = Vec::new();
    for raw in norm.split('/') {
        if raw.is_empty() || matches!(raw, "." | ".." | "src" | "crates" | "lib" | "pkg") {
            continue;
        }
        let stem = raw
            .rsplit_once('.')
            .map(|(s, _)| s)
            .unwrap_or(raw);
        if matches!(stem, "mod" | "lib" | "index" | "__init__" | "main") {
            continue;
        }
        segs.push(stem.to_string());
    }
    segs
}

fn split_symbol_expr(expr: &str) -> Vec<String> {
    let mut segs = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = expr.trim().chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == ':' && chars.get(i + 1) == Some(&':') {
            if !cur.is_empty() {
                segs.push(std::mem::take(&mut cur));
            }
            i += 2;
            continue;
        }
        if matches!(ch, '.' | '/') {
            if !cur.is_empty() {
                segs.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        }
        i += 1;
    }
    if !cur.is_empty() {
        segs.push(cur);
    }
    segs
}

fn stack_matches_suffix(query: &[String], candidate: &[String]) -> bool {
    if query.is_empty() || query.len() > candidate.len() {
        return false;
    }
    let offset = candidate.len() - query.len();
    candidate[offset..] == *query
}

fn is_path_sep(tok: &FlatToken) -> bool {
    tok.kind == FlatTokenKind::Punct && matches!(tok.text.as_str(), "::" | "." | "?.")
}

fn is_stmt_boundary(tok: &FlatToken) -> bool {
    tok.kind == FlatTokenKind::Punct && tok.text == ";"
}

fn is_type_name(name: &str) -> bool {
    name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
}

fn parse_rust_use(tokens: &[FlatToken], start: usize, imports: &mut Vec<SgImportAlias>) -> usize {
    let line = tokens[start].line;
    let mut i = start + 1;
    let mut prefix: Vec<String> = Vec::new();

    while i < tokens.len() && !is_stmt_boundary(&tokens[i]) {
        match &tokens[i] {
            FlatToken {
                kind: FlatTokenKind::Ident,
                text,
                ..
            } if text == "as" => {
                if let Some(alias_tok) = tokens.get(i + 1)
                    && alias_tok.kind == FlatTokenKind::Ident
                    && !prefix.is_empty()
                {
                    imports.push(SgImportAlias {
                        local_name: alias_tok.text.clone(),
                        target_path: clean_import_prefix(&prefix),
                        line,
                    });
                    i += 2;
                    continue;
                }
                i += 1;
            }
            FlatToken {
                kind: FlatTokenKind::OpenDelim,
                text,
                ..
            } if text == "{" => {
                i += 1;
                let mut item: Vec<String> = Vec::new();
                while i < tokens.len() && tokens[i].text != "}" {
                    match &tokens[i] {
                        FlatToken {
                            kind: FlatTokenKind::Ident,
                            text,
                            ..
                        } if text == "as" => {
                            if let Some(alias_tok) = tokens.get(i + 1)
                                && alias_tok.kind == FlatTokenKind::Ident
                                && !item.is_empty()
                            {
                                let mut full = prefix.clone();
                                full.extend(item.drain(..));
                                imports.push(SgImportAlias {
                                    local_name: alias_tok.text.clone(),
                                    target_path: clean_import_prefix(&full),
                                    line,
                                });
                                i += 2;
                                continue;
                            }
                            i += 1;
                        }
                        FlatToken {
                            kind: FlatTokenKind::Punct,
                            text,
                            ..
                        } if text == "," => {
                            if let Some(last) = item.last().cloned() {
                                let mut full = prefix.clone();
                                full.extend(item.drain(..));
                                imports.push(SgImportAlias {
                                    local_name: last,
                                    target_path: clean_import_prefix(&full),
                                    line,
                                });
                            }
                            i += 1;
                        }
                        FlatToken {
                            kind: FlatTokenKind::Ident,
                            text,
                            ..
                        } => {
                            item.push(text.clone());
                            i += 1;
                        }
                        _ => i += 1,
                    }
                }
                if let Some(last) = item.last().cloned() {
                    let mut full = prefix.clone();
                    full.extend(item);
                    imports.push(SgImportAlias {
                        local_name: last,
                        target_path: clean_import_prefix(&full),
                        line,
                    });
                }
                if i < tokens.len() && tokens[i].text == "}" {
                    i += 1;
                }
                return i;
            }
            FlatToken {
                kind: FlatTokenKind::Ident,
                text,
                ..
            } => {
                prefix.push(text.clone());
                i += 1;
            }
            _ => i += 1,
        }
    }

    if let Some(last) = prefix.last().cloned()
        && !imports.iter().any(|imp| imp.line == line && imp.local_name == last)
    {
        imports.push(SgImportAlias {
            local_name: last,
            target_path: clean_import_prefix(&prefix),
            line,
        });
    }
    i
}

fn clean_import_prefix(raw: &[String]) -> Vec<String> {
    raw.iter()
        .filter(|s| !matches!(s.as_str(), "crate" | "self" | "super"))
        .cloned()
        .collect()
}

fn strip_quotes(lit: &str) -> &str {
    lit.trim_matches(|c| matches!(c, '"' | '\'' | '`'))
}

fn parse_js_ts_import(tokens: &[FlatToken], start: usize, imports: &mut Vec<SgImportAlias>) -> usize {
    let line = tokens[start].line;
    let mut i = start + 1;
    let mut bindings: Vec<(String, String)> = Vec::new();
    let mut module_segs: Vec<String> = Vec::new();

    while i < tokens.len() && tokens[i].line <= line + 12 && !is_stmt_boundary(&tokens[i]) {
        if tokens[i].kind == FlatTokenKind::Ident && tokens[i].text == "from" {
            if let Some(lit) = tokens.get(i + 1)
                && lit.kind == FlatTokenKind::Literal
            {
                module_segs = derive_module_segments(strip_quotes(&lit.text));
                i += 2;
                break;
            }
        }
        if tokens[i].kind == FlatTokenKind::OpenDelim && tokens[i].text == "{" {
            i += 1;
            while i < tokens.len() && tokens[i].text != "}" {
                if tokens[i].kind == FlatTokenKind::Ident {
                    let orig = tokens[i].text.clone();
                    if tokens.get(i + 1).is_some_and(|t| t.text == "as")
                        && let Some(alias) = tokens.get(i + 2)
                        && alias.kind == FlatTokenKind::Ident
                    {
                        bindings.push((alias.text.clone(), orig));
                        i += 3;
                        continue;
                    }
                    bindings.push((orig.clone(), orig));
                }
                i += 1;
            }
            if i < tokens.len() && tokens[i].text == "}" {
                i += 1;
            }
            continue;
        }
        if tokens[i].kind == FlatTokenKind::Punct && tokens[i].text == "*"
            && tokens.get(i + 1).is_some_and(|t| t.text == "as")
            && let Some(alias) = tokens.get(i + 2)
            && alias.kind == FlatTokenKind::Ident
        {
            bindings.push((alias.text.clone(), String::new()));
            i += 3;
            continue;
        }
        if tokens[i].kind == FlatTokenKind::Ident
            && !matches!(tokens[i].text.as_str(), "type" | "as" | "from")
        {
            let def_name = tokens[i].text.clone();
            bindings.push((def_name.clone(), def_name));
        }
        i += 1;
    }

    for (local, orig) in bindings {
        let mut target = module_segs.clone();
        if !orig.is_empty() {
            target.push(orig);
        }
        if !target.is_empty() {
            imports.push(SgImportAlias {
                local_name: local,
                target_path: target,
                line,
            });
        }
    }
    i
}

fn parse_python_import(
    tokens: &[FlatToken],
    start: usize,
    imports: &mut Vec<SgImportAlias>,
) -> usize {
    let line = tokens[start].line;
    let mut i = start;
    if tokens[i].text == "from" {
        i += 1;
        let mut mod_segs: Vec<String> = Vec::new();
        while i < tokens.len() && tokens[i].line == line && tokens[i].text != "import" {
            if tokens[i].kind == FlatTokenKind::Ident {
                mod_segs.push(tokens[i].text.clone());
            }
            i += 1;
        }
        if i < tokens.len() && tokens[i].text == "import" {
            i += 1;
            while i < tokens.len() && tokens[i].line == line {
                if tokens[i].kind == FlatTokenKind::Ident {
                    let orig = tokens[i].text.clone();
                    let mut target = mod_segs.clone();
                    target.push(orig.clone());
                    if tokens.get(i + 1).is_some_and(|t| t.text == "as")
                        && let Some(alias) = tokens.get(i + 2)
                        && alias.kind == FlatTokenKind::Ident
                    {
                        imports.push(SgImportAlias {
                            local_name: alias.text.clone(),
                            target_path: target,
                            line,
                        });
                        i += 3;
                        continue;
                    }
                    imports.push(SgImportAlias {
                        local_name: orig,
                        target_path: target,
                        line,
                    });
                }
                i += 1;
            }
        }
        return i;
    }

    // `import a.b as alias`
    i += 1;
    let mut segs: Vec<String> = Vec::new();
    while i < tokens.len() && tokens[i].line == line {
        if tokens[i].text == "as"
            && let Some(alias) = tokens.get(i + 1)
            && alias.kind == FlatTokenKind::Ident
            && !segs.is_empty()
        {
            imports.push(SgImportAlias {
                local_name: alias.text.clone(),
                target_path: std::mem::take(&mut segs),
                line,
            });
            i += 2;
            continue;
        }
        if tokens[i].text == "," {
            if let Some(last) = segs.last().cloned() {
                imports.push(SgImportAlias {
                    local_name: last,
                    target_path: std::mem::take(&mut segs),
                    line,
                });
            }
            i += 1;
            continue;
        }
        if tokens[i].kind == FlatTokenKind::Ident {
            segs.push(tokens[i].text.clone());
        }
        i += 1;
    }
    if let Some(last) = segs.last().cloned() {
        imports.push(SgImportAlias {
            local_name: last,
            target_path: segs,
            line,
        });
    }
    i
}

fn line_indent(source: &str, line_no: usize) -> usize {
    source
        .lines()
        .nth(line_no.saturating_sub(1))
        .map(|l| l.bytes().take_while(|b| *b == b' ' || *b == b'\t').count())
        .unwrap_or(0)
}

fn emit_definition_partial_paths(
    def: &SgDefinition,
    module_segments: &[String],
    out: &mut Vec<PartialPath>,
) {
    // 1. Bare symbol (lowest specificity)
    out.push(PartialPath {
        required_stack: vec![def.symbol.clone()],
        def: def.clone(),
    });
    // 2. Owner-qualified (`Type::method`)
    if let Some(owner) = &def.owner_type {
        out.push(PartialPath {
            required_stack: vec![owner.clone(), def.symbol.clone()],
            def: def.clone(),
        });
    }
    // 3. Module-qualified (`mod::Type::method` or `mod::symbol`)
    if !module_segments.is_empty() {
        let mut full = module_segments.to_vec();
        if let Some(owner) = &def.owner_type {
            full.push(owner.clone());
        }
        full.push(def.symbol.clone());
        out.push(PartialPath {
            required_stack: full,
            def: def.clone(),
        });
        if let Some(last_mod) = module_segments.last() {
            let mut short_mod = vec![last_mod.clone()];
            if let Some(owner) = &def.owner_type {
                short_mod.push(owner.clone());
            }
            short_mod.push(def.symbol.clone());
            if short_mod.len() != module_segments.len() + usize::from(def.owner_type.is_some()) + 1
            {
                out.push(PartialPath {
                    required_stack: short_mod,
                    def: def.clone(),
                });
            }
        }
    }
}

fn build_file_stack_graph(rel_path: &str, source: &str, content_hash: u64) -> FileStackGraph {
    let path = Path::new(rel_path);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let spec = syntax_for_path(path);
    let tokens = lex_code_tokens(spec, source);
    let module_segments = derive_module_segments(rel_path);
    let mod_prefix = module_segments.join("::");

    let mut definitions: Vec<SgDefinition> = Vec::new();
    let mut references: Vec<SgReference> = Vec::new();
    let mut imports: Vec<SgImportAlias> = Vec::new();
    let mut def_token_indices: BTreeSet<usize> = BTreeSet::new();

    // Brace-scoped owner tracking (`(owner_type, brace_depth)` and `(caller_fn, brace_depth)`)
    let mut brace_depth = 0usize;
    let mut owner_stack: Vec<(String, usize)> = Vec::new();
    let mut pending_owner: Option<String> = None;
    let mut caller_stack: Vec<(String, usize)> = Vec::new();
    let mut pending_caller: Option<String> = None;
    // Python indentation-based class/fn scope tracking
    let mut py_class_scope: Option<(String, usize)> = None;
    let mut py_fn_scope: Option<(String, usize)> = None;

    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];

        if ext == "py" {
            let ind = line_indent(source, tok.line);
            if let Some((_, c_ind)) = &py_class_scope
                && ind <= *c_ind
                && tok.text != "class"
            {
                py_class_scope = None;
            }
            if let Some((_, f_ind)) = &py_fn_scope
                && ind <= *f_ind
                && tok.text != "def"
            {
                py_fn_scope = None;
            }
        }

        if tok.kind == FlatTokenKind::OpenDelim && tok.text == "{" {
            brace_depth += 1;
            if let Some(owner) = pending_owner.take() {
                owner_stack.push((owner, brace_depth));
            }
            if let Some(caller) = pending_caller.take() {
                caller_stack.push((caller, brace_depth));
            }
            i += 1;
            continue;
        }
        if tok.kind == FlatTokenKind::CloseDelim && tok.text == "}" {
            while owner_stack.last().is_some_and(|(_, d)| *d >= brace_depth) {
                owner_stack.pop();
            }
            while caller_stack.last().is_some_and(|(_, d)| *d >= brace_depth) {
                caller_stack.pop();
            }
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if tok.kind == FlatTokenKind::Ident {
            // Imports
            match (ext.as_str(), tok.text.as_str()) {
                ("rs", "use") => {
                    i = parse_rust_use(&tokens, i, &mut imports);
                    continue;
                }
                ("ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs", "import") => {
                    i = parse_js_ts_import(&tokens, i, &mut imports);
                    continue;
                }
                ("py", "from" | "import") => {
                    i = parse_python_import(&tokens, i, &mut imports);
                    continue;
                }
                _ => {}
            }

            // Rust `impl [Trait for] TypeName { ... }`
            if ext == "rs" && tok.text == "impl" {
                let mut scan = i + 1;
                let mut last_type: Option<String> = None;
                let mut angle_depth = 0usize;
                while scan < tokens.len()
                    && tokens[scan].text != "{"
                    && tokens[scan].text != "where"
                    && !is_stmt_boundary(&tokens[scan])
                {
                    match tokens[scan].text.as_str() {
                        "<" => angle_depth += 1,
                        ">" => angle_depth = angle_depth.saturating_sub(1),
                        _ if angle_depth == 0
                            && tokens[scan].kind == FlatTokenKind::Ident
                            && is_type_name(&tokens[scan].text) =>
                        {
                            last_type = Some(tokens[scan].text.clone());
                        }
                        _ => {}
                    }
                    scan += 1;
                }
                if let Some(ty) = last_type {
                    pending_owner = Some(ty);
                }
                i += 1;
                continue;
            }

            // Go method `func (r *Store) Method(...)`
            if ext == "go" && tok.text == "func" {
                if tokens.get(i + 1).is_some_and(|t| t.text == "(") {
                    let mut scan = i + 2;
                    let mut recv_ty: Option<String> = None;
                    while scan < tokens.len() && tokens[scan].text != ")" {
                        if tokens[scan].kind == FlatTokenKind::Ident {
                            recv_ty = Some(tokens[scan].text.clone());
                        }
                        scan += 1;
                    }
                    if let Some(name_tok) = tokens.get(scan + 1)
                        && name_tok.kind == FlatTokenKind::Ident
                    {
                        let name = name_tok.text.clone();
                        def_token_indices.insert(scan + 1);
                        let qn = build_qualified_name(&mod_prefix, recv_ty.as_deref(), &name);
                        pending_caller = Some(qn.clone());
                        definitions.push(SgDefinition {
                            file: rel_path.to_string(),
                            line: name_tok.line,
                            symbol: name,
                            qualified_name: qn,
                            owner_type: recv_ty,
                            kind: SgSymbolKind::Method,
                        });
                        i = scan + 2;
                        continue;
                    }
                }
            }

            // Standard declaration keywords across Rust/TS/JS/Python/Go
            let decl_kind = match tok.text.as_str() {
                "fn" | "function" | "def" | "func" => Some(SgSymbolKind::Function),
                "struct" => Some(SgSymbolKind::Struct),
                "enum" => Some(SgSymbolKind::Enum),
                "trait" => Some(SgSymbolKind::Trait),
                "class" => Some(SgSymbolKind::Class),
                "interface" => Some(SgSymbolKind::Interface),
                "type" => Some(SgSymbolKind::TypeAlias),
                "mod" => Some(SgSymbolKind::Module),
                "const" => Some(SgSymbolKind::Const),
                _ => None,
            };

            if let Some(base_kind) = decl_kind
                && let Some(name_tok) = tokens.get(i + 1)
                && name_tok.kind == FlatTokenKind::Ident
                && !NOISE_IDENTIFIERS.contains(&name_tok.text.as_str())
            {
                let name = name_tok.text.clone();
                let active_owner = match ext.as_str() {
                    "py" => py_class_scope.as_ref().map(|(c, _)| c.clone()),
                    _ => owner_stack.last().map(|(o, _)| o.clone()),
                };
                let (kind, owner_type) = match (base_kind, active_owner) {
                    (SgSymbolKind::Function, Some(owner)) => (SgSymbolKind::Method, Some(owner)),
                    (k, _) => (k, None),
                };
                let qn = build_qualified_name(&mod_prefix, owner_type.as_deref(), &name);
                def_token_indices.insert(i + 1);
                definitions.push(SgDefinition {
                    file: rel_path.to_string(),
                    line: name_tok.line,
                    symbol: name.clone(),
                    qualified_name: qn.clone(),
                    owner_type,
                    kind,
                });
                match kind {
                    SgSymbolKind::Class | SgSymbolKind::Trait | SgSymbolKind::Interface => {
                        if ext == "py" {
                            py_class_scope = Some((name, line_indent(source, tok.line)));
                        } else {
                            pending_owner = Some(name);
                        }
                    }
                    SgSymbolKind::Function | SgSymbolKind::Method => {
                        if ext == "py" {
                            py_fn_scope = Some((qn, line_indent(source, tok.line)));
                        } else {
                            pending_caller = Some(qn);
                        }
                    }
                    _ => {}
                }
                i += 2;
                continue;
            }

            // TS/JS class methods (`methodName(args) {`) inside an active `class` owner
            if matches!(ext.as_str(), "ts" | "tsx" | "js" | "jsx")
                && let Some((owner, _)) = owner_stack.last().cloned()
                && !NOISE_IDENTIFIERS.contains(&tok.text.as_str())
                && tokens.get(i + 1).is_some_and(|t| t.text == "(")
                && i > 0
                && !is_path_sep(&tokens[i - 1])
            {
                // Look ahead past balanced `(...)` to see if `{` or `:` follows (method signature)
                if let Some(after_paren) = skip_balanced_parens(&tokens, i + 1)
                    && tokens
                        .get(after_paren)
                        .is_some_and(|t| matches!(t.text.as_str(), "{" | ":"))
                {
                    let name = tok.text.clone();
                    let qn = build_qualified_name(&mod_prefix, Some(&owner), &name);
                    def_token_indices.insert(i);
                    pending_caller = Some(qn.clone());
                    definitions.push(SgDefinition {
                        file: rel_path.to_string(),
                        line: tok.line,
                        symbol: name,
                        qualified_name: qn,
                        owner_type: Some(owner),
                        kind: SgSymbolKind::Method,
                    });
                    i += 1;
                    continue;
                }
            }

            // Reference sites: qualified chains (`S::new`, `Store.load`) or call/type references
            if !def_token_indices.contains(&i) && !NOISE_IDENTIFIERS.contains(&tok.text.as_str()) {
                let caller_scope = match ext.as_str() {
                    "py" => py_fn_scope
                        .as_ref()
                        .map(|(s, _)| s.clone())
                        .unwrap_or_else(|| mod_prefix.clone()),
                    _ => caller_stack
                        .last()
                        .map(|(s, _)| s.clone())
                        .unwrap_or_else(|| mod_prefix.clone()),
                };

                // Collect chained `A::B::c` or `A.b` when preceded by non-separator
                let prev_is_sep = i > 0 && is_path_sep(&tokens[i - 1]);
                if !prev_is_sep && tokens.get(i + 1).is_some_and(is_path_sep) {
                    let mut chain = vec![tok.text.clone()];
                    let mut sep_str = tokens[i + 1].text.clone();
                    let mut scan = i + 1;
                    while scan + 1 < tokens.len()
                        && is_path_sep(&tokens[scan])
                        && tokens[scan + 1].kind == FlatTokenKind::Ident
                    {
                        sep_str = tokens[scan].text.clone();
                        chain.push(tokens[scan + 1].text.clone());
                        scan += 2;
                    }
                    if let Some(symbol) = chain.pop() {
                        let expr = format!("{}{}{}", chain.join(&sep_str), sep_str, symbol);
                        references.push(SgReference {
                            file: rel_path.to_string(),
                            line: tok.line,
                            symbol,
                            qualifier_chain: chain,
                            caller_scope,
                            expr,
                        });
                    }
                    i = scan;
                    continue;
                }

                // Bare function call `foo(...)` or uppercase type reference `Store`
                let is_call = tokens.get(i + 1).is_some_and(|t| t.text == "(");
                let is_type_ref = !prev_is_sep && is_type_name(&tok.text);
                if (is_call || is_type_ref) && !prev_is_sep {
                    references.push(SgReference {
                        file: rel_path.to_string(),
                        line: tok.line,
                        symbol: tok.text.clone(),
                        qualifier_chain: Vec::new(),
                        caller_scope,
                        expr: tok.text.clone(),
                    });
                }
            }
        }

        i += 1;
    }

    let mut export_partial_paths = Vec::with_capacity(definitions.len() * 3);
    for def in &definitions {
        emit_definition_partial_paths(def, &module_segments, &mut export_partial_paths);
    }

    FileStackGraph {
        file: rel_path.to_string(),
        content_hash,
        module_segments,
        definitions,
        references,
        imports,
        export_partial_paths,
    }
}

fn skip_balanced_parens(tokens: &[FlatToken], open_idx: usize) -> Option<usize> {
    if tokens.get(open_idx)?.text != "(" {
        return None;
    }
    let mut depth = 0usize;
    for (offset, tok) in tokens[open_idx..].iter().enumerate() {
        match tok.text.as_str() {
            "(" => depth += 1,
            ")" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn build_qualified_name(mod_prefix: &str, owner: Option<&str>, symbol: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if !mod_prefix.is_empty() {
        parts.push(mod_prefix);
    }
    if let Some(o) = owner {
        parts.push(o);
    }
    parts.push(symbol);
    parts.join("::")
}

fn push_unique_def(
    out: &mut Vec<ResolvedDefinition>,
    seen: &mut BTreeSet<(String, usize, String)>,
    def: ResolvedDefinition,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    let key = (def.file.clone(), def.line, def.qualified_name.clone());
    if seen.insert(key) {
        out.push(def);
    }
}

impl StackGraphIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Indexes or incrementally updates `rel_path`. Returns `true` if rebuilt, or `false` when
    /// skipped in O(1) due to matching FNV-1a content hash.
    pub fn index_file(&mut self, rel_path: &str, source: &str) -> bool {
        let norm = rel_path.replace('\\', "/");
        let hash = fnv1a_64(source.as_bytes());
        if let Some(existing) = self.files.get(&norm)
            && existing.content_hash == hash
        {
            return false;
        }
        if self.files.contains_key(&norm) {
            self.remove_file(&norm);
        }
        let fg = build_file_stack_graph(&norm, source, hash);
        for pp in &fg.export_partial_paths {
            if let Some(first) = pp.required_stack.first() {
                self.export_stitch_index
                    .entry(first.clone())
                    .or_default()
                    .push(pp.clone());
            }
        }
        self.files.insert(norm, fg);
        true
    }

    pub fn remove_file(&mut self, rel_path: &str) -> bool {
        let norm = rel_path.replace('\\', "/");
        let Some(old) = self.files.remove(&norm) else {
            return false;
        };
        for pp in &old.export_partial_paths {
            if let Some(first) = pp.required_stack.first()
                && let Some(bucket) = self.export_stitch_index.get_mut(first)
            {
                bucket.retain(|entry| entry.def.file != norm);
                if bucket.is_empty() {
                    self.export_stitch_index.remove(first);
                }
            }
        }
        true
    }

    pub fn index_directory(&mut self, root: &Path, max_files: usize) -> StackGraphStats {
        let cap = max_files.clamp(1, STACK_GRAPH_MAX_FILES);
        let mut discovered: BTreeMap<String, PathBuf> = BTreeMap::new();
        let mut walker = WalkBuilder::new(root);
        walker
            .hidden(true)
            .require_git(false)
            .max_filesize(Some(DEFAULT_SEARCH_MAX_FILE_BYTES))
            .filter_entry(|dent| {
                if dent.depth() == 0 {
                    return true;
                }
                let is_dir = dent.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                match is_dir {
                    false => true,
                    true => {
                        let name = dent.file_name().to_str().unwrap_or("");
                        !DEFAULT_SEARCH_SKIP_DIRS.contains(&name)
                    }
                }
            });

        for dent in walker.build().flatten() {
            if discovered.len() >= cap {
                break;
            }
            if !dent.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                continue;
            }
            let p = dent.into_path();
            if !is_supported_ext(&p) {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            discovered.insert(rel, p);
        }

        let stale: Vec<String> = self
            .files
            .keys()
            .filter(|k| !discovered.contains_key(*k))
            .cloned()
            .collect();
        for s in stale {
            self.remove_file(&s);
        }

        let mut rebuilt = 0usize;
        let mut skipped = 0usize;
        for (rel, full) in &discovered {
            let Ok(src) = std::fs::read_to_string(full) else {
                continue;
            };
            match self.index_file(rel, &src) {
                true => rebuilt += 1,
                false => skipped += 1,
            }
        }
        self.stats_with_delta(rebuilt, skipped)
    }

    pub fn stats(&self) -> StackGraphStats {
        self.stats_with_delta(0, 0)
    }

    fn stats_with_delta(&self, rebuilt: usize, skipped: usize) -> StackGraphStats {
        let mut total_definitions = 0usize;
        let mut total_references = 0usize;
        let mut total_partial_paths = 0usize;
        for fg in self.files.values() {
            total_definitions += fg.definitions.len();
            total_references += fg.references.len();
            total_partial_paths += fg.export_partial_paths.len();
        }
        StackGraphStats {
            files_indexed: self.files.len(),
            files_rebuilt: rebuilt,
            files_skipped_unchanged: skipped,
            total_definitions,
            total_references,
            total_partial_paths,
        }
    }

    /// Resolves `symbol_expr` (e.g. `"S::new"`, `"Store::new"`, `"parse_row"`) from optional
    /// lexical context `from_file` via precedence-weighted Push/Pop symbol-stack path-finding.
    pub fn goto_definition(
        &self,
        from_file: Option<&str>,
        symbol_expr: &str,
        limit: usize,
    ) -> Vec<ResolvedDefinition> {
        let cap = limit.clamp(1, STACK_GRAPH_MAX_RESULTS);
        let segments = split_symbol_expr(symbol_expr);
        if segments.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();

        // 1. Highest precedence: local scope inside `from_file`
        if let Some(raw_file) = from_file {
            let norm_file = raw_file.replace('\\', "/");
            if let Some(fg) = self.files.get(&norm_file) {
                for pp in &fg.export_partial_paths {
                    if stack_matches_suffix(&segments, &pp.required_stack) {
                        push_unique_def(
                            &mut out,
                            &mut seen,
                            ResolvedDefinition {
                                file: pp.def.file.clone(),
                                line: pp.def.line,
                                symbol: pp.def.symbol.clone(),
                                qualified_name: pp.def.qualified_name.clone(),
                                kind: pp.def.kind.as_str(),
                                resolution_path: "local_scope",
                            },
                            cap,
                        );
                    }
                }
                if !out.is_empty() {
                    return out;
                }

                // 2. Import / alias push-stack rewrite (`S::new` -> `storage::Store::new`)
                if let Some(head) = segments.first() {
                    for imp in fg.imports.iter().filter(|imp| &imp.local_name == head) {
                        let mut expanded = imp.target_path.clone();
                        expanded.extend(segments.iter().skip(1).cloned());
                        self.stitch_stack(&expanded, "import_alias_stack", &mut out, &mut seen, cap);
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }

        // 3. Qualified partial path stitching across all files (`Store::new`)
        if segments.len() >= 2 {
            self.stitch_stack(&segments, "qualified_partial_path", &mut out, &mut seen, cap);
            if !out.is_empty() {
                return out;
            }
        }

        // 4. Global export fallback
        self.stitch_stack(&segments, "global_export", &mut out, &mut seen, cap);
        out
    }

    fn stitch_stack(
        &self,
        stack: &[String],
        strategy: &'static str,
        out: &mut Vec<ResolvedDefinition>,
        seen: &mut BTreeSet<(String, usize, String)>,
        limit: usize,
    ) {
        if stack.is_empty() {
            return;
        }
        // Try matching starting from each suffix slice of `stack` (most specific first).
        for start in 0..stack.len() {
            let probe = &stack[start..];
            if let Some(bucket) = self.export_stitch_index.get(&probe[0]) {
                for pp in bucket {
                    if pp.required_stack == probe || stack_matches_suffix(probe, &pp.required_stack)
                    {
                        push_unique_def(
                            out,
                            seen,
                            ResolvedDefinition {
                                file: pp.def.file.clone(),
                                line: pp.def.line,
                                symbol: pp.def.symbol.clone(),
                                qualified_name: pp.def.qualified_name.clone(),
                                kind: pp.def.kind.as_str(),
                                resolution_path: strategy,
                            },
                            limit,
                        );
                    }
                }
            }
            if !out.is_empty() && start == 0 {
                return;
            }
        }
    }

    /// Finds all scope-accurate reference sites across the workspace that resolve to `target_expr`.
    pub fn find_references(
        &self,
        target_expr: &str,
        from_file: Option<&str>,
        limit: usize,
    ) -> Vec<ResolvedReference> {
        let cap = limit.clamp(1, STACK_GRAPH_MAX_RESULTS);
        let defs = self.goto_definition(from_file, target_expr, 16);
        let target_qualified_set: BTreeSet<String> =
            defs.iter().map(|d| d.qualified_name.clone()).collect();
        let bare_target = split_symbol_expr(target_expr)
            .last()
            .cloned()
            .unwrap_or_default();
        if bare_target.is_empty() {
            return Vec::new();
        }

        let mut refs = Vec::new();
        let mut seen = BTreeSet::new();

        for (file, fg) in &self.files {
            for r in &fg.references {
                if refs.len() >= cap {
                    return refs;
                }
                if r.symbol != bare_target {
                    continue;
                }
                let resolved = self.goto_definition(Some(file), &r.expr, 8);
                let matched_q = match target_qualified_set.is_empty() {
                    true => Some(target_expr.to_string()),
                    false => resolved
                        .iter()
                        .find(|d| target_qualified_set.contains(&d.qualified_name))
                        .map(|d| d.qualified_name.clone()),
                };
                if let Some(target_qualified) = matched_q {
                    let key = (r.file.clone(), r.line, r.expr.clone());
                    if seen.insert(key) {
                        refs.push(ResolvedReference {
                            file: r.file.clone(),
                            line: r.line,
                            caller_scope: r.caller_scope.clone(),
                            ref_expr: r.expr.clone(),
                            target_qualified,
                        });
                    }
                }
            }
        }
        refs
    }
}

static WORKSPACE_STACK_GRAPHS: LazyLock<RwLock<HashMap<PathBuf, StackGraphIndex>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Updates (file-incrementally via FNV-1a hashes) and queries the cached workspace `StackGraphIndex`.
pub fn with_workspace_stack_graph<T>(
    root: &Path,
    f: impl FnOnce(&StackGraphIndex, StackGraphStats) -> T,
) -> T {
    let key = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut index = WORKSPACE_STACK_GRAPHS
        .write()
        .ok()
        .and_then(|mut map| map.remove(&key))
        .unwrap_or_default();
    let stats = index.index_directory(&key, STACK_GRAPH_MAX_FILES);
    let result = f(&index, stats);
    if let Ok(mut map) = WORKSPACE_STACK_GRAPHS.write() {
        if map.len() >= 4 {
            map.clear();
        }
        map.insert(key, index);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_graph_disambiguates_aliased_imports_and_is_file_incremental() {
        let mut sg = StackGraphIndex::new();
        assert!(sg.index_file(
            "src/storage.rs",
            "pub struct Store {}\nimpl Store {\n    pub fn new() -> Self { Self {} }\n}\n",
        ));
        assert!(sg.index_file(
            "src/cache.rs",
            "pub struct Cache {}\nimpl Cache {\n    pub fn new() -> Self { Self {} }\n}\n",
        ));
        assert!(sg.index_file(
            "src/app.rs",
            "use crate::storage::Store as S;\npub fn boot() {\n    let _s = S::new();\n}\n",
        ));

        // Second pass with identical content skips in O(1)
        assert!(!sg.index_file(
            "src/storage.rs",
            "pub struct Store {}\nimpl Store {\n    pub fn new() -> Self { Self {} }\n}\n",
        ));

        // Disambiguates `S::new` in `src/app.rs` ONLY to `storage::Store::new` (not `cache::Cache::new`)
        let defs = sg.goto_definition(Some("src/app.rs"), "S::new", 10);
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].file, "src/storage.rs");
        assert_eq!(defs[0].qualified_name, "storage::Store::new");
        assert_eq!(defs[0].resolution_path, "import_alias_stack");

        // `find_references` finds `S::new` in `src/app.rs` for `Store::new`, and does NOT confuse with `Cache::new`
        let refs = sg.find_references("Store::new", None, 10);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].file, "src/app.rs");
        assert_eq!(refs[0].ref_expr, "S::new");

        let cache_refs = sg.find_references("Cache::new", None, 10);
        assert!(cache_refs.is_empty());
    }

    #[test]
    fn stack_graph_resolves_ts_and_python_aliased_imports() {
        let mut sg = StackGraphIndex::new();
        sg.index_file(
            "web/billing.ts",
            "export class Ledger {\n  compute(x: number) { return x * 2; }\n}\n",
        );
        sg.index_file(
            "web/main.ts",
            "import { Ledger as L } from './billing';\nexport function run() { return L.compute(5); }\n",
        );
        let defs = sg.goto_definition(Some("web/main.ts"), "L.compute", 10);
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].file, "web/billing.ts");
        assert_eq!(defs[0].qualified_name, "web::billing::Ledger::compute");

        sg.index_file(
            "py/engine.py",
            "class Runner:\n    def execute(self):\n        return 1\n",
        );
        sg.index_file(
            "py/cli.py",
            "from py.engine import Runner as R\ndef main():\n    R.execute()\n",
        );
        let py_defs = sg.goto_definition(Some("py/cli.py"), "R.execute", 10);
        assert_eq!(py_defs.len(), 1);
        assert_eq!(py_defs[0].file, "py/engine.py");
    }
}
