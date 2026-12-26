use crate::fs_tools::line_hash;
use crate::glob::CompiledGlob;
use crate::jail::{format_display_rel_path, resolve_readable_path_for_session};
use crate::trigram::{TrigramQueryPlan, query_trigram_candidates};
use async_trait::async_trait;
use grep_regex::RegexMatcherBuilder;
use grep_searcher::sinks::UTF8;
use grep_searcher::{BinaryDetection, SearcherBuilder};
use ignore::WalkBuilder;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    CODE_SEARCH_DEFAULT_MAX_RESULTS, CODE_SEARCH_HOME_SKIP_DIRS, CODE_SEARCH_MAX_CONTEXT_LINES,
    CODE_SEARCH_MAX_RESULTS_CAP, CODE_SEARCH_MAX_SCAN_FILES, CODE_SEARCH_MAX_SCAN_SECS,
    DEFAULT_SEARCH_MAX_FILE_BYTES, DEFAULT_SEARCH_SKIP_DIRS, Result, RiskLevel, TOOL_CODE_SEARCH,
    Tool, ToolConcurrency, ToolContext, ToolOutput, ToolSet, ToolSpec, ZenkoError,
};

fn is_home_directory(path: &std::path::Path) -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return false;
    };
    let home_path = std::path::PathBuf::from(home);
    let canon_home = std::fs::canonicalize(&home_path).unwrap_or(home_path);
    let canon_root = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canon_root == canon_home
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchOutputMode {
    Matches,
    FilesOnly,
    Count,
}

impl SearchOutputMode {
    fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "files_only" | "files" => Self::FilesOnly,
            "count" | "counts" => Self::Count,
            _ => Self::Matches,
        }
    }
}

pub struct CodeSearchTool;

#[async_trait]
impl Tool for CodeSearchTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CodeIntel
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_CODE_SEARCH.into(),
            description: "Fast `.gitignore`-aware regex/literal search across workspace or `hub:` files.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "path": { "type": "string" },
                    "file_glob": { "type": "string" },
                    "fixed_strings": { "type": "boolean" },
                    "output_mode": { "type": "string", "enum": ["matches", "files_only", "count"] },
                    "context_lines": { "type": "integer" },
                    "with_hashes": { "type": "boolean" },
                    "max_results": { "type": "integer" }
                },
                "required": ["pattern"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let pattern = args
            .get("pattern")
            .or_else(|| args.get("query"))
            .or_else(|| args.get("regex"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ZenkoError::Tool("missing `pattern`".into()))?
            .to_string();
        let req_path = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let root = resolve_readable_path_for_session(
            &ctx.workspace_dir,
            &ctx.hub_dir,
            &ctx.data_dir,
            &ctx.session_id,
            req_path,
            true,
        )?;
        let ws_root = ctx
            .workspace_dir
            .canonicalize()
            .unwrap_or_else(|_| ctx.workspace_dir.clone());
        let hub_root = ctx
            .hub_dir
            .canonicalize()
            .unwrap_or_else(|_| ctx.hub_dir.clone());
        let compiled_glob = args
            .get("file_glob")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(CompiledGlob::compile);
        let fixed_strings = args
            .get("fixed_strings")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let output_mode = args
            .get("output_mode")
            .and_then(Value::as_str)
            .map(SearchOutputMode::from_str_loose)
            .unwrap_or(SearchOutputMode::Matches);
        let context_lines = args
            .get("context_lines")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(CODE_SEARCH_MAX_CONTEXT_LINES as u64) as usize;
        let with_hashes = args
            .get("with_hashes")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let max_results = args
            .get("max_results")
            .and_then(Value::as_u64)
            .unwrap_or(CODE_SEARCH_DEFAULT_MAX_RESULTS as u64)
            .clamp(1, CODE_SEARCH_MAX_RESULTS_CAP as u64) as usize;

        let output = tokio::task::spawn_blocking(move || -> Result<String> {
            let matcher = RegexMatcherBuilder::new()
                .case_smart(true)
                .fixed_strings(fixed_strings)
                .build(&pattern)
                .map_err(|e| {
                    ZenkoError::Tool(format!(
                        "invalid search pattern: {e} (hint: pass `fixed_strings: true` for exact literal text)"
                    ))
                })?;

            let mut searcher = SearcherBuilder::new()
                .binary_detection(BinaryDetection::quit(b'\x00'))
                .build();
            let mut rows = Vec::new();
            let mut match_lines_emitted = 0usize;
            let scan_started = std::time::Instant::now();
            let mut scanned_files = 0usize;
            let mut scan_truncated_reason: Option<&'static str> = None;

            let candidate_iter: Box<dyn Iterator<Item = std::path::PathBuf>> =
                match query_trigram_candidates(&root, &pattern, fixed_strings) {
                    TrigramQueryPlan::Candidates(paths) => Box::new(paths.into_iter()),
                    TrigramQueryPlan::FullScan => {
                        let skip_home_heavy = is_home_directory(&root);
                        let mut walker = WalkBuilder::new(&root);
                        walker
                            .hidden(true)
                            .require_git(false)
                            .max_filesize(Some(DEFAULT_SEARCH_MAX_FILE_BYTES))
                            .filter_entry(move |dent| {
                                if dent.depth() == 0 {
                                    return true;
                                }
                                let is_dir = dent.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                                match is_dir {
                                    false => true,
                                    true => {
                                        let name = dent.file_name().to_str().unwrap_or("");
                                        if DEFAULT_SEARCH_SKIP_DIRS.contains(&name) {
                                            return false;
                                        }
                                        !(skip_home_heavy
                                            && dent.depth() == 1
                                            && CODE_SEARCH_HOME_SKIP_DIRS.contains(&name))
                                    }
                                }
                            });
                        Box::new(
                            walker
                                .build()
                                .flatten()
                                .filter(|d| d.file_type().map(|ft| ft.is_file()).unwrap_or(false))
                                .map(|d| d.into_path()),
                        )
                    }
                };

            for file_path_buf in candidate_iter {
                if cancel.is_cancelled() {
                    return Err(ZenkoError::Cancelled);
                }
                scanned_files += 1;
                if scanned_files > CODE_SEARCH_MAX_SCAN_FILES {
                    scan_truncated_reason = Some("max scan file budget reached");
                    break;
                }
                if scanned_files.is_multiple_of(256)
                    && scan_started.elapsed().as_secs() >= CODE_SEARCH_MAX_SCAN_SECS
                {
                    scan_truncated_reason = Some("max scan time budget reached");
                    break;
                }
                let file_path = file_path_buf.as_path();
                let stripped = file_path
                    .strip_prefix(&root)
                    .or_else(|_| file_path.strip_prefix(&ws_root))
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .filter(|s| !s.is_empty());
                let rel_for_glob = stripped.unwrap_or_else(|| {
                    file_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| file_path.to_string_lossy().replace('\\', "/"))
                });
                if let Some(ref g) = compiled_glob
                    && !g.matches(&rel_for_glob)
                {
                    continue;
                }

                let display_rel =
                    format_display_rel_path(file_path, &ws_root, &hub_root, &rel_for_glob);

                match output_mode {
                    SearchOutputMode::FilesOnly => {
                        let mut found = false;
                        let _ = searcher.search_path(
                            &matcher,
                            file_path,
                            UTF8(|_, _| {
                                found = true;
                                Ok(false)
                            }),
                        );
                        if found {
                            rows.push(display_rel);
                        }
                    }
                    SearchOutputMode::Count => {
                        let mut file_hits = 0usize;
                        let _ = searcher.search_path(
                            &matcher,
                            file_path,
                            UTF8(|_, _| {
                                file_hits += 1;
                                Ok(true)
                            }),
                        );
                        if file_hits > 0 {
                            rows.push(format!("{display_rel}: {file_hits}"));
                        }
                    }
                    SearchOutputMode::Matches if context_lines == 0 => {
                        let mut file_rows: Vec<String> = Vec::new();
                        let remaining = max_results.saturating_sub(match_lines_emitted);
                        let _ = searcher.search_path(
                            &matcher,
                            file_path,
                            UTF8(|line_num, line| {
                                if file_rows.len() >= remaining {
                                    return Ok(false);
                                }
                                let clean = line.trim_end_matches(['\r', '\n']);
                                let formatted = match with_hashes {
                                    true => {
                                        let h = line_hash(clean);
                                        format!("  {line_num}:{h}| {clean}")
                                    }
                                    false => format!("  {line_num}: {clean}"),
                                };
                                file_rows.push(formatted);
                                Ok(true)
                            }),
                        );
                        if !file_rows.is_empty() {
                            match_lines_emitted += file_rows.len();
                            rows.push(format!("{display_rel}:"));
                            rows.extend(file_rows);
                        }
                    }
                    SearchOutputMode::Matches => {
                        let remaining = max_results.saturating_sub(match_lines_emitted);
                        let mut hit_lines: Vec<usize> = Vec::new();
                        let _ = searcher.search_path(
                            &matcher,
                            file_path,
                            UTF8(|line_num, _| {
                                if hit_lines.len() >= remaining {
                                    return Ok(false);
                                }
                                hit_lines.push(line_num as usize);
                                Ok(true)
                            }),
                        );
                        if !hit_lines.is_empty()
                            && let Ok(raw_text) = std::fs::read_to_string(file_path)
                        {
                            let all_lines: Vec<&str> = raw_text.lines().collect();
                            let mut file_rows: Vec<String> = Vec::new();
                            let mut emitted_up_to = 0usize;
                            for hit in hit_lines {
                                if match_lines_emitted >= max_results {
                                    break;
                                }
                                let lo = hit.saturating_sub(context_lines).max(1);
                                let hi = hit.saturating_add(context_lines).min(all_lines.len());
                                if emitted_up_to > 0 && lo > emitted_up_to + 1 {
                                    file_rows.push("  --".to_string());
                                }
                                let start = lo.max(emitted_up_to + 1);
                                for ln in start..=hi {
                                    if match_lines_emitted >= max_results {
                                        break;
                                    }
                                    let text = all_lines.get(ln - 1).copied().unwrap_or("");
                                    let sep = match ln == hit {
                                        true => ':',
                                        false => '-',
                                    };
                                    let row = match with_hashes {
                                        true => format!(
                                            "  {ln}{sep}{}| {text}",
                                            line_hash(text)
                                        ),
                                        false => format!("  {ln}{sep} {text}"),
                                    };
                                    file_rows.push(row);
                                    match_lines_emitted += 1;
                                    emitted_up_to = ln;
                                }
                            }
                            if !file_rows.is_empty() {
                                rows.push(format!("{display_rel}:"));
                                rows.extend(file_rows);
                            }
                        }
                    }
                }

                let reached_limit = match output_mode {
                    SearchOutputMode::Matches => match_lines_emitted >= max_results,
                    SearchOutputMode::FilesOnly | SearchOutputMode::Count => {
                        rows.len() >= max_results
                    }
                };
                if reached_limit {
                    break;
                }
            }

            match (rows.is_empty(), scan_truncated_reason) {
                (true, Some(reason)) => Ok(format!(
                    "No matches found within bounded scan ({scanned_files} files, {reason}; pass a narrower `path` subdirectory or `file_glob`)."
                )),
                (true, None) => Ok("No matches found.".to_string()),
                (false, Some(reason)) => {
                    rows.push(format!(
                        "[search bounded after {scanned_files} files ({reason}); pass a narrower `path` subdirectory or `file_glob` for exhaustive results]"
                    ));
                    Ok(rows.join("\n"))
                }
                (false, None) => Ok(rows.join("\n")),
            }
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("search join error: {e}")))??;

        Ok(ToolOutput::ok(output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::sync::Notify;

    #[tokio::test]
    async fn code_search_supports_glob_fixed_strings_modes_and_hashes() {
        let dir = std::env::temp_dir().join(format!("zenko_search_v2_{}", zenko_core::new_id()));
        std::fs::create_dir_all(dir.join("src")).expect("src");
        std::fs::write(
            dir.join("src/a.rs"),
            "fn alpha() {\n    let v: Vec<String> = Vec::new();\n    println!(\"{v:?}\");\n}\n",
        )
        .expect("a.rs");
        std::fs::write(dir.join("src/b.txt"), "Vec<String> here too\n").expect("b.txt");

        let ctx = ToolContext {
            session_id: "s1".into(),
            workspace_dir: dir.clone(),
            data_dir: dir.clone(),
            hub_dir: dir.clone(),
            shell_timeout_secs: 10,
            auto_background_after_secs: 0,
            max_output_bytes: 16_384,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        };

        let rs_only = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "pattern": "Vec<String>",
                    "fixed_strings": true,
                    "file_glob": "**/*.rs",
                    "with_hashes": true,
                    "context_lines": 1
                }),
                CancellationToken::new(),
            )
            .await
            .expect("search rs");
        assert!(!rs_only.is_error);
        assert!(rs_only.content.contains("src/a.rs:\n"), "out={}", rs_only.content);
        assert!(rs_only.content.contains("  2:"), "out={}", rs_only.content);
        assert!(rs_only.content.contains("|     let v: Vec<String>"));
        assert_eq!(rs_only.content.matches("src/a.rs").count(), 1);
        assert!(!rs_only.content.contains("src/b.txt"));

        // Lossless file-grouped output emits the file path once across multiple matches in the same file
        std::fs::write(
            dir.join("src/multi.rs"),
            "let a = Vec<String>::new();\nlet b = 1;\nlet c = Vec<String>::new();\nlet d = Vec<String>::new();\n",
        )
        .expect("multi.rs");
        let grouped = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "pattern": "Vec<String>",
                    "fixed_strings": true,
                    "file_glob": "**/multi.rs",
                    "with_hashes": true
                }),
                CancellationToken::new(),
            )
            .await
            .expect("grouped");
        assert_eq!(grouped.content.matches("src/multi.rs").count(), 1);
        assert!(grouped.content.contains("  1:"));
        assert!(grouped.content.contains("  3:"));
        assert!(grouped.content.contains("  4:"));

        let files_only = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "pattern": "Vec<String>",
                    "fixed_strings": true,
                    "output_mode": "files_only"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("files_only");
        assert!(files_only.content.contains("src/a.rs"));
        assert!(files_only.content.contains("src/b.txt"));

        let counts = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "pattern": "Vec<String>",
                    "fixed_strings": true,
                    "output_mode": "count"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("count");
        assert!(counts.content.contains("src/a.rs: 1"));

        // Common LLM argument aliases (`query` / `regex`) resolve seamlessly to `pattern`
        let via_query = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "query": "Vec<String>",
                    "fixed_strings": true,
                    "output_mode": "files_only"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("query alias");
        assert!(!via_query.is_error);
        assert!(via_query.content.contains("src/a.rs"));

        let via_regex = CodeSearchTool
            .execute(
                &ctx,
                json!({
                    "regex": "fn alpha",
                    "output_mode": "files_only"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("regex alias");
        assert!(!via_regex.is_error);
        assert!(via_regex.content.contains("src/a.rs"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
