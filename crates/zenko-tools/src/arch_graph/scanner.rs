//! Zero-Regex Multi-Language Architecture Dependency Scanner (Rust, TypeScript, JS, Python, Go).
//! Reuses `struct_code::lex_code_tokens` for comment/string-safe token streaming driven by
//! `zenko_core::ARCH_IMPORT_GRAMMAR_TABLE`.

use crate::struct_code::{FlatToken, FlatTokenKind, lex_code_tokens, syntax_for_path};
use ignore::WalkBuilder;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use zenko_core::{
    ARCH_GRAPH_MAX_DEPTH, ARCH_GRAPH_MAX_FILE_BYTES, ARCH_GRAPH_MAX_FILES, ARCH_SKIP_DIRS,
    ArchDependencyEdge, ArchLanguage, ArchModuleNode, Result, find_arch_grammar_by_ext,
};

#[derive(Debug, Default)]
struct WorkspaceManifests {
    /// Rust crate identifier (`zenko_core`) -> crate `src` rel-dir (`crates/zenko-core/src`).
    rust_crates: BTreeMap<String, String>,
    /// Rust crate rel-dir prefix (`crates/zenko-core`) -> crate name (`zenko-core`).
    rust_crate_roots: Vec<(String, String)>,
    /// TS/JS path aliases: `(base_rel_dir, alias_prefix, target_prefix)`.
    ts_aliases: Vec<(String, String, String)>,
    /// Go module path from `go.mod` (e.g. `github.com/org/repo`).
    go_module: Option<String>,
}

#[derive(Debug)]
pub struct ScannedWorkspaceGraph {
    pub files_scanned: usize,
    pub languages: BTreeMap<String, usize>,
    pub nodes: Vec<ArchModuleNode>,
    pub edges: Vec<ArchDependencyEdge>,
}

/// Scans `root` (optionally scoped to `scope_subpath`) into a multi-language module dependency graph.
pub fn scan_workspace_graph(
    root: &Path,
    scope_subpath: Option<&str>,
    max_files: usize,
) -> Result<ScannedWorkspaceGraph> {
    let cap = max_files.clamp(1, ARCH_GRAPH_MAX_FILES);
    let walk_root = match scope_subpath.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => root.join(sub),
        None => root.to_path_buf(),
    };
    let manifests = discover_workspace_manifests(root);

    let mut source_files: Vec<(String, PathBuf, ArchLanguage)> = Vec::new();
    let walker = WalkBuilder::new(&walk_root)
        .max_depth(Some(ARCH_GRAPH_MAX_DEPTH))
        .hidden(false)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !ARCH_SKIP_DIRS
                .iter()
                .any(|skip| name.eq_ignore_ascii_case(skip))
        })
        .build();

    for entry in walker.flatten() {
        if source_files.len() >= cap {
            break;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Some(grammar) = find_arch_grammar_by_ext(ext) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(path) else {
            continue;
        };
        if meta.len() as usize > ARCH_GRAPH_MAX_FILE_BYTES {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = normalize_rel_path(rel);
        source_files.push((rel_str, path.to_path_buf(), grammar.language));
    }
    source_files.sort_by(|a, b| a.0.cmp(&b.0));

    let known_files: BTreeSet<String> = source_files.iter().map(|(r, _, _)| r.clone()).collect();
    // Map Go package directory -> representative Go file in that directory for package edges.
    let mut go_dir_rep: BTreeMap<String, String> = BTreeMap::new();
    for (rel, _, lang) in &source_files {
        if *lang == ArchLanguage::Go {
            let dir = parent_rel_dir(rel);
            go_dir_rep.entry(dir).or_insert_with(|| rel.clone());
        }
    }

    let mut nodes: Vec<ArchModuleNode> = Vec::with_capacity(source_files.len());
    let mut languages: BTreeMap<String, usize> = BTreeMap::new();
    let mut raw_edges: Vec<(String, String, String, usize)> = Vec::new();

    for (rel_path, abs_path, language) in &source_files {
        let Ok(bytes) = std::fs::read(abs_path) else {
            continue;
        };
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        let source = String::from_utf8_lossy(&bytes);
        let loc = source.lines().filter(|l| !l.trim().is_empty()).count();
        let spec = syntax_for_path(abs_path);
        let tokens = lex_code_tokens(spec, &source);

        let (exports_count, evidence_line) = count_exports_and_anchor(*language, &tokens);
        let subsystem = infer_subsystem(rel_path, &manifests.rust_crate_roots);
        *languages.entry(language.as_str().to_string()).or_insert(0) += 1;

        nodes.push(ArchModuleNode {
            id: rel_path.clone(),
            path: rel_path.clone(),
            subsystem,
            language: *language,
            loc,
            exports_count,
            evidence_line,
        });

        let extracted = match language {
            ArchLanguage::Rust => {
                extract_rust_imports(rel_path, &tokens, &manifests, &known_files)
            }
            ArchLanguage::TypeScript | ArchLanguage::JavaScript => {
                extract_ts_js_imports(rel_path, &tokens, &manifests, &known_files)
            }
            ArchLanguage::Python => extract_python_imports(rel_path, &tokens, &known_files),
            ArchLanguage::Go => extract_go_imports(rel_path, &tokens, &manifests, &go_dir_rep),
        };
        for (target, import_spec, line) in extracted {
            if target != *rel_path {
                raw_edges.push((rel_path.clone(), target, import_spec, line));
            }
        }
    }

    let subsystem_by_id: HashMap<&str, &str> = nodes
        .iter()
        .map(|n| (n.id.as_str(), n.subsystem.as_str()))
        .collect();

    // Deduplicate `(from, to)` keeping earliest verified line number.
    let mut edge_map: BTreeMap<(String, String), ArchDependencyEdge> = BTreeMap::new();
    for (from, to, import_spec, line) in raw_edges {
        if !subsystem_by_id.contains_key(to.as_str()) {
            continue;
        }
        let cross_subsystem = subsystem_by_id.get(from.as_str()) != subsystem_by_id.get(to.as_str());
        edge_map
            .entry((from.clone(), to.clone()))
            .or_insert(ArchDependencyEdge {
                evidence_file: from.clone(),
                from,
                to,
                import_spec,
                evidence_line: line.max(1),
                cross_subsystem,
            });
    }

    Ok(ScannedWorkspaceGraph {
        files_scanned: nodes.len(),
        languages,
        nodes,
        edges: edge_map.into_values().collect(),
    })
}

fn discover_workspace_manifests(root: &Path) -> WorkspaceManifests {
    let mut manifests = WorkspaceManifests::default();

    // 1. Go module (`go.mod`)
    if let Ok(raw) = std::fs::read_to_string(root.join("go.mod")) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("module ") {
                let mod_name = rest.trim().trim_matches('"');
                if !mod_name.is_empty() {
                    manifests.go_module = Some(mod_name.to_string());
                    break;
                }
            }
        }
    }

    // 2. Discover `Cargo.toml` crates & `tsconfig.json` path aliases (depth <= 4)
    let walker = WalkBuilder::new(root)
        .max_depth(Some(4))
        .hidden(false)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !ARCH_SKIP_DIRS
                .iter()
                .any(|skip| name.eq_ignore_ascii_case(skip))
        })
        .build();

    for entry in walker.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        match fname {
            "Cargo.toml" => {
                if let Ok(raw) = std::fs::read_to_string(path)
                    && let Some(pkg_name) = parse_cargo_package_name(&raw)
                    && let Some(crate_dir) = path.parent()
                    && let Ok(rel_dir) = crate_dir.strip_prefix(root)
                {
                    let rel_dir_str = normalize_rel_path(rel_dir);
                    let src_rel = match rel_dir_str.is_empty() {
                        true => "src".to_string(),
                        false => format!("{rel_dir_str}/src"),
                    };
                    let ident = pkg_name.replace('-', "_");
                    manifests.rust_crates.insert(ident, src_rel);
                    if !rel_dir_str.is_empty() {
                        manifests
                            .rust_crate_roots
                            .push((rel_dir_str, pkg_name));
                    }
                }
            }
            "tsconfig.json" => {
                if let Ok(raw) = std::fs::read_to_string(path)
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&strip_json_comments(&raw))
                    && let Some(paths_obj) = val
                        .get("compilerOptions")
                        .and_then(|c| c.get("paths"))
                        .and_then(serde_json::Value::as_object)
                    && let Some(base_dir) = path.parent()
                    && let Ok(rel_base) = base_dir.strip_prefix(root)
                {
                    let base_str = normalize_rel_path(rel_base);
                    for (alias, targets) in paths_obj {
                        let Some(first_target) = targets
                            .as_array()
                            .and_then(|arr| arr.first())
                            .and_then(serde_json::Value::as_str)
                        else {
                            continue;
                        };
                        let alias_prefix = alias.trim_end_matches('*').to_string();
                        let target_prefix = first_target
                            .trim_start_matches("./")
                            .trim_end_matches('*')
                            .to_string();
                        if !alias_prefix.is_empty() {
                            manifests
                                .ts_aliases
                                .push((base_str.clone(), alias_prefix, target_prefix));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    manifests
        .rust_crate_roots
        .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    manifests
}

/// Deterministic zero-regex parser extracting `[package] name = "..."` from `Cargo.toml`.
fn parse_cargo_package_name(raw: &str) -> Option<String> {
    let mut in_package = false;
    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim() == "name"
        {
            let name = v.trim().trim_matches('"').trim_matches('\'').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Deterministic comment stripper for `tsconfig.json` (JSONC) with zero regex.
fn strip_json_comments(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn infer_subsystem(rel_path: &str, rust_crate_roots: &[(String, String)]) -> String {
    for (prefix, crate_name) in rust_crate_roots {
        if rel_path == prefix || rel_path.starts_with(&format!("{prefix}/")) {
            return crate_name.clone();
        }
    }
    let parts: Vec<&str> = rel_path.split('/').collect();
    match parts.as_slice() {
        [first, "src", third, ..] if parts.len() >= 4 => format!("{first}/{third}"),
        ["src", second, ..] if parts.len() >= 3 => format!("src/{second}"),
        [first, second, ..] if parts.len() >= 3 => format!("{first}/{second}"),
        [first, _] => (*first).to_string(),
        _ => "root".to_string(),
    }
}

fn count_exports_and_anchor(language: ArchLanguage, tokens: &[FlatToken]) -> (usize, usize) {
    let mut exports = 0usize;
    let mut first_line: Option<usize> = None;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind != FlatTokenKind::Ident {
            continue;
        }
        let is_export = match language {
            ArchLanguage::Rust => tok.text == "pub",
            ArchLanguage::TypeScript | ArchLanguage::JavaScript => tok.text == "export",
            ArchLanguage::Python => {
                matches!(tok.text.as_str(), "def" | "class")
                    && tokens
                        .get(idx + 1)
                        .is_some_and(|next| !next.text.starts_with('_'))
            }
            ArchLanguage::Go => {
                matches!(tok.text.as_str(), "func" | "type" | "const" | "var")
                    && tokens.get(idx + 1).is_some_and(|next| {
                        next.text
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase())
                    })
            }
        };
        if is_export {
            exports += 1;
            if first_line.is_none() {
                first_line = Some(tok.line);
            }
        }
    }
    let fallback_line = tokens.first().map(|t| t.line).unwrap_or(1);
    (exports, first_line.unwrap_or(fallback_line).max(1))
}

// ─── Rust Token-Stream Import Extractor ──────────────────────────────────────

fn extract_rust_imports(
    rel_path: &str,
    tokens: &[FlatToken],
    manifests: &WorkspaceManifests,
    known_files: &BTreeSet<String>,
) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let crate_src_root = rust_src_root_for_file(rel_path);
    let cur_dir = parent_rel_dir(rel_path);
    let fname = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let is_mod_root = matches!(fname, "lib.rs" | "main.rs" | "mod.rs");
    let mod_child_base = match is_mod_root {
        true => cur_dir.clone(),
        false => {
            let stem = fname.trim_end_matches(".rs");
            join_rel(&cur_dir, stem)
        }
    };

    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind != FlatTokenKind::Ident {
            i += 1;
            continue;
        }
        match tok.text.as_str() {
            "mod" => {
                if let Some(name_tok) = tokens.get(i + 1)
                    && name_tok.kind == FlatTokenKind::Ident
                    && tokens.get(i + 2).is_some_and(|t| t.text == ";")
                {
                    if let Some(target) = resolve_rust_module_target(
                        &mod_child_base,
                        &[name_tok.text.as_str()],
                        known_files,
                    ) {
                        out.push((target, format!("mod {}", name_tok.text), tok.line));
                    }
                    i += 3;
                    continue;
                }
            }
            "use" => {
                let line = tok.line;
                let start = i + 1;
                let mut end = start;
                while end < tokens.len() && tokens[end].text != ";" {
                    end += 1;
                }
                let slice = &tokens[start..end];
                for segments in parse_rust_use_paths(slice) {
                    if let Some((target, spec)) = resolve_rust_use_segments(
                        &segments,
                        &crate_src_root,
                        &cur_dir,
                        is_mod_root,
                        manifests,
                        known_files,
                    ) {
                        out.push((target, spec, line));
                    }
                }
                i = end.saturating_add(1);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn parse_rust_use_paths(tokens: &[FlatToken]) -> Vec<Vec<String>> {
    let mut prefix: Vec<String> = Vec::new();
    let mut paths: Vec<Vec<String>> = Vec::new();
    let mut idx = 0usize;
    while idx < tokens.len() {
        let t = &tokens[idx];
        match (t.kind, t.text.as_str()) {
            (FlatTokenKind::Ident, "as") => break,
            (FlatTokenKind::Ident, name) => prefix.push(name.to_string()),
            (FlatTokenKind::OpenDelim, "{") => {
                let mut group_cur: Vec<String> = Vec::new();
                let mut depth = 1usize;
                idx += 1;
                while idx < tokens.len() && depth > 0 {
                    let g = &tokens[idx];
                    match (g.kind, g.text.as_str()) {
                        (FlatTokenKind::OpenDelim, "{") => depth += 1,
                        (FlatTokenKind::CloseDelim, "}") => {
                            depth -= 1;
                            if depth == 0 && !group_cur.is_empty() {
                                let mut full = prefix.clone();
                                full.extend(group_cur.drain(..));
                                paths.push(full);
                            }
                        }
                        (FlatTokenKind::Punct, ",") if depth == 1 => {
                            if !group_cur.is_empty() {
                                let mut full = prefix.clone();
                                full.extend(group_cur.drain(..));
                                paths.push(full);
                            }
                        }
                        (FlatTokenKind::Ident, "as") if depth == 1 => {
                            idx += 1;
                        }
                        (FlatTokenKind::Ident, seg) if depth == 1 => {
                            if seg != "self" {
                                group_cur.push(seg.to_string());
                            } else if group_cur.is_empty() {
                                paths.push(prefix.clone());
                            }
                        }
                        _ => {}
                    }
                    idx += 1;
                }
                return paths;
            }
            _ => {}
        }
        idx += 1;
    }
    if !prefix.is_empty() {
        paths.push(prefix);
    }
    paths
}

fn resolve_rust_use_segments(
    segments: &[String],
    crate_src_root: &str,
    cur_dir: &str,
    is_mod_root: bool,
    manifests: &WorkspaceManifests,
    known_files: &BTreeSet<String>,
) -> Option<(String, String)> {
    let first = segments.first()?.as_str();
    let rest: Vec<&str> = segments.iter().skip(1).map(String::as_str).collect();
    let spec = segments.join("::");

    match first {
        "crate" => resolve_rust_module_target(crate_src_root, &rest, known_files)
            .map(|t| (t, format!("use {spec}"))),
        "self" => resolve_rust_module_target(cur_dir, &rest, known_files)
            .map(|t| (t, format!("use {spec}"))),
        "super" => {
            // Inside `foo/bar.rs`, `super::` refers to sibling module `foo/*` (`cur_dir`).
            // Inside `foo/mod.rs`, `super::` refers to parent directory `parent_rel_dir(cur_dir)`.
            let super_base = match is_mod_root {
                true => parent_rel_dir(cur_dir),
                false => cur_dir.to_string(),
            };
            resolve_rust_module_target(&super_base, &rest, known_files)
                .or_else(|| {
                    let up = parent_rel_dir(cur_dir);
                    resolve_rust_module_target(&up, &rest, known_files)
                })
                .map(|t| (t, format!("use {spec}")))
        }
        other => {
            let target_src = manifests.rust_crates.get(other)?;
            let target = resolve_rust_module_target(target_src, &rest, known_files)
                .or_else(|| {
                    let lib = join_rel(target_src, "lib.rs");
                    known_files.contains(&lib).then_some(lib)
                })
                .or_else(|| {
                    let main = join_rel(target_src, "main.rs");
                    known_files.contains(&main).then_some(main)
                })?;
            Some((target, format!("use {spec}")))
        }
    }
}

fn resolve_rust_module_target(
    base_dir: &str,
    segments: &[&str],
    known_files: &BTreeSet<String>,
) -> Option<String> {
    // Walk deepest matching module path first (e.g. `sqlite::memories::foo` -> `sqlite/memories.rs`).
    let max_len = segments.len().min(4);
    for len in (1..=max_len).rev() {
        let joined = segments[..len].join("/");
        let as_file = join_rel(base_dir, &format!("{joined}.rs"));
        if known_files.contains(&as_file) {
            return Some(as_file);
        }
        let as_mod = join_rel(base_dir, &format!("{joined}/mod.rs"));
        if known_files.contains(&as_mod) {
            return Some(as_mod);
        }
    }
    None
}

fn rust_src_root_for_file(rel_path: &str) -> String {
    if let Some((prefix, _)) = rel_path.split_once("/src/") {
        return format!("{prefix}/src");
    }
    if rel_path.starts_with("src/") {
        return "src".to_string();
    }
    parent_rel_dir(rel_path)
}

// ─── TypeScript / JavaScript Token-Stream Import Extractor ───────────────────

fn extract_ts_js_imports(
    rel_path: &str,
    tokens: &[FlatToken],
    manifests: &WorkspaceManifests,
    known_files: &BTreeSet<String>,
) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let cur_dir = parent_rel_dir(rel_path);
    let mut i = 0usize;

    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == FlatTokenKind::Ident {
            match tok.text.as_str() {
                "import" | "export" => {
                    // Side-effect import: `import "./styles.css"`
                    if let Some(next) = tokens.get(i + 1)
                        && next.kind == FlatTokenKind::Literal
                        && let Some(spec) = unquote_string(&next.text)
                    {
                        if let Some(target) =
                            resolve_ts_js_spec(rel_path, &cur_dir, &spec, manifests, known_files)
                        {
                            out.push((target, spec, next.line));
                        }
                        i += 2;
                        continue;
                    }
                    // Dynamic import: `import("./lazy")`
                    if tok.text == "import"
                        && tokens.get(i + 1).is_some_and(|t| t.text == "(")
                        && let Some(lit) = tokens.get(i + 2)
                        && lit.kind == FlatTokenKind::Literal
                        && let Some(spec) = unquote_string(&lit.text)
                    {
                        if let Some(target) =
                            resolve_ts_js_spec(rel_path, &cur_dir, &spec, manifests, known_files)
                        {
                            out.push((target, spec, lit.line));
                        }
                        i += 3;
                        continue;
                    }
                }
                "from" => {
                    if let Some(lit) = tokens.get(i + 1)
                        && lit.kind == FlatTokenKind::Literal
                        && let Some(spec) = unquote_string(&lit.text)
                    {
                        if let Some(target) =
                            resolve_ts_js_spec(rel_path, &cur_dir, &spec, manifests, known_files)
                        {
                            out.push((target, spec, lit.line));
                        }
                        i += 2;
                        continue;
                    }
                }
                "require" => {
                    if tokens.get(i + 1).is_some_and(|t| t.text == "(")
                        && let Some(lit) = tokens.get(i + 2)
                        && lit.kind == FlatTokenKind::Literal
                        && let Some(spec) = unquote_string(&lit.text)
                    {
                        if let Some(target) =
                            resolve_ts_js_spec(rel_path, &cur_dir, &spec, manifests, known_files)
                        {
                            out.push((target, spec, lit.line));
                        }
                        i += 3;
                        continue;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    out
}

fn resolve_ts_js_spec(
    from_rel: &str,
    cur_dir: &str,
    spec: &str,
    manifests: &WorkspaceManifests,
    known_files: &BTreeSet<String>,
) -> Option<String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw_candidate = if trimmed.starts_with('.') {
        normalize_join_rel(cur_dir, trimmed)
    } else {
        let mut aliased: Option<String> = None;
        for (base_dir, alias_prefix, target_prefix) in &manifests.ts_aliases {
            let in_scope = base_dir.is_empty()
                || from_rel.starts_with(&format!("{base_dir}/"));
            if in_scope && let Some(rest) = trimmed.strip_prefix(alias_prefix.as_str()) {
                let sub = format!("{target_prefix}{rest}");
                aliased = Some(normalize_join_rel(base_dir, &sub));
                break;
            }
        }
        aliased?
    };

    const TS_JS_CANDIDATE_EXTS: &[&str] = &[
        "", ".ts", ".tsx", ".js", ".jsx", ".mts", ".mjs", "/index.ts", "/index.tsx", "/index.js",
        "/index.jsx",
    ];
    // Handle `.js` specifier pointing to `.ts`/`.tsx` in ESM TypeScript projects.
    let stem_without_js = raw_candidate
        .strip_suffix(".js")
        .or_else(|| raw_candidate.strip_suffix(".jsx"))
        .unwrap_or(&raw_candidate);
    for suffix in TS_JS_CANDIDATE_EXTS {
        let cand = format!("{raw_candidate}{suffix}");
        if known_files.contains(&cand) {
            return Some(cand);
        }
        if stem_without_js != raw_candidate {
            let ts_cand = format!("{stem_without_js}{suffix}");
            if known_files.contains(&ts_cand) {
                return Some(ts_cand);
            }
        }
    }
    None
}

// ─── Python Token-Stream Import Extractor ────────────────────────────────────

fn extract_python_imports(
    rel_path: &str,
    tokens: &[FlatToken],
    known_files: &BTreeSet<String>,
) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let cur_dir = parent_rel_dir(rel_path);
    let mut i = 0usize;

    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == FlatTokenKind::Ident && tok.text == "from" {
            let line = tok.line;
            let mut j = i + 1;
            let mut leading_dots = 0usize;
            while j < tokens.len() && tokens[j].text == "." {
                leading_dots += 1;
                j += 1;
            }
            let mut mod_parts: Vec<&str> = Vec::new();
            while j < tokens.len() && tokens[j].line == line && tokens[j].text != "import" {
                if tokens[j].kind == FlatTokenKind::Ident {
                    mod_parts.push(tokens[j].text.as_str());
                }
                j += 1;
            }
            let mut base = cur_dir.clone();
            if leading_dots > 1 {
                for _ in 1..leading_dots {
                    base = parent_rel_dir(&base);
                }
            }
            if !mod_parts.is_empty() {
                let search_base = match leading_dots > 0 {
                    true => base.as_str(),
                    false => "",
                };
                if let Some(target) = resolve_python_module(search_base, &mod_parts, known_files) {
                    out.push((target, format!("from {}", mod_parts.join(".")), line));
                }
            }
            i = j;
            continue;
        }
        if tok.kind == FlatTokenKind::Ident && tok.text == "import" {
            let line = tok.line;
            let mut j = i + 1;
            let mut mod_parts: Vec<&str> = Vec::new();
            while j < tokens.len() && tokens[j].line == line {
                match (tokens[j].kind, tokens[j].text.as_str()) {
                    (FlatTokenKind::Ident, "as") => {
                        j += 2;
                        continue;
                    }
                    (FlatTokenKind::Ident, seg) => mod_parts.push(seg),
                    (FlatTokenKind::Punct, ",") => {
                        if !mod_parts.is_empty()
                            && let Some(t) = resolve_python_module("", &mod_parts, known_files)
                        {
                            out.push((t, format!("import {}", mod_parts.join(".")), line));
                        }
                        mod_parts.clear();
                    }
                    _ => {}
                }
                j += 1;
            }
            if !mod_parts.is_empty()
                && let Some(t) = resolve_python_module("", &mod_parts, known_files)
            {
                out.push((t, format!("import {}", mod_parts.join(".")), line));
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

fn resolve_python_module(
    base_dir: &str,
    parts: &[&str],
    known_files: &BTreeSet<String>,
) -> Option<String> {
    let joined = parts.join("/");
    let as_file = join_rel(base_dir, &format!("{joined}.py"));
    if known_files.contains(&as_file) {
        return Some(as_file);
    }
    let as_pkg = join_rel(base_dir, &format!("{joined}/__init__.py"));
    if known_files.contains(&as_pkg) {
        return Some(as_pkg);
    }
    // Check under `src/` layout too (`src/<pkg>.py`).
    if base_dir.is_empty() {
        let src_file = format!("src/{joined}.py");
        if known_files.contains(&src_file) {
            return Some(src_file);
        }
        let src_pkg = format!("src/{joined}/__init__.py");
        if known_files.contains(&src_pkg) {
            return Some(src_pkg);
        }
    }
    None
}

// ─── Go Token-Stream Import Extractor ────────────────────────────────────────

fn extract_go_imports(
    _rel_path: &str,
    tokens: &[FlatToken],
    manifests: &WorkspaceManifests,
    go_dir_rep: &BTreeMap<String, String>,
) -> Vec<(String, String, usize)> {
    let Some(ref module_prefix) = manifests.go_module else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.kind == FlatTokenKind::Ident && tok.text == "import" {
            if let Some(next) = tokens.get(i + 1) {
                if next.kind == FlatTokenKind::OpenDelim && next.text == "(" {
                    let mut j = i + 2;
                    while j < tokens.len() && tokens[j].text != ")" {
                        if tokens[j].kind == FlatTokenKind::Literal
                            && let Some(spec) = unquote_string(&tokens[j].text)
                            && let Some(target) = resolve_go_import(&spec, module_prefix, go_dir_rep)
                        {
                            out.push((target, spec, tokens[j].line));
                        }
                        j += 1;
                    }
                    i = j.saturating_add(1);
                    continue;
                } else if next.kind == FlatTokenKind::Literal
                    && let Some(spec) = unquote_string(&next.text)
                {
                    if let Some(target) = resolve_go_import(&spec, module_prefix, go_dir_rep) {
                        out.push((target, spec, next.line));
                    }
                    i += 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn resolve_go_import(
    spec: &str,
    module_prefix: &str,
    go_dir_rep: &BTreeMap<String, String>,
) -> Option<String> {
    let sub = spec
        .strip_prefix(module_prefix)?
        .trim_start_matches('/');
    go_dir_rep.get(sub).cloned()
}

// ─── Path & String Helpers ───────────────────────────────────────────────────

fn unquote_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 2 {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let first = bytes[0];
    let last = bytes[bytes.len() - 1];
    if (first == b'"' && last == b'"')
        || (first == b'\'' && last == b'\'')
        || (first == b'`' && last == b'`')
    {
        return Some(trimmed[1..trimmed.len() - 1].to_string());
    }
    None
}

fn normalize_rel_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string()
}

fn parent_rel_dir(rel_path: &str) -> String {
    rel_path
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default()
}

fn join_rel(base: &str, sub: &str) -> String {
    let clean_sub = sub.trim_matches('/');
    match base.trim_matches('/').is_empty() {
        true => clean_sub.to_string(),
        false => format!("{}/{}", base.trim_matches('/'), clean_sub),
    }
}

fn normalize_join_rel(base: &str, rel: &str) -> String {
    let joined = match base.is_empty() {
        true => PathBuf::from(rel),
        false => PathBuf::from(base).join(rel),
    };
    let mut parts: Vec<String> = Vec::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(seg) => parts.push(seg.to_string_lossy().into_owned()),
            _ => {}
        }
    }
    parts.join("/")
}
