//! Built-In Zero-Subprocess Native Rust Quality-Gate Hooks & Hook Profile Engine.
//!
//! Governed by `PolicyConfig.hook_profile` (`minimal` | `standard` | `strict`, overridable at
//! runtime via `ZENKO_HOOK_PROFILE`) and `disabled_hooks` (`ZENKO_DISABLED_HOOKS`):
//! - `pre_tool.secret_leak_guard` (`Minimal+`, blocking): Blocks writing live Vault secrets,
//!   PEM private keys, or raw API credentials into workspace files before disk mutation.
//! - `post_edit.conflict_and_hygiene` (`Standard+`, inline): Sub-millisecond byte scan of newly
//!   added diff lines for merge conflict markers, Trojan Source Unicode Bidi chars, and stray
//!   debug prints (`dbg!`, `console.log`, `pdb.set_trace`, `breakpoint()`).
//! - `stop.diff_hygiene` (`Standard+`, single bounded nudge): Scans `git diff --unified=0` before
//!   turn completion when workspace files were modified so stray markers are cleaned before finish.
//! - `post_edit.stack_check` (`Strict`, debounced): Runs fast stack verification (`cargo check`,
//!   `tsc --noEmit`, `go vet`, `ruff check`) when warm LSP diagnostics are not already attached.
//!
//! Zero Node.js, zero regex, zero `.unwrap()` in production paths, zero raw secret leakage.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::process::Command;
use zenko_core::{
    AUDIT_PRIVATE_KEY_MARKERS, AUDIT_TROJAN_BIDI_CHARS, BUILTIN_HOOK_POST_EDIT_HYGIENE,
    BUILTIN_HOOK_POST_EDIT_STACK_CHECK, BUILTIN_HOOK_REGISTRY, BUILTIN_HOOK_SECRET_GUARD,
    BUILTIN_HOOK_STOP_DIFF_HYGIENE, BuiltinHookRuntimeStatus, CODEX_PATCH_ADD_FILE,
    CODEX_PATCH_UPDATE_FILE, HOOK_CONFLICT_MARKERS, HOOK_DEBUG_MARKERS,
    HOOK_STACK_CHECK_DEBOUNCE_SECS, HOOK_STACK_CHECK_MAX_LINES, HOOK_STACK_CHECK_SPECS,
    HOOK_STACK_CHECK_TIMEOUT_SECS, HOOK_STOP_DIFF_MAX_ISSUES, HOOK_STOP_DIFF_TIMEOUT_SECS,
    HOOK_TEST_PATH_SEGMENTS, HUB_PATH_PREFIX, HookProfile, HookProfileStatus, PolicyConfig,
    SAFE_SHELL_ENV_KEYS, SCRIPT_BLOCKS_DIR_NAME, SECRET_TOKEN_PREFIXES, ScriptBlockAction,
    TOOL_APPLY_PATCH, TOOL_CODE_REFACTOR, TOOL_HASH_EDIT, TOOL_SCRIPT_BLOCK, TOOL_WRITE_FILE,
    TOOL_ZPOWERS, UNIFIED_DIFF_NEW_B_PREFIX, UNIFIED_DIFF_NEW_PREFIX, ZenkoConfig,
};

fn stack_check_debounce_map() -> &'static Mutex<HashMap<PathBuf, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Computes live effective status of the active Hook Profile and every built-in quality-gate hook.
pub fn build_hook_profile_status(cfg: &ZenkoConfig) -> HookProfileStatus {
    let (effective, env_override) = cfg.policy.effective_hook_profile();
    let env_disabled = PolicyConfig::env_disabled_hooks();
    let builtin_hooks = BUILTIN_HOOK_REGISTRY
        .iter()
        .map(|desc| {
            let disabled = cfg
                .policy
                .disabled_hooks
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(desc.id))
                || env_disabled.iter().any(|d| d == desc.id);
            let active = !disabled && effective.allows(desc.min_profile);
            BuiltinHookRuntimeStatus {
                id: desc.id.to_string(),
                event: desc.event.to_string(),
                min_profile: desc.min_profile,
                blocking: desc.blocking,
                active,
                disabled,
                label: desc.label.to_string(),
                description: desc.description.to_string(),
            }
        })
        .collect();

    HookProfileStatus {
        configured_profile: cfg.policy.hook_profile,
        effective_profile: effective,
        env_profile_override: env_override,
        disabled_hooks: cfg.policy.disabled_hooks.clone(),
        env_disabled_hooks: env_disabled,
        builtin_hooks,
        custom_hooks_count: cfg.hooks.len(),
    }
}

fn is_test_or_example_path(path: &str) -> bool {
    let norm = path.replace('\\', "/").to_ascii_lowercase();
    let padded = format!("/{norm}");
    HOOK_TEST_PATH_SEGMENTS
        .iter()
        .any(|seg| padded.contains(seg))
        || norm.ends_with(".example")
        || norm.ends_with(".sample")
        || norm.ends_with(".md")
}

fn is_comment_line(trimmed: &str) -> bool {
    trimmed.starts_with("//")
        || trimmed.starts_with('#')
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("--")
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':')
}

fn token_len_from(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && is_token_byte(bytes[end]) {
        end += 1;
    }
    end.saturating_sub(start)
}

fn line_looks_like_placeholder(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("example")
        || lower.contains("placeholder")
        || lower.contains("dummy")
        || lower.contains("fake")
        || lower.contains("mock")
        || lower.contains("redacted")
        || lower.contains("xxxx")
        || lower.contains("1234567890")
        || lower.contains("your_api_key")
        || lower.contains("changeme")
}

fn detect_raw_secret_prefix_on_line(line: &str) -> Option<&'static str> {
    if line_looks_like_placeholder(line) {
        return None;
    }
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let at_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if at_boundary {
            let rest = &bytes[i..];
            for pref in SECRET_TOKEN_PREFIXES {
                if rest.starts_with(pref.as_bytes())
                    && token_len_from(bytes, i) >= pref.len() + 10
                {
                    return Some(*pref);
                }
            }
        }
        i += 1;
    }
    None
}

/// Collects written text segments from a structured `apply_patch` item (`content`, `new_text`, or `edits[]`).
fn collect_structured_patch_item(item: &Value, out: &mut Vec<(String, String)>) {
    let path = item
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut joined = String::new();
    for key in ["content", "new_text"] {
        if let Some(s) = item.get(key).and_then(Value::as_str)
            && !s.is_empty()
        {
            joined.push_str(s);
            joined.push('\n');
        }
    }
    if let Some(arr) = item.get("edits").and_then(Value::as_array) {
        for edit in arr {
            if let Some(s) = edit
                .get("new_text")
                .or_else(|| edit.get("replacement"))
                .or_else(|| edit.get("content"))
                .and_then(Value::as_str)
                && !s.is_empty()
            {
                joined.push_str(s);
                joined.push('\n');
            }
        }
    }
    if !joined.is_empty() {
        out.push((path, joined));
    }
}

/// Extracts `(path, added_lines_text)` pairs from mutating file-tool arguments without regex.
fn extract_written_segments(tool_name: &str, args: &Value) -> Vec<(String, String)> {
    match tool_name {
        TOOL_WRITE_FILE => {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            match content.is_empty() {
                true => Vec::new(),
                false => vec![(path, content)],
            }
        }
        TOOL_HASH_EDIT => {
            let mut out = Vec::new();
            collect_structured_patch_item(args, &mut out);
            out
        }
        TOOL_APPLY_PATCH => {
            let mut out: Vec<(String, String)> = Vec::new();
            // 1. Unified / Codex text patch (`patch` or `input`)
            if let Some(patch) = args
                .get("patch")
                .or_else(|| args.get("input"))
                .and_then(Value::as_str)
                && !patch.is_empty()
            {
                let mut cur_path = String::new();
                let mut cur_buf = String::new();
                for line in patch.lines() {
                    if let Some(p) = line
                        .strip_prefix(CODEX_PATCH_UPDATE_FILE)
                        .or_else(|| line.strip_prefix(CODEX_PATCH_ADD_FILE))
                        .or_else(|| line.strip_prefix(UNIFIED_DIFF_NEW_B_PREFIX))
                        .or_else(|| line.strip_prefix(UNIFIED_DIFF_NEW_PREFIX))
                    {
                        if !cur_buf.is_empty() {
                            out.push((cur_path.clone(), std::mem::take(&mut cur_buf)));
                        }
                        cur_path = p.trim().to_string();
                        continue;
                    }
                    if let Some(added) = line.strip_prefix('+')
                        && !line.starts_with("+++")
                    {
                        cur_buf.push_str(added);
                        cur_buf.push('\n');
                    }
                }
                if !cur_buf.is_empty() {
                    out.push((cur_path, cur_buf));
                }
            }
            // 2. Single-file structured edit (`path` + `new_text` / `edits[]`)
            collect_structured_patch_item(args, &mut out);
            // 3. Multi-file atomic transaction (`files[]`)
            if let Some(files) = args.get("files").and_then(Value::as_array) {
                for item in files {
                    collect_structured_patch_item(item, &mut out);
                }
            }
            out
        }
        TOOL_ZPOWERS => {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if !matches!(
                action.as_str(),
                "write_spec"
                    | "write_plan"
                    | "write_walkthrough"
                    | "log_debug"
                    | "record_review"
            ) {
                return Vec::new();
            }
            let mut joined = String::new();
            for key in [
                "title",
                "content",
                "summary",
                "hypothesis",
                "evidence",
                "notes",
                "next_steps",
            ] {
                if let Some(s) = args.get(key).and_then(Value::as_str)
                    && !s.is_empty()
                {
                    joined.push_str(s);
                    joined.push('\n');
                }
            }
            if let Some(arr) = args.get("next_steps").and_then(Value::as_array) {
                for item in arr {
                    if let Some(s) = item.as_str()
                        && !s.is_empty()
                    {
                        joined.push_str(s);
                        joined.push('\n');
                    }
                }
            }
            match joined.is_empty() {
                true => Vec::new(),
                false => vec![(format!(".zenko/sessions/zpowers/{action}"), joined)],
            }
        }
        TOOL_SCRIPT_BLOCK => {
            let is_save = args
                .get("action")
                .and_then(Value::as_str)
                .and_then(ScriptBlockAction::parse)
                == Some(ScriptBlockAction::Save);
            if !is_save {
                return Vec::new();
            }
            let script = args.get("script").and_then(Value::as_str).unwrap_or("");
            match script.is_empty() {
                true => Vec::new(),
                false => {
                    let name = args.get("name").and_then(Value::as_str).unwrap_or("block");
                    vec![(
                        format!("{HUB_PATH_PREFIX}{SCRIPT_BLOCKS_DIR_NAME}/{name}"),
                        script.to_string(),
                    )]
                }
            }
        }
        _ => Vec::new(),
    }
}

/// Built-in Hook #1 (`pre_tool.secret_leak_guard`, `Minimal+`, blocking):
/// Prevents writing active Vault secrets, PEM private keys, or raw API tokens to workspace files.
pub fn check_pre_tool_secret_guard(
    policy: &PolicyConfig,
    tool_name: &str,
    args: &Value,
    known_vault_secrets: &[String],
) -> Option<String> {
    if !policy.is_hook_active(BUILTIN_HOOK_SECRET_GUARD, HookProfile::Minimal) {
        return None;
    }
    let segments = extract_written_segments(tool_name, args);
    if segments.is_empty() {
        return None;
    }

    for (path, text) in &segments {
        // 1. Live Vault secrets are ALWAYS blocked unconditionally (never reveal secret value).
        for secret in known_vault_secrets {
            let trimmed = secret.trim();
            if trimmed.len() >= 10 && text.contains(trimmed) {
                return Some(format!(
                    "[{BUILTIN_HOOK_SECRET_GUARD}] Blocked `{tool_name}` write to `{path}`: payload contains an active SecretVault credential. Reference the Vault key or environment variable instead."
                ));
            }
        }

        let is_test_file = is_test_or_example_path(path);
        let mut in_cfg_test = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("#[cfg(test)]") {
                in_cfg_test = true;
            }
            if is_test_file || in_cfg_test {
                continue;
            }
            for pem in AUDIT_PRIVATE_KEY_MARKERS {
                if line.contains(pem) {
                    return Some(format!(
                        "[{BUILTIN_HOOK_SECRET_GUARD}] Blocked `{tool_name}` write to `{path}`: payload contains a raw private key PEM block. Store keys outside the repo or in SecretVault."
                    ));
                }
            }
            if let Some(prefix) = detect_raw_secret_prefix_on_line(line) {
                return Some(format!(
                    "[{BUILTIN_HOOK_SECRET_GUARD}] Blocked `{tool_name}` write to `{path}`: payload contains a raw secret literal (`{prefix}...`). Use SecretVault or an environment variable instead."
                ));
            }
        }
    }

    None
}

fn scan_added_lines_for_hygiene(path: &str, text: &str, max_issues: usize) -> Vec<String> {
    let mut issues: Vec<String> = Vec::new();
    let is_test = is_test_or_example_path(path);
    let mut in_cfg_test = false;

    for (idx, line) in text.lines().enumerate() {
        if issues.len() >= max_issues {
            break;
        }
        let line_no = idx + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("#[cfg(test)]") {
            in_cfg_test = true;
        }

        if HOOK_CONFLICT_MARKERS
            .iter()
            .any(|m| trimmed.starts_with(m))
        {
            issues.push(format!(
                "{path} (added line {line_no}): unresolved git merge conflict marker"
            ));
            continue;
        }

        if line.chars().any(|ch| AUDIT_TROJAN_BIDI_CHARS.contains(&ch)) {
            issues.push(format!(
                "{path} (added line {line_no}): hidden Trojan Source Unicode Bidi control char"
            ));
            continue;
        }

        if !is_test && !in_cfg_test && !is_comment_line(trimmed) {
            if let Some((_, label)) = HOOK_DEBUG_MARKERS
                .iter()
                .find(|(marker, _)| line.contains(marker))
            {
                issues.push(format!(
                    "{path} (added line {line_no}): stray debug marker ({label})"
                ));
            }
        }
    }

    issues
}

/// Built-in Hook #2 (`post_edit.conflict_and_hygiene`, `Standard+`, inline advisory):
/// Zero-subprocess sub-millisecond scan of newly added diff lines immediately after a file mutation.
pub fn scan_post_edit_hygiene(
    policy: &PolicyConfig,
    tool_name: &str,
    args: &Value,
    diff: Option<&str>,
) -> Option<String> {
    if !policy.is_hook_active(BUILTIN_HOOK_POST_EDIT_HYGIENE, HookProfile::Standard) {
        return None;
    }
    if !matches!(
        tool_name,
        TOOL_WRITE_FILE | TOOL_HASH_EDIT | TOOL_APPLY_PATCH | TOOL_CODE_REFACTOR
    ) {
        return None;
    }

    let mut findings: Vec<String> = Vec::new();

    if let Some(raw_diff) = diff
        && !raw_diff.is_empty()
    {
        let mut cur_path = args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("edited-file")
            .to_string();
        let mut added_buf = String::new();
        for line in raw_diff.lines() {
            if let Some(p) = line.strip_prefix("+++ b/").or_else(|| line.strip_prefix("+++ ")) {
                if !added_buf.is_empty() {
                    findings.extend(scan_added_lines_for_hygiene(
                        &cur_path,
                        &added_buf,
                        6usize.saturating_sub(findings.len()),
                    ));
                    added_buf.clear();
                }
                cur_path = p.trim().to_string();
                continue;
            }
            if let Some(added) = line.strip_prefix('+')
                && !line.starts_with("+++")
            {
                added_buf.push_str(added);
                added_buf.push('\n');
            }
        }
        if !added_buf.is_empty() && findings.len() < 6 {
            findings.extend(scan_added_lines_for_hygiene(
                &cur_path,
                &added_buf,
                6usize.saturating_sub(findings.len()),
            ));
        }
    } else {
        for (path, text) in extract_written_segments(tool_name, args) {
            if findings.len() >= 6 {
                break;
            }
            let label = match path.is_empty() {
                true => "edited-file",
                false => path.as_str(),
            };
            findings.extend(scan_added_lines_for_hygiene(
                label,
                &text,
                6usize.saturating_sub(findings.len()),
            ));
        }
    }

    if findings.is_empty() {
        return None;
    }

    let bullets: Vec<String> = findings.into_iter().map(|f| format!("- {f}")).collect();
    Some(format!(
        "\n\n<quality_gate hook=\"{BUILTIN_HOOK_POST_EDIT_HYGIENE}\">\n\
         Detected hygiene issues in newly added lines:\n{}\n\
         Clean these up before finishing.\n\
         </quality_gate>",
        bullets.join("\n")
    ))
}

/// Built-in Hook #3 (`stop.diff_hygiene`, `Standard+`, single turn-end nudge):
/// Inspects workspace `git diff --unified=0` before turn completion when files were mutated.
pub async fn run_stop_diff_hygiene(policy: &PolicyConfig, workspace: &Path) -> Option<String> {
    if !policy.is_hook_active(BUILTIN_HOOK_STOP_DIFF_HYGIENE, HookProfile::Standard) {
        return None;
    }
    if !workspace.join(".git").exists() {
        return None;
    }

    let mut cmd = Command::new("git");
    cmd.args(["diff", "--unified=0", "--no-color"])
        .current_dir(workspace)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for key in SAFE_SHELL_ENV_KEYS {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }

    let output = tokio::time::timeout(
        Duration::from_secs(HOOK_STOP_DIFF_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let diff = String::from_utf8_lossy(&output.stdout);
    if diff.trim().is_empty() {
        return None;
    }

    let mut findings: Vec<String> = Vec::new();
    let mut cur_path = String::new();
    let mut cur_buf = String::new();

    for line in diff.lines() {
        if let Some(p) = line.strip_prefix("+++ b/") {
            if !cur_buf.is_empty() && findings.len() < HOOK_STOP_DIFF_MAX_ISSUES {
                findings.extend(scan_added_lines_for_hygiene(
                    &cur_path,
                    &cur_buf,
                    HOOK_STOP_DIFF_MAX_ISSUES.saturating_sub(findings.len()),
                ));
                cur_buf.clear();
            }
            cur_path = p.trim().to_string();
            continue;
        }
        if let Some(added) = line.strip_prefix('+')
            && !line.starts_with("+++")
        {
            cur_buf.push_str(added);
            cur_buf.push('\n');
        }
    }
    if !cur_buf.is_empty() && findings.len() < HOOK_STOP_DIFF_MAX_ISSUES {
        findings.extend(scan_added_lines_for_hygiene(
            &cur_path,
            &cur_buf,
            HOOK_STOP_DIFF_MAX_ISSUES.saturating_sub(findings.len()),
        ));
    }

    if findings.is_empty() {
        return None;
    }

    let bullets: Vec<String> = findings.into_iter().map(|f| format!("- {f}")).collect();
    Some(format!(
        "<orchestrator_hint type=\"stop_diff_hygiene\" hook=\"{BUILTIN_HOOK_STOP_DIFF_HYGIENE}\">\n\
         Before finalizing, Zenko's diff hygiene gate detected residual issues in your working tree diff:\n{}\n\
         Inspect and remove accidental conflict markers, Unicode Bidi chars, or stray debug prints (or explain briefly if intentional).\n\
         </orchestrator_hint>",
        bullets.join("\n")
    ))
}

/// Resolve the Rust stack-check binary: prefer `forge` (0xtlt/forge) when installed
/// unless `ZENKO_CARGO_DRIVER=cargo`, falling back cleanly to `cargo`.
fn resolve_stack_check_bin(default_bin: &str) -> std::path::PathBuf {
    if default_bin != "cargo" {
        return std::path::PathBuf::from(default_bin);
    }
    if std::env::var("ZENKO_CARGO_DRIVER")
        .map(|v| v.eq_ignore_ascii_case("cargo"))
        .unwrap_or(false)
    {
        return std::path::PathBuf::from(default_bin);
    }
    if let Ok(forge_home) = std::env::var("FORGE_HOME") {
        let candidate = std::path::PathBuf::from(forge_home).join("bin").join("forge");
        if candidate.is_file() {
            return candidate;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let candidate = std::path::PathBuf::from(home)
            .join(".forge")
            .join("bin")
            .join("forge");
        if candidate.is_file() {
            return candidate;
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("forge");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    std::path::PathBuf::from(default_bin)
}

/// Built-in Hook #4 (`post_edit.stack_check`, `Strict` only, debounced):
/// Runs a bounded fast stack check (`forge/cargo check` / `tsc --noEmit` / `go vet` / `ruff check`)
/// when warm LSP diagnostics aren't already attached and the workspace debounce window has elapsed.
pub async fn run_post_edit_stack_check(
    policy: &PolicyConfig,
    workspace: &Path,
    touched_paths: &[String],
    already_has_lsp_diag: bool,
) -> Option<String> {
    if already_has_lsp_diag
        || touched_paths.is_empty()
        || !policy.is_hook_active(BUILTIN_HOOK_POST_EDIT_STACK_CHECK, HookProfile::Strict)
    {
        return None;
    }

    // Match touched file extension + workspace manifest via declarative HOOK_STACK_CHECK_SPECS table.
    let matched_spec = HOOK_STACK_CHECK_SPECS.iter().find(|(manifest, _, exts, _)| {
        workspace.join(manifest).is_file()
            && touched_paths.iter().any(|p| {
                let lower = p.to_ascii_lowercase();
                exts.iter().any(|ext| lower.ends_with(ext))
            })
    })?;

    let (_, base_label, _, argv) = *matched_spec;
    let (default_bin, args) = argv.split_first()?;
    let resolved_bin = resolve_stack_check_bin(default_bin);
    let label = if *default_bin == "cargo"
        && resolved_bin
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "forge")
    {
        "forge check"
    } else {
        base_label
    };

    // Debounce per workspace so burst multi-file edits don't spawn redundant checks.
    {
        let key = workspace.to_path_buf();
        let Ok(mut guard) = stack_check_debounce_map().lock() else {
            return None;
        };
        let now = Instant::now();
        if let Some(prev) = guard.get(&key)
            && now.duration_since(*prev).as_secs() < HOOK_STACK_CHECK_DEBOUNCE_SECS
        {
            return None;
        }
        guard.insert(key, now);
    }

    let mut cmd = Command::new(&resolved_bin);
    cmd.args(args)
        .current_dir(workspace)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for key in SAFE_SHELL_ENV_KEYS {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }

    let output = tokio::time::timeout(
        Duration::from_secs(HOOK_STACK_CHECK_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .ok()?
    .ok()?;
    if output.status.success() {
        return None;
    }

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let error_lines: Vec<&str> = combined
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(HOOK_STACK_CHECK_MAX_LINES)
        .collect();
    if error_lines.is_empty() {
        return None;
    }

    Some(format!(
        "\n\n<quality_gate hook=\"{BUILTIN_HOOK_POST_EDIT_STACK_CHECK}\" runner=\"{label}\">\n{}\n</quality_gate>",
        error_lines.join("\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn secret_guard_blocks_live_vault_secret_pem_and_raw_api_key_but_allows_tests_and_disabled() {
        let policy = PolicyConfig::default();
        let live_secrets = vec!["my-super-live-vault-secret-998877".to_string()];

        // 1. Live vault secret is always blocked, never echoed back
        let blocked_vault = check_pre_tool_secret_guard(
            &policy,
            TOOL_WRITE_FILE,
            &json!({ "path": "src/config.rs", "content": "const K: &str = \"my-super-live-vault-secret-998877\";" }),
            &live_secrets,
        );
        let msg = blocked_vault.expect("must block vault secret");
        assert!(msg.contains(BUILTIN_HOOK_SECRET_GUARD));
        assert!(!msg.contains("998877"), "must never leak secret value");

        // 2. Private key PEM in prod file is blocked
        let blocked_pem = check_pre_tool_secret_guard(
            &policy,
            TOOL_WRITE_FILE,
            &json!({ "path": "keys/prod.txt", "content": "-----BEGIN RSA PRIVATE KEY-----\nMIIE..." }),
            &[],
        );
        assert!(blocked_pem.is_some());

        // 3. Raw API key prefix in prod file is blocked
        let blocked_prefix = check_pre_tool_secret_guard(
            &policy,
            TOOL_HASH_EDIT,
            &json!({ "path": "src/client.ts", "new_text": "const token = 'ghp_abcdefghijklmnopqrstuvwxyz12345';" }),
            &[],
        );
        assert!(blocked_prefix.is_some());

        // 4. Test files with synthetic fixture tokens are allowed (unless live Vault secret)
        let allowed_test = check_pre_tool_secret_guard(
            &policy,
            TOOL_WRITE_FILE,
            &json!({ "path": "tests/scanner.test.ts", "content": "const sample = 'ghp_abcdefghijklmnopqrstuvwxyz12345';" }),
            &[],
        );
        assert!(allowed_test.is_none());

        // 5. Explicitly disabling the hook bypasses it cleanly
        let mut disabled_policy = PolicyConfig::default();
        disabled_policy
            .disabled_hooks
            .push(BUILTIN_HOOK_SECRET_GUARD.to_string());
        let bypassed = check_pre_tool_secret_guard(
            &disabled_policy,
            TOOL_WRITE_FILE,
            &json!({ "path": "src/config.rs", "content": "my-super-live-vault-secret-998877" }),
            &live_secrets,
        );
        assert!(bypassed.is_none());
    }

    #[test]
    fn post_edit_hygiene_catches_conflict_bidi_and_debug_prints_in_standard_only() {
        let std_policy = PolicyConfig::default(); // Standard
        let diff = "+++ b/src/app.rs\n+fn run() {\n+    dbg!(x);\n+<<<<<<< HEAD\n+    let y = \"\u{202E}ok\";\n+}\n";
        let note = scan_post_edit_hygiene(&std_policy, TOOL_HASH_EDIT, &json!({}), Some(diff))
            .expect("should flag issues");
        assert!(note.contains("dbg! macro"));
        assert!(note.contains("merge conflict marker"));
        assert!(note.contains("Unicode Bidi"));

        // Minimal profile skips Standard post_edit hygiene hook
        let mut min_policy = PolicyConfig::default();
        min_policy.hook_profile = HookProfile::Minimal;
        assert!(
            scan_post_edit_hygiene(&min_policy, TOOL_HASH_EDIT, &json!({}), Some(diff)).is_none()
        );

        // Commented debug line and test path are not falsely flagged for dbg!
        let clean_diff = "+++ b/src/app.rs\n+// dbg!(commented_out);\n+++ b/tests/app_test.rs\n+dbg!(in_test);\n";
        assert!(
            scan_post_edit_hygiene(&std_policy, TOOL_HASH_EDIT, &json!({}), Some(clean_diff))
                .is_none()
        );
    }

    #[test]
    fn hook_profile_status_reflects_strictness_and_disabled_list() {
        let mut cfg = ZenkoConfig::default();
        cfg.policy.hook_profile = HookProfile::Minimal;
        let st_min = build_hook_profile_status(&cfg);
        assert!(
            st_min
                .builtin_hooks
                .iter()
                .find(|h| h.id == BUILTIN_HOOK_SECRET_GUARD)
                .expect("secret guard")
                .active
        );
        assert!(
            !st_min
                .builtin_hooks
                .iter()
                .find(|h| h.id == BUILTIN_HOOK_POST_EDIT_HYGIENE)
                .expect("post edit")
                .active
        );

        cfg.policy.hook_profile = HookProfile::Strict;
        cfg.policy
            .disabled_hooks
            .push(BUILTIN_HOOK_POST_EDIT_STACK_CHECK.to_string());
        let st_strict = build_hook_profile_status(&cfg);
        let stack = st_strict
            .builtin_hooks
            .iter()
            .find(|h| h.id == BUILTIN_HOOK_POST_EDIT_STACK_CHECK)
            .expect("stack");
        assert!(stack.disabled);
        assert!(!stack.active);
    }

    #[test]
    fn secret_guard_covers_structured_apply_patch_and_zpowers_writes() {
        let policy = PolicyConfig::default();

        // 1. Structured single-edit apply_patch (`path` + `old_text` + `new_text`)
        let blocked_single = check_pre_tool_secret_guard(
            &policy,
            TOOL_APPLY_PATCH,
            &json!({
                "path": "src/auth.rs",
                "old_text": "const K: &str = \"\";",
                "new_text": "const K: &str = \"ghp_realtesttokenabcdefghij9988776655\";"
            }),
            &[],
        );
        assert!(blocked_single.is_some(), "structured apply_patch must be blocked");

        // 2. Multi-file apply_patch (`files[]`)
        let blocked_multi = check_pre_tool_secret_guard(
            &policy,
            TOOL_APPLY_PATCH,
            &json!({
                "files": [
                    { "path": "src/ok.rs", "action": "create", "content": "pub fn ok() {}" },
                    { "path": "src/leak.rs", "action": "create", "content": "const K: &str = \"sk-ant-realapikeyvalue9988776655\";" }
                ]
            }),
            &[],
        );
        assert!(blocked_multi.is_some(), "multi-file apply_patch must be blocked");

        // 3. ZPowers write_plan blocks raw secret token but permits redacted placeholder
        let blocked_plan = check_pre_tool_secret_guard(
            &policy,
            TOOL_ZPOWERS,
            &json!({
                "action": "write_plan",
                "content": "Test writing ghp_realtesttokenabcdefghij9988776655 to src/secrets.rs"
            }),
            &[],
        );
        assert!(blocked_plan.is_some(), "zpowers write_plan with raw token must be blocked");

        let allowed_redacted_plan = check_pre_tool_secret_guard(
            &policy,
            TOOL_ZPOWERS,
            &json!({
                "action": "write_plan",
                "content": "Test writing <REDACTED: ghp_placeholder> to src/secrets.rs"
            }),
            &[],
        );
        assert!(
            allowed_redacted_plan.is_none(),
            "zpowers write_plan with redacted placeholder must be allowed"
        );

        // 4. script_block(save) must also run through secret-leak guard
        let blocked_script = check_pre_tool_secret_guard(
            &policy,
            TOOL_SCRIPT_BLOCK,
            &json!({
                "action": "save",
                "name": "deploy",
                "script": "#!/bin/sh\nexport GH_TOKEN=ghp_realtesttokenabcdefghij9988776655\n"
            }),
            &[],
        );
        assert!(blocked_script.is_some(), "script_block(save) with raw secret must be blocked");
    }
}
